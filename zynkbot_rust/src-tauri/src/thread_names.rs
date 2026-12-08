//! A thread names itself (Matt, 2026-12-07: "every once in a while maybe change the title of
//! a thread to a summary that the AI generates? Because even if you go back 2 or 3 threads,
//! you're just looking everywhere ... I can't remember what the first question in the thread
//! was"; and "for security reasons, naming the thread could always be done by the local
//! model. That way, a user doesn't have to worry about the conversation going out somewhere
//! as a whole to be assessed").
//!
//! Until now a thread's title was the first sixty characters of its first message. Now, once
//! a thread has three exchanges, the local model, never a cloud one, writes a title of a few
//! words from the first turns, and rewrites it every six exchanges after that from the last
//! few turns, so the title follows the subject. "Name this thread" in the conversation header
//! does it on demand. A title the person typed is never written over (title_by_user). With no
//! local model on the device nothing happens, and the first-message title stays.

use sqlx::SqlitePool;

/// Exchanges after which the thread is named: the third, then every sixth.
pub fn due(user_turns: usize) -> bool {
    user_turns == 3 || (user_turns > 3 && (user_turns - 3) % 6 == 0)
}

/// How many turns are read: the first six messages for the first title, the last six after.
const TURNS: usize = 12;
/// How much of one turn the model is given.
const TURN_CHARS: usize = 500;
const MAX_CHARS: usize = 80;

/// The first way of asking, and Matt's own (2026-12-08: "it sends a prompt with the thread, or
/// as much as it can hold, and says, summarize and give a title for this thread in 10 words or
/// less"): the turns as they were said, then that one request. Measured with `title_trial` on
/// the 4B on-device model: six threads of six, where the wording before it named one.
pub fn prompt(turns: &[(String, String)]) -> String {
    let mut s = String::new();
    for (role, content) in turns {
        let who = if role == "user" { "Person" } else { "Assistant" };
        let text: String = content.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TURN_CHARS).collect();
        s.push_str(&format!("{}: {}\n", who, text));
    }
    s.push_str("\nSummarize this thread and give it a title in ten words or less. Reply with the title only.");
    s
}

/// A second way, tried when the first gives nothing usable: the conversation fenced.
pub fn prompt_fenced(turns: &[(String, String)]) -> String {
    // The task comes after the conversation and the conversation is fenced, each turn cut
    // short: with the task first and whole turns, the 4B on-device model carried the
    // conversation on instead of naming it (KI-136, 2026-12-08; measured with `title_trial`).
    let mut s = String::from("Below, between the lines of dashes, is a conversation between a person and an assistant. Do not answer it and do not continue it.\n-----\n");
    // Turns of a word or two ("thanks", "You're welcome.") say nothing about the subject, and
    // a conversation that ended on them was answered with nothing at all.
    let said: Vec<&(String, String)> = turns.iter().filter(|(_, c)| c.split_whitespace().count() >= 3).collect();
    let said: Vec<&(String, String)> = if said.len() >= 2 { said } else { turns.iter().collect() };
    for (role, content) in said {
        let who = if role == "user" { "Person" } else { "Assistant" };
        let text: String = content.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect();
        s.push_str(&format!("{}: {}\n", who, text));
    }
    s.push_str("-----\nWhat is that conversation about? Answer with a title of three to six words, plain, with no quotes and no full stop, and nothing else.\n\nTitle: The title is:");
    s
}

/// A third way: only what the person said, as a list.
pub fn prompt_again(turns: &[(String, String)]) -> String {
    let mut s = String::from("These are the things one person asked or said in a conversation:\n");
    for (_, content) in turns.iter().filter(|(r, c)| r == "user" && c.split_whitespace().count() >= 3) {
        let text: String = content.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect();
        s.push_str(&format!("- {}\n", text));
    }
    s.push_str("\nName the subject in three to six plain words, with no quotes and no full stop, and nothing else.");
    s
}

/// The wordings in the order they are tried. The 4B on-device model answers some threads
/// with nothing at all under one wording and with a good title under another (KI-136,
/// measured with `title_trial`), so the first usable title of the three is taken.
pub fn prompts(turns: &[(String, String)]) -> Vec<String> { vec![prompt(turns), prompt_fenced(turns), prompt_again(turns)] }

/// The model's answer as a title, or None when it is not one: the first line, quotes and
/// a trailing full stop taken off, "Title:" taken off, two to ten words, at most 80 characters.
pub fn clean(raw: &str) -> Option<String> {
    let line = raw.lines().map(str::trim).find(|l| !l.is_empty())?;
    let line = line.trim_start_matches("Title:").trim_start_matches("title:").trim();
    let line = line.trim_start_matches("The title is:").trim_start_matches("the title is:").trim();
    let line = line.trim_matches(|c: char| c == '"' || c == '\'' || c == '“' || c == '”' || c == '*' || c == '#').trim();
    let line = line.trim_end_matches('.').trim();
    let words = line.split_whitespace().count();
    if words < 2 || words > 10 || line.chars().count() > MAX_CHARS || line.contains("</") { return None; }
    Some(line.to_string())
}

/// Names the thread from its turns, by the local model. `force` is the button: it names
/// even when not due, but still never over a title the person typed. Returns the new title.
pub async fn name_thread(pool: &SqlitePool, session_id: &str, user_id: &str, force: bool) -> Result<Option<String>, String> {
    // The button (`force`) is told why nothing happened; the naming after an exchange is silent.
    let why = |text: &str| if force { Err(text.to_string()) } else { Ok(None) };
    let by_user: Option<i64> = sqlx::query_scalar("SELECT title_by_user FROM conversation_sessions WHERE session_id = ? AND user_id = ?")
        .bind(session_id).bind(user_id).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    if by_user.unwrap_or(0) != 0 { return why("you gave this thread its name yourself, and Zynkbot does not write over that. Clear the name to let it."); }
    let messages = crate::conversation_history::get_messages(pool, session_id).await.map_err(|e| e.to_string())?;
    let user_turns = messages.iter().filter(|m| m.role == "user").count();
    if !force && !due(user_turns) { return Ok(None); }
    if messages.len() < 2 { return why("nothing has been said in this thread yet."); }
    let first_time = user_turns <= 3;
    let picked: Vec<&crate::conversation_history::ConversationMessage> = if first_time { messages.iter().take(TURNS).collect() } else { messages.iter().skip(messages.len().saturating_sub(TURNS)).collect() };
    let slice: Vec<(String, String)> = picked.into_iter().map(|m| (m.role.clone(), m.content.clone())).collect();
    let mut title = None;
    for (n, p) in prompts(&slice).iter().enumerate() {
        let raw = crate::ask_local_model(p).await?;
        match clean(&raw) {
            Some(t) => { if n > 0 { println!("[Thread names] wording {} gave the title", n + 1); } title = Some(t); break; }
            None => println!("[Thread names] wording {}: the model's answer was not a title ({} characters)", n + 1, raw.chars().count()),
        }
    }
    let Some(title) = title else { return why("the model on this device gave no usable title for it. Try again after another message or two.") };
    let wrote = crate::conversation_history::set_session_title_auto(pool, session_id, user_id, &title).await.map_err(|e| e.to_string())?;
    if !wrote { return Ok(None); }
    println!("[Thread names] named by the local model after {} exchanges", user_turns);
    Ok(Some(title))
}

/// After an exchange is logged: name the thread when due, in the background, and tell the
/// page. Nothing is sent anywhere; a device without a local model does nothing.
pub fn after_exchange(session_id: String, user_id: String) {
    tokio::spawn(async move {
        let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await else { return };
        match name_thread(&pool, &session_id, &user_id, false).await {
            Ok(Some(title)) => tell_page(&session_id, &title),
            Ok(None) => {}
            Err(e) => eprintln!("[Thread names] not named: {}", e),
        }
        pool.close().await;
    });
}

pub fn tell_page(session_id: &str, title: &str) {
    use tauri::Emitter;
    if let Ok(guard) = crate::APP_HANDLE.lock() {
        if let Some(app) = guard.as_ref() {
            let _ = app.emit("thread-named", serde_json::json!({ "sessionId": session_id, "title": title }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// THREAD_NAME_MODEL=/path/model.gguf: the title prompt against a real model, five times
    /// over three made-up threads, printing what came back and what `clean` made of it.
    #[test]
    #[ignore]
    fn title_trial() {
        let Ok(model) = std::env::var("THREAD_NAME_MODEL") else { return };
        let long = |t: &str| format!("{} {}", t, "and there is more to say about it than fits in one line, with a few details that matter and some that do not, ".repeat(3));
        let threads: Vec<Vec<(String, String)>> = vec![
            vec![("user".into(), long("My car is making a grinding noise when I brake")), ("assistant".into(), long("That usually means the brake pads are worn")), ("user".into(), long("How much should new pads and rotors cost")), ("assistant".into(), long("Between 300 and 600 dollars at an independent shop")), ("user".into(), "ok and how long can I wait".into()), ("assistant".into(), long("Not long: grinding means metal on metal"))],
            vec![("user".into(), "what should I plant in a shady corner of the garden".into()), ("assistant".into(), long("Hostas, ferns and astilbe do well in shade")), ("user".into(), "the soil is clay".into()), ("assistant".into(), long("Then add compost first and choose hostas"))],
            vec![("user".into(), long("I'm gonna apply for a business number and they refused me the first time")), ("assistant".into(), long("Call them and have the registered name and address ready")), ("user".into(), "what else do they ask".into()), ("assistant".into(), long("A phone number, a website and the line of business")), ("user".into(), "thanks".into()), ("assistant".into(), "You're welcome.".into())],
        ];
        // A few short ones as well: the model answered these with nothing under the first wording.
        let short = |a: &str, b: &str| vec![("user".to_string(), a.to_string()), ("assistant".to_string(), "Call them and have the registered name and address ready".to_string()), ("user".to_string(), b.to_string()), ("assistant".to_string(), "A phone number, a website and the line of business".to_string())];
        let mut threads = threads;
        threads.push(short("How do I apply for a business number", "what else do they ask"));
        threads.push(short("what is a good way to learn to juggle", "how long does it take"));
        threads.push(short("my knee hurts when I run downhill", "should I see a doctor about it"));
        let mut named = 0;
        for (i, t) in threads.iter().enumerate() {
            let mut got = None;
            for (n, p) in prompts(t).iter().enumerate() {
                let r = crate::llm::local_models::generate_with_local_model(&model, vec![crate::llm::Message { role: "user".into(), content: p.clone() }], Some(4096), Some(0.3));
                if let Some(title) = r.ok().and_then(|r| clean(&r.content)) { got = Some((n + 1, title)); break; }
            }
            if got.is_some() { named += 1; }
            println!("TRIAL thread {i}: {:?}", got);
        }
        println!("TRIAL named {named} of {}", threads.len());
    }

    #[test]
    fn a_thread_is_named_at_the_third_exchange_and_every_sixth_after() {
        assert!(!due(1) && !due(2) && due(3) && !due(4) && !due(8) && due(9) && due(15) && !due(16) && due(21));
    }

    #[test]
    fn the_answer_is_cleaned_into_a_title_or_refused() {
        assert_eq!(clean("Title: \"Planning the week's dinners.\"").as_deref(), Some("Planning the week's dinners"));
        assert_eq!(clean("  **Grocery list and chili**\nMore text").as_deref(), Some("Grocery list and chili"));
        assert_eq!(clean("Dinners"), None, "one word is not a title");
        assert_eq!(clean(""), None);
        assert_eq!(clean("this is a very long title that goes on and on and on and on and on and on"), None);
    }

    #[test]
    fn the_prompt_names_the_speakers_and_keeps_each_turn_short() {
        let turns = [("user".to_string(), "what   can I make tonight".to_string()), ("assistant".to_string(), "x ".repeat(500)), ("user".to_string(), "thanks".to_string())];
        let p = prompt(&turns);
        assert!(p.starts_with("Person: what can I make tonight\nAssistant: x x x"));
        assert!(p.ends_with("Summarize this thread and give it a title in ten words or less. Reply with the title only."));
        assert!(p.len() < 700);
        let f = prompt_fenced(&turns);
        assert!(f.starts_with("Below, between the lines of dashes") && !f.contains("thanks") && f.ends_with("The title is:"));
        assert_eq!(prompts(&turns).len(), 3);
        assert_eq!(clean("The title is: Business number application refusal").as_deref(), Some("Business number application refusal"));
        assert_eq!(clean("Title: Apply for business number: steps and info").as_deref(), Some("Apply for business number: steps and info"));
        assert_eq!(clean("The person asked about juggling, but the assistant gave irrelevant information about phone numbers"), None);
    }
}
