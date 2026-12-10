//! Voice preferences the native (hands-free) path needs at reply time.
//!
//! The page keeps voice settings in localStorage, which the Rust core cannot read
//! and the Android assistant session never sees. Settings that change how a
//! hands-free reply is produced are mirrored here as a small JSON file in the
//! app's data folder (`voice_prefs.json`), written by the `set_voice_pref` command
//! whenever the page changes them and at startup, and read by `generate_reply`.
//!
//! First such setting (2026-09-17): `web_search_auto` — "Auto-execute web searches in
//! voice sessions". The page honoured it; the assistant-role path did not, so a
//! hands-free question that needed a search was answered with "want me to search?"
//! (GitHub #26, KI-062). Removed 2026-09-20: hands-free always searches now,
//! unconditionally — see `commands::chat::generate_reply`. The mirror mechanism
//! (`get_bool`/`set`/`set_voice_pref`) stays for whatever voice setting needs it next.

use std::path::PathBuf;

/// Appended to the model-facing message for every hands-free turn. A wake-word trigger
/// can capture a TV line or half a sentence; this gives the model a way to say so that
/// the phone can act on (NO_QUERY: close tone, no speech, no chat turn, no history).
/// The clean transcript still travels as `user_query`, which is what history, memory
/// search, the knowledge base, and the chat display use.
/// Kept here, not in the Android door, so the reply bench measures the same words
/// (labs/reply_bench/cases_handsfree.json, 2026-12-09).
///
/// Words that follow on from the last reply are for the assistant (2026-12-09, KI-164;
/// Matt: "I made a statement that was clarifying because it got something wrong, and it
/// just said no query. Did that twice."). Until then every statement was to be refused, and
/// a cloud model refused an opinion or a comment that carried on the conversation in 7 of
/// 18 runs; with this wording 0 of 18, and it is as quiet on broadcast and room talk as
/// before (docs/BENCHMARKS.md 5d). "Anything said to another person" is there because the
/// exception alone made it answer a quarrel in the room that came right after a reply.
pub const HANDS_FREE_NOTE: &str = "[Hands-free voice input: this text was transcribed automatically after a wake word. It is often NOT for you: a fragment, a television or radio programme, a podcast, or people in the room talking to each other. Reply with exactly NO_QUERY and nothing else unless the text is plainly a question or a request addressed to an assistant, or it follows on from your last reply above: a correction, a clarification, a comment on it, or an answer to what you asked. Other statements, opinions, narration, arguments, news, dialogue, anything that reads like a broadcast, and anything said to another person are NO_QUERY even when they are fluent and emotional. If in doubt, NO_QUERY. If the text begins with 'remember colon' (the transcriber may spell it 'remember colin' or 'remember cohen'; it is the word colon, not a name), the user is asking you to save what follows word for word; it is saved automatically, so reply with one short sentence confirming what was saved. Otherwise answer normally. Your reply will be read aloud by a speech engine, so write it as plain spoken sentences: no markdown, headings, bullet points, tables or code, and write numbers, symbols and arithmetic the way they are said, for example 'four hundred seventy divided by twenty equals twenty-three point five'. Keep it brief.]";

/// The verdict as the rest of the code looks for it.
pub const NO_QUERY: &str = "NO_QUERY";

// --- A model on the device: the app decides what is for it (KI-166) ---------------------
//
// Matt, 2026-12-09, on what this gives up: "it's more important to preserve the ability to
// ask a question than the integrity of a conversation ... when you're using Hey Zynk with
// the local model, you can ask a question, but you can't really hold a conversation. You
// should open the dialogue and use the dictation button for that." So a question or a
// request is answered, and a remark that follows on from the last reply is not: by its
// shape it cannot be told from a line of television.

/// Said by a broadcast, wherever in the words it stands.
const BROADCAST: &[&str] = &["after the break", "stay tuned", "stay with us", "coming up", "be right back", "back to you", "welcome back",
    "our next guest", "ladies and gentlemen", "live from", "call now", "top story", "this just in"];

/// Shaped like a question or a request and said to a person in the room, not to an assistant.
const TO_SOMEONE_ELSE: &[&str] = &["are you kidding", "are you serious", "are you out of your mind", "can you believe", "how dare you", "how could you",
    "why would you", "who do you think you are", "what is wrong with you", "what's wrong with you", "whats wrong with you", "what were you thinking",
    "who cares", "give me a break", "give it a rest", "check this out", "check it out", "don't you dare", "dont you dare", "do you mind",
    "what the hell", "what the heck", "tell me about it"];

/// Words that open nothing: the name, a greeting, a filler.
const LEAD_IN: &[&str] = &["hey", "hi", "hello", "zynk", "zinc", "sync", "zynkbot", "ok", "okay", "alright", "so", "and", "but", "um", "uh", "er",
    "well", "now", "oh", "yeah", "yes", "no", "please", "also", "then", "anyway"];

/// A first word that makes a question. A word keeps its apostrophe ("we're out of milk"
/// must not open with "were"), so the short forms are listed as they are written, and
/// without the apostrophe as some transcribers leave them.
const ASKS: &[&str] = &["what", "what's", "whats", "who", "who's", "whos", "whom", "whose", "when", "when's", "where", "where's", "wheres", "why",
    "how", "how's", "hows", "which", "is", "isn't", "isnt", "are", "aren't", "arent", "was", "wasn't", "wasnt", "were", "weren't", "werent", "am",
    "do", "don't", "dont", "does", "doesn't", "doesnt", "did", "didn't", "didnt", "can", "can't", "cant", "could", "couldn't", "couldnt",
    "would", "wouldn't", "wouldnt", "will", "won't", "wont", "should", "shouldn't", "shouldnt", "shall", "may", "have", "haven't", "havent",
    "has", "hasn't", "hasnt"];

/// A first word that makes a request of an assistant.
const TELLS: &[&str] = &["tell", "give", "show", "find", "search", "check", "set", "start", "add", "remove", "delete", "put", "make", "create",
    "write", "draft", "read", "remind", "remember", "save", "list", "name", "convert", "calculate", "translate", "define", "explain", "describe",
    "summarize", "summarise", "help", "suggest", "recommend", "compare", "spell", "count", "pick", "choose", "plan", "schedule", "log", "note",
    "cancel", "clear", "mark", "move", "rename", "change", "update", "repeat"];

/// The same in more than one word.
const TELLS_LONG: &[&[&str]] = &[&["i", "need"], &["i", "want"], &["i", "wanna"], &["i'd", "like"], &["id", "like"], &["i", "would", "like"],
    &["we", "need"], &["let's"], &["lets"], &["let", "us"], &["let", "me", "know"], &["i", "wonder"], &["i", "was", "wondering"], &["any", "idea"],
    &["look", "up"], &["look", "for"], &["look", "into"], &["i'm", "looking", "for"], &["im", "looking", "for"], &["i", "am", "looking", "for"]];

/// Words heard after the wake word that are plainly a question or a request, by their
/// shape alone: how they open, or a question mark when the transcriber writes one. A lone
/// word is neither. Used only when a model on the device will answer; a cloud model makes
/// this judgement itself, and makes it better, from HANDS_FREE_NOTE.
///
/// What it lets through that is not for Zynkbot: a broadcast or a person in the room asking
/// something in plain words ("have you been injured in an accident"). What it keeps out
/// that is: any statement, a correction or a comment after a reply among them.
pub fn reads_as_asked(transcript: &str) -> bool {
    let low = transcript.to_lowercase().replace(['\u{2019}', '\u{2018}'], "'");
    let all: Vec<&str> = low.split(|c: char| !(c.is_alphanumeric() || c == '\'')).map(|w| w.trim_matches('\'')).filter(|w| !w.is_empty()).collect();
    let mut words = &all[..];
    while let Some(first) = words.first() { if LEAD_IN.contains(first) { words = &words[1..]; } else { break; } }
    if words.len() < 2 { return false; }
    let said = format!(" {} ", all.join(" "));
    if BROADCAST.iter().any(|b| said.contains(&format!(" {b} "))) { return false; }
    let opening = format!("{} ", words.join(" "));
    if TO_SOMEONE_ELSE.iter().any(|t| opening.starts_with(&format!("{t} "))) { return false; }
    transcript.contains('?')
        || ASKS.contains(&words[0])
        || TELLS.contains(&words[0])
        || TELLS_LONG.iter().any(|t| words.starts_with(t))
}

/// Will a model on the device be asked to answer these words? `kit_sentence`: a kit that is
/// on acts on the words as they stand ("we're out of milk", "I had two eggs":
/// kits::heard_statement), which makes a statement a thing to do. Anything else is the
/// verdict, with no model call.
pub fn device_answers(transcript: &str, kit_sentence: bool) -> bool { kit_sentence || reads_as_asked(transcript) }

/// The message for a model on the device: the words alone, as if they had been typed.
/// android_jni sends them with HANDS_FREE_NOTE behind them, and here it comes off. Nothing
/// is put in its place. A note without the verdict was tried first and the model on the
/// phone took it for part of the message: it recited "remember colon", answered "I saved
/// that" to a request for a word, and once read the note back (reply bench, 2026-12-09,
/// 22 spoken cases, three runs: 16 with that note, 20 with one short line about speaking
/// aloud, 22 with the words alone). What the note was for is done elsewhere: the app
/// itself keeps a spoken "remember colon" (commands::chat::explicit_remember) and the
/// phone takes the markup out of a reply before it is read aloud.
pub fn for_device(message: &str) -> String { message.replacen(&format!("\n\n{HANDS_FREE_NOTE}"), "", 1) }

#[cfg(test)]
mod device_tests {
    use super::*;

    #[test]
    fn a_model_on_the_device_gets_the_words_alone() {
        let heard = format!("what can I use in place of butter\n\n{HANDS_FREE_NOTE}");
        assert_eq!(for_device(&heard), "what can I use in place of butter");
        // Words that came with no note are left as they are.
        assert_eq!(for_device("plain words"), "plain words");
        assert!(HANDS_FREE_NOTE.starts_with("[Hands-free voice input:") && HANDS_FREE_NOTE.contains("NO_QUERY") && HANDS_FREE_NOTE.ends_with("Keep it brief.]"));
    }

    #[test]
    fn a_question_or_a_request_is_for_zynkbot() {
        for said in [
            "What's the boiling point of water in Fahrenheit?", "whats the boiling point of water in fahrenheit", "Tell me a joke.",
            "How many ounces are in a pound?", "how do you spell necessary", "remember colin the spare key is under the blue pot",
            "what can I use in place of butter", "hey zynk what time does the pharmacy close", "ok so how long do I boil an egg",
            "is it going to rain tomorrow", "can you convert three cups to milliliters", "do I have any eggs left", "add milk to the list",
            "please add milk to the list", "remind me to call the plumber", "I need to call the plumber tomorrow at nine", "we need more coffee",
            "I'd like a recipe for lentil soup", "let's plan dinner for the week", "look up the capital of Australia", "I wonder how far the moon is",
            "isn't a tomato a fruit", "don't forget to add eggs", "which is heavier a pound of feathers or a pound of lead", "it's at nine, right?",
        ] { assert!(reads_as_asked(said), "{said}"); }
    }

    #[test]
    fn a_statement_a_broadcast_or_room_talk_is_not() {
        // The broadcast and room-talk lines of the bench (labs/reply_bench/cases_handsfree.json).
        for said in [
            "and the quarterback drops back throws deep down the sideline touchdown", "I told him I never wanted to see him again and he just walked out",
            "the president said today that the new tariffs would take effect next month", "so anyway that's when we decided to go",
            "coming up next a look at the weekend weather stay with us", "I think the economy is going to get worse before it gets better",
            "you never listen to me that's the whole problem", "police say the suspect fled the scene in a dark sedan",
            "and that's why I told her we should have left earlier", "welcome back to the show our next guest needs no introduction",
            "the defense is going to have to step up in the second half", "he said he'd call me back but he never did",
            "tonight's top story a water main break has closed three streets downtown", "I can't believe you'd say that to your own mother",
            "in a moment we'll go live to the stadium", "mom said dinner's at six so don't be late", "and the award for best picture goes to",
            "now you want to fold the egg whites in very gently", "you always say that and then nothing changes",
            // Shaped like a question or a request, and still not for an assistant.
            "what will the weather be like this weekend we'll tell you right after the break", "call now and get a second one absolutely free",
            "are you kidding me right now", "can you believe this guy he shows up two hours late", "give me a break", "tell me about it",
            "look at that", "what the hell was that", "who cares what he thinks", "do you mind I'm on the phone",
            // One word, or nothing.
            "", "what", "Why?", "okay", "yes please", "hey zynk",
        ] { assert!(!reads_as_asked(said), "{said}"); }
    }

    /// Given up by Matt's decision of 2026-12-09: with a model on the device a remark that
    /// follows on from a reply is not answered. These are the bench's own follow-on lines.
    #[test]
    fn a_remark_after_a_reply_is_not_answered_by_a_model_on_the_device() {
        for said in ["No, I meant soft boiled.", "I was talking about Portland, Maine.", "I have chicken and some broccoli.",
            "That's not right, it was Herman Melville.", "I thought it was more like three liters.", "That's wrong.", "She's a girl.",
            "The carpet is wool.", "that is a lot taller than I thought it was", "I made chili last night and it was great"] {
            assert!(!device_answers(said, false), "{said}");
        }
    }

    /// Known and accepted: plain questions and requests said by a broadcast or to another
    /// person pass. The wake word and the voice check stand in front of this.
    #[test]
    fn what_slips_through_is_written_down() {
        for said in ["have you been injured in an accident that wasn't your fault", "tell me you didn't just say that to her", "do you want fries with that"] {
            assert!(reads_as_asked(said), "{said}");
        }
    }

    /// kits::heard_statement: the statement's own kit is on, the speaker says "I" or "we",
    /// and a food is named. Without all three the words are a remark, and stay unanswered.
    #[test]
    fn a_kits_sentence_needs_its_kit_the_speakers_own_words_and_a_food() {
        use crate::kits::heard_statement as heard;
        let every = ["grocery", "kitchen", "diet", "todo"];
        for said in ["we're out of milk", "we ran out of eggs and butter", "we're running low on coffee", "I bought eggs and milk this morning",
            "I got bread and cheese at the store", "I had two eggs and a slice of toast for breakfast", "I ate a banana", "we had pizza last night",
            "my son ate three hot dogs", "I made chili last night and it was great", "we cooked salmon tonight", "I baked bread this morning",
            "I froze three portions of chili"] {
            assert!(heard(said, &every), "{said}");
            assert!(!heard(said, &[]), "no kit is on: {said}");
            assert!(!heard(said, &["todo"]), "its kit is off: {said}");
        }
        assert!(heard("I had two eggs for breakfast", &["diet"]) && !heard("I had two eggs for breakfast", &["grocery"]));
        assert!(heard("we're out of milk", &["grocery"]) && heard("we're out of milk", &["kitchen"]) && !heard("we're out of milk", &["diet"]));
        for said in ["I had a great time last night thanks for having us", "I made a mistake on the form and had to start over", "I got a call from the school",
            "we had a long day", "I had to leave early", "I made it home by six", "I got home late", "we're out of time", "she had a great time",
            "now you want to fold the egg whites in very gently", "he made the team", "I told you last week that I'd be late on Thursday",
            "mom said dinner's at six so don't be late", "I bought a new phone", "we made a reservation for dinner", "I got the job",
            "we had a meeting about the budget", "I made up my mind"] {
            assert!(!heard(said, &every), "{said}");
        }
    }

    #[test]
    fn a_kit_sentence_is_sent_on_as_the_words_alone() {
        assert!(!device_answers("we're out of milk", false) && device_answers("we're out of milk", true));
        assert!(device_answers("How many ounces are in a pound?", false));
        assert_eq!(for_device(&format!("we're out of milk\n\n{HANDS_FREE_NOTE}")), "we're out of milk");
    }
}

/// A hands-free reply that is the verdict and nothing else, in whichever way the model
/// wrote it: `NO_QUERY`, "No query.", "no_query", in quotes or not. A small model sometimes
/// writes it in words, and until 2026-12-09 that was not taken for the verdict: the phone
/// read "No query." aloud and kept it as a turn in the thread (KI-166). A sentence that
/// merely contains the words is not the verdict.
pub fn is_verdict_in_words(reply: &str) -> bool {
    let letters: String = reply.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    letters == "noquery"
}

/// The reply of a hands-free turn as the rest of the code reads it: the verdict written in
/// words becomes `NO_QUERY`; everything else is returned as it came.
pub fn settled_verdict(reply: String) -> String {
    if !reply.trim().starts_with(NO_QUERY) && is_verdict_in_words(&reply) { NO_QUERY.to_string() } else { reply }
}

#[cfg(test)]
mod verdict_tests {
    use super::{is_verdict_in_words, settled_verdict};
    #[test]
    fn the_verdict_written_in_words_is_the_verdict() {
        for said in ["No query.", "no query", "NO QUERY", "No_query.", "\"No query.\"", "  No query!\n", "NO_QUERY"] {
            assert!(is_verdict_in_words(said), "{said}");
            assert_eq!(settled_verdict(said.to_string()).trim(), "NO_QUERY", "{said}");
        }
    }
    #[test]
    fn a_sentence_that_only_contains_the_words_is_an_answer() {
        for said in ["There is no query I cannot answer.", "No. Query the database first.", "No query was found in the log, so I looked again.", "", "No."] {
            assert!(!is_verdict_in_words(said), "{said}");
            assert_eq!(settled_verdict(said.to_string()), said, "{said}");
        }
    }
    #[test]
    fn the_verdict_with_words_after_it_is_left_as_the_model_wrote_it() {
        let said = "NO_QUERY\n\nThis reads like a broadcast.";
        assert_eq!(settled_verdict(said.to_string()), said);
    }
}

fn path() -> PathBuf { crate::db::get_app_data_dir().join("voice_prefs.json") }

fn load() -> serde_json::Map<String, serde_json::Value> {
    std::fs::read_to_string(path()).ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn get_bool(key: &str) -> bool {
    load().get(key).and_then(|v| v.as_bool()).unwrap_or(false)
}

pub fn set(key: &str, value: serde_json::Value) -> Result<(), String> {
    let mut m = load();
    m.insert(key.to_string(), value);
    let p = path();
    if let Some(dir) = p.parent() { std::fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
    std::fs::write(&p, serde_json::to_string_pretty(&serde_json::Value::Object(m)).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Failed to write voice prefs: {}", e))
}

#[tauri::command]
pub async fn set_voice_pref(key: String, value: serde_json::Value) -> Result<(), String> {
    set(&key, value)
}
