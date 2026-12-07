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
const TURNS: usize = 6;
const MAX_CHARS: usize = 60;

pub fn prompt(turns: &[(String, String)]) -> String {
    let mut s = String::from("Give this conversation a title of three to six words, plain, with no quotes and no full stop. Reply with the title only.\n\n");
    for (role, content) in turns {
        let who = if role == "user" { "User" } else { "Zynkbot" };
        let text: String = content.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
        s.push_str(&format!("{}: {}\n", who, text));
    }
    s.push_str("\nTitle:");
    s
}

/// The model's answer as a title, or None when it is not one: the first line, quotes and
/// a trailing full stop taken off, "Title:" taken off, two to ten words, at most 60 characters.
pub fn clean(raw: &str) -> Option<String> {
    let line = raw.lines().map(str::trim).find(|l| !l.is_empty())?;
    let line = line.trim_start_matches("Title:").trim_start_matches("title:").trim();
    let line = line.trim_matches(|c: char| c == '"' || c == '\'' || c == '“' || c == '”' || c == '*' || c == '#').trim();
    let line = line.trim_end_matches('.').trim();
    let words = line.split_whitespace().count();
    if words < 2 || words > 10 || line.chars().count() > MAX_CHARS || line.contains("</") { return None; }
    Some(line.to_string())
}

/// Names the thread from its turns, by the local model. `force` is the button: it names
/// even when not due, but still never over a title the person typed. Returns the new title.
pub async fn name_thread(pool: &SqlitePool, session_id: &str, user_id: &str, force: bool) -> Result<Option<String>, String> {
    let by_user: Option<i64> = sqlx::query_scalar("SELECT title_by_user FROM conversation_sessions WHERE session_id = ? AND user_id = ?")
        .bind(session_id).bind(user_id).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    if by_user.unwrap_or(0) != 0 { return Ok(None); }
    let messages = crate::conversation_history::get_messages(pool, session_id).await.map_err(|e| e.to_string())?;
    let user_turns = messages.iter().filter(|m| m.role == "user").count();
    if !force && !due(user_turns) { return Ok(None); }
    if messages.len() < 2 { return Ok(None); }
    let first_time = user_turns <= 3;
    let picked: Vec<&crate::conversation_history::ConversationMessage> = if first_time { messages.iter().take(TURNS).collect() } else { messages.iter().skip(messages.len().saturating_sub(TURNS)).collect() };
    let slice: Vec<(String, String)> = picked.into_iter().map(|m| (m.role.clone(), m.content.clone())).collect();
    let raw = crate::ask_local_model(&prompt(&slice)).await?;
    let Some(title) = clean(&raw) else { println!("[Thread names] the model's answer was not a title: {:?}", raw.chars().take(80).collect::<String>()); return Ok(None) };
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
        let p = prompt(&[("user".into(), "what   can I make tonight".into()), ("assistant".into(), "x".repeat(500))]);
        assert!(p.starts_with("Give this conversation a title"));
        assert!(p.contains("User: what can I make tonight\nZynkbot: xxx"));
        assert!(p.len() < 700);
        assert!(p.ends_with("Title:"));
    }
}
