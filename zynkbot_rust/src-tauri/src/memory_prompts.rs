//! The memory pipeline's prompts, in one place (2026-10-24).
//!
//! After a message the app runs up to three calls: 1) does the message hold anything to
//! store (on the cloud, a yes/no line at the end of the reply; on the phone, folded into
//! call 2); 2) the facts, each with its title, date, tags, tone and named things (this
//! file); 3) how each fact relates to similar memories (lib.rs ask_llm_for_relationships).
//! The "Remember:" command bypasses all three and stores the words as said.
//!
//! The wording is scored by the memory bench (labs/memory_bench) before it reaches a phone.

use chrono::NaiveDate;
use crate::memory_extras::{self, MemoryExtras};

/// Memories one message may produce at most. Three with the model on the device, eight
/// with a cloud model (Matt, 2026-12-12: "we limited memory extraction to 3 when we were
/// first coming up with the system ... maybe set a much larger limit"). Measured that day
/// on ten messages holding 45 facts: nothing was lost at three, but a cloud model squeezed
/// five facts into one long memory; at eight it wrote one memory for each. The model on the
/// device writes one long memory either way, and at eight it kept more that were not wanted
/// (6 against 3 on the standing 88 messages), so its limit stays.
pub const MAX_FACTS_ON_DEVICE: usize = 3;
pub const MAX_FACTS_CLOUD: usize = 8;
pub fn max_facts(on_device: bool) -> usize { if on_device { MAX_FACTS_ON_DEVICE } else { MAX_FACTS_CLOUD } }

/// Call 2: the facts in `message` about `subject`, as JSON. `recent_turns` is the last
/// exchange or two, so "she" and "it" resolve; facts are taken from the message only.
pub fn extraction_prompt(message: &str, subject: &str, recent_turns: Option<&str>, today: NaiveDate) -> String {
    extraction_prompt_with(message, subject, recent_turns, today, false)
}

/// Call 2 for a message that came with pictures (2026-12-10). Matt sent a screenshot of his
/// business details and asked for them to be saved: the reply read the picture and said it
/// was saving them, and call 2, handed the typed words alone, found nothing. The cloud
/// prompt, with what a picture adds; `pictures` is how many go with the call. Only a cloud
/// model reads pictures, so there is no slim form. A picture counts only where the message
/// asks to keep what it shows: with a looser wording ("or presents the picture as theirs")
/// both Claude and GPT kept a registry page's numbers two times in three when the words only
/// asked a question about it (labs/memory_bench/cases_pictures.json, p07).
pub fn extraction_prompt_pictures(message: &str, subject: &str, recent_turns: Option<&str>, today: NaiveDate, pictures: usize) -> String {
    let base = extraction_prompt_with(message, subject, recent_turns, today, false);
    if pictures == 0 { return base; }
    let last = format!("\n\n{subject}'s message: \"");
    let Some(at) = base.rfind(&last) else { return base };
    let (these, its) = if pictures == 1 { ("The picture attached here came with the message.", "the picture") } else { ("The pictures attached here came with the message.", "a picture") };
    let about = format!(
"\n\n{these} Where the message asks to save, keep, note or remember what {its} shows, also list the facts it shows about {subject}: read them from the picture and keep every name, address, date and number exactly as written there, with what belongs together in one fact so that nothing asked for is left out. Where the message does not ask for that, {its} gives no fact, whatever it shows, and only the typed words count.");
    format!("{}{}{}", &base[..at], about, &base[at..])
}

/// Does the message ask to keep something? The app's own rule for when a message's pictures
/// go to call 2 at all (2026-12-10). The wording above was not enough alone: asked only
/// what a made-up bank letter meant, Claude still listed its account number two runs in
/// three. So without one of these words the pictures stay out of call 2, as they always
/// were, and nothing a picture shows can reach memory. With one, the model still judges
/// whether the request is about the picture ("what store sells this?" passes here).
pub fn asks_to_keep(message: &str) -> bool {
    let low = message.to_lowercase().replace(['\u{2019}', '\u{2018}'], "'");
    let words: Vec<&str> = low.split(|c: char| !(c.is_alphanumeric() || c == '\'')).map(|w| w.trim_matches('\'')).filter(|w| !w.is_empty()).collect();
    const WORDS: &[&str] = &["save", "saved", "keep", "remember", "store", "stored", "memorize", "memorise", "note", "noted", "jot", "retain"];
    if words.iter().any(|w| WORDS.contains(w)) { return true; }
    let said = format!(" {} ", words.join(" "));
    ["don't forget", "dont forget", "do not forget", "write down", "write this down", "write that down", "write it down", "write these down",
     "hold on to", "hold onto", "hang on to", "hang onto", "for future reference", "for later", "on file", "for your records", "for my records",
     "your memory", "my memory", "to memory", "in memory", "your memories", "my memories"]
        .iter().any(|p| said.contains(&format!(" {p} ")))
}

/// What the model that writes the reply is told when a picture came with words that ask to
/// keep something (2026-12-10, appended to the "Pictures attached" block). Without it the
/// reply and the app disagreed in live runs on a made-up registry page: Claude, told since
/// 2026-12-09 that memory holds only what the user says, answered that it could not keep a
/// document and asked for the facts to be typed out; GPT offered to leave the tax number
/// out while call 2 kept it. The model still judges whether the request is about the
/// picture ("how do I keep this plant alive?" also has the word).
pub const PICTURE_KEEP_LINE: &str = "\nIf the user is asking you to save, keep or remember what a picture shows: the app does that itself after your reply. It reads the picture and stores what it shows about the user in memory, as short facts with the names and numbers as written there. So do not refuse, do not offer to leave parts out and do not ask them to type it: say in a few words that it is being saved, and end with MEMORY: yes.";

/// What the fact-listing call is told about the "passing" mark, which takes a memory out of
/// recall two weeks later. The first wording (2026-10-26) named "an errand, where something
/// is parked, an appointment, a trip", and the models put the mark on far more: a flu shot
/// of two months before, kitchen cabinets being built for a customer, a trip of three years
/// ago. In the second half of the memory check (2026-12-26, known issue 261) three models
/// marked 38, 46 and 23 of a made-up person's lasting facts. The wording now ties the mark
/// to what is still ahead or going on, and says what never gets it (Matt, 2026-12-26: "Go
/// ahead and fix the passing mark.").
pub(crate) fn passing_rule(subject: &str, slim: bool) -> String {
    if slim && !new_passing_rule_on_device() {
        return format!("true when the fact is over in days or weeks (an errand, where something is parked, an appointment, a trip, how {subject} feels this week); false when it stays true about {subject} (who they are, what they own, the people in their life, habits, health, likes)");
    }
    format!("true only for something still ahead or going on right now that will be over within days or weeks and is of no use after that (an appointment or an errand not yet done, where something is parked today, a delivery on its way, a trip this week, how {subject} feels this week); false for everything else: who they are, what they own, the people in their life, habits, health, likes, their work and the jobs they are doing, plans and wishes with no day set, and anything that has already happened, however small, because it stays true that it happened")
}

/// Does the model on the device get the new wording too? It was tuned on the first one.
/// Measured on 2026-12-26 with the made-up person (`labs/memory_check`); a test run can ask
/// for either with MEMORY_PASSING_RULE_ON_DEVICE=old or new.
const NEW_PASSING_RULE_ON_DEVICE: bool = true;

fn new_passing_rule_on_device() -> bool {
    #[cfg(test)]
    if let Ok(which) = std::env::var("MEMORY_PASSING_RULE_ON_DEVICE") {
        return which == "new";
    }
    NEW_PASSING_RULE_ON_DEVICE
}

/// `slim` (the phone, 2026-10-24): fact, title and date only. The 4B writes JSON at about
/// three tokens a second under the grammar, and tags, tone and named things cost it sixty
/// tokens a fact; the on-device name finder (nlp_enhancer) fills those instead.
pub fn extraction_prompt_with(message: &str, subject: &str, recent_turns: Option<&str>, today: NaiveDate, slim: bool) -> String {
    let namespaces = memory_extras::CANONICAL_NAMESPACES.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ");
    let context = match recent_turns.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => format!("The conversation just before this message, so you know who or what the message refers to: when the message only points at someone or something ('he', 'the new shampoo', 'that cream') and this names them, use the name. Facts that appear only here, and not in the message, are not listed.\n{t}\n\n"),
        None => String::new(),
    };
    format!(
"Today's date is {today}.

{context}Read {subject}'s message below. List the personal facts about {subject} in it, up to {max}, one sentence per fact, keeping the message's own words and every detail (names, places, dates, numbers): the people in their life, where they live and go, their work and past work, health, how they are feeling, what they own and the services they use, routines and habits, plans and events, likes and dislikes, the beliefs, opinions and values they state as their own (what they hold to be true or right; not a question or an idea they are only weighing), names and numbers they ask to keep.

Rules: only what the message states, nothing guessed. A fact must say what it is about: a thing the message calls only 'that serum thing' or 'the stuff', with no name for it in the conversation before, is not identified and gives no fact, even when the rest of the message does. A thing {subject} only mentions, that is not theirs (a neighbor's new gadget), is not a fact about {subject}. {max} is a ceiling, not a target; most messages hold one fact or none. One thing with its details is one fact: 'I'm flying to Denver Thursday for my nephew's wedding' is one fact (where, when, why together), not three. What {subject} asks is not a fact, but what {subject} states while asking is: 'Raspberry pie is my favorite. What's a good recipe?' holds one fact, that raspberry pie is {subject}'s favorite, because {subject} states it. 'Could I put salt in my coffee?' holds none, because {subject} only asks; a question says nothing about what {subject} does or has. Nothing from text {subject} quotes, pastes or asks to translate. Greetings and thanks are not facts.{keep_rule} If the message holds no fact about {subject}, write NONE.

For each fact give:
- \"fact\": one sentence in the third person, starting with \"{subject}\"
- \"title\": up to 50 characters
- \"event_date\": when it happened, as \"YYYY-MM-DD\", only if the message says or clearly implies it (\"yesterday\", \"last Tuesday\", \"in 2019\"), resolved against today's date; otherwise null. Never guess a year.
- \"passing\": {passing_rule}
{extra_fields}
Answer with JSON only, in this shape:
{shape}

{subject}'s message: \"{message}\"",
        today = today.format("%Y-%m-%d"),
        max = max_facts(slim),
        passing_rule = passing_rule(subject, slim),
        message = message.replace('"', "'"),
        // 2026-12-23: after "Please note that the dentist's office moved to 12 Mill Road" one
        // model in three listed nothing, because the office is not a fact about the person.
        // The phone's model was tuned on the prompt without this sentence and keeps it so.
        keep_rule = if slim { String::new() } else { format!(" What {subject} asks to have remembered, noted, saved or written down is a fact to list even when it is not about {subject}; write it as it was said, and such a fact need not start with {subject}: 'Remember that the gate code is 4417' gives 'The gate code is 4417.'") },
        extra_fields = if slim { String::new() } else { format!("- \"namespace\": one of {namespaces}; \"personal\" only when nothing more specific fits\n- \"tags\": 1 to 3 short lowercase topic words\n- \"tone\": {subject}'s tone in the message, one of \"positive\", \"neutral\", \"negative\", \"frustrated\", \"anxious\", \"excited\"\n- \"entities\": the people, places, organisations and named things in the fact, each as {{\"name\": \"...\", \"kind\": \"person|place|org|thing\"}}; [] if none\n") },
        shape = if slim { "{\"facts\": [{\"fact\": \"...\", \"title\": \"...\", \"event_date\": null, \"passing\": false}]}" } else { "{\"facts\": [{\"fact\": \"...\", \"title\": \"...\", \"event_date\": null, \"passing\": false, \"namespace\": \"personal\", \"tags\": [\"...\"], \"tone\": \"neutral\", \"entities\": []}]}" },
    )
}

/// The slim schema: fact, title, date.
pub const EXTRACTION_SCHEMA_SLIM: &str = r#"{
  "type": "object",
  "properties": {
    "facts": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "fact": {"type": "string"},
          "title": {"type": "string"},
          "event_date": {"type": ["string", "null"]},
          "passing": {"type": "boolean"}
        },
        "required": ["fact", "title"]
      }
    }
  },
  "required": ["facts"]
}"#;

/// JSON schema for the phone's constrained decoder: the model cannot answer outside it.
pub const EXTRACTION_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "facts": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "fact": {"type": "string"},
          "title": {"type": "string"},
          "event_date": {"type": ["string", "null"]},
          "passing": {"type": "boolean"},
          "namespace": {"type": "string"},
          "tags": {"type": "array", "items": {"type": "string"}},
          "tone": {"type": "string"},
          "entities": {"type": "array", "items": {"type": "object", "properties": {"name": {"type": "string"}, "kind": {"type": "string"}}, "required": ["name"]}}
        },
        "required": ["fact", "title"]
      }
    }
  },
  "required": ["facts"]
}"#;

/// One memory-to-be from call 2.
#[derive(Debug, Clone, Default, serde::Deserialize, serde::Serialize)]
pub struct ExtractedFact {
    pub fact: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(flatten)]
    pub extras: MemoryExtras,
}

#[derive(serde::Deserialize)]
struct FactsEnvelope { #[serde(default)] facts: Vec<ExtractedFact> }

/// Words too common to show that a fact came from the message.
const FILLER: &[&str] = &["the", "and", "but", "for", "nor", "not", "has", "had", "have", "was", "were", "are", "his", "her", "its", "him", "she", "they", "them", "our", "you", "your", "who", "what", "how", "why", "when", "that", "this", "with", "from", "into", "about", "just", "now", "then", "than", "too", "very", "can", "will", "all", "any", "one", "out", "get", "got", "did", "does", "also", "been", "being", "some", "only", "like", "user", "matt"];

/// A content word: three letters or more and not filler, or a number of two digits or more
/// ("I'm 52", "my son Tom" — the four-letter rule used until 2026-10-24 dropped "son" and "Tom").
fn is_content_word(w: &str) -> bool {
    (w.len() >= 3 && !FILLER.contains(&w)) || (w.len() > 1 && w.chars().all(|c| c.is_ascii_digit()))
}

/// Does `fact` share at least one content word with `message`? The guard against a
/// model inventing a fact the message never stated (memory bench, 2026-10-22).
pub fn shares_content_word(fact: &str, message: &str) -> bool {
    let msg: std::collections::HashSet<String> = message.to_lowercase()
        .split(|c: char| !c.is_alphanumeric()).filter(|w| is_content_word(w)).map(str::to_string).collect();
    fact.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| is_content_word(w) && msg.contains(w))
}

/// The JSON object in a model's answer, with code fences and chatter around it removed.
fn json_body(text: &str) -> &str {
    let t = text.trim();
    let t = if let Some(i) = t.find("```") {
        let after = &t[i + 3..];
        let after = after.strip_prefix("json").unwrap_or(after);
        after.split("```").next().unwrap_or(after)
    } else { t };
    // Whichever opens first, an object or an array, is the answer.
    let obj = t.find('{'); let arr = t.find('[');
    match (obj, arr) {
        (_, Some(a)) if obj.map_or(true, |o| a < o) => match t.rfind(']') { Some(b) if b > a => &t[a..=b], _ => t.trim() },
        (Some(a), _) => match t.rfind('}') { Some(b) if b > a => &t[a..=b], _ => t.trim() },
        _ => t.trim(),
    }
}

/// The facts in call 2's answer that pass the guards: three or more words, at least one
/// content word shared with the message, no duplicates, at most `max`. Titles are
/// trimmed to 50 characters; a missing title is the start of the fact. "NONE" or an
/// empty list means nothing to store.
pub fn parse_extraction(text: &str, message: &str) -> Vec<ExtractedFact> {
    parse_extraction_from(text, message, false, MAX_FACTS_CLOUD)
}

/// `with_pictures`: the call had the message's pictures, so a fact may come from one and
/// share no word with what was typed ("save this" beside a screenshot). That one guard is
/// left out; the others stand.
pub fn parse_extraction_from(text: &str, message: &str, with_pictures: bool, max: usize) -> Vec<ExtractedFact> {
    if text.trim().eq_ignore_ascii_case("none") { return Vec::new(); }
    let body = json_body(text);
    let parsed: Vec<ExtractedFact> = if body.starts_with('[') {
        serde_json::from_str::<Vec<ExtractedFact>>(body).unwrap_or_default()
    } else {
        match serde_json::from_str::<FactsEnvelope>(body) {
            Ok(env) => env.facts,
            Err(_) => serde_json::from_str::<ExtractedFact>(body).map(|f| vec![f]).unwrap_or_default(),
        }
    };
    let mut out: Vec<ExtractedFact> = Vec::new();
    for mut f in parsed {
        let fact = f.fact.trim().trim_end_matches('.').trim().to_string();
        // "Sam asks to remember that the gate code is 4417": what was asked to be kept is the fact.
        let fact = match asked_to_keep(&fact) {
            Some(kept) => { println!("[Memory] call 2: a request to keep, taken as its fact"); kept }
            None => fact,
        };
        if fact.split_whitespace().count() < 3 { continue; }
        if restated_question(&fact) {
            println!("[Memory] call 2: dropped a restated question: {}", fact);
            continue;
        }
        if !with_pictures && !shares_content_word(&fact, message) {
            println!("[Memory] call 2: dropped a fact that shares no words with the message: {}", fact);
            continue;
        }
        if out.iter().any(|o| o.fact.eq_ignore_ascii_case(&(fact.clone() + "."))) { continue; }
        // A restatement of a fact already kept ("User is at point four on their keto
        // reading" after "User just took their first keto reading and is at point four",
        // Pixel 2026-10-24): nearly all of its content words are in the earlier one.
        if let Some(earlier) = out.iter().find(|o| restates(&fact, &o.fact)) {
            println!("[Memory] call 2: dropped a restatement of \"{}\": {}", earlier.fact, fact);
            continue;
        }
        f.fact = fact + ".";
        f.title = Some(clean_title(f.title.as_deref(), &f.fact));
        out.push(f);
        if out.len() >= max { break; }
    }
    out
}

/// Does `later` only restate `earlier`? True when at least four fifths of `later`'s content
/// words (at least two of them) appear in `earlier`. "Flying to Denver on Thursday" after
/// "going to Denver for the wedding" shares one word of three and is kept: a different fact.
/// "User is asking for examples of the greatest accomplishments of France": the prompt
/// says a question is not a fact, and a cloud model still wrote one on 2026-10-25; the
/// phone's model then took it for the topic of the next question. The subject and a
/// verb of asking at the start mark it.
pub fn restated_question(fact: &str) -> bool {
    let t = fact.to_lowercase();
    let t = t.trim_start();
    let rest = match t.split_once(' ') { Some((_, r)) => r.trim_start(), None => return false };
    let rest = rest.strip_prefix("is ").or_else(|| rest.strip_prefix("was ")).unwrap_or(rest);
    ["asking", "asks", "asked", "wants to know", "wanted to know", "wondering", "wonders", "wondered", "requests", "requesting", "requested", "curious", "inquires", "inquiring", "questions whether", "wants an example", "wants examples", "wants to be told", "wants suggestions", "wants a suggestion", "wants advice", "wants help", "wants to find", "wants recommendations", "wants a recommendation"]
        .iter().any(|v| rest.starts_with(v))
}

/// A request to keep something that call 2 wrote as a sentence about the asking ("Sam asks to
/// remember that the gate code is 4417"): what is to be kept, without that frame ("The gate
/// code is 4417"). None when the fact is no such sentence, or holds nothing but a pointer
/// ("asks to keep this for later").
///
/// Found on 2026-12-23 with twelve made-up requests (labs/memory_bench/cases_remember.json):
/// the prompt has every fact start with the person's name, a gate code is not said about the
/// person, and so the newest models of two companies wrote such a request in this form.
/// `restated_question` then dropped it as a question: nothing was stored, though a reply had
/// said "I'll remember the gate code." A question about keeping ("asks whether to keep the
/// old sofa") has no "to" right after the asking and stays a question.
pub fn asked_to_keep(fact: &str) -> Option<String> {
    static FRAME: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let frame = FRAME.get_or_init(|| regex::Regex::new(
        r"(?i)^\S+\s+(?:(?:is|was|has|had)\s+)?(?:asks?|asked|asking|requests?|requested|requesting)\s+(?:(?:zynkbot|the assistant|the ai|the app|it|you|me)\s+)?to\s+(?:please\s+)?(?:remember|memori[sz]e|save|store|keep in mind|keep|note down|note|record|write down|jot down|not forget|hold on to|hang on to|retain|make a note of|make a note)\b\s*[:,]?\s*(?:that\s+)?(.+)$"
    ).expect("the frame of a request to keep"));
    let kept = frame.captures(fact.trim())?.get(1)?.as_str().trim().trim_end_matches('.').trim();
    let first = kept.split_whitespace().next()?.to_lowercase();
    if kept.split_whitespace().count() < 3 || ["this", "that", "it", "these", "those", "them"].contains(&first.as_str()) { return None; }
    let mut letters = kept.chars();
    let head = letters.next()?;
    Some(head.to_uppercase().collect::<String>() + letters.as_str())
}

/// "You have a spelling error. Maria is Marta." / "it's Marta, not Maria" / "the correct
/// name is Marta" (Matt, 2026-10-25): a correction of a name, as (wrong, right). The
/// pipeline turns it into a fact of its own and puts every memory that holds the wrong
/// name in front of the relationship classifier, so the conflict card can appear. Needs
/// two capitalised names and a correction cue; "Marta is Alexandra's friend" is not one.
pub fn detect_name_correction(message: &str) -> Option<(String, String)> {
    let lower = message.to_lowercase();
    let cue = ["spelling", "misspell", "correct name", "same person", "should be", "should have been", "typo", "mistake", "wrong name", "you have", "not "].iter().any(|c| lower.contains(c));
    if !cue { return None; }
    let name = r"([A-Z][a-z]{1,19})";
    let skip = ["The", "This", "That", "It", "You", "Your", "They", "He", "She", "We", "User", "Zynkbot", "Please", "Also", "And", "But", "No", "Yes"];
    let ok = |w: &str| !skip.contains(&w);
    if let Some(c) = regex::Regex::new(&format!(r"{}\s*,?\s+not\s+{}", name, name)).ok()?.captures(message) {
        let (right, wrong) = (c[1].to_string(), c[2].to_string());
        if ok(&right) && ok(&wrong) && right != wrong { return Some((wrong, right)); }
    }
    if let Some(c) = regex::Regex::new(&format!(r"{}\s+(?:is|was|is actually|should be|should have been|means)\s+{}\b", name, name)).ok()?.captures(message) {
        let (wrong, right) = (c[1].to_string(), c[2].to_string());
        if ok(&wrong) && ok(&right) && wrong != right { return Some((wrong, right)); }
    }
    if let Some(c) = regex::Regex::new(&format!(r"(?i)the correct name is\s+{}", name)).ok()?.captures(message) {
        let right = c[1].to_string();
        // The wrong name must be a name mid-sentence, not a capitalised first word.
        let re = regex::Regex::new(name).ok()?;
        let wrong = re.captures_iter(message)
            .filter(|w| { let st = w.get(1).unwrap().start(); st > 0 && !message[..st].trim_end().ends_with(['.', '!', '?', ':']) })
            .map(|w| w[1].to_string()).find(|w| w != &right && ok(w))?;
        return Some((wrong, right));
    }
    None
}

pub fn restates(later: &str, earlier: &str) -> bool {
    let words = |t: &str| -> Vec<String> { t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| is_content_word(w)).map(str::to_string).collect() };
    let l = words(later);
    if l.len() < 2 { return false; }
    let e: std::collections::HashSet<String> = words(earlier).into_iter().collect();
    let shared = l.iter().filter(|w| e.contains(*w)).count();
    shared * 5 >= l.len() * 4
}

/// Does `fact` say no more than `words` already do? True when every content word of the
/// fact, apart from the person's name and a verb of saying, is in the words. For a picture
/// that came alone after a request (2026-12-23): "Please remember that the gate code is
/// 4417." and then an unrelated menu gave "User states that the gate code is 4417" a second
/// time in one run of twelve, beside the memory the request itself had made. What a picture
/// adds holds words the request does not: a name, a number, what the note says.
pub fn says_no_more_than(fact: &str, words: &str, subject: &str) -> bool {
    const SAYING: &[&str] = &["states", "stated", "says", "said", "asks", "asked", "wants", "wanted", "notes", "noted", "told", "tells", "mentions", "mentioned", "knows", "requests", "requested"];
    let split = |t: &str| -> Vec<String> { t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| is_content_word(w)).map(str::to_string).collect() };
    let said: std::collections::HashSet<String> = split(words).into_iter().collect();
    let name = split(subject);
    split(fact).iter().all(|w| said.contains(w) || name.contains(w) || SAYING.contains(&w.as_str()))
}

/// A title of at most 50 characters: the model's if it gave one, else the fact's opening.
pub fn clean_title(title: Option<&str>, fact: &str) -> String {
    let t = title.map(str::trim).filter(|t| !t.is_empty()).unwrap_or_else(|| fact.trim().trim_end_matches('.'));
    if t.chars().count() <= 50 { t.to_string() } else { format!("{}…", t.chars().take(49).collect::<String>()) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn name_corrections_are_recognised() {
        use super::detect_name_correction as d;
        assert_eq!(d("You have a spelling error. Maria is Marta. The correct name is Marta. They're the same person."), Some(("Maria".into(), "Marta".into())));
        assert_eq!(d("It's Marta, not Maria."), Some(("Maria".into(), "Marta".into())));
        assert_eq!(d("Small mistake: the correct name is Marta."), None, "no wrong name to replace");
        assert_eq!(d("Marta is Alexandra's friend."), None, "no correction cue");
        assert_eq!(d("I should be home by Thursday."), None);
    }
    #[test]
    fn a_request_to_keep_is_taken_as_its_fact() {
        use super::asked_to_keep as k;
        // The forms two companies' models wrote on 2026-12-23.
        assert_eq!(k("Sam asks to remember that the gate code is 4417").as_deref(), Some("The gate code is 4417"));
        assert_eq!(k("Sam asks to keep the plumber's number, which is 555-0142").as_deref(), Some("The plumber's number, which is 555-0142"));
        assert_eq!(k("Sam asks to save that the Wi-Fi name at the cabin is Pinecone").as_deref(), Some("The Wi-Fi name at the cabin is Pinecone"));
        assert_eq!(k("Sam asked to record that the truck's tires were rotated at 48,200 miles.").as_deref(), Some("The truck's tires were rotated at 48,200 miles"));
        assert_eq!(k("Sam asks to write down that Ruth's birthday is May 3").as_deref(), Some("Ruth's birthday is May 3"));
        assert_eq!(k("User is asking Zynkbot to note that the dentist's office moved to 12 Mill Road").as_deref(), Some("The dentist's office moved to 12 Mill Road"));
        // Nothing but a pointer, or too little, is no fact.
        assert_eq!(k("Sam asks to keep this for later"), None);
        assert_eq!(k("Sam asks to remember that number"), None);
        // A question stays a question, also one about keeping.
        assert_eq!(k("Sam asks whether to keep the old sofa or sell it"), None);
        assert_eq!(k("Sam asks what to make for dinner"), None);
        assert_eq!(k("Sam is asking for examples of the greatest accomplishments of France"), None);
        // A statement that only holds such a verb is left as it is.
        assert_eq!(k("Sam wants to keep the old truck running"), None);
        assert_eq!(k("Sam parked on level 3"), None);
        // Through the whole guard: the request comes out as one fact, where it used to be dropped.
        let out = parse_extraction(r#"{"facts": [{"fact": "Sam asks to remember that the gate code is 4417.", "title": "Gate code 4417"}]}"#, "Please remember that the gate code is 4417.");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].fact, "The gate code is 4417.");
        assert_eq!(out[0].title.as_deref(), Some("Gate code 4417"));
        assert!(parse_extraction(r#"{"facts": [{"fact": "Sam asks whether to keep the old sofa or sell it.", "title": "Old sofa"}]}"#, "Should I keep the old sofa or sell it?").is_empty());
    }

    #[test]
    fn a_fact_that_says_no_more_than_the_words_is_told_from_one_a_picture_adds() {
        use super::says_no_more_than as again;
        let request = "Please remember that the gate code is 4417.";
        assert!(again("User states that the gate code is 4417", request, "User"));
        assert!(again("Sam's gate code is 4417.", request, "Sam"));
        let card = "Please remember my library card number. I'll send a photo of the card.";
        assert!(!again("Sam has a library card, number D-0098-7654, which expires 08/2029.", card, "Sam"));
        assert!(!again("Sam's note says to buy milk and call Ruth.", "Keep this note for me, photo coming.", "Sam"));
    }

    #[test]
    fn a_restated_question_is_not_a_fact() {
        use super::restated_question as q;
        assert!(q("User is asking for examples of the greatest accomplishments of France"));
        assert!(q("Matt asks what to make for dinner"));
        assert!(q("User wants to know how long the flight is"));
        assert!(!q("User is trying to go as low-carb as possible for dinner tonight"));
        assert!(!q("User wants to be reminded at 7.30 a.m. tomorrow"));
        assert!(!q("User bought a Keto-Mojo blood meter"));
    }
    use super::*;
    const MSG: &str = "I have a cat named Louie, and I'm planning a trip to Indiana in April.";

    #[test]
    fn facts_with_titles_and_extras_parse() {
        let text = r#"{"facts": [{"fact": "Matt has a cat named Louie", "title": "Cat Louie", "event_date": null, "namespace": "personal", "tags": ["cat"], "tone": "neutral", "entities": [{"name": "Louie", "kind": "thing"}]},
            {"fact": "Matt plans a trip to Indiana in April.", "title": "Indiana trip in April", "namespace": "travel", "tags": ["travel"], "tone": "excited", "entities": [{"name": "Indiana", "kind": "place"}]}]}"#;
        let out = parse_extraction(text, MSG);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].fact, "Matt has a cat named Louie.");
        assert_eq!(out[0].title.as_deref(), Some("Cat Louie"));
        assert_eq!(out[1].extras.namespace.as_deref(), Some("travel"));
        assert_eq!(out[1].extras.entities.as_ref().unwrap()[0].name, "Indiana");
        assert_eq!(out[0].extras.passing, None, "absent stays absent");
    }

    /// The passing flag parses from both shapes and is asked for in both prompts (2026-10-26).
    #[test]
    fn passing_facts_parse_and_are_asked_for() {
        let text = r#"{"facts": [{"fact": "Matt parked on level 3", "title": "Parked on level 3", "event_date": null, "passing": true}]}"#;
        let out = parse_extraction(text, "I parked on level 3 of the garage.");
        assert_eq!(out[0].extras.passing, Some(true));
        let today = chrono::NaiveDate::from_ymd_opt(2026, 10, 26).unwrap();
        for slim in [true, false] {
            let p = extraction_prompt_with("hi", "Matt", None, today, slim);
            assert!(p.contains("\"passing\": true only for something still ahead"), "slim={slim}: {p}");
            assert!(p.contains("anything that has already happened"), "slim={slim}: {p}");
            assert!(p.contains("\"passing\": false"), "the shape carries it, slim={slim}");
        }
        assert!(EXTRACTION_SCHEMA_SLIM.contains("\"passing\"") && EXTRACTION_SCHEMA.contains("\"passing\""));
    }

    #[test]
    fn code_fences_and_chatter_are_ignored() {
        let text = "Here you go:\n```json\n{\"facts\": [{\"fact\": \"Matt has a cat named Louie.\", \"title\": \"Louie\"}]}\n```\nHope that helps.";
        assert_eq!(parse_extraction(text, MSG).len(), 1);
    }

    #[test]
    fn empty_list_and_none_mean_nothing() {
        assert!(parse_extraction(r#"{"facts": []}"#, MSG).is_empty());
        assert!(parse_extraction("NONE", MSG).is_empty());
        assert!(parse_extraction("", MSG).is_empty());
    }

    #[test]
    fn invented_fact_is_dropped() {
        let text = r#"{"facts": [{"fact": "Matt lives in Boston.", "title": "Home"}, {"fact": "Matt has a cat named Louie.", "title": "Louie"}]}"#;
        let out = parse_extraction(text, MSG);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].fact, "Matt has a cat named Louie.");
    }

    #[test]
    fn at_most_three_and_no_duplicates() {
        let text = r#"{"facts": [{"fact": "Matt has a cat named Louie.", "title": "a"}, {"fact": "Matt has a cat named Louie", "title": "b"},
            {"fact": "Matt plans a trip to Indiana.", "title": "c"}, {"fact": "Matt travels in April.", "title": "d"}, {"fact": "Matt's cat is Louie.", "title": "e"}]}"#;
        assert_eq!(parse_extraction(text, MSG).len(), 3);
    }

    #[test]
    fn title_falls_back_and_is_cut_to_fifty() {
        let text = r#"{"facts": [{"fact": "Matt has a cat named Louie.", "title": ""}, {"fact": "Matt plans a trip to Indiana in April.", "title": "A very long title that goes on and on well past the fifty character mark"}]}"#;
        let out = parse_extraction(text, MSG);
        assert_eq!(out[0].title.as_deref(), Some("Matt has a cat named Louie"));
        assert_eq!(out[1].title.as_ref().unwrap().chars().count(), 50);
    }

    #[test]
    fn short_names_count_as_shared_words() {
        let text = r#"{"facts": [{"fact": "Matt has a son named Tom.", "title": "Son Tom"}]}"#;
        assert_eq!(parse_extraction(text, "My son Tom is turning 16 next month. Any gift ideas?").len(), 1);
        assert!(!shares_content_word("Matt has a cat.", "The and his are not it."));
    }

    #[test]
    fn slim_prompt_asks_for_fact_title_and_date_only() {
        let full = extraction_prompt("I'm 52.", "Matt", None, NaiveDate::from_ymd_opt(2026, 10, 24).unwrap());
        let slim = extraction_prompt_with("I'm 52.", "Matt", None, NaiveDate::from_ymd_opt(2026, 10, 24).unwrap(), true);
        assert!(full.contains("\"tags\"") && full.contains("\"entities\""));
        assert!(!slim.contains("\"tags\"") && !slim.contains("\"entities\"") && slim.contains("\"event_date\""));
        assert!(slim.len() < full.len());
    }

    #[test]
    fn a_restatement_in_the_same_answer_is_dropped_but_a_split_is_kept() {
        let msg = "I bought a Keto-Mojo meter and just took my first keto reading, I'm at point four. I'm flying to Denver Thursday for my nephew's wedding.";
        let text = r#"{"facts": [
            {"fact": "User just took their first keto reading and is at point four right now.", "title": "First keto reading"},
            {"fact": "User is at point four on their keto reading.", "title": "Keto point four"},
            {"fact": "User is going to Denver for their nephew's wedding.", "title": "Wedding"},
            {"fact": "User is flying to Denver on Thursday.", "title": "Flight"}]}"#;
        let out: Vec<String> = parse_extraction(text, msg).into_iter().map(|f| f.fact).collect();
        assert_eq!(out.len(), 3, "{:?}", out);
        assert!(out.iter().all(|f| !f.starts_with("User is at point four")));
        assert!(restates("User is at point four on their keto reading", "User just took their first keto reading and is at point four right now"));
        assert!(!restates("User is flying to Denver on Thursday", "User is going to Denver for their nephew's wedding"));
    }

    #[test]
    fn bare_array_is_accepted() {
        let text = r#"[{"fact": "Matt has a cat named Louie.", "title": "Louie"}]"#;
        assert_eq!(parse_extraction(text, MSG).len(), 1);
    }

    #[test]
    fn prompt_carries_message_context_and_date() {
        let p = extraction_prompt("I'm 52.", "Matt", Some("Zynkbot: How old are you now?"), NaiveDate::from_ymd_opt(2026, 10, 24).unwrap());
        assert!(p.contains("Today's date is 2026-10-24."));
        assert!(p.contains("How old are you now?"));
        assert!(p.contains("Matt's message: \"I'm 52.\""));
        assert!(p.contains("What Matt asks is not a fact, but what Matt states while asking is"));
    }
    /// 2026-12-10: a message that came with a picture. The reply read Matt's screenshot and
    /// said it was saving his business details; call 2 had the typed words alone.
    #[test]
    fn a_picture_sent_with_the_message_counts_as_part_of_it() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
        let plain = extraction_prompt_with("Can you save my company information?", "Sam", None, day, false);
        assert_eq!(extraction_prompt_pictures("Can you save my company information?", "Sam", None, day, 0), plain, "no picture, no change");
        let one = extraction_prompt_pictures("Can you save my company information?", "Sam", None, day, 1);
        assert!(one.contains("The picture attached here came with the message. Where the message asks to save, keep, note or remember what the picture shows"));
        assert!(one.contains("exactly as written there") && one.contains("the picture gives no fact, whatever it shows, and only the typed words count."));
        assert!(one.ends_with("Sam's message: \"Can you save my company information?\""), "the message stays last");
        assert!(one.starts_with(&plain[..plain.rfind("\n\nSam's message").unwrap()]), "everything before it is the cloud prompt");
        let two = extraction_prompt_pictures("Keep these.", "Sam", None, day, 2);
        assert!(two.contains("The pictures attached here came with the message. Where the message asks") && two.contains("what a picture shows") && two.contains("a picture gives no fact"));
        assert!(!plain.contains("attached here"));
    }

    #[test]
    fn a_fact_read_from_a_picture_need_not_share_a_word_with_what_was_typed() {
        let text = r#"{"facts": [{"fact": "Sam's company Riverbend Bakery LLC is at 12 Mill Road, Dayton", "title": "Riverbend Bakery address"}]}"#;
        assert!(parse_extraction(text, "Save this please.").is_empty(), "typed words alone: the guard stands");
        let kept = parse_extraction_from(text, "Save this please.", true, MAX_FACTS_CLOUD);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].fact, "Sam's company Riverbend Bakery LLC is at 12 Mill Road, Dayton.");
        // The other guards stand with a picture too.
        assert!(parse_extraction_from(r#"{"facts": [{"fact": "Sam asks what the sign says", "title": "t"}]}"#, "What does this say?", true, MAX_FACTS_CLOUD).is_empty());
        assert!(parse_extraction_from(r#"{"facts": [{"fact": "Two words", "title": "t"}]}"#, "Save this.", true, MAX_FACTS_CLOUD).is_empty());
    }

    /// 2026-12-10: the app's rule for when a picture may be read for memory, held to the
    /// measured cases: a case whose picture must give nothing has no word that asks to keep.
    #[test]
    fn a_picture_goes_to_call_2_only_when_the_message_asks_to_keep_something() {
        for said in ["Can you save my company information?", "Remember this for me.", "This is my new business card. Please keep the details.",
            "Keep these two for me: my insurance card and my library card.", "Don\u{2019}t forget this.", "Add this to your memory", "Hang on to this for me",
            "Here's my insurance card for future reference", "note this down please", "Remember: these are my company details", "I want this saved", "Put it on file."] {
            assert!(asks_to_keep(said), "{said}");
        }
        for said in ["Which of these is the cheapest?", "I had lunch with my sister Dana today. What does this sign say?", "What plant is this?",
            "My company is Riverbend Bakery. Is this the right form for the state?", "I got this letter from my bank today. What does it mean?",
            "What do you think of this card design?", "Is this a keeper?", "Can you read the notes on this page?", ""] {
            assert!(!asks_to_keep(said), "{said}");
        }
        let set: serde_json::Value = serde_json::from_str(include_str!("../../../labs/memory_bench/cases_pictures.json")).unwrap();
        for c in set["extraction"].as_array().unwrap() {
            let (id, message) = (c["id"].as_str().unwrap(), c["message"].as_str().unwrap());
            let nothing_from_the_picture = c["forbid"].as_array().map_or(false, |f| !f.is_empty());
            // p10 and p11: a keep word aimed at the typed words, or in a question that is not
            // about memory. The picture goes to call 2 and the wording there must hold.
            let by_the_way = c["keep_word_for_the_typed_words"].as_bool().unwrap_or(false);
            assert_eq!(asks_to_keep(message), !nothing_from_the_picture || by_the_way, "{id}: {message}");
        }
    }


    #[test]
    fn a_cloud_model_may_make_eight_memories_and_the_device_three() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        assert!(extraction_prompt_with("hi", "Sam", None, day, true).contains("up to 3,"));
        assert!(extraction_prompt_with("hi", "Sam", None, day, false).contains("up to 8,"));
        let things = ["a beagle called Otis", "a tabby cat called Fig", "a blue pickup truck", "a cabin near Duluth", "a sister in Tucson",
            "a job as an electrician", "a garden full of tomatoes", "a banjo from 1970", "a boat on the lake", "a brother called Carl"];
        let ten: Vec<String> = things.iter().map(|t| format!(r#"{{"fact": "Sam has {}", "title": "{}"}}"#, t, t)).collect();
        let text = format!(r#"{{"facts": [{}]}}"#, ten.join(", "));
        let message = format!("I have {}.", things.join(", "));
        let message = message.as_str();
        assert_eq!(parse_extraction_from(&text, message, false, max_facts(true)).len(), 3);
        assert_eq!(parse_extraction_from(&text, message, false, max_facts(false)).len(), 8);
    }

}
