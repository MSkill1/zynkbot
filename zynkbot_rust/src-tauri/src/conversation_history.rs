// conversation_history.rs — Persistent conversation log
//
// Every completed exchange (user message + assistant response) is written here
// after the response is dispatched. Runs in a background task — never blocks
// the message handler.
//
// HIPAA mode: logging is skipped entirely. Raw conversation text is more
// sensitive than extracted facts; no persistent record is appropriate.

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

// ============================================================================
// TYPES
// ============================================================================

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct ConversationSession {
    pub id: i32,
    pub session_id: String,
    pub user_id: String,
    pub title: Option<String>,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub last_active: chrono::DateTime<chrono::Utc>,
    pub message_count: i32,
    pub model_backend: Option<String>,
    pub containment_mode: Option<String>,
    /// Held at the top of the history list regardless of date.
    pub pinned: bool,
    /// Search only (2026-11-01): a piece of the newest message that contains the search
    /// text, so the list can show why a thread matched. None outside a text search.
    #[sqlx(default)]
    #[serde(default)]
    pub match_snippet: Option<String>,
    /// Search only (2026-12-09): how many of the thread's messages contain the search text.
    /// The list says it beside the thread, and the opened thread steps through exactly
    /// these messages. 0 for a thread found by its title alone; None outside a text search.
    #[sqlx(default)]
    #[serde(default)]
    pub match_count: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct ConversationMessage {
    pub id: i64,
    pub session_id: String,
    pub user_id: String,
    pub role: String,
    pub content: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub model_backend: Option<String>,
    pub containment_mode: Option<String>,
    /// Sources behind a searched or page-read answer (0028), JSON text or NULL.
    #[sqlx(default)]
    pub sources_json: Option<String>,
}

// ============================================================================
// TABLE SETUP — idempotent, safe to call on every startup
// ============================================================================

pub async fn ensure_tables(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    // Schema comes from the migrations. Repeat the timestamp normalisation from
    // migration 0002 on every start as a safety net: any writer that still omits the
    // timestamp columns gets SQLite's datetime('now') default (space format), which
    // would misorder the history list again.
    for sql in [
        "UPDATE conversation_sessions SET started_at  = replace(started_at,  ' ', 'T') || '+00:00' WHERE started_at  NOT LIKE '%T%'",
        "UPDATE conversation_sessions SET last_active = replace(last_active, ' ', 'T') || '+00:00' WHERE last_active NOT LIKE '%T%'",
        "UPDATE conversation_messages SET created_at  = replace(created_at,  ' ', 'T') || '+00:00' WHERE created_at  NOT LIKE '%T%'",
    ] {
        let fixed = sqlx::query(sql).execute(pool).await?.rows_affected();
        if fixed > 0 {
            println!("[ConvHistory] normalised {} timestamp rows", fixed);
        }
    }
    // Repair message counts that drifted: until 0.9.6-beta2 the first exchange of a
    // thread was never counted (the INSERT left the column at its default of 0 and
    // only the ON CONFLICT path added 2), so every thread read 2 short and a
    // one-exchange thread said "0 messages". Only rows that are wrong are touched.
    let recounted = sqlx::query(
        "UPDATE conversation_sessions SET message_count = (
             SELECT COUNT(*) FROM conversation_messages m WHERE m.session_id = conversation_sessions.session_id
         ) WHERE message_count <> (
             SELECT COUNT(*) FROM conversation_messages m WHERE m.session_id = conversation_sessions.session_id
         )",
    )
    .execute(pool)
    .await?
    .rows_affected();
    if recounted > 0 {
        println!("[ConvHistory] repaired message_count on {} threads", recounted);
    }
    println!("[ConvHistory] ✅ Tables ready");
    Ok(())
}

/// Give a thread a name of the user's choosing. An empty name clears the custom
/// title, which puts the automatic one (first message) back the next time a
/// message is logged.
pub async fn set_session_title(
    pool: &SqlitePool,
    session_id: &str,
    user_id: &str,
    title: &str,
) -> Result<bool, sqlx::Error> {
    let title: String = title.trim().chars().take(120).collect();
    // A title the person typed is theirs: the app's own naming never writes over it (0030).
    let result = sqlx::query(
        "UPDATE conversation_sessions SET title = ?, title_by_user = 1, title_at = ? WHERE session_id = ? AND user_id = ?",
    )
    .bind(&title)
    .bind(title_time())
    .bind(session_id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// The name a thread takes from the message that names it: its first 60 characters. A
/// picture sent by itself is stored as its one-line record, "[Picture: ...]" (2026-12-23);
/// the name leaves the brackets off, so History reads "Picture: A lunch menu ..." and not
/// a line that opens with a bracket and is cut before it closes.
pub(crate) fn title_from(first_message: &str) -> String {
    let t = first_message.trim();
    let t = t.strip_prefix('[').and_then(|r| r.strip_suffix(']'))
        .filter(|r| r.starts_with("Picture: ") && !r.contains('\n'))
        .unwrap_or(first_message);
    t.chars().take(60).collect()
}

/// Make a thread visible in History the moment its first message is sent, rather
/// than after the reply has streamed and been logged. Until 0.9.6-beta2 a thread had
/// no row until `log_exchange` ran, so opening History while the first reply was
/// still coming showed nothing for it, and "Current thread" could not label it
/// (2026-09-14). Idempotent: an existing row is left exactly as it is;
/// `log_exchange` then updates it as before.
pub async fn open_session(
    pool: &SqlitePool,
    session_id: &str,
    user_id: &str,
    first_message: &str,
    model_backend: &str,
    containment_mode: &str,
) -> Result<bool, sqlx::Error> {
    let title_snippet: String = first_message.chars().take(60).collect();
    let result = sqlx::query(
        "INSERT OR IGNORE INTO conversation_sessions
             (session_id, user_id, title, started_at, last_active, message_count, model_backend, containment_mode)
         VALUES (?, ?, ?, strftime('%Y-%m-%dT%H:%M:%S+00:00','now'), strftime('%Y-%m-%dT%H:%M:%S+00:00','now'), 0, ?, ?)",
    )
    .bind(session_id)
    .bind(user_id)
    .bind(&title_snippet)
    .bind(model_backend)
    .bind(containment_mode)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Close a conversation: New was pressed on it (0029). Closed while closed_at is at or
/// after last_active; a later message reopens it by moving last_active.
pub async fn set_session_closed(pool: &SqlitePool, session_id: &str, user_id: &str) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE conversation_sessions SET closed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE session_id = ? AND user_id = ?",
    )
    .bind(session_id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Pin or unpin a conversation; pinned ones are listed first.
pub async fn set_session_pinned(
    pool: &SqlitePool,
    session_id: &str,
    user_id: &str,
    pinned: bool,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE conversation_sessions SET pinned = ?, pinned_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE session_id = ? AND user_id = ?",
    )
    .bind(if pinned { 1 } else { 0 })
    .bind(session_id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

// ============================================================================
// WRITE — log a completed exchange
// ============================================================================

pub async fn log_exchange(
    pool: &SqlitePool,
    session_id: &str,
    user_id: &str,
    user_message: &str,
    assistant_message: &str,
    model_backend: &str,
    containment_mode: &str,
    name_thread: bool,
    input_mode: &str,
) -> Result<(), sqlx::Error> {
    log_exchange_with_sources(pool, session_id, user_id, user_message, assistant_message,
        model_backend, containment_mode, name_thread, input_mode, None).await
}

/// `sources`: the search results or pages the answer was built from, in the shape the
/// page renders ({ query, results: [{title, url, snippet}] }), kept on the assistant row so
/// the "View n search sources" list comes back with the thread (2026-10-30; before this it
/// was page state only and gone after a restart).
#[allow(clippy::too_many_arguments)]
pub async fn log_exchange_with_sources(
    pool: &SqlitePool,
    session_id: &str,
    user_id: &str,
    user_message: &str,
    assistant_message: &str,
    model_backend: &str,
    containment_mode: &str,
    name_thread: bool,
    input_mode: &str,
    sources: Option<&serde_json::Value>,
) -> Result<(), sqlx::Error> {
    // A thread deleted on this or another device stays deleted: saving into it would
    // recreate the row and sync the ghost back out (D13, 2026-10-06). The screen is
    // told to close such a thread; this covers the reply already in flight.
    let deleted: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deleted_sessions WHERE session_id = ?")
        .bind(session_id).fetch_one(pool).await?;
    if deleted > 0 {
        return Err(sqlx::Error::Protocol(format!(
            "conversation {} was deleted (here or on another device); the exchange was not saved — start a new conversation", session_id)));
    }
    // Auto-title: first 60 chars of the first message that is allowed to name the
    // thread (callers pass name_thread = false for turns that must not — fragments
    // and NO_QUERY turns never reach here; since 2026-09-08 real hands-free
    // exchanges may name a thread, otherwise a thread whose first questions were
    // spoken stayed untitled and unfindable). A thread named by nobody keeps an
    // empty title; the history panel shows a placeholder. The user can rename it.
    let title_snippet: String = if name_thread {
        title_from(user_message)
    } else {
        String::new()
    };

    // The row is normally created up front by open_session; a hands-free turn
    // creates it here. message_count is recomputed from the rows below after the
    // messages are stored, so it is exact even when a repeat is ignored. Before
    // 0.9.6-beta2 a fresh row was left at 0 and only the conflict path added 2, so
    // every thread's count read 2 short.
    sqlx::query(
        "INSERT INTO conversation_sessions
             (session_id, user_id, title, started_at, last_active, message_count, model_backend, containment_mode)
         VALUES (?, ?, ?, strftime('%Y-%m-%dT%H:%M:%S+00:00','now'), strftime('%Y-%m-%dT%H:%M:%S+00:00','now'), 0, ?, ?)
         ON CONFLICT (session_id) DO UPDATE SET
             last_active   = strftime('%Y-%m-%dT%H:%M:%S+00:00','now'),
             model_backend = EXCLUDED.model_backend,
             title         = CASE WHEN coalesce(conversation_sessions.title, '') = ''
                                  THEN EXCLUDED.title ELSE conversation_sessions.title END",
    )
    .bind(session_id)
    .bind(user_id)
    .bind(&title_snippet)
    .bind(model_backend)
    .bind(containment_mode)
    .execute(pool)
    .await?;

    // INSERT OR IGNORE: the unique index from migration 0011 makes an exact repeat
    // of (session, role, second, content) a no-op instead of a second row.
    sqlx::query(
        "INSERT OR IGNORE INTO conversation_messages
             (session_id, user_id, role, content, model_backend, containment_mode, created_at, input_mode)
         VALUES (?, ?, 'user', ?, ?, ?, strftime('%Y-%m-%dT%H:%M:%S+00:00','now'), ?)",
    )
    .bind(session_id)
    .bind(user_id)
    .bind(user_message)
    .bind(model_backend)
    .bind(containment_mode)
    .bind(input_mode)
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT OR IGNORE INTO conversation_messages
             (session_id, user_id, role, content, model_backend, containment_mode, created_at, input_mode, sources_json)
         VALUES (?, ?, 'assistant', ?, ?, ?, strftime('%Y-%m-%dT%H:%M:%S+00:00','now'), 'system', ?)",
    )
    .bind(session_id)
    .bind(user_id)
    .bind(assistant_message)
    .bind(model_backend)
    .bind(containment_mode)
    .bind(sources.map(|v| v.to_string()))
    .execute(pool)
    .await?;

    sqlx::query(
        "UPDATE conversation_sessions SET message_count = (
             SELECT COUNT(*) FROM conversation_messages m WHERE m.session_id = conversation_sessions.session_id
         ) WHERE session_id = ?",
    )
    .bind(session_id)
    .execute(pool)
    .await?;

    Ok(())
}

/// What happened to memory extraction for the latest exchange in a thread.
/// One of: gate_skipped, model_declined, duplicate, points_elsewhere, contradiction, stored, error.
/// Answers "did nothing memorable happen, or did extraction never run?" per session.
pub async fn set_extraction_outcome(pool: &SqlitePool, session_id: &str, outcome: &str) {
    let _ = sqlx::query(
        "UPDATE conversation_sessions SET last_extraction = ?, last_extraction_at = strftime('%Y-%m-%dT%H:%M:%S+00:00','now') WHERE session_id = ?",
    )
    .bind(outcome)
    .bind(session_id)
    .execute(pool)
    .await;
}

// ============================================================================
// READ — queries used by Tauri commands in lib.rs
// ============================================================================

pub async fn list_sessions(
    pool: &SqlitePool,
    user_id: &str,
    limit: i64,
    offset: i64,
) -> Result<Vec<ConversationSession>, sqlx::Error> {
    sqlx::query_as::<_, ConversationSession>(
        "SELECT id, session_id, user_id, title, started_at, last_active,
                message_count, model_backend, containment_mode, pinned
         FROM conversation_sessions
         WHERE user_id = ?
           AND session_id NOT LIKE 'quick-questions-%' AND session_id NOT LIKE 'ensemble-%'
         ORDER BY pinned DESC, last_active DESC
         LIMIT ? OFFSET ?",
    )
    .bind(user_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
}

/// Delete every thread of this user. Each leaves its deletion record first, as deleting
/// one thread does (`delete_session`). Without the records a device that was away, or was
/// paired again later, sent every cleared thread back (database review, 2026-12-10).
pub async fn clear_all(pool: &SqlitePool, user_id: &str) -> Result<u64, sqlx::Error> {
    sqlx::query("INSERT OR IGNORE INTO deleted_sessions (session_id) SELECT session_id FROM conversation_sessions WHERE user_id = ?")
        .bind(user_id).execute(pool).await?;
    let result = sqlx::query("DELETE FROM conversation_sessions WHERE user_id = ?")
        .bind(user_id).execute(pool).await?;
    Ok(result.rows_affected())
}

/// When a title is set, in the one form the devices compare as text (0032).
fn title_time() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// The app's own title for a thread (thread_names.rs): written only while the person has
/// not typed one. Returns whether it was written.
pub async fn set_session_title_auto(pool: &SqlitePool, session_id: &str, user_id: &str, title: &str) -> Result<bool, sqlx::Error> {
    let title: String = title.trim().chars().take(120).collect();
    let result = sqlx::query("UPDATE conversation_sessions SET title = ?, title_at = ? WHERE session_id = ? AND user_id = ? AND title_by_user = 0")
        .bind(&title).bind(title_time()).bind(session_id).bind(user_id).execute(pool).await?;
    Ok(result.rows_affected() > 0)
}

pub async fn get_messages(
    pool: &SqlitePool,
    session_id: &str,
) -> Result<Vec<ConversationMessage>, sqlx::Error> {
    sqlx::query_as::<_, ConversationMessage>(
        "SELECT id, session_id, user_id, role, content, created_at,
                model_backend, containment_mode, sources_json
         FROM conversation_messages
         WHERE session_id = ?
         ORDER BY created_at ASC, id ASC",
    )
    .bind(session_id)
    .fetch_all(pool)
    .await
}

pub async fn search(
    pool: &SqlitePool,
    user_id: &str,
    query: &str,
    date_from: Option<&str>,
    date_to: Option<&str>,
) -> Result<Vec<ConversationSession>, sqlx::Error> {
    // Both ends are days on this device's clock, compared with the day a conversation was
    // last written to on that same clock. Compared with the stored world time, a
    // conversation from the evening was found under the next day's date (2026-12-23).
    let date_from_val = date_from.unwrap_or("1970-01-01");
    let date_to_val = date_to.unwrap_or("2999-12-31").to_string();

    if query.trim().is_empty() {
        // Date-only filter — no text condition
        return sqlx::query_as::<_, ConversationSession>(
            "SELECT id, session_id, user_id, title, started_at, last_active,
                    message_count, model_backend, containment_mode, pinned
             FROM conversation_sessions
             WHERE user_id = ?
               AND date(last_active, 'localtime') >= ?
               AND date(last_active, 'localtime') <= ?
             ORDER BY pinned DESC, last_active DESC
             LIMIT 50",
        )
        .bind(user_id)
        .bind(date_from_val)
        .bind(&date_to_val)
        .fetch_all(pool)
        .await;
    }

    // LIKE for case-insensitive partial matching (SQLite LIKE is case-insensitive for ASCII).
    // Threads whose title matches come first, then the rest by date; each row carries a
    // piece of the newest matching message (2026-11-01: a search for "business" listed
    // five threads that mentioned it in passing above the one named for it).
    // Since 2026-12-09 each row also carries how many of its messages match, and the text
    // is taken as typed: a "%" or "_" in it is that character, not LIKE's wildcard. The
    // opened thread marks and steps through the matching messages on the page
    // (utils/findInThread.js), and the two have to count the same messages. The line
    // shown is from the last of them in the order the thread is read (get_messages): a
    // question and its reply are stamped in the same second, so the id settles it.
    let needle = query.trim().to_string();
    let pattern = like_pattern(&needle);
    sqlx::query_as::<_, ConversationSession>(
        "SELECT s.id, s.session_id, s.user_id, s.title,
                s.started_at, s.last_active, s.message_count,
                s.model_backend, s.containment_mode, s.pinned,
                (SELECT substr(m2.content, max(1, instr(lower(m2.content), lower(?)) - 50), 160)
                   FROM conversation_messages m2
                  WHERE m2.session_id = s.session_id AND m2.content LIKE ? ESCAPE '\\'
                  ORDER BY m2.created_at DESC, m2.id DESC LIMIT 1) AS match_snippet,
                (SELECT COUNT(*) FROM conversation_messages m3
                  WHERE m3.session_id = s.session_id AND m3.content LIKE ? ESCAPE '\\') AS match_count
         FROM conversation_sessions s
         WHERE s.user_id = ?
           AND (s.title LIKE ? ESCAPE '\\' OR EXISTS (SELECT 1 FROM conversation_messages m
                                          WHERE m.session_id = s.session_id AND m.content LIKE ? ESCAPE '\\'))
           AND date(s.last_active, 'localtime') >= ?
           AND date(s.last_active, 'localtime') <= ?
         ORDER BY (s.title LIKE ? ESCAPE '\\') DESC, s.last_active DESC
         LIMIT 50",
    )
    .bind(&needle)
    .bind(&pattern)
    .bind(&pattern)
    .bind(user_id)
    .bind(&pattern)
    .bind(&pattern)
    .bind(date_from_val)
    .bind(&date_to_val)
    .bind(&pattern)
    .fetch_all(pool)
    .await
}

/// The search text as a LIKE pattern that finds it anywhere, with LIKE's own special
/// characters escaped (the queries above say ESCAPE '\'): "100%" finds "100%", not every
/// message with "100" in it, and "to_do" does not find "to do".
fn like_pattern(needle: &str) -> String {
    let mut p = String::with_capacity(needle.len() + 2);
    p.push('%');
    for c in needle.chars() {
        if matches!(c, '\\' | '%' | '_') { p.push('\\'); }
        p.push(c);
    }
    p.push('%');
    p
}

pub async fn delete_session(
    pool: &SqlitePool,
    session_id: &str,
    user_id: &str,
) -> Result<bool, sqlx::Error> {
    // user_id check prevents deleting another user's session
    let result = sqlx::query(
        "DELETE FROM conversation_sessions
         WHERE session_id = ? AND user_id = ?",
    )
    .bind(session_id)
    .bind(user_id)
    .execute(pool)
    .await?;
    if result.rows_affected() > 0 {
        // Tombstone (0019): a reply saved into this thread later, here or on a device
        // that still had it open, must not recreate it (D13, 2026-10-06).
        sqlx::query("INSERT OR IGNORE INTO deleted_sessions (session_id) VALUES (?)")
            .bind(session_id).execute(pool).await?;
        sqlx::query("DELETE FROM conversation_messages WHERE session_id = ?")
            .bind(session_id).execute(pool).await?;
    }

    Ok(result.rows_affected() > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn test_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .expect("in-memory DB failed");
        sqlx::migrate!("./migrations").run(&pool).await.expect("migration failed");
        pool
    }

    async fn count(pool: &SqlitePool, sid: &str) -> i32 {
        sqlx::query_scalar("SELECT message_count FROM conversation_sessions WHERE session_id = ?")
            .bind(sid).fetch_one(pool).await.unwrap()
    }

    #[tokio::test]
    async fn thread_is_listed_from_the_first_message_and_counts_every_exchange() {
        let pool = test_pool().await;
        // The first message opens the thread before any reply exists.
        assert!(open_session(&pool, "s1", "u1", "my car is a 2019 Outback, what oil does it take", "anthropic", "guardian").await.unwrap());
        let listed = list_sessions(&pool, "u1", 10, 0).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].title.as_deref(), Some("my car is a 2019 Outback, what oil does it take"));
        assert_eq!(listed[0].message_count, 0);
        // Opening it again is a no-op.
        assert!(!open_session(&pool, "s1", "u1", "something else", "anthropic", "guardian").await.unwrap());

        log_exchange(&pool, "s1", "u1", "my car is a 2019 Outback, what oil does it take", "0W-20.", "anthropic", "guardian", true, "typed").await.unwrap();
        assert_eq!(count(&pool, "s1").await, 2, "first exchange must be counted");
        log_exchange(&pool, "s1", "u1", "and the filter?", "Subaru 15208AA170.", "anthropic", "guardian", true, "typed").await.unwrap();
        assert_eq!(count(&pool, "s1").await, 4);
        assert_eq!(get_messages(&pool, "s1").await.unwrap().len(), 4);
    }

    #[tokio::test]
    async fn a_thread_logged_without_open_session_still_counts_its_first_exchange() {
        let pool = test_pool().await;
        log_exchange(&pool, "s2", "u1", "hello", "hi", "anthropic", "guardian", true, "hands_free").await.unwrap();
        assert_eq!(count(&pool, "s2").await, 2);
    }

    #[tokio::test]
    async fn ensure_tables_repairs_drifted_counts_only() {
        let pool = test_pool().await;
        log_exchange(&pool, "s3", "u1", "q", "a", "anthropic", "guardian", true, "typed").await.unwrap();
        sqlx::query("UPDATE conversation_sessions SET message_count = 0 WHERE session_id = 's3'").execute(&pool).await.unwrap();
        ensure_tables(&pool).await.unwrap();
        assert_eq!(count(&pool, "s3").await, 2);
    }

    #[tokio::test]
    async fn rename_is_per_user_and_trimmed() {
        let pool = test_pool().await;
        open_session(&pool, "s4", "u1", "first words", "anthropic", "guardian").await.unwrap();
        assert!(set_session_title(&pool, "s4", "u1", "  Outback maintenance  ").await.unwrap());
        assert_eq!(list_sessions(&pool, "u1", 10, 0).await.unwrap()[0].title.as_deref(), Some("Outback maintenance"));
        // Another user cannot rename it.
        assert!(!set_session_title(&pool, "s4", "u2", "x").await.unwrap());
        // A later exchange never overwrites a name the user chose.
        log_exchange(&pool, "s4", "u1", "later question", "answer", "anthropic", "guardian", true, "typed").await.unwrap();
        assert_eq!(list_sessions(&pool, "u1", 10, 0).await.unwrap()[0].title.as_deref(), Some("Outback maintenance"));
        // Blank clears the custom name; the next exchange names it automatically again.
        assert!(set_session_title(&pool, "s4", "u1", "   ").await.unwrap());
        log_exchange(&pool, "s4", "u1", "fresh title source", "answer", "anthropic", "guardian", true, "typed").await.unwrap();
        assert_eq!(list_sessions(&pool, "u1", 10, 0).await.unwrap()[0].title.as_deref(), Some("fresh title source"));
    }

    /// Matt, 2026-12-09: far down a long thread, looking for a recipe given at its start,
    /// "I'd like to be able to search for chicken". The list says how many messages of each
    /// thread hold the word, so the opened thread can step through them.
    #[tokio::test]
    async fn search_counts_the_messages_that_hold_the_text_and_lists_title_matches_first() {
        let pool = test_pool().await;
        // An older thread named for the word, with the word in none of its messages.
        open_session(&pool, "named", "u1", "first words", "anthropic", "guardian").await.unwrap();
        log_exchange(&pool, "named", "u1", "what should I plant in March", "Peas and lettuce.", "anthropic", "guardian", true, "typed").await.unwrap();
        set_session_title(&pool, "named", "u1", "Lentil soup ideas").await.unwrap();
        // A newer, long thread: the word at its start, in the middle and near its end.
        log_exchange(&pool, "long", "u1", "a recipe for lentil soup please", "Lentil soup: 1 cup of LENTILs, 4 cups of stock.", "anthropic", "guardian", true, "typed").await.unwrap();
        for i in 0..6 {
            // Each line differs: an exact repeat within one second is not stored twice (0011).
            log_exchange(&pool, "long", "u1", &format!("another subject, number {i}"), &format!("An answer about something else, number {i}."), "anthropic", "guardian", true, "typed").await.unwrap();
        }
        log_exchange(&pool, "long", "u1", "what goes with the soup", "Bread, and a salad.", "anthropic", "guardian", true, "typed").await.unwrap();
        log_exchange(&pool, "long", "u1", "and how long do the lentils keep", "Four days in the fridge.", "anthropic", "guardian", true, "typed").await.unwrap();
        // A thread is named after its first message until it is given a name; this one is
        // given one without the word, so only its messages can be what finds it.
        set_session_title(&pool, "long", "u1", "Supper").await.unwrap();
        // A thread that never mentions it, and one of somebody else's that does.
        log_exchange(&pool, "other", "u1", "what is the tallest mountain", "Everest.", "anthropic", "guardian", true, "typed").await.unwrap();
        log_exchange(&pool, "theirs", "u2", "lentil prices", "They vary.", "anthropic", "guardian", true, "typed").await.unwrap();
        // "named" was written to first; make sure of the order by date whatever the clock did.
        sqlx::query("UPDATE conversation_sessions SET last_active = '2026-12-01T10:00:00+00:00' WHERE session_id = 'named'").execute(&pool).await.unwrap();
        sqlx::query("UPDATE conversation_sessions SET last_active = '2026-12-09T10:00:00+00:00' WHERE session_id = 'long'").execute(&pool).await.unwrap();

        let found = search(&pool, "u1", "  Lentil ", None, None).await.unwrap();
        let ids: Vec<&str> = found.iter().map(|s| s.session_id.as_str()).collect();
        assert_eq!(ids, vec!["named", "long"], "the thread named for the text first, then by date; nobody else's, and none without it");
        assert_eq!(found[0].match_count, Some(0), "found by its title alone: no message holds the text");
        assert!(found[0].match_snippet.is_none());
        assert_eq!(found[1].match_count, Some(3), "the question, the reply (in capitals) and the late question; the count is of messages, not of times said");
        assert!(found[1].match_snippet.as_deref().unwrap().contains("how long do the lentils keep"), "the line shown is from the newest message that holds it");
        assert_eq!(found[1].message_count, 18);

        // Outside a text search there is nothing to count.
        assert!(list_sessions(&pool, "u1", 10, 0).await.unwrap().iter().all(|s| s.match_count.is_none()));
        assert!(search(&pool, "u1", "", Some("2026-12-01"), Some("2026-12-31")).await.unwrap().iter().all(|s| s.match_count.is_none()));
    }

    /// The dates of a search are days on this device's clock (2026-12-23): a thread last
    /// written to at 8:30 in the evening in New York is that day's thread, whatever the
    /// day is in world time. On a machine set to world time the two days are the same.
    #[tokio::test]
    async fn search_by_date_goes_by_the_day_on_this_clock() {
        let pool = test_pool().await;
        log_exchange(&pool, "evening", "u1", "what goes with lentil soup", "Bread.", "anthropic", "guardian", true, "typed").await.unwrap();
        sqlx::query("UPDATE conversation_sessions SET last_active = '2026-03-02T01:30:00+00:00' WHERE session_id = 'evening'").execute(&pool).await.unwrap();
        let at = chrono::DateTime::parse_from_rfc3339("2026-03-02T01:30:00+00:00").unwrap().with_timezone(&chrono::Utc);
        let day = crate::conversation_engine::stored_day(at);
        let (on, before, after) = (day.to_string(), (day - chrono::Duration::days(1)).to_string(), (day + chrono::Duration::days(1)).to_string());
        let count = |from: &str, to: &str, text: &str| { let (pool, from, to, text) = (pool.clone(), from.to_string(), to.to_string(), text.to_string()); async move { search(&pool, "u1", &text, Some(&from), Some(&to)).await.unwrap().len() } };
        assert_eq!(count(&on, &on, "").await, 1, "found under its own day");
        assert_eq!(count(&on, &on, "lentil").await, 1, "and with a word as well");
        assert_eq!(count(&after, &after, "").await, 0, "not under the day after");
        assert_eq!(count(&before, &before, "lentil").await, 0, "nor under the day before");
        assert_eq!(count(&before, &after, "").await, 1);
    }

    #[tokio::test]
    async fn search_takes_the_text_as_typed_not_as_a_like_pattern() {
        let pool = test_pool().await;
        log_exchange(&pool, "a", "u1", "is the battery at 100% yet", "Yes, 100% since noon.", "anthropic", "guardian", true, "typed").await.unwrap();
        log_exchange(&pool, "b", "u1", "it says 100 percent", "Then it is full.", "anthropic", "guardian", true, "typed").await.unwrap();
        log_exchange(&pool, "c", "u1", "rename the file to_do.txt", "Done: to_do.txt.", "anthropic", "guardian", true, "typed").await.unwrap();
        log_exchange(&pool, "d", "u1", "what is left to do", "Two things.", "anthropic", "guardian", true, "typed").await.unwrap();
        log_exchange(&pool, "e", "u1", r"the path is C:\temp", r"C:\temp it is.", "anthropic", "guardian", true, "typed").await.unwrap();

        let ids = |v: Vec<ConversationSession>| { let mut i: Vec<String> = v.into_iter().map(|s| s.session_id).collect(); i.sort(); i };
        let percent = search(&pool, "u1", "100%", None, None).await.unwrap();
        assert_eq!(percent.len(), 1, "\"100%\" must not find \"100 percent\"");
        assert_eq!((percent[0].session_id.as_str(), percent[0].match_count), ("a", Some(2)));
        assert_eq!(ids(search(&pool, "u1", "to_do", None, None).await.unwrap()), vec!["c"], "an underscore is an underscore, not any character");
        assert_eq!(ids(search(&pool, "u1", r"C:\temp", None, None).await.unwrap()), vec!["e"], "a backslash is found as typed");
        assert_eq!(like_pattern(r"50%_a\b"), r"%50\%\_a\\b%");
    }
}

#[cfg(test)]
mod title_tests {
    use super::title_from;

    #[test]
    fn a_thread_takes_its_name_from_the_first_sixty_characters() {
        assert_eq!(title_from("Which lunch is the cheapest?"), "Which lunch is the cheapest?");
        assert_eq!(title_from(&"a".repeat(80)).chars().count(), 60);
        // Words with a picture under them: the words lead, as before.
        assert_eq!(title_from("Which is cheapest?\n[Picture: A cafe menu.]"), "Which is cheapest?\n[Picture: A cafe menu.]");
    }

    #[test]
    fn a_picture_sent_by_itself_names_its_thread_without_the_brackets() {
        assert_eq!(title_from("[Picture: A lunch menu from Corner Cafe.]"), "Picture: A lunch menu from Corner Cafe.");
        assert_eq!(title_from("[Picture: sent without words]"), "Picture: sent without words");
        // Other text in brackets is nobody's record and stays as typed.
        assert_eq!(title_from("[draft] call the bank"), "[draft] call the bank");
    }
}
