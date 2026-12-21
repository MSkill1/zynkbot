// Zynkbot Tauri Backend
// Uses Candle for ML (pure Rust, no ONNX conflicts)

// Every println!/eprintln! in this crate also lands in an in-memory ring buffer
// so "Report a problem" can attach the last few hundred lines. Defined before
// the module declarations so the shadow applies crate-wide. See app_log.rs.
macro_rules! println {
    () => { $crate::app_log::line(String::new()) };
    ($($arg:tt)*) => { $crate::app_log::line(format!($($arg)*)) };
}
macro_rules! eprintln {
    () => { $crate::app_log::err_line(String::new()) };
    ($($arg:tt)*) => { $crate::app_log::err_line(format!($($arg)*)) };
}

// Module declarations
pub mod app_log;            // In-memory log tail for bug reports, and the on-disk log
pub mod env_file;           // The .env settings file: quoting, tolerant loading (KI-083)
pub mod wake_profile;       // The taught wake-word voice profile: synced and backed up like a key (2026-11-03)
#[cfg(test)]
mod sync_harness_tests; // two-peer ZynkSync harness (docs/TESTING.md)
#[cfg(test)]
mod chat_harness_tests; // the chat path end to end against a pretend model
#[cfg(test)]
mod memory_bench; // which model makes the right memories: labs/memory_bench
#[cfg(test)]
mod recall_bench; // does recall find the right memory: labs/recall_bench
#[cfg(test)]
mod reply_bench; // does the phone's prompt make the model answer well: labs/reply_bench
#[cfg(test)]
mod finetune_export; // the app's own prompts as training input: labs/finetune
#[cfg(test)]
mod memory_refactor; // one-off: old composite memories into facts (2026-10-25)

/// Seconds and RMS level (0..1) of a 16-bit mono 16 kHz WAV as the page encodes it.
fn wav_duration_and_rms(wav: &[u8]) -> (f32, f32) {
    if wav.len() <= 44 { return (0.0, 0.0); }
    let pcm = &wav[44..];
    let n = pcm.len() / 2;
    if n == 0 { return (0.0, 0.0); }
    let mut sum = 0f64;
    for s in pcm.chunks_exact(2) {
        let v = i16::from_le_bytes([s[0], s[1]]) as f64 / 32768.0;
        sum += v * v;
    }
    (n as f32 / 16000.0, (sum / n as f64).sqrt() as f32)
}

/// What Whisper says when it hears nothing.
/// OpenAI's transcription model for dictation on every platform (the phone's
/// OpenAiDictation.kt names the same one).
pub const DICTATION_MODEL: &str = "gpt-4o-mini-transcribe";

fn whisper_silence_phrase(t: &str) -> bool {
    let w: String = t.to_lowercase().chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect();
    let w = w.split_whitespace().collect::<Vec<_>>().join(" ");
    matches!(w.as_str(), "thank you" | "thanks" | "thank you for watching" | "thanks for watching" | "bye" | "bye bye" | "goodbye" | "you" | "okay" | "ok" | "hmm" | "mm" | "uh" | "so" | "the" | "yeah" | "subtitles by the amaraorg community" | "thank you very much")
}

#[cfg(test)]
mod dictation_guard_tests {
    #[test]
    fn silence_phrases_and_short_wavs() {
        assert!(super::whisper_silence_phrase("Thank you."));
        assert!(super::whisper_silence_phrase("Bye!"));
        assert!(!super::whisper_silence_phrase("Thank you for the recipe, it worked."));
        let mut wav = vec![0u8; 44];
        wav.extend(std::iter::repeat(0u8).take(16000 * 2 / 2)); // 0.5 s of silence
        let (s, r) = super::wav_duration_and_rms(&wav);
        assert!((s - 0.5).abs() < 0.01 && r == 0.0);
    }
}
pub mod memory_prompts; // the memory pipeline's prompts in one place (2026-10-24)
pub mod memory_jobs;    // the memory job queue: one worker, oldest first, nothing lost (2026-10-24)
pub mod usage_log;      // what the cloud models cost: counts per day, provider and model (2026-12-09)
#[cfg(test)]
mod sync_outbox_tests; // the outbox triggers (migration 0013)
pub mod memory_extras;      // event date / namespace / tags / tone / entities from the decision call
pub mod memory_checks;      // a short memory that only points at something, a near copy: neither is written (2026-12-20)
pub mod einstein_demo;      // the Einstein demo set, written the way the memory system writes (2026-11-03)
pub mod pair_exchange;      // pairing without sending the code: SPAKE2, then sealed messages (2026-12-10)
pub mod commands;           // Tauri command handlers (extracted from lib.rs)
pub mod safety_classifier;  // TinyBERT toxicity classifier (Candle-based)
mod containment;  // Safety enforcement using toxic-bert + OpenAI API for Child mode
mod nlp_enhancer;
mod memory;
mod question_extractor;
mod llm;
mod conversation_engine;
mod zynksync;  // Phase 9: Device-to-device memory synchronization
mod user_identity;  // User and device identity management
mod zchat;  // Device-to-device messaging
mod zynklink;  // Device-to-device file sharing
mod web_search;  // DuckDuckGo web search
mod weather;     // weather questions answered from Open-Meteo before any model call (2026-10-25)
mod clock;       // the time and the date answered from the device's clock before any model call (2026-12-09)
mod knowledge_base;  // External reference document system
mod kb_rag;  // Knowledge Base RAG: Document chunking, indexing, semantic search
mod kb_prompt;  // Wording of the KB prompt block by search outcome (found / weak / nothing)
mod word_docs;  // .docx and .doc text for the Knowledge Base and attachments (2026-10-27)
mod web_read;   // a page the user points at, read for the prompt (2026-10-27)
mod conversation_history;  // Persistent conversation log with full-text search
mod seal;  // a seal the user makes: one thread as a signed file (2026-10-27)
mod chat_modes;  // a mode's block in front of the prompt (2026-10-28)
pub mod kits;
// opt-in kits: a block in front of the prompt, items as memories (2026-11-27)
pub mod thread_names;  // a thread names itself, by the local model (2026-12-07)
pub mod thread_pictures; // pictures kept on this device for the five threads last written to (2026-12-09)
pub mod diet;  // the Diet snap-in's engine: food table lookup and the dated food log (2026-12-06)
pub mod diet_online;  // packaged foods from Open Food Facts, only with the snap-in's tick box on (2026-12-06)
pub mod documents;  // a reply saved as a document, by button or by asking (2026-12-06)
pub mod scanner;  // the Scanner kit: names kept for barcodes the food database does not have (2026-12-06)
pub mod meals;  // the Kitchen kit: dishes made, how each went, what to change next time (2026-12-06)
pub mod dinner_ideas;  // the Kitchen kit: "Something else" after a dinner suggestion, from a list the app keeps (2026-12-17)
pub mod prep;  // the Kitchen kit: meal prep, one dish cooked in a large batch and frozen (2026-12-18)
pub mod freezer;  // the Kitchen kit's freezer: each thing with a count (2026-12-08)
pub mod recipes;  // the Kitchen kit's recipes: a reply kept whole, by asking or in the window (2026-12-09)
pub mod ensemble;
pub mod todo;  // Ensemble mode: who answered, who declined, who writes the combined answer (2026-12-06)
pub mod sync_outbox;  // the ZynkSync outbox: drain and receive (step 2)
mod db;  // Database connection pool
mod tls; // TLS certificate management for ZynkSync/ZynkLink/ZChat
mod transport; // shared peer-to-peer layer: identity, server, pinned client, registry (SDK Core)
pub mod voice_prefs; // hands-free settings mirrored for the native path
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod vosk_desktop; // Offline dictation on Linux and Windows desktop (cpal + vosk)
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod openai_realtime; // Live dictation text from OpenAI's Realtime transcription session (2026-10-28)
pub mod response_sink; // Where a chat response goes as it streams (Tauri today, native JNI later)
pub mod stop;  // Stop, turn by turn: the device's model stops too (2026-12-18)
#[cfg(target_os = "android")]
mod android_jni; // ZynkCore JNI door: run the chat core natively from Kotlin

use serde::{Deserialize, Serialize};
// use chrono::Utc;  // Unused - commented out

/// Global cancellation flag for the current LLM generation.
/// Set to true by the `cancel_generation` Tauri command; checked at the top of
/// each streaming loop iteration in llm/openai.rs and llm/anthropic.rs.
/// Reset to false at the start of every new send_message_with_memory call.
pub static GENERATION_CANCELLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The product's name, spelled right wherever text enters the app (Matt, 2026-12-06: "if
/// people start copy and pasting out of the app ... we want them to be spelling it
/// correctly"; he dictates into Zynkbot to have text corrected before it goes anywhere
/// else). Speech-to-text writes Zincbot, Zinkbot, Zyncbot, ZingBot, Sinkbot, "Zinc bot",
/// and people type ZynkBot or "Zynk bot". Until this date an exact list of sixteen forms
/// was replaced, lowercase forms became "zynkbot", and "ZingBot", "Zync bot" and "ZynkBot"
/// went through as they were.
///
/// Every such form becomes "Zynkbot"; "ZynkSync", "ZynkLink" and "Hey Zynk" likewise. Left
/// alone: the right spelling, the all-lowercase one-word forms (addresses and file names:
/// github.com/MSkill1/zynkbot, zynksync.rs), and the word "zinc" by itself. Mirrored for the
/// page in src/brandName.js; the two are tested on the same sentences.
pub(crate) fn normalize_brand_names(text: String) -> String { fix_name(&text, false) }

/// For words that came from a speech recognizer, which also writes "sync bot" for the name.
/// In typed text those two words are left alone unless written as a name (SyncBot, Sync Bot).
pub(crate) fn normalize_dictated(text: String) -> String { fix_name(&text, true) }

fn fix_name(text: &str, dictated: bool) -> String {
    use once_cell::sync::Lazy;
    use regex::{Captures, Regex};
    static BOT: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\b(?:zynk|zinc|zink|zync|zing|sink)[ -]?bot(s|['’]s)?\b").unwrap());
    static SYNC_NAMED: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(?:[Ss]ync[Bb]ot|Sync Bot)(s|['’]s)?\b").unwrap());
    static SYNC_SPOKEN: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\bsync[ -]?bot(s|['’]s)?\b").unwrap());
    static PART: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\b(?:zynk|zinc|zink|zync)[ -]?(sync|link)\b").unwrap());
    static HEY: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\b(hey,? )(?:zinc|zink|zync)\b").unwrap());
    let suffix = |c: &Captures| c.get(1).map(|m| m.as_str().to_string()).unwrap_or_default();
    let bot = |c: &Captures| {
        let whole = &c[0];
        let stem = &whole[..whole.len() - suffix(c).len()];
        if stem == "zynkbot" || stem == "Zynkbot" { whole.to_string() } else { format!("Zynkbot{}", suffix(c)) }
    };
    let mut out = BOT.replace_all(text, bot).into_owned();
    let named = |c: &Captures| format!("Zynkbot{}", suffix(c));
    out = if dictated { SYNC_SPOKEN.replace_all(&out, named).into_owned() } else { SYNC_NAMED.replace_all(&out, named).into_owned() };
    out = PART.replace_all(&out, |c: &Captures| {
        let whole = &c[0];
        if whole == "zynksync" || whole == "zynklink" { return whole.to_string(); }
        if c[1].eq_ignore_ascii_case("sync") { "ZynkSync".to_string() } else { "ZynkLink".to_string() }
    }).into_owned();
    HEY.replace_all(&out, |c: &Captures| format!("{}Zynk", &c[1])).into_owned()
}

/// The sentences the page's copy of the rule (src/brandName.test.js) is held to as well.
#[cfg(test)]
mod brand_name_tests {
    use super::{normalize_brand_names as typed, normalize_dictated as spoken};

    #[test]
    fn every_misheard_or_mistyped_form_becomes_the_name() {
        for wrong in ["Zincbot", "zincbot", "ZincBot", "Zinc bot", "zinc bot", "Zinkbot", "ZinkBot", "Zink Bot", "Zyncbot", "ZyncBot", "Zync bot",
                      "ZingBot", "Zing bot", "Sinkbot", "sink bot", "ZynkBot", "Zynk bot", "Zynk-bot", "ZYNKBOT", "SyncBot", "Sync Bot", "Syncbot"] {
            assert_eq!(typed(format!("I could submit {} to it.", wrong)), "I could submit Zynkbot to it.", "{}", wrong);
        }
        assert_eq!(typed("ZyncBot's memory, and two Zinkbots".into()), "Zynkbot's memory, and two Zynkbots");
        assert_eq!(typed("pair with zinc sync, then Zink Link; say hey zinc or Hey, Zync".into()), "pair with ZynkSync, then ZynkLink; say hey Zynk or Hey, Zynk");
    }

    #[test]
    fn what_is_right_or_is_something_else_is_left_alone() {
        for same in ["Zynkbot remembers.", "https://github.com/MSkill1/zynkbot/releases", "zynkbot_rust/src-tauri", "logs/zynkbot.log", "see zynksync.rs and zynklink",
                     "ZynkSync and ZynkLink", "Hey Zynk, what time is it", "How much zinc is in oysters?", "the kitchen sink both ways", "a zinc bottle", "I wrote a sync bot for Discord"] {
            assert_eq!(typed(same.to_string()), same);
        }
    }

    #[test]
    fn spoken_words_also_give_up_sync_bot() {
        assert_eq!(spoken("tell people about sync bot today".into()), "tell people about Zynkbot today");
        assert_eq!(spoken("the sync both ways".into()), "the sync both ways");
    }
}

pub fn blob_to_f32(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

/// Extract full name, preferred name, and age from a free-text onboarding response.
/// Tries specific patterns first, falls back to first two-word capitalized sequence.
pub(crate) fn extract_names_from_response(response: &str) -> (Option<String>, Option<String>, Option<u32>) {
    use regex::Regex;

    // Preferred name: look for explicit "go by", "call me", etc.
    let preferred_patterns = [
        r"(?:go by|call me|prefer(?:red)?(?:\s+name)?(?:\s+is)?|nickname(?:\s+is)?|known as)\s+([A-Z][a-z]{1,})",
        r"(?i)(?:go by|call me|prefer(?:red)?(?:\s+name)?(?:\s+is)?|nickname(?:\s+is)?|known as)\s+([A-Za-z]{2,})",
        r"(?i)I(?:'m| am)\s+([A-Z][a-z]{2,})\b",
    ];

    let mut preferred_name: Option<String> = None;
    for pattern in &preferred_patterns {
        if let Ok(re) = Regex::new(pattern) {
            if let Some(cap) = re.captures(response) {
                if let Some(m) = cap.get(1) {
                    let word = m.as_str().trim().to_string();
                    let name = {
                        let mut c = word.chars();
                        match c.next() {
                            None => String::new(),
                            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                        }
                    };
                    if !name.is_empty() {
                        preferred_name = Some(name);
                        break;
                    }
                }
            }
        }
    }

    // Full name: explicit "full name is X Y" first, then any two+ consecutive Title Case words
    let full_name_patterns = [
        r"(?i)(?:full name is|full name:)\s+([A-Z][a-z]+(?:\s+[A-Z][a-z]+)+)",
        r"(?i)(?:my name is)\s+([A-Z][a-z]+(?:\s+[A-Z][a-z]+)+)",
        r"([A-Z][a-z]+(?:\s+[A-Z][a-z]+)+)",
    ];

    let mut full_name: Option<String> = None;
    for pattern in &full_name_patterns {
        if let Ok(re) = Regex::new(pattern) {
            if let Some(cap) = re.captures(response) {
                if let Some(m) = cap.get(1) {
                    full_name = Some(m.as_str().trim().to_string());
                    break;
                }
            }
        }
    }

    if preferred_name.is_none() {
        if let Some(ref name) = full_name {
            preferred_name = name.split_whitespace().next().map(|s| s.to_string());
        }
    }

    // Age: look for a 2-digit number between 18 and 99 (preceded by "I'm", "am", or standalone)
    let age = if let Ok(re) = Regex::new(r"(?i)(?:I(?:'m| am)|age(?:\s+is)?)?\s*\b(\d{2})\b") {
        re.captures_iter(response)
            .filter_map(|cap| cap.get(1)?.as_str().parse::<u32>().ok())
            .find(|&n| n >= 18 && n <= 99)
    } else {
        None
    };

    (full_name, preferred_name, age)
}

/// Read the user profile JSON file, returning an empty object if it doesn't exist.
pub(crate) fn read_user_profile() -> serde_json::Value {
    let path = crate::db::get_user_profile_path();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}))
}

/// Write the user profile JSON file.
pub(crate) fn write_user_profile(profile: &serde_json::Value) -> Result<(), String> {
    let path = crate::db::get_user_profile_path();
    let data = serde_json::to_string_pretty(profile)
        .map_err(|e| format!("Failed to serialize profile: {}", e))?;
    std::fs::write(&path, data)
        .map_err(|e| format!("Failed to write user profile: {}", e))
}

// ============================================================================
// DATA STRUCTURES
// ============================================================================

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Memory {
    id: i32,
    title: Option<String>,
    content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    user_id: Option<String>,
    namespace: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_syncable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_shareable: Option<bool>,
    created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated_at: Option<String>,  // Made optional - Flask doesn't always return this
    #[serde(skip_serializing_if = "Option::is_none")]
    similarity: Option<f64>,
    // New NLP feature fields
    #[serde(skip_serializing_if = "Option::is_none")]
    event_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    event_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    link_count: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_ephemeral: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    entities_detected: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    original_text: Option<String>,
    /// "completed" / "superseded" (see memory::Memory). Was missing here, so Memory
    /// Manager never saw the done mark and still offered Keep (2026-11-02).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    temporal_status: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct ReplyResponse {
    reply_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    recalled_memories: Option<Vec<Memory>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_backend: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    containment_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    schema: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    blocked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    web_search_needed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    web_search_query: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    original_query: Option<String>,
    /// Hands-free auto web search: what the model answered before it decided to
    /// search, kept as its own message (2026-09-20). None when there was nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pre_search_reply: Option<String>,
    /// Set when the KB button was on but the search found no real match, so the
    /// UI can show that the answer is not grounded in the user's documents.
    #[serde(skip_serializing_if = "Option::is_none")]
    kb_note: Option<String>,
    /// Hands-free auto web search: the sources the answer was built from, in the shape
    /// ChatMessage already renders under a typed search ({ query, results: [{title, url,
    /// snippet}] }). The typed path attaches these on the page itself; the native path
    /// has to carry them through the reply and the native-turn queue (2026-09-22).
    #[serde(skip_serializing_if = "Option::is_none")]
    web_search_results: Option<serde_json::Value>,
    /// One line the model wrote about the picture(s) sent with this message (2026-10-28),
    /// so the thread keeps a record of what was shown after the picture itself is gone.
    #[serde(skip_serializing_if = "Option::is_none")]
    picture_note: Option<String>,
}

// ============================================================================
// TAURI COMMANDS
// (Model/API-key commands live in commands/models.rs)
// ============================================================================

// get_models and open_models_folder → commands/models.rs

/// Conversation history item (user or assistant message)
#[derive(Serialize, Deserialize)]
pub struct ConversationTurn {
    role: String,
    content: String,
    /// Pictures that were sent with this turn, when the page still holds them
    /// (2026-10-28): the model sees them again so it can compare or refer back.
    #[serde(default)]
    images: Option<Vec<crate::llm::ImageAttachment>>,
}

/// Extract only factual declarative statements from a message
/// Filters out questions, instructions, and conversational filler
/// Example: "Don't search, just tell me what you think. I am traveling to Japan" → "I am traveling to Japan"
#[allow(dead_code)]
fn extract_factual_statements(message: &str) -> String {
    // Filter out casual acknowledgments (ok, thanks, lol, etc.)
    let trimmed_lower = message.trim().to_lowercase();
    let acknowledgments = [
        "ok", "okay", "thanks", "thank you", "got it", "sure",
        "yeah", "yep", "nope", "lol", "haha", "cool", "nice",
        "great", "alright", "fine", "k"
    ];
    if acknowledgments.contains(&trimmed_lower.as_str()) {
        return String::new();
    }

    // Explicit "Remember: ..." prefix — user is directly commanding storage.
    // Bypass all factual-pattern filtering and return the content after the colon.
    if trimmed_lower.starts_with("remember:") {
        if let Some(colon_pos) = message.find(':') {
            let content = message[colon_pos + 1..].trim().to_string();
            if !content.is_empty() {
                return content;
            }
        }
    }

    // Instruction/command patterns to filter out
    let instruction_patterns = [
        "don't", "please", "tell me", "let me know", "can you", "could you",
        "would you", "will you", "show me", "give me", "help me",
        "do a", "do not", "search", "think about", "what do you think",
        "remember to", "remind me", "don't forget", "make sure to",  // Commands
        "just do", "just tell", "just show", "just give",  // Specific "just" commands only
    ];

    // Question words that start interrogative sentences — never factual on their own
    let question_starters = [
        "what ", "how ", "why ", "when ", "where ", "who ", "which ", "whose ", "whom ",
        "is ", "are ", "was ", "were ", "do ", "does ", "did ", "can ", "could ",
        "would ", "should ", "will ", "has ", "have ", "had ",
    ];

    // Helper function to check if a clause is factual
    let is_factual_clause = |clause: &str| -> bool {
        let lower = clause.trim().to_lowercase();

        if lower.is_empty() {
            return false;
        }

        // Reject questions even if they contain "is", "was", etc.
        let is_question = question_starters.iter().any(|q| lower.starts_with(q));
        if is_question {
            return false;
        }

        // First-person statements ("I ...", "My ...") are always factual — the user
        // is describing themselves, not commanding the AI. Check this before instruction
        // filtering so "I don't know what to do" isn't rejected by the "don't" pattern.
        let is_first_person = lower.starts_with("i ")
            || lower.starts_with("i'")
            || lower.starts_with("my ");
        if is_first_person {
            return true;
        }

        // Filter out instruction patterns for non-first-person clauses
        let has_instruction = instruction_patterns.iter().any(|pattern| lower.contains(pattern));
        if has_instruction {
            return false;
        }

        // Keep other declarative statements
        lower.starts_with("the ")
            || lower.starts_with("we ")
            || lower.starts_with("they ")
            || lower.contains(" am ")
            || lower.contains(" is ")
            || lower.contains(" was ")
            || lower.contains(" were ")
            || lower.contains(" have ")
            || lower.contains(" had ")
    };

    // Split by sentence-ending punctuation
    let sentences: Vec<&str> = message
        .split(&['.', '!', '?'][..])
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();

    let mut factual_clauses = Vec::new();

    for sentence in sentences {
        // Split only on contrasting conjunctions (but, however)
        // Don't split on "and" as it often continues the same statement
        // Example: "I hated General Patton and what he did in World War 2" should stay together
        let normalized = sentence
            .replace(", but ", "|||")
            .replace(" but ", "|||")
            .replace(", however ", "|||")
            .replace(" however ", "|||");

        let clauses: Vec<&str> = normalized.split("|||").collect();

        // Filter each clause independently
        for clause in clauses {
            if is_factual_clause(clause) {
                factual_clauses.push(clause.trim().to_string());
            }
        }
    }

    // Join remaining factual clauses
    let result = factual_clauses.join(". ");

    // Filter very short/meaningless extractions (< 10 chars)
    if result.len() < 10 {
        return String::new();
    }

    // Return factual statements, or original if nothing extracted
    if result.is_empty() {
        message.to_string()
    } else {
        result
    }
}

pub(crate) fn generate_title_from_content(content: &str) -> String {
    let content = content.trim();

    // Remove leading "I" or "My" for more natural titles
    let normalized = if content.to_lowercase().starts_with("i ") {
        &content[2..]
    } else if content.to_lowercase().starts_with("my ") {
        &content[3..]
    } else {
        content
    };

    // Take first sentence or 50 chars, whichever is shorter
    let first_sentence = normalized
        .split(['.', '!', '?'])
        .next()
        .unwrap_or(normalized)
        .trim();

    if first_sentence.len() <= 50 {
        // Capitalize first letter
        let mut chars = first_sentence.chars();
        match chars.next() {
            None => String::new(),
            Some(f) => f.to_uppercase().chain(chars).collect(),
        }
    } else {
        // Truncate at word boundary
        // Character-based cut (a byte slice panics inside an accented letter or an em
        // dash, KI-058); rfind(' ') returns a byte index at an ASCII space, so the
        // second slice is safe.
        let truncated: String = first_sentence.chars().take(50).collect();
        let last_space = truncated.rfind(' ').unwrap_or(truncated.len());
        let mut result = truncated[..last_space].trim().to_string();

        // Capitalize first letter
        if let Some(first_char) = result.chars().next() {
            result = first_char.to_uppercase().chain(result.chars().skip(1)).collect();
        }

        result
    }
}

// get_api_keys, set_api_key, remove_api_key → commands/models.rs

// ============================================================================
// MEMORY DECISION HELPERS (LLM-based)
// ============================================================================

/// Local Call 2: classify relationships between an extracted fact and similar existing memories.
/// Call 3 of the memory pipeline on the phone, after call 2 produced a fact (2026-10-24).
/// Returns (optional_title, relationship_classifications)
/// Call 3 on the phone (2026-10-24): relationships only. The full call writes a title and
/// the extras too, sixty-odd tokens the 4B produces at three a second under the grammar,
/// and since call 2 now gives the title those tokens bought nothing. Same four definitions.
/// The first balanced `{ … }` in a text, braces inside strings ignored.
pub(crate) fn first_json_object(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    let bytes = text.as_bytes();
    let (mut depth, mut in_str, mut esc) = (0usize, false, false);
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_str {
            if esc { esc = false; } else if b == b'\\' { esc = true; } else if b == b'"' { in_str = false; }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => { depth -= 1; if depth == 0 { return Some(&text[start..=i]); } }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod first_json_object_tests {
    #[test]
    fn the_first_object_is_taken_and_a_second_one_ignored() {
        let t = "{\"relationships\": [{\"memory_id\": 1, \"relationship_type\": \"none\"}]}\n{\"facts\": []}";
        assert_eq!(super::first_json_object(t).unwrap(), "{\"relationships\": [{\"memory_id\": 1, \"relationship_type\": \"none\"}]}");
        assert_eq!(super::first_json_object("text {\"a\": \"}\"} tail").unwrap(), "{\"a\": \"}\"}");
        assert!(super::first_json_object("no braces").is_none());
    }
}

/// The links-only prompt the phone uses (text unchanged; moved out 2026-10-28 so the
/// fine-tuning exporter in `finetune_export.rs` writes the exact prompt the app sends).
pub(crate) fn links_only_prompt(extracted_fact: &str, similar_memories: &[(i32, String, Option<String>, f32)]) -> String {
    let similar_memories_text = similar_memories.iter()
        .map(|(id, content, title, _)| format!("Memory #{}{}: {}", id, title.as_ref().map(|t| format!(" ({})", t)).unwrap_or_default(), content))
        .collect::<Vec<_>>().join("\n");
    format!(
        r#"A new fact about the user and some existing memories. For each memory, say how the new fact relates to it.

NEW FACT: {}

EXISTING MEMORIES:
{}

Types, pick the first that fits:
- "updates": the new fact replaces an older state of the same thing. Either the wording signals the change ("moved", "now", "switched to", "no longer"), or both are short-lived facts of the same kind that cannot both hold now, such as where the car is parked or which hotel they are in: the newer one wins. Not where someone lives or works, and not a plan or trip, without a change word (that is "contradicts"). Things done on different days (a meal, a workout, an outing) are separate facts, "none"; more detail about the same trip or errand is "related". The old memory is kept as history.
- "contradicts": same attribute, different values, with no sign that one came after the other; or opposite claims on the same topic.
- "related": the same specific person, pet, place, thing or habit, adding to it or confirming it.
- "none": different things. Two facts about the same user are not related just because they are both about the user; a shared broad topic is not enough.

Answer with JSON only: {{"relationships": [{{"memory_id": 123, "relationship_type": "updates|contradicts|related|none", "confidence": 0.9}}]}}"#,
        extracted_fact, similar_memories_text)
}

pub(crate) async fn ask_llm_for_links_only(
    extracted_fact: &str,
    similar_memories: &[(i32, String, Option<String>, f32)],
    backend: &str,
) -> Result<Vec<RelationshipClassification>, String> {
    if similar_memories.is_empty() { return Ok(Vec::new()); }
    let prompt = links_only_prompt(extracted_fact, similar_memories);
    let response = if commands::chat::is_local_backend(backend) {
        call_local_for_memory_decision(&prompt, backend, Some(LINKS_SCHEMA)).await?
    } else {
        call_backend_with_prompt(&prompt, backend).await?
    };
    // The first complete JSON object: a model that writes a second object after its
    // answer (the fine-tuned 4B did, 2026-10-28) used to fail with "trailing characters".
    let body = first_json_object(&response).unwrap_or_else(|| response.trim());
    #[derive(serde::Deserialize)]
    struct Links { #[serde(default)] relationships: Vec<RelationshipClassification> }
    let links: Links = serde_json::from_str(body).map_err(|e| format!("Failed to parse links JSON: {}", e))?;
    Ok(links.relationships.into_iter().filter(|r| r.relationship_type != "none" && r.memory_id > 0).collect())
}

const LINKS_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "relationships": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "memory_id": {"type": "integer"},
          "relationship_type": {"type": "string", "enum": ["updates", "contradicts", "related", "none"]},
          "confidence": {"type": "number"}
        },
        "required": ["memory_id", "relationship_type"]
      }
    }
  },
  "required": ["relationships"]
}"#;

pub(crate) async fn ask_llm_for_relationships(
    extracted_fact: &str,
    similar_memories: &[(i32, String, Option<String>, f32)],
    backend: &str,
) -> Result<(Option<String>, Vec<RelationshipClassification>, memory_extras::MemoryExtras), String> {
    let extras_instructions = memory_extras::prompt_instructions(chrono::Utc::now().date_naive());
    let similar_memories_text = if similar_memories.is_empty() {
        "(none)".to_string()
    } else {
        similar_memories.iter()
            .map(|(id, content, title, sim)| {
                let title_str = title.as_ref().map(|t| format!(" ({})", t)).unwrap_or_default();
                format!("Memory #{}{} (similarity: {:.1}%)\n{}", id, title_str, sim * 100.0, content)
            })
            .collect::<Vec<_>>()
            .join("\n\n---\n\n")
    };

    let prompt = format!(
        r#"You are a memory relationship classifier. A new personal fact was extracted from a user message. Generate a title for it and classify how it relates to similar existing memories.

NEW FACT:
{}

SIMILAR EXISTING MEMORIES:
{}

RELATIONSHIP TYPES (pick the first that fits, top to bottom):
- "updates": The new fact REPLACES an older state of the same thing. Either the wording signals the change ("moved", "now", "switched to", "new", "no longer", "quit", "used to", "retired"), or both are short-lived facts of the same kind that cannot both hold now, such as where the car is parked or which hotel they are in: the newer one wins ("parked on level 3 at the mall" + "parked on level 5 at the airport" = updates). Not where someone lives or works, and not a plan or trip, without a change word ("lives in Rutland" + "lives in Burlington" = contradicts; "flying to Denver this weekend" + "flying to Boston this weekend" = contradicts, the user is asked which is right; "cancelled Denver, going to Boston instead" = updates). Things done on different days ("had wings last night" + "making chili tonight") are separate facts, "none"; more detail about the same trip or errand ("going to Denver this week" + "flying to Denver on Thursday for a wedding") is "related". "Matt lives in Rutland" + "Matt moved to Burlington" = updates. The old memory is kept as history.
- "contradicts": Same attribute, different values, with NO sign that one came after the other — or opposite claims on the same topic. "Matt's cat is Milo" + "Matt's cat is Louie" = contradicts (a second cat or a mistake; the user is asked).
- "related": The same specific subject (the same person, pet, place, thing or habit), adding to it or confirming it. "Matt has a cat" + "Matt's cat is named Louie" = related.
- "none": Different things. Use "none" whenever they do not share a specific subject — two facts about the same user are NOT related just because they are both about the user, and a shared broad topic (both about food, both about family, both hobbies) is not enough.

⚠️ High semantic similarity does NOT mean agreement — opposite claims = contradiction.

{extras_instructions}

Return ONLY valid JSON starting with {{:
{{
  "title": "Concise descriptive title for the new fact (max 50 chars)",
  "relationships": [
    {{
      "memory_id": 123,
      "relationship_type": "contradicts|updates|related|none",
      "reason": "Brief explanation",
      "confidence": 0.95
    }}
  ],
  "event_date": "YYYY-MM-DD" or null,
  "namespace": "personal",
  "tags": ["tag1"],
  "tone": "neutral",
  "entities": [{{"name": "Vermont", "kind": "place"}}]
}}"#,
        extracted_fact, similar_memories_text, extras_instructions = extras_instructions
    );

    // A local model's backend string is its file path, so it is tested before any
    // provider word (a path with "claude" in it went to Anthropic, 2026-11-10).
    let response = if backend.ends_with(".gguf") {
        println!("[Memory Relations] Using cached model session for Call 2");
        let backend_clone = backend.to_string();
        let prompt_clone = prompt.clone();
        tokio::task::spawn_blocking(move || {
            // Background: steps aside for a user's message and runs again after.
            crate::llm::local_models::background_retry("Relationship classification", 3, || {
                crate::llm::local_models::with_cached_session(&backend_clone, |sess| {
                    let messages = vec![llm::Message {
                        role: "user".to_string(),
                        content: prompt_clone.clone(),
                    }];
                    sess.generate(messages, Some(4096), Some(0.1), Some(RELATIONSHIP_SCHEMA))
                })
            })
        })
        .await
        .map_err(|e| format!("Task panicked: {}", e))?
        .map_err(|e| e.to_string())?
        .content
    } else if backend.contains("anthropic") {
        call_anthropic_for_memory_decision(&prompt).await?
    } else if backend.contains("openai") {
        call_openai_for_memory_decision(&prompt).await?
    } else if backend.contains("xai") {
        call_xai_for_memory_decision(&prompt).await?
    } else if backend.contains("mistral") {
        call_mistral_for_memory_decision(&prompt).await?
    } else if backend == "custom" {
        call_custom_for_memory_decision(&prompt).await?
    } else {
        call_local_for_memory_decision(&prompt, backend, Some(RELATIONSHIP_SCHEMA)).await?
    };

    // Extract JSON from response (handle markdown code blocks)
    let json_str = if response.contains("```json") {
        response.split("```json").nth(1).unwrap_or(&response)
            .split("```").next().unwrap_or(&response).trim()
    } else if response.contains("```") {
        response.split("```").nth(1).unwrap_or(&response).trim()
    } else if let Some(obj) = first_json_object(&response) {
        // The first complete object only: text after it (the fine-tuned 4B wrote a second
        // object, 2026-10-28) used to fail the parse with "trailing characters".
        obj
    } else {
        response.trim()
    };

    #[derive(serde::Deserialize)]
    struct RelationshipResult {
        title: Option<String>,
        relationships: Option<Vec<RelationshipClassification>>,
        #[serde(flatten)]
        extras: memory_extras::MemoryExtras,
    }

    match serde_json::from_str::<RelationshipResult>(json_str) {
        Ok(result) => {
            let rels = result.relationships.unwrap_or_default()
                .into_iter()
                .filter(|r| r.relationship_type != "none" && r.memory_id > 0)
                .collect();
            Ok((result.title, rels, result.extras))
        }
        Err(e) => {
            println!("[Memory Relations] Failed to parse JSON: {} — raw: {}", e, json_str.chars().take(120).collect::<String>());
            Err(format!("Failed to parse relationship JSON: {}", e))
        }
    }
}

/// Call Anthropic Claude for memory decision
async fn call_anthropic_for_memory_decision(prompt: &str) -> Result<String, String> {
    use crate::llm::anthropic;
    use crate::llm::Message;

    let api_key = std::env::var("ANTHROPIC_API_KEY")
        .map_err(|_| "ANTHROPIC_API_KEY not set".to_string())?;
    let model = std::env::var("ANTHROPIC_MODEL")
        .unwrap_or_else(|_| crate::llm::DEFAULT_ANTHROPIC_MODEL.to_string());

    let messages = vec![Message {
        role: "user".to_string(),
        content: prompt.to_string(),
    }];

    match anthropic::send_message(
        &api_key,
        &model,
        messages,
        None,
        Some(4096),
        None,
    ).await {
        Ok(response) => Ok(response.content),
        Err(e) => Err(format!("Anthropic API error: {}", e))
    }
}

/// Call OpenAI GPT for memory decision
async fn call_openai_for_memory_decision(prompt: &str) -> Result<String, String> {
    use crate::llm::openai;
    use crate::llm::Message;

    let api_key = std::env::var("OPENAI_API_KEY")
        .map_err(|_| "OPENAI_API_KEY not set".to_string())?;

    let messages = vec![Message {
        role: "user".to_string(),
        content: prompt.to_string(),
    }];

    let model = std::env::var("OPENAI_MODEL")
        .unwrap_or_else(|_| crate::llm::DEFAULT_OPENAI_MODEL.to_string());

    match openai::send_message(
        &api_key,
        &model,
        messages,
        Some(4096),
        None,
    ).await {
        Ok(response) => Ok(response.content),
        Err(e) => Err(format!("OpenAI API error: {}", e))
    }
}

/// Call xAI Grok for memory decision
async fn call_xai_for_memory_decision(prompt: &str) -> Result<String, String> {
    use crate::llm::xai;
    use crate::llm::Message;

    let api_key = std::env::var("XAI_API_KEY")
        .map_err(|_| "XAI_API_KEY not set".to_string())?;

    let messages = vec![Message {
        role: "user".to_string(),
        content: prompt.to_string(),
    }];

    let model = std::env::var("XAI_MODEL")
        .unwrap_or_else(|_| crate::llm::DEFAULT_XAI_MODEL.to_string());

    match xai::send_message(
        &api_key,
        &model,
        messages,
        Some(4096),
        None,
    ).await {
        Ok(response) => Ok(response.content),
        Err(e) => Err(format!("xAI API error: {}", e))
    }
}

/// Call Mistral for memory decision (OpenAI-compatible format, different endpoint)
async fn call_mistral_for_memory_decision(prompt: &str) -> Result<String, String> {
    use crate::llm::openai;
    use crate::llm::Message;

    let api_key = std::env::var("MISTRAL_API_KEY")
        .map_err(|_| "MISTRAL_API_KEY not set".to_string())?;
    let model = std::env::var("MISTRAL_MODEL")
        .unwrap_or_else(|_| "mistral-small-latest".to_string());

    let messages = vec![Message {
        role: "user".to_string(),
        content: prompt.to_string(),
    }];

    match openai::send_message_streaming(
        &api_key,
        &model,
        messages,
        Some(4096),
        None,
        "https://api.mistral.ai/v1/chat/completions",
        openai::default_client(false),
        |_| {},
    ).await {
        Ok(response) => Ok(response.content),
        Err(e) => Err(format!("Mistral API error: {}", e))
    }
}

/// Call a custom OpenAI-compatible endpoint (Ollama, llama-server, etc.) for memory decision
async fn call_custom_for_memory_decision(prompt: &str) -> Result<String, String> {
    let base_url = std::env::var("CUSTOM_API_URL")
        .map_err(|_| "Custom endpoint not configured".to_string())?;
    let model = std::env::var("CUSTOM_MODEL")
        .map_err(|_| "No custom model selected".to_string())?;
    let api_key = std::env::var("CUSTOM_API_KEY").unwrap_or_default();
    let api_url = format!("{}/chat/completions", base_url.trim_end_matches('/'));

    #[derive(serde::Serialize)]
    struct Req { model: String, messages: Vec<crate::llm::Message>, max_tokens: Option<u32>, temperature: Option<f32> }

    let req = Req {
        model,
        messages: vec![crate::llm::Message { role: "user".to_string(), content: prompt.to_string() }],
        max_tokens: Some(4096),
        temperature: Some(0.3),
    };

    let client = {
        let guard = crate::ZYNKSYNC_SERVICE.lock().await;
        if let Some(service) = guard.as_ref() {
            if let Some(c) = service.get_peer_client_for_url(&base_url).await {
                c
            } else {
                crate::llm::openai::default_client(true)
            }
        } else {
            crate::llm::openai::default_client(true)
        }
    };
    let mut builder = client.post(&api_url).header("Content-Type", "application/json").json(&req);
    if !api_key.is_empty() {
        builder = builder.header("Authorization", format!("Bearer {}", api_key));
    }

    let response = builder.send().await
        .map_err(|e| format!("Custom endpoint error: {}", e))?;
    if !response.status().is_success() {
        return Err(format!("Custom endpoint returned {}", response.status()));
    }

    #[derive(serde::Deserialize)]
    struct Resp { choices: Vec<RespChoice> }
    #[derive(serde::Deserialize)]
    struct RespChoice { message: RespMsg }
    #[derive(serde::Deserialize)]
    struct RespMsg { content: String }

    let resp: Resp = response.json().await
        .map_err(|e| format!("Failed to parse custom endpoint response: {}", e))?;
    resp.choices.first()
        .map(|c| c.message.content.clone())
        .ok_or_else(|| "No response from custom endpoint".to_string())
}

/// Call local GGUF model for memory decision
/// One prompt to whichever backend `backend` names, plain text back: the memory bench
/// (memory_bench.rs) uses it to put the same extraction task to every model. Same
/// dispatch as the memory-decision calls above.
#[allow(dead_code)]
pub(crate) async fn call_backend_with_prompt(prompt: &str, backend: &str) -> Result<String, String> {
    // The local test comes first: a local model's string is its file path.
    if commands::chat::is_local_backend(backend) { call_local_for_memory_decision(prompt, backend, None).await }
    else if backend.contains("anthropic") { call_anthropic_for_memory_decision(prompt).await }
    else if backend.contains("openai") { call_openai_for_memory_decision(prompt).await }
    else if backend.contains("xai") { call_xai_for_memory_decision(prompt).await }
    else if backend.contains("mistral") { call_mistral_for_memory_decision(prompt).await }
    else if backend == "custom" { call_custom_for_memory_decision(prompt).await }
    else { call_local_for_memory_decision(prompt, backend, None).await }
}

/// Does this backend read pictures? The four cloud providers do; a model on the device and
/// a custom server do not (commands/chat.rs refuses a picture for them).
pub(crate) fn reads_pictures(backend: &str) -> bool {
    !commands::chat::is_local_backend(backend) && ["anthropic", "openai", "xai", "mistral"].iter().any(|p| backend.contains(p))
}

/// call_backend_with_prompt with pictures attached, for call 2 of the memory pipeline when
/// the message came with them (2026-12-10). The provider's chosen model, as the reply used.
pub(crate) async fn call_backend_with_pictures(prompt: &str, backend: &str, images: &[llm::ImageAttachment]) -> Result<String, String> {
    if images.is_empty() || !reads_pictures(backend) { return call_backend_with_prompt(prompt, backend).await; }
    let var = |name: &str| std::env::var(name).map_err(|_| format!("{} not set", name));
    let model = |name: &str, default: &str| std::env::var(name).unwrap_or_else(|_| default.to_string());
    let answer = if backend.contains("anthropic") {
        llm::anthropic::send_vision_streaming(&var("ANTHROPIC_API_KEY")?, &model("ANTHROPIC_MODEL", crate::llm::DEFAULT_ANTHROPIC_MODEL), prompt, images, None, Some(4096), |_| {}).await
    } else if backend.contains("openai") {
        llm::openai::send_vision_streaming(&var("OPENAI_API_KEY")?, &model("OPENAI_MODEL", crate::llm::DEFAULT_OPENAI_MODEL), prompt, images, "https://api.openai.com/v1/chat/completions", |_| {}).await
    } else if backend.contains("xai") {
        llm::openai::send_vision_streaming(&var("XAI_API_KEY")?, &model("XAI_MODEL", crate::llm::DEFAULT_XAI_MODEL), prompt, images, "https://api.x.ai/v1/chat/completions", |_| {}).await
    } else {
        llm::openai::send_vision_streaming(&var("MISTRAL_API_KEY")?, &model("MISTRAL_MODEL", "mistral-small-latest"), prompt, images, "https://api.mistral.ai/v1/chat/completions", |_| {}).await
    };
    answer.map(|r| r.content).map_err(|e| format!("{} API error: {}", backend, e))
}

/// Like call_backend_with_prompt, but a local model is held to `schema` (constrained
/// decoding); cloud models get the prompt as is. The memory bench's call 2 goes through here.
#[allow(dead_code)]
pub(crate) async fn call_backend_with_schema(prompt: &str, backend: &str, schema: &'static str) -> Result<String, String> {
    if commands::chat::is_local_backend(backend) { call_local_for_memory_decision(prompt, backend, Some(schema)).await }
    else { call_backend_with_prompt(prompt, backend).await }
}

/// A short question to the local model, for the app's own purposes (thread_names.rs): the
/// default local model, no schema. Fails, with nothing sent anywhere, when there is none.
pub async fn ask_local_model(prompt: &str) -> Result<String, String> {
    call_local_for_memory_decision(prompt, "local", None).await
}

async fn call_local_for_memory_decision(prompt: &str, backend: &str, json_schema: Option<&'static str>) -> Result<String, String> {
    use crate::llm::Message;

    let model_path = if backend.ends_with(".gguf") {
        backend.to_string()
    } else {
        llm::local_models::resolve_default_model_path().map_err(|e| e.to_string())?
    };

    let messages = vec![Message {
        role: "user".to_string(),
        content: prompt.to_string(),
    }];

    let model_path_clone = model_path.clone();
    let response = tokio::task::spawn_blocking(move || {
        // Background: steps aside for a user's message and runs again after.
        llm::local_models::background_retry("Memory decision", 3, || {
            if let Some(schema) = json_schema {
                // Grammar-constrained: model physically cannot produce invalid JSON
                llm::local_models::generate_with_local_model_constrained(
                    &model_path_clone,
                    messages.clone(),
                    schema,
                )
            } else {
                llm::local_models::generate_with_local_model(
                    &model_path_clone,
                    messages.clone(),
                    Some(4096),
                    Some(0.3),
                )
            }
        })
    })
    .await
    .map_err(|e| format!("Failed to run local model task: {}", e))?
    .map_err(|e| e.to_string())?;

    Ok(response.content)
}

// JSON schemas for grammar-constrained local model calls.
// These are converted to GBNF grammars at call time — the model cannot produce
// tokens that would violate the schema, so JSON parse errors become impossible.

const RELATIONSHIP_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "event_date": {"type": ["string", "null"]},
    "namespace": {"type": "string"},
    "tags": {"type": "array", "items": {"type": "string"}},
    "tone": {"type": "string"},
    "entities": {"type": "array", "items": {"type": "object", "properties": {"name": {"type": "string"}, "kind": {"type": "string"}}, "required": ["name"]}},
    "title": {"type": "string"},
    "relationships": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "memory_id": {"type": "integer"},
          "relationship_type": {"type": "string"},
          "reason": {"type": "string"},
          "confidence": {"type": "number"}
        },
        "required": ["memory_id", "relationship_type", "reason"]
      }
    }
  },
  "required": ["title", "relationships"]
}"#;


// ============================================================================
// ENHANCED MEMORY DECISION WITH RELATIONSHIP CLASSIFICATION
// ============================================================================

/// Deserialize memory_id from either an integer or a string (a model can return "none" as a
/// string when there is no relationship, instead of omitting the field or using null/0; seen
/// with DeepSeek's cloud service while it was offered, 2026-12-07 to 2026-12-09).
fn deserialize_memory_id<'de, D>(deserializer: D) -> Result<i32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    #[allow(dead_code)]
    enum MemoryIdValue { Int(i32), Str(String) }
    match MemoryIdValue::deserialize(deserializer)? {
        MemoryIdValue::Int(i) => Ok(i),
        MemoryIdValue::Str(_) => Ok(-1), // "none" or any string → sentinel -1, filtered downstream
    }
}

/// Extras-only call for the one-time enrichment of memories stored before the
/// decision prompt returned them (migration 0011, 2026-09-08). `said_on` is the
/// day the memory was recorded, so "yesterday" in its text resolves against that
/// day, not today.
pub(crate) async fn ask_llm_for_extras(
    text: &str,
    said_on: chrono::NaiveDate,
    backend: &str,
) -> Result<memory_extras::MemoryExtras, String> {
    let instructions = memory_extras::prompt_instructions(said_on)
        .replace("Today's date is", "This memory was recorded on");
    let prompt = format!(
        r#"You are annotating an existing personal memory. Do not judge whether to keep it and do not rewrite it.

MEMORY:
{text}

{instructions}

Respond with ONLY valid JSON, no markdown, starting with {{:
{{
  "event_date": "YYYY-MM-DD" or null,
  "namespace": "personal",
  "tags": ["tag1"],
  "tone": "neutral",
  "entities": [{{"name": "Vermont", "kind": "place"}}]
}}"#
    );
    let response = if commands::chat::is_local_backend(backend) {
        call_local_for_memory_decision(&prompt, backend, Some(EXTRAS_SCHEMA)).await?
    } else if backend.contains("anthropic") {
        call_anthropic_for_memory_decision(&prompt).await?
    } else if backend.contains("openai") {
        call_openai_for_memory_decision(&prompt).await?
    } else if backend.contains("xai") {
        call_xai_for_memory_decision(&prompt).await?
    } else if backend.contains("mistral") {
        call_mistral_for_memory_decision(&prompt).await?
    } else if backend == "custom" {
        call_custom_for_memory_decision(&prompt).await?
    } else {
        return Err(format!("Unknown backend '{}'", backend));
    };
    parse_extras_reply(&response)
}

/// The extras out of a model's reply: the first complete JSON object in it. A model that
/// wraps its JSON in prose, or follows it with a second object or a remark containing a
/// brace, used to fail here with "trailing characters" (memory 2528, 2026-10-17), because
/// everything from the first brace to the last was parsed as one value.
fn parse_extras_reply(response: &str) -> Result<memory_extras::MemoryExtras, String> {
    let json_str = first_json_object(response).unwrap_or_else(|| response.trim());
    serde_json::from_str::<memory_extras::MemoryExtras>(json_str)
        .map_err(|e| format!("extras parse failed: {}", e))
}

#[cfg(test)]
mod parse_extras_reply_tests {
    const OBJECT: &str = r#"{"event_date": "2026-10-17", "namespace": "health", "tags": ["weight"], "tone": "neutral", "entities": [{"name": "Vermont", "kind": "place"}]}"#;

    #[test]
    fn prose_around_the_json_is_ignored() {
        let reply = format!("Here is the annotation:\n{}\nI used {{braces}} to mark nothing.", OBJECT);
        let extras = super::parse_extras_reply(&reply).expect("the first object parses");
        assert_eq!(extras.tags, Some(vec!["weight".to_string()]));
    }

    #[test]
    fn a_second_object_after_the_first_is_ignored() {
        let reply = format!("{}\n{{\"note\": \"done\"}}", OBJECT);
        assert!(super::parse_extras_reply(&reply).is_ok());
    }

    #[test]
    fn a_reply_with_no_json_is_an_error() {
        assert!(super::parse_extras_reply("I could not annotate that.").unwrap_err().starts_with("extras parse failed"));
    }
}

const EXTRAS_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "event_date": {"type": ["string", "null"]},
    "namespace": {"type": "string"},
    "tags": {"type": "array", "items": {"type": "string"}},
    "tone": {"type": "string"},
    "entities": {"type": "array", "items": {"type": "object", "properties": {"name": {"type": "string"}, "kind": {"type": "string"}}, "required": ["name"]}}
  },
  "required": ["namespace"]
}"#;

/// Relationship classification returned by LLM
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct RelationshipClassification {
    #[serde(deserialize_with = "deserialize_memory_id")]
    memory_id: i32,
    relationship_type: String,  // "contradicts", "updates", "related", "none" (migration 0022)
    // The phone's links-only call gives no reason (2026-10-24); every phone link failed to
    // parse for an hour because this was required.
    #[serde(default)]
    reason: String,
    confidence: Option<f32>,  // 0.0-1.0 confidence score
}

/// Links from the on-device model under this confidence are dropped (treated as "none").
/// Inert at 0.0 (2026-10-22): the memory bench's sweep showed Qwen3-4B reports 0.85–0.98
/// on every link, wrong ones included (its three links between unrelated facts came at
/// 0.85, 0.85 and 0.92; its correct "reminds of" links at 0.92). No floor separates them
/// without also cutting real links, so the model's own confidence is not the lever. The
/// mechanism stays for a model whose confidence does carry information.
pub(crate) const LOCAL_LINK_CONFIDENCE_FLOOR: f32 = 0.0;

/// The relationships an on-device model's answer keeps: "none" entries pass through
/// (they are skipped at storage anyway); a named link stays only at or above `floor`.
/// A link with no confidence given is kept — the floor is for the model's own doubt.
pub(crate) fn apply_link_floor(rels: Vec<RelationshipClassification>, floor: f32) -> Vec<RelationshipClassification> {
    rels.into_iter()
        .filter(|r| r.relationship_type == "none" || r.confidence.map_or(true, |c| c >= floor))
        .collect()
}

/// Link types an on-device model's answer never stores. Empty since the type scheme of
/// migration 0022 (2026-10-23): before it, "reminds_of" was listed here because all three
/// of Qwen3-4B's wrong links in the memory bench were "reminds_of" between unrelated
/// facts, and a wrong link keeps doing damage because graph traversal pulls the linked
/// memory into later prompts. "reminds_of" no longer exists; the bench on the new scheme
/// decides whether "related" from the on-device model needs the same treatment.
pub(crate) const LOCAL_DROPPED_LINK_TYPES: &[&str] = &[];

/// Everything an on-device model's relationship answer must pass before storage: the
/// confidence floor, the dropped-types list, and "updates" turned into "contradicts" so
/// the conflict card asks the user instead of the phone's model replacing a memory on
/// its own. On the four-type bench (2026-10-23) Qwen3-4B called four "related" pairs
/// "updates" (a sister visiting from where she lives, a flight on Thursday "replacing"
/// a trip this week); each would silently have marked a true memory as replaced. The
/// cloud models, which got all ten real updates and both traps right, keep the
/// automatic path. Matt: "it proposes, you dispose."
pub(crate) fn filter_local_links(rels: Vec<RelationshipClassification>) -> Vec<RelationshipClassification> {
    apply_link_floor(rels, LOCAL_LINK_CONFIDENCE_FLOOR)
        .into_iter()
        .filter(|r| !LOCAL_DROPPED_LINK_TYPES.contains(&r.relationship_type.as_str()))
        .map(|mut r| {
            if r.relationship_type == "updates" {
                r.relationship_type = "contradicts".to_string();
                r.reason = format!("Possibly an update: {}", r.reason);
            }
            r
        })
        .collect()
}

#[allow(dead_code)]
impl RelationshipClassification {
    pub(crate) fn memory_id(&self) -> i32 { self.memory_id }
    pub(crate) fn relationship_type(&self) -> &str { &self.relationship_type }
    pub(crate) fn confidence(&self) -> Option<f32> { self.confidence }
}


pub(crate) async fn insert_memory(
    title: Option<String>,
    content: String,
    source_type: Option<String>,
    session_id: Option<String>,
    user_id: Option<String>,
    _tags: Option<Vec<String>>,
    namespace: String,
    is_syncable: bool,
    is_shareable: bool,
    is_ephemeral: Option<bool>,
    ephemeral_hours: Option<f64>,
) -> Result<i32, String> {
    println!("[Rust] insert_memory called - content length: {}", content.len());

    // Extract entities using Candle BERT NER (pure Rust ML)
    println!("[Rust] Extracting entities with Candle BERT NER...");
    let entities = match commands::nlp::extract_entities(content.clone()).await {
        Ok(ents) => {
            println!("[Rust] ✅ NER extraction successful - {} entities", ents.as_array().map(|a| a.len()).unwrap_or(0));
            ents
        }
        Err(e) => {
            eprintln!("[Rust] ⚠️ NER extraction failed: {}", e);
            serde_json::json!([])  // Fallback to empty array
        }
    };

    // Generate embedding using local candle model (title + content, 2026-10-25)
    println!("[Rust] Generating local embedding...");
    let content_clone = crate::memory::embedding_text(title.as_deref(), &content);
    let embedding = tokio::task::spawn_blocking(move || {
        llm::local_embeddings::generate_local_embedding(&content_clone)
    })
    .await
    .map_err(|e| format!("Failed to run embedding task: {}", e))?
    .map_err(|e| format!("Failed to generate embedding: {}", e))?;

    println!("[Rust] Generated 384-dim embedding");

    // Calculate ephemeral expiry time if needed
    let expires_at = if is_ephemeral.unwrap_or(false) {
        let hours = ephemeral_hours.unwrap_or(24.0);
        let duration = chrono::Duration::milliseconds((hours * 3600.0 * 1000.0) as i64);
        Some(chrono::Utc::now() + duration)
    } else {
        None
    };

    // Connect to database
    let db_url = crate::db::get_db_url();

    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    // Convert embedding to pgvector::Vector
    let embedding_vec = embedding.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();

    // Insert memory into database (WITH entities cached!)
    let memory_id = sqlx::query_scalar::<_, i32>(
        "INSERT INTO memories (
            title, content, source_type, session_id, embedding,
            user_id, namespace, is_syncable, is_shareable,
            is_ephemeral, expires_at, entities_detected, event_type, event_date
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        RETURNING id"
    )
    .bind(title.as_deref())
    .bind(&content)
    .bind(source_type.as_deref())
    .bind(session_id.as_deref())
    .bind(&embedding_vec)
    .bind(user_id.as_deref())
    .bind(&namespace)
    .bind(is_syncable)
    .bind(is_shareable)
    .bind(is_ephemeral.unwrap_or(false))
    .bind(expires_at)
    .bind(&entities)
    .bind(None::<String>)
    .bind(None::<chrono::DateTime<chrono::Utc>>)
    .fetch_one(&pool)
    .await
    .map_err(|e| format!("Failed to insert memory: {}", e))?;

    pool.close().await;

    println!("[Rust] Successfully inserted memory with ID: {}", memory_id);

    Ok(memory_id)
}

pub(crate) fn is_query_about_zynkbot(query: &str) -> bool {
    let q = query.to_lowercase();
    // Dictation hears "zinc" and "zink" for "zynk" (Matt, 2026-10-27).
    q.contains("zynkbot") || q.contains("zynk bot") || q.contains("zinc bot") || q.contains("zincbot") || q.contains("zink bot") || q.contains("zinkbot")
        || q.contains("zynksync") || q.contains("zynk sync") || q.contains("zinc sync") || q.contains("zink sync")
        || q.contains("zynklink") || q.contains("zynk link") || q.contains("zinc link") || q.contains("zink link")
        || q.contains("zchat")
        || q.contains("ensemble mode") || q.contains("ensemble")
        || q.contains("containment mode") || q.contains("snap-in") || q.contains("snapin")
        || q.contains("memory manager")
        || q.contains("knowledge base")
        || q.contains("hey zynk") || q.contains("wake word")
}

#[cfg(test)]
mod zynkbot_gate_tests {
    use super::is_query_about_zynkbot;

    #[test]
    fn spelled_and_misheard_names_open_the_gate() {
        for q in ["How do I pair my phone with ZynkSync?", "how do i pair with zinc sync", "What does zinc bot remember?",
                  "Is Zink Link the same as sync?", "What does the Keep button in Memory Manager do?"] {
            assert!(is_query_about_zynkbot(q), "{}", q);
        }
    }

    #[test]
    fn ordinary_questions_do_not() {
        for q in ["How much zinc is in oysters?", "What is on my grocery list?", "Where do I bank?"] {
            assert!(!is_query_about_zynkbot(q), "{}", q);
        }
    }
}

// ============================================================================
// WHISPER: LOCAL SPEECH-TO-TEXT (Pure Rust)
// ============================================================================

/// Transcribe audio via OpenAI Whisper API (graphene-dictation branch).
/// Sends WAV bytes as multipart/form-data to api.openai.com/v1/audio/transcriptions.
/// Requires OPENAI_API_KEY in environment (loaded via dotenv at startup).
#[tauri::command]
async fn transcribe_audio(audio_data: Vec<u8>) -> Result<String, String> {
    // Tapping dictation and stopping without a word sent Whisper a near-empty WAV, and
    // Whisper answers silence with stock phrases ("Thank you.", "Bye.") (Matt, 2026-10-25).
    // Under 0.7 s, or no sound to speak of: nothing was said, nothing is sent.
    let (secs, rms) = wav_duration_and_rms(&audio_data);
    if secs < 0.7 || rms < 0.004 {
        println!("[Dictation] {:.2}s of audio, rms {:.4}: nothing said", secs, rms);
        return Ok(String::new());
    }
    // In HIPAA mode no sound goes to OpenAI (commands/safety.rs, OPENAI_VOICE_OFF).
    if crate::commands::safety::hipaa_saved().await {
        println!("[Dictation] HIPAA mode: not sent to OpenAI");
        return Err(crate::commands::safety::OPENAI_VOICE_OFF.to_string());
    }
    let api_key = std::env::var("OPENAI_API_KEY")
        .map_err(|_| "OPENAI_API_KEY not set — add it to your .env file".to_string())?;

    let part = reqwest::multipart::Part::bytes(audio_data)
        .file_name("audio.wav")
        .mime_str("audio/wav")
        .map_err(|e| format!("MIME error: {e}"))?;

    // gpt-4o-mini-transcribe (2026-10-28, was whisper-1): OpenAI's newer transcription
    // model, lower latency and half the price. The wait after speaking is logged.
    let form = reqwest::multipart::Form::new()
        .text("model", DICTATION_MODEL)
        .part("file", part);

    let t_upload = std::time::Instant::now();
    let client = reqwest::Client::new();
    let response = client
        .post("https://api.openai.com/v1/audio/transcriptions")
        .header("Authorization", format!("Bearer {api_key}"))
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("OpenAI request failed: {e}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("OpenAI API error {status}: {body}"));
    }

    let json: serde_json::Value = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse OpenAI response: {e}"))?;

    let text = json["text"].as_str().map(|s| s.trim().to_string());
    println!("[⏱️ PERF] Dictation: {:.1}s of audio transcribed in {:.2}s ({})", secs, t_upload.elapsed().as_secs_f32(), DICTATION_MODEL);
    if let Some(t) = &text {
        if secs < 2.5 && whisper_silence_phrase(t) {
            println!("[Dictation] dropped Whisper's silence phrase {:?} ({:.2}s)", t, secs);
            return Ok(String::new());
        }
    }
    text
        .ok_or_else(|| "No text field in OpenAI response".to_string())
}

/// Desktop dictation — cpal mic capture, Vosk engine (Linux only).
/// libvosk.so is only available for Linux x86_64; Windows/macOS fall back to browser audio.
#[tauri::command]
async fn start_vosk_recording(app: tauri::AppHandle) -> Result<(), String> {
    #[cfg(target_os = "android")]
    { let _ = app; return Err("Android uses the VoskBridge Kotlin interface.".to_string()); }
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        // The words recognised so far go to the page as "dictation-live" events, so
        // the composer can show them while the user is still speaking (2026-10-20).
        // When the recording ends by itself (vosk_desktop::BUTTON_*), the text goes to
        // the page as one "dictation-ended" event instead of a stop call's reply.
        let app_ended = app.clone();
        let ended: vosk_desktop::EndSink = Box::new(move |text: String| {
            use tauri::Emitter;
            let _ = app_ended.emit("dictation-ended", text);
        });
        let live: vosk_desktop::LiveSink = Box::new(move |text: String| {
            use tauri::Emitter;
            let _ = app.emit("dictation-live", text);
        });
        return tokio::task::spawn_blocking(move || vosk_desktop::start(vosk_desktop::Engine::Vosk, Some(live), Some(ended)))
            .await
            .map_err(|e| format!("start task join failed: {e}"))?;
    }
    #[cfg(not(any(target_os = "android", target_os = "linux", target_os = "windows")))]
    { let _ = app; }
    #[cfg(not(any(target_os = "android", target_os = "linux", target_os = "windows")))]
    Err("Offline dictation via Vosk is not available on this platform.".to_string())
}

#[tauri::command]
async fn stop_vosk_recording() -> Result<String, String> {
    #[cfg(target_os = "android")]
    { return Err("Android uses the VoskBridge Kotlin interface.".to_string()); }
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        return tokio::task::spawn_blocking(vosk_desktop::stop)
            .await
            .map_err(|e| format!("stop task join failed: {e}"))?;
    }
    #[cfg(not(any(target_os = "android", target_os = "linux", target_os = "windows")))]
    Err("Offline dictation via Vosk is not available on this platform.".to_string())
}

/// Desktop dictation — cpal mic capture, OpenAI cloud engine (Linux only).
/// Bypasses the broken Linux Tauri WebView getUserMedia; Windows uses browser audio instead.
#[tauri::command]
async fn start_openai_recording(app: tauri::AppHandle) -> Result<(), String> {
    // In HIPAA mode no sound goes to OpenAI (commands/safety.rs, OPENAI_VOICE_OFF).
    if crate::commands::safety::hipaa_saved().await {
        println!("[Dictation] HIPAA mode: the stream to OpenAI is not opened");
        return Err(crate::commands::safety::OPENAI_VOICE_OFF.to_string());
    }
    #[cfg(target_os = "android")]
    { let _ = app; return Err("Android uses the WebAudio path for OpenAI Whisper.".to_string()); }
    #[cfg(target_os = "linux")]
    {
        // Since 2026-10-28 the audio streams to OpenAI's Realtime transcription session
        // while the user speaks, and the words so far reach the page as the same
        // "dictation-live" events Vosk sends (openai_realtime.rs; falls back to the
        // one-shot upload when the socket cannot be opened or DICTATION_STREAM=0).
        let app_ended = app.clone();
        let ended: vosk_desktop::EndSink = Box::new(move |text: String| {
            use tauri::Emitter;
            let _ = app_ended.emit("dictation-ended", text);
        });
        let live: vosk_desktop::LiveSink = Box::new(move |text: String| {
            use tauri::Emitter;
            let _ = app.emit("dictation-live", text);
        });
        return tokio::task::spawn_blocking(move || vosk_desktop::start(vosk_desktop::Engine::OpenAI, Some(live), Some(ended)))
            .await
            .map_err(|e| format!("start task join failed: {e}"))?;
    }
    #[cfg(not(any(target_os = "android", target_os = "linux")))]
    { let _ = app; }
    #[cfg(not(any(target_os = "android", target_os = "linux")))]
    Err("Rust mic capture is only available on Linux; use browser audio on Windows/macOS.".to_string())
}

#[tauri::command]
async fn stop_openai_recording() -> Result<String, String> {
    #[cfg(target_os = "android")]
    { return Err("Android uses the WebAudio path for OpenAI Whisper.".to_string()); }
    #[cfg(target_os = "linux")]
    {
        return tokio::task::spawn_blocking(vosk_desktop::stop)
            .await
            .map_err(|e| format!("stop task join failed: {e}"))?;
    }
    #[cfg(not(any(target_os = "android", target_os = "linux")))]
    Err("Rust mic capture is only available on Linux; use browser audio on Windows/macOS.".to_string())
}

// ============================================================================
// NEW: RUST-BASED NLP COMMANDS (Phases 1-3)
// ============================================================================

// check_question_worthiness → commands/safety.rs

// extract_entities → commands/nlp.rs
// extract_facts_from_question → commands/nlp.rs
// ============================================================================
// CONVERSATION ENGINE COMMANDS (Phase 5)
// ============================================================================

// check_memory_worthiness → commands/nlp.rs

// build_conversation_prompt → commands/conversation.rs
// ============================================================================
// NEW: EINSTEIN DEMO & CONTRADICTION DETECTION
// ============================================================================

// apply_einstein_seed → commands/onboarding.rs, data and loader in einstein_demo.rs

// Helper struct for pending memory data
#[derive(serde::Deserialize, Clone)]
pub struct PendingMemory {
    content: String,
    title: Option<String>,
    embedding: Vec<f32>,
    #[serde(default)]
    original_text: Option<String>,
}

/// Helper: Store pending memory with NLP enhancement
pub async fn store_pending_memory(
    pool: &sqlx::SqlitePool,
    pending: &PendingMemory,
    user_id: &str,
    session_id: &str,
) -> Result<i32, String> {
    let content_clone = pending.content.clone();
    let (entities, event_type, event_date, namespace) = tokio::task::spawn_blocking(move || {
        let enhancer = nlp_enhancer::NLPEnhancer::new();
        let enhancement = enhancer.enhance(&content_clone);
        let ents = enhancer.extract_entities(&content_clone);
        let entities_json = serde_json::json!(ents.iter().map(|e| {
            serde_json::json!({
                "word": e.word,
                "label": e.label,
                "score": e.score,
                "start": e.start,
                "end": e.end
            })
        }).collect::<Vec<_>>());
        (entities_json, enhancement.event_type, enhancement.event_date, enhancement.namespace)
    })
    .await
    .map_err(|e| format!("Failed to enhance memory: {}", e))?;

    let memory_id = memory::insert_memory(
        pool,
        pending.title.as_deref(),
        &pending.content,
        Some("conversation"),
        Some(session_id),
        Some(pending.embedding.clone()),
        None, None,
        Some(user_id),
        &namespace,
        true,  // is_syncable
        false, // is_shareable
        Some(entities),
        event_type.as_deref(),
        event_date,
        pending.original_text.as_deref(),
    ).await
    .map_err(|e| format!("Failed to insert memory: {}", e))?;

    Ok(memory_id)
}

// ============================================================================
// TAURI APP SETUP
// ============================================================================

// cleanup_expired_memories → commands/memory.rs
// ============================================================================
// ZChat Commands (Device-to-Device Messaging)
// ============================================================================

/// Send a chat message to a paired device
// ============================================================================
// WEB SEARCH COMMANDS
// ============================================================================



// get_memory_contradictions → commands/memory.rs
// get_namespaces → commands/memory.rs
// update_memory_link → commands/memory.rs
// get_full_memory_graph → commands/memory.rs
// ============================================================================
// ZYNKSYNC COMMANDS (Phase 9: Device-to-Device Sync)
// ============================================================================

use std::sync::Arc;
use tokio::sync::Mutex;
use zynksync::ZynkSyncService;

// Global ZynkSync service instance
pub(crate) static ZYNKSYNC_SERVICE: once_cell::sync::Lazy<Arc<Mutex<Option<Arc<ZynkSyncService>>>>> =
    once_cell::sync::Lazy::new(|| Arc::new(Mutex::new(None)));

// Global app handle for emitting events from HTTP server
pub static APP_HANDLE: once_cell::sync::Lazy<Arc<std::sync::Mutex<Option<tauri::AppHandle>>>> =
    once_cell::sync::Lazy::new(|| Arc::new(std::sync::Mutex::new(None)));

/// Cancellation registry for in-flight ZynkLink downloads, keyed by `relative_path`.
/// `download_to_custom_location` and `download_to_knowledge_base` register an
/// AtomicBool flag at start, poll it between streamed chunks, and remove it on
/// completion (or cancellation, or error). The `cancel_zynklink_download` Tauri
/// command flips the flag for a given key, causing the matching streaming loop
/// to break early, delete its .part file, and return Err("Canceled by user").
static DOWNLOAD_CANCELS: once_cell::sync::Lazy<
    std::sync::Mutex<std::collections::HashMap<String, Arc<std::sync::atomic::AtomicBool>>>,
> = once_cell::sync::Lazy::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

/// Set once the start-up thread is through with bringing the database up to date, whether
/// that worked or not. The sync server waits for it (KI-243): as it starts it writes this
/// device's row, and on a new database the table for that row is made by the set-up. The two
/// used to run side by side with nothing between them; when the server was the quicker one
/// it found no table, gave up, and pairing and sync stayed off until the next start.
static DB_SET_UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Waits until `flag` is set, looking every tenth of a second, for at most `limit`.
/// True when it was set in that time.
async fn wait_until_set(flag: &std::sync::atomic::AtomicBool, limit: std::time::Duration) -> bool {
    let began = std::time::Instant::now();
    while !flag.load(std::sync::atomic::Ordering::SeqCst) {
        if began.elapsed() >= limit {
            return false;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    true
}

#[cfg(test)]
mod wait_until_set_tests {
    use super::wait_until_set;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    #[tokio::test]
    async fn the_wait_ends_as_soon_as_the_flag_is_set() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        tokio::spawn(async {
            tokio::time::sleep(Duration::from_millis(250)).await;
            FLAG.store(true, Ordering::SeqCst);
        });
        let began = Instant::now();
        assert!(wait_until_set(&FLAG, Duration::from_secs(20)).await);
        let took = began.elapsed();
        assert!(took >= Duration::from_millis(200) && took < Duration::from_secs(5), "took {:?}", took);
    }

    #[tokio::test]
    async fn a_flag_that_is_never_set_does_not_hold_the_start_for_ever() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        let began = Instant::now();
        assert!(!wait_until_set(&FLAG, Duration::from_millis(300)).await);
        assert!(began.elapsed() >= Duration::from_millis(300));
    }

    #[tokio::test]
    async fn a_flag_already_set_costs_no_time() {
        static FLAG: AtomicBool = AtomicBool::new(true);
        let began = Instant::now();
        assert!(wait_until_set(&FLAG, Duration::from_secs(20)).await);
        assert!(began.elapsed() < Duration::from_millis(50));
    }
}

/// Auto-start HTTP server on app launch (shared by ZynkSync + ZynkLink)
/// This runs automatically in setup() - NOT a Tauri command
async fn auto_start_http_server() -> Result<(), String> {
    println!("[HTTP Server] Auto-starting shared server...");
    println!("[HTTP Server] Current directory: {:?}", std::env::current_dir());

    // Initialize user identity early
    match user_identity::get_identity() {
        Ok(identity) => {
            println!("[HTTP Server] ✅ Identity: user_id={}, device_id={}",
                identity.user_id, identity.device_id);
        }
        Err(e) => {
            println!("[HTTP Server] ⚠️ Warning: Could not initialize identity: {}", e);
        }
    }

    // Get database connection
    let db_url = crate::db::get_db_url();

    println!("[HTTP Server] Connecting to database...");
    let db_pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;
    println!("[HTTP Server] ✅ Database connected");

    // Get persistent device ID
    let device_id = user_identity::get_device_id()
        .map_err(|e| format!("Failed to get device ID: {}", e))?;

    let device_name = user_identity::get_device_name();

    println!("[HTTP Server] Device: {} ({})", device_name, device_id);

    // Load or generate this device's TLS certificate for encrypted LAN communication
    let data_dir = crate::db::get_app_data_dir();
    let (cert_pem, key_pem, cert_der) = match crate::tls::load_or_generate_cert(&data_dir) {
        Ok(v) => v,
        Err(e) => {
            println!("[HTTP Server] ❌ TLS certificate error: {}", e);
            return Err(format!("Failed to initialize TLS: {}", e));
        }
    };

    // Create ZynkSync service (but don't start auto-sync yet)
    // Use 60 second interval to match UI expectations
    let identity = crate::zynksync::SyncIdentity::from_files()
        .map_err(|e| format!("Failed to read identity for ZynkSync: {}", e))?;
    let service = Arc::new(ZynkSyncService::new(
        identity,
        None, // DEFAULT_SYNC_PORT
        db_pool,
        Some(60), // 60 second sync interval
        cert_pem,
        key_pem,
        cert_der,
    ));

    println!("[HTTP Server] Starting HTTP server on port {}...", crate::zynksync::DEFAULT_SYNC_PORT);
    match service.clone().start_http_server().await {
        Ok(port) => {
            println!("[HTTP Server] ✅ HTTP server started on port {}", port);
        }
        Err(e) => {
            println!("[HTTP Server] ❌ HTTP server failed: {}", e);
            return Err(format!("Failed to start HTTP server: {}", e));
        }
    };

    // Store service globally
    {
        let mut global_service = ZYNKSYNC_SERVICE.lock().await;
        *global_service = Some(service.clone());
    }

    println!("[HTTP Server] ✅ Server ready - ZynkSync and ZynkLink can now be used");

    // Check if sync was previously enabled and auto-start if so
    if load_sync_state().await {
        println!("[ZynkSync] Restoring previous sync state (was enabled)...");

        // Remove any corrupt device entries stored under this device's own IP
        crate::commands::zynksync::purge_self_referential_devices(&service.get_db_pool()).await;

        // Load devices from database
        if let Err(e) = service.load_devices().await {
            println!("[ZynkSync] ⚠️ Failed to load devices: {}", e);
        }
        if let Err(e) = service.rebuild_http_client().await {
            println!("[ZynkSync] ⚠️ Failed to rebuild HTTP client with peer certs: {}", e);
        }

        // No pairing code is made here. One is made when the person opens the ZynkSync
        // page, which asks for a fresh one each time. Until 2026-12-11 every start made
        // a code nobody had asked for, live for ten minutes, and printed it to the log.

        // Start auto-sync loop in background
        let service_clone = service.clone();
        tokio::spawn(async move {
            service_clone.start_auto_sync().await;
        });

        // Start message delivery loop in background
        let service_clone = service.clone();
        tokio::spawn(async move {
            service_clone.start_message_delivery_loop().await;
        });

        // Start heartbeat loop in background
        let service_clone = service.clone();
        tokio::spawn(async move {
            service_clone.start_heartbeat_loop().await;
        });

        println!("[ZynkSync] ✅ Auto-sync restored automatically");
    } else {
        println!("[ZynkSync] Sync was disabled - not auto-starting (click 'Start Sync' to enable)");
    }

    // Keep the Tokio runtime alive forever by blocking here
    // This prevents the runtime from dropping and killing the HTTP server task
    println!("[HTTP Server] Keeping runtime alive...");
    std::future::pending::<()>().await;

    Ok(())
}

/// Save sync state to file
pub async fn save_sync_state(enabled: bool) -> Result<(), String> {
    // Use the app data dir (Android-aware) rather than dirs::data_dir() which returns
    // None on Android — that's why sync state wasn't persisting across restarts.
    let state_dir = crate::db::get_app_data_dir();

    std::fs::create_dir_all(&state_dir)
        .map_err(|e| format!("Failed to create state directory: {}", e))?;

    let state_file = state_dir.join("sync_state.json");
    let state = serde_json::json!({ "sync_enabled": enabled });

    std::fs::write(&state_file, state.to_string())
        .map_err(|e| format!("Failed to write sync state: {}", e))?;

    Ok(())
}

/// Load sync state from file
async fn load_sync_state() -> bool {
    let state_file = crate::db::get_app_data_dir().join("sync_state.json");

    match std::fs::read_to_string(&state_file) {
        Ok(content) => {
            if let Ok(state) = serde_json::from_str::<serde_json::Value>(&content) {
                state.get("sync_enabled").and_then(|v| v.as_bool()).unwrap_or(false)
            } else {
                false
            }
        }
        Err(_) => false,
    }
}

/// Returns true if the message appears to be asking about time-sensitive information
/// that a local model cannot reliably answer from training data alone.

/// A fixed tag every build carries (see the start-up line).
const SHELL_TAG: &str = "tamarack-weir-9";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Disable GTK overlay scrollbars on Linux — they cause a ghost line flash
    // when modals open because GTK renders them at the OS level, not via CSS.
    #[cfg(target_os = "linux")]
    std::env::set_var("GTK_OVERLAY_SCROLLING", "0");
    // WebKitGTK's DMA-BUF renderer hangs on the Nvidia driver: the page stops repainting
    // while the window itself still moves (Matt's desktop, 2026-12-04, twice after a big
    // relayout on the Kits page; the web process's core had its main thread inside
    // libnvidia-eglcore). Tauri's documented workaround is this variable; set it only where
    // the Nvidia kernel module is loaded, and never over a value the user chose.
    // A fixed tag every build carries; it is the first line of a start in the log.
    println!("[Startup] shell {}", SHELL_TAG);

    #[cfg(target_os = "linux")]
    if std::path::Path::new("/proc/driver/nvidia/version").exists() && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        println!("[Startup] Nvidia driver present: WebKit's DMA-BUF renderer is off");
    }

    // Plugins are registered on the Builder, BEFORE setup, so Tauri initialises them
    // before any webview exists. They used to be registered inside setup() through
    // app.handle().plugin(), which initialises each plugin while holding the
    // PluginStore mutex. On Android the Rust event loop is its own thread, and the
    // UI thread takes that same mutex from the WebView's shouldOverrideUrlLoading
    // (on_navigation) while the first page loads; a mobile plugin's initialize()
    // meanwhile dispatches to the UI thread over JNI. Two fresh installs on the
    // OnePlus (2026-09-11, ANR traces 14:58 and 15:32) showed exactly that: the UI
    // thread parked on the PluginStore lock / a full event channel until the 5 s
    // ANR — a black screen the user had to kill. Timing-dependent, so it looked
    // intermittent.
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())   // directory selection (Knowledge Base)
        .plugin(tauri_plugin_shell::init())    // opening folders/URLs
        .plugin(tauri_plugin_opener::init());  // Android Intent system / xdg-open
    if cfg!(debug_assertions) {
        builder = builder.plugin(
            tauri_plugin_log::Builder::default()
                .level(log::LevelFilter::Info)
                .build(),
        );
    }

    builder
        .setup(|app| {
            crate::app_log::announce();
            // Ensure model directories exist in user data dir (for installed binary)
            let models_dir = crate::db::get_app_data_dir();
            std::fs::create_dir_all(models_dir.join("models/system")).ok();
            std::fs::create_dir_all(models_dir.join("models/user")).ok();

            // The data folder and the key files in it are this user's alone (KI-176).
            crate::env_file::close_data_folder(&crate::db::get_app_data_dir());

            // Load .env — check user data dir first (installed binary), then dev paths
            let data_dir_env = crate::db::get_app_data_dir().join(".env");
            if data_dir_env.exists() {
                println!("[Dotenv] Loading .env from: {}", data_dir_env.display());
                load_env_file(&data_dir_env);
                crate::commands::models::forget_removed_keys(&data_dir_env);
            } else {
                // Dev mode fallbacks
                let env_paths = [
                    "../../.env",
                    "../../../.env",
                    ".env",
                    "../../../../../../.env",
                ];
                for path in &env_paths {
                    if std::path::Path::new(path).exists() {
                        println!("[Dotenv] Loading .env from: {}", path);
                        load_env_file(std::path::Path::new(path));
                        break;
                    }
                }
                // Last resort: search upward
                let mut current_dir = std::env::current_dir().unwrap_or_default();
                for _ in 0..5 {
                    let env_file = current_dir.join(".env");
                    if env_file.exists() {
                        println!("[Dotenv] Found .env at: {:?}", env_file);
                        load_env_file(&env_file);
                        break;
                    }
                    if !current_dir.pop() { break; }
                }
            }

            // (dialog / shell / opener / log plugins are registered on the Builder
            // above — see the comment there for why not here.)

            // Store app handle globally for HTTP server event emission
            {
                let mut global_app_handle = APP_HANDLE.lock()
                    .map_err(|e| format!("APP_HANDLE mutex poisoned: {}", e))?;
                *global_app_handle = Some(app.handle().clone());
                // The memory job queue's worker (memory_jobs.rs): one per process, started
                // once the window can be told about progress; pending rows from the last
                // run are picked up here too (2026-10-24).
                crate::memory_jobs::ensure_worker(std::sync::Arc::new(crate::response_sink::TauriSink::new(app.handle().clone())));
                // To-do reminders (todo.rs, 2026-12-07): the phone's alarms follow the list. Once a
                // minute, so a task with a time that arrives by sync from another device rings
                // here too; nothing is handed over when the list has not changed.
                #[cfg(target_os = "android")]
                tauri::async_runtime::spawn(async {
                    loop {
                        if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                            crate::todo::push_reminders(&pool).await;
                            pool.close().await;
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                    }
                });
                // Embedding scheme change (title + fact, 2026-10-25): re-embed once, in the background.
                tauri::async_runtime::spawn(async {
                    // Memories whose event_date is a bare "YYYY-MM-DD" (older builds bound the
                    // date without a time; seven such rows reached the desktop by sync) fail the
                    // datetime reader and emptied the Memory Manager (2026-10-26). Give them a
                    // midnight time, once, before anything reads them.
                    if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                        // Keys this device recorded but no longer holds (a cut .env, KI-100) go
                        // back into the environment and the file before anything needs them.
                        match crate::sync_outbox::restore_env_from_secrets(&pool).await {
                            Ok(n) if n > 0 => println!("[Dotenv] {} key(s) restored from this device's own records", n),
                            Ok(_) => {}
                            Err(e) => eprintln!("[Dotenv] could not restore keys: {}", e),
                        }
                        // After the line above, so that a sign-in put back from the records counts.
                        crate::commands::models::forget_own_storage_when_signed_in(&pool).await;
                        match crate::kits::seed_shared_settings(&pool).await {
                            Ok(n) if n > 0 => println!("[Kits] {} setting(s) queued for the other devices", n),
                            Ok(_) => {}
                            Err(e) => eprintln!("[Kits] could not queue settings: {}", e),
                        }
                        match sqlx::query("UPDATE memories SET event_date = event_date || 'T00:00:00+00:00' WHERE event_date IS NOT NULL AND length(event_date) = 10").execute(&pool).await {
                            Ok(r) if r.rows_affected() > 0 => println!("[Memory] gave {} date-only event dates a time", r.rows_affected()),
                            Ok(_) => {}
                            Err(e) => eprintln!("[Memory] event_date repair: {}", e),
                        }
                        pool.close().await;
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(12)).await;
                    match sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                        Ok(pool) => {
                            if let Err(e) = crate::memory::reembed_if_scheme_changed(&pool).await { eprintln!("[Memory] re-embed: {}", e); }
                            // Replies stored with a glued "MEMORY: yes|no" before 2026-10-25: cut it off once.
                            for marker in ["MEMORY: no", "MEMORY: yes"] {
                                let n = marker.len() as i64;
                                match sqlx::query("UPDATE conversation_messages SET content = rtrim(substr(content, 1, length(content) - ?)) WHERE role = 'assistant' AND content LIKE ?")
                                    .bind(n).bind(format!("%{}", marker)).execute(&pool).await {
                                    Ok(r) if r.rows_affected() > 0 => println!("[ConvHistory] removed a stored {} from {} replies", marker, r.rows_affected()),
                                    Ok(_) => {}
                                    Err(e) => eprintln!("[ConvHistory] marker cleanup: {}", e),
                                }
                            }
                        }
                        Err(e) => eprintln!("[Memory] re-embed: db: {}", e),
                    }
                });
                println!("[Tauri] ✅ App handle stored globally for event emission");
            }

            println!("[Tauri] Pure Rust backend - NO Flask dependency");
            println!("[Tauri] All operations: local embeddings, DB access, LLM calls");

            // Warmup BERT NER on startup so first duplicate check is fast (3-5s instead of 19s)
            std::thread::spawn(|| {
                println!("[Startup] 🔥 Pre-loading BERT NER model...");
                let start = std::time::Instant::now();
                let enhancer = nlp_enhancer::NLPEnhancer::new();
                let duration = start.elapsed();

                // Test it to ensure it's fully loaded
                let _ = enhancer.extract_entities("Warmup test");

                println!("[Startup] ✅ BERT NER ready ({:.2}s) - First duplicate check will be fast!", duration.as_secs_f32());
            });

            // The sentences each message is compared with to decide which kits it is for
            // (kits::route_kits): computed once here, a little after the start, so the
            // first message does not wait for them.
            crate::kits::warm_routing();

            // From here on what the cloud models are sent and send back is counted
            // (usage_log.rs). Tests and benches never get here, so they count nothing.
            crate::usage_log::start();

            // Auto-initialize system memories, KB docs, and conversation history tables
            std::thread::spawn(|| {
                println!("[System] 🌱 Checking for system initialization...");

                // Create a new Tokio runtime for this thread
                let rt = tokio::runtime::Runtime::new().expect("Failed to create Tokio runtime");
                rt.block_on(async {
                    // Run migrations and set up all tables (idempotent, sqlx tracks versions)
                    match crate::db::create_pool().await {
                        Ok(pool) => {
                            println!("[System] ✅ Database migrations complete");
                            match conversation_history::ensure_tables(&pool).await {
                                Ok(_) => println!("[System] ✅ Conversation history tables ready"),
                                Err(e) => eprintln!("[System] ⚠️ Conversation history table setup error: {}", e),
                            }
                            // The tables are there: the sync server may start (KI-243).
                            DB_SET_UP.store(true, std::sync::atomic::Ordering::SeqCst);
                            // Pictures are kept for the five threads last written to; other
                            // devices may have written to newer ones since this one last ran.
                            crate::thread_pictures::tidy(&pool).await;
                            // The queue for the other devices is trimmed here too, not
                            // only inside an exchange with one (sync_outbox::tidy_queue).
                            if let Err(e) = crate::sync_outbox::tidy_queue(&pool).await {
                                eprintln!("[System] ⚠️ Could not tidy the sync queue: {}", e);
                            }
                        }
                        Err(e) => {
                            eprintln!("[System] ⚠️ DB migration error: {}", e);
                            // The server is not kept waiting for a set-up that will not come.
                            DB_SET_UP.store(true, std::sync::atomic::Ordering::SeqCst);
                        }
                    }

                    // Seed system memories (idempotent - only creates if missing)
                    match commands::onboarding::seed_system_memories().await {
                        Ok(msg) => println!("[System] ✅ {}", msg),
                        Err(e) => eprintln!("[System] ⚠️ System memory seed error: {}", e),
                    }

                    // The built-in guides: copied and indexed once per shipped set, 20 s after
                    // start so the embedding work never sits in front of the first question.
                    tauri::async_runtime::spawn(async {
                        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
                        match commands::onboarding::index_system_documentation().await {
                            Ok(msg) => println!("[System KB] ✅ {}", msg),
                            Err(e) => eprintln!("[System KB] ⚠️ Built-in guide indexing error: {}", e),
                        }
                    });

                    println!("[System] 🎉 First-time initialization complete (if needed)");
                });
            });

            // Auto-start HTTP server for ZynkSync and ZynkLink
            // This allows both systems to work independently:
            // - ZynkSync: Memory syncing between your devices (same user_id)
            // - ZynkLink: File sharing with other users (different user_id)
            // The server handles both on port 57963 with separate endpoints
            std::thread::spawn(move || {
                println!("[HTTP Server] Thread spawned, creating Tokio runtime...");
                match tokio::runtime::Runtime::new() {
                    Ok(runtime) => {
                        println!("[HTTP Server] ✅ Tokio runtime created");
                        runtime.block_on(async {
                            // Not before the database is set up (KI-243). Two minutes at most:
                            // after that it starts as it always did.
                            if !wait_until_set(&DB_SET_UP, std::time::Duration::from_secs(120)).await {
                                eprintln!("[HTTP Server] ⚠️ The database set-up was not through after two minutes; starting anyway");
                            }
                            println!("[HTTP Server] Starting shared server for ZynkSync + ZynkLink...");
                            match auto_start_http_server().await {
                                Ok(_) => println!("[HTTP Server] ✅ Server started - ZynkSync and ZynkLink ready"),
                                Err(e) => eprintln!("[HTTP Server] ⚠️ Failed to start: {}", e),
                            }
                        });
                    }
                    Err(e) => {
                        eprintln!("[HTTP Server] ❌ Failed to create Tokio runtime: {}", e);
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Cloud backup commands
            commands::backup::get_backup_key,
            commands::backup::get_backup_key_status,
            commands::backup::acknowledge_backup_key,
            commands::report::build_problem_report,
            commands::report::save_problem_report,
            commands::report::app_version,
            commands::memory_report::get_memory_report,
            commands::memory_report::enrich_memory_backlog,
            commands::memory_report::list_requested_memory_ids,
            commands::backup::derive_key_from_passphrase,
            commands::backup::use_saved_backup_key,
            commands::backup::get_r2_config_status,
            commands::backup::backup_memories_to_r2,
            commands::backup::check_r2_key,
            commands::backup::restore_memories_from_r2,
            commands::backup::get_backup_reminder,
            commands::backup::snooze_backup_reminder,
            commands::zynk_backup::zynk_backup_state,
            commands::zynk_backup::problem_report_can_send,
            commands::zynk_backup::send_problem_report,
            commands::zynk_backup::zynk_backup_send_code,
            commands::zynk_backup::zynk_backup_sign_in,
            commands::zynk_backup::zynk_backup_sign_out,
            commands::zynk_backup::zynk_backup_pay_url,
            commands::zynk_backup::zynk_backup_manage_url,
            // Model and API key commands
            commands::models::get_models,
            commands::models::ollama_status,
            commands::models::open_models_folder,
            commands::models::list_user_models,
            commands::models::delete_user_model,
            commands::models::list_local_model_files,
            commands::models::models_user_dir,
            commands::models::add_model_from_file,
            commands::models::move_user_model,
            commands::models::get_api_keys,
            commands::models::set_api_key,
            commands::models::check_openai_key,
            commands::models::set_preferred_backend,
            commands::user_identity::get_device_name,
            commands::user_identity::has_custom_device_name,
            commands::user_identity::set_device_name,
            commands::user_identity::set_current_session,
            commands::user_identity::get_current_session,
            commands::models::remove_api_key,
            commands::models::propagate_api_key,
            commands::models::propagate_api_keys,
            commands::models::fetch_custom_models,
            commands::models::pull_ollama_model,
            commands::models::stop_ollama_model,
            commands::chat::send_message_with_memory,
            commands::chat::cancel_generation,
            commands::chat::run_ensemble,
            commands::memory::list_memories,
            commands::memory::find_memory_source,
            commands::memory::update_memory,
            commands::memory::update_memory_original_text,
            commands::memory::keep_memory,
            commands::memory::list_pending_memory_cards,
            commands::memory::answer_memory_card,
            commands::memory::delete_memory,
            commands::memory::restore_memory,
            commands::memory::resolve_stored_conflict,
            commands::memory::get_memory,
            // Onboarding
            commands::onboarding::store_onboarding_response,
            commands::onboarding::complete_onboarding,
            commands::onboarding::seed_system_memories,
            commands::onboarding::index_system_documentation,
            // Memory links/relationships (Pure Rust)
            commands::memory::get_memory_links,
            commands::memory::get_memory_graph,
            commands::memory::create_memory_link,
            commands::memory::delete_memory_link,
            commands::memory::update_memory_link,
            commands::memory::get_memory_contradictions,
            commands::memory::get_full_memory_graph,
            commands::memory::get_namespaces,
            // NEW: Einstein demo & contradiction detection (Pure Rust)
            commands::onboarding::apply_einstein_seed,
            commands::memory::pre_check_memory,
            commands::memory::resolve_conflict,
            commands::memory::resolve_memory_conflict_v2,
            // Safety and containment commands
            commands::safety::check_containment,
            commands::safety::set_containment_mode,
            commands::safety::get_containment_mode,
            commands::safety::initialize_safety_models,
            // Whisper: Local speech-to-text
            transcribe_audio,
            start_vosk_recording,
            stop_vosk_recording,
            start_openai_recording,
            stop_openai_recording,
            // NEW: Rust-based NLP commands (Phases 1-3)
            commands::safety::check_question_worthiness,
            commands::nlp::extract_entities,
            commands::nlp::extract_facts_from_question,
            // NEW: Rust-based conversation engine commands (Phase 5)
            commands::nlp::check_memory_worthiness,
            commands::conversation::build_conversation_prompt,
            // NEW: Ephemeral memory cleanup (Phase 6 - HIPAA)
            commands::memory::cleanup_expired_memories,
            // ZChat commands (Device-to-Device Messaging)
            commands::zchat::zchat_send_message,
            commands::zchat::zchat_get_messages,
            commands::zchat::zchat_deliver_messages,
            commands::zchat::zchat_mark_delivered,
            commands::zchat::zchat_mark_read,
            commands::zchat::zchat_get_unread_count,
            commands::zchat::zchat_mark_all_read_from_device,
            commands::zchat::zchat_clear_history,
            commands::zchat::zchat_get_undelivered_messages,
            // ZynkSync commands
            commands::zynksync::start_zynksync,
            commands::zynksync::stop_zynksync,
            commands::zynksync::get_zynksync_status,
            commands::zynksync::get_zynksync_peers,
            commands::zynksync::sync_to_peer,
            commands::zynksync::request_device_pairing,
            commands::zynksync::verify_pairing_code,
            commands::zynksync::add_zynksync_device,
            commands::zynksync::expel_zynksync_device,
            commands::zynksync::unsync_and_reset_identity,
            commands::zynksync::get_zynksync_pairing_code,
            commands::zynksync::broadcast_sync_to_all_peers,
            commands::zynksync::get_local_ip,
            // Memory management
            commands::zynksync::clear_all_memories,
            commands::conversation::clear_conversation_history,
            commands::utils::read_text_file,
            commands::utils::read_attachment_text,
            commands::utils::read_file_base64,
            // User identity
            commands::user_identity::get_user_identity,
            commands::user_identity::set_user_identity,
            commands::user_identity::reset_user_identity,
            commands::user_identity::migrate_user_memories,
            // Sync codes
            // ZynkLink - File Sharing
            commands::zynklink::generate_zynklink_code,
            commands::zynklink::link_with_zynklink_code,
            commands::zynklink::list_zynklink_pairings,
            commands::zynklink::revoke_zynklink_pairing,
            commands::zynklink::toggle_zynklink_pause,
            commands::zynklink::share_directory,
            commands::zynklink::unshare_directory,
            commands::zynklink::list_my_shared_directories,
            commands::zynklink::list_remote_directories,
            commands::zynklink::scan_shared_directory,
            commands::zynklink::list_shared_files,
            commands::zynklink::get_shared_file_path,
            commands::zynklink::download_to_knowledge_base,
            commands::zynklink::download_to_custom_location,
            commands::zynklink::cancel_zynklink_download,
            commands::zynklink::remove_shared_file,
            commands::zynklink::move_shared_file,
            commands::checkin::next_memory_checkin,
            commands::checkin::answer_memory_checkin,
            commands::checkin::get_checkin_enabled,
            commands::kits::list_kits,
            commands::kits::set_kit_enabled,
            commands::kits::redeem_kit_code,
            commands::kits::kit_items,
            commands::kits::kit_add_item,
            commands::kits::kit_set_item_state,
            commands::kits::kit_remove_item,
            commands::kits::kit_forget_item,
            commands::kits::kit_set_quantity,
            commands::kits::todo_due,
            commands::kits::todo_ring_stopped,
            commands::kits::todo_clear_time,
            commands::kits::todo_save_reminder,
            commands::kits::todo_not_repeated_note,
            commands::kits::kitchen_meals, commands::kits::kitchen_meal_add, commands::kits::kitchen_meal_set, commands::kits::kitchen_meal_keep, commands::kits::kitchen_freeze, commands::kits::kitchen_prep, commands::kits::kitchen_prep_frozen, commands::kits::kitchen_week, commands::kits::kitchen_plan_set, commands::kits::kitchen_plan_clear, commands::kits::kitchen_plan_made, commands::kits::kitchen_plan_keep, commands::kits::kitchen_plan_drop_suggested, commands::kits::kitchen_meal_forget,
            commands::kits::kitchen_recipes, commands::kits::kitchen_recipe_add, commands::kits::kitchen_recipe_set, commands::kits::kitchen_recipe_note, commands::kits::kitchen_recipe_forget, commands::kits::kitchen_reply_recipe, commands::kits::kitchen_reply_save,
            commands::kits::kit_finish_shopping,
            commands::kits::diet_view, commands::kits::diet_log, commands::kits::diet_update, commands::kits::diet_delete,
            commands::kits::diet_estimate, commands::kits::diet_estimate_model, commands::kits::diet_forget_own, commands::kits::diet_own_foods, commands::kits::diet_favorites, commands::kits::diet_favorite_keep, commands::kits::diet_favorite_forget, commands::kits::diet_favorite_log, commands::kits::diet_progress, commands::kits::diet_weight_set, commands::kits::diet_weight_delete, commands::kits::diet_delete_history, commands::kits::diet_export, commands::kits::diet_online_search, commands::kits::diet_online_apply, commands::kits::diet_log_product, commands::kits::diet_alternatives, commands::kits::scan_lookup, commands::kits::scan_remember, commands::kits::scan_to_kitchen, commands::kits::save_reply_document,
            commands::kits::forget_kit,
            commands::checkin::set_checkin_enabled,
            commands::zynklink::get_linked_devices,
            // External file/folder opening + Knowledge Base
            commands::knowledge_base::open_external_file,
            commands::knowledge_base::open_external_folder,
            commands::knowledge_base::open_external_url,
            commands::knowledge_base::scan_knowledge_base,
            commands::knowledge_base::search_knowledge_base,
            commands::knowledge_base::read_knowledge_base_file,
            commands::knowledge_base::get_kb_folder_path,
            commands::knowledge_base::open_kb_folder_in_explorer,
            commands::knowledge_base::index_kb_document,
            commands::knowledge_base::list_kb_documents,
            commands::knowledge_base::remove_kb_document,
            commands::knowledge_base::delete_kb_file,
            commands::knowledge_base::clear_all_kb_documents,
            commands::knowledge_base::search_kb,
            commands::knowledge_base::index_snapin_notes,
            // Once-a-day version check (2026-11-26)
            commands::update_check::check_for_update,
            // Web search
            commands::web_search::search_web,
            commands::web_search::execute_web_search,
            voice_prefs::set_voice_pref,
            // Conversation History
            commands::conversation::list_conversation_sessions,
            commands::conversation::get_latest_thread,
            commands::conversation::close_thread,
            commands::conversation::is_thread_closed,
            commands::conversation::seal_thread,
            commands::conversation::log_web_search_answer,
            commands::conversation::add_ensemble_to_thread,
            commands::conversation::verify_seal_file,
            commands::conversation::verify_seal_text,
            commands::conversation::seal_signer_key,
            commands::conversation::get_conversation_messages,
            commands::conversation::thread_pictures,
            commands::conversation::search_conversations,
            usage_log::get_cloud_usage,
            commands::conversation::delete_conversation_session,
            commands::conversation::set_session_pinned,
            commands::conversation::set_session_title, commands::conversation::name_thread_now,
            // Feedback / training data collection
            commands::conversation::store_message_feedback,
            // Setup wizard
            commands::setup_wizard::check_needs_setup,
            commands::setup_wizard::download_system_models,
            commands::setup_wizard::zb_model_status,
            commands::setup_wizard::download_user_model,
        ])
        .on_window_event(|_window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                println!("[Cleanup] Window closing - sending goodbye to peers...");

                // Send goodbye to all paired peers so they mark us offline immediately
                std::thread::spawn(|| {
                    let rt = match tokio::runtime::Runtime::new() {
                    Ok(rt) => rt,
                    Err(e) => { eprintln!("[Cleanup] Failed to create runtime: {}", e); return; }
                };
                    rt.block_on(async {
                        let guard = ZYNKSYNC_SERVICE.lock().await;
                        if let Some(service) = guard.as_ref() {
                            service.send_goodbye_to_peers().await;
                        }
                    });
                }).join().ok();

                println!("[Cleanup] Window closing - cleaning up child processes...");

                // Kill React dev server and npm processes (Linux/macOS)
                #[cfg(target_os = "linux")]
                {
                    // Kill React dev server
                    let _ = std::process::Command::new("pkill")
                        .args(&["-9", "-f", "react-scripts start"])
                        .output();

                    // Kill npm tauri processes
                    let _ = std::process::Command::new("pkill")
                        .args(&["-9", "-f", "npm run tauri"])
                        .output();

                    // Kill anything on port 3000
                    if let Ok(output) = std::process::Command::new("lsof")
                        .args(&["-ti", ":3000"])
                        .output()
                    {
                        if let Ok(pids) = String::from_utf8(output.stdout) {
                            for pid in pids.lines() {
                                let _ = std::process::Command::new("kill")
                                    .args(&["-9", pid])
                                    .output();
                            }
                        }
                    }

                    println!("[Cleanup] ✓ Cleaned up dev server and ports");
                }

                // Kill processes on Windows
                #[cfg(target_os = "windows")]
                {
                    // Kill node processes
                    let _ = std::process::Command::new("taskkill")
                        .args(["/F", "/IM", "node.exe"])
                        .output();

                    // Kill anything on port 3000
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "for /f \"tokens=5\" %a in ('netstat -aon ^| find \":3000\" ^| find \"LISTENING\"') do taskkill /F /PID %a"])
                        .output();

                    println!("[Cleanup] ✓ Cleaned up dev server and ports");
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// Read a settings file into the process environment, line by line. One line the
/// loader cannot read is reported and skipped; the rest still load (KI-083: the
/// `dotenv` crate stopped at the first bad line, which on Windows was line one).
fn load_env_file(path: &std::path::Path) {
    match crate::env_file::load(path) {
        Ok((n, skipped)) if skipped.is_empty() => println!("[Dotenv] {} setting(s) loaded", n),
        Ok((n, skipped)) => println!("[Dotenv] {} setting(s) loaded; could not read line(s) {:?} of {}", n, skipped, path.display()),
        Err(e) => println!("[Dotenv] Could not read {}: {}", path.display(), e),
    }
}

#[cfg(test)]
mod link_floor_tests {
    use super::*;
    fn rel(t: &str, c: Option<f32>) -> RelationshipClassification {
        RelationshipClassification { memory_id: 1, relationship_type: t.to_string(), reason: String::new(), confidence: c }
    }
    #[test]
    fn links_under_the_floor_are_dropped_and_confident_ones_kept() {
        let out = apply_link_floor(vec![rel("reminds_of", Some(0.4)), rel("elaborates", Some(0.9)), rel("supports", Some(0.7))], 0.7);
        let kinds: Vec<&str> = out.iter().map(|r| r.relationship_type.as_str()).collect();
        assert_eq!(kinds, vec!["elaborates", "supports"]);
    }
    #[test]
    fn on_device_links_pass_the_dropped_types_list_and_updates_become_a_question() {
        let out = filter_local_links(vec![rel("related", Some(0.92)), rel("updates", Some(0.9)), rel("contradicts", None), rel("none", Some(0.5))]);
        let kinds: Vec<&str> = out.iter().map(|r| r.relationship_type.as_str()).collect();
        let kept: Vec<&str> = ["related", "contradicts", "contradicts", "none"].into_iter().filter(|t| !LOCAL_DROPPED_LINK_TYPES.contains(t)).collect();
        assert_eq!(kinds, kept);
        assert!(out[1].reason.starts_with("Possibly an update"));
    }
    #[test]
    fn none_and_unscored_links_pass_through() {
        let out = apply_link_floor(vec![rel("none", Some(0.1)), rel("contradicts", None)], 0.7);
        assert_eq!(out.len(), 2);
    }
}
