//! ZynkSync two-peer harness (2026-09-17; the rebuild's finish line reached 2026-10-02).
//!
//! Two (or more) real `ZynkSyncService` instances in one process, each with its own
//! SQLite file in a temp dir, its own TLS certificate and identity, listening on a
//! free loopback port. Peers talk over the real router and the real mTLS client —
//! nothing is mocked — so these tests describe what two devices must end up with,
//! not how the code gets there. They were the acceptance tests for the outbox rebuild
//! (docs/TESTING.md, "Sync behaviours the harness must cover"): seven of them failed on
//! the old code and were `#[ignore]`d with their known-issue numbers; all pass now, and
//! every bug the first device pass found got a test here first (b16–b22).
//!
//! Run: `LD_LIBRARY_PATH=$PWD/lib/vosk cargo test --lib sync_harness -- --nocapture`
//!
//! Keys: every peer here shares one process environment, so a key one test applies can be
//! re-seeded by another test's peer later. Each key test therefore owns one key name
//! (b02 OPENAI_API_KEY, b20 XAI_API_KEY, b23 MISTRAL_API_KEY) and holds `hold_env()`.

use crate::zynksync::{SyncIdentity, ZynkSyncService};
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::{Row, SqlitePool};
use std::path::PathBuf;
use std::sync::Arc;

/// One simulated device.
struct Peer {
    name: &'static str,
    svc: Arc<ZynkSyncService>,
    pool: SqlitePool,
    dir: PathBuf,
    port: u16,
}

impl Peer {
    async fn spawn(name: &'static str) -> Peer {
        // Peers write keys to get_app_data_dir()/.env (step 3). Never the developer's real
        // one: point XDG_DATA_HOME at a harness directory for the whole test process
        // unless a test (b02, b20) has already set its own.
        if std::env::var_os("XDG_DATA_HOME").is_none() {
            let shared = std::env::temp_dir().join(format!("zynkbot-harness-xdg-{}", std::process::id()));
            std::fs::create_dir_all(shared.join("zynkbot")).unwrap();
            std::env::set_var("XDG_DATA_HOME", &shared);
        }
        let dir = std::env::temp_dir().join(format!("zynkbot-harness-{}-{}", name, uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let url = format!("sqlite://{}?mode=rwc", dir.join("zynkbot.db").display());
        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .after_connect(|conn, _| Box::pin(async move {
                sqlx::query("PRAGMA foreign_keys=ON").execute(&mut *conn).await?;
                sqlx::query("PRAGMA busy_timeout=15000").execute(&mut *conn).await?;
                Ok(())
            }))
            .connect(&url).await.expect("open peer db");
        sqlx::migrate!("./migrations").run(&pool).await.expect("migrate peer db");

        let (cert_pem, key_pem, cert_der) = crate::tls::load_or_generate_cert(&dir).expect("cert");
        let identity = SyncIdentity {
            user_id: uuid::Uuid::new_v4().to_string(),
            device_id: uuid::Uuid::new_v4().to_string(),
            device_name: name.to_string(),
        };
        let svc = Arc::new(ZynkSyncService::new(identity, Some(0), pool.clone(), Some(3600), cert_pem, key_pem, cert_der));
        let port = svc.clone().start_http_server().await.expect("start server");
        // The listener task needs a moment to be accepting.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        Peer { name, svc, pool, dir, port }
    }

    /// The same device after an app restart: same folder, database, certificate and
    /// identity; a fresh service with nothing in memory. Keep the original alive until
    /// the test ends — dropping it deletes the folder.
    async fn respawn(&self) -> Peer {
        let (cert_pem, key_pem, cert_der) = crate::tls::load_or_generate_cert(&self.dir).expect("cert");
        let svc = Arc::new(ZynkSyncService::new(self.svc.identity(), Some(0), self.pool.clone(), Some(3600), cert_pem, key_pem, cert_der));
        let port = svc.clone().start_http_server().await.expect("start server");
        svc.load_devices().await.expect("reload devices");
        svc.rebuild_http_client().await.expect("rebuild client");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        Peer { name: self.name, svc, pool: self.pool.clone(), dir: self.dir.clone(), port }
    }

    fn user_id(&self) -> String { self.svc.user_id().unwrap() }
    fn device_id(&self) -> String { self.svc.identity().device_id }
    fn addr(&self) -> String { format!("127.0.0.1:{}", self.port) }

    /// What the UI does when the user enters a pairing code: pair, rebuild the pinned
    /// client, then adopt the host's user id (ZynkSyncPanel → set_user_identity).
    async fn pair_with(&self, host: &Peer) {
        let code = host.svc.generate_pairing_code().await.expect("pairing code");
        let peer = self.svc.add_device(&host.addr(), &code).await.expect("add_device");
        self.svc.rebuild_http_client().await.expect("rebuild client");
        assert_eq!(peer.device_id, host.device_id(), "{}: paired with the wrong device", self.name);
        if let Some(uid) = peer.user_id.as_deref() {
            if uid != self.user_id() { self.svc.adopt_user_id(uid).await.expect("adopt user id"); }
        }
        host.svc.load_devices().await.expect("host reloads devices");
    }

    /// One full sync round from this peer's point of view (what the auto-sync timer does).
    async fn sync_with(&self, other: &Peer) -> crate::zynksync::SyncResult {
        self.svc.sync_bidirectional(&other.device_id(), &self.user_id()).await
            .unwrap_or_else(|e| panic!("{} sync with {} failed: {}", self.name, other.name, e))
    }

    async fn add_memory(&self, content: &str) -> i32 {
        crate::memory::insert_memory(
            &self.pool, Some(&content.chars().take(40).collect::<String>()), content, Some("conversation"), None,
            Some(vec![0.1; 384]), None, None, Some(&self.user_id()), "personal", true, false, Some(serde_json::json!([])), None, None, Some(content),
        ).await.expect("insert memory")
    }

    async fn memory_contents(&self) -> Vec<String> {
        sqlx::query("SELECT content FROM memories WHERE user_id = ? ORDER BY content")
            .bind(self.user_id()).fetch_all(&self.pool).await.unwrap()
            .into_iter().map(|r| r.get::<String, _>("content")).collect()
    }

    async fn device_rows(&self) -> Vec<(String, String, i64, i64)> {
        sqlx::query("SELECT device_id, device_name, port, sync_paired FROM zynk_devices ORDER BY device_name")
            .fetch_all(&self.pool).await.unwrap().into_iter()
            .map(|r| (r.get("device_id"), r.get("device_name"), r.get::<i64, _>("port"), r.get::<i64, _>("sync_paired"))).collect()
    }
}

impl Drop for Peer {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); }
}

/// The key tests change what the whole process sees (a key in the environment, the data
/// folder), and every peer of every test here reads both: a peer of another test picked
/// a key up while it was set, handed it to its own peer, and that peer's saving of it put
/// the old value back into the environment under the key test, which then failed about
/// one run in four (b23, 2026-12-10). So a key test runs alone: it holds the gate for
/// writing, every other test of this file holds it for reading.
static GATE: std::sync::RwLock<()> = std::sync::RwLock::new(());
thread_local! { static ALONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
struct Alone(#[allow(dead_code)] std::sync::RwLockWriteGuard<'static, ()>);
fn alone() -> Alone {
    let gate = GATE.write().unwrap_or_else(|e| e.into_inner());
    ALONE.with(|a| a.set(true));
    Alone(gate)
}
impl Drop for Alone { fn drop(&mut self) { ALONE.with(|a| a.set(false)); } }

fn rt_test<F: std::future::Future<Output = ()>>(f: F) {
    let _with_others = if ALONE.with(|a| a.get()) { None } else { Some(GATE.read().unwrap_or_else(|e| e.into_inner())) };
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(f)
}

// ---------------------------------------------------------------------------
// 1. Pair with a code: both sides hold each other's row and certificate; the joining
//    device adopts the host's user id.
// ---------------------------------------------------------------------------
#[test]
fn b01_pairing_gives_both_sides_a_pinned_peer_and_one_user_id() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        let b_original_user = b.user_id();
        b.pair_with(&a).await;

        assert_eq!(b.user_id(), a.user_id(), "the joining device adopts the host's user id");
        assert_ne!(b.user_id(), b_original_user);

        let a_rows = a.device_rows().await;
        let b_rows = b.device_rows().await;
        assert!(a_rows.iter().any(|(id, name, port, paired)| id == &b.device_id() && name == "phone" && *port as u16 == b.port && *paired == 1),
            "host must hold the phone with its real port; rows: {:?}", a_rows);
        assert!(b_rows.iter().any(|(id, name, port, paired)| id == &a.device_id() && name == "desktop" && *port as u16 == a.port && *paired == 1),
            "phone must hold the desktop with its real port; rows: {:?}", b_rows);

        // Each side pinned the other's certificate (the mTLS client is built from these rows).
        for (p, other) in [(&a, &b), (&b, &a)] {
            let cert: Option<Vec<u8>> = sqlx::query_scalar("SELECT tls_cert_der FROM zynk_devices WHERE device_id = ?")
                .bind(other.device_id()).fetch_optional(&p.pool).await.unwrap().flatten();
            assert!(cert.map(|c| !c.is_empty()).unwrap_or(false), "{} has no pinned cert for {}", p.name, other.name);
        }
    });
}

// ---------------------------------------------------------------------------
// 3/4. Memory added on A appears on B; deleted on A disappears on B and stays gone.
// ---------------------------------------------------------------------------
#[test]
fn b03_memory_added_on_one_device_appears_on_the_other() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;

        a.add_memory("My car is a 2019 Outback").await;
        a.sync_with(&b).await;
        assert_eq!(b.memory_contents().await, vec!["My car is a 2019 Outback".to_string()]);

        // and the other direction
        b.add_memory("I have a cat named Pickles").await;
        b.sync_with(&a).await;
        assert_eq!(a.memory_contents().await, vec!["I have a cat named Pickles".to_string(), "My car is a 2019 Outback".to_string()]);
    });
}

#[test]
fn b04_memory_deleted_on_one_device_is_gone_on_the_other_and_stays_gone() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let id = a.add_memory("Temporary fact").await;
        a.sync_with(&b).await;
        assert_eq!(b.memory_contents().await.len(), 1);

        // Delete on A the way the Memory Manager does: propagate (tombstone + peers), then local.
        // As the app does since step 5: tombstone locally, delete; the outbox carries it.
        a.svc.record_tombstones(&[crate::sync_outbox::content_hash("Temporary fact")]).await.unwrap();
        sqlx::query("DELETE FROM memories WHERE id = ?").bind(id).execute(&a.pool).await.unwrap();
        a.sync_with(&b).await;
        assert!(b.memory_contents().await.is_empty(), "phone still has the deleted memory");

        // A later sync from the phone must not resurrect it on the desktop (tombstone).
        b.sync_with(&a).await;
        a.sync_with(&b).await;
        assert!(a.memory_contents().await.is_empty(), "deleted memory came back on the desktop");
        assert!(b.memory_contents().await.is_empty(), "deleted memory came back on the phone");
    });
}

// ---------------------------------------------------------------------------
// 5. Edit on A: B ends with the new text only.   (KI-060: the old version returns)
// ---------------------------------------------------------------------------
#[test]
fn b05_memory_edited_on_one_device_does_not_come_back_old() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let id = a.add_memory("My dentist is Dr Alvarez").await;
        a.sync_with(&b).await;

        sqlx::query("UPDATE memories SET content = ?, updated_at = datetime('now') WHERE id = ?")
            .bind("My dentist is Dr Alvarez on Main Street").bind(id).execute(&a.pool).await.unwrap();

        // Both directions of sync afterwards: the phone must not push the old text back.
        b.sync_with(&a).await;
        a.sync_with(&b).await;
        assert_eq!(a.memory_contents().await, vec!["My dentist is Dr Alvarez on Main Street".to_string()]);
        assert_eq!(b.memory_contents().await, vec!["My dentist is Dr Alvarez on Main Street".to_string()]);
    });
}

// ---------------------------------------------------------------------------
// 8/9. Conversation history: a thread with N messages arrives once; a second sync
//      sends nothing new; deleting the thread on A removes it on B. (KI-028)
// ---------------------------------------------------------------------------
async fn thread_counts(p: &Peer, session: &str) -> (i64, i64) {
    let sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM conversation_sessions WHERE session_id = ?").bind(session).fetch_one(&p.pool).await.unwrap();
    let messages: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM conversation_messages WHERE session_id = ?").bind(session).fetch_one(&p.pool).await.unwrap();
    (sessions, messages)
}

#[test]
fn b08_history_thread_arrives_once_with_all_its_messages() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let uid = a.user_id();
        for i in 0..3 {
            crate::conversation_history::log_exchange(&a.pool, "thread-1", &uid, &format!("question {}", i), &format!("answer {}", i), "anthropic", "guardian", true, "typed").await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(1100)).await; // real exchanges are seconds apart
        }
        a.sync_with(&b).await;
        assert_eq!(thread_counts(&b, "thread-1").await, (1, 6), "phone should have the thread once with 6 messages");
        a.sync_with(&b).await;
        assert_eq!(thread_counts(&b, "thread-1").await, (1, 6), "a second sync must not duplicate anything");
    });
}

#[test]
fn b08b_two_messages_in_the_same_second_both_arrive() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let uid = a.user_id();
        crate::conversation_history::log_exchange(&a.pool, "thread-3", &uid, "first", "one", "anthropic", "guardian", true, "typed").await.unwrap();
        crate::conversation_history::log_exchange(&a.pool, "thread-3", &uid, "second", "two", "anthropic", "guardian", true, "typed").await.unwrap();
        assert_eq!(thread_counts(&a, "thread-3").await, (1, 4));
        a.sync_with(&b).await;
        assert_eq!(thread_counts(&b, "thread-3").await, (1, 4), "phone lost messages that shared a timestamp");
    });
}

// 8c. The "sent up to here" marker for history survives a restart, so the whole
//     history is not pushed again every time the app starts (KI-068), and what is
//     logged after the restart still arrives.
#[test]
fn b08c_history_marker_survives_a_restart() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let uid = a.user_id();
        for i in 0..2 {
            crate::conversation_history::log_exchange(&a.pool, "thread-4", &uid, &format!("q{}", i), &format!("a{}", i), "anthropic", "guardian", true, "typed").await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        }
        a.sync_with(&b).await;
        assert_eq!(thread_counts(&b, "thread-4").await, (1, 4));

        let a2 = a.respawn().await;
        // The per-peer cursor is persisted (sync_outbox_cursor, 0013), so a restart offers
        // the phone nothing it already has. Before the outbox the marker lived in memory
        // and every app start re-sent the whole history (KI-068).
        let cursor = crate::sync_outbox::cursor_for(&a2.pool, &b.device_id()).await.unwrap();
        let pending = crate::sync_outbox::build_batch(&a2.pool, cursor).await.unwrap();
        assert!(pending.is_none(), "after a restart nothing already sent may be offered again, got {:?} entries", pending.map(|p| p.len()));

        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        crate::conversation_history::log_exchange(&a2.pool, "thread-4", &uid, "q2", "a2", "anthropic", "guardian", true, "typed").await.unwrap();
        a2.sync_with(&b).await;
        assert_eq!(thread_counts(&b, "thread-4").await, (1, 6), "an exchange logged after the restart must still arrive");
        drop(a2);
    });
}

// 8d. A history bigger than one push (a desktop's first sync to a new phone) arrives
//     over a few cycles, capped per request, with nothing duplicated (KI-068).
#[test]
fn b08d_a_history_bigger_than_one_push_arrives_over_cycles() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let uid = a.user_id();
        let cap = crate::sync_outbox::OUTBOX_BATCH_ROWS as usize;
        let total = cap + 50;
        // Two threads, one message per second, written the way the app writes them (RFC 3339).
        let t0 = chrono::Utc::now() - chrono::Duration::seconds(total as i64 + 60);
        for s in ["big-1", "big-2"] {
            sqlx::query("INSERT INTO conversation_sessions (session_id, user_id, title, started_at, last_active) VALUES (?, ?, ?, ?, ?)")
                .bind(s).bind(&uid).bind(s).bind(t0).bind(t0 + chrono::Duration::seconds(total as i64))
                .execute(&a.pool).await.unwrap();
        }
        for i in 0..total {
            let session = if i % 2 == 0 { "big-1" } else { "big-2" };
            let role = if i % 4 < 2 { "user" } else { "assistant" };
            sqlx::query("INSERT INTO conversation_messages (session_id, user_id, role, content, created_at) VALUES (?, ?, ?, ?, ?)")
                .bind(session).bind(&uid).bind(role).bind(format!("message {}", i)).bind(t0 + chrono::Duration::seconds(i as i64))
                .execute(&a.pool).await.unwrap();
        }
        let count = |p: &Peer| {
            let pool = p.pool.clone();
            async move { sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM conversation_messages").fetch_one(&pool).await.unwrap() }
        };
        a.sync_with(&b).await;
        let after_one = count(&b).await;
        assert!(after_one as usize <= cap && after_one > 0, "one push is capped at {} messages, got {}", cap, after_one);
        a.sync_with(&b).await;
        assert_eq!(count(&b).await as usize, total, "the whole history arrives over a few cycles");
        a.sync_with(&b).await;
        assert_eq!(count(&b).await as usize, total, "a further cycle adds nothing");
    });
}

#[test]
fn b09_history_thread_deleted_on_one_device_is_gone_on_the_other() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let uid = a.user_id();
        crate::conversation_history::log_exchange(&a.pool, "thread-2", &uid, "q", "a", "anthropic", "guardian", true, "typed").await.unwrap();
        a.sync_with(&b).await;
        assert_eq!(thread_counts(&b, "thread-2").await.0, 1);

        crate::conversation_history::delete_session(&a.pool, "thread-2", &uid).await.unwrap();
        a.sync_with(&b).await;
        assert_eq!(thread_counts(&b, "thread-2").await, (0, 0), "deleted thread still on the phone");
    });
}

// ---------------------------------------------------------------------------
// 10. Renaming a device shows on peers without re-pairing.
// ---------------------------------------------------------------------------
#[test]
fn b10_device_rename_reaches_peers_without_repairing() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;

        b.svc.set_device_name("Pixel");
        b.svc.rebuild_http_client().await.unwrap(); // production does this from set_device_name
        b.sync_with(&a).await;

        let name: String = sqlx::query_scalar("SELECT device_name FROM zynk_devices WHERE device_id = ?")
            .bind(b.device_id()).fetch_one(&a.pool).await.unwrap();
        assert_eq!(name, "Pixel", "desktop still shows the phone's old name");
    });
}

// ---------------------------------------------------------------------------
// 14. Contract: a client that has not pinned the peer's certificate is refused.
// ---------------------------------------------------------------------------
#[test]
fn b14_unpinned_client_cannot_talk_to_a_peer() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(3)).build().unwrap();
        let r = client.get(format!("https://127.0.0.1:{}/api/zynksync/info", a.port)).send().await;
        assert!(r.is_err(), "a client without the pinned certificate must fail the TLS handshake");
    });
}

// ---------------------------------------------------------------------------
// 15. Chat between a user's own two devices: a message sent on the desktop to the
//     phone arrives on the phone, over the sync pairing alone (no ZynkLink).
// ---------------------------------------------------------------------------
#[test]
fn b15_chat_message_reaches_my_other_device_over_a_sync_pairing() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let (a_id, b_id) = (uuid::Uuid::parse_str(&a.device_id()).unwrap(), uuid::Uuid::parse_str(&b.device_id()).unwrap());
        let uid = uuid::Uuid::parse_str(&a.user_id()).unwrap();

        crate::zchat::send_message(&a.pool, a_id, b_id, "note to self: buy oil filter".into(), uid).await.expect("send");
        let delivered = crate::zchat::deliver_to_peer(&a.svc.transport, &b.device_id()).await.expect("deliver");
        assert_eq!(delivered, 1);

        let on_phone = crate::zchat::get_messages(&b.pool, b_id, a_id, None).await.expect("get");
        let texts: Vec<String> = on_phone.messages.iter().map(|m| m.message_text.clone()).collect();
        assert_eq!(texts, vec!["note to self: buy oil filter".to_string()]);
    });
}


// ===========================================================================
// The six behaviours whose numbers were reserved but never written (2026-09-29).
// Each states what two devices must end up with. The ones that fail on today's code
// are #[ignore]d with their known-issue number; they are the outbox rebuild's finish line.
// ===========================================================================

/// A data directory for the two behaviours that touch `.env` (API keys). The receiving
/// side of a key push writes to the app's data directory, which is process-wide, so
/// these hold the chat harness's environment lock and point the app at a temp dir.
struct EnvDir { dir: PathBuf }
impl EnvDir {
    fn new() -> EnvDir {
        let dir = std::env::temp_dir().join(format!("zynkbot-harness-env-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("zynkbot")).unwrap();
        std::env::set_var("XDG_DATA_HOME", &dir);
        EnvDir { dir }
    }
    fn env_file(&self) -> String {
        std::fs::read_to_string(self.dir.join("zynkbot").join(".env")).unwrap_or_default()
    }
}
impl Drop for EnvDir {
    fn drop(&mut self) {
        std::env::remove_var("OPENAI_API_KEY");
        // Point the process back at the shared harness folder before this one goes. A
        // peer of another test that picked the key up while it was set here may still
        // hand it on, and the receiver writes .env under XDG_DATA_HOME: left pointing at
        // a removed folder, that write failed and took the other test with it
        // (2026-12-10, seen once pairing took two requests and the timing moved).
        let shared = std::env::temp_dir().join(format!("zynkbot-harness-xdg-{}", std::process::id()));
        let _ = std::fs::create_dir_all(shared.join("zynkbot"));
        std::env::set_var("XDG_DATA_HOME", &shared);
        // The folder itself stays (a few bytes of made-up keys under the temp folder): a
        // peer of another test may be in the middle of a write that began before the line
        // above, and removing the folder under it failed that test.
    }
}

// ---------------------------------------------------------------------------
// 2. Keys saved on the desktop before a phone pairs must reach that phone once it
//    does (KI-055). Today the push only runs when a key is saved or the button is
//    pressed, so a device that pairs afterwards gets nothing.

// ---------------------------------------------------------------------------
// 6. A contradiction resolved on one device ("keep the new fact") leaves both devices
//    holding only the new fact. Mirrors what resolve_memory_conflict_v2 does on
//    "keep_new": delete the old memory (tombstone, then peers), store the new one.
// ---------------------------------------------------------------------------
#[test]
fn b06_a_contradiction_resolved_on_one_device_leaves_both_with_only_the_new_fact() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let old = a.add_memory("My dog is named Max").await;
        a.sync_with(&b).await;
        assert_eq!(b.memory_contents().await, vec!["My dog is named Max".to_string()]);

        a.svc.record_tombstones(&[crate::sync_outbox::content_hash("My dog is named Max")]).await.unwrap();
        sqlx::query("DELETE FROM memories WHERE id = ?").bind(old).execute(&a.pool).await.unwrap();
        a.add_memory("My dog is named Wendy").await;

        a.sync_with(&b).await;
        b.sync_with(&a).await;
        assert_eq!(a.memory_contents().await, vec!["My dog is named Wendy".to_string()], "desktop");
        assert_eq!(b.memory_contents().await, vec!["My dog is named Wendy".to_string()], "phone");
    });
}

// ---------------------------------------------------------------------------
// 7. A phone that already holds memories, then pairs, keeps them and shares them
//    (KI-011). Today they stay under the phone's old user id and vanish from view.
// ---------------------------------------------------------------------------
#[test]
fn b07_memories_held_before_pairing_are_shared_after_it() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.add_memory("I have a cat named Pickles").await;   // under the phone's own user id
        b.pair_with(&a).await;                                // the phone adopts the desktop's
        a.add_memory("My car is a 2019 Outback").await;

        b.sync_with(&a).await;
        a.sync_with(&b).await;
        let want = vec!["I have a cat named Pickles".to_string(), "My car is a 2019 Outback".to_string()];
        assert_eq!(a.memory_contents().await, want, "desktop is missing the phone's earlier memory");
        assert_eq!(b.memory_contents().await, want, "phone lost its own earlier memory when it paired");
    });
}

// ---------------------------------------------------------------------------
// 12. The newer memory fields travel with a memory: its tags and its "Remembered on
//     request" mark (KI-030: today the sync payload has no room for them).
// ---------------------------------------------------------------------------
#[test]
fn b12_tags_and_the_remembered_on_request_mark_travel_with_a_memory() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let id = a.add_memory("Sourdough needs a 12-hour rise").await;
        sqlx::query("UPDATE memories SET tags = ?, provenance_json = ? WHERE id = ?")
            .bind(r#"["kitchen","bread"]"#).bind(r#"{"requested":true}"#).bind(id)
            .execute(&a.pool).await.unwrap();
        a.sync_with(&b).await;

        let (tags, provenance): (Option<String>, Option<String>) =
            sqlx::query_as("SELECT tags, provenance_json FROM memories WHERE content = ?")
                .bind("Sourdough needs a 12-hour rise").fetch_one(&b.pool).await.expect("memory on phone");
        assert_eq!(tags.as_deref(), Some(r#"["kitchen","bread"]"#), "tags did not travel");
        assert!(provenance.as_deref().map_or(false, |p| p.contains("requested")),
            "the Remember mark did not travel: {:?}", provenance);
    });
}

// ---------------------------------------------------------------------------
// 13. A phone that was switched off while the desktop changed things catches up when
//     it returns: it gains what was added and loses what was deleted, and the deleted
//     memory does not come back to the desktop from the phone's stale copy.
// ---------------------------------------------------------------------------
#[test]
fn b13_a_device_that_was_offline_catches_up_when_it_returns() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let stale = a.add_memory("Old phone number 555-0100").await;
        a.sync_with(&b).await;
        assert_eq!(b.memory_contents().await.len(), 1);

        // The phone goes away: the desktop's record of it points at a port nothing listens on.
        sqlx::query("UPDATE zynk_devices SET port = 1 WHERE device_id = ?").bind(b.device_id()).execute(&a.pool).await.unwrap();
        a.svc.load_devices().await.unwrap();
        a.add_memory("New phone number 555-0199").await;
        a.svc.record_tombstones(&[crate::sync_outbox::content_hash("Old phone number 555-0100")]).await.unwrap();
        sqlx::query("DELETE FROM memories WHERE id = ?").bind(stale).execute(&a.pool).await.unwrap();

        // The phone comes back.
        sqlx::query("UPDATE zynk_devices SET port = ? WHERE device_id = ?").bind(b.port as i64).bind(b.device_id()).execute(&a.pool).await.unwrap();
        a.svc.load_devices().await.unwrap();
        b.sync_with(&a).await;
        a.sync_with(&b).await;
        assert_eq!(a.memory_contents().await, vec!["New phone number 555-0199".to_string()], "desktop: the deleted memory came back from the phone");
        assert_eq!(b.memory_contents().await, vec!["New phone number 555-0199".to_string()], "phone: did not catch up");
    });
}

// ---------------------------------------------------------------------------
// 16. Copies of one memory that predate the outbox hold different names on different
//     devices (the 0013 backfill is random and runs on each device alone). Syncing must
//     recognise them as one memory by their text and leave each device with one copy
//     under one shared name — and that stays on for good: identical text is the same
//     memory (Matt, 2026-10-01).
// ---------------------------------------------------------------------------
#[test]
fn b16_pre_outbox_copies_of_one_memory_converge_instead_of_doubling() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        // The same memory already on both, named differently, as after the upgrade.
        // Written under sync_suppress so neither device queues it: it is history, not a change.
        for p in [&a, &b] {
            sqlx::query("INSERT INTO sync_suppress (flag) VALUES (1)").execute(&p.pool).await.unwrap();
            p.add_memory("The attic key is on the hook by the door").await;
            sqlx::query("DELETE FROM sync_suppress").execute(&p.pool).await.unwrap();
        }
        let name_on = |p: &Peer| {
            let pool = p.pool.clone();
            async move {
                sqlx::query_scalar::<_, String>("SELECT sync_id FROM memories WHERE content = ?")
                    .bind("The attic key is on the hook by the door").fetch_one(&pool).await.unwrap()
            }
        };
        assert_ne!(name_on(&a).await, name_on(&b).await, "the setup needs two different names");

        // The desktop edits it: that queues one update, which carries the desktop's name.
        sqlx::query("UPDATE memories SET content = content, updated_at = datetime('now') WHERE content = ?")
            .bind("The attic key is on the hook by the door").execute(&a.pool).await.unwrap();
        a.sync_with(&b).await;
        b.sync_with(&a).await;

        assert_eq!(a.memory_contents().await, vec!["The attic key is on the hook by the door".to_string()], "desktop doubled it");
        assert_eq!(b.memory_contents().await, vec!["The attic key is on the hook by the door".to_string()], "phone doubled it");
        assert_eq!(name_on(&a).await, name_on(&b).await, "the phone must adopt the desktop's name");
    });
}

// ---------------------------------------------------------------------------
// 17. Messages that predate the outbox hold different random names on each device.
//     When one side's copy arrives, the other must recognise it by the 0011 key
//     (thread, speaker, second, text) even though its own copy already has a name —
//     found on the OnePlus→Pixel echo, 2026-10-01: a 500 from the unique index.
// ---------------------------------------------------------------------------
#[test]
fn b17_pre_outbox_copies_of_a_message_converge_instead_of_failing() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let uid = a.user_id();
        let when = chrono::Utc::now() - chrono::Duration::minutes(5);
        for p in [&a, &b] {
            sqlx::query("INSERT INTO sync_suppress (flag) VALUES (1)").execute(&p.pool).await.unwrap();
            sqlx::query("INSERT INTO conversation_sessions (session_id, user_id, title, started_at, last_active) VALUES ('old-thread', ?, 'Old', ?, ?)")
                .bind(&uid).bind(when).bind(when).execute(&p.pool).await.unwrap();
            sqlx::query("INSERT INTO conversation_messages (session_id, user_id, role, content, created_at) VALUES ('old-thread', ?, 'user', 'Did we lock the shed?', ?)")
                .bind(&uid).bind(when).execute(&p.pool).await.unwrap();
            sqlx::query("DELETE FROM sync_suppress").execute(&p.pool).await.unwrap();
        }
        // The desktop touches its copy, which queues an update carrying the desktop's name.
        sqlx::query("UPDATE conversation_messages SET content = content WHERE session_id = 'old-thread'").execute(&a.pool).await.unwrap();
        a.sync_with(&b).await;
        assert_eq!(thread_counts(&b, "old-thread").await, (1, 1), "the phone must still hold exactly one copy");
        let (na, nb): (String, String) = (
            sqlx::query_scalar("SELECT sync_id FROM conversation_messages WHERE session_id = 'old-thread'").fetch_one(&a.pool).await.unwrap(),
            sqlx::query_scalar("SELECT sync_id FROM conversation_messages WHERE session_id = 'old-thread'").fetch_one(&b.pool).await.unwrap());
        assert_eq!(na, nb, "the phone must adopt the desktop's name for the message");
    });
}

// ---------------------------------------------------------------------------
// 18. Rows that predate the outbox are not in any queue, so a device this one has never
//     drained to must get the live tables on first contact, or they never move (the
//     desktop's 12 extra memories on the first device pass, 2026-10-01).
// ---------------------------------------------------------------------------
#[test]
fn b18_first_contact_sends_what_predates_the_outbox() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        // Pre-outbox rows: written without queuing, after pairing so no pairing push carried them.
        sqlx::query("INSERT INTO sync_suppress (flag) VALUES (1)").execute(&a.pool).await.unwrap();
        a.add_memory("The spare key is with the neighbour").await;
        a.add_memory("Bins go out on Tuesday").await;
        sqlx::query("DELETE FROM sync_suppress").execute(&a.pool).await.unwrap();
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM sync_outbox").fetch_one(&a.pool).await.unwrap(), 0);

        a.sync_with(&b).await;
        assert_eq!(b.memory_contents().await, vec!["Bins go out on Tuesday".to_string(), "The spare key is with the neighbour".to_string()]);
        // Second contact is a normal drain: nothing is sent again.
        let r = a.sync_with(&b).await;
        assert_eq!(r.memories_sent, 0, "a second sync must not re-send the live tables");
    });
}


// ---------------------------------------------------------------------------
// 20. The same key on two devices with different values: the newest wins on both
//     (Matt, 2026-10-01), whichever direction syncs first.
// ---------------------------------------------------------------------------
#[test]
fn b20_the_newest_value_of_a_key_wins_on_both_devices() {
    let _env = crate::chat_harness_tests::hold_env();
    let _alone = alone();
    let data = EnvDir::new();
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let older = chrono::Utc::now() - chrono::Duration::hours(2);
        let newer = chrono::Utc::now() - chrono::Duration::minutes(5);
        sqlx::query("INSERT INTO sync_secrets (name, value, updated_at) VALUES ('XAI_API_KEY', 'xai-old-desktop', ?)")
            .bind(older).execute(&a.pool).await.unwrap();
        sqlx::query("INSERT INTO sync_secrets (name, value, updated_at) VALUES ('XAI_API_KEY', 'xai-new-phone', ?)")
            .bind(newer).execute(&b.pool).await.unwrap();

        // The desktop syncs first: its older value must not overwrite the phone's.
        a.sync_with(&b).await;
        for (p, who) in [(&a, "desktop"), (&b, "phone")] {
            let v: String = sqlx::query_scalar("SELECT value FROM sync_secrets WHERE name = 'XAI_API_KEY'").fetch_one(&p.pool).await.unwrap();
            assert_eq!(v, "xai-new-phone", "{} must end with the newest value", who);
        }
        assert!(data.env_file().contains("XAI_API_KEY=xai-new-phone"), ".env holds: {:?}", data.env_file());
        std::env::remove_var("XAI_API_KEY");
    });
}

// ---------------------------------------------------------------------------
// 21. A sync message is addressed to a device id, and a device that is not that device
//     refuses it — however it was reached (KI-053: an address is where a device was
//     last seen, not who it is).
// ---------------------------------------------------------------------------
#[test]
fn b21_a_message_addressed_to_another_device_is_refused() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let client = a.svc.get_http_client().await;
        let url = format!("https://127.0.0.1:{}/api/zynksync/outbox/pull", b.port);
        let wrong = client.post(&url).header("x-target-device-id", a.device_id()).json(&serde_json::json!({})).send().await.expect("request");
        assert_eq!(wrong.status().as_u16(), 421, "the phone must refuse a message addressed to the desktop");
        let right = client.post(&url).header("x-target-device-id", b.device_id()).json(&serde_json::json!({})).send().await.expect("request");
        assert!(right.status().is_success(), "a message addressed to the phone is served: {}", right.status());
    });
}

// ---------------------------------------------------------------------------
// 22. A relationship between two memories made on the desktop is on the phone, between
//     the same two memories; deleting one of the memories removes the link everywhere.
//     The old receive path carried links inside each memory; since 0016 they are rows of
//     their own, named by the two memories' sync_ids.
// ---------------------------------------------------------------------------
#[test]
fn b22_a_memory_link_travels_and_dies_with_its_memory() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let dog = a.add_memory("Max is my dog").await;
        let park = a.add_memory("Max likes the park").await;
        crate::memory::create_memory_link(&a.pool, dog, park, "related", 0.9, Some("same dog"), "test").await.expect("link");
        a.sync_with(&b).await;

        let on_phone: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT s.content, t.content, l.relation_type FROM memory_links l
             JOIN memories s ON s.id = l.source_memory_id JOIN memories t ON t.id = l.target_memory_id")
            .fetch_all(&b.pool).await.unwrap();
        assert_eq!(on_phone, vec![("Max is my dog".to_string(), "Max likes the park".to_string(), "related".to_string())], "the link did not arrive between the right memories");

        a.svc.record_tombstones(&[crate::sync_outbox::content_hash("Max likes the park")]).await.unwrap();
        sqlx::query("DELETE FROM memories WHERE id = ?").bind(park).execute(&a.pool).await.unwrap();
        a.sync_with(&b).await;
        let links_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memory_links").fetch_one(&b.pool).await.unwrap();
        assert_eq!(links_left, 0, "the link outlived its memory on the phone");
        assert_eq!(b.memory_contents().await, vec!["Max is my dog".to_string()]);
    });
}

// ---------------------------------------------------------------------------
// 23. A phone whose clock runs ahead recorded a key; the desktop then saves a new value
//     while its own clock still reads earlier. The desktop's save must win everywhere:
//     it followed the phone's, whatever the clocks say (KI-081).
// ---------------------------------------------------------------------------
#[test]
fn b23_a_later_save_wins_even_when_the_other_clock_runs_ahead() {
    let _env = crate::chat_harness_tests::hold_env();
    let _alone = alone();
    let data = EnvDir::new();
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        // The phone's clock is ten minutes ahead: its record carries a future time.
        let ahead = chrono::Utc::now() + chrono::Duration::minutes(10);
        sqlx::query("INSERT INTO sync_secrets (name, value, updated_at, revision) VALUES ('MISTRAL_API_KEY', 'mistral-from-phone', ?, 1)")
            .bind(ahead).execute(&b.pool).await.unwrap();
        b.sync_with(&a).await;
        let on_desktop: String = sqlx::query_scalar("SELECT value FROM sync_secrets WHERE name = 'MISTRAL_API_KEY'").fetch_one(&a.pool).await.unwrap();
        assert_eq!(on_desktop, "mistral-from-phone");

        // The desktop saves a new value "now" — earlier than the phone's time by the wall
        // clock. As Settings does: the environment first, then the record (the drain
        // re-records any key whose environment value differs from its row).
        crate::commands::models::apply_env_key("MISTRAL_API_KEY", "mistral-saved-on-desktop").unwrap();
        crate::sync_outbox::record_secret(&a.pool, "MISTRAL_API_KEY", "mistral-saved-on-desktop").await.unwrap();
        a.sync_with(&b).await;
        b.sync_with(&a).await;
        for (p, who) in [(&a, "desktop"), (&b, "phone")] {
            let v: String = sqlx::query_scalar("SELECT value FROM sync_secrets WHERE name = 'MISTRAL_API_KEY'").fetch_one(&p.pool).await.unwrap();
            assert_eq!(v, "mistral-saved-on-desktop", "{}: the later save lost to a clock that runs ahead", who);
        }
        std::env::remove_var("MISTRAL_API_KEY");
        let _ = data;
    });
}

#[test]
fn b24_a_change_reaches_the_peer_within_seconds_not_on_the_next_tick() {
    rt_test(async {
        // The harness interval is an hour: anything that arrives here arrives
        // because the loop woke on the change, not on the timer.
        let a = Peer::spawn("a-kick").await;
        let b = Peer::spawn("b-kick").await;
        b.pair_with(&a).await;
        let a_loop = tokio::spawn(a.svc.clone().start_auto_sync());
        let b_loop = tokio::spawn(b.svc.clone().start_auto_sync());
        // The first tick is immediate; let it pass before making the change.
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        a.add_memory("the kicked memory").await;
        let started = std::time::Instant::now();
        let mut arrived = false;
        while started.elapsed() < std::time::Duration::from_secs(15) {
            if b.memory_contents().await.iter().any(|c| c == "the kicked memory") { arrived = true; break; }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        a.svc.stop_auto_sync().await;
        b.svc.stop_auto_sync().await;
        a_loop.abort(); b_loop.abort();
        assert!(arrived, "memory did not reach b within 15 s (timer is 3600 s)");
        assert!(started.elapsed() < std::time::Duration::from_secs(12), "took {:?}", started.elapsed());
    });
}

// ---------------------------------------------------------------------------
// 25. A row written while a first contact is still slicing the live tables must
//     still arrive. The slices walk sessions first, so a thread started after the
//     first slice is behind the offset and only the queue can carry it — and the
//     queue only does if the cursor set at the end points to where the queue stood
//     when the send began. Two laptop messages fell in this hole on 2026-10-06.
// ---------------------------------------------------------------------------
#[test]
fn b25_a_thread_started_during_a_first_contact_still_arrives() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let cap = crate::sync_outbox::OUTBOX_BATCH_ROWS as usize;
        // Pre-outbox memories: more than one slice, so the first contact spans two syncs.
        sqlx::query("INSERT INTO sync_suppress (flag) VALUES (1)").execute(&a.pool).await.unwrap();
        for i in 0..(cap + 20) { a.add_memory(&format!("old memory {}", i)).await; }
        sqlx::query("DELETE FROM sync_suppress").execute(&a.pool).await.unwrap();

        a.sync_with(&b).await; // slice 1: all sessions (none) + the first `cap` memories
        // Written during the send: a thread (sessions were already passed) and a memory.
        let uid = a.user_id();
        crate::conversation_history::log_exchange(&a.pool, "thread-25", &uid, "written mid-send", "noted", "anthropic", "guardian", true, "typed").await.unwrap();
        a.add_memory("memory written mid-send").await;
        a.sync_with(&b).await; // slice 2: the rest of the live tables; the full send ends here
        a.sync_with(&b).await; // the queue takes over: must carry what was written during the send

        let (sessions, messages) = thread_counts(&b, "thread-25").await;
        assert_eq!((sessions, messages), (1, 2), "the thread started during the first contact never arrived");
        let contents = b.memory_contents().await;
        assert!(contents.iter().any(|c| c == "memory written mid-send"), "the memory written during the first contact never arrived");
        assert_eq!(contents.iter().filter(|c| c.starts_with("old memory")).count(), cap + 20);
    });
}

// ---------------------------------------------------------------------------
// 26. A thread deleted on one device while another still has it open stays deleted:
//     a reply saved into it is refused, the thread is not recreated, and a stale copy
//     from a peer is ignored (Matt, D13, 2026-10-06).
// ---------------------------------------------------------------------------
#[test]
fn b26_a_deleted_thread_cannot_be_revived_by_a_late_reply_or_a_stale_copy() {
    rt_test(async {
        let a = Peer::spawn("laptop").await;
        let b = Peer::spawn("pixel").await;
        b.pair_with(&a).await;
        let uid = a.user_id();
        crate::conversation_history::log_exchange(&a.pool, "thread-26", &uid, "plan a trip", "sure", "anthropic", "guardian", true, "typed").await.unwrap();
        a.sync_with(&b).await;
        assert_eq!(thread_counts(&b, "thread-26").await, (1, 2));

        // b deletes the thread; a learns of it on the next sync.
        assert!(crate::conversation_history::delete_session(&b.pool, "thread-26", &b.user_id()).await.unwrap());
        assert_eq!(thread_counts(&b, "thread-26").await, (0, 0), "messages go with the thread");
        b.sync_with(&a).await;
        assert_eq!(thread_counts(&a, "thread-26").await, (0, 0), "the deletion reached a");

        // a still had it on screen and saves a reply into it: refused, nothing recreated.
        let late = crate::conversation_history::log_exchange(&a.pool, "thread-26", &uid, "one more thing", "noted", "anthropic", "guardian", true, "typed").await;
        assert!(late.is_err(), "saving into a deleted thread must be refused");
        assert_eq!(thread_counts(&a, "thread-26").await, (0, 0));
        a.sync_with(&b).await;
        assert_eq!(thread_counts(&b, "thread-26").await, (0, 0), "nothing came back to b");

        // A stale copy arriving from a peer that never heard of the deletion is ignored.
        let c = Peer::spawn("oneplus").await;
        c.pair_with(&a).await;
        crate::conversation_history::log_exchange(&c.pool, "thread-26", &c.user_id(), "plan a trip", "sure", "anthropic", "guardian", true, "typed").await.unwrap();
        c.sync_with(&a).await;
        assert_eq!(thread_counts(&a, "thread-26").await, (0, 0), "a stale copy must not revive a deleted thread");
    });
}

// ---------------------------------------------------------------------------
// 27. A first contact runs slice after slice within one cycle, not one slice per
//     tick (3,700 rows took 26 minutes on 2026-10-06). The harness timer is an hour.
// ---------------------------------------------------------------------------
#[test]
fn b27_a_first_contact_finishes_within_one_cycle() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let cap = crate::sync_outbox::OUTBOX_BATCH_ROWS as usize;
        sqlx::query("INSERT INTO sync_suppress (flag) VALUES (1)").execute(&a.pool).await.unwrap();
        for i in 0..(2 * cap + 10) { a.add_memory(&format!("old memory {}", i)).await; }
        sqlx::query("DELETE FROM sync_suppress").execute(&a.pool).await.unwrap();

        let a_loop = tokio::spawn(a.svc.clone().start_auto_sync());
        let started = std::time::Instant::now();
        let mut done = false;
        while started.elapsed() < std::time::Duration::from_secs(20) {
            if b.memory_contents().await.iter().filter(|c| c.starts_with("old memory")).count() == 2 * cap + 10 { done = true; break; }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        a.svc.stop_auto_sync().await;
        a_loop.abort();
        assert!(done, "three slices did not all arrive within 20 s; b has {}", b.memory_contents().await.len());
    });
}

// ---------------------------------------------------------------------------
// 28. A peer whose address we have wrong (it moved) and whom we therefore failed to
//     reach must still get everything when *it* calls *us*: the pull it makes clears
//     our "silent peer" mark and corrects its address. Without this the Pixel, whose
//     address changed on nearly every Wi-Fi reconnect, called in every minute and
//     received nothing for hours (2026-10-07, G27).
// ---------------------------------------------------------------------------
#[test]
fn b28_a_peer_we_cannot_reach_still_receives_when_it_pulls_from_us() {
    rt_test(async {
        let a = Peer::spawn("oneplus").await;
        let b = Peer::spawn("pixel").await;
        b.pair_with(&a).await;
        a.sync_with(&b).await; // first contact done, both quiet

        a.add_memory("the ferry runs hourly in summer").await;
        // b "moved": a's record of b points at a dead port, and a just failed to reach it.
        {
            let mut peers = a.svc.transport.peers.write().await;
            let p = peers.get_mut(&b.device_id()).expect("a knows b");
            p.port = 1; p.url = format!("https://127.0.0.1:{}", 1);
        }
        // The stale address is on disk too, as it would be on a phone; b's own request
        // carries its real port in x-device-port and corrects both.
        sqlx::query("UPDATE zynk_devices SET port = 1 WHERE device_id = ?").bind(b.device_id()).execute(&a.pool).await.unwrap();
        a.svc.transport.last_conn_error_logged.write().await.insert(b.device_id(), chrono::Utc::now());
        let pushed = a.svc.drain_outbox_to(&b.device_id(), &a.user_id()).await.expect("drain returns");
        assert!(pushed.skipped, "a treats b as silent after the failed connect");

        // b calls a: its push is empty, its pull must carry the ferry memory back.
        b.sync_with(&a).await;
        assert!(b.memory_contents().await.iter().any(|c| c == "the ferry runs hourly in summer"),
            "b pulled from a and still did not get the memory");
        let port_now = a.svc.transport.peers.read().await.get(&b.device_id()).map(|p| p.port).unwrap_or(0);
        assert_eq!(port_now, b.port, "a learned b's real address from b's own request");
        assert!(a.svc.transport.last_conn_error_logged.read().await.get(&b.device_id()).is_none(), "the silent mark is gone");
    });
}

// ---------------------------------------------------------------------------
// 29. A deletion also removes a copy of the same text that carries another name.
//     (J39, 2026-10-08: copies that predate 0013 were named independently on each
//     device, and the desktop's delete missed the OnePlus's copy of "orange".)
// ---------------------------------------------------------------------------
#[test]
fn b29_a_deletion_removes_a_copy_named_differently_on_the_other_device() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        a.sync_with(&b).await; // first contact over, cursors in place
        // The same memory on both, named differently, written as history (no queue).
        for p in [&a, &b] {
            sqlx::query("INSERT INTO sync_suppress (flag) VALUES (1)").execute(&p.pool).await.unwrap();
            p.add_memory("My favourite colour is orange").await;
            sqlx::query("DELETE FROM sync_suppress").execute(&p.pool).await.unwrap();
        }
        let names: Vec<String> = {
            let mut v = Vec::new();
            for p in [&a, &b] {
                v.push(sqlx::query_scalar::<_, String>("SELECT sync_id FROM memories WHERE content = ?")
                    .bind("My favourite colour is orange").fetch_one(&p.pool).await.unwrap());
            }
            v
        };
        assert_ne!(names[0], names[1], "the setup needs two different names");

        // Deleted on the desktop as the app does: tombstone, then delete (the trigger queues it).
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await; // the deletion is later than the phone's copy
        a.svc.record_tombstones(&[crate::sync_outbox::content_hash("My favourite colour is orange")]).await.unwrap();
        sqlx::query("DELETE FROM memories WHERE content = ?").bind("My favourite colour is orange").execute(&a.pool).await.unwrap();
        a.sync_with(&b).await;
        assert!(b.memory_contents().await.is_empty(), "the phone's differently-named copy survived the deletion");
        b.sync_with(&a).await;
        assert!(a.memory_contents().await.is_empty(), "the deleted memory came back to the desktop");
    });
}

// ---------------------------------------------------------------------------
// 30. A first contact carries the deletions too, so a device that already holds an
//     old copy of a deleted memory loses it instead of pushing it back. A copy
//     changed after the deletion is kept. (J39: a re-paired laptop had 121 tombstones
//     to the desktop's 131 and revived two memories.)
// ---------------------------------------------------------------------------
#[test]
fn b30_first_contact_sends_the_deletions_and_an_old_copy_goes() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("laptop").await;
        // The laptop holds two memories from before, as history (no queue).
        sqlx::query("INSERT INTO sync_suppress (flag) VALUES (1)").execute(&b.pool).await.unwrap();
        b.add_memory("Elite Clash of Clans player").await;
        b.add_memory("The spare key is with the neighbour").await;
        sqlx::query("DELETE FROM sync_suppress").execute(&b.pool).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        // The desktop deleted both some time ago (it never held the rows now).
        a.svc.record_tombstones(&[
            crate::sync_outbox::content_hash("Elite Clash of Clans player"),
            crate::sync_outbox::content_hash("The spare key is with the neighbour"),
        ]).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        // The laptop edits the second one after that: an edit after the deletion survives it.
        sqlx::query("UPDATE memories SET content = content, updated_at = datetime('now') WHERE content = ?")
            .bind("The spare key is with the neighbour").execute(&b.pool).await.unwrap();

        b.pair_with(&a).await;
        a.sync_with(&b).await; // first contact: live rows and tombstones
        assert_eq!(b.memory_contents().await, vec!["The spare key is with the neighbour".to_string()],
            "the old copy of a deleted memory must go, the edited one must stay");
        b.sync_with(&a).await;
        assert_eq!(a.memory_contents().await, vec!["The spare key is with the neighbour".to_string()],
            "the laptop must not revive the deleted memory on the desktop");
        // And the laptop now knows of the deletion itself.
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deleted_memory_hashes WHERE content_hash = ?")
            .bind(crate::sync_outbox::content_hash("Elite Clash of Clans player")).fetch_one(&b.pool).await.unwrap();
        assert_eq!(n, 1, "the tombstone did not arrive with the first contact");
    });
}

// ---------------------------------------------------------------------------
// 31. The deletions a device already held before 0020 go out once more, by hash alone
//     (the row is gone, so there is no text to send), and remove the stray copies.
// ---------------------------------------------------------------------------
#[test]
fn b31_existing_deletions_are_resent_by_hash_and_remove_stray_copies() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        a.sync_with(&b).await;
        sqlx::query("INSERT INTO sync_suppress (flag) VALUES (1)").execute(&b.pool).await.unwrap();
        b.add_memory("I'm going to Bald now").await;
        sqlx::query("DELETE FROM sync_suppress").execute(&b.pool).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        // What migration 0020 does on the desktop for a tombstone it already holds.
        let hash = crate::sync_outbox::content_hash("I'm going to Bald now");
        sqlx::query("INSERT INTO deleted_memory_hashes (content_hash) VALUES (?)").bind(&hash).execute(&a.pool).await.unwrap();
        sqlx::query("INSERT INTO sync_outbox (table_name, row_sync_id, op, payload, deleted_at)
                     SELECT 'memories', 'hash:' || content_hash, 'delete', NULL, deleted_at FROM deleted_memory_hashes")
            .execute(&a.pool).await.unwrap();

        a.sync_with(&b).await;
        assert!(b.memory_contents().await.is_empty(), "the stray copy survived the re-sent deletion");
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deleted_memory_hashes WHERE content_hash = ?")
            .bind(&hash).fetch_one(&b.pool).await.unwrap();
        assert_eq!(n, 1);
    });
}

// ---------------------------------------------------------------------------
// 32. A third device joining through the host is listed by the device it has never
//     met, and lists it, with no restart. On 2026-10-15 the laptop re-joined through
//     the desktop; its own introduction reached the OnePlus before the desktop's
//     notice did, the OnePlus answered 401, and the laptop dropped it until restarted
//     while the OnePlus's pulls from the laptop failed with "peer not found".
// ---------------------------------------------------------------------------
#[test]
fn b32_a_device_joining_a_mesh_and_the_third_device_list_each_other_at_once() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("oneplus").await;
        b.pair_with(&a).await;

        let c = Peer::spawn("laptop").await;
        c.pair_with(&a).await;

        // The host told b before it answered c, so b lists c already; c holds b from
        // the host's answer whether or not its own introduction got through.
        let b_peers: Vec<String> = b.svc.get_peers().await.into_iter().map(|p| p.device_id).collect();
        assert!(b_peers.contains(&c.device_id()), "oneplus must list the laptop the moment the join is answered; has {:?}", b_peers);
        let c_peers: Vec<String> = c.svc.get_peers().await.into_iter().map(|p| p.device_id).collect();
        assert!(c_peers.contains(&b.device_id()), "laptop must list the oneplus it was introduced to; has {:?}", c_peers);

        // And each can pull from the other right away.
        b.add_memory("The OnePlus charger lives in the kitchen drawer").await;
        c.sync_with(&b).await;
        assert!(c.memory_contents().await.iter().any(|m| m.contains("kitchen drawer")), "laptop pulled from the oneplus");
        c.add_memory("The laptop bag is in the hall closet").await;
        b.sync_with(&c).await;
        assert!(b.memory_contents().await.iter().any(|m| m.contains("hall closet")), "oneplus pulled from the laptop");
    });
}

// ---------------------------------------------------------------------------
// 33. A device that left the network and re-joins after the host's queue was pruned
//     must still receive what was written while it was away. Found on the devices
//     2026-10-16: the laptop's position marker on the desktop survived its removal at 0;
//     when it re-joined, the queue was empty, so the desktop saw neither a first
//     contact nor a peer behind the queue and sent nothing.
// ---------------------------------------------------------------------------
#[test]
fn b33_a_device_that_left_and_rejoins_after_the_queue_was_pruned_still_catches_up() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("laptop").await;
        b.pair_with(&a).await;
        let c = Peer::spawn("pixel").await;
        c.pair_with(&a).await;
        a.add_memory("The spare house key is with the neighbour").await;
        a.sync_with(&b).await;
        a.sync_with(&c).await;
        assert_eq!(b.memory_contents().await.len(), 1);

        // The laptop leaves the network; the desktop learns of it from the notice.
        b.svc.leave_sync_network().await.expect("laptop leaves");
        let mut gone = false;
        for _ in 0..60 {
            if !a.svc.get_peers().await.iter().any(|p| p.device_id == b.device_id()) { gone = true; break; }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert!(gone, "desktop still lists the laptop after its removal notice");

        // Written while the laptop is away; the pixel acknowledges it, so the queue is pruned.
        a.add_memory("The neighbour is away until Sunday").await;
        a.sync_with(&c).await;
        let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_outbox").fetch_one(&a.pool).await.unwrap();
        assert_eq!(queued, 0, "the desktop's queue should be empty once its only peer has acknowledged");

        // The laptop re-joins and must get what it missed.
        b.pair_with(&a).await;
        a.sync_with(&b).await;
        let got = b.memory_contents().await;
        assert!(got.iter().any(|m| m.contains("away until Sunday")), "laptop re-joined but did not receive what was written while it was away; has {:?}", got);
        assert_eq!(got.len(), 2, "laptop: doubled or lost a memory on re-join; has {:?}", got);
    });
}

// ---------------------------------------------------------------------------
// 30. A pin travels, and the newest change to it wins on every device (2026-10-28).
// ---------------------------------------------------------------------------
async fn pinned_of(p: &Peer, session: &str) -> i64 {
    sqlx::query_scalar("SELECT pinned FROM conversation_sessions WHERE session_id = ?").bind(session).fetch_one(&p.pool).await.unwrap()
}

#[test]
fn b30_a_pin_travels_and_the_newest_change_wins() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let uid = a.user_id();
        crate::conversation_history::log_exchange(&a.pool, "pin-thread", &uid, "q", "a", "anthropic", "guardian", true, "typed").await.unwrap();
        a.sync_with(&b).await;
        assert_eq!((pinned_of(&a, "pin-thread").await, pinned_of(&b, "pin-thread").await), (0, 0));

        // Pinned on the desktop: the phone's list shows it pinned after one round.
        crate::conversation_history::set_session_pinned(&a.pool, "pin-thread", &uid, true).await.unwrap();
        a.sync_with(&b).await;
        assert_eq!(pinned_of(&b, "pin-thread").await, 1, "the pin did not reach the phone");

        // Unpinned on the phone a moment later: the desktop follows, not the other way round.
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        crate::conversation_history::set_session_pinned(&b.pool, "pin-thread", &b.user_id(), false).await.unwrap();
        a.sync_with(&b).await;
        assert_eq!(pinned_of(&a, "pin-thread").await, 0, "the later unpin did not reach the desktop");
        assert_eq!(pinned_of(&b, "pin-thread").await, 0, "the desktop's older pin came back");
    });
}

// ---------------------------------------------------------------------------
// 31. The sync panel's "last synced": a clean round sets it for that peer (2026-10-28).
// ---------------------------------------------------------------------------
#[test]
fn b31_a_clean_sync_round_records_when_it_happened() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let before = a.svc.get_peers().await;
        assert!(before.iter().all(|p| p.last_synced.is_none()), "nothing has synced yet");
        a.sync_with(&b).await;
        let after = a.svc.get_peers().await;
        let phone = after.iter().find(|p| p.device_id == b.device_id()).expect("phone listed");
        let at = phone.last_synced.expect("last_synced not set after a round");
        assert!((chrono::Utc::now() - at).num_seconds() < 30);
    });
}

// ---------------------------------------------------------------------------
// 34. The address a peer's request comes from is taken only when the device there answers
//     as that peer (KI-105, 2026-11-08). Mike's PC reached his phone through a VPN tunnel,
//     the phone stored the tunnel address and nothing it sent that way arrived (#34);
//     Matt's laptop reaches the phones through the desktop, so its requests carry the
//     desktop's address, where the desktop answers.
// ---------------------------------------------------------------------------
#[test]
fn b34_an_address_where_another_device_answers_is_not_taken() {
    rt_test(async {
        let a = Peer::spawn("oneplus").await;
        let b = Peer::spawn("laptop").await;
        let c = Peer::spawn("desktop").await;
        b.pair_with(&a).await;
        c.pair_with(&a).await;
        a.sync_with(&b).await;
        async fn port_of(a: &Peer, id: &str) -> u16 {
            a.svc.transport.peers.read().await.get(id).map(|p| p.port).unwrap_or(0)
        }
        let b_id = b.device_id();
        assert_eq!(port_of(&a, &b_id).await, b.port, "setup: a knows b's real port");

        // b reaches a carrying the desktop's port: what a request forwarded by c looks like.
        let client = b.svc.transport.http_client.read().await.clone();
        let heartbeat = |claimed_port: String| {
            let client = client.clone();
            let url = format!("https://127.0.0.1:{}/api/presence/heartbeat", a.port);
            let target = a.device_id();
            let me = b.device_id();
            async move {
                client.post(&url)
                    .header("x-device-port", claimed_port)
                    .header("x-target-device-id", target)
                    .json(&serde_json::json!({ "device_id": me }))
                    .send().await.expect("heartbeat reaches a")
            }
        };
        let r = heartbeat(c.port.to_string()).await;
        assert!(r.status().is_success(), "heartbeat answered {}", r.status());
        assert_eq!(port_of(&a, &b_id).await, b.port, "a took an address where the desktop answers");
        let on_disk: i64 = sqlx::query_scalar("SELECT port FROM zynk_devices WHERE device_id = ?")
            .bind(b.device_id()).fetch_one(&a.pool).await.unwrap();
        assert_eq!(on_disk as u16, b.port, "the wrong address reached the disk");

        // An address where nothing answers is not taken either (the tunnel case).
        let r = heartbeat("1".to_string()).await;
        assert!(r.status().is_success(), "heartbeat answered {}", r.status());
        assert_eq!(port_of(&a, &b_id).await, b.port, "a took an address where nothing answers");

        // b's real address still works: a sync round from a reaches b.
        a.add_memory("the bakery closes at two on Sundays").await;
        a.sync_with(&b).await;
        assert!(b.memory_contents().await.iter().any(|m| m == "the bakery closes at two on Sundays"),
            "a no longer reaches b at its real address");
    });
}

// ---------------------------------------------------------------------------
// 35. A device that can call out but cannot be called (Mike's Windows PC behind a VPN
//     tunnel and its firewall, 2026-12-04; the KI-089 design note): the peer's changes
//     come back in the pull reply, so they arrive without a connection in the other
//     direction, and the peer's cursor moves once they are applied, so they are not sent
//     again. Until this a pull was served by the peer connecting back, which failed.
// ---------------------------------------------------------------------------
#[test]
fn b35_a_device_nobody_can_reach_still_receives_in_the_pull_reply() {
    rt_test(async {
        let phone = Peer::spawn("pixel").await;
        let pc = Peer::spawn("pc").await;
        pc.pair_with(&phone).await;
        pc.sync_with(&phone).await; // first contact both ways, both quiet

        phone.add_memory("the dentist is on the ninth").await;
        // The phone holds a dead address for the PC (the tunnel address), and must not learn
        // the real one from the PC's requests: the probe of that address failed moments ago.
        {
            let mut peers = phone.svc.transport.peers.write().await;
            let p = peers.get_mut(&pc.device_id()).expect("phone knows pc");
            p.port = 1; p.url = "https://127.0.0.1:1".to_string();
        }
        sqlx::query("UPDATE zynk_devices SET port = 1 WHERE device_id = ?").bind(pc.device_id()).execute(&phone.pool).await.unwrap();
        let pc_ip: String = sqlx::query_scalar("SELECT COALESCE(device_ip, '') FROM zynk_devices WHERE device_id = ?")
            .bind(pc.device_id()).fetch_one(&phone.pool).await.unwrap();
        async fn hold_dead(phone: &Peer, pc: &Peer, pc_ip: &str) {
            phone.svc.transport.address_probe_failed.write().await
                .insert(pc.device_id(), (format!("{}:{}", pc_ip, pc.port), chrono::Utc::now()));
        }
        hold_dead(&phone, &pc, &pc_ip).await;
        let pushed = phone.svc.drain_outbox_to(&pc.device_id(), &phone.user_id()).await;
        assert!(pushed.is_err() || pushed.as_ref().map(|o| o.skipped).unwrap_or(false), "setup: the phone must not reach the pc");

        // The PC calls the phone: its pull reply carries the memory.
        hold_dead(&phone, &pc, &pc_ip).await;
        let round = pc.sync_with(&phone).await;
        assert!(pc.memory_contents().await.iter().any(|c| c == "the dentist is on the ninth"),
            "the pc pulled from the phone and did not get the memory");
        assert!(round.memories_received >= 1, "the round reports what the pull brought: {:?}", round);
        let port_now = phone.svc.transport.peers.read().await.get(&pc.device_id()).map(|p| p.port).unwrap_or(0);
        assert_eq!(port_now, 1, "setup: the phone learned the pc's address after all, so this was not a one-way link");

        // The phone's cursor for the PC moved on the acknowledgement to the end of its queue
        // (which may since have been pruned to nothing): nothing goes twice.
        let cursor = crate::sync_outbox::cursor_row(&phone.pool, &pc.device_id()).await.unwrap().expect("the phone has a cursor for the pc");
        let newest: Option<i64> = sqlx::query_scalar("SELECT MAX(id) FROM sync_outbox").fetch_one(&phone.pool).await.unwrap();
        assert!(newest.map_or(true, |n| cursor >= n), "the phone's cursor for the pc ({}) stopped short of its queue ({:?})", cursor, newest);
        hold_dead(&phone, &pc, &pc_ip).await;
        pc.sync_with(&phone).await;
        assert_eq!(pc.memory_contents().await.iter().filter(|c| *c == "the dentist is on the ninth").count(), 1);

        // Day two: a change on the phone arrives the same way, and a deletion with it.
        phone.add_memory("the car is due for inspection in May").await;
        let gone = sqlx::query("DELETE FROM memories WHERE content = 'the dentist is on the ninth'").execute(&phone.pool).await.unwrap();
        assert_eq!(gone.rows_affected(), 1);
        hold_dead(&phone, &pc, &pc_ip).await;
        pc.sync_with(&phone).await;
        let got = pc.memory_contents().await;
        assert!(got.iter().any(|c| c == "the car is due for inspection in May"), "the second day's memory did not arrive");
        assert!(!got.iter().any(|c| c == "the dentist is on the ninth"), "the deletion did not arrive");
    });
}

// ---------------------------------------------------------------------------
// 36. A pull from an older build (no `batch_in_reply`) is still served the old way: the
//     peer drains back to the caller's address and reports the counts, so a beta2 device
//     keeps syncing with a beta3 one while the testers update at different times.
// ---------------------------------------------------------------------------
#[test]
fn b36_an_older_builds_pull_is_still_served_by_a_drain_back() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("oneplus").await;
        b.pair_with(&a).await;
        a.sync_with(&b).await;
        a.add_memory("the plumber comes Tuesday").await;

        let client = b.svc.transport.http_client.read().await.clone();
        let url = format!("https://127.0.0.1:{}/api/zynksync/outbox/pull", a.port);
        let known: Option<i64> = crate::sync_outbox::inbox_cursor(&b.pool, &a.device_id()).await.unwrap();
        let r = client.post(&url)
            .header("x-target-device-id", a.device_id())
            .json(&serde_json::json!({ "known_through": known }))
            .send().await.expect("pull reaches a");
        assert!(r.status().is_success(), "old-style pull answered {}", r.status());
        let v: serde_json::Value = r.json().await.unwrap();
        assert!(v.get("batches").is_some() && v.get("batch").is_none(), "an old caller got the new reply shape: {}", v);
        assert_eq!(v["entries_sent"].as_u64(), Some(1), "a did not drain back to b: {}", v);
        assert!(b.memory_contents().await.iter().any(|c| c == "the plumber comes Tuesday"), "the drain back did not arrive");
    });
}

// ---------------------------------------------------------------------------
// Security review, 10 December 2026: what a device that was never paired can do
// with the routes that have to be open to it.
// ---------------------------------------------------------------------------

/// A caller that was never paired: it accepts any certificate and shows none.
fn stranger() -> reqwest::Client {
    reqwest::Client::builder().danger_accept_invalid_certs(true).timeout(std::time::Duration::from_secs(5)).build().unwrap()
}
fn not_this(code: &str) -> &'static str { if code == "111111" { "222222" } else { "111111" } }
/// A stranger's whole attempt at pairing with a code: the exchange, then a request sealed
/// under the key it gave. The answer to whichever of the two requests was refused, or to
/// the second.
async fn try_pairing(host: &Peer, code: &str) -> (u16, String) {
    let (status, body, _) = try_pairing_as(host, code, "stranger-device").await;
    (status, body)
}
/// One side of an exchange begun with the host and not yet ended.
struct BegunRun { id: String, sealer: crate::pair_exchange::Sealer }
async fn begin_pairing(host: &Peer, code: &str) -> Result<BegunRun, (u16, String)> {
    use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
    let (run, mine) = crate::pair_exchange::begin(crate::pair_exchange::Side::Joins, crate::pair_exchange::Purpose::OwnDevices, code);
    let r = stranger().post(format!("https://127.0.0.1:{}/api/zynksync/pair/begin", host.port))
        .json(&serde_json::json!({ "message": B64.encode(&mine) }))
        .send().await.expect("the open route answers");
    let status = r.status().as_u16();
    let body = r.text().await.unwrap_or_default();
    if status != 200 { return Err((status, body)); }
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let theirs = B64.decode(v["message"].as_str().unwrap()).unwrap();
    assert!(!body.contains(code), "the host's answer holds the code");
    Ok(BegunRun { id: v["run"].as_str().unwrap().to_string(), sealer: run.finish(&theirs).unwrap() })
}
async fn finish_pairing(host: &Peer, run: &BegunRun, device_id: &str) -> (u16, String, Option<serde_json::Value>) {
    use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
    let said = serde_json::json!({ "client_device_id": device_id, "client_device_name": "Stranger",
        "client_cert_der": B64.encode(b"a certificate of the stranger's own") });
    let r = stranger().post(format!("https://127.0.0.1:{}/api/zynksync/pair/finish", host.port))
        .json(&serde_json::json!({ "run": run.id, "sealed": B64.encode(run.sealer.seal(said.to_string().as_bytes()).unwrap()) }))
        .send().await.expect("the open route answers");
    let status = r.status().as_u16();
    let body = r.text().await.unwrap_or_default();
    let opened = serde_json::from_str::<serde_json::Value>(&body).ok()
        .and_then(|v| v["sealed"].as_str().and_then(|s| B64.decode(s).ok()))
        .and_then(|s| run.sealer.open(&s).ok())
        .and_then(|p| serde_json::from_slice(&p).ok());
    (status, body, opened)
}
async fn try_pairing_as(host: &Peer, code: &str, device_id: &str) -> (u16, String, Option<serde_json::Value>) {
    match begin_pairing(host, code).await {
        Err((status, body)) => (status, body, None),
        Ok(run) => finish_pairing(host, &run, device_id).await,
    }
}

/// S2: guesses are counted for the code, not per caller's address. The fifth wrong one
/// cancels the code, and a new code works again (before, an address with five wrong
/// guesses was turned away for good, new code or not).
#[test]
fn s2_the_fifth_wrong_guess_cancels_a_pairing_code_and_a_new_code_works() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let code = a.svc.generate_pairing_code().await.unwrap();
        for n in 1..=5 {
            let (status, body) = try_pairing(&a, not_this(&code)).await;
            assert_eq!(status, 400, "wrong guess {n}: {body}");
            assert_eq!(body.contains("Too many failed attempts"), n == 5, "wrong guess {n}: {body}");
        }
        let (status, body) = try_pairing(&a, &code).await;
        assert_eq!(status, 400, "the right code after five wrong ones must be dead: {body}");
        assert!(!a.device_rows().await.iter().any(|r| r.0 == "stranger-device"), "the stranger was listed");
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
    });
}

/// S6: a pairing code pairs one device and then stops, and stops at its time. It was
/// never cleared after use, and its time was compared as text ("…T16:05…" against
/// "… 16:10…"), so it went on working until midnight UTC.
#[test]
fn s6_a_pairing_code_works_once_and_not_after_its_time() {
    rt_test(async {
        let (a, b) = (Peer::spawn("desktop").await, Peer::spawn("phone").await);
        let code = a.svc.generate_pairing_code().await.unwrap();
        b.svc.add_device(&a.addr(), &code).await.expect("the first use pairs");
        let (status, body) = try_pairing(&a, &code).await;
        assert_eq!(status, 400, "a used code paired a second device: {body}");

        let code = a.svc.generate_pairing_code().await.unwrap();
        sqlx::query("UPDATE zynk_devices SET pairing_code_expires_at = ? WHERE device_id = ?")
            .bind(chrono::Utc::now() - chrono::Duration::seconds(30)).bind(a.device_id())
            .execute(&a.svc.get_db_pool()).await.unwrap();
        let (status, body) = try_pairing(&a, &code).await;
        assert_eq!(status, 400, "a code past its time still paired: {body}");
        assert!(!a.device_rows().await.iter().any(|r| r.0 == "stranger-device"), "the stranger was listed");
    });
}

/// The code is never sent (2026-12-10). The old route, which took it in the request,
/// pairs nobody now, right code or not, and says to update.
#[test]
fn p1_the_route_that_took_the_code_itself_pairs_nobody() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let code = a.svc.generate_pairing_code().await.unwrap();
        let r = stranger().post(format!("https://127.0.0.1:{}/api/zynksync/verify-pairing", a.port))
            .json(&serde_json::json!({ "pairing_code": code, "client_device_id": "stranger-device", "client_device_name": "Stranger" }))
            .send().await.unwrap();
        assert_eq!(r.status().as_u16(), 400);
        assert!(r.text().await.unwrap().contains("newer Zynkbot"));
        assert!(!a.device_rows().await.iter().any(|r| r.0 == "stranger-device"), "the stranger was listed");
        // The code is untouched by that: a device that knows it still pairs.
        let b = Peer::spawn("phone").await;
        b.svc.add_device(&a.addr(), &code).await.expect("the code still pairs");
    });
}

/// A device with the right code gets the host's certificate sealed, and is listed with
/// its own. One with a wrong code gets nothing it can open and is not listed.
#[test]
fn p2_the_right_code_opens_the_answer_and_a_wrong_one_gets_nothing() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let code = a.svc.generate_pairing_code().await.unwrap();
        let (status, body, opened) = try_pairing_as(&a, not_this(&code), "wrong-code-device").await;
        assert_eq!(status, 400, "{body}");
        assert!(opened.is_none() && !body.contains("cert_der"));
        assert!(!a.device_rows().await.iter().any(|r| r.0 == "wrong-code-device"));
        let (status, body, opened) = try_pairing_as(&a, &code, "right-code-device").await;
        assert_eq!(status, 200, "{body}");
        assert!(!body.contains("cert_der") && !body.contains("device_name"), "the answer went unsealed: {body}");
        let opened = opened.expect("the answer opens with the key of the right code");
        assert_eq!(opened["device_id"].as_str().unwrap(), a.device_id());
        assert!(opened["cert_der"].as_str().map_or(false, |c| !c.is_empty()));
        assert!(a.device_rows().await.iter().any(|r| r.0 == "right-code-device"));
    });
}

/// Beginning a run and never ending it tells the caller nothing and costs the code
/// nothing: after ten of them the code still pairs. A run is ended once: its second
/// request sent again is refused. Of two devices that both began with the right code,
/// one pairs and the code is gone for the other.
#[test]
fn p3_runs_begun_cost_nothing_end_once_and_one_code_pairs_one_device() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let code = a.svc.generate_pairing_code().await.unwrap();
        for _ in 0..10 { begin_pairing(&a, not_this(&code)).await.expect("a run begins"); }
        let first = begin_pairing(&a, &code).await.expect("the first begins");
        let second = begin_pairing(&a, &code).await.expect("the second begins");
        let (status, body, _) = finish_pairing(&a, &first, "first-device").await;
        assert_eq!(status, 200, "{body}");
        let (status, body, _) = finish_pairing(&a, &first, "first-device-again").await;
        assert_eq!(status, 400, "a run was ended twice: {body}");
        let (status, body, opened) = finish_pairing(&a, &second, "second-device").await;
        assert_eq!(status, 400, "one code paired two devices: {body}");
        assert!(opened.is_none());
        let rows = a.device_rows().await;
        assert!(rows.iter().any(|r| r.0 == "first-device"));
        assert!(!rows.iter().any(|r| r.0 == "second-device" || r.0 == "first-device-again"));
    });
}

/// A request sealed with the right key and then changed on the way is a wrong guess like
/// any other, and so is one whose run id is not known.
#[test]
fn p4_a_changed_request_is_refused() {
    rt_test(async {
        use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
        let a = Peer::spawn("desktop").await;
        let code = a.svc.generate_pairing_code().await.unwrap();
        let run = begin_pairing(&a, &code).await.unwrap();
        let said = serde_json::json!({ "client_device_id": "changed-device", "client_device_name": "Stranger" });
        let mut sealed = run.sealer.seal(said.to_string().as_bytes()).unwrap();
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        let r = stranger().post(format!("https://127.0.0.1:{}/api/zynksync/pair/finish", a.port))
            .json(&serde_json::json!({ "run": run.id, "sealed": B64.encode(&sealed) })).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 400);
        let r = stranger().post(format!("https://127.0.0.1:{}/api/zynksync/pair/finish", a.port))
            .json(&serde_json::json!({ "run": "no-such-run", "sealed": B64.encode(&sealed) })).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 400);
        assert!(!a.device_rows().await.iter().any(|r| r.0 == "changed-device"));
    });
}

/// S4: the route that finished a "sync code" pairing wrote the caller's device into the
/// list as paired on any text. It and its partner are gone (2026-12-10): nothing in the
/// app called them, and they took a code in the request.
#[test]
fn s4_the_sync_code_routes_are_gone() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        for route in ["consume-sync-code", "verify-sync-code"] {
            let r = stranger().post(format!("https://127.0.0.1:{}/api/identity/{route}", a.port))
                .json(&serde_json::json!({ "code": "123456", "remote_device_id": "ghost-device" }))
                .send().await.expect("the server answers");
            // A path no open route answers falls to the routes for paired devices, which
            // turn a stranger away before looking at the path.
            assert!(matches!(r.status().as_u16(), 401 | 404), "{route} still answers: {}", r.status());
        }
        assert!(!a.device_rows().await.iter().any(|r| r.0 == "ghost-device"), "a device was listed on a made-up code");
    });
}

// ---------------------------------------------------------------------------
// File sharing between two people (ZynkLink), 2026-12-10: the code is never sent, the
// two devices exchange certificates when they link, and every file request is let in by
// certificate.
// ---------------------------------------------------------------------------

impl Peer {
    fn link_self(&self) -> crate::zynklink::LinkSelf {
        crate::zynklink::LinkSelf {
            user_id: self.user_id(), device_id: self.device_id(), device_name: self.name.to_string(),
            cert_der: self.svc.transport.cert_der.clone(), port: self.port,
        }
    }
    async fn show_link_code(&self) -> String {
        // The showing device's own row exists before it shows a code (the app's startup writes it).
        sqlx::query("INSERT OR IGNORE INTO zynk_devices (device_id, device_name, device_ip, owner_user_id, is_paired, port) VALUES (?, ?, '127.0.0.1', ?, 1, ?)")
            .bind(self.device_id()).bind(self.name).bind(self.user_id()).bind(self.port as i64).execute(&self.pool).await.unwrap();
        crate::zynklink::generate_zynklink_code(&self.pool, &self.user_id(), &self.device_id()).await.expect("link code")
    }
    async fn try_link(&self, host: &Peer, code: &str) -> Result<serde_json::Value, String> {
        crate::zynklink::link_with_code(&self.pool, &self.link_self(), "127.0.0.1", host.port, code).await
    }
    async fn link_with(&self, host: &Peer) {
        let code = host.show_link_code().await;
        self.try_link(host, &code).await.unwrap_or_else(|e| panic!("{} could not link with {}: {e}", self.name, host.name));
    }
    /// A file-sharing request from this device to another, the way the app sends one.
    async fn ask_linked(&self, other: &Peer, path: &str, body: serde_json::Value) -> Result<reqwest::Response, String> {
        let me = crate::zynklink::LinkIdentity::of(&self.svc.transport);
        let (client, base) = crate::zynklink::client_for(&self.pool, &me, &other.device_id(), std::time::Duration::from_secs(5)).await?;
        client.post(format!("{base}/api/zynklink/{path}")).json(&body).send().await.map_err(|e| e.to_string())
    }
    async fn held_certificate_of(&self, other: &Peer) -> Option<Vec<u8>> {
        sqlx::query_scalar::<_, Option<Vec<u8>>>("SELECT tls_cert_der FROM zynk_devices WHERE device_id = ?")
            .bind(other.device_id()).fetch_optional(&self.pool).await.unwrap().flatten()
    }
    async fn links(&self) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM zynklink_pairings WHERE is_active = 1").fetch_one(&self.pool).await.unwrap()
    }
}

/// A client that shows a certificate of its own, one the device it calls was never told of.
fn stranger_with_a_certificate(calling: &Peer) -> reqwest::Client {
    let dir = std::env::temp_dir().join(format!("zynkbot-harness-stranger-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let (cert_pem, key_pem, _) = crate::tls::load_or_generate_cert(&dir).expect("cert");
    let _ = std::fs::remove_dir_all(&dir);
    let tls = crate::tls::build_pinned_client_config_with_cert(vec![calling.svc.transport.cert_der.clone()], &cert_pem, &key_pem).expect("client config");
    reqwest::Client::builder().use_preconfigured_tls(tls).timeout(std::time::Duration::from_secs(5)).build().unwrap()
}

/// L1: two people's devices link with the code. Each holds the other's certificate, the
/// link gives file sharing and no sync, and the linked device is let in by certificate.
#[test]
fn l1_linking_exchanges_certificates_and_gives_file_sharing_but_no_sync() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("friend").await;
        assert_ne!(a.user_id(), b.user_id(), "two people");
        b.link_with(&a).await;
        assert_eq!(b.held_certificate_of(&a).await.as_deref(), Some(a.svc.transport.cert_der.as_slice()), "the joining device holds the other's certificate");
        assert_eq!(a.held_certificate_of(&b).await.as_deref(), Some(b.svc.transport.cert_der.as_slice()), "the showing device holds the joiner's certificate");
        assert_eq!((a.links().await, b.links().await), (1, 1));
        for (p, other) in [(&a, &b), (&b, &a)] {
            let row = p.device_rows().await.into_iter().find(|r| r.0 == other.device_id()).expect("the other device is written down");
            assert_eq!(row.2, other.port as i64, "{} holds the other's port", p.name);
            assert_eq!(row.3, 0, "{}: a link must not mark a device as one of one's own for sync", p.name);
        }
        // Both ways, over a connection that accepts only the other's certificate.
        let r = b.ask_linked(&a, "directories", serde_json::json!({})).await.expect("the joiner reaches the other");
        assert_eq!(r.status().as_u16(), 200, "{}", r.text().await.unwrap_or_default());
        let r = a.ask_linked(&b, "directories", serde_json::json!({})).await.expect("and the other reaches the joiner");
        assert_eq!(r.status().as_u16(), 200);
        // A linked device is not a synced one: the routes of one's own devices stay shut to it.
        let me = crate::zynklink::LinkIdentity::of(&b.svc.transport);
        let (client, base) = crate::zynklink::client_for(&b.pool, &me, &a.device_id(), std::time::Duration::from_secs(5)).await.unwrap();
        for route in ["/api/zynksync/outbox/pull", "/api/zynksync/outbox", "/api/zchat/deliver"] {
            let r = client.post(format!("{base}{route}")).json(&serde_json::json!({})).send().await.unwrap();
            assert_eq!(r.status().as_u16(), 401, "a linked device got into {route}");
        }
        assert!(b.svc.sync_bidirectional(&a.device_id(), &b.user_id()).await.is_err(), "a link let a sync round through");
    });
}

/// L2: nobody else gets in. Until 2026-12-10 a request naming a linked person's user id
/// was served to anyone who sent it.
#[test]
fn l2_a_stranger_gets_no_files_whatever_they_name() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("friend").await;
        b.link_with(&a).await;
        let url = |path: &str| format!("https://127.0.0.1:{}/api/zynklink/{}", a.port, path);
        let named = serde_json::json!({ "requester_user_id": b.user_id(), "share_id": 1, "relative_path": "x", "unlinked_device_id": b.device_id() });
        for client in [stranger(), stranger_with_a_certificate(&a)] {
            for path in ["directories", "files", "download", "notify-unpaired"] {
                let r = client.post(url(path)).json(&named).send().await.unwrap();
                assert_eq!(r.status().as_u16(), 401, "{path} answered a stranger");
            }
            let r = client.post(url("deliver-chat")).json(&serde_json::json!([])).send().await.unwrap();
            assert_eq!(r.status().as_u16(), 401, "deliver-chat answered a stranger");
            // The two routes that took the code itself only say to update.
            for path in ["verify-code", "accept-code"] {
                let r = client.post(url(path)).json(&serde_json::json!({ "code": "123456" })).send().await.unwrap();
                assert_eq!(r.status().as_u16(), 400);
                assert_eq!(r.text().await.unwrap(), crate::zynklink::LINK_THIS_IS_NEWER);
            }
        }
        assert_eq!(a.links().await, 1, "a stranger's unlink notice was obeyed");
        // A linked device's own notice is obeyed, for itself only.
        let c = Peer::spawn("second friend").await;
        c.link_with(&a).await;
        assert_eq!(a.links().await, 2);
        let r = b.ask_linked(&a, "notify-unpaired", serde_json::json!({ "unlinked_device_id": c.device_id() })).await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        assert_eq!(a.links().await, 1);
        assert!(a.held_certificate_of(&c).await.is_some(), "one linked device unlinked another");
        let r = b.ask_linked(&a, "directories", serde_json::json!({})).await.unwrap();
        assert_eq!(r.status().as_u16(), 401, "an unlinked device was still served");
    });
}

/// L3 (was S3): a wrong code links nothing and writes nothing, the fifth wrong one
/// cancels the code, one code links one device, and a new code ends the one before.
#[test]
fn l3_wrong_codes_write_nothing_five_cancel_the_code_and_one_code_links_one_device() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("friend").await;
        let c = Peer::spawn("second friend").await;
        let code = a.show_link_code().await;
        for n in 1..=5 {
            let refused = b.try_link(&a, not_this(&code)).await.unwrap_err();
            if n == 5 { assert!(refused.contains(crate::transport::TOO_MANY_GUESSES), "{refused}"); }
            else { assert!(refused.contains(crate::zynklink::NO_LIVE_LINK_CODE), "wrong guess {n}: {refused}"); }
        }
        assert_eq!((a.links().await, b.links().await), (0, 0));
        assert!(a.held_certificate_of(&b).await.is_none() && b.held_certificate_of(&a).await.is_none(), "a wrong code wrote a device down");
        assert!(b.try_link(&a, &code).await.is_err(), "the right code after five wrong ones must be dead");

        let first = a.show_link_code().await;
        let second = a.show_link_code().await;
        assert!(b.try_link(&a, &first).await.is_err(), "a code lived on after a newer one was shown");
        b.try_link(&a, &second).await.expect("the newest code links");
        let refused = c.try_link(&a, &second).await.unwrap_err();
        assert!(refused.contains("Invalid or expired ZynkLink code"), "{refused}");
        assert_eq!(a.links().await, 1, "one code linked two devices");
        assert!(a.held_certificate_of(&c).await.is_none());
    });
}

/// L4: someone handed a link code cannot put a certificate of theirs in the place of one
/// of the owner's own synced devices.
#[test]
fn l4_a_link_cannot_replace_a_known_device_s_certificate() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let phone = Peer::spawn("phone").await;
        phone.pair_with(&a).await;
        let b = Peer::spawn("friend").await;
        let code = a.show_link_code().await;
        let mut as_the_phone = b.link_self();
        as_the_phone.device_id = phone.device_id();
        let refused = crate::zynklink::link_with_code(&b.pool, &as_the_phone, "127.0.0.1", a.port, &code).await.unwrap_err();
        assert!(refused.contains(crate::zynklink::KNOWN_BY_ANOTHER_CERTIFICATE), "{refused}");
        assert_eq!(a.held_certificate_of(&phone).await.as_deref(), Some(phone.svc.transport.cert_der.as_slice()), "the phone's certificate was replaced");
        assert_eq!(a.links().await, 0);
        // The phone itself, known by its own certificate, links and stays synced.
        let code = a.show_link_code().await;
        phone.try_link(&a, &code).await.expect("a synced device links with its own certificate");
        let row = a.device_rows().await.into_iter().find(|r| r.0 == phone.device_id()).unwrap();
        assert_eq!(row.3, 1, "linking a synced device ended its sync");
        phone.sync_with(&a).await;
    });
}

/// L5: a linked device delivers its own chat messages to this device and no others.
#[test]
fn l5_a_linked_device_speaks_only_in_its_own_name() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("friend").await;
        let c = Peer::spawn("second friend").await;
        b.link_with(&a).await;
        c.link_with(&a).await;
        let message = |from: &Peer, to: &Peer| serde_json::json!([{
            "id": uuid::Uuid::new_v4().to_string(), "from_device_id": from.device_id(), "to_device_id": to.device_id(),
            "message_text": "hello", "sent_at": chrono::Utc::now().to_rfc3339(), "user_id": from.user_id() }]);
        let count = || async { sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM zchat_messages").fetch_one(&a.pool).await.unwrap() };
        let r = b.ask_linked(&a, "deliver-chat", message(&b, &a)).await.unwrap();
        assert_eq!(r.status().as_u16(), 200, "{}", r.text().await.unwrap_or_default());
        assert_eq!(count().await, 1);
        let r = b.ask_linked(&a, "deliver-chat", message(&c, &a)).await.unwrap();
        assert_eq!(r.status().as_u16(), 403, "a message in another device's name was taken");
        let r = b.ask_linked(&a, "deliver-chat", message(&b, &c)).await.unwrap();
        assert_eq!(r.status().as_u16(), 403, "a message for another device was taken");
        assert_eq!(count().await, 1);
    });
}

/// L6: a connection to a linked device accepts that device's certificate and no other,
/// and a device linked before certificates were exchanged is told to link again.
#[test]
fn l6_the_client_for_a_linked_device_accepts_only_its_certificate() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("friend").await;
        let c = Peer::spawn("second friend").await;
        b.link_with(&a).await;
        c.link_with(&b).await;
        // Another linked device answers at the address b holds for a: b must not talk to it.
        sqlx::query("UPDATE zynk_devices SET port = ? WHERE device_id = ?").bind(c.port as i64).bind(a.device_id()).execute(&b.pool).await.unwrap();
        assert!(b.ask_linked(&a, "directories", serde_json::json!({})).await.is_err(), "b talked to a device that is not the one it asked for");
        // A link made the old way: no certificate held.
        let listed = |v: serde_json::Value, of: &Peer| v["linked_users"].as_array().unwrap().iter()
            .find(|u| u["device_id"] == of.device_id()).map(|u| u["needs_relink"].clone());
        let list = crate::zynklink::list_zynklink_pairings(&b.pool, &b.user_id(), &b.device_id()).await.unwrap();
        assert_eq!(listed(list.clone(), &c), Some(serde_json::json!(false)));
        assert_eq!(listed(list, &a), Some(serde_json::json!(false)));
        sqlx::query("UPDATE zynk_devices SET tls_cert_der = NULL, port = ? WHERE device_id = ?").bind(a.port as i64).bind(a.device_id()).execute(&b.pool).await.unwrap();
        let refused = b.ask_linked(&a, "directories", serde_json::json!({})).await.unwrap_err();
        assert_eq!(refused, crate::zynklink::LINKED_THE_OLD_WAY);
        let list = crate::zynklink::list_zynklink_pairings(&b.pool, &b.user_id(), &b.device_id()).await.unwrap();
        assert_eq!(listed(list, &a), Some(serde_json::json!(true)), "the list does not say which link has to be made again");
    });
}

// ---------------------------------------------------------------------------
// Database review, 2026-12-10.
// ---------------------------------------------------------------------------

/// A kit's row as the kits write one: source "kit", found by its tags.
async fn add_kit_row(p: &Peer, namespace: &str, title: &str, content: &str, tags: &[&str]) -> i32 {
    let id = crate::memory::insert_memory(
        &p.pool, Some(title), content, Some("kit"), None, None, None, None,
        Some(&p.user_id()), namespace, true, false, Some(serde_json::json!([])), None, None, None,
    ).await.expect("insert kit row");
    let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
    crate::kits::write_tags(&p.pool, id, &tags).await.expect("write tags");
    id
}

async fn kit_rows(p: &Peer, namespace: &str) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM memories WHERE user_id = ? AND namespace = ? AND source_type = 'kit'")
        .bind(p.user_id()).bind(namespace).fetch_one(&p.pool).await.unwrap()
}

#[test]
fn d1_two_entries_with_the_same_words_stay_two_and_deleting_one_leaves_the_other() {
    rt_test(async {
        let a = Peer::spawn("phone").await;
        let b = Peer::spawn("desktop").await;
        b.pair_with(&a).await;
        let coffee = "Ate 1 cup coffee (breakfast, 2026-12-10): 2 kcal, 0 g carbs, 0.3 g protein, 0 g fat.";
        let tags = ["kit:diet", "meal:breakfast", "day:2026-12-10", "amt:1 cup"];
        let first = add_kit_row(&a, "diet", "coffee", coffee, &tags).await;
        a.sync_with(&b).await;
        add_kit_row(&a, "diet", "coffee", coffee, &tags).await;
        a.sync_with(&b).await;
        assert_eq!(kit_rows(&b, "diet").await, 2, "the second coffee took the first one's place on the desktop");

        // The same words in another kit are another row too.
        add_kit_row(&a, "grocery", "batteries", "batteries — other", &["kit:grocery", "section:other"]).await;
        add_kit_row(&b, "todo", "batteries", "batteries — other", &["kit:todo", "section:other"]).await;
        a.sync_with(&b).await;
        b.sync_with(&a).await;
        for p in [&a, &b] {
            assert_eq!((kit_rows(p, "grocery").await, kit_rows(p, "todo").await), (1, 1), "{}: a grocery item and a task of one name became one row", p.name);
        }

        // One coffee is deleted: the other stays, on both devices, and stays through later rounds.
        crate::kits::delete_rows(&a.pool, &[first]).await.unwrap();
        a.sync_with(&b).await;
        b.sync_with(&a).await;
        a.sync_with(&b).await;
        assert_eq!((kit_rows(&a, "diet").await, kit_rows(&b, "diet").await), (1, 1));
        // The deletion is recorded under the row's name on both, never under its words.
        for p in [&a, &b] {
            let by_name: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deleted_memory_hashes WHERE content_hash LIKE 'sync:%'").fetch_one(&p.pool).await.unwrap();
            let by_words: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deleted_memory_hashes WHERE content_hash = ?")
                .bind(crate::sync_outbox::content_hash(coffee)).fetch_one(&p.pool).await.unwrap();
            assert_eq!((by_name, by_words), (1, 0), "{}", p.name);
        }
        // A third coffee, the same words again, is not refused by the first one's deletion.
        add_kit_row(&b, "diet", "coffee", coffee, &tags).await;
        b.sync_with(&a).await;
        assert_eq!((kit_rows(&a, "diet").await, kit_rows(&b, "diet").await), (2, 2));
    });
}

async fn title_of(p: &Peer, session: &str) -> (String, i64) {
    sqlx::query_as("SELECT COALESCE(title, ''), title_by_user FROM conversation_sessions WHERE session_id = ?")
        .bind(session).fetch_one(&p.pool).await.unwrap()
}

#[test]
fn d2_a_title_the_person_typed_is_never_replaced_by_the_app_s_own_from_another_device() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let uid = a.user_id();
        crate::conversation_history::log_exchange(&a.pool, "thread-t", &uid, "q", "a", "anthropic", "sovereign", true, "typed").await.unwrap();
        a.sync_with(&b).await;

        // Typed on the desktop. The phone, not yet told, goes on with the thread and names it itself.
        crate::conversation_history::set_session_title(&a.pool, "thread-t", &uid, "Trip to the coast").await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        crate::conversation_history::log_exchange(&b.pool, "thread-t", &uid, "q2", "a2", "anthropic", "sovereign", false, "typed").await.unwrap();
        assert!(crate::conversation_history::set_session_title_auto(&b.pool, "thread-t", &uid, "Questions and answers").await.unwrap());
        b.sync_with(&a).await;
        a.sync_with(&b).await;
        for p in [&a, &b] {
            assert_eq!(title_of(p, "thread-t").await, ("Trip to the coast".to_string(), 1), "{}", p.name);
        }
        // The mark travelled: the phone's own naming leaves the thread alone from now on.
        assert!(!crate::conversation_history::set_session_title_auto(&b.pool, "thread-t", &uid, "Another try").await.unwrap());

        // A later typed title, on either device, replaces the earlier typed one.
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        crate::conversation_history::set_session_title(&b.pool, "thread-t", &uid, "Coast, second week of June").await.unwrap();
        b.sync_with(&a).await;
        assert_eq!(title_of(&a, "thread-t").await.0, "Coast, second week of June");
        // And an older typed title arriving late does not undo it.
        a.sync_with(&b).await;
        assert_eq!(title_of(&b, "thread-t").await.0, "Coast, second week of June");
    });
}

#[test]
fn d3_a_deletion_holds_when_a_device_is_removed_and_paired_again() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let uid = a.user_id();
        let id = a.add_memory("The old door code is 4471").await;
        a.add_memory("The bins go out on Thursday").await;
        crate::conversation_history::log_exchange(&a.pool, "thread-old", &uid, "q", "a", "anthropic", "sovereign", true, "typed").await.unwrap();
        a.sync_with(&b).await;
        assert_eq!(b.memory_contents().await.len(), 2);

        // The phone is removed. While it is away the desktop deletes a memory and clears its history.
        b.svc.leave_sync_network().await.expect("phone leaves");
        for _ in 0..60 {
            if !a.svc.get_peers().await.iter().any(|p| p.device_id == b.device_id()) { break; }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        a.svc.record_tombstones(&[crate::sync_outbox::content_hash("The old door code is 4471")]).await.unwrap();
        sqlx::query("DELETE FROM memories WHERE id = ?").bind(id).execute(&a.pool).await.unwrap();
        assert_eq!(crate::conversation_history::clear_all(&a.pool, &uid).await.unwrap(), 1);

        // Paired again: the phone's first send carries all it holds. Neither comes back,
        // and the phone is told of both deletions.
        b.pair_with(&a).await;
        b.sync_with(&a).await;
        a.sync_with(&b).await;
        b.sync_with(&a).await;
        for p in [&a, &b] {
            assert_eq!(p.memory_contents().await, vec!["The bins go out on Thursday".to_string()], "{}", p.name);
            assert_eq!(thread_counts(p, "thread-old").await, (0, 0), "{}: the cleared thread is back", p.name);
        }
    });
}

#[test]
fn d4_the_queue_keeps_no_deleted_text_and_is_trimmed_on_a_device_used_alone() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let uid = a.user_id();
        let id = a.add_memory("The combination is left 12 right 31").await;
        crate::conversation_history::log_exchange(&a.pool, "thread-x", &uid, "where did I park the blue van", "on Harbour Street", "anthropic", "sovereign", true, "typed").await.unwrap();

        a.svc.record_tombstones(&[crate::sync_outbox::content_hash("The combination is left 12 right 31")]).await.unwrap();
        sqlx::query("DELETE FROM memories WHERE id = ?").bind(id).execute(&a.pool).await.unwrap();
        crate::conversation_history::delete_session(&a.pool, "thread-x", &uid).await.unwrap();
        crate::sync_outbox::seal_deleted_text(&a.pool).await.unwrap();
        let kept: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sync_outbox WHERE payload LIKE '%combination%' OR payload LIKE '%blue van%' OR payload LIKE '%Harbour%'")
            .fetch_one(&a.pool).await.unwrap();
        assert_eq!(kept, 0, "the queue still holds deleted text");
        // The deletion still travels: by the hash of the text.
        let sealed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_outbox WHERE table_name = 'memories' AND op = 'delete' AND payload = ?")
            .bind(format!("sha256:{}", crate::sync_outbox::content_hash("The combination is left 12 right 31"))).fetch_one(&a.pool).await.unwrap();
        assert_eq!(sealed, 1);

        // No paired device: nothing reads the queue, and it is emptied.
        crate::sync_outbox::tidy_queue(&a.pool).await.unwrap();
        let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_outbox").fetch_one(&a.pool).await.unwrap();
        assert_eq!(queued, 0);

        // A device that pairs afterwards gets what is live from the tables, queue or no queue.
        // (A copy it held from before the deletion is d3's case.)
        a.add_memory("The van is blue").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        a.sync_with(&b).await;
        b.sync_with(&a).await;
        for p in [&a, &b] {
            assert_eq!(p.memory_contents().await, vec!["The van is blue".to_string()], "{}", p.name);
        }
        // With a paired device the tidy keeps what that device has yet to fetch.
        a.add_memory("The spare tyre is flat").await;
        crate::sync_outbox::tidy_queue(&a.pool).await.unwrap();
        let waiting: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_outbox").fetch_one(&a.pool).await.unwrap();
        assert!(waiting > 0, "the tidy threw away a row a paired device had not fetched");
    });
}

// ---------------------------------------------------------------------------
// R: what a second reading of this code found on 2026-12-11. In each, the one who
// misbehaves is a device already paired for sync, or one linked for file sharing: a
// device taken over, not a stranger. Each test states what such a device must not get.
// ---------------------------------------------------------------------------

impl Peer {
    /// A request on a sync route from this device to another, with this device's certificate.
    async fn ask_synced(&self, other: &Peer, path: &str, body: serde_json::Value) -> (u16, String) {
        let r = self.svc.get_http_client().await.post(format!("https://127.0.0.1:{}{}", other.port, path))
            .json(&body).send().await.expect("the route answers");
        (r.status().as_u16(), r.text().await.unwrap_or_default())
    }
    async fn row_of(&self, device_id: &str) -> Option<(i64, Option<Vec<u8>>)> {
        sqlx::query_as::<_, (i64, Option<Vec<u8>>)>("SELECT COALESCE(sync_paired, 0), tls_cert_der FROM zynk_devices WHERE device_id = ?")
            .bind(device_id).fetch_optional(&self.pool).await.unwrap()
    }
}

/// R1: a paired device introduces in its own name only, and an introduction never puts
/// a new certificate on a device already known.
#[test]
fn r1_an_introduction_is_in_the_sender_s_name_and_replaces_no_certificate() {
    use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        let d = Peer::spawn("laptop").await;
        b.pair_with(&a).await;
        d.pair_with(&a).await;
        let friend = Peer::spawn("friend").await;
        friend.link_with(&a).await;

        // The friend's device, named with a certificate of the sender's choosing.
        let (_, said) = b.ask_synced(&a, "/api/zynksync/introduce", serde_json::json!({
            "new_device_id": friend.device_id(), "new_device_name": "friend", "introducer_device_id": b.device_id(),
            "new_device_cert_der": B64.encode(b"another certificate") })).await;
        assert!(said.contains(crate::zynklink::KNOWN_BY_ANOTHER_CERTIFICATE), "{said}");
        let (synced, held) = a.row_of(&friend.device_id()).await.expect("the friend's row");
        assert_eq!(synced, 0, "an introduction made a linked device a synced one");
        assert_eq!(held.as_deref(), Some(friend.svc.transport.cert_der.as_slice()), "the friend's certificate was replaced");

        // In another device's name.
        let made_up = uuid::Uuid::new_v4().to_string();
        let (_, said) = b.ask_synced(&a, "/api/zynksync/introduce", serde_json::json!({
            "new_device_id": made_up, "new_device_name": "x", "introducer_device_id": d.device_id(),
            "new_device_cert_der": B64.encode(b"a certificate") })).await;
        assert!(said.contains("not the device that sent this"), "{said}");
        assert!(a.row_of(&made_up).await.is_none(), "a device was added in another's name");

        // With no certificate.
        let (_, said) = b.ask_synced(&a, "/api/zynksync/introduce", serde_json::json!({
            "new_device_id": made_up, "new_device_name": "x", "introducer_device_id": b.device_id() })).await;
        assert!(said.contains("certificate"), "{said}");
        assert!(a.row_of(&made_up).await.is_none());
    });
}

/// R2: "I removed you" is said by the device itself, and a removal passed along names
/// one of the person's own synced devices: not this device, and not a friend's.
#[test]
fn r2_a_removal_notice_is_the_sender_s_own_and_reaches_only_synced_devices() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        let d = Peer::spawn("laptop").await;
        b.pair_with(&a).await;
        d.pair_with(&a).await;
        let friend = Peer::spawn("friend").await;
        friend.link_with(&a).await;
        let synced = |id: String| { let a = &a; async move { a.row_of(&id).await.map(|r| r.0) } };

        let (_, said) = b.ask_synced(&a, "/api/zynksync/notify-unsynced", serde_json::json!({ "removed_device_id": d.device_id() })).await;
        assert!(said.contains("not the device that sent this"), "{said}");
        assert_eq!(synced(d.device_id()).await, Some(1), "one device removed another by using its name");

        b.ask_synced(&a, "/api/zynksync/notify-unsynced", serde_json::json!({ "removed_device_id": b.device_id(), "cascade_device_id": friend.device_id() })).await;
        assert_eq!(a.held_certificate_of(&friend).await.as_deref(), Some(friend.svc.transport.cert_der.as_slice()), "a friend's certificate was cleared");
        let r = friend.ask_linked(&a, "directories", serde_json::json!({})).await.expect("the friend still reaches the desktop");
        assert_eq!(r.status().as_u16(), 200);

        b.ask_synced(&a, "/api/zynksync/notify-unsynced", serde_json::json!({ "removed_device_id": b.device_id(), "cascade_device_id": a.device_id() })).await;
        assert!(a.row_of(&a.device_id()).await.is_some(), "the desktop removed its own row at a paired device's word");

        // What the route is for still works: one of the person's devices passes on a removal.
        b.ask_synced(&a, "/api/zynksync/notify-unsynced", serde_json::json!({ "removed_device_id": b.device_id(), "cascade_device_id": d.device_id() })).await;
        assert_ne!(synced(d.device_id()).await, Some(1), "a removal passed along by one's own device was not carried out");
        assert_eq!(synced(b.device_id()).await, Some(1));
    });
}

/// R3: a request that says which device it is from is from that device. A pull in
/// another device's name moved that device's place in the queue.
#[test]
fn r3_a_paired_device_cannot_speak_in_another_s_name() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        let d = Peer::spawn("laptop").await;
        b.pair_with(&a).await;
        d.pair_with(&a).await;
        let client = b.svc.get_http_client().await;
        let url = format!("https://127.0.0.1:{}/api/zynksync/outbox/pull", a.port);
        let r = client.post(&url).header("x-device-id", d.device_id()).json(&serde_json::json!({})).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 403, "a pull in the laptop's name was served to the phone");
        let r = client.post(&url).header("x-device-id", b.device_id()).json(&serde_json::json!({})).send().await.unwrap();
        assert!(r.status().is_success(), "{}", r.status());

        // Presence: the phone says goodbye, and it is the phone that goes offline.
        sqlx::query("UPDATE zynk_devices SET last_seen_at = datetime('now')").execute(&a.pool).await.unwrap();
        b.ask_synced(&a, "/api/presence/goodbye", serde_json::json!({ "device_id": d.device_id() })).await;
        let gone = |id: String| { let a = &a; async move {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM zynk_devices WHERE device_id = ? AND last_seen_at LIKE '1970%'")
                .bind(id).fetch_one(&a.pool).await.unwrap() } };
        assert_eq!((gone(d.device_id()).await, gone(b.device_id()).await), (0, 1), "a goodbye in the laptop's name took the laptop offline");

        // A chat message is from the device that delivers it.
        let (_, said) = b.ask_synced(&a, "/api/zchat/deliver", serde_json::json!([{
            "id": uuid::Uuid::new_v4().to_string(), "from_device_id": d.device_id(), "to_device_id": a.device_id(),
            "message_text": "hello", "sent_at": chrono::Utc::now().to_rfc3339(), "user_id": a.user_id() }])).await;
        assert!(said.contains("from the device that sends it"), "{said}");
        let kept: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM zchat_messages").fetch_one(&a.pool).await.unwrap();
        assert_eq!(kept, 0);
    });
}

/// R4: a device that is both synced and linked is removed from sync, and the link
/// still works both ways. Until 2026-12-11 the removal cleared the certificate the
/// link is recognised by, on both devices.
#[test]
fn r4_removing_a_device_from_sync_leaves_its_file_sharing_link_working() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let code = a.show_link_code().await;
        b.try_link(&a, &code).await.expect("a synced device links");

        a.svc.expel_device(&b.device_id()).await.expect("removed from sync");
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;

        let (synced, held) = a.row_of(&b.device_id()).await.expect("the linked device's row is kept");
        assert_eq!(synced, 0);
        assert_eq!(held.as_deref(), Some(b.svc.transport.cert_der.as_slice()), "the certificate the link is recognised by was cleared");
        let r = b.ask_linked(&a, "directories", serde_json::json!({})).await.expect("the phone still reaches the desktop for files");
        assert_eq!(r.status().as_u16(), 200, "{}", r.text().await.unwrap_or_default());
        let r = a.ask_linked(&b, "directories", serde_json::json!({})).await.expect("and the desktop the phone");
        assert_eq!(r.status().as_u16(), 200, "{}", r.text().await.unwrap_or_default());
        // And sync is shut: the certificate alone no longer opens a sync route.
        let me = crate::zynklink::LinkIdentity::of(&b.svc.transport);
        let (client, base) = crate::zynklink::client_for(&b.pool, &me, &a.device_id(), std::time::Duration::from_secs(5)).await.unwrap();
        let r = client.post(format!("{base}/api/zynksync/outbox/pull")).json(&serde_json::json!({})).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 401, "a device removed from sync still got into a sync route");
    });
}

/// The devices this one lists as sync partners.
async fn partners(p: &Peer) -> usize { p.device_rows().await.iter().filter(|r| r.3 == 1).count() }
async fn waiting_removals(p: &Peer, told: &Peer, removed: &Peer) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM zynk_pending_removals WHERE target_peer_id = ? AND cascade_device_id = ?")
        .bind(told.device_id()).bind(removed.device_id()).fetch_one(&p.pool).await.unwrap()
}

/// R6: a device removed on one device is out of the whole network, and its own list says
/// so. Matt, 2026-12-19: he removed the OnePlus on the desktop; the Pixel and the laptop
/// dropped it and refused it, and the OnePlus went on listing both as connected.
#[test]
fn r6_a_removed_device_lists_no_devices_and_a_device_that_left_is_one_device_gone() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        let d = Peer::spawn("laptop").await;
        b.pair_with(&a).await;
        d.pair_with(&a).await;
        assert_eq!(partners(&b).await, 2, "the phone lists the desktop and the laptop");

        a.svc.expel_device(&b.device_id()).await.expect("removed");
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        assert_ne!(a.row_of(&b.device_id()).await.map(|r| r.0), Some(1), "the desktop still syncs with the phone");
        assert_ne!(d.row_of(&b.device_id()).await.map(|r| r.0), Some(1), "the laptop was not told to drop the phone");
        assert_eq!(partners(&b).await, 0, "the removed phone still lists devices that refuse it");
        assert!(b.svc.get_peers().await.iter().all(|p| !p.paired), "and still holds them as partners in memory");
        // The two that remain are as they were.
        assert_eq!((partners(&a).await, partners(&d).await), (1, 1));

        // A device that leaves by itself says "remove me" and names nobody: one device gone.
        let c = Peer::spawn("tablet").await;
        c.pair_with(&a).await;
        assert_eq!(partners(&a).await, 2);
        c.ask_synced(&a, "/api/zynksync/notify-unsynced", serde_json::json!({ "removed_device_id": c.device_id() })).await;
        assert_eq!(partners(&a).await, 1, "a device that left took another with it");
        assert_eq!(a.row_of(&d.device_id()).await.map(|r| r.0), Some(1));

        // A notice that names another device than this one is left alone, as before.
        d.ask_synced(&a, "/api/zynksync/notify-unsynced", serde_json::json!({ "removed_device_id": d.device_id(), "target_device_id": b.device_id() })).await;
        assert_eq!(a.row_of(&d.device_id()).await.map(|r| r.0), Some(1), "a notice meant for another device removed the sender");
    });
}

/// R7: a device that is off when another is removed is told when it is next heard from.
/// The table and the delivery were there since July 2026, and from 2026-07-24 nothing
/// wrote to the table: the device that was off went on syncing with the removed one.
#[test]
fn r7_a_device_that_was_off_when_another_was_removed_is_told_when_it_is_back() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        let d = Peer::spawn("laptop").await;
        b.pair_with(&a).await;
        d.pair_with(&a).await;
        // The laptop is off: the desktop holds an address for it where nothing answers.
        let real: i64 = sqlx::query_scalar("SELECT port FROM zynk_devices WHERE device_id = ?").bind(d.device_id()).fetch_one(&a.pool).await.unwrap();
        sqlx::query("UPDATE zynk_devices SET port = 1 WHERE device_id = ?").bind(d.device_id()).execute(&a.pool).await.unwrap();

        a.svc.expel_device(&b.device_id()).await.expect("removed");
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        assert_eq!(waiting_removals(&a, &d, &b).await, 1, "nothing waits for the laptop");
        assert_eq!(d.row_of(&b.device_id()).await.map(|r| r.0), Some(1), "the laptop cannot have heard yet");

        // The laptop is back, and the desktop's heartbeat reaches it.
        sqlx::query("UPDATE zynk_devices SET port = ? WHERE device_id = ?").bind(real).bind(d.device_id()).execute(&a.pool).await.unwrap();
        a.svc.load_devices().await.expect("reload");
        a.svc.flush_pending_removals_for_peer(&d.device_id(), "127.0.0.1").await;
        assert_ne!(d.row_of(&b.device_id()).await.map(|r| r.0), Some(1), "the laptop still syncs with the removed phone");
        assert_eq!(waiting_removals(&a, &d, &b).await, 0, "a delivered notice is not kept");
    });
}

/// R8: a removal notice from before a device was paired again is dropped, not delivered.
#[test]
fn r8_a_device_paired_again_is_not_removed_by_a_notice_from_before() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        let d = Peer::spawn("laptop").await;
        b.pair_with(&a).await;
        d.pair_with(&a).await;
        let real: i64 = sqlx::query_scalar("SELECT port FROM zynk_devices WHERE device_id = ?").bind(d.device_id()).fetch_one(&a.pool).await.unwrap();
        sqlx::query("UPDATE zynk_devices SET port = 1 WHERE device_id = ?").bind(d.device_id()).execute(&a.pool).await.unwrap();
        a.svc.expel_device(&b.device_id()).await.expect("removed");
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        assert_eq!(waiting_removals(&a, &d, &b).await, 1);

        // The phone is paired with the desktop again while the laptop is still off.
        b.pair_with(&a).await;
        assert_eq!(a.row_of(&b.device_id()).await.map(|r| r.0), Some(1));

        sqlx::query("UPDATE zynk_devices SET port = ? WHERE device_id = ?").bind(real).bind(d.device_id()).execute(&a.pool).await.unwrap();
        a.svc.load_devices().await.expect("reload");
        a.svc.flush_pending_removals_for_peer(&d.device_id(), "127.0.0.1").await;
        assert_eq!(d.row_of(&b.device_id()).await.map(|r| r.0), Some(1), "a device paired again was removed by a notice from before");
        assert_eq!(waiting_removals(&a, &d, &b).await, 0, "the old notice is still waiting");

        // And a device removed for good is no longer waited for.
        sqlx::query("UPDATE zynk_devices SET port = 1 WHERE device_id = ?").bind(d.device_id()).execute(&a.pool).await.unwrap();
        a.svc.expel_device(&b.device_id()).await.expect("removed again");
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        assert_eq!(waiting_removals(&a, &d, &b).await, 1);
        a.svc.expel_device(&d.device_id()).await.expect("the laptop is removed too");
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        assert_eq!(waiting_removals(&a, &d, &b).await, 0, "a notice waits for a device that is no sync partner");
    });
}

/// R5: a linked device sees the folders this device shares for reading, by name and
/// not by where they are; nothing from a row that is not this device's; nothing while
/// the person here has paused the link.
#[test]
fn r5_a_linked_device_gets_only_what_is_shared_for_reading_and_nothing_while_paused() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let friend = Peer::spawn("friend").await;
        friend.link_with(&a).await;
        let folder = a.dir.join("shared for the friend");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("note.txt"), b"hello").unwrap();
        let shared = crate::zynklink::share_directory(&a.pool, &a.device_id(), crate::zynklink::ShareDirectoryRequest {
            local_path: folder.to_string_lossy().to_string(), share_name: "For the friend".into(), is_readable: true, is_writable: false }).await.unwrap();
        let share_id = shared.share_id.expect("shared");
        let status = |path: &'static str, body: serde_json::Value| { let (friend, a) = (&friend, &a); async move {
            let r = friend.ask_linked(a, path, body).await.unwrap();
            (r.status().as_u16(), r.text().await.unwrap_or_default()) } };

        let (code, listed) = status("directories", serde_json::json!({})).await;
        assert_eq!(code, 200);
        assert!(listed.contains("For the friend"), "{listed}");
        assert!(!listed.contains("shared for the friend") && !listed.contains(&a.dir.to_string_lossy().to_string()), "where the folder is on this device was sent: {listed}");
        let (code, files) = status("files", serde_json::json!({ "share_id": share_id })).await;
        assert_eq!(code, 200);
        assert!(files.contains("note.txt"), "{files}");
        assert_eq!(status("download", serde_json::json!({ "share_id": share_id, "relative_path": "note.txt" })).await.0, 200);

        // Paused here: nothing is served, and it comes back when the pause ends.
        crate::zynklink::set_link_paused(&friend.device_id(), true).await;
        for (path, body) in [("directories", serde_json::json!({})), ("files", serde_json::json!({ "share_id": share_id })),
                             ("download", serde_json::json!({ "share_id": share_id, "relative_path": "note.txt" }))] {
            assert_eq!(status(path, body).await.0, 403, "{path} was served over a paused link");
        }
        crate::zynklink::set_link_paused(&friend.device_id(), false).await;
        assert_eq!(status("files", serde_json::json!({ "share_id": share_id })).await.0, 200);

        // A row that is not this device's: neither listed nor served.
        sqlx::query("UPDATE zynk_linked_directories SET device_id = ? WHERE id = ?").bind(friend.device_id()).bind(share_id).execute(&a.pool).await.unwrap();
        assert_eq!(status("files", serde_json::json!({ "share_id": share_id })).await.0, 404);
        assert_eq!(status("download", serde_json::json!({ "share_id": share_id, "relative_path": "note.txt" })).await.0, 404);
        // No longer shared for reading.
        sqlx::query("UPDATE zynk_linked_directories SET device_id = ?, is_readable = 0 WHERE id = ?").bind(a.device_id()).bind(share_id).execute(&a.pool).await.unwrap();
        assert_eq!(status("files", serde_json::json!({ "share_id": share_id })).await.0, 404);
        assert!(!status("directories", serde_json::json!({})).await.1.contains("For the friend"));
    });
}

/// R6: a pairing needs the joining device's certificate, and nobody joins as this device.
#[test]
fn r6_a_pairing_without_a_certificate_or_in_this_device_s_name_pairs_nobody() {
    use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        for (said, id) in [
            (serde_json::json!({ "client_device_id": "no-certificate", "client_device_name": "Stranger" }), "no-certificate".to_string()),
            (serde_json::json!({ "client_device_id": a.device_id(), "client_device_name": "Stranger", "client_cert_der": B64.encode(b"a certificate") }), a.device_id()),
        ] {
            let code = a.svc.generate_pairing_code().await.expect("code");
            let run = begin_pairing(&a, &code).await.expect("a run begins");
            stranger().post(format!("https://127.0.0.1:{}/api/zynksync/pair/finish", a.port))
                .json(&serde_json::json!({ "run": run.id, "sealed": B64.encode(run.sealer.seal(said.to_string().as_bytes()).unwrap()) }))
                .send().await.expect("the open route answers");
            let synced = a.row_of(&id).await.map(|r| r.0).unwrap_or(0);
            assert_eq!(synced, 0, "a device was paired as {id}");
        }
    });
}

// ---------------------------------------------------------------------------
// K. Which of the two devices shows the code, and a device that is off at a pairing
//    (KI-237, 2026-12-20).
// ---------------------------------------------------------------------------

/// Waits, ten seconds at most, until the devices list these numbers of sync partners. A
/// removal reaches the other devices in the background, and a fixed wait was too short
/// once on a busy machine (2026-12-20: the removed phone still listed two after 1.2 s).
/// The test's own check follows and says what was wrong if the numbers never came.
async fn partners_become(devices: &[&Peer], want: &[usize]) {
    for _ in 0..100 {
        let mut now = Vec::with_capacity(devices.len());
        for d in devices { now.push(partners(d).await); }
        if now == want { return; }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}
async fn waiting_introductions(p: &Peer, told: &Peer, new: &Peer) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM zynk_pending_introductions WHERE target_peer_id = ? AND new_device_id = ?")
        .bind(told.device_id()).bind(new.device_id()).fetch_one(&p.pool).await.unwrap()
}
/// `of` is off as far as `p` can tell: `p` holds an address for it where nothing answers.
async fn seems_off(p: &Peer, of: &Peer) {
    sqlx::query("UPDATE zynk_devices SET port = 1 WHERE device_id = ?").bind(of.device_id()).execute(&p.pool).await.unwrap();
    p.svc.load_devices().await.expect("reload");
}
async fn is_back(p: &Peer, of: &Peer) {
    sqlx::query("UPDATE zynk_devices SET port = ? WHERE device_id = ?").bind(of.port as i64).bind(of.device_id()).execute(&p.pool).await.unwrap();
    p.svc.load_devices().await.expect("reload");
}
async fn listed(p: &Peer, of: &Peer) -> crate::transport::PeerDevice {
    p.svc.get_peers().await.into_iter().find(|d| d.device_id == of.device_id())
        .unwrap_or_else(|| panic!("{} does not list {}", p.name, of.name))
}

/// K1: the code is shown on the device outside the network and typed on a device inside.
/// Matt, 19 December 2026: the OnePlus showed the code and the Pixel typed it. The two
/// synced; the desktop refused the OnePlus every half minute, and the OnePlus listed the
/// desktop as connected.
#[test]
fn k1_a_code_shown_outside_the_network_and_typed_inside_joins_the_whole_network() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("pixel").await;
        let d = Peer::spawn("laptop").await;
        b.pair_with(&a).await;
        d.pair_with(&a).await;
        let n = Peer::spawn("oneplus").await;
        b.pair_with(&n).await;

        for member in [&a, &d] {
            let row = member.row_of(&n.device_id()).await;
            assert_eq!(row.as_ref().map(|r| r.0), Some(1), "the {} was not told of the new device", member.name);
            assert!(row.and_then(|r| r.1).map_or(false, |c| !c.is_empty()), "the {} holds no certificate for it", member.name);
            assert_eq!(waiting_introductions(&b, member, &n).await, 0, "a notice that arrived is still waiting");
        }
        assert_eq!(partners(&n).await, 3, "the new device lists the three it joined");
        assert_eq!((partners(&a).await, partners(&b).await, partners(&d).await), (3, 3, 3));

        // The devices that took no part in the pairing sync with the new one, both ways.
        n.add_memory("The spare key hangs behind the fuse box").await;
        a.sync_with(&n).await;
        assert!(a.memory_contents().await.iter().any(|m| m.contains("fuse box")), "the desktop pulled from the new device");
        d.add_memory("The ladder is lent to the neighbors").await;
        n.sync_with(&d).await;
        assert!(n.memory_contents().await.iter().any(|m| m.contains("ladder")), "the new device pulled from the laptop");
        // And each accepts the other's heartbeat, which is what the panel's "Online" is.
        assert!(n.svc.heartbeat_once(&listed(&n, &a).await).await, "the desktop refuses the new device");
        assert!(a.svc.heartbeat_once(&listed(&a, &n).await).await, "the new device refuses the desktop");
    });
}

/// K2: a device that is off while another joins is told when it is next heard from,
/// whichever side of the pairing its partner was on.
#[test]
fn k2_a_device_that_was_off_at_a_pairing_is_told_when_it_is_back() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("pixel").await;
        let d = Peer::spawn("laptop").await;
        b.pair_with(&a).await;
        d.pair_with(&a).await;
        seems_off(&b, &d).await;

        let n = Peer::spawn("oneplus").await;
        b.pair_with(&n).await;
        assert_eq!(a.row_of(&n.device_id()).await.map(|r| r.0), Some(1), "the desktop, which was on, was told at once");
        assert_eq!(d.row_of(&n.device_id()).await.map(|r| r.0), None, "the laptop cannot have heard yet");
        assert_eq!(waiting_introductions(&b, &d, &n).await, 1, "nothing waits for the laptop");

        // The laptop is back: the pixel's heartbeat reaches it, and the notice with it.
        is_back(&b, &d).await;
        assert!(b.svc.heartbeat_once(&listed(&b, &d).await).await, "the laptop did not accept the heartbeat");
        assert_eq!(d.row_of(&n.device_id()).await.map(|r| r.0), Some(1), "the laptop was not told of the new device");
        assert_eq!(waiting_introductions(&b, &d, &n).await, 0, "a delivered notice is not kept");
        n.add_memory("The bike pump is in the shed").await;
        d.sync_with(&n).await;
        assert!(d.memory_contents().await.iter().any(|m| m.contains("bike pump")), "the laptop pulled from the new device");

        // The same when the code is shown inside the network: the desktop shows it, a
        // tablet types it, and the laptop is off as far as the desktop can tell.
        seems_off(&a, &d).await;
        let t = Peer::spawn("tablet").await;
        t.pair_with(&a).await;
        assert_eq!(waiting_introductions(&a, &d, &t).await, 1, "the showing side kept nothing for the laptop");
        is_back(&a, &d).await;
        a.svc.flush_pending_introductions_for_peer(&d.device_id()).await;
        assert_eq!(d.row_of(&t.device_id()).await.map(|r| r.0), Some(1), "the laptop was not told of the tablet");
        assert_eq!(waiting_introductions(&a, &d, &t).await, 0);
    });
}

/// K3: a notice that waits is crossed off when its device is removed here, and is never sent.
#[test]
fn k3_a_device_removed_before_its_introduction_arrived_is_not_introduced() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("pixel").await;
        let d = Peer::spawn("laptop").await;
        b.pair_with(&a).await;
        d.pair_with(&a).await;
        seems_off(&b, &d).await;
        let n = Peer::spawn("oneplus").await;
        b.pair_with(&n).await;
        assert_eq!(waiting_introductions(&b, &d, &n).await, 1);

        b.svc.expel_device(&n.device_id()).await.expect("removed");
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        assert_eq!(waiting_introductions(&b, &d, &n).await, 0, "a notice about a removed device still waits");
        is_back(&b, &d).await;
        b.svc.flush_pending_introductions_for_peer(&d.device_id()).await;
        assert_eq!(d.row_of(&n.device_id()).await.map(|r| r.0), None, "a removed device was introduced");
    });
}

/// K4: a notice that waited on a device which has not heard of a removal is refused by a
/// device which has. Once the removed device is paired again by hand, the notice of that
/// pairing is taken.
#[test]
fn k4_a_notice_from_before_a_removal_is_refused_and_one_from_after_is_taken() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("pixel").await;
        let d = Peer::spawn("laptop").await;
        b.pair_with(&a).await;
        d.pair_with(&a).await;
        // The laptop is off as far as the pixel can tell; the pixel pairs the new phone.
        seems_off(&b, &d).await;
        let n = Peer::spawn("oneplus").await;
        b.pair_with(&n).await;
        assert_eq!(waiting_introductions(&b, &d, &n).await, 1);

        // The desktop removes the new phone. The laptop hears of it; the pixel is out of
        // the desktop's reach and does not.
        seems_off(&a, &b).await;
        a.svc.expel_device(&n.device_id()).await.expect("removed");
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        assert_eq!(b.row_of(&n.device_id()).await.map(|r| r.0), Some(1), "the pixel cannot have heard of the removal");
        let noted: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM zynk_removed_devices WHERE device_id = ?")
            .bind(n.device_id()).fetch_one(&d.pool).await.unwrap();
        assert_eq!(noted, 1, "the laptop did not note the removal of a device it never synced with");

        // The pixel reaches the laptop and delivers what it kept: refused, and not kept on.
        is_back(&b, &d).await;
        b.svc.flush_pending_introductions_for_peer(&d.device_id()).await;
        assert_ne!(d.row_of(&n.device_id()).await.map(|r| r.0), Some(1), "a removed device came back by a notice from before its removal");
        assert_eq!(waiting_introductions(&b, &d, &n).await, 0, "a refused notice is still waiting");

        // The phone is paired again by hand, the laptop again out of the pixel's reach.
        seems_off(&b, &d).await;
        b.pair_with(&n).await;
        assert_eq!(waiting_introductions(&b, &d, &n).await, 1);
        is_back(&b, &d).await;
        b.svc.flush_pending_introductions_for_peer(&d.device_id()).await;
        assert_eq!(d.row_of(&n.device_id()).await.map(|r| r.0), Some(1), "a device paired again after its removal was refused");
    });
}

/// K5: a device that refuses this one is not listed as online. Until 2026-12-20 any
/// answer to a heartbeat counted, a refusal too: Matt's OnePlus showed the desktop as
/// connected while the desktop refused its every sync.
#[test]
fn k5_a_device_that_refuses_this_one_is_not_listed_as_online() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let desktop = listed(&b, &a).await;
        // The desktop does not count the phone as a partner, and the phone has not heard.
        sqlx::query("UPDATE zynk_devices SET sync_paired = 0 WHERE device_id = ?").bind(b.device_id()).execute(&a.pool).await.unwrap();
        assert!(!b.svc.heartbeat_once(&desktop).await, "a refused heartbeat counted as accepted");
        assert!(b.svc.get_peers().await.iter().all(|p| !p.is_online), "a device that refuses this one is listed as online");

        sqlx::query("UPDATE zynk_devices SET sync_paired = 1 WHERE device_id = ?").bind(b.device_id()).execute(&a.pool).await.unwrap();
        assert!(b.svc.heartbeat_once(&desktop).await, "an accepted heartbeat did not count");
        assert!(listed(&b, &a).await.is_online, "a device that accepts this one is not listed as online");
    });
}

/// K6: Matt's case of 19 December in full. A phone is removed from a network of four on
/// the desktop; later it shows a code and another phone of the network types it.
#[test]
fn k6_a_removed_device_joins_again_by_a_code_it_shows_itself() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("pixel").await;
        let d = Peer::spawn("laptop").await;
        let n = Peer::spawn("oneplus").await;
        b.pair_with(&a).await;
        d.pair_with(&a).await;
        n.pair_with(&a).await;
        assert_eq!((partners(&a).await, partners(&b).await, partners(&d).await, partners(&n).await), (3, 3, 3, 3));

        a.svc.expel_device(&n.device_id()).await.expect("removed");
        partners_become(&[&a, &b, &d, &n], &[2, 2, 2, 0]).await;
        assert_eq!((partners(&a).await, partners(&b).await, partners(&d).await, partners(&n).await), (2, 2, 2, 0));

        // The three that stayed noted the phone as removed; the phone, which was the one
        // removed, noted nobody.
        let noted = |p: &Peer| { let pool = p.pool.clone(); async move {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM zynk_removed_devices").fetch_one(&pool).await.unwrap() } };
        assert_eq!((noted(&a).await, noted(&b).await, noted(&d).await, noted(&n).await), (1, 1, 1, 0));

        b.pair_with(&n).await;
        assert_eq!((partners(&a).await, partners(&b).await, partners(&d).await, partners(&n).await), (3, 3, 3, 3),
            "after a code shown on the removed phone and typed on the pixel");
        assert_eq!((noted(&a).await, noted(&b).await, noted(&d).await), (0, 0, 0), "a device paired again is still noted as removed");
        n.add_memory("The spare light bulbs are on the top shelf").await;
        a.sync_with(&n).await;
        assert!(a.memory_contents().await.iter().any(|m| m.contains("top shelf")), "the desktop pulled from the phone");
        assert!(n.svc.heartbeat_once(&listed(&n, &d).await).await, "the laptop refuses the phone");
    });
}

/// The time rule behind K4, by itself.
#[test]
fn k7_a_notice_is_older_than_a_removal_when_its_time_is_not_later() {
    use crate::zynksync::notice_predates_removal as older;
    assert!(older("2026-12-20T10:00:00.000Z", "2026-12-20T10:00:00.001Z"));
    assert!(older("2026-12-20T10:00:00.000Z", "2026-12-20T10:00:00.000Z"), "the same moment counts as before");
    assert!(!older("2026-12-20T10:00:00.002Z", "2026-12-20T10:00:00.001Z"));
    assert!(!older("2026-12-21T00:00:00.000Z", "2026-12-20T23:59:59.999Z"));
    assert!(older("yesterday", "2026-12-20T10:00:00.000Z"), "a time that cannot be read lets the removal stand");
    assert!(older("2026-12-20T10:00:00.000Z", ""));
}

/// K9: a device that was off when it was removed never heard of it and still lists
/// everyone. Back on, it types a code that a device of the network shows. The device
/// that shows the code tells all its own partners of it. Until 2026-12-20 it left out
/// every partner the joining device named as already its own, so the others were never
/// told and went on refusing it.
#[test]
fn k9_a_device_removed_while_it_was_off_joins_again_by_typing_a_code() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("pixel").await;
        let d = Peer::spawn("laptop").await;
        let n = Peer::spawn("oneplus").await;
        b.pair_with(&a).await;
        d.pair_with(&a).await;
        n.pair_with(&a).await;
        assert_eq!((partners(&a).await, partners(&b).await, partners(&d).await, partners(&n).await), (3, 3, 3, 3));

        seems_off(&a, &n).await;
        a.svc.expel_device(&n.device_id()).await.expect("removed");
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        partners_become(&[&a, &b, &d, &n], &[2, 2, 2, 3]).await;
        assert_eq!((partners(&a).await, partners(&b).await, partners(&d).await, partners(&n).await), (2, 2, 2, 3),
            "the phone that was off still lists all three");
        assert!(!n.svc.heartbeat_once(&listed(&n, &a).await).await, "the desktop still accepts the removed phone");

        n.pair_with(&b).await;
        assert_eq!((partners(&a).await, partners(&b).await, partners(&d).await, partners(&n).await), (3, 3, 3, 3),
            "after a code shown on the pixel and typed on the phone");
        for member in [&a, &d] {
            assert_eq!(waiting_introductions(&b, member, &n).await, 0, "a notice that arrived is still waiting");
            assert!(n.svc.heartbeat_once(&listed(&n, member).await).await, "the {} refuses the phone", member.name);
            assert!(member.svc.heartbeat_once(&listed(member, &n).await).await, "the phone refuses the {}", member.name);
        }
        let noted = |p: &Peer| { let pool = p.pool.clone(); async move {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM zynk_removed_devices").fetch_one(&pool).await.unwrap() } };
        assert_eq!((noted(&a).await, noted(&b).await, noted(&d).await), (0, 0, 0), "a device paired again is still noted as removed");
        n.add_memory("The stapler is in the left drawer").await;
        d.sync_with(&n).await;
        assert!(d.memory_contents().await.iter().any(|m| m.contains("left drawer")), "the laptop pulled from the phone");
    });
}

/// K10: one device of the network has dropped a phone and the others have not; the phone
/// lists them all. Matt's devices on the morning of 20 December 2026, left so by the
/// fault of K1: the desktop refused the OnePlus, which listed the desktop. The phone
/// types a code that a device other than the desktop shows, and the desktop is told.
#[test]
fn k10_a_phone_that_one_device_dropped_is_taken_back_when_it_types_another_devices_code() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("pixel").await;
        let d = Peer::spawn("laptop").await;
        let n = Peer::spawn("oneplus").await;
        b.pair_with(&a).await;
        d.pair_with(&a).await;
        n.pair_with(&a).await;
        a.svc.clear_sync_data_db_only(&n.device_id()).await.expect("dropped on the desktop alone");
        a.svc.load_devices().await.expect("reload");
        assert_eq!((partners(&a).await, partners(&b).await, partners(&d).await, partners(&n).await), (2, 3, 3, 3));

        n.pair_with(&b).await;
        assert_eq!((partners(&a).await, partners(&b).await, partners(&d).await, partners(&n).await), (3, 3, 3, 3),
            "after a code shown on the pixel and typed on the phone");
        assert_eq!((waiting_introductions(&b, &a, &n).await, waiting_introductions(&b, &d, &n).await), (0, 0));
        assert!(n.svc.heartbeat_once(&listed(&n, &a).await).await, "the desktop refuses the phone");
        assert!(a.svc.heartbeat_once(&listed(&a, &n).await).await, "the phone refuses the desktop");
    });
}

/// K8, not yet so (KI-237, what is left): two networks of two devices each are joined
/// by one pairing. Each of the two devices that paired lists all three others; the two
/// that took no part do not hear of each other, because a device is told only of the
/// device that was paired by hand, not of that device's own partners.
#[test]
#[ignore = "KI-237: joining two networks does not introduce the far devices to each other"]
fn k8_joining_two_networks_introduces_every_device_to_every_other() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("laptop").await;
        b.pair_with(&a).await;
        let c = Peer::spawn("pixel").await;
        let e = Peer::spawn("oneplus").await;
        e.pair_with(&c).await;

        c.pair_with(&a).await;
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        assert_eq!((partners(&a).await, partners(&c).await), (3, 3), "the two that paired list everyone");
        assert_eq!(b.row_of(&c.device_id()).await.map(|r| r.0), Some(1), "the laptop was told of the pixel");
        assert_eq!(e.row_of(&a.device_id()).await.map(|r| r.0), Some(1), "the oneplus was told of the desktop");
        assert_eq!(b.row_of(&e.device_id()).await.map(|r| r.0), Some(1), "the laptop was not told of the oneplus");
        assert_eq!(e.row_of(&b.device_id()).await.map(|r| r.0), Some(1), "the oneplus was not told of the laptop");
    });
}

// ---------------------------------------------------------------------------
// K11 to K13. Leaving and joining again (KI-240, found on a real phone 2026-12-20).
// The screen does a pairing in two steps: the pairing itself, and then, once the
// person has answered the question about the shared identity, the move to the
// host's user id. Sync runs in between. `pair_with` above does both at once, which
// is why no test saw what happens in the gap.
// ---------------------------------------------------------------------------
impl Peer {
    /// The first step: the code is typed and the two devices are paired. Returns the
    /// host's user id, which the screen then asks about.
    async fn pair_only(&self, host: &Peer) -> String {
        let code = host.svc.generate_pairing_code().await.expect("pairing code");
        let peer = self.svc.add_device(&host.addr(), &code).await.expect("add_device");
        self.svc.rebuild_http_client().await.expect("rebuild client");
        host.svc.load_devices().await.expect("host reloads devices");
        peer.user_id.expect("the host says who it is")
    }

    /// The second step, after Continue: the screen's `migrate_user_memories`, then
    /// `set_user_identity`, which has the service move the rest.
    async fn adopt_like_the_screen(&self, host_user_id: &str) {
        sqlx::query("UPDATE memories SET user_id = ? WHERE user_id = ?")
            .bind(host_user_id).bind(self.user_id()).execute(&self.pool).await.unwrap();
        self.svc.adopt_user_id(host_user_id).await.expect("adopt user id");
    }

    /// Leaves the network and waits until `other` has dropped this device.
    async fn leave_and_be_forgotten_by(&self, other: &Peer) {
        self.svc.leave_sync_network().await.expect("leaves");
        for _ in 0..60 {
            if !other.svc.get_peers().await.iter().any(|p| p.device_id == self.device_id()) { break; }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    }
}

/// The sequence of 2026-12-20. A phone left the network under a build that moved only
/// its memories to its new private id, so its conversations stayed under the network's
/// id. It typed the desktop's code again, and the desktop asked it for everything while
/// the question about the shared identity was still on the phone's screen. The phone
/// handed over what stood under its private id, memories and no conversation, and
/// counted the desktop as served. What it had written while cut off never arrived.
#[test]
fn k11_a_device_that_left_and_joins_again_sends_its_conversations_too() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let n = Peer::spawn("oneplus").await;
        n.pair_with(&a).await;
        n.add_memory("The spare light bulbs are on the top shelf").await;
        n.sync_with(&a).await;
        a.sync_with(&n).await;
        let network_id = a.user_id();
        assert_eq!(n.user_id(), network_id);

        // Written on the phone and not sent before it leaves.
        for i in 0..2 {
            crate::conversation_history::log_exchange(&n.pool, "thread-cut-off", &network_id, &format!("question {}", i), &format!("answer {}", i), "anthropic", "guardian", true, "typed").await.unwrap();
        }
        // Leaving as the build before the fix did it: a new private id, memories only.
        n.leave_and_be_forgotten_by(&a).await;
        let private_id = uuid::Uuid::new_v4().to_string();
        sqlx::query("UPDATE memories SET user_id = ? WHERE user_id = ?").bind(&private_id).bind(&network_id).execute(&n.pool).await.unwrap();
        n.svc.set_user_id(&private_id);

        // The code is typed again, and the desktop syncs before the question is answered.
        let host_id = n.pair_only(&a).await;
        assert_eq!(host_id, network_id);
        a.sync_with(&n).await;
        n.adopt_like_the_screen(&host_id).await;
        for _ in 0..3 { n.sync_with(&a).await; a.sync_with(&n).await; }

        assert_eq!(thread_counts(&a, "thread-cut-off").await, (1, 4), "the desktop never got the conversation the phone wrote while it was cut off");
        assert_eq!(a.memory_contents().await, vec!["The spare light bulbs are on the top shelf".to_string()]);
        assert_eq!(n.memory_contents().await, vec!["The spare light bulbs are on the top shelf".to_string()]);
    });
}

/// Leaving as the app does it since the fix: the service moves the conversations with
/// the memories to the device's new private id. History, which lists by user id, still
/// shows them on a device that has left, and everything goes along when it joins again.
#[test]
fn k12_a_device_that_leaves_keeps_its_history_and_brings_it_along_when_it_joins_again() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let n = Peer::spawn("oneplus").await;
        n.pair_with(&a).await;
        let network_id = a.user_id();
        n.add_memory("The gravel for the drive comes on Friday").await;
        crate::conversation_history::log_exchange(&n.pool, "thread-kept", &network_id, "question", "answer", "anthropic", "guardian", true, "typed").await.unwrap();

        n.leave_and_be_forgotten_by(&a).await;
        let private_id = uuid::Uuid::new_v4().to_string();
        n.svc.adopt_user_id(&private_id).await.expect("a private id");
        assert_eq!(n.user_id(), private_id);
        let listed = crate::conversation_history::list_sessions(&n.pool, &private_id, 50, 0).await.unwrap();
        assert_eq!(listed.len(), 1, "History is empty on a device that has left");
        assert_eq!(n.memory_contents().await.len(), 1, "the memory is out of view on a device that has left");

        let host_id = n.pair_only(&a).await;
        a.sync_with(&n).await;
        n.adopt_like_the_screen(&host_id).await;
        for _ in 0..3 { n.sync_with(&a).await; a.sync_with(&n).await; }

        for p in [&a, &n] {
            assert_eq!(thread_counts(p, "thread-kept").await, (1, 2), "{}", p.name);
            assert_eq!(p.memory_contents().await, vec!["The gravel for the drive comes on Friday".to_string()], "{}", p.name);
            assert_eq!(crate::conversation_history::list_sessions(&p.pool, &network_id, 50, 0).await.unwrap().len(), 1, "{}: History under the shared id", p.name);
        }
    });
}

/// A slice of the live tables picked under a user id the device no longer has is not
/// counted when its receipt comes in after the change: the host is not marked as served.
#[test]
fn k13_a_receipt_for_a_slice_picked_under_an_earlier_identity_is_not_counted() {
    rt_test(async {
        let a = Peer::spawn("desktop").await;
        let n = Peer::spawn("oneplus").await;
        n.add_memory("The box of screws is in the left drawer").await;
        let host_id = n.pair_only(&a).await;

        let early = n.svc.prepare_batch_for(&a.device_id(), "desktop", &n.user_id()).await.unwrap().expect("a first slice");
        assert!(early.handout.full.is_some(), "a first contact sends the live tables");
        n.adopt_like_the_screen(&host_id).await;

        let receipt = crate::sync_outbox::OutboxReceipt { through: early.handout.through, applied: early.batch.len(), known_before: None };
        let more = n.svc.acknowledge_batch(&a.device_id(), "desktop", &early.handout, &receipt).await.unwrap();
        assert!(more, "the late receipt ended the send");
        assert_eq!(crate::sync_outbox::cursor_row(&n.pool, &a.device_id()).await.unwrap(), None, "the desktop counts as served by a slice picked under the old id");

        // The next rounds send the live tables under the shared id, and the desktop has the memory.
        for _ in 0..2 { n.sync_with(&a).await; a.sync_with(&n).await; }
        assert_eq!(a.memory_contents().await, vec!["The box of screws is in the left drawer".to_string()]);
        assert!(crate::sync_outbox::cursor_row(&n.pool, &a.device_id()).await.unwrap().is_some(), "the send under the shared id was never finished");
    });
}

/// Matt, 2026-12-21: "go ahead and delete the saved Cloudflare details". A device signed in
/// to Zynk Backup takes the four settings of its earlier storage out of the key file, the
/// run and its own record, and takes none back from a paired device that still holds them.
/// A device that is not signed in keeps them.
#[test]
fn b37_a_device_signed_in_to_zynk_backup_drops_its_own_storage_settings_and_takes_none_back() {
    let _env = crate::chat_harness_tests::hold_env();
    let _alone = alone();
    let data = EnvDir::new();
    rt_test(async {
        use crate::commands::models::{forget_own_storage_when_signed_in, OWN_STORAGE_KEYS};
        std::env::remove_var(crate::commands::zynk_backup::PASS_KEY);
        let a = Peer::spawn("desktop").await;
        let b = Peer::spawn("phone").await;
        b.pair_with(&a).await;
        let rows = |pool: sqlx::SqlitePool| async move {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM sync_secrets WHERE name LIKE 'R2\\_%' ESCAPE '\\'").fetch_one(&pool).await.unwrap()
        };
        for key in OWN_STORAGE_KEYS {
            crate::commands::models::apply_env_key(key, "made-up-for-the-test").unwrap();
            crate::sync_outbox::record_secret(&a.pool, key, "made-up-for-the-test").await.unwrap();
        }
        std::fs::write(data.dir.join("zynkbot").join(".env"), format!("{}MISTRAL_MODEL=kept\n", data.env_file())).unwrap();

        // Not signed in: Backup still goes to that storage, so everything stays.
        assert_eq!(forget_own_storage_when_signed_in(&a.pool).await, 0);
        assert_eq!(rows(a.pool.clone()).await, 4);
        assert!(OWN_STORAGE_KEYS.iter().all(|k| std::env::var(k).is_ok() && data.env_file().contains(&format!("{}=", k))));

        // Signed in: the four leave the file, the run and the record; the rest stays.
        std::env::set_var(crate::commands::zynk_backup::PASS_KEY, "a-pass-made-up-for-the-test");
        assert_eq!(forget_own_storage_when_signed_in(&a.pool).await, 4);
        assert_eq!(rows(a.pool.clone()).await, 0);
        assert!(OWN_STORAGE_KEYS.iter().all(|k| std::env::var(k).is_err()));
        assert!(!data.env_file().contains("R2_") && data.env_file().contains("MISTRAL_MODEL=kept"), "{}", data.env_file().len());
        // A second start finds nothing to do.
        assert_eq!(forget_own_storage_when_signed_in(&a.pool).await, 0);

        // A paired device that still holds them hands them over: none is taken.
        for key in OWN_STORAGE_KEYS {
            crate::sync_outbox::record_secret(&b.pool, key, "still-held-on-the-phone").await.unwrap();
        }
        b.sync_with(&a).await;
        a.sync_with(&b).await;
        assert_eq!(rows(a.pool.clone()).await, 0, "the desktop took the settings back from the phone");
        assert!(OWN_STORAGE_KEYS.iter().all(|k| std::env::var(k).is_err()), "a setting is back in the run");
        assert!(!data.env_file().contains("R2_"), "a setting is back in the key file");

        std::env::remove_var(crate::commands::zynk_backup::PASS_KEY);
        let _ = data;
    });
}

