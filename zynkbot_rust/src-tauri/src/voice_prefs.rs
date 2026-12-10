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
