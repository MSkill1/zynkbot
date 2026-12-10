//! Pictures kept for the five threads last written to (Matt, 2026-12-07: keep the pictures
//! "from the last five threads that were used, so that they're always available when
//! they're needed if you reference them"; his go, 2026-12-09).
//!
//! Until now a picture lived on the page only. A restart, a thread opened again from
//! History, or a thread put back after another device wrote to it had the one-line
//! "[Picture: ...]" record and not the picture. Now the pictures sent with a message are
//! also written to the app's data folder, `thread_pictures/<session id>/`, when the exchange
//! is stored, and handed back when the thread goes onto the page again or is read in the
//! History preview: they show under their message, can be saved to the gallery, and travel
//! with the next messages by the page's rule (utils/picturesToCarry.js), which since the
//! same day also sends them again when a message speaks of a picture.
//!
//! What bounds it: only the five threads last written to keep pictures (`THREADS_KEPT`,
//! counted over the threads the History list shows, with at least one message). A thread
//! that falls out of those five loses its pictures, and so does a deleted thread. The folder
//! is this device's alone: nothing in it is synced, backed up or put in a memory. A
//! conversation in HIPAA mode stores no exchange, so it keeps no picture either.
//!
//! A file's name is `<row id>_<tag>_<n>.<ext>`: the row of the stored message on this
//! device, the first eight hex characters of the SHA-256 of that message's text, and the
//! picture's place in the message. The row id is this device's own, and a restored database
//! can hold another message at the same id, so the tag is checked when the pictures are
//! read: a picture is only ever shown under the message it was sent with.

use crate::llm::ImageAttachment;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};

/// How many threads keep their pictures.
pub const THREADS_KEPT: i64 = 5;
/// One picture, decoded. A phone's picture is scaled to 1568 px before it is sent, a few
/// hundred kilobytes; a file picked on a desktop is sent as it is.
const MAX_BYTES: usize = 12 * 1024 * 1024;
/// Pictures kept for one message.
const MAX_PER_MESSAGE: usize = 10;

/// The pictures of one stored message, as the page wants them.
#[derive(Debug, Serialize)]
pub struct MessagePictures {
    pub message_id: i64,
    pub images: Vec<ImageAttachment>,
}

pub fn root() -> PathBuf {
    crate::db::get_app_data_dir().join("thread_pictures")
}

/// A session id that is safe as a folder name. The app's own ids are UUIDs; anything else
/// handed in from the page is refused, so no path can be built from it.
fn safe(session_id: &str) -> bool {
    !session_id.is_empty() && session_id.len() <= 80
        && session_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The Quick window's history and an Ensemble run are not threads (conversation_history::
/// list_sessions leaves them out), so they keep no pictures.
fn is_thread(session_id: &str) -> bool {
    safe(session_id) && !session_id.starts_with("quick-questions-") && !session_id.starts_with("ensemble-")
}

fn ext_of(mime: &str) -> &'static str {
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "jpg",
    }
}

fn mime_of(ext: &str) -> Option<&'static str> {
    match ext {
        "jpg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

fn tag(content: &str) -> String {
    hex::encode(Sha256::digest(content.as_bytes()))[..8].to_string()
}

/// Write the pictures of one stored message. Returns how many were written. A picture that
/// does not decode, is empty or is over the size limit is left out; the others keep their
/// places.
pub fn write(root: &Path, session_id: &str, row_id: i64, content: &str, images: &[ImageAttachment]) -> usize {
    if !is_thread(session_id) || images.is_empty() { return 0; }
    let dir = root.join(session_id);
    if std::fs::create_dir_all(&dir).is_err() { return 0; }
    let tag = tag(content);
    let mut written = 0;
    for (n, img) in images.iter().take(MAX_PER_MESSAGE).enumerate() {
        let Ok(bytes) = BASE64.decode(img.base64.trim()) else { continue };
        if bytes.is_empty() || bytes.len() > MAX_BYTES { continue; }
        let path = dir.join(format!("{}_{}_{}.{}", row_id, tag, n, ext_of(&img.mime_type)));
        if std::fs::write(&path, &bytes).is_ok() { written += 1; }
    }
    if written == 0 { let _ = std::fs::remove_dir(&dir); }
    written
}

/// The kept pictures of a thread, for the stored messages given as (row id, text), in the
/// order of the rows and, within a message, in the order they were sent.
pub fn read(root: &Path, session_id: &str, rows: &[(i64, String)]) -> Vec<MessagePictures> {
    if !is_thread(session_id) { return Vec::new(); }
    let Ok(entries) = std::fs::read_dir(root.join(session_id)) else { return Vec::new() };
    // (row id, tag, place, extension, path) for every file whose name has that shape.
    let mut files: Vec<(i64, String, usize, String, PathBuf)> = entries.flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        let (stem, ext) = name.rsplit_once('.')?;
        let mut parts = stem.split('_');
        let (id, tag, n) = (parts.next()?.parse::<i64>().ok()?, parts.next()?.to_string(), parts.next()?.parse::<usize>().ok()?);
        if parts.next().is_some() { return None; }
        Some((id, tag, n, ext.to_string(), e.path()))
    }).collect();
    files.sort_by_key(|f| f.2);
    let mut out = Vec::new();
    for (id, content) in rows {
        let want = tag(content);
        let images: Vec<ImageAttachment> = files.iter().filter(|f| f.0 == *id && f.1 == want).filter_map(|f| {
            let mime = mime_of(&f.3)?;
            let bytes = std::fs::read(&f.4).ok()?;
            if bytes.is_empty() || bytes.len() > MAX_BYTES { return None; }
            Some(ImageAttachment { base64: BASE64.encode(bytes), mime_type: mime.to_string() })
        }).collect();
        if !images.is_empty() { out.push(MessagePictures { message_id: *id, images }); }
    }
    out
}

/// Remove the pictures of every thread that is not in `keep`. Returns how many threads lost
/// theirs. Anything in the folder that is not a thread's folder is removed as well.
pub fn prune(root: &Path, keep: &[String]) -> usize {
    let Ok(entries) = std::fs::read_dir(root) else { return 0 };
    let mut removed = 0;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if keep.iter().any(|k| k == &name) { continue; }
        let path = e.path();
        let gone = if path.is_dir() { std::fs::remove_dir_all(&path).is_ok() } else { std::fs::remove_file(&path).is_ok() };
        if gone { removed += 1; }
    }
    removed
}

/// Remove one thread's pictures: it was deleted, here or on another device.
pub fn forget(root: &Path, session_id: &str) -> bool {
    safe(session_id) && std::fs::remove_dir_all(root.join(session_id)).is_ok()
}

/// The threads that keep their pictures: the five last written to, among the threads the
/// History list shows that have a message.
pub async fn newest_threads(pool: &SqlitePool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar::<_, String>(
        "SELECT session_id FROM conversation_sessions
         WHERE message_count > 0
           AND session_id NOT LIKE 'quick-questions-%' AND session_id NOT LIKE 'ensemble-%'
         ORDER BY last_active DESC, id DESC
         LIMIT ?",
    )
    .bind(THREADS_KEPT)
    .fetch_all(pool)
    .await
}

/// Keep only the pictures of the five newest threads. Run at start, after an exchange is
/// stored, after the history is cleared, and before a thread's pictures are read. Does
/// nothing, and asks the database nothing, while no picture is kept at all.
pub async fn tidy(pool: &SqlitePool) {
    tidy_in(&root(), pool).await;
}

pub async fn tidy_in(root: &Path, pool: &SqlitePool) {
    if std::fs::read_dir(root).map_or(true, |mut d| d.next().is_none()) { return; }
    match newest_threads(pool).await {
        Ok(keep) => {
            let n = prune(root, &keep);
            if n > 0 { println!("[Pictures] {} thread{} fell out of the newest {}: pictures removed from this device", n, if n == 1 { "" } else { "s" }, THREADS_KEPT); }
        }
        // Not knowing which threads are newest is no reason to delete anything.
        Err(e) => eprintln!("[Pictures] could not list the newest threads, nothing removed: {}", e),
    }
}

/// The pictures that came with a message just stored: written under its row, and the folder
/// tidied. `content` is the text as it was stored (with its "[Picture: ...]" line).
pub async fn keep(pool: &SqlitePool, session_id: &str, content: &str, images: &[ImageAttachment]) {
    keep_in(&root(), pool, session_id, content, images).await;
}

pub async fn keep_in(root: &Path, pool: &SqlitePool, session_id: &str, content: &str, images: &[ImageAttachment]) {
    if !images.is_empty() && is_thread(session_id) {
        let row: Result<Option<i64>, sqlx::Error> = sqlx::query_scalar(
            "SELECT id FROM conversation_messages WHERE session_id = ? AND role = 'user' AND content = ? ORDER BY id DESC LIMIT 1",
        )
        .bind(session_id).bind(content).fetch_optional(pool).await;
        match row {
            Ok(Some(id)) => {
                let n = write(root, session_id, id, content, images);
                println!("[Pictures] {} of {} kept on this device for the thread", n, images.len());
            }
            Ok(None) => println!("[Pictures] the message was not stored, so its pictures are not kept"),
            Err(e) => eprintln!("[Pictures] could not find the stored message, pictures not kept: {}", e),
        }
    }
    tidy_in(root, pool).await;
}

/// The kept pictures of a thread, for the page.
pub async fn of_thread(pool: &SqlitePool, session_id: &str) -> Result<Vec<MessagePictures>, sqlx::Error> {
    of_thread_in(&root(), pool, session_id).await
}

pub async fn of_thread_in(root: &Path, pool: &SqlitePool, session_id: &str) -> Result<Vec<MessagePictures>, sqlx::Error> {
    if !is_thread(session_id) || !root.join(session_id).is_dir() { return Ok(Vec::new()); }
    // A thread can fall out of the five through messages written on another device, with no
    // exchange stored here to tidy after: so the rule is applied again before anything is shown.
    tidy_in(root, pool).await;
    if !root.join(session_id).is_dir() { return Ok(Vec::new()); }
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, content FROM conversation_messages WHERE session_id = ? AND role = 'user' ORDER BY created_at ASC, id ASC",
    )
    .bind(session_id).fetch_all(pool).await?;
    Ok(read(root, session_id, &rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zynkbot-pictures-{}-{}", name, uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn picture(bytes: &[u8], mime: &str) -> ImageAttachment {
        ImageAttachment { base64: BASE64.encode(bytes), mime_type: mime.to_string() }
    }

    async fn pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        pool
    }

    /// One stored exchange in a thread, last written to at `minute` past the hour.
    async fn exchange(pool: &SqlitePool, session: &str, said: &str, minute: u32) {
        crate::conversation_history::log_exchange(pool, session, "user-1", said, "A reply.", "test", "standard", true, "typed").await.unwrap();
        sqlx::query("UPDATE conversation_sessions SET last_active = ? WHERE session_id = ?")
            .bind(format!("2026-12-09T10:{:02}:00+00:00", minute)).bind(session).execute(pool).await.unwrap();
    }

    #[test]
    fn pictures_come_back_under_the_message_they_were_sent_with_in_order() {
        let root = folder("order");
        let said = "What is this plant?\n[Picture: a fern in a clay pot]";
        assert_eq!(write(&root, "thread-a", 7, said, &[picture(b"first", "image/jpeg"), picture(b"second", "image/png"), picture(b"third", "image/webp")]), 3);
        assert_eq!(write(&root, "thread-a", 9, "And this one?", &[picture(b"later", "image/gif")]), 1);

        let got = read(&root, "thread-a", &[(7, said.to_string()), (8, "No picture here".to_string()), (9, "And this one?".to_string())]);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].message_id, 7);
        let back: Vec<(Vec<u8>, &str)> = got[0].images.iter().map(|i| (BASE64.decode(&i.base64).unwrap(), i.mime_type.as_str())).collect();
        assert_eq!(back, vec![(b"first".to_vec(), "image/jpeg"), (b"second".to_vec(), "image/png"), (b"third".to_vec(), "image/webp")]);
        assert_eq!(got[1].message_id, 9);
        assert_eq!(got[1].images[0].mime_type, "image/gif");

        // Another thread has none of them.
        assert!(read(&root, "thread-b", &[(7, said.to_string())]).is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    /// A restored database can hold another message at the same row id: its text differs, so
    /// the picture is not shown under it.
    #[test]
    fn a_picture_is_never_shown_under_another_message_at_the_same_row() {
        let root = folder("tag");
        write(&root, "thread-a", 7, "What is this plant?", &[picture(b"fern", "image/jpeg")]);
        assert!(read(&root, "thread-a", &[(7, "Remind me to call the bank".to_string())]).is_empty());
        assert_eq!(read(&root, "thread-a", &[(7, "What is this plant?".to_string())]).len(), 1);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_session_id_that_is_not_one_of_ours_makes_no_path() {
        let root = folder("safe");
        for bad in ["", "../outside", "a/b", "a\\b", "thread a", "..", ".", "quick-questions-user-1", "ensemble-123", &"x".repeat(81)] {
            assert_eq!(write(&root, bad, 1, "hello", &[picture(b"x", "image/jpeg")]), 0, "{:?}", bad);
            assert!(read(&root, bad, &[(1, "hello".to_string())]).is_empty(), "{:?}", bad);
        }
        assert!(!forget(&root, "../outside"));
        assert!(std::fs::read_dir(&root).unwrap().next().is_none(), "something was written");
        assert!(!root.parent().unwrap().join("outside").exists());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_picture_that_cannot_be_kept_is_left_out_and_the_others_keep_their_places() {
        let root = folder("bad");
        let too_big = ImageAttachment { base64: BASE64.encode(vec![0u8; MAX_BYTES + 1]), mime_type: "image/jpeg".into() };
        let not_base64 = ImageAttachment { base64: "not base64 at all!".into(), mime_type: "image/jpeg".into() };
        let empty = ImageAttachment { base64: String::new(), mime_type: "image/jpeg".into() };
        assert_eq!(write(&root, "thread-a", 3, "four", &[picture(b"one", "image/jpeg"), too_big, not_base64, empty, picture(b"five", "image/png")]), 2);
        let got = read(&root, "thread-a", &[(3, "four".to_string())]);
        assert_eq!(got[0].images.iter().map(|i| BASE64.decode(&i.base64).unwrap()).collect::<Vec<_>>(), vec![b"one".to_vec(), b"five".to_vec()]);

        // Nothing that could be kept: no empty folder is left behind.
        let bad = ImageAttachment { base64: "!!!".into(), mime_type: "image/jpeg".into() };
        assert_eq!(write(&root, "thread-b", 1, "x", &[bad]), 0);
        assert!(!root.join("thread-b").exists());

        // More than ten in one message: the first ten are kept.
        let many: Vec<ImageAttachment> = (0..12u8).map(|n| picture(&[n + 1], "image/jpeg")).collect();
        assert_eq!(write(&root, "thread-c", 1, "many", &many), MAX_PER_MESSAGE);

        // A file of another shape in the folder is not a picture of any message.
        std::fs::write(root.join("thread-a").join("notes.txt"), b"x").unwrap();
        std::fs::write(root.join("thread-a").join("3_zzzzzzzz_0.exe"), b"x").unwrap();
        assert_eq!(read(&root, "thread-a", &[(3, "four".to_string())])[0].images.len(), 2);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn pruning_keeps_the_listed_threads_only_and_forget_removes_one() {
        let root = folder("prune");
        for t in ["a", "b", "c"] { write(&root, t, 1, "x", &[picture(b"p", "image/jpeg")]); }
        std::fs::write(root.join("stray.txt"), b"x").unwrap();
        assert_eq!(prune(&root, &["a".to_string(), "c".to_string()]), 2);
        assert!(root.join("a").is_dir() && root.join("c").is_dir() && !root.join("b").exists() && !root.join("stray.txt").exists());
        assert!(forget(&root, "a"));
        assert!(!root.join("a").exists() && root.join("c").is_dir());
        assert!(!forget(&root, "a"), "nothing left to forget");
        // A folder that is not there at all is nothing to prune.
        assert_eq!(prune(&root.join("missing"), &[]), 0);
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn the_five_threads_last_written_to_keep_their_pictures() {
        let (root, pool) = (folder("five"), pool().await);
        // Six threads, each with a picture, written to one minute apart.
        for n in 1..=6u32 {
            let (thread, said) = (format!("thread-{n}"), format!("Picture number {n}\n[Picture: a test card]"));
            exchange(&pool, &thread, &said, n).await;
            keep_in(&root, &pool, &thread, &said, &[picture(format!("card {n}").as_bytes(), "image/jpeg")]).await;
        }
        let kept = |t: &str| root.join(t).is_dir();
        assert!(!kept("thread-1"), "the sixth thread did not push the first one out");
        for n in 2..=6 { assert!(kept(&format!("thread-{n}")), "thread-{n} lost its pictures"); }

        // The page gets them back with the stored row's id.
        let got = of_thread_in(&root, &pool, "thread-4").await.unwrap();
        assert_eq!(got.len(), 1);
        let row: i64 = sqlx::query_scalar("SELECT id FROM conversation_messages WHERE session_id = 'thread-4' AND role = 'user'").fetch_one(&pool).await.unwrap();
        assert_eq!(got[0].message_id, row);
        assert_eq!(BASE64.decode(&got[0].images[0].base64).unwrap(), b"card 4");
        assert!(of_thread_in(&root, &pool, "thread-1").await.unwrap().is_empty());

        // A message with no picture in a thread that had fallen out moves that thread up and
        // pushes the oldest of the five out. Its own pictures are gone and do not come back.
        exchange(&pool, "thread-1", "Back again", 7).await;
        keep_in(&root, &pool, "thread-1", "Back again", &[]).await;
        assert!(!kept("thread-2") && !kept("thread-1") && kept("thread-3"));

        // The Quick window's history and an empty thread do not count among the five.
        exchange(&pool, "quick-questions-user-1", "What is 2 + 2?", 8).await;
        crate::conversation_history::open_session(&pool, "thread-empty", "user-1", "", "test", "standard").await.unwrap();
        sqlx::query("UPDATE conversation_sessions SET last_active = '2026-12-09T10:09:00+00:00' WHERE session_id = 'thread-empty'").execute(&pool).await.unwrap();
        tidy_in(&root, &pool).await;
        for n in 3..=6 { assert!(kept(&format!("thread-{n}")), "thread-{n} lost its pictures to a thread that does not count"); }

        // A deleted thread's pictures go with it.
        assert!(forget(&root, "thread-6"));
        assert!(of_thread_in(&root, &pool, "thread-6").await.unwrap().is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn a_thread_pushed_out_from_another_device_shows_no_picture_when_it_is_opened() {
        let (root, pool) = (folder("pushed-out"), pool().await);
        let said = "Look at this\n[Picture: a test card]";
        exchange(&pool, "thread-old", said, 1).await;
        keep_in(&root, &pool, "thread-old", said, &[picture(b"card", "image/jpeg")]).await;
        assert_eq!(of_thread_in(&root, &pool, "thread-old").await.unwrap().len(), 1);
        // Four newer threads arrive from another device, stored with nothing kept here: the
        // old thread is still one of the five.
        for n in 2..=5u32 { exchange(&pool, &format!("thread-{n}"), "Hello", n).await; }
        assert_eq!(of_thread_in(&root, &pool, "thread-old").await.unwrap().len(), 1);
        // A fifth pushes it out. Nothing has tidied, so the file is still there, and reading
        // the thread removes it and shows nothing.
        exchange(&pool, "thread-6", "Hello", 6).await;
        assert!(root.join("thread-old").is_dir());
        assert!(of_thread_in(&root, &pool, "thread-old").await.unwrap().is_empty());
        assert!(!root.join("thread-old").exists(), "the pictures of a thread outside the five were left on the device");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn pictures_of_a_message_that_was_not_stored_are_not_kept() {
        let (root, pool) = (folder("unstored"), pool().await);
        exchange(&pool, "thread-a", "Hello", 1).await;
        keep_in(&root, &pool, "thread-a", "Something that was never stored", &[picture(b"p", "image/jpeg")]).await;
        assert!(!root.join("thread-a").exists());
        // And the Quick window's history keeps none even when its message is stored.
        exchange(&pool, "quick-questions-user-1", "What is this?", 2).await;
        keep_in(&root, &pool, "quick-questions-user-1", "What is this?", &[picture(b"p", "image/jpeg")]).await;
        assert!(std::fs::read_dir(&root).unwrap().next().is_none());
        std::fs::remove_dir_all(&root).ok();
    }
}
