//! The outbox triggers (migration 0013), step 1 of the ZynkSync rebuild.
//!
//! Every write to memories, conversation_sessions or conversation_messages must queue
//! exactly one sync_outbox row naming the row's sync_id, and applying a peer's changes
//! under sync_suppress must queue nothing. These are contract tests in the sense of
//! docs/TESTING.md: they describe what the database owes the sync layer, so the step 2
//! drain worker can be written against them.
//!
//! Run: `LD_LIBRARY_PATH=$PWD/lib/vosk cargo test --lib sync_outbox`

use sqlx::sqlite::SqlitePoolOptions;
use sqlx::{Row, SqlitePool};

/// One connection only: every `sqlite::memory:` connection is its own database, so a
/// larger pool would scatter these statements across several empty ones.
async fn pool_with_migrations_below(version: i64) -> SqlitePool {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .expect("in-memory DB");
    sqlx::query("PRAGMA foreign_keys=ON").execute(&pool).await.unwrap();
    for m in sqlx::migrate!("./migrations").iter() {
        if m.migration_type.is_down_migration() || m.version >= version {
            continue;
        }
        sqlx::raw_sql(&m.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {}", m.version, e));
    }
    pool
}

async fn pool() -> SqlitePool {
    pool_with_migrations_below(i64::MAX).await
}

async fn apply_0013(pool: &SqlitePool) {
    let m = sqlx::migrate!("./migrations");
    let mig = m.iter().find(|m| m.version == 13).expect("0013 missing");
    sqlx::raw_sql(&mig.sql).execute(pool).await.expect("0013 failed");
}

/// Every queued row, oldest first: (table_name, op, row_sync_id, payload).
async fn outbox(pool: &SqlitePool) -> Vec<(String, String, String, Option<String>)> {
    sqlx::query("SELECT table_name, op, row_sync_id, payload FROM sync_outbox ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
        .iter()
        .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)))
        .collect()
}

async fn sync_id_of(pool: &SqlitePool, table: &str, id: i64) -> String {
    sqlx::query(&format!("SELECT sync_id FROM {} WHERE id = ?", table))
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
        .get::<Option<String>, _>(0)
        .expect("sync_id was never set")
}

async fn add_memory(pool: &SqlitePool, content: &str) -> i64 {
    sqlx::query("INSERT INTO memories (content, namespace) VALUES (?, 'personal')")
        .bind(content)
        .execute(pool)
        .await
        .unwrap()
        .last_insert_rowid()
}

async fn add_session(pool: &SqlitePool, session_id: &str) -> i64 {
    sqlx::query("INSERT INTO conversation_sessions (session_id, user_id, title) VALUES (?, 'u1', 'A thread')")
        .bind(session_id)
        .execute(pool)
        .await
        .unwrap()
        .last_insert_rowid()
}

async fn add_message(pool: &SqlitePool, session_id: &str, content: &str) -> i64 {
    sqlx::query("INSERT INTO conversation_messages (session_id, user_id, role, content) VALUES (?, 'u1', 'user', ?)")
        .bind(session_id)
        .bind(content)
        .execute(pool)
        .await
        .unwrap()
        .last_insert_rowid()
}

async fn clear_outbox(pool: &SqlitePool) {
    sqlx::query("DELETE FROM sync_outbox").execute(pool).await.unwrap();
}

// ---------------------------------------------------------------- memories

#[tokio::test]
async fn o01_adding_a_memory_queues_one_insert_naming_it() {
    let pool = pool().await;
    let id = add_memory(&pool, "The boiler is serviced in October").await;
    let sync_id = sync_id_of(&pool, "memories", id).await;

    let rows = outbox(&pool).await;
    assert_eq!(rows.len(), 1, "expected one queued row, got {:?}", rows);
    assert_eq!(rows[0].0, "memories");
    assert_eq!(rows[0].1, "insert");
    assert_eq!(rows[0].2, sync_id, "the queued row must name the memory's sync_id");
    assert_eq!(rows[0].3, None, "an insert carries no payload");
}

#[tokio::test]
async fn o02_editing_a_memory_queues_one_update() {
    let pool = pool().await;
    let id = add_memory(&pool, "The boiler is serviced in October").await;
    let sync_id = sync_id_of(&pool, "memories", id).await;
    clear_outbox(&pool).await;

    sqlx::query("UPDATE memories SET content = ? WHERE id = ?")
        .bind("The boiler is serviced in November")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();

    let rows = outbox(&pool).await;
    assert_eq!(rows.len(), 1, "expected one queued row, got {:?}", rows);
    assert_eq!((rows[0].0.as_str(), rows[0].1.as_str()), ("memories", "update"));
    assert_eq!(rows[0].2, sync_id, "an edit keeps the sync_id it had (KI-060)");
}

#[tokio::test]
async fn o03_deleting_a_memory_queues_a_delete_keeping_the_old_content() {
    let pool = pool().await;
    let id = add_memory(&pool, "The boiler is serviced in October").await;
    let sync_id = sync_id_of(&pool, "memories", id).await;
    clear_outbox(&pool).await;

    sqlx::query("DELETE FROM memories WHERE id = ?").bind(id).execute(&pool).await.unwrap();

    let rows = outbox(&pool).await;
    assert_eq!(rows.len(), 1, "expected one queued row, got {:?}", rows);
    assert_eq!((rows[0].0.as_str(), rows[0].1.as_str()), ("memories", "delete"));
    assert_eq!(rows[0].2, sync_id);
    // The tombstone is sha256(content) and SQLite has no sha256, so the content is kept
    // for the sender to hash. The row itself is gone by then.
    assert_eq!(rows[0].3.as_deref(), Some("The boiler is serviced in October"));
}

// ------------------------------------------------------ conversation rows

#[tokio::test]
async fn o04_a_session_queues_an_insert_an_update_and_a_delete() {
    let pool = pool().await;
    let id = add_session(&pool, "sess-aaa").await;
    let sync_id = sync_id_of(&pool, "conversation_sessions", id).await;

    sqlx::query("UPDATE conversation_sessions SET title = 'Renamed' WHERE id = ?")
        .bind(id).execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM conversation_sessions WHERE id = ?")
        .bind(id).execute(&pool).await.unwrap();

    let rows = outbox(&pool).await;
    let ops: Vec<&str> = rows.iter().map(|r| r.1.as_str()).collect();
    assert_eq!(ops, vec!["insert", "update", "delete"], "got {:?}", rows);
    for row in &rows {
        assert_eq!(row.0, "conversation_sessions");
        assert_eq!(row.2, sync_id);
    }
}

#[tokio::test]
async fn o05_a_message_queues_an_insert_an_update_and_a_delete() {
    let pool = pool().await;
    add_session(&pool, "sess-bbb").await;
    let id = add_message(&pool, "sess-bbb", "What time is the appointment?").await;
    let sync_id = sync_id_of(&pool, "conversation_messages", id).await;
    clear_outbox(&pool).await;

    sqlx::query("UPDATE conversation_messages SET content = 'Edited' WHERE id = ?")
        .bind(id).execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM conversation_messages WHERE id = ?")
        .bind(id).execute(&pool).await.unwrap();

    let rows = outbox(&pool).await;
    assert_eq!(rows.len(), 2, "expected update then delete, got {:?}", rows);
    assert_eq!((rows[0].1.as_str(), rows[0].2.as_str()), ("update", sync_id.as_str()));
    assert_eq!((rows[1].1.as_str(), rows[1].2.as_str()), ("delete", sync_id.as_str()));
    // A deleted message's text is not kept in the queue (0032): its name is enough.
    assert_eq!(rows[1].3.as_deref(), None);
}

#[tokio::test]
async fn o06_two_messages_in_the_same_second_are_two_rows() {
    // The old key was (session, second, role), which collapsed these into one (KI-028).
    let pool = pool().await;
    add_session(&pool, "sess-ccc").await;
    let a = add_message(&pool, "sess-ccc", "First").await;
    let b = add_message(&pool, "sess-ccc", "Second").await;

    let sa = sync_id_of(&pool, "conversation_messages", a).await;
    let sb = sync_id_of(&pool, "conversation_messages", b).await;
    assert_ne!(sa, sb, "two messages must never share a sync_id");

    let queued: Vec<String> = outbox(&pool).await.iter()
        .filter(|r| r.0 == "conversation_messages").map(|r| r.2.clone()).collect();
    assert_eq!(queued, vec![sa, sb]);
}

#[tokio::test]
async fn o07_deleting_a_session_queues_its_messages_too() {
    let pool = pool().await;
    add_session(&pool, "sess-ddd").await;
    add_message(&pool, "sess-ddd", "One").await;
    add_message(&pool, "sess-ddd", "Two").await;
    clear_outbox(&pool).await;

    sqlx::query("DELETE FROM conversation_sessions WHERE session_id = 'sess-ddd'")
        .execute(&pool).await.unwrap();

    let rows = outbox(&pool).await;
    let msg_deletes = rows.iter().filter(|r| r.0 == "conversation_messages" && r.1 == "delete").count();
    let sess_deletes = rows.iter().filter(|r| r.0 == "conversation_sessions" && r.1 == "delete").count();
    assert_eq!(sess_deletes, 1, "the session itself: {:?}", rows);
    assert_eq!(msg_deletes, 2, "the cascade must queue each message: {:?}", rows);
}

// ------------------------------------------------------------- suppression

#[tokio::test]
async fn o08_nothing_is_queued_while_suppressed() {
    let pool = pool().await;
    sqlx::query("INSERT INTO sync_suppress (flag) VALUES (1)").execute(&pool).await.unwrap();

    let id = add_memory(&pool, "Arrived from the desktop").await;
    add_session(&pool, "sess-eee").await;
    add_message(&pool, "sess-eee", "Also from the desktop").await;
    sqlx::query("UPDATE memories SET content = 'Changed by the peer' WHERE id = ?")
        .bind(id).execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM memories WHERE id = ?").bind(id).execute(&pool).await.unwrap();

    assert!(outbox(&pool).await.is_empty(), "a peer's changes must not be queued back");
}

#[tokio::test]
async fn o09_a_row_applied_under_suppression_still_gets_a_sync_id() {
    // The suppress flag stops the queue, not the naming: a row written while a peer's
    // batch is being applied must still be nameable when this device later changes it.
    let pool = pool().await;
    sqlx::query("INSERT INTO sync_suppress (flag) VALUES (1)").execute(&pool).await.unwrap();
    let id = add_memory(&pool, "Arrived from the desktop").await;
    assert!(!sync_id_of(&pool, "memories", id).await.is_empty());
}

#[tokio::test]
async fn o10_queuing_resumes_once_the_flag_is_cleared() {
    let pool = pool().await;
    sqlx::query("INSERT INTO sync_suppress (flag) VALUES (1)").execute(&pool).await.unwrap();
    add_memory(&pool, "From the peer").await;
    sqlx::query("DELETE FROM sync_suppress").execute(&pool).await.unwrap();

    add_memory(&pool, "Typed here").await;
    let rows = outbox(&pool).await;
    assert_eq!(rows.len(), 1, "only the local write belongs in the queue: {:?}", rows);
}

// ------------------------------------------------------------- sync_id rules

#[tokio::test]
async fn o11_an_incoming_sync_id_is_kept_not_replaced() {
    let pool = pool().await;
    sqlx::query("INSERT INTO memories (content, namespace, sync_id) VALUES ('From the phone', 'personal', 'abc123')")
        .execute(&pool).await.unwrap();
    let got: String = sqlx::query("SELECT sync_id FROM memories WHERE content = 'From the phone'")
        .fetch_one(&pool).await.unwrap().get(0);
    assert_eq!(got, "abc123", "a row from a peer keeps the name it arrived with");
}

#[tokio::test]
async fn o12_a_sessions_sync_id_is_its_session_id() {
    // A session already has a cross-device name, so two devices holding the same session
    // agree on its sync_id without reconciling.
    let pool = pool().await;
    let id = add_session(&pool, "sess-fff").await;
    assert_eq!(sync_id_of(&pool, "conversation_sessions", id).await, "sess-fff");
}

#[tokio::test]
async fn o13_every_memory_gets_a_different_sync_id() {
    let pool = pool().await;
    let a = add_memory(&pool, "One").await;
    let b = add_memory(&pool, "Two").await;
    assert_ne!(sync_id_of(&pool, "memories", a).await, sync_id_of(&pool, "memories", b).await);
}

#[tokio::test]
async fn o14_rows_written_before_the_migration_get_a_sync_id() {
    // The real case: a database with years of memories in it when 0013 first runs.
    let pool = pool_with_migrations_below(13).await;
    add_memory(&pool, "Written long before the outbox").await;
    add_memory(&pool, "And another").await;
    add_session(&pool, "sess-old").await;
    add_message(&pool, "sess-old", "An old message").await;

    apply_0013(&pool).await;

    let missing: i64 = sqlx::query(
        "SELECT (SELECT COUNT(*) FROM memories WHERE sync_id IS NULL)
              + (SELECT COUNT(*) FROM conversation_sessions WHERE sync_id IS NULL)
              + (SELECT COUNT(*) FROM conversation_messages WHERE sync_id IS NULL)")
        .fetch_one(&pool).await.unwrap().get(0);
    assert_eq!(missing, 0, "the backfill must name every existing row");

    let distinct: i64 = sqlx::query("SELECT COUNT(DISTINCT sync_id) FROM memories")
        .fetch_one(&pool).await.unwrap().get(0);
    assert_eq!(distinct, 2, "each existing memory gets its own name");

    assert!(outbox(&pool).await.is_empty(), "the backfill itself must not queue anything");
}

// ------------------------------------------------------------- keys (0014)

#[tokio::test]
async fn o15_a_key_queues_an_insert_an_update_and_a_delete_named_by_the_key() {
    let pool = pool().await;
    sqlx::query("INSERT INTO sync_secrets (name, value) VALUES ('OPENAI_API_KEY', 'sk-one')").execute(&pool).await.unwrap();
    sqlx::query("UPDATE sync_secrets SET value = 'sk-two' WHERE name = 'OPENAI_API_KEY'").execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM sync_secrets WHERE name = 'OPENAI_API_KEY'").execute(&pool).await.unwrap();
    let rows = outbox(&pool).await;
    let ops: Vec<&str> = rows.iter().map(|r| r.1.as_str()).collect();
    assert_eq!(ops, vec!["insert", "update", "delete"], "got {:?}", rows);
    for r in &rows { assert_eq!((r.0.as_str(), r.2.as_str()), ("sync_secrets", "OPENAI_API_KEY")); }
}

#[tokio::test]
async fn o16_a_key_applied_under_suppression_queues_nothing() {
    let pool = pool().await;
    sqlx::query("INSERT INTO sync_suppress (flag) VALUES (1)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO sync_secrets (name, value) VALUES ('XAI_API_KEY', 'from-the-desktop')").execute(&pool).await.unwrap();
    assert!(outbox(&pool).await.is_empty());
    let sync_id: String = sqlx::query_scalar("SELECT sync_id FROM sync_secrets WHERE name = 'XAI_API_KEY'").fetch_one(&pool).await.unwrap();
    assert_eq!(sync_id, "XAI_API_KEY", "a key is named by its own name");
}

// ------------------------------------------------------------- links (0016)

#[tokio::test]
async fn o17_a_link_queues_an_insert_an_update_and_a_delete_named_by_its_own_sync_id() {
    let pool = pool().await;
    let a = add_memory(&pool, "Max is my dog").await;
    let b = add_memory(&pool, "Max likes the park").await;
    clear_outbox(&pool).await;
    sqlx::query("INSERT INTO memory_links (source_memory_id, target_memory_id, relation_type, confidence) VALUES (?, ?, 'related', 0.9)")
        .bind(a).bind(b).execute(&pool).await.unwrap();
    let link_sync_id: String = sqlx::query_scalar("SELECT sync_id FROM memory_links").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE memory_links SET confidence = 0.5").execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM memory_links").execute(&pool).await.unwrap();
    let rows: Vec<_> = outbox(&pool).await.into_iter().filter(|r| r.0 == "memory_links").collect();
    let ops: Vec<&str> = rows.iter().map(|r| r.1.as_str()).collect();
    assert_eq!(ops, vec!["insert", "update", "delete"], "got {:?}", rows);
    for r in &rows { assert_eq!(r.2, link_sync_id); }
}

#[tokio::test]
async fn o18_links_that_predate_the_link_migration_are_queued_once_by_0017() {
    // Rows written before 0016: named by its backfill, never queued. 0017 queues them.
    let pool = pool_with_migrations_below(16).await;
    let a = add_memory(&pool, "Max is my dog").await;
    let b = add_memory(&pool, "Max likes the park").await;
    sqlx::query("INSERT INTO memory_links (source_memory_id, target_memory_id, relation_type, confidence) VALUES (?, ?, 'elaborates', 0.9)")
        .bind(a).bind(b).execute(&pool).await.unwrap();
    clear_outbox(&pool).await;
    for m in sqlx::migrate!("./migrations").iter() {
        if m.version == 16 || m.version == 17 {
            sqlx::raw_sql(&m.sql).execute(&pool).await.unwrap_or_else(|e| panic!("migration {} failed: {}", m.version, e));
        }
    }
    let rows: Vec<_> = outbox(&pool).await.into_iter().filter(|r| r.0 == "memory_links").collect();
    assert_eq!(rows.len(), 1, "exactly one queued row for the pre-existing link: {:?}", rows);
    assert_eq!(rows[0].1, "insert");
    let named: String = sqlx::query_scalar("SELECT sync_id FROM memory_links").fetch_one(&pool).await.unwrap();
    assert_eq!(rows[0].2, named);
}

/// 0020 queues every deletion this device already holds, once, and 0021 makes it hear
/// everything from every peer once more — through the same migrator the app runs, not
/// raw SQL. (The OnePlus had no tombstones when 0020 ran on 2026-10-14: a reinstall's
/// first contact never sent them, which is what 0020 and the first-contact change fix.)
#[tokio::test]
async fn migrations_0020_and_0021_queue_the_deletions_and_forget_the_inbox() {
    let pool = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
    let all = sqlx::migrate!("./migrations");
    let mut before = sqlx::migrate!("./migrations");
    before.migrations = all.migrations.iter().filter(|m| m.version < 20).cloned().collect::<Vec<_>>().into();
    before.run(&pool).await.expect("migrations below 0020");
    sqlx::query("INSERT INTO deleted_memory_hashes (content_hash, deleted_at) VALUES ('aa', '2026-10-05T10:00:00.000Z'), ('bb', '2026-10-07T10:00:00.000Z')")
        .execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO sync_inbox_cursor (peer_device_id, through, updated_at) VALUES ('peer-1', 500, '2026-10-01T00:00:00Z')")
        .execute(&pool).await.unwrap();
    all.run(&pool).await.expect("0020 and 0021");
    // 0021: it has forgotten how far it heard from every peer, so each starts it over.
    let heard: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_inbox_cursor").fetch_one(&pool).await.unwrap();
    assert_eq!(heard, 0, "0021 must clear the inbox cursors");
    let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT row_sync_id, op, deleted_at FROM sync_outbox ORDER BY id").fetch_all(&pool).await.unwrap();
    assert_eq!(rows, vec![
        ("hash:aa".to_string(), "delete".to_string(), Some("2026-10-05T10:00:00.000Z".to_string())),
        ("hash:bb".to_string(), "delete".to_string(), Some("2026-10-07T10:00:00.000Z".to_string())),
    ]);
}

/// Migration 0022 rebuilds memory_links around four types: the old "supports" /
/// "elaborates" / "caused_by" become "related" (strongest of a pair kept), "reminds_of"
/// and friends are deleted, link_count is recomputed, the CHECK accepts only the new
/// names, and nothing is queued for sync while it happens.
#[tokio::test]
async fn migration_0022_collapses_relationship_types() {
    let pool = pool_with_migrations_below(22).await;
    for i in 1..=3 {
        sqlx::query("INSERT INTO memories (id, title, content, user_id, namespace) VALUES (?, 'm', ?, 'u', 'personal')")
            .bind(i).bind(format!("memory {}", i)).execute(&pool).await.unwrap();
    }
    for (s, t, ty, conf) in [(1, 2, "supports", 0.6), (1, 2, "elaborates", 0.9), (2, 3, "reminds_of", 0.9), (1, 3, "contradicts", 0.8), (3, 1, "caused_by", 0.7)] {
        sqlx::query("INSERT INTO memory_links (source_memory_id, target_memory_id, relation_type, confidence) VALUES (?, ?, ?, ?)")
            .bind(s).bind(t).bind(ty).bind(conf).execute(&pool).await.unwrap();
    }
    sqlx::query("DELETE FROM sync_outbox").execute(&pool).await.unwrap();

    let m = sqlx::migrate!("./migrations");
    let mig = m.iter().find(|m| m.version == 22).expect("0022 missing");
    sqlx::raw_sql(&mig.sql).execute(&pool).await.expect("0022 failed");

    let links: Vec<(i64, i64, String, f64)> = sqlx::query_as("SELECT source_memory_id, target_memory_id, relation_type, confidence FROM memory_links ORDER BY source_memory_id, target_memory_id")
        .fetch_all(&pool).await.unwrap();
    assert_eq!(links, vec![(1, 2, "related".into(), 0.9), (1, 3, "contradicts".into(), 0.8), (3, 1, "related".into(), 0.7)]);
    let counts: Vec<(i64,)> = sqlx::query_as("SELECT link_count FROM memories ORDER BY id").fetch_all(&pool).await.unwrap();
    assert_eq!(counts, vec![(3,), (1,), (2,)]);
    assert!(outbox(&pool).await.is_empty(), "the rebuild must not queue sync rows");
    let suppressed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_suppress").fetch_one(&pool).await.unwrap();
    assert_eq!(suppressed, 0);
    let rejected = sqlx::query("INSERT INTO memory_links (source_memory_id, target_memory_id, relation_type) VALUES (2, 3, 'reminds_of')").execute(&pool).await;
    assert!(rejected.is_err(), "old type names are no longer accepted");
    sqlx::query("INSERT INTO memory_links (source_memory_id, target_memory_id, relation_type) VALUES (2, 3, 'updates')").execute(&pool).await.expect("new type accepted");
    let queued: Vec<_> = outbox(&pool).await.into_iter().filter(|r| r.0 == "memory_links").collect();
    assert_eq!(queued.len(), 1, "a normal insert after the rebuild still syncs: {:?}", queued);
    let incoming: Vec<(String,)> = sqlx::query_as("SELECT relation_type FROM memory_relationships WHERE memory_id = 3 AND direction = 'incoming' ORDER BY relation_type").fetch_all(&pool).await.unwrap();
    assert_eq!(incoming, vec![("contradicted_by".to_string(),), ("updated_by".to_string(),)]);
}

// ---------------------------------------------------------------- vectors of another scheme (0034)

async fn add_memory_with_vector(pool: &SqlitePool, content: &str, vector: [f32; 2], scheme: Option<&str>) -> i64 {
    let blob: Vec<u8> = vector.iter().flat_map(|f| f.to_le_bytes()).collect();
    sqlx::query("INSERT INTO memories (content, namespace, user_id, embedding, embedding_scheme) VALUES (?, 'personal', 'u1', ?, ?)")
        .bind(content).bind(blob).bind(scheme).execute(pool).await.unwrap().last_insert_rowid()
}

async fn vector_and_scheme(pool: &SqlitePool, content: &str) -> (Vec<f32>, Option<String>) {
    let (blob, scheme): (Vec<u8>, Option<String>) = sqlx::query_as("SELECT embedding, embedding_scheme FROM memories WHERE content = ?")
        .bind(content).fetch_one(pool).await.unwrap();
    (crate::memory::blob_to_f32_pub(&blob), scheme)
}

/// Two devices on different versions (2026-12-26). A vector made by the earlier call of the
/// sentence model cannot be compared with one made by this version's. A memory that comes
/// from a device on an older version keeps this device's own vector when this device has
/// one for the same words; a memory that is new here is stored as it came, with no scheme,
/// which is what `memory::renew_vectors` looks for. A vector made by the same version is
/// taken as it comes.
#[tokio::test]
async fn o19_a_vector_of_another_scheme_never_replaces_this_devices_own() {
    let this_version = crate::memory::EMBEDDING_SCHEME;
    let boiler = "The boiler is serviced in October";
    let key = "The spare key is with Hank";

    let older = pool().await;
    add_memory_with_vector(&older, boiler, [1.0, 0.0], None).await;
    add_memory_with_vector(&older, key, [1.0, 0.0], None).await;
    let from_the_older = crate::sync_outbox::build_batch(&older, 0).await.unwrap().expect("a batch");
    assert_eq!(from_the_older.memories.len(), 2);
    assert!(from_the_older.memories.iter().all(|m| m.embedding.is_some() && m.embedding_scheme.is_none()));

    let here = pool().await;
    add_memory_with_vector(&here, boiler, [0.0, 1.0], Some(this_version)).await;
    sqlx::query("UPDATE memories SET updated_at = '2020-01-01 00:00:00'").execute(&here).await.unwrap();
    crate::sync_outbox::apply_outbox_batch(&here, "u1", &from_the_older).await.unwrap();
    assert_eq!(vector_and_scheme(&here, boiler).await, (vec![0.0, 1.0], Some(this_version.to_string())), "this device's own vector stays");
    assert_eq!(vector_and_scheme(&here, key).await, (vec![1.0, 0.0], None), "stored as it came, to be made again");

    let same_version = pool().await;
    add_memory_with_vector(&same_version, boiler, [0.6, 0.8], Some(this_version)).await;
    let from_the_same = crate::sync_outbox::build_batch(&same_version, 0).await.unwrap().expect("a batch");
    assert_eq!(from_the_same.memories[0].embedding_scheme.as_deref(), Some(this_version));
    sqlx::query("UPDATE memories SET updated_at = '2020-01-01 00:00:00'").execute(&here).await.unwrap();
    crate::sync_outbox::apply_outbox_batch(&here, "u1", &from_the_same).await.unwrap();
    assert_eq!(vector_and_scheme(&here, boiler).await, (vec![0.6, 0.8], Some(this_version.to_string())), "a vector of the same scheme is taken");
}
