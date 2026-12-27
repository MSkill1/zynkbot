//! The memory job queue (migration 0023, 2026-10-24).
//!
//! After a reply, the memory work for a message (call 2, the facts; call 3, their links)
//! is a row here, and one worker runs the rows in order when the model is idle. Until
//! today each message spawned its own task; on a phone a message's work takes minutes,
//! the tasks raced each other and the user's next question, and a task gave up after
//! three interruptions, losing the facts. A row is never lost: an interruption leaves it
//! pending, a real failure is retried a few times, and rows survive an app restart.

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Everything the background work needs, as it is stored in the row.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: i64,
    pub session_id: String,
    pub user_id: String,
    pub message: String,
    pub backend: String,
    pub source_type: String,
    pub containment_mode: String,
    pub explicit_remember: bool,
    pub remember_text: Option<String>,
    pub user_name: Option<String>,
    pub recent_turns: Option<String>,
    pub query_entities: Vec<String>,
    pub attempts: i64,
}

/// Real failures are retried this many times; an interruption does not count.
const MAX_ATTEMPTS: i64 = 4;

static WAKE: once_cell::sync::Lazy<tokio::sync::Notify> = once_cell::sync::Lazy::new(tokio::sync::Notify::new);
static RUNNING: AtomicBool = AtomicBool::new(false);

/// The pictures a message came with, held in memory for its job (2026-12-10). Call 2 was
/// handed the typed words alone, so "save my company information" beside a screenshot
/// stored nothing while the reply, which had read the picture, said it was saving it. A
/// row keeps no picture (pictures are this device's alone and never in the database), so
/// they wait here under the thread and the message's words. A job that outlives the app,
/// or one of more than `PICTURES_HELD` waiting at once, runs on the words alone as before.
/// The third part of an entry (2026-12-23): the pictures came alone, in the message after
/// the one whose words they wait under ("Please remember my library card number. I'll send
/// a photo." and then the photo with nothing typed).
static PICTURES: once_cell::sync::Lazy<std::sync::Mutex<Vec<(String, Arc<Vec<crate::llm::ImageAttachment>>, bool)>>> =
    once_cell::sync::Lazy::new(|| std::sync::Mutex::new(Vec::new()));
/// Messages whose pictures wait at one time. A phone's picture is a few hundred kilobytes.
const PICTURES_HELD: usize = 6;

fn picture_key(session_id: &str, message: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{}|{:x}", session_id, Sha256::digest(message.as_bytes()))
}

/// Hold the pictures of a message until its job has run. Call before `enqueue`.
pub fn hold_pictures(session_id: &str, message: &str, images: Vec<crate::llm::ImageAttachment>) {
    hold(session_id, message, images, false)
}

/// Hold pictures that came alone under the words of the request before them (2026-12-23).
/// That request's own facts were listed when it was sent, so its job lists only what the
/// pictures add (`pictures_follow_a_request`).
pub fn hold_pictures_after_request(session_id: &str, request: &str, images: Vec<crate::llm::ImageAttachment>) {
    hold(session_id, request, images, true)
}

fn hold(session_id: &str, message: &str, images: Vec<crate::llm::ImageAttachment>, after_request: bool) {
    if images.is_empty() { return; }
    let key = picture_key(session_id, message);
    let mut held = PICTURES.lock().unwrap_or_else(|e| e.into_inner());
    held.retain(|(k, _, _)| *k != key);
    held.push((key, Arc::new(images), after_request));
    while held.len() > PICTURES_HELD { held.remove(0); }
}

/// Did the pictures held under these words come alone, in the message after them?
pub fn pictures_follow_a_request(session_id: &str, message: &str) -> bool {
    let key = picture_key(session_id, message);
    PICTURES.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(k, _, after)| *k == key && *after)
}

/// The pictures held for a message; empty when there are none. They stay held, so a job
/// that is interrupted or retried finds them again.
pub fn pictures_of(session_id: &str, message: &str) -> Arc<Vec<crate::llm::ImageAttachment>> {
    let key = picture_key(session_id, message);
    let held = PICTURES.lock().unwrap_or_else(|e| e.into_inner());
    held.iter().find(|(k, _, _)| *k == key).map(|(_, v, _)| v.clone()).unwrap_or_default()
}

/// Let go of a message's pictures: its job is done, or has failed for good.
pub fn release_pictures(session_id: &str, message: &str) {
    let key = picture_key(session_id, message);
    PICTURES.lock().unwrap_or_else(|e| e.into_inner()).retain(|(k, _, _)| *k != key);
}

/// Queue the memory work for one message. Returns the row id.
pub async fn enqueue(pool: &SqlitePool, job: &Job) -> Result<i64, sqlx::Error> {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO memory_jobs (session_id, user_id, message, backend, source_type, containment_mode,
            explicit_remember, remember_text, user_name, recent_turns, query_entities)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id")
        .bind(&job.session_id).bind(&job.user_id).bind(&job.message).bind(&job.backend)
        .bind(&job.source_type).bind(&job.containment_mode).bind(job.explicit_remember as i64)
        .bind(&job.remember_text).bind(&job.user_name).bind(&job.recent_turns)
        .bind(serde_json::to_string(&job.query_entities).unwrap_or_else(|_| "[]".into()))
        .fetch_one(pool).await?;
    WAKE.notify_one();
    Ok(id)
}

/// The oldest pending row, marked running. A row left "running" by a crash is picked up
/// again after five minutes.
pub async fn take_next(pool: &SqlitePool) -> Result<Option<Job>, sqlx::Error> {
    let row = sqlx::query_as::<_, (i64, String, String, String, String, String, String, i64, Option<String>, Option<String>, Option<String>, String, i64)>(
        "SELECT id, session_id, user_id, message, backend, source_type, containment_mode, explicit_remember,
                remember_text, user_name, recent_turns, query_entities, attempts
         FROM memory_jobs
         WHERE status = 'pending' OR (status = 'running' AND updated_at < datetime('now', '-5 minutes'))
         ORDER BY id LIMIT 1")
        .fetch_optional(pool).await?;
    let Some(r) = row else { return Ok(None) };
    sqlx::query("UPDATE memory_jobs SET status = 'running', updated_at = datetime('now') WHERE id = ?")
        .bind(r.0).execute(pool).await?;
    Ok(Some(Job {
        id: r.0, session_id: r.1, user_id: r.2, message: r.3, backend: r.4, source_type: r.5,
        containment_mode: r.6, explicit_remember: r.7 != 0, remember_text: r.8, user_name: r.9,
        recent_turns: r.10, query_entities: serde_json::from_str(&r.11).unwrap_or_default(), attempts: r.12,
    }))
}

pub async fn mark(pool: &SqlitePool, id: i64, status: &str, error: Option<&str>, count_attempt: bool) {
    let _ = sqlx::query("UPDATE memory_jobs SET status = ?, error = ?, attempts = attempts + ?, updated_at = datetime('now') WHERE id = ?")
        .bind(status).bind(error).bind(if count_attempt { 1 } else { 0 }).bind(id).execute(pool).await;
}

/// How many rows are waiting or running (the Memory Manager shows this, 2026-10-24).
pub async fn pending_count(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM memory_jobs WHERE status IN ('pending', 'running')")
        .fetch_one(pool).await.unwrap_or(0)
}

/// Wait until no memory job is waiting or running, or until `longest` has gone by. True
/// when the queue is clear. For work on the device's own processor that can wait its turn
/// (thread_names, 2026-12-10): on the Pixel a thread's new title, written by the phone's own
/// model, started in the same moment as a memory job and held the memory back 20 seconds.
pub async fn wait_until_clear(pool: &SqlitePool, longest: std::time::Duration) -> bool {
    let began = std::time::Instant::now();
    loop {
        if pending_count(pool).await == 0 { return true; }
        if began.elapsed() >= longest { return false; }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
}

/// Start the worker if none is running in this process. The sink carries the Memory
/// Manager's progress events and the contradiction card; the first caller's sink is kept.
pub fn ensure_worker(sink: Arc<dyn crate::response_sink::ResponseSink>) {
    if RUNNING.swap(true, Ordering::SeqCst) { return; }
    // Tauri's runtime: the app's setup closure is not inside a tokio context, and in the
    // chat harness this keeps one worker alive across tests.
    tauri::async_runtime::spawn(async move {
        struct Done;
        impl Drop for Done { fn drop(&mut self) { RUNNING.store(false, Ordering::SeqCst); } }
        let _done = Done;
        run_worker(sink).await;
    });
}

/// The judging of old passing marks (passing_again), as the last thing the worker does for
/// a message. Matt, 2026-12-27: "just make sure that that's running in the background and not
/// delaying an answer or a memory being created."
///
/// An answer: the reply to the message was given before its row came to the worker, and a
/// call to a model on the device steps aside for a user's message like every background call
/// (local_models::background_retry). A memory: this message's memories are written before the
/// judging starts; it is not started while another message's row waits; and with a cloud
/// model the call is given up the moment a row arrives, so the same batch goes again after
/// that message. With a model on the device the call in progress is let finish (five
/// memories): given up, it would still hold the model until its next step.
async fn old_marks(pool: &SqlitePool, user: &str, subject: &str, backend: &str) {
    if pending_count(pool).await > 0 { return; }
    let on_device = crate::commands::chat::is_local_backend(backend);
    let result = {
        let judging = crate::passing_again::one_batch(pool, user, subject, backend);
        tokio::pin!(judging);
        loop {
            tokio::select! {
                r = &mut judging => break Some(r),
                _ = tokio::time::sleep(std::time::Duration::from_millis(300)) => {
                    if !on_device && pending_count(pool).await > 0 { break None; }
                }
            }
        }
    };
    match result {
        Some(Err(e)) => println!("[Memory] Old passing marks wait for the next message: {}", crate::conversation_engine::cut_chars(&e, 120)),
        None => println!("[Memory] Old passing marks make way for a new message's memories"),
        Some(Ok(_)) => {}
    }
}

/// The worker loop: one job at a time, oldest first, waking on `enqueue`.
async fn run_worker(sink: Arc<dyn crate::response_sink::ResponseSink>) {
    println!("[Memory jobs] worker started");
    // The app runs its migrations on its own first connection; the worker starts beside it
    // and asked for the table before it existed (Pixel, 17:19). Let the app go first.
    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    loop {
        let pool = match sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            Ok(p) => p,
            Err(e) => { println!("[Memory jobs] no database: {}", e); tokio::time::sleep(std::time::Duration::from_secs(5)).await; continue; }
        };
        let job = take_next(&pool).await;
        match job {
            Ok(Some(job)) => {
                let id = job.id;
                let (of_session, of_message) = (job.session_id.clone(), job.message.clone());
                let (user, name, backend, mode) = (job.user_id.clone(), job.user_name.clone(), job.backend.clone(), job.containment_mode.clone());
                match process(&pool, job, sink.clone()).await {
                    Ok(()) => {
                        mark(&pool, id, "done", None, true).await;
                        release_pictures(&of_session, &of_message);
                        // Old memories that still carry the passing mark: one batch goes to the
                        // model that just wrote this message's memories (Matt, 2026-12-26).
                        // Not in HIPAA mode, whose model is not shown the other memories.
                        if mode != "hipaa" { old_marks(&pool, &user, name.as_deref().unwrap_or("User"), &backend).await; }
                    }
                    Err(e) if e.contains("interrupted") => {
                        // The user is talking to the model; the row waits its turn.
                        println!("[Memory jobs] job {} waits for the model (user message in progress)", id);
                        mark(&pool, id, "pending", None, false).await;
                        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                    }
                    Err(e) => {
                        let attempts: i64 = sqlx::query_scalar("SELECT attempts FROM memory_jobs WHERE id = ?").bind(id).fetch_one(&pool).await.unwrap_or(0);
                        let status = if attempts + 1 >= MAX_ATTEMPTS { "failed" } else { "pending" };
                        println!("[Memory jobs] job {} {}: {}", id, if status == "failed" { "failed for good" } else { "failed, will retry" }, e);
                        mark(&pool, id, status, Some(&e), true).await;
                        if status == "failed" { release_pictures(&of_session, &of_message); }
                        tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                    }
                }
                pool.close().await;
            }
            Ok(None) => {
                pool.close().await;
                // Idle: wait for a new row, or look again in a while in case one was left running.
                let _ = tokio::time::timeout(std::time::Duration::from_secs(120), WAKE.notified()).await;
            }
            Err(e) => {
                println!("[Memory jobs] could not read the queue: {}", e);
                pool.close().await;
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        }
    }
}

/// One job: "Remember:" stores the words as said; otherwise call 2 lists the facts and
/// each one goes through the storage path (call 3 inside it).
async fn process(pool: &SqlitePool, job: Job, sink: Arc<dyn crate::response_sink::ResponseSink>) -> Result<(), String> {
    let _ = pool;
    let bg = crate::commands::chat::MemoryBg {
        bg_message: job.message.clone(),
        bg_user_id: job.user_id.clone(),
        bg_session_id: job.session_id.clone(),
        bg_forced_backend: job.backend.clone(),
        bg_source_type: if job.source_type == "hands_free" { "hands_free" } else { "conversation" },
        bg_containment_mode: job.containment_mode.clone(),
        bg_sink: sink,
        bg_is_explicit_remember: job.explicit_remember,
        bg_user_name: job.user_name.clone(),
        bg_recent_turns: job.recent_turns.clone(),
        query_entities: job.query_entities.clone(),
        bg_correction: crate::memory_prompts::detect_name_correction(&job.message),
        bg_sibling_ids: Vec::new(),
        bg_pictures: pictures_of(&job.session_id, &job.message),
        bg_picture_follows_request: pictures_follow_a_request(&job.session_id, &job.message),
    };
    let mut stored: Vec<i32> = Vec::new();
    if let Some(text) = job.remember_text.clone().filter(|t| !t.trim().is_empty()) {
        let said = crate::commands::chat::run_memory_background(bg.clone(), crate::memory_prompts::ExtractedFact { fact: text, title: None, extras: Default::default() }).await;
        // The words are stored as said. A picture sent with them is read as well
        // (2026-12-10): "Remember: these are my company details" keeps nothing of use alone.
        if bg.bg_pictures.is_empty() || crate::commands::chat::is_local_backend(&job.backend) { return Ok(()); }
        stored.extend(said);
    }
    let mut facts = crate::commands::chat::extract_facts(&bg).await?;
    // A name correction is a fact of its own, whatever call 2 kept (2026-10-25): it is
    // what the classifier compares against the memories that hold the wrong name.
    if let Some((wrong, right)) = &bg.bg_correction {
        if !facts.iter().any(|f| f.fact.contains(right.as_str()) && f.fact.contains(wrong.as_str())) {
            facts.insert(0, crate::memory_prompts::ExtractedFact {
                fact: format!("{} and {} are the same person; the correct name is {}. Earlier memories that say {} mean {}.", wrong, right, right, wrong, right),
                title: Some(format!("Name correction: {} is {}", wrong, right)),
                extras: Default::default(),
            });
        }
    }
    if facts.is_empty() {
        println!("[Memory jobs] job {}: call 2 found nothing to remember", job.id);
        if !stored.is_empty() { return Ok(()); }
        if let Ok(p) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            crate::conversation_history::set_extraction_outcome(&p, &job.session_id, "model_declined").await;
            p.close().await;
        }
        return Ok(());
    }
    for fact in facts {
        let mut this = bg.clone();
        this.bg_sibling_ids = stored.clone();
        if let Some(id) = crate::commands::chat::run_memory_background(this, fact).await { stored.push(id); }
    }
    // Facts from one message are linked "related" to each other, no model call (Matt,
    // 2026-10-24): the flight, the wedding and the cat came from one breath, and three
    // unlinked nodes were a worse record of it than one memory had been.
    if stored.len() > 1 {
        if let Ok(p) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            let mut made = 0;
            for i in 0..stored.len() {
                for j in (i + 1)..stored.len() {
                    if crate::memory::create_memory_link(&p, stored[j], stored[i], "related", 1.0, Some("said in the same message"), "same_message").await.is_ok() { made += 1; }
                }
            }
            println!("[Memory jobs] job {}: {} fact(s) linked to each other ({} link(s))", job.id, stored.len(), made);
            p.close().await;
        }
    }
    Ok(())
}

/// A sink for when there is no window to tell (tests, a headless start).
pub struct NullSink;
impl crate::response_sink::ResponseSink for NullSink {
    fn token(&self, _token: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn pool() -> SqlitePool {
        let p = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&p).await.unwrap();
        p
    }
    fn job(msg: &str) -> Job {
        Job { id: 0, session_id: "s".into(), user_id: "u".into(), message: msg.into(), backend: "custom".into(),
            source_type: "conversation".into(), containment_mode: "sovereign".into(), explicit_remember: false,
            remember_text: None, user_name: Some("Matt".into()), recent_turns: None, query_entities: vec!["Louie".into()], attempts: 0 }
    }

    #[tokio::test]
    async fn rows_come_back_oldest_first_and_only_once() {
        let p = pool().await;
        enqueue(&p, &job("first")).await.unwrap();
        enqueue(&p, &job("second")).await.unwrap();
        let a = take_next(&p).await.unwrap().unwrap();
        assert_eq!(a.message, "first");
        assert_eq!(a.query_entities, vec!["Louie".to_string()]);
        let b = take_next(&p).await.unwrap().unwrap();
        assert_eq!(b.message, "second");
        assert!(take_next(&p).await.unwrap().is_none(), "a running row is not handed out twice");
        assert_eq!(pending_count(&p).await, 2);
        mark(&p, a.id, "done", None, true).await;
        mark(&p, b.id, "pending", None, false).await;
        assert_eq!(pending_count(&p).await, 1);
        let again = take_next(&p).await.unwrap().unwrap();
        assert_eq!(again.id, b.id, "a row put back to pending is picked up again");
    }
    /// The judging of old passing marks is not started while a message's memories wait.
    #[tokio::test]
    async fn old_marks_are_not_judged_while_a_message_s_memories_wait() {
        let p = pool().await;
        let judged = "SELECT COUNT(*) FROM app_settings WHERE key = 'passing_judged_again:u'";
        enqueue(&p, &job("a fact")).await.unwrap();
        old_marks(&p, "u", "Sam", "custom").await;
        assert_eq!(sqlx::query_scalar::<_, i64>(judged).fetch_one(&p).await.unwrap(), 0, "nothing was looked at");
        // With the queue empty the judging runs: nothing is marked here, so it is done at once.
        let running = take_next(&p).await.unwrap().unwrap();
        mark(&p, running.id, "done", None, true).await;
        old_marks(&p, "u", "Sam", "custom").await;
        assert_eq!(sqlx::query_scalar::<_, i64>(judged).fetch_one(&p).await.unwrap(), 1);
    }
    #[tokio::test]
    async fn waiting_for_the_queue_ends_when_the_job_is_done_or_the_time_is_up() {
        let p = pool().await;
        assert!(wait_until_clear(&p, std::time::Duration::from_millis(50)).await, "an empty queue is clear at once");
        enqueue(&p, &job("a fact")).await.unwrap();
        let t = std::time::Instant::now();
        assert!(!wait_until_clear(&p, std::time::Duration::from_millis(400)).await, "a waiting job is not clear");
        assert!(t.elapsed() >= std::time::Duration::from_millis(400));
        // Done a moment later: the wait ends then, well before its limit.
        let running = take_next(&p).await.unwrap().unwrap();
        let (p2, id) = (p.clone(), running.id);
        tokio::spawn(async move { tokio::time::sleep(std::time::Duration::from_millis(200)).await; mark(&p2, id, "done", None, true).await; });
        let t = std::time::Instant::now();
        assert!(wait_until_clear(&p, std::time::Duration::from_secs(20)).await);
        assert!(t.elapsed() < std::time::Duration::from_secs(5));
    }
    /// 2026-12-10: a message's pictures wait for its job, under the thread and the words.
    #[test]
    fn pictures_are_held_for_their_message_until_the_job_ends() {
        let pic = |n: &str| crate::llm::ImageAttachment { base64: n.to_string(), mime_type: "image/png".into() };
        assert!(pictures_of("held-s1", "save this").is_empty());
        hold_pictures("held-s1", "save this", vec![pic("a"), pic("b")]);
        hold_pictures("held-s1", "nothing here", Vec::new());
        assert_eq!(pictures_of("held-s1", "save this").len(), 2);
        assert_eq!(pictures_of("held-s1", "save this").len(), 2, "still there for a retry");
        assert!(pictures_of("held-s2", "save this").is_empty(), "another thread's message has none");
        assert!(pictures_of("held-s1", "save that").is_empty() && pictures_of("held-s1", "nothing here").is_empty());
        hold_pictures("held-s1", "save this", vec![pic("c")]);
        assert_eq!(pictures_of("held-s1", "save this")[0].base64, "c", "sent again: the newer pictures");
        assert!(!pictures_follow_a_request("held-s1", "save this"), "sent with its words");
        release_pictures("held-s1", "save this");
        assert!(pictures_of("held-s1", "save this").is_empty());
        // 2026-12-23: pictures that came alone wait under the request before them, and say so.
        hold_pictures_after_request("held-s4", "remember my card, photo follows", vec![pic("d")]);
        assert_eq!(pictures_of("held-s4", "remember my card, photo follows").len(), 1);
        assert!(pictures_follow_a_request("held-s4", "remember my card, photo follows"));
        release_pictures("held-s4", "remember my card, photo follows");
        assert!(!pictures_follow_a_request("held-s4", "remember my card, photo follows"));
        // No more than PICTURES_HELD messages wait at once; the oldest goes first.
        for n in 0..(PICTURES_HELD + 2) { hold_pictures("held-s3", &format!("m{n}"), vec![pic("x")]); }
        assert!(pictures_of("held-s3", "m0").is_empty() && pictures_of("held-s3", "m1").is_empty());
        assert_eq!(pictures_of("held-s3", &format!("m{}", PICTURES_HELD + 1)).len(), 1);
        for n in 0..(PICTURES_HELD + 2) { release_pictures("held-s3", &format!("m{n}")); }
    }

}
