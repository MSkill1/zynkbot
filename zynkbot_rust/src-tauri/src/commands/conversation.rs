use crate::conversation_history;
use crate::conversation_engine::ConversationEngine;

#[tauri::command]
pub async fn list_conversation_sessions(
    user_id: String,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<conversation_history::ConversationSession>, String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e: sqlx::Error| e.to_string())?;
    // The standing "Quick questions" and "Ensemble" threads are read inside their own
    // windows, not here (Matt, 2026-11-12: History is full enough). The query leaves
    // them out before the page is cut; filtering after LIMIT returned short pages that
    // lost real threads once there were more than a page of them (code review, 2026-11-26).
    conversation_history::list_sessions(&pool, &user_id, limit.unwrap_or(50), offset.unwrap_or(0))
        .await
        .map_err(|e: sqlx::Error| e.to_string())
}

/// The standing threads read inside their own windows and kept out of History: the one
/// the Quick question window files into (QuickQuestionModal.jsx) and, since 2026-11-18,
/// the one every Ensemble run is saved to (EnsembleModal.jsx, "Earlier").
pub(crate) fn is_hidden_thread(session_id: &str) -> bool {
    session_id.starts_with("quick-questions-") || session_id.starts_with(ENSEMBLE_PREFIX)
}

/// The Ensemble window's standing thread is `ensemble-<user id>`.
pub(crate) const ENSEMBLE_PREFIX: &str = "ensemble-";

/// A thread is closed while its close is at or after its last message, to the second (see
/// get_latest_thread). One wording for both places that ask.
const CLOSED_SQL: &str = "(closed_at IS NOT NULL AND strftime('%s', closed_at) >= strftime('%s', last_active))";

/// The thread any of the user's devices wrote to most recently (2026-10-28, single shared
/// context): the one every device lands in when it is brought back to the front. Threads
/// with no messages (a started-and-abandoned "New") are not counted, and neither are the
/// standing "Quick questions" and "Ensemble" threads (2026-11-12, 2026-11-18): a quick
/// question or an Ensemble run must not move every device into that thread.
#[tauri::command]
pub async fn get_latest_thread(user_id: String) -> Result<Option<serde_json::Value>, String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url).await.map_err(|e: sqlx::Error| e.to_string())?;
    // The thread written to last, or nothing when it was closed with New (0029): the next
    // older thread is not offered in its place, since New means "I am done here" and not
    // "show me last week's instead" (tester Mike, 2026-11-17). Both times are compared
    // to the second: closed_at carries milliseconds and last_active does not, so a
    // message written in the same second as the close used to leave the thread closed
    // (code review, 2026-11-26). A device whose clock runs behind can still write a
    // last_active before the close; that is the clock, not this test.
    let sql = format!(
        "SELECT session_id, last_active, message_count, title, {CLOSED_SQL} AS closed
         FROM conversation_sessions
         WHERE user_id = ? AND message_count > 0
           AND session_id NOT LIKE 'quick-questions-%' AND session_id NOT LIKE 'ensemble-%'
         ORDER BY last_active DESC LIMIT 1");
    let row: Option<(String, String, i64, Option<String>, i64)> = sqlx::query_as(&sql)
        .bind(&user_id).fetch_optional(&pool).await.map_err(|e| e.to_string())?;
    pool.close().await;
    Ok(row.filter(|r| r.4 == 0).map(|(session_id, last_active, message_count, title, _)| serde_json::json!({
        "session_id": session_id, "last_active": last_active, "message_count": message_count,
        "title": title.unwrap_or_default() })))
}

/// New was pressed on this thread: it is closed on every device once the row syncs.
#[tauri::command]
pub async fn close_thread(session_id: String, user_id: String) -> Result<bool, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await.map_err(|e: sqlx::Error| e.to_string())?;
    let r = conversation_history::set_session_closed(&pool, &session_id, &user_id).await.map_err(|e| e.to_string());
    pool.close().await;
    if r.as_ref().map_or(false, |v| *v) { println!("[Session] thread {} closed with New", session_id); }
    r
}

/// Whether this thread is closed now: New was pressed on it, here or on another device,
/// and nothing has been written in it since. The same test as get_latest_thread. A thread
/// this device does not have is not closed.
pub(crate) async fn thread_is_closed(pool: &sqlx::SqlitePool, session_id: &str, user_id: &str) -> Result<bool, sqlx::Error> {
    let sql = format!("SELECT {CLOSED_SQL} FROM conversation_sessions WHERE session_id = ? AND user_id = ?");
    let closed: Option<Option<i64>> = sqlx::query_scalar(&sql)
        .bind(session_id).bind(user_id).fetch_optional(pool).await?;
    Ok(closed.flatten() == Some(1))
}

/// Asked by a device about the thread it is showing (KI-137, tester Mike, 2026-12-09):
/// New on one device closed the thread in the table everywhere, but a device already
/// showing it never looked, and kept it on screen. The page asks this when it comes back
/// to the front, when a sync brings news and after its own reply, and clears to an empty
/// conversation when a thread it had seen open is now closed (App.jsx, closedElsewhere.js).
#[tauri::command]
pub async fn is_thread_closed(session_id: String, user_id: String) -> Result<bool, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await.map_err(|e: sqlx::Error| e.to_string())?;
    let r = thread_is_closed(&pool, &session_id, &user_id).await.map_err(|e| e.to_string());
    pool.close().await;
    r
}

#[tauri::command]
pub async fn get_conversation_messages(
    session_id: String,
) -> Result<Vec<conversation_history::ConversationMessage>, String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e: sqlx::Error| e.to_string())?;
    conversation_history::get_messages(&pool, &session_id)
        .await
        .map_err(|e: sqlx::Error| e.to_string())
}

/// The pictures this device kept for a thread (thread_pictures.rs), for the page to put
/// back under the messages they were sent with. Empty for a thread that has none, or that
/// is no longer one of the five that keep theirs.
#[tauri::command]
pub async fn thread_pictures(session_id: String) -> Result<Vec<crate::thread_pictures::MessagePictures>, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e: sqlx::Error| e.to_string())?;
    let kept = crate::thread_pictures::of_thread(&pool, &session_id).await.map_err(|e| e.to_string());
    pool.close().await;
    kept
}

#[tauri::command]
pub async fn search_conversations(
    user_id: String,
    query: String,
    date_from: Option<String>,
    date_to: Option<String>,
) -> Result<Vec<conversation_history::ConversationSession>, String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e: sqlx::Error| e.to_string())?;
    conversation_history::search(
        &pool,
        &user_id,
        &query,
        date_from.as_deref(),
        date_to.as_deref(),
    )
    .await
    .map(|v| v.into_iter().filter(|s| !is_hidden_thread(&s.session_id)).collect())
    .map_err(|e: sqlx::Error| e.to_string())
}

/// Pin a conversation to the top of History (or unpin it).
#[tauri::command]
pub async fn set_session_pinned(
    session_id: String,
    user_id: String,
    pinned: bool,
) -> Result<bool, String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e: sqlx::Error| e.to_string())?;
    conversation_history::set_session_pinned(&pool, &session_id, &user_id, pinned)
        .await
        .map_err(|e: sqlx::Error| e.to_string())
}

/// Rename a conversation in History. An empty title clears the custom name.
/// "Name this thread" in the conversation header: the local model names it now
/// (thread_names.rs). None when there is no local model, too little said, or the
/// person typed the title themselves.
#[tauri::command]
pub async fn name_thread_now(session_id: String, user_id: String) -> Result<Option<String>, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await.map_err(|e| e.to_string())?;
    let r = crate::thread_names::name_thread(&pool, &session_id, &user_id, true).await;
    pool.close().await;
    r
}

#[tauri::command]
pub async fn set_session_title(
    session_id: String,
    user_id: String,
    title: String,
) -> Result<bool, String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e: sqlx::Error| e.to_string())?;
    conversation_history::set_session_title(&pool, &session_id, &user_id, &title)
        .await
        .map_err(|e: sqlx::Error| e.to_string())
}

#[tauri::command]
pub async fn delete_conversation_session(
    session_id: String,
    user_id: String,
) -> Result<bool, String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e: sqlx::Error| e.to_string())?;
    let deleted = conversation_history::delete_session(&pool, &session_id, &user_id)
        .await
        .map_err(|e: sqlx::Error| e.to_string())?;
    // Its pictures go with it (thread_pictures.rs).
    if deleted && crate::thread_pictures::forget(&crate::thread_pictures::root(), &session_id) {
        println!("[Pictures] the deleted thread's pictures were removed from this device");
    }
    Ok(deleted)
}

#[tauri::command]
pub async fn store_message_feedback(
    message_id: String,
    session_id: String,
    user_id: String,
    rating: i16,
    model_backend: Option<String>,
    containment_mode: Option<String>,
) -> Result<(), String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e: sqlx::Error| e.to_string())?;
    sqlx::query(
        "INSERT INTO message_feedback (message_id, session_id, user_id, rating, model_backend, containment_mode)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (message_id, user_id) DO UPDATE SET rating = EXCLUDED.rating"
    )
    .bind(&message_id)
    .bind(&session_id)
    .bind(&user_id)
    .bind(rating)
    .bind(&model_backend)
    .bind(&containment_mode)
    .execute(&pool)
    .await
    .map_err(|e: sqlx::Error| e.to_string())?;
    Ok(())
}

/// Build a conversation prompt from input, history, and recalled memories
#[tauri::command]
pub async fn build_conversation_prompt(
    user_input: String,
    conversation_history: Option<Vec<crate::conversation_engine::ConversationTurn>>,
    recalled_memories: Option<Vec<crate::conversation_engine::Memory>>,
    backend: String,
) -> Result<String, String> {
    println!("[Rust ConversationEngine] Building conversation prompt...");

    let engine = ConversationEngine::new();
    let is_api = ConversationEngine::is_api_model(&backend);

    let prompt = engine.build_prompt(
        &user_input,
        conversation_history.as_deref(),
        recalled_memories.as_deref(),
        is_api,
        None,
    );

    Ok(prompt)
}

#[tauri::command]
pub async fn clear_conversation_history(user_id: String) -> Result<serde_json::Value, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Database connection failed: {}", e))?;

    let result = sqlx::query("DELETE FROM conversation_sessions WHERE user_id = ?")
        .bind(&user_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("Failed to clear conversation history: {}", e))?;

    let deleted = result.rows_affected();
    println!("[ConvHistory] Cleared {} sessions for user {}", deleted, &user_id[..8.min(user_id.len())]);
    // No thread is left to keep a picture for (thread_pictures.rs).
    crate::thread_pictures::tidy(&pool).await;

    Ok(serde_json::json!({ "deleted_count": deleted }))
}

// ============================================================================
// A SEAL THE USER MAKES (2026-10-27): one chosen thread as a signed file. See seal.rs.
// ============================================================================

/// One thread as a sealed file's text: its name, the JSON, and the facts the page shows.
/// Nothing is written to the database, and nothing to disk here.
pub(crate) async fn sealed_thread_text(pool: &sqlx::SqlitePool, session_id: &str, user_id: &str, key_path: &std::path::Path)
    -> Result<(String, String, serde_json::Value), String>
{
    let session: Option<(Option<String>, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "SELECT title, started_at FROM conversation_sessions WHERE session_id = ? AND user_id = ?")
        .bind(session_id).bind(user_id)
        .fetch_optional(pool).await.map_err(|e| format!("Database error: {}", e))?;
    let Some((title, started_at)) = session else {
        return Err("No such thread".to_string());
    };
    let messages = conversation_history::get_messages(pool, session_id).await
        .map_err(|e| format!("Database error: {}", e))?;
    if messages.is_empty() {
        return Err("The thread has no messages to seal".to_string());
    }
    let thread = crate::seal::SealedThread {
        session_id: session_id.to_string(),
        title: title.unwrap_or_default(),
        started_at: started_at.to_rfc3339(),
        messages: messages.into_iter().map(|m| crate::seal::SealedMessage {
            role: m.role, at: m.created_at.to_rfc3339(), text: m.content,
        }).collect(),
    };
    let key = crate::seal::load_or_create_key(key_path)?;
    let sealed_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let file = crate::seal::seal(thread, &key, &sealed_at);
    let name = crate::seal::file_name(&file.thread.title, &sealed_at);
    let json = serde_json::to_string_pretty(&file).map_err(|e| format!("Cannot write the seal: {}", e))?;
    let facts = serde_json::json!({
        "file_name": name,
        "sealed_at": sealed_at,
        "messages": file.thread.messages.len(),
        "signer": file.signer,
    });
    Ok((name, json, facts))
}

/// "Export a sealed copy" in Conversation History (Matt, 2026-12-09; seal.rs is of
/// 2026-10-27). On a computer the file `<title>-<date>.zynkseal.json` is written to the seals
/// folder and its place returned. On a phone nothing is written: the text is returned for the
/// system's share sheet, so the copy goes only where the person sends it (the phone's Zynkbot
/// folder can be seen by linked devices). Nothing is written to the database either way.
#[tauri::command]
pub async fn seal_thread(session_id: String, user_id: String) -> Result<serde_json::Value, String> {
    let pool = crate::db::create_pool().await.map_err(|e| format!("Database error: {}", e))?;
    let made = sealed_thread_text(&pool, &session_id, &user_id, &crate::seal::key_path()).await;
    pool.close().await;
    let (name, json, mut facts) = made?;
    if cfg!(target_os = "android") {
        facts["text"] = serde_json::json!(json);
        println!("[Seal] thread {} sealed: {} messages, handed to the page for the share sheet", session_id, facts["messages"]);
    } else {
        let dir = crate::seal::seals_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {}", dir.display(), e))?;
        let path = dir.join(&name);
        std::fs::write(&path, json).map_err(|e| format!("Cannot write {}: {}", path.display(), e))?;
        println!("[Seal] thread {} sealed: {} messages, {}", session_id, facts["messages"], path.display());
        facts["path"] = serde_json::json!(path.to_string_lossy());
        facts["folder"] = serde_json::json!(dir.to_string_lossy());
    }
    Ok(facts)
}

/// What a check of a sealed copy found, with `by_this_device`: whether this device's own key
/// made the seal. Any copy of Zynkbot can make the check; only the sealing device says "mine".
fn seal_check(text: &str) -> Result<serde_json::Value, String> {
    let file: crate::seal::SealFile = serde_json::from_str(text).map_err(|_| "This is not a sealed copy made by Zynkbot.".to_string())?;
    let verdict = crate::seal::verify(&file);
    let own = crate::seal::own_signer().map(|k| k == verdict.signer).unwrap_or(false);
    let mut out = serde_json::to_value(&verdict).map_err(|e| e.to_string())?;
    out["by_this_device"] = serde_json::json!(own);
    Ok(out)
}

/// "Check a sealed copy" on a computer: the file the person picked.
#[tauri::command]
pub async fn verify_seal_file(path: String) -> Result<serde_json::Value, String> {
    let text = std::fs::read_to_string(&path).map_err(|_| "That file could not be read.".to_string())?;
    seal_check(&text)
}

/// "Check a sealed copy" on a phone: the text of the file the phone's picker handed over.
#[tauri::command]
pub async fn verify_seal_text(text: String) -> Result<serde_json::Value, String> {
    seal_check(&text)
}

/// This device's seal signer (public key, hex), so the user can recognise their own seals.
#[tauri::command]
pub async fn seal_signer_key() -> Result<String, String> {
    let key = crate::seal::load_or_create_key(&crate::seal::key_path())?;
    Ok(hex::encode(key.verifying_key().to_bytes()))
}

/// A searched answer that came back written by the model's own provider (2026-10-27)
/// goes into the thread the way a synthesised one did: "Web search: <query>" and the
/// answer. Without this the answer was on screen and nowhere else, and gone after a
/// restart. Not in HIPAA mode, which keeps no thread.
#[tauri::command]
pub async fn log_web_search_answer(session_id: String, user_id: String, query: String, answer: String, backend: String, containment_mode: String, sources: Option<serde_json::Value>) -> Result<(), String> {
    if containment_mode.eq_ignore_ascii_case("hipaa") { return Ok(()); }
    let pool = crate::db::create_pool().await.map_err(|e| format!("Database error: {}", e))?;
    let user_line = format!("Web search: \"{}\"", query);
    // The sources go on the row too (0028), so the list under the answer survives a restart.
    let result = conversation_history::log_exchange_with_sources(&pool, &session_id, &user_id, &user_line, &answer, &backend, &containment_mode, true, "typed", sources.as_ref()).await;
    pool.close().await;
    result.map_err(|e| format!("Could not log the searched answer: {}", e))
}

/// An Ensemble run saved as one exchange: the question as the user line, the synthesized
/// answer as the reply, the models as the backend, and the individual replies, the
/// coordinator and any web sources on the row's sources_json (Matt, 2026-11-18: a long
/// answer was lost when the window was closed by accident). `run_ensemble` files every run
/// into the standing `ensemble-<user>` thread before it returns, so nothing depends on the
/// window staying open; "Add to conversation" files the same exchange into the open thread
/// through `add_ensemble_to_thread`. Both sync like any other message. Skipped in HIPAA
/// mode, as the searched answer is.
pub(crate) async fn log_ensemble_exchange(
    pool: &sqlx::SqlitePool,
    session_id: &str,
    user_id: &str,
    question: &str,
    answer: &str,
    models: &[String],
    containment_mode: &str,
    coordinator_model: &str,
    individual_responses: &serde_json::Value,
    search_results: &serde_json::Value,
) -> Result<(), String> {
    if containment_mode.eq_ignore_ascii_case("hipaa") { return Ok(()); }
    let standing = session_id.starts_with(ENSEMBLE_PREFIX);
    let backend = format!("Ensemble: {}", models.join(", "));
    // The web sources keep the shape ChatMessage renders ({query, results, num_results});
    // the replies sit beside them under "ensemble".
    let mut sources = match search_results {
        serde_json::Value::Object(m) => serde_json::Value::Object(m.clone()),
        _ => serde_json::json!({}),
    };
    sources["ensemble"] = serde_json::json!({
        "coordinator": coordinator_model,
        "individual": individual_responses,
    });
    conversation_history::log_exchange_with_sources(
        pool, session_id, user_id, question, answer, &backend, containment_mode,
        !standing, "typed", Some(&sources),
    ).await.map_err(|e| format!("Could not save the Ensemble answer: {}", e))?;
    if standing {
        // Named once; the row is not rewritten (and re-synced) when the name is there.
        let title: Option<String> = sqlx::query_scalar("SELECT title FROM conversation_sessions WHERE session_id = ? AND user_id = ?")
            .bind(session_id).bind(user_id).fetch_optional(pool).await.map_err(|e| e.to_string())?.flatten();
        if title.as_deref().map_or(true, |t| t.trim().is_empty()) {
            conversation_history::set_session_title(pool, session_id, user_id, "Ensemble").await.map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// "Add to conversation" in the Ensemble window: the run goes into the open thread as one
/// exchange, so it is there after a restart and on every synced device (it used to be
/// shown on screen only).
#[tauri::command]
pub async fn add_ensemble_to_thread(
    session_id: String,
    user_id: String,
    question: String,
    answer: String,
    models: Vec<String>,
    containment_mode: String,
    coordinator_model: Option<String>,
    individual_responses: Option<serde_json::Value>,
    search_results: Option<serde_json::Value>,
) -> Result<(), String> {
    let pool = crate::db::create_pool().await.map_err(|e| format!("Database error: {}", e))?;
    let result = log_ensemble_exchange(
        &pool, &session_id, &user_id, &question, &answer, &models, &containment_mode,
        coordinator_model.as_deref().unwrap_or(""),
        individual_responses.as_ref().unwrap_or(&serde_json::Value::Null),
        search_results.as_ref().unwrap_or(&serde_json::Value::Null),
    ).await;
    pool.close().await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn test_pool() -> sqlx::SqlitePool {
        let pool = SqlitePoolOptions::new().connect("sqlite::memory:").await.expect("in-memory DB failed");
        sqlx::migrate!("./migrations").run(&pool).await.expect("migration failed");
        pool
    }

    /// The thread's last message, moved by hand: the real clock gives whole seconds, and a
    /// test cannot wait for the next one.
    async fn last_written(pool: &sqlx::SqlitePool, sid: &str, seconds_from_now: i64) {
        sqlx::query("UPDATE conversation_sessions SET last_active = strftime('%Y-%m-%dT%H:%M:%S+00:00', 'now', ?) WHERE session_id = ?")
            .bind(format!("{:+} seconds", seconds_from_now)).bind(sid).execute(pool).await.unwrap();
    }

    #[tokio::test]
    async fn a_thread_is_closed_from_new_until_it_is_written_in_again() {
        let pool = test_pool().await;
        conversation_history::open_session(&pool, "s1", "u1", "what oil does the car take", "anthropic", "guardian").await.unwrap();
        conversation_history::log_exchange(&pool, "s1", "u1", "what oil does the car take", "0W-20.", "anthropic", "guardian", true, "typed").await.unwrap();
        last_written(&pool, "s1", -60).await;

        // Open: never closed.
        assert!(!thread_is_closed(&pool, "s1", "u1").await.unwrap());

        // New was pressed on it (on any device: the mark is the same row once synced).
        assert!(conversation_history::set_session_closed(&pool, "s1", "u1").await.unwrap());
        assert!(thread_is_closed(&pool, "s1", "u1").await.unwrap());

        // Written in again afterwards: open again.
        last_written(&pool, "s1", 5).await;
        assert!(!thread_is_closed(&pool, "s1", "u1").await.unwrap());

        // A close in the same second as the last message counts as closed: closed_at
        // carries milliseconds and last_active does not, so the two are compared to the
        // second, as get_latest_thread does.
        sqlx::query("UPDATE conversation_sessions SET closed_at = '2026-12-09T12:00:00.800Z', last_active = '2026-12-09T12:00:00+00:00' WHERE session_id = 's1'")
            .execute(&pool).await.unwrap();
        assert!(thread_is_closed(&pool, "s1", "u1").await.unwrap());
        sqlx::query("UPDATE conversation_sessions SET last_active = '2026-12-09T12:00:01+00:00' WHERE session_id = 's1'")
            .execute(&pool).await.unwrap();
        assert!(!thread_is_closed(&pool, "s1", "u1").await.unwrap());

        // A thread this device does not have is not closed, and neither is another user's.
        assert!(!thread_is_closed(&pool, "no-such-thread", "u1").await.unwrap());
        assert!(conversation_history::set_session_closed(&pool, "s1", "u1").await.unwrap());
        last_written(&pool, "s1", -60).await;
        assert!(thread_is_closed(&pool, "s1", "u1").await.unwrap());
        assert!(!thread_is_closed(&pool, "s1", "someone-else").await.unwrap());
    }
}
