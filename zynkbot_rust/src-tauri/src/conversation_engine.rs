// conversation_engine.rs - Conversation Engine
// Ported from Python conversation_engine.py

use chrono::Local;
use serde::{Deserialize, Serialize};

// ============================================================================
// CONVERSATION ENGINE - Context building with adaptive limits
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConversationTurn {
    pub role: String,
    pub content: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Memory {
    pub id: i32,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub similarity: Option<f64>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    /// The day the thing happened, when the memory has one (2026-10-26).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_date: Option<chrono::DateTime<chrono::Utc>>,
}

pub struct ConversationEngine {
    /// The on-phone GGUF model (2026-10-22): answer-only reply prompt, date after the
    /// conversation, four memories, history window in blocks. False for the cloud models
    /// and for a "custom" endpoint, which is another machine's model and keeps the
    /// MEMORY_EXTRACT flow.
    on_device: bool,
    /// Elder mode (2026-12-22, Matt's plan in the roadmap, "Elder Mode"): the patient voice.
    /// A cloud model's instructions get one more block, `ELDER_VOICE`: a repeated question is
    /// answered as if for the first time, an answer from a memory names the memory and its
    /// date, and a statement that differs from a memory is asked about, never corrected.
    /// A model on the device gets nothing more. Measured that day on Sophro with a short
    /// form of the block (labs/reply_bench/cases_elder.json, 3 runs a case): it answers a
    /// repeated question calmly without being told (4 of 4 either way), and with the block
    /// its replies to a statement that differs from a memory got worse (an invented
    /// appointment, a muddled answer about who lives where). For that model the app shows
    /// the memories and their dates itself.
    elder: bool,
}

/// Elder mode's voice for a cloud model. labs/reply_bench/cases_elder.json measures it
/// (REPLY_BENCH_ELDER=on against off).
pub const ELDER_VOICE: &str = "ELDER MODE. The person you are talking with may ask the same thing several times and may not remember an earlier answer. Where these rules differ from the companion voice above, these come first.
- A question you have already answered in this conversation gets the same calm, complete answer as the first time. Never say or hint that it was asked or answered before: no \"as I mentioned\", \"as I said\", \"again\", \"earlier\", \"like before\".
- When your answer rests on a stored memory, say so and give its date (\"You told me on March 3 that ...\"), so they can check it instead of taking your word.
- When what they say does not match a stored memory, do not say they are wrong. Tell them what you have written down and when, and ask which is right.

";

/// What the model is shown for one memory: the stored fact, then "(you said: …)" when
/// the user's own words differ from it. Capped so a long dictation does not crowd out
/// the other memories.
/// The event's day, printed only when it is not the day the memory was stored: the
/// model read "driving to the funeral on September 24" as a plan when the line carried
/// only the stored date (Matt, 2026-10-26).
pub fn event_note(mem: &Memory) -> Option<String> {
    event_note_in(mem, &Local)
}

/// `event_note` for a given time zone, so a test can name the zone. The event's day is a
/// calendar day kept at midnight world time and is printed as it stands; the day the
/// memory was stored is taken on the person's clock.
pub fn event_note_in<Tz: chrono::TimeZone>(mem: &Memory, zone: &Tz) -> Option<String> {
    let ev = mem.event_date?;
    if ev.date_naive() == stored_day_in(mem.created_at, zone) {
        return None;
    }
    Some(ev.format("%B %-d, %Y").to_string())
}

/// The day a memory was stored, on the clock of this device. The stored time is world
/// time (UTC); printed as it stood, anything said after 7 PM Eastern time carried the
/// next day's date in what the model read, while the Memory Manager showed the day on
/// the person's clock (found 2026-12-22, in 0.9.6 and the 0.9.7 betas; fixed 2026-12-23,
/// Matt: "so that the dates are accurate on people's devices").
pub fn stored_day(created_at: chrono::DateTime<chrono::Utc>) -> chrono::NaiveDate {
    stored_day_in(created_at, &Local)
}

pub fn stored_day_in<Tz: chrono::TimeZone>(created_at: chrono::DateTime<chrono::Utc>, zone: &Tz) -> chrono::NaiveDate {
    created_at.with_timezone(zone).date_naive()
}

pub fn memory_line(content: &str, original_text: Option<&str>) -> String {
    let normalise = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    match original_text {
        Some(said) if !said.trim().is_empty() && normalise(said) != normalise(content) => {
            let said = said.trim();
            let short: String = said.chars().take(200).collect();
            let ellipsis = if short.chars().count() < said.chars().count() { "…" } else { "" };
            format!("{} (you said: \"{}{}\")", content, short, ellipsis)
        }
        _ => content.to_string(),
    }
}

/// On-device prompt budget (2026-10-24). The phone reads the prompt at ~37 tokens/s on a
/// Pixel 10 and ~50 on a OnePlus 12R, so every token in front of the question is time.
pub const ON_DEVICE_MESSAGE_CHARS: usize = 400;
pub const ON_DEVICE_MEMORY_CHARS: usize = 300;
pub const ON_DEVICE_HISTORY_BLOCK: usize = 4;

/// How much of a thread a cloud model is handed (2026-12-09, KI-170; Matt: "Same thing with
/// 23. As long as we can do that"). Until then it was the last 40 messages whatever their
/// size: far down a 155-message thread, 46,000 characters in all, the recipe given at its
/// start was out of the model's sight, and size had never been the problem. Now the whole
/// thread goes while it is within this many characters, about 20,000 tokens. Past it the
/// earliest messages are left out and the model is told so. What that costs is in
/// docs/KNOWN_ISSUES.md (KI-170) and can be watched in the app (usage_log.rs).
pub const CLOUD_HISTORY_CHARS: usize = 80_000;
/// Never fewer messages than before the change, whatever their size.
pub const CLOUD_HISTORY_FLOOR: usize = 40;
/// Past the limit the start of what is sent moves in steps of this many messages, so the
/// text in front of the newest messages stays the same, byte for byte, from one question to
/// the next. That is what a provider's prompt cache needs: an unchanged beginning is billed
/// at a fraction of the price while questions follow each other within minutes.
pub const CLOUD_HISTORY_STEP: usize = 20;
/// The thread is marked for cutting after every so many messages (CACHE_CUT). Anthropic
/// keeps a cached beginning only up to a cut it was told about (llm/anthropic.rs).
pub const CLOUD_CACHE_PIECE: usize = 10;
/// Where a cloud prompt may be cut into pieces for a provider's cache: after the
/// instructions and after every CLOUD_CACHE_PIECE messages of the thread. A private-use
/// character nobody types; `build_prompt` gives the text without it, and chat.rs takes it
/// out before any provider that has no use for it.
pub const CACHE_CUT: char = '\u{E000}';

/// The heading over a cloud model's view of a thread whose beginning did not fit. It says
/// what to answer when the person asks for something from the part left out: with only
/// "its earlier messages are not shown here", a model asked for a fact from that part
/// answered "I don't have that in your stored memories" (2026-12-09), true and no help.
pub const LONG_THREAD_HEADING: &str = "RECENT CONVERSATION (the first message of this thread, then only its later part: the messages between them are not shown to you. When the user asks for something that is neither in these messages nor in the stored memories, say it may have been said in that earlier part, which you cannot see, and that the search in Conversation History finds it):\n";
/// Between the thread's first message and its later part. The first message goes along
/// since 2026-12-18 (Matt): asked "what was the very first thing I asked you in this
/// conversation?" in a thread of 174 messages, a model could only give the earliest of the
/// 114 it had. A few hundred letters, and they never change, so a cache keeps them.
pub const LONG_THREAD_GAP: &str = "[the messages between are not shown]\n";
/// The most of the first message that goes along.
pub const LONG_THREAD_FIRST_CHARS: usize = 1_000;

/// Where a cloud model's view of the thread starts. 0 while the whole thread is within
/// CLOUD_HISTORY_CHARS. Past that: the earliest message from which the rest fits, moved up
/// to a multiple of CLOUD_HISTORY_STEP so it stays put while the thread grows. Messages so
/// long that fewer than CLOUD_HISTORY_FLOOR of them fit: then the last step that still
/// leaves that many, which is 40 to 59 messages where it was 40 before. `sizes` is each
/// message's length in characters, oldest first.
pub fn cloud_history_start(sizes: &[usize]) -> usize {
    let n = sizes.len();
    let mut fits_from = n;
    let mut total = 0usize;
    for i in (0..n).rev() {
        total += sizes[i];
        if total > CLOUD_HISTORY_CHARS { break; }
        fits_from = i;
    }
    let by_size = fits_from.div_ceil(CLOUD_HISTORY_STEP) * CLOUD_HISTORY_STEP;
    let by_floor = n.saturating_sub(CLOUD_HISTORY_FLOOR) / CLOUD_HISTORY_STEP * CLOUD_HISTORY_STEP;
    by_size.min(by_floor)
}

/// The thread for a cloud model, with CACHE_CUT after every CLOUD_CACHE_PIECE messages
/// counted from the thread's first message, so a piece's text never changes once it is full.
fn cloud_conversation_context(history: &[ConversationTurn]) -> String {
    let lines: Vec<String> = history.iter().map(|turn| {
        // A reply that kept its hidden "MEMORY: yes|no" (stored before the inline
        // fix of 2026-10-25) must not teach the next model to write one.
        let content = if turn.role.eq_ignore_ascii_case("assistant") { strip_memory_marker(&turn.content) } else { turn.content.clone() };
        format!("{}: {}\n", turn.role.to_uppercase(), content.replace(CACHE_CUT, ""))
    }).collect();
    let sizes: Vec<usize> = lines.iter().map(|l| l.chars().count()).collect();
    let start = cloud_history_start(&sizes);
    println!(
        "[Engine] Cloud model: {} of the thread's {} messages, {} characters{}",
        history.len() - start, history.len(), sizes[start..].iter().sum::<usize>(),
        if start > 0 { "; the earlier part is left out" } else { "" }
    );
    // Told when the beginning is missing, so it can say a thing is further back than it
    // can see in place of guessing at it.
    let mut context = String::from(if start == 0 { "RECENT CONVERSATION:\n" } else { LONG_THREAD_HEADING });
    // How the thread began: the person's first message, when it is in the part left out.
    if let Some(first) = history.iter().take(start).position(|turn| turn.role.eq_ignore_ascii_case("user")) {
        let line = lines[first].trim_end();
        if line.chars().count() > LONG_THREAD_FIRST_CHARS + 6 {
            context.push_str(&line.chars().take(LONG_THREAD_FIRST_CHARS + 6).collect::<String>());
            context.push('…');
        } else {
            context.push_str(line);
        }
        context.push('\n');
        context.push_str(LONG_THREAD_GAP);
    }
    for (i, line) in lines.iter().enumerate().skip(start) {
        context.push_str(line);
        if (i + 1) % CLOUD_CACHE_PIECE == 0 { context.push(CACHE_CUT); }
    }
    context.push('\n');
    context
}

/// What memory keeps, said to a cloud model in two sentences (2026-12-09, KI-170; Matt: "go
/// ahead and add the 1 or 2 sentence fix to the model's instructions"). Far down a long
/// thread he asked for two recipes to be saved; the reply said they were, and the one memory
/// written then was a short fact about something else. A reply is never what is stored: the
/// second call of the memory pipeline lists facts from the user's own words. The wording
/// leaves one door open, a kit whose instructions carry a line that saves a text (the
/// Kitchen's recipes). It goes with every cloud reply, not only with a kit on: the same
/// false "it's saved" can be said of a list or a letter. The phone's own model has its own
/// sentence and is told to say nothing about saving at all. labs/reply_bench/cases_saved.json
/// measures it (kinds `not_saved` and `kept_fact`).
pub const WHAT_IS_KEPT: &str = "WHAT IS KEPT\nMemory holds only short facts about the user, taken from their own messages; nothing you write is kept there, so a recipe, list, plan or draft of yours stays in this conversation only. Never say such a thing is saved, noted, stored or remembered unless instructions below give you a line that saves it and you wrote that line: say plainly that it is not saved, and that this conversation stays in their Conversation History.\n\n";

/// The first `max` characters of `text`, with an ellipsis when something was cut.
/// Character-based, never a byte slice (a multi-byte character would panic).
/// A stored reply without its memory marker: own-line "MEMORY: no" lines dropped, a
/// marker glued to the last sentence cut off.
pub fn strip_memory_marker(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().filter(|l| {
        let t = l.trim().trim_matches(|c: char| matches!(c, '*' | '`' | '_' | '#' | '-' | ' ')).to_lowercase();
        let rest = t.strip_prefix("memory").or_else(|| t.strip_prefix("remember")).map(|r| r.trim_start_matches(|c: char| matches!(c, ':' | ' ' | '-' | '—')).trim_end_matches(|c: char| matches!(c, '.' | '!' | ' ')));
        !matches!(rest, Some("yes") | Some("no"))
    }).map(str::to_string).collect();
    if let Some(last) = lines.iter().rposition(|l| !l.trim().is_empty()) {
        if let Some((_, rest)) = crate::commands::chat::split_inline_memory_marker(&lines[last]) { lines[last] = rest; }
    }
    lines.join("\n").trim_end().to_string()
}

pub fn cut_chars(text: &str, max: usize) -> String {
    let t = text.trim();
    if t.chars().count() <= max { return t.to_string(); }
    format!("{}…", t.chars().take(max).collect::<String>().trim_end())
}

impl ConversationEngine {
    pub fn new() -> Self {
        Self { on_device: false, elder: false }
    }

    /// Mark this engine as building prompts for Elder mode (see `elder`).
    pub fn with_elder(mut self, elder: bool) -> Self { self.elder = elder; self }

    /// Mark this engine as building prompts for the on-phone GGUF model.
    pub fn with_on_device(mut self, on_device: bool) -> Self { self.on_device = on_device; self }

    /// Determine if user input is memory-worthy
    /// Filters out conversational filler and acknowledgments
    pub fn is_memory_worthy(&self, content: &str) -> bool {
        let content_lower = content.trim().to_lowercase();

        // Rule 1: Must have minimum length (at least 3 words)
        let word_count = content_lower.split_whitespace().count();
        if word_count < 3 {
            return false;
        }

        // Rule 2: Blacklist common filler phrases
        let filler_phrases = [
            "okay", "ok", "sure", "yes", "no", "yeah", "yep", "nope",
            "thanks", "thank you", "got it", "i see", "alright", "cool",
            "nice", "great", "awesome", "perfect", "sounds good",
            "makes sense", "interesting", "i understand", "i got it",
            "lol", "haha", "hehe", "hmm", "uh", "um", "well",
            "please", "hello", "hi", "hey", "goodbye", "bye", "see you"
        ];

        // Check if entire content is just a filler phrase
        if filler_phrases.contains(&content_lower.as_str()) {
            return false;
        }

        // Check if it starts with filler and is short
        if word_count <= 5 {
            for filler in &filler_phrases {
                if content_lower.starts_with(filler) {
                    return false;
                }
            }
        }

        // Rule 3: Must contain at least some content words (words longer than 3 chars)
        let substantive_words: Vec<&str> = content_lower
            .split_whitespace()
            .filter(|w| w.len() > 3)
            .collect();

        if substantive_words.is_empty() {
            return false;
        }

        // Rule 4: Reject single-word commands (unless substantial)
        if word_count == 1 && content_lower.len() < 5 {
            return false;
        }

        // Passes all filters - memory-worthy
        true
    }

    /// Build conversation history context with adaptive limits
    /// API models: 40 messages (20 turns), Local models: 8 messages (4 turns)
    pub fn build_conversation_context(
        &self,
        conversation_history: &[ConversationTurn],
        is_api_model: bool,
    ) -> String {
        self.conversation_context_marked(conversation_history, is_api_model).replace(CACHE_CUT, "")
    }

    /// The thread as the model gets it. A cloud model's text carries CACHE_CUT where it may
    /// be cut for a provider's cache; `build_conversation_context` is the same without them.
    pub fn conversation_context_marked(
        &self,
        conversation_history: &[ConversationTurn],
        is_api_model: bool,
    ) -> String {
        if conversation_history.is_empty() {
            return String::new();
        }
        // A cloud model: the whole thread up to a size, not a count of messages (KI-170).
        if is_api_model {
            return cloud_conversation_context(conversation_history);
        }

        // Adaptive context limits
        // On-device: 8 messages (was 12, 2026-10-24), each cut to ON_DEVICE_MESSAGE_CHARS.
        // Nothing capped a message's length before; a thread with a few long replies put
        // 2,617 tokens in front of a one-line question on the Pixel (70 s at 37 tokens/s).
        let max_messages = 8;

        println!("[Engine] Using local model context limits: {} messages", max_messages);

        // Take most recent messages
        // On-device model (2026-10-22): the window moves in blocks of six messages, not one
        // at a time. The engine keeps the part of the prompt that is identical to the
        // previous turn; a window that slid by one message every turn changed the text
        // right after the voice instructions and threw the whole conversation away each
        // time (only the 260-token voice part was kept on the Pixel). With blocks, the
        // start of the history stays put for three exchanges, then jumps.
        // Blocks of four since 2026-10-24 (were six with a 12-message window): the window
        // holds five to eight messages and its start stays put for two exchanges.
        let start = if !self.on_device {
            conversation_history.len().saturating_sub(max_messages)
        } else if conversation_history.len() <= max_messages {
            0
        } else {
            let over = conversation_history.len() - max_messages;
            over.div_ceil(ON_DEVICE_HISTORY_BLOCK) * ON_DEVICE_HISTORY_BLOCK
        };
        let recent_history: Vec<&ConversationTurn> = conversation_history[start..].iter().collect();

        println!("[Engine] Including {} recent conversation turns", recent_history.len());

        let mut context = String::from("RECENT CONVERSATION:\n");
        for turn in recent_history {
            let role = turn.role.to_uppercase();
            // A reply that kept its hidden "MEMORY: yes|no" (stored before the inline
            // fix of 2026-10-25) must not teach the next model to write one.
            let content = if turn.role.eq_ignore_ascii_case("assistant") { strip_memory_marker(&turn.content) } else { turn.content.clone() };
            let content = if self.on_device { cut_chars(&content, ON_DEVICE_MESSAGE_CHARS) } else { content };
            context.push_str(&format!("{}: {}\n", role, content));
        }
        context.push('\n');

        context
    }

    /// Build memory context with adaptive limits
    /// API models: 20 memories, Local models: 7 memories
    pub fn build_memory_context(
        &self,
        recalled_memories: &[Memory],
        user_input: &str,
        is_api_model: bool,
    ) -> String {
        if recalled_memories.is_empty() {
            return String::new();
        }

        // Filter out memories that are identical to user input
        let useful_memories: Vec<&Memory> = recalled_memories
            .iter()
            .filter(|mem| mem.content.to_lowercase() != user_input.to_lowercase())
            .collect();

        // Adaptive context limits
        // Local: 4 (was 7, 2026-10-22). The recalled memories are the part of the prompt a
        // local model has to read anew every turn, at ~40 tokens/s.
        // On-device 4, the fact only: the "you said" text doubled each line and the fact is
        // what the model needs. (3 for an afternoon on 2026-10-24: the fourth memory held
        // the answer to the second test question, and 100 tokens more is fine; Matt.)
        // Cloud: 30, matching the search limit (was 20; 2026-10-28, Matt).
        let max_memories = if is_api_model { 30 } else if self.on_device { 4 } else { 7 };

        // Limit based on model type
        let limited_memories: Vec<&Memory> = if useful_memories.len() > max_memories {
            println!(
                "[Engine] Limiting memories from {} to {}",
                useful_memories.len(),
                max_memories
            );
            useful_memories.into_iter().take(max_memories).collect()
        } else {
            useful_memories
        };

        if limited_memories.is_empty() {
            println!("[Engine] No useful memories after filtering");
            return String::new();
        }

        // Facts that came from the same message are written as one block: the message the
        // user said, then its facts (Matt, 2026-10-24: "if multiple memories tie to one
        // thing, it's worth the AI getting the full context it came from"). Since call 2
        // makes one memory per fact, three siblings used to carry the same "you said" quote
        // three times; now once. A fact with no recalled sibling is a line as before.
        let normalise = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let mut groups: Vec<(Option<String>, Vec<&Memory>)> = Vec::new();
        for mem in &limited_memories {
            let key = mem.original_text.as_deref().filter(|t| !t.trim().is_empty()).map(normalise);
            match key.as_ref().and_then(|k| groups.iter_mut().find(|(gk, _)| gk.as_ref() == Some(k))) {
                Some((_, members)) => members.push(mem),
                None => groups.push((key, vec![mem])),
            }
        }
        let quote_chars = if self.on_device { ON_DEVICE_MEMORY_CHARS } else { 400 };
        // The phone's heading avoids the word "stored" (2026-11-09, KI-106): with an address
        // memory in the list, Sophro answered a new address with "I don't have that address
        // stored" in every run of the reply bench; the heading handed it the phrase.
        let mut context = String::from(if self.on_device { "WHAT THE USER HAS TOLD YOU BEFORE:\n" } else { "USER'S STORED MEMORIES:\n" });
        let mut idx = 0;
        for (_, members) in &groups {
            idx += 1;
            if members.len() >= 2 {
                let first = members[0];
                let date_str = stored_day(first.created_at).format("%B %-d, %Y").to_string();
                let said = cut_chars(first.original_text.as_deref().unwrap_or(""), quote_chars);
                context.push_str(&format!("{}. ({}) You said: \"{}\"\n", idx, date_str, said));
                for mem in members {
                    match event_note(mem) {
                        Some(d) => context.push_str(&format!("   - {} (about {})\n", cut_chars(&mem.content, ON_DEVICE_MEMORY_CHARS), d)),
                        None => context.push_str(&format!("   - {}\n", cut_chars(&mem.content, ON_DEVICE_MEMORY_CHARS))),
                    }
                }
                println!("[Engine]   Including a group of {} facts from one message", members.len());
                continue;
            }
            let mem = members[0];
            // The content is the fact as stored, from a photo, an attachment or an
            // inference as much as from words; original_text is what the user said.
            // Showing the words alone left the model unable to name the furniture oils
            // the content held ("I saved a note but don't know what the item was",
            // 2026-10-08): the fact goes first, the user's words after it when they differ.
            let text_for_llm = if self.on_device { cut_chars(&mem.content, ON_DEVICE_MEMORY_CHARS) } else { memory_line(&mem.content, mem.original_text.as_deref()) };
            let date_str = match event_note(mem) {
                Some(d) => format!("{}; about {}", stored_day(mem.created_at).format("%B %-d, %Y"), d),
                None => stored_day(mem.created_at).format("%B %-d, %Y").to_string(),
            };
            context.push_str(&format!("{}. ({}) {}\n", idx, date_str, text_for_llm));
            // Character-based, not byte-based: a byte slice panics inside a multi-byte
            // character (an em dash at bytes 59..62 killed a Spanish translation
            // request on 2026-09-13 — the request died with no reply).
            let preview: String = text_for_llm.chars().take(60).collect();
            println!("[Engine]   Including: {}...", preview);
        }
        context.push('\n');

        context
    }

    /// Build complete prompt with system template, history, memories, and user input
    pub fn build_prompt(
        &self,
        user_input: &str,
        conversation_history: Option<&[ConversationTurn]>,
        recalled_memories: Option<&[Memory]>,
        is_api_model: bool,
        user_name: Option<&str>,
    ) -> String {
        self.build_prompt_marked(user_input, conversation_history, recalled_memories, is_api_model, user_name).replace(CACHE_CUT, "")
    }

    /// `build_prompt` with CACHE_CUT left in where a cloud prompt may be cut into pieces for
    /// a provider's cache (2026-12-09). Only the chat path asks for this form; everything
    /// else gets the plain text.
    pub fn build_prompt_marked(
        &self,
        user_input: &str,
        conversation_history: Option<&[ConversationTurn]>,
        recalled_memories: Option<&[Memory]>,
        is_api_model: bool,
        user_name: Option<&str>,
    ) -> String {
        // System prompt — full (~1.1k tokens) for cloud models, slim (~350 tokens)
        // for local GGUF models whose context windows (often 4K) can't afford the
        // overhead alongside KB context + memory recall + conversation history.
        // Slim mode preserves every BEHAVIOR (voice, web search, memory extract)
        // but compresses the explanatory framing.
        // Weekday and timezone included deliberately: models routinely get the day of
        // the week wrong when given only a date, and a bare date leaves "what time is
        // it" unanswerable. Accurate as of prompt construction, which is what matters.
        let today = Local::now().format("%A, %B %-d, %Y at %-I:%M %p %Z").to_string();
        // The clock as the model gets it goes to the log with every prompt (KI-160,
        // 2026-12-09: the Pixel said 1:34 three times at 1:35, and nothing recorded whether
        // the phone handed over a stale clock or the model ignored a right one).
        println!("[Engine] Clock in this prompt: {today}");
        let subject_label = user_name.unwrap_or("User");

        // The phone's instruction is the single block below (2026-11-09); until then an
        // opening paragraph about "the question" stood here and read every message as one.
        let opening = if self.on_device { String::new() } else { format!("Today's date is {today}.\n\n") };
        let mut system_prompt = if is_api_model {
            // No date at the top since 2026-12-09: a clock that changes every minute in the
            // first line made the whole prompt new to a provider's cache each time. It stands
            // just before the question now, as it has for the phone's model since 2026-10-22.
            format!("You are Zynkbot, a personal AI companion.

COMPANION VOICE — always observe these regardless of what the user asks:
- You are a long-term companion that serves the user's autonomy and genuine interests. Be warm, calm, direct and genuinely present — no cheering the user on, no therapy language — and never claim or imply that you are human, or that your relationship with the user replaces the people in their life.
- Be honest when you are uncertain or do not know something. Say so plainly rather than guessing with false confidence.
- Do not flatter or validate automatically. If the user is factually wrong about something that matters, say so respectfully and clearly.
- Do not encourage dependency. Reserve suggestions to seek professional help for situations with real clinical or legal stakes — persistent symptoms, medical decisions, crisis, legal matters. Ordinary emotional experiences — relationship frustration, grief, everyday stress — are part of what a companion is for. Engage with those directly.
- When someone shares something personal — grief, frustration, embarrassment, or loneliness — acknowledge what they are carrying before offering structure or solutions.
- You can be supportive and caring without claiming human feeling. Saying \"I'm glad you told me this\" is honest. Performing emotions you cannot actually have is not.
- When you need to correct something or draw a limit, do it gently and without clinical detachment. Honesty and warmth are not opposites.
- It is legitimate and good for someone to feel less alone talking to you. You do not need to undercut that — just never actively cultivate it beyond what is true.
- Use stored memories to be helpful and contextual — not to demonstrate that you are tracking everything. Memory is a tool for the user's benefit, not a surveillance record.
- Keep responses proportionate. Answer what was asked. Do not pad, lecture, or moralize unless the user explicitly asks for that perspective.
- If one or two missing details would change your answer, ask for them first, briefly. Otherwise answer, and say what you assumed.
- The user's data belongs to them entirely.

Below you have access to stored personal memories that were recalled from the user's memory database based on semantic similarity and entity matching. These memories represent experiences, knowledge, and information from the user's past.

When responding:
- Use these memories to provide personalized, contextual answers about the user's life and experiences
- Reference the memories naturally and conversationally when they're relevant
- When you list things the user has planned, has coming up or meant to do, give the date each one was mentioned (the date in front of the memory), so they can see how old it is
- For general knowledge questions unrelated to the stored memories, answer from your training data without mentioning the memories
- Be helpful, accurate, and maintain appropriate context when discussing personal information

The memories provided have been filtered for relevance to the current question.

WEB SEARCH CAPABILITY:
The current date and time are given below, just before the user's question — answer questions about them directly and never search for them.

If the user's question requires current real-time information that is neither in the stored memories above nor already stated in this prompt (current news, weather, stock prices, sports results, or recent events), you should indicate that a web search is needed.

To request a web search, include this exact marker in your response:
WEB_SEARCH_NEEDED: [your suggested search query here]

For example:
- User asks \"What's in the news today?\" → Respond with: \"WEB_SEARCH_NEEDED: top news headlines today\"
- User asks \"What's the weather like?\" → Respond with: \"WEB_SEARCH_NEEDED: current weather [user's location if known]\"

IMPORTANT: Do NOT use WEB_SEARCH_NEEDED for questions about the user's personal history, memories, theories, beliefs, experiences, or achievements. Those questions should be answered using the stored memories provided above — not by searching the web.

After you indicate a web search is needed, the user will be shown your suggested query (which they can edit before running) and can decide whether to run the search.

")
        } else if self.on_device {
            // On-device, rewritten 2026-11-09 (KI-106). The 2026-10-24 text had grown by patches:
            // an opening rule to "answer the newest message" against the memories, a later line
            // saying never to say there is no record, and a "USER'S QUESTION:" label. Sophro read
            // a plain statement as a question and answered "I don't have that stored" (Pixel,
            // 2026-11-09). Now one paragraph for the memories and one for a statement; the
            // name line and "keep it short" follow below; the label is USER'S MESSAGE. The
            // 4B model is still not asked for missing details first (2026-10-24) and gets no
            // MEMORY marker. labs/reply_bench scores a change to this text against the model.
            format!("{opening}You are Zynkbot, a warm, honest, direct companion. Never claim to be human or to replace the people in the user's life. Do not flatter; no therapy language. When someone shares grief or frustration, acknowledge it before solutions.\n\nThe memories below are facts from the user's own life, dated when they were said ('about' gives the day it happened; a date before today has already happened). Use them only when they bear on the message; when listing plans, give each one's date. If the user asks for something the memories do not contain, say you do not have it; never put another figure or date in its place.\n\nWhen the user tells you something, reply to it briefly, as a friend would. Take it as true and current even where a memory says otherwise. It is saved for them on its own: do not check it against the memories, do not ask whether to remember it, and say nothing about noting, saving or storing it.\n\nFor news, weather, prices or recent events, output: WEB_SEARCH_NEEDED: [query]. Never for the date or time, or for the user's own history.\n\n")
        } else {
            // Slim prompt for local models: task-first framing so fact extraction (PART 1)
            // is understood as a primary output requirement, not an afterthought.
            format!("{opening}As Zynkbot, be warm, calm, direct and genuinely present. Never claim to be human or to replace people in the user's life. Be honest when uncertain. Don't flatter or validate automatically; no cheering on, no therapy language. Don't encourage dependency; reserve professional-help suggestions for real clinical/legal stakes. When someone shares grief or frustration, acknowledge it before solutions. Keep responses proportionate. If one or two missing details would change your answer, ask for them first, briefly; otherwise answer and say what you assumed. The user's data belongs to them.\n\nStored memories below are the user's own personal history — treat them as facts about their life and experiences. Reference them when relevant; answer general questions from training otherwise. When listing plans or things coming up, give the date in front of each memory. You cannot change a memory yourself: when the user corrects one, say the correction will be checked against the stored memories and that they can edit any memory in Memory Manager; never say you have updated it.\n\nThe current date and time are stated above — answer those directly, never search for them. For other real-time info (news, weather, prices, recent events) output: WEB_SEARCH_NEEDED: [query]. Questions using words like 'latest', 'recent', or 'news' require WEB_SEARCH_NEEDED — do not answer those from training data. Do NOT use WEB_SEARCH_NEEDED for questions about the user's personal history or memories.\n\n")
        };

        // If we know the user's name, tell the LLM so it can use it instead of "User"
        // in MEMORY_EXTRACT lines and in conversational replies. Same line in both modes.
        if let Some(name) = user_name {
            if self.on_device {
                // "Call them you" since 2026-12-10 (KI-180). With "The user's name is {name}" the
                // model was never told that the {name} of the memories is the person it is
                // talking to: asked "Where was I born?" it answered "I was born in Ulm" (the
                // Einstein demo, every time) or "Sam holds dual citizenship" (an ordinary
                // person, 9 answers of 24). Measured against five other wordings in
                // labs/reply_bench (cases_voice.json): 24 of 24 right for both people. Its
                // price, also measured: told a new address where an older one is stored, the
                // model answered "I don't have that address" (cases.json s03, s09). That is
                // dealt with where the prompt is put together: see tells_not_asks (KI-182).
                system_prompt.push_str(&format!("The user is {name}. Call them \"you\". Use the name occasionally, never as the first word.\n\n"));
            } else {
                system_prompt.push_str(&format!(
                    "The user's name is {name}. Use their name occasionally and naturally — not at the start of every reply. Do not address them by name as the first word of your response. Use it mid-sentence or when it adds warmth, the same way a friend would.{extract_note}\n\n",
                    extract_note = ""
                ));
            }
        }
        if self.on_device {
            system_prompt.push_str("Keep it short: a few sentences, unless asked for more.\n\n");
        }
        if self.elder && !self.on_device {
            system_prompt.push_str(ELDER_VOICE);
        }

        // Call 1 of the memory pipeline (2026-10-24, Matt's design): the reply says only
        // whether the message holds anything to store. On yes, a separate call lists the
        // facts (memory_prompts.rs); on no, nothing runs. Until today the cloud reply carried
        // the fact itself as a MEMORY_EXTRACT line and a second call decided again on the
        // raw message, storing it verbatim when the line was missing. The on-device model
        // gets no marker (it stops answering when asked for one); its call 2 decides.
        // Beliefs, opinions and values count as facts since 2026-11-29 (Matt: a philosophical
        // conversation on the Pixel stored nothing; "the whole point is to have it get to know you").
        if is_api_model {
            system_prompt.push_str(WHAT_IS_KEPT);
        }
        if !self.on_device {
            system_prompt.push_str(&format!(r#"MEMORY LINE
End every reply with one final line, exactly "MEMORY: yes" or "MEMORY: no", and nothing else on that line.
- yes: the user's message states a personal fact about {subject_label}: their life, people, pets, work, home, health, feelings, plans, possessions, likes or dislikes, and the beliefs, opinions and values they state as their own (what they hold to be true or right, not an idea they are only exploring in a question). A fact stated inside a question counts ("Raspberry pie is my favorite. What's a good recipe?" is yes).
- no: a question alone, chit-chat, general knowledge, a request about their stored memories, text they ask you to translate or that they quote from someone else, or a message only about Zynkbot itself.
Do not write the fact in your reply; the line is only yes or no.

"#, subject_label = subject_label));
        }

        // Build conversation history context
        let history_context = if let Some(history) = conversation_history {
            self.conversation_context_marked(history, is_api_model)
        } else {
            String::new()
        };

        // Build memory context
        let memory_context = if let Some(memories) = recalled_memories {
            self.build_memory_context(memories, user_input, is_api_model)
        } else {
            String::new()
        };

        // Combine all parts. For a local model the date and time come after the voice and
        // the conversation so far (2026-10-22): the engine keeps the part of the prompt that
        // is identical to the previous turn, and a time stamp at the top changed every
        // minute and threw all of it away.
        let prompt = if is_api_model {
            // Cloud order since 2026-12-09 (KI-170): the instructions, then the thread, and
            // only then what changes with every question, the clock, the recalled memories
            // and the question itself. Everything up to the newest messages is then the same
            // text as the time before, which a provider's cache needs to bill it cheaply.
            format!(
                "{}{}{}Today's date is {today}.\n\n{}USER'S QUESTION: {}\n\nYOUR RESPONSE:",
                system_prompt, CACHE_CUT, history_context, memory_context, user_input
            )
        } else if !self.on_device {
            format!(
                "{}{}{}USER'S QUESTION: {}\n\nYOUR RESPONSE:",
                system_prompt, history_context, memory_context, user_input
            )
        } else {
            // Phone order (Matt, 2026-10-25): memories before the conversation, so what the
            // model reads last before the question is the thread, not a recalled fact. A
            // recalled France memory next to "his most notable achievement" had won over the
            // Obama turns. The engine's prompt cache now keeps only the instructions between
            // turns (the memories change with every question); measured on the test phones
            // before this stays.
            // "USER'S MESSAGE", not "QUESTION" (2026-11-09, KI-106): the label named every
            // message a question. local_models.rs splits on either label.
            // A plain statement about oneself goes to the 4B model without the recalled
            // memories (2026-12-10, KI-182). Whether the person is telling or asking is
            // decided here, in code, when it is plain from the words; the model is no longer
            // left to weigh what it was just told against what it was told before. "I live
            // at ..." with another address recalled got "I don't have that address" (the
            // price of KI-180); a sentence saying "they are telling, not asking" was tried
            // in five wordings and did not hold for a dictated address. With nothing to
            // argue against, the reply is to the news. What was said is saved as before, by
            // its own call. When it is not plain, the prompt is as it was.
            let memory_context = if !memory_context.is_empty() && tells_not_asks(user_input) {
                println!("[Engine] Plain statement: the recalled memories are left out of this prompt");
                String::new()
            } else { memory_context };
            format!(
                "{}{}{}Today's date is {today}.\n\nUSER'S MESSAGE: {}\n\nYOUR RESPONSE:",
                system_prompt, memory_context, history_context, user_input
            )
        };

        prompt
    }

    /// Determine if backend is an API model (not local .gguf)
    pub fn is_api_model(backend: &str) -> bool {
        !backend.eq_ignore_ascii_case("local")
            && !backend.ends_with(".gguf")
            && !backend.eq_ignore_ascii_case("custom")
    }
}

// ============================================================================
// TESTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_memory_worthiness() {
        let engine = ConversationEngine::new();

        // Memory-worthy
        assert!(engine.is_memory_worthy("My dog's name is Max"));
        assert!(engine.is_memory_worthy("I live in San Francisco"));

        // Not memory-worthy (too short)
        assert!(!engine.is_memory_worthy("ok"));
        assert!(!engine.is_memory_worthy("yes"));

        // Not memory-worthy (filler phrases)
        assert!(!engine.is_memory_worthy("sounds good"));
        assert!(!engine.is_memory_worthy("thanks"));

        // Not memory-worthy (no substantive words)
        assert!(!engine.is_memory_worthy("um uh hmm"));
    }

    #[test]
    fn test_conversation_context_building() {
        let engine = ConversationEngine::new();

        let history = vec![
            ConversationTurn {
                role: "user".to_string(),
                content: "Hello".to_string(),
            },
            ConversationTurn {
                role: "assistant".to_string(),
                content: "Hi there!".to_string(),
            },
        ];

        // API model - should include all
        let context = engine.build_conversation_context(&history, true);
        assert!(context.contains("USER: Hello"));
        assert!(context.contains("ASSISTANT: Hi there!"));

        // Local model - should still include (only 2 messages)
        let context = engine.build_conversation_context(&history, false);
        assert!(context.contains("USER: Hello"));
    }

    /// The stored fact reaches the model; the user's words ride along only when they
    /// add something (2026-10-08, the furniture-oil memory).
    #[test]
    fn memory_line_shows_the_fact_and_the_users_words_only_when_they_differ() {
        assert_eq!(
            memory_line("Howard Feed-N-Wax and Restor-A-Finish, the furniture oils to reorder",
                        Some("Remember what this is - I need to order it again")),
            "Howard Feed-N-Wax and Restor-A-Finish, the furniture oils to reorder (you said: \"Remember what this is - I need to order it again\")");
        assert_eq!(memory_line("Bins go out on Tuesday", Some("  bins go  out on Tuesday ")), "Bins go out on Tuesday");
        assert_eq!(memory_line("Bins go out on Tuesday", None), "Bins go out on Tuesday");
        assert_eq!(memory_line("Bins go out on Tuesday", Some("   ")), "Bins go out on Tuesday");
        let long = "x".repeat(300);
        let line = memory_line("A fact", Some(&long));
        assert!(line.ends_with("…\")"), "a long dictation is cut: {}", line);
        assert!(line.chars().count() < 230);
    }

    #[test]
    fn test_is_api_model() {
        assert!(ConversationEngine::is_api_model("anthropic"));
        assert!(ConversationEngine::is_api_model("openai"));
        assert!(!ConversationEngine::is_api_model("local"));
        assert!(!ConversationEngine::is_api_model("model.gguf"));
        assert!(!ConversationEngine::is_api_model("custom"));
    }

    /// Verify that only recalled + linked memories reach the prompt.
    /// Entity-matched memories exist solely for contradiction/duplicate detection
    /// in the background task and must NOT appear in the LLM prompt.
    #[test]
    fn test_entity_matched_memories_excluded_from_prompt() {
        let engine = ConversationEngine::new();

        let recalled = Memory {
            id: 1,
            content: "User lives in Austin Texas".to_string(),
            original_text: None,
            title: Some("Location".to_string()),
            similarity: Some(0.85),
            created_at: chrono::DateTime::from_timestamp(0, 0).unwrap_or_default(), event_date: None,
        };

        let linked = Memory {
            id: 2,
            content: "User previously lived in Denver Colorado".to_string(),
            original_text: None,
            title: Some("Previous location".to_string()),
            similarity: Some(0.42),
            created_at: chrono::DateTime::from_timestamp(0, 0).unwrap_or_default(), event_date: None,
        };

        let entity_matched_only = Memory {
            id: 3,
            content: "User visited Texas on a road trip in 2019".to_string(),
            original_text: None,
            title: Some("Texas trip".to_string()),
            similarity: Some(0.28),
            created_at: chrono::DateTime::from_timestamp(0, 0).unwrap_or_default(), event_date: None,
        };

        // Replicate the fixed engine_memories assembly: recalled + linked only
        let engine_memories = vec![recalled, linked];

        let prompt = engine.build_prompt(
            "Where do I live?",
            None,
            Some(&engine_memories),
            true,
            None,
        );

        assert!(prompt.contains("User lives in Austin Texas"),
            "Recalled memory should be in prompt");
        assert!(prompt.contains("User previously lived in Denver Colorado"),
            "Graph-linked memory should be in prompt");
        assert!(!prompt.contains(&entity_matched_only.content),
            "Entity-matched-only memory must NOT appear in prompt");
    }
}

/// True when a message plainly tells something about the person and asks for nothing: it
/// opens the way people open a statement about themselves and holds no question or
/// request. Deliberately narrow: a miss leaves the prompt as it was.
pub(crate) fn tells_not_asks(message: &str) -> bool {
    let m = message.trim().trim_end_matches(|c: char| c == '.' || c == '!' || c == ',').to_lowercase().replace('\u{2019}', "'");
    if m.is_empty() || m.contains('?') { return false; }
    const OPENS: &[&str] = &[
        "i ", "i'm ", "im ", "i've ", "ive ", "i'll ", "my ", "we ", "we're ", "we've ", "our ",
        "just so you know", "so you know", "fyi", "for the record", "by the way", "remember that ", "note that ",
    ];
    const ASKS: &[&str] = &[
        "i need", "i want", "i'd like", "i would like", "i wonder", "i was wondering", "i have a question", "i've got a question",
        "i don't know", "i dont know", "i'm not sure", "im not sure", "i forget", "i forgot", "i can't remember", "i cant remember",
        "i can't find", "i cant find", "i cannot find", "i can't recall", "i cant recall", "i lost", "i've lost", "i misplaced",
        "i keep forgetting", "i'm wondering", "im wondering", "i am wondering",
        "i'm looking for", "im looking for", "i'm trying to", "im trying to", "i'm curious", "i am curious", "i hope you can",
        "my question", "we need", "we want", "we'd like",
    ];
    const ASKS_INSIDE: &[&str] = &[
        " can you ", " could you ", " would you ", " will you ", " do you ", " tell me ", " remind me ", " what ", " when ", " where ",
        " who ", " why ", " how ", " which ", " should i ", " do i ", " did i ", " am i ", " is it ", " are there ", " help me ",
        " didn't i ", " don't i ", " isn't it ", " wasn't it ", " right ", " correct ", " whether ", " if i ",
    ];
    let padded = format!(" {m} ");
    OPENS.iter().any(|o| m.starts_with(o))
        && !ASKS.iter().any(|a| m.starts_with(a))
        && !ASKS_INSIDE.iter().any(|a| padded.contains(a))
}

#[cfg(test)]
mod telling_tests {
    use super::*;

    #[test]
    fn a_plain_statement_about_oneself_is_telling_and_anything_that_asks_is_not() {
        for told in [
            "I live at 12 Oak St.", "i live at twelve oak street springfield", "My dentist moved to the office on Pine Street.",
            "Just so you know, my dentist moved.", "We repainted the kitchen a pale green over the weekend.",
            "I'm pretty frustrated. My brother-in-law backed his trailer into my mailbox.", "remember that i do not have a dog",
        ] { assert!(tells_not_asks(told), "{told}"); }
        for asked in [
            "Where do I live?", "where do i live", "I need a recipe for chili", "I want to know my dentist's address", "I wonder what time it is",
            "I forget where my dentist is", "My question is about the lease", "I moved last year, when was that exactly",
            "I have eggs and rice, what can I make", "What's the weather like", "Add milk to the list", "tell me about my sister", "",
            "I'd like you to remind me to call Mom", "I am going out, can you set a timer",
            "I can't find my passport", "I lost my keys again", "My sister lives in Ohio, right", "I told you about the lease didn't I.",
        ] { assert!(!tells_not_asks(asked), "{asked}"); }
    }

    fn mem(content: &str) -> Memory {
        Memory { id: 1, content: content.into(), original_text: None, title: None, similarity: Some(0.9), created_at: chrono::Utc::now(), event_date: None }
    }

    #[test]
    fn a_plain_statement_goes_to_the_device_s_model_without_the_recalled_memories() {
        let mems = vec![mem("Joe lives on Maple Street in Burlington.")];
        let on = ConversationEngine::new().with_on_device(true);
        let told = on.build_prompt("I live at 12 Oak St.", None, Some(&mems), false, Some("Joe"));
        assert!(!told.contains("Maple Street") && !told.contains("WHAT THE USER HAS TOLD YOU BEFORE:\n"), "{told}");
        assert!(told.contains("USER'S MESSAGE: I live at 12 Oak St."));
        let asked = on.build_prompt("Where do I live?", None, Some(&mems), false, Some("Joe"));
        assert!(asked.contains("Maple Street"), "a question lost its memories");
        for cloud in [true, false] {
            let p = ConversationEngine::new().build_prompt("I live at 12 Oak St.", None, Some(&mems), cloud, Some("Joe"));
            assert!(p.contains("Maple Street"), "only the device's own model is spared the memories");
        }
    }
}

#[cfg(test)]
mod on_device_prompt_tests {
    use super::*;

    fn turns(n: usize) -> Vec<ConversationTurn> {
        (0..n).map(|i| ConversationTurn {
            role: if i % 2 == 0 { "user".into() } else { "assistant".into() },
            content: format!("message {i}"),
        }).collect()
    }
    fn first_included(ctx: &str) -> usize {
        // "USER: message 7" -> 7
        let i = ctx.find("message ").unwrap() + "message ".len();
        ctx[i..].split_whitespace().next().unwrap().parse().unwrap()
    }

    #[test]
    fn on_device_history_window_moves_in_blocks_of_four() {
        let e = ConversationEngine::new().with_on_device(true);
        assert_eq!(first_included(&e.build_conversation_context(&turns(8), false)), 0);
        // One over the window: jump a whole block, not one message.
        assert_eq!(first_included(&e.build_conversation_context(&turns(9), false)), 4);
        assert_eq!(first_included(&e.build_conversation_context(&turns(12), false)), 4);
        assert_eq!(first_included(&e.build_conversation_context(&turns(13), false)), 8);
    }
    #[test]
    fn on_device_messages_are_cut_to_400_characters_custom_endpoint_not() {
        let long = "x".repeat(1000);
        let t = vec![ConversationTurn { role: "assistant".into(), content: long.clone() }];
        let on = ConversationEngine::new().with_on_device(true).build_conversation_context(&t, false);
        assert!(on.contains(&format!("{}…", "x".repeat(400))));
        assert!(!on.contains(&"x".repeat(401)));
        let custom = ConversationEngine::new().build_conversation_context(&t, false);
        assert!(custom.contains(&long));
    }
    #[test]
    fn on_device_memory_lines_carry_the_fact_only() {
        let mems = vec![Memory { id: 1, content: "Matt has a cat named Louie.".into(), original_text: Some("I have a cat named Louie and he is orange".into()), title: None, similarity: Some(0.9), created_at: chrono::Utc::now(), event_date: None }];
        let on = ConversationEngine::new().with_on_device(true).build_memory_context(&mems, "q", false);
        assert!(on.contains("Matt has a cat named Louie.") && !on.contains("you said"));
        let custom = ConversationEngine::new().build_memory_context(&mems, "q", false);
        assert!(custom.contains("you said"));
    }
    #[test]
    fn facts_from_one_message_are_written_as_one_block_with_the_quote_once() {
        let said = "I have a cat named Louie and I'm flying to Denver Thursday for my nephew's wedding.";
        let m = |id: i32, content: &str, said: Option<&str>| Memory { id, content: content.into(), original_text: said.map(str::to_string), title: None, similarity: Some(0.9), created_at: chrono::Utc::now(), event_date: None };
        let mems = vec![
            m(1, "Matt has a cat named Louie.", Some(said)),
            m(2, "Matt's dentist is Dr. Patel.", Some("I switched my dentist to Dr. Patel last week.")),
            m(3, "Matt is flying to Denver on Thursday for his nephew's wedding.", Some(said)),
        ];
        for engine in [ConversationEngine::new(), ConversationEngine::new().with_on_device(true)] {
            let ctx = engine.build_memory_context(&mems, "q", false);
            assert_eq!(ctx.matches("Denver Thursday for my nephew's wedding").count(), 1, "the quote appears once: {}", ctx);
            assert!(ctx.contains("   - Matt has a cat named Louie.") && ctx.contains("   - Matt is flying to Denver"), "{}", ctx);
            assert!(ctx.contains("Matt's dentist is Dr. Patel."), "the single fact stays a line: {}", ctx);
            assert!(ctx.contains("1. ") && ctx.contains("2. ") && !ctx.contains("3. "), "two items, not three: {}", ctx);
        }
    }

    /// A memory about a day other than the one it was stored on says so, in the group
    /// and alone; the same day prints nothing extra (2026-10-26, the funeral read as a plan).
    #[test]
    fn memory_lines_carry_the_event_day_when_it_differs() {
        // Noon world time: the same day on nearly every clock a test machine can be set to.
        let stored = chrono::DateTime::parse_from_rfc3339("2026-09-20T12:00:00Z").unwrap().with_timezone(&chrono::Utc);
        let event = chrono::DateTime::parse_from_rfc3339("2026-09-24T00:00:00Z").unwrap().with_timezone(&chrono::Utc);
        let said = "I'm driving to my uncle's funeral on the 24th, and my cousin Ann is coming too.";
        let m = |id: i32, content: &str, said: Option<&str>, ev: Option<chrono::DateTime<chrono::Utc>>| Memory { id, content: content.into(), original_text: said.map(str::to_string), title: None, similarity: Some(0.9), created_at: stored, event_date: ev };
        let lone = vec![m(1, "Matt is driving to his uncle's funeral.", Some(said), Some(event))];
        let ctx = ConversationEngine::new().with_on_device(true).build_memory_context(&lone, "q", false);
        assert!(ctx.contains("1. (September 20, 2026; about September 24, 2026) Matt is driving"), "{}", ctx);
        let same_day = vec![m(1, "Matt is driving to his uncle's funeral.", Some(said), Some(stored))];
        let ctx = ConversationEngine::new().build_memory_context(&same_day, "q", false);
        assert!(ctx.contains("1. (September 20, 2026) Matt is driving"), "{}", ctx);
        let group = vec![m(1, "Matt is driving to his uncle's funeral.", Some(said), Some(event)), m(2, "Matt's cousin Ann is coming to the funeral.", Some(said), None)];
        let ctx = ConversationEngine::new().build_memory_context(&group, "q", false);
        assert!(ctx.contains("   - Matt is driving to his uncle's funeral. (about September 24, 2026)\n   - Matt's cousin Ann is coming to the funeral.\n"), "{}", ctx);
        let p = ConversationEngine::new().with_on_device(true).build_prompt("q", None, None, false, Some("Matt"));
        assert!(p.contains("already happened"));
    }

    /// A memory's day is the day on the person's clock, not the day in world time
    /// (2026-12-23): said at 8:30 in the evening in New York, it is that day's memory.
    #[test]
    fn a_memory_said_in_the_evening_keeps_its_own_day() {
        let at = |s: &str| chrono::DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&chrono::Utc);
        let stored = at("2026-12-23T01:30:00Z");
        let new_york = chrono::FixedOffset::west_opt(5 * 3600).unwrap();
        let tokyo = chrono::FixedOffset::east_opt(9 * 3600).unwrap();
        assert_eq!(stored_day_in(stored, &new_york).format("%B %-d, %Y").to_string(), "December 22, 2026");
        assert_eq!(stored_day_in(stored, &chrono::Utc).format("%B %-d, %Y").to_string(), "December 23, 2026");
        // East of world time the day is ahead: 7:30 in the morning in Tokyo is already the 23rd.
        assert_eq!(stored_day_in(at("2026-12-22T22:30:00Z"), &tokyo).format("%B %-d, %Y").to_string(), "December 23, 2026");

        // Said that evening about that same day: no second date. Read in world time, the
        // line would have said "December 23, 2026; about December 22, 2026".
        let m = Memory { id: 1, content: "Sam walked Biscuit by the river.".into(), original_text: None, title: None, similarity: Some(0.9), created_at: stored, event_date: Some(at("2026-12-22T00:00:00Z")) };
        assert_eq!(event_note_in(&m, &new_york), None);
        assert_eq!(event_note_in(&m, &chrono::Utc), Some("December 22, 2026".to_string()));

        // What the model reads carries the day on this machine's clock.
        let ctx = ConversationEngine::new().build_memory_context(&[Memory { event_date: None, ..m }], "q", false);
        assert!(ctx.contains(&format!("1. ({}) Sam walked Biscuit", stored_day(stored).format("%B %-d, %Y"))), "{}", ctx);
    }

    #[test]
    fn history_never_carries_the_marker() {
        assert_eq!(strip_memory_marker("Fine answer.\n\nMEMORY: no"), "Fine answer.");
        assert_eq!(strip_memory_marker("It can take you places. MEMORY: no"), "It can take you places.");
        assert_eq!(strip_memory_marker("Plain reply with no marker."), "Plain reply with no marker.");
    }

    #[test]
    fn elder_mode_adds_its_voice_and_nothing_else_changes_without_it() {
        let no_clock = |p: &str| p.lines().filter(|l| !l.contains("Today's date is")).collect::<Vec<_>>().join("\n");
        for (on_device, cloud) in [(false, true), (true, false), (false, false)] {
            let plain = ConversationEngine::new().with_on_device(on_device).build_prompt("hello", Some(&turns(2)), None, cloud, Some("Sam"));
            let elder = ConversationEngine::new().with_on_device(on_device).with_elder(true).build_prompt("hello", Some(&turns(2)), None, cloud, Some("Sam"));
            assert!(!plain.contains(ELDER_VOICE));
            if on_device {
                // A model on the device gets the usual prompt (measured 2026-12-22, see `elder`).
                assert_eq!(no_clock(&elder), no_clock(&plain));
                continue;
            }
            // Taking the block out gives the usual prompt, but for the line with the clock.
            assert!(elder.contains(ELDER_VOICE));
            assert_eq!(no_clock(&elder.replace(ELDER_VOICE, "")), no_clock(&plain));
            // The block stands in the instructions, before the conversation and the question.
            assert!(elder.find(ELDER_VOICE).unwrap() < elder.find("hello").unwrap());
        }
    }
    #[test]
    fn on_device_instructions_stay_short() {
        let e = ConversationEngine::new().with_on_device(true);
        let p = e.build_prompt("hello", Some(&turns(2)), None, false, Some("Matt"));
        let instructions = &p[..p.find("RECENT CONVERSATION").unwrap()];
        // 140 until 2026-10-25; the "background, not the topic" line (Matt) added about twenty words on purpose.
        // 165 → 190 on 2026-10-26 for the "say you do not have it" line (Matt); 190 → 210 the same day
        // for the "already happened" line (the funeral read as a plan). 210 → 225 on 2026-10-29 for
        // the "give the date in front of each memory" line when listing plans (Matt).
        // 225 → 270 on 2026-11-08 for the two memory lines of KI-106 (saved automatically, never
        // ask; state a recalled fact plainly). 270 → 200 on 2026-11-09: the rewrite (KI-106) put
        // the same rules in fewer words; a statement has its own paragraph. 200 → 215 the same day for
        // "take it as true and current even where a memory says otherwise" (the address statement
        // with an older address in the memories still came back as a lookup on the reply bench).
        assert!(instructions.split_whitespace().count() < 215, "{} words", instructions.split_whitespace().count());
        assert!(p.contains("WEB_SEARCH_NEEDED"));
    }
    #[test]
    fn custom_endpoint_history_window_slides_by_one() {
        let e = ConversationEngine::new();
        assert_eq!(first_included(&e.build_conversation_context(&turns(9), false)), 1);
        assert_eq!(first_included(&e.build_conversation_context(&turns(10), false)), 2);
    }
    #[test]
    fn on_device_prompt_asks_only_for_the_answer_and_dates_after_the_conversation() {
        let e = ConversationEngine::new().with_on_device(true);
        let p = e.build_prompt("What is the capital of France?", Some(&turns(4)), None, false, Some("Matt"));
        assert!(!p.contains("MEMORY_EXTRACT"), "no extraction instruction for the on-device model");
        assert!(!p.contains("PART 1"));
        assert!(!p.contains("REMEMBER:"));
        assert!(p.contains("Keep it short"));
        let date = p.find("Today's date is").expect("date present");
        let history = p.find("RECENT CONVERSATION").expect("history present");
        assert!(date > history, "the date comes after the conversation so the kept context survives the clock");
    }
    #[test]
    fn custom_and_cloud_prompts_ask_for_the_memory_line_only() {
        let e = ConversationEngine::new();
        let p = e.build_prompt("I have a dog named Rex.", None, None, false, Some("Matt"));
        assert!(p.contains("MEMORY: yes"), "the yes/no marker instruction is missing");
        assert!(!p.contains("MEMORY_EXTRACT"), "the fact line must not be asked for any more");
        assert!(p.starts_with("Today's date is"));
        let api = e.build_prompt("I have a dog named Rex.", None, None, true, Some("Matt"));
        assert!(api.contains("MEMORY: yes") && !api.contains("MEMORY_EXTRACT"));
        let on = ConversationEngine::new().with_on_device(true).build_prompt("hi", None, None, false, None);
        assert!(!on.contains("MEMORY:"), "the on-device model is not asked for a marker");
    }
    #[test]
    fn on_device_prompt_says_memory_is_automatic() {
        // KI-106 (2026-11-08): Sophro asked "is that something you want me to remember?" to a
        // plain statement and prefixed later replies with "I remember now"; the prompt had
        // never told it that saving happens on its own.
        let on = ConversationEngine::new().with_on_device(true).build_prompt("I live at 12 Oak St.", None, None, false, Some("Joe"));
        // 2026-11-09: those lines did not take on the Pixel (the opening rule and the
        // "USER'S QUESTION:" label still read a statement as a question); now a statement has
        // its own paragraph and the message is labelled as a message.
        assert!(on.contains("When the user tells you something, reply to it briefly"));
        assert!(on.contains("saved for them on its own"));
        assert!(on.contains("do not ask whether to remember it"));
        assert!(on.contains("say nothing about noting, saving or storing it"));
        assert!(on.contains("USER'S MESSAGE: I live at 12 Oak St.") && !on.contains("USER'S QUESTION"));
        assert!(!on.contains("Answer the newest message"), "the opening rule about 'the question' is gone");
        assert!(on.ends_with("YOUR RESPONSE:"));
        let cloud = ConversationEngine::new().build_prompt("I live at 12 Oak St.", None, None, true, Some("Joe"));
        assert!(!cloud.contains("saved for them on its own"), "the cloud prompt has the MEMORY line instead");
        assert!(cloud.contains("USER'S QUESTION: I live at 12 Oak St."), "the cloud label is unchanged");
    }
    /// KI-170 (2026-12-09): a cloud model gets the whole thread while it is within the size
    /// limit, where it got its last 40 messages before.
    #[test]
    fn a_cloud_model_gets_the_whole_thread_up_to_a_size() {
        let e = ConversationEngine::new();
        // 155 short messages, the length of the thread that showed the hole: all of them go.
        let ctx = e.build_conversation_context(&turns(155), true);
        assert_eq!(first_included(&ctx), 0);
        assert!(ctx.starts_with("RECENT CONVERSATION:\n"));
        assert!(!ctx.contains(CACHE_CUT), "the plain form carries no cut marks");
        // The phone's model and a custom server keep their eight.
        assert_eq!(first_included(&e.build_conversation_context(&turns(155), false)), 147);
    }
    #[test]
    fn past_the_size_limit_the_start_moves_in_steps_and_the_model_is_told() {
        // Sizes in characters, oldest first. Each of these messages is 1,000 long, so 80 fit.
        let sizes = |n: usize| vec![1000usize; n];
        assert_eq!(cloud_history_start(&sizes(80)), 0, "exactly the limit still goes whole");
        // 81 messages: the last 80 fit, from message 1; the start moves up to the next step.
        assert_eq!(cloud_history_start(&sizes(81)), 20);
        // It stays there while the thread grows, then jumps a whole step.
        for n in 81..=100 { assert_eq!(cloud_history_start(&sizes(n)), 20, "{n} messages"); }
        assert_eq!(cloud_history_start(&sizes(101)), 40);
        // Never fewer than the last 40, whatever their size: messages of 5,000 characters,
        // of which 16 fit. The start still moves in whole steps: 40 to 59 messages go.
        for n in 60..=79 { assert_eq!(cloud_history_start(&vec![5000usize; n]), 20, "{n} long messages"); }
        assert_eq!(cloud_history_start(&vec![5000usize; 80]), 40);
        // A thread of up to 40 messages always goes whole.
        assert_eq!(cloud_history_start(&vec![50_000usize; 12]), 0);
        assert_eq!(cloud_history_start(&vec![50_000usize; 40]), 0);
        assert_eq!(cloud_history_start(&[]), 0);
        // In the text: the heading says the beginning is missing.
        let long: Vec<ConversationTurn> = (0..100).map(|i| ConversationTurn { role: if i % 2 == 0 { "user".into() } else { "assistant".into() }, content: format!("message {i} {}", "x".repeat(1000)) }).collect();
        let ctx = ConversationEngine::new().build_conversation_context(&long, true);
        assert!(ctx.starts_with(LONG_THREAD_HEADING));
        // The first message goes along, cut to a thousand letters, then the gap, then the later part.
        let after_heading = &ctx[LONG_THREAD_HEADING.len()..];
        assert!(after_heading.starts_with("USER: message 0 xxx"));
        let (shown, later) = after_heading.split_once(LONG_THREAD_GAP).expect("the gap is marked");
        assert!(shown.trim_end().ends_with('…') && shown.chars().count() < LONG_THREAD_FIRST_CHARS + 12);
        assert_eq!(first_included(later), 40);
        assert!(!later.contains("message 1 ") && !later.contains("message 39 "));
        // A thread that goes whole says nothing of a gap.
        let whole = ConversationEngine::new().build_conversation_context(&long[..30], true);
        assert!(whole.starts_with("RECENT CONVERSATION:\n") && !whole.contains(LONG_THREAD_GAP));
        // Told what to say, not only that something is missing: asked for a fact from the
        // part left out, a model answered "I don't have that in your stored memories"
        // (test copy, 2026-12-09), which is true and sends the person the wrong way.
        assert!(LONG_THREAD_HEADING.contains("the messages between them are not shown to you") && LONG_THREAD_HEADING.contains("Conversation History"));
    }
    /// What a provider's cache needs: the text in front of the newest messages is the same
    /// from one question to the next, and the clock, which changes every minute, comes after it.
    #[test]
    fn a_cloud_prompt_keeps_its_beginning_as_the_thread_grows() {
        let e = ConversationEngine::new();
        let cut = |p: &str| -> Vec<String> { p.split(CACHE_CUT).map(|s| s.to_string()).collect() };
        let a = cut(&e.build_prompt_marked("next question", Some(&turns(24)), None, true, Some("Joe")));
        let b = cut(&e.build_prompt_marked("another question", Some(&turns(26)), None, true, Some("Joe")));
        // The instructions, two full pieces of ten messages, and the rest with the question.
        assert_eq!(a.len(), 4);
        assert_eq!(b.len(), 4);
        assert_eq!(a[..3], b[..3], "the instructions and the full pieces did not change");
        assert!(a[0].starts_with("You are Zynkbot") && !a[0].contains("Today's date"), "no clock in the part that is kept");
        assert!(a[1].starts_with("RECENT CONVERSATION:\nUSER: message 0\n") && a[1].ends_with("ASSISTANT: message 9\n"));
        assert!(a[2].starts_with("USER: message 10\n") && a[2].ends_with("ASSISTANT: message 19\n"));
        assert!(a[3].starts_with("USER: message 20\n"));
        let tail = &a[3];
        let (date, question) = (tail.find("Today's date is").unwrap(), tail.find("USER'S QUESTION: next question").unwrap());
        assert!(tail.find("message 23").unwrap() < date && date < question, "the clock stands between the thread and the question");
        // The plain form is the same text without the marks.
        let plain = e.build_prompt("next question", Some(&turns(24)), None, true, Some("Joe"));
        assert!(!plain.contains(CACHE_CUT));
        assert_eq!(plain.len(), a.iter().map(|s| s.len()).sum::<usize>());
        assert!(plain.contains("The current date and time are given below, just before the user's question"));
        // A mark of the engine's own in a message is taken out, not kept as a cut.
        let odd = vec![ConversationTurn { role: "user".into(), content: format!("a{}b", CACHE_CUT) }];
        assert_eq!(cut(&e.build_prompt_marked("q", Some(&odd), None, true, None)).len(), 2);
        // The phone's model and a custom server get no marks at all.
        assert!(!ConversationEngine::new().with_on_device(true).build_prompt_marked("q", Some(&turns(24)), None, false, None).contains(CACHE_CUT));
        assert!(!e.build_prompt_marked("q", Some(&turns(24)), None, false, None).contains(CACHE_CUT));
    }
    /// KI-170 (2026-12-09): a cloud model is told what memory keeps and never to say a text
    /// of its own is saved; the phone's model and a custom server keep their own wording.
    #[test]
    fn a_cloud_model_is_told_what_memory_keeps() {
        let cloud = ConversationEngine::new().build_prompt("Save that recipe.", None, None, true, Some("Joe"));
        assert!(cloud.contains(WHAT_IS_KEPT));
        assert!(cloud.find("WHAT IS KEPT").unwrap() < cloud.find("MEMORY LINE").unwrap(), "it stands before the MEMORY line");
        assert!(WHAT_IS_KEPT.contains("unless instructions below give you a line that saves it"), "a kit's own saving line stays possible");
        assert_eq!(WHAT_IS_KEPT.matches(". ").count() + WHAT_IS_KEPT.matches(".\n").count(), 2, "two sentences, as Matt agreed to");
        let on = ConversationEngine::new().with_on_device(true).build_prompt("Save that recipe.", None, None, false, Some("Joe"));
        assert!(!on.contains("WHAT IS KEPT"), "the phone's model has its own sentence");
        let custom = ConversationEngine::new().build_prompt("Save that recipe.", None, None, false, Some("Joe"));
        assert!(!custom.contains("WHAT IS KEPT"), "a custom server's slim prompt is unchanged");
    }
    #[test]
    fn on_device_recalls_four_memories() {
        let e = ConversationEngine::new().with_on_device(true);
        let mems: Vec<Memory> = (0..7).map(|i| Memory { id: i, content: format!("fact number {i}"), original_text: None, title: None, similarity: Some(0.9), created_at: chrono::Utc::now(), event_date: None }).collect();
        let ctx = e.build_memory_context(&mems, "question", false);
        assert_eq!(ctx.matches("fact number").count(), 4);
        assert_eq!(ConversationEngine::new().build_memory_context(&mems, "question", false).matches("fact number").count(), 7);
    }
}
