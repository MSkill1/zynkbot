//! The ZynkSync outbox: drain and receive (step 2 of the rebuild, 2026-10-01).
//!
//! Migration 0013 made every write to memories, conversation_sessions and
//! conversation_messages queue one row in `sync_outbox`, naming the row by its
//! `sync_id`. This module moves that queue between devices:
//!
//! * **Drain** (`drain_outbox_to`): for one peer, read the queued rows past that peer's
//!   cursor, collapse them to one entry per row, read each live row at send time and
//!   serialise every column, send the batch to the peer's `/api/zynksync/outbox`, and
//!   move the cursor only once the peer has said it applied the batch. A device that is
//!   off simply has a longer queue waiting.
//! * **Receive** (`apply_outbox_batch`): inside one transaction, with a `sync_suppress`
//!   row present so the triggers do not queue what just arrived, apply each entry by
//!   `sync_id`: upsert, last-write-wins by `updated_at`; honour tombstones. A row whose
//!   `sync_id` is unknown here is first matched by content (a memory) or by the 0011 key
//!   (a message) and adopts the incoming `sync_id` — that is how copies that predate the
//!   migration converge, and it stays on permanently: two memories with the same text
//!   are one memory (Matt, 2026-10-01).
//! * **Prune** (`prune_outbox`): rows every paired peer has acknowledged are dropped, as
//!   are rows older than `OUTBOX_RETENTION_DAYS`. A peer whose cursor points before the
//!   oldest surviving row missed something and gets a full re-send of the live tables.
//!
//! * **Pull** (`pull_outbox_from`): the other direction, asked for by the receiver. Since
//!   beta3 the batch comes back in the pull reply and the receiver applies it itself, then
//!   acknowledges it on its next request (which also brings the next batch). Until then a
//!   pull was served by the sender connecting back to the caller, so a device that can call
//!   out but cannot be called (a Windows PC behind a VPN tunnel and its firewall: Mike,
//!   2026-12-04; the KI-089 design note of 2026-10-07) received nothing from its peers.
//!   The sender keeps no state between the two requests: what it needs to move its cursor
//!   (`Handout`) travels with the batch and comes back with the receipt. A caller on an
//!   older build sends neither flag and is served the old way.
//!
//! `sync_bidirectional` (zynksync.rs) is a drain in each direction. The routes and
//! handlers live beside the other sync routes in zynksync.rs.

use crate::zynksync::{
    SyncConversationMessage, SyncConversationSession, SyncMemory, ZynkSyncService,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{Row, Sqlite, SqlitePool, Transaction};
use tauri::Emitter;
use std::collections::HashMap;

/// Most outbox rows read per drain batch. Matches the history push cap (KI-068): the
/// receiver limits a request to a few megabytes.
pub const OUTBOX_BATCH_ROWS: i64 = 300;

/// Queued rows older than this are dropped; a peer that has been away longer than this
/// gets a full re-send instead. A week, not the plan's thirty days (Matt, 2026-10-01): a
/// deleted memory's text sits in the queue until pruned, and the only cost of a shorter
/// window is a full re-send, a few megabytes on the LAN.
pub const OUTBOX_RETENTION_DAYS: i64 = 7;

/// A deletion, named by what the receiver needs to find and forget the row.
/// `content_hash` is sha256(content) for a memory: the key of `deleted_memory_hashes`,
/// and since 0020 also how the receiver finds a copy of the same text that carries a
/// different `sync_id` (copies that predate 0013 were named independently on each
/// device, and the desktop's deletion missed the OnePlus's copy — J39, 2026-10-08).
/// `row_sync_id` is empty for a tombstone re-sent by hash alone. `deleted_at` is when
/// the deletion happened: a copy changed after that moment survives it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncTombstone {
    pub table_name: String,
    pub row_sync_id: String,
    #[serde(default)]
    pub content_hash: Option<String>,
    #[serde(default)]
    pub deleted_at: Option<DateTime<Utc>>,
}

/// An API key or the backup key, as it travels (step 3, migration 0014). `updated_at` is
/// when the sending device first saw or last changed it; the newest wins everywhere.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncSecret {
    pub name: String,
    pub value: String,
    pub updated_at: DateTime<Utc>,
    /// Goes up by one on every local change (0018, KI-081); the higher revision wins,
    /// time and then the value break ties. Absent from older senders: treated as 0.
    #[serde(default)]
    pub revision: i64,
}

/// A relationship between two memories (memory_links), naming them by sync_id (0016).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncLink {
    pub sync_id: String,
    pub source_sync_id: String,
    pub target_sync_id: String,
    pub relation_type: String,
    pub confidence: f64,
    pub notes: Option<String>,
    pub created_by: String,
    pub created_at: String,
}

/// One drained batch. `through` is the highest outbox id it covers on the sender; the
/// receiver echoes it back as the acknowledgement and the sender records it as the cursor.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OutboxBatch {
    pub through: i64,
    #[serde(default)]
    pub memories: Vec<SyncMemory>,
    #[serde(default)]
    pub sessions: Vec<SyncConversationSession>,
    #[serde(default)]
    pub messages: Vec<SyncConversationMessage>,
    #[serde(default)]
    pub deletes: Vec<SyncTombstone>,
    #[serde(default)]
    pub secrets: Vec<SyncSecret>,
    #[serde(default)]
    pub links: Vec<SyncLink>,
}

impl OutboxBatch {
    pub fn is_empty(&self) -> bool {
        self.memories.is_empty() && self.sessions.is_empty() && self.messages.is_empty()
            && self.deletes.is_empty() && self.secrets.is_empty() && self.links.is_empty()
    }
    pub fn len(&self) -> usize {
        self.memories.len() + self.sessions.len() + self.messages.len() + self.deletes.len() + self.secrets.len() + self.links.len()
    }
}

/// What the receiver reports back. `known_before` is the highest batch it had applied
/// from this sender before this one (None: nothing — a fresh or restored install), so the
/// sender can tell when its own cursor is ahead of what the peer actually holds.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OutboxReceipt {
    pub through: i64,
    pub applied: usize,
    #[serde(default)]
    pub known_before: Option<i64>,
}

/// What a device asking to be drained to says about itself.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PullRequest {
    /// The highest batch this device has applied from the peer it is asking (None: nothing).
    #[serde(default)]
    pub known_through: Option<i64>,
    /// Put the batch in the reply; the caller applies it (beta3). Absent on older builds,
    /// which are served by a drain back to their recorded address.
    #[serde(default)]
    pub batch_in_reply: bool,
    /// The caller's receipt for the batch the previous reply carried. The sender moves its
    /// cursor on it, as it does on a push receipt. An ack without `batch_in_reply` only
    /// acknowledges.
    #[serde(default)]
    pub ack: Option<PullAck>,
}

/// What the sender has to know about a batch it handed out in a pull reply before it can
/// move its cursor: echoed back by the caller with its receipt, so the sender keeps nothing
/// between the two requests.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Handout {
    /// The batch's `through`.
    pub through: i64,
    /// The sender's cursor for the caller when the batch was built (queue batches), for the
    /// restored-install check. For a slice of the live tables it carries `identity_mark` of
    /// the user id the slice was picked under (KI-240); 0 from a build before 2026-12-20.
    #[serde(default)]
    pub cursor: i64,
    /// Set when the batch was a slice of the live tables (first contact, or a caller behind
    /// the queue): where the next slice starts, and how many rows there are in all.
    #[serde(default)]
    pub full: Option<FullSlice>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct FullSlice {
    pub next: usize,
    pub total: usize,
}

/// The caller's receipt for a batch a pull reply carried.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PullAck {
    pub handout: Handout,
    pub applied: usize,
    #[serde(default)]
    pub known_before: Option<i64>,
}

/// The pull reply since beta3. `batch` is None when nothing is queued for the caller.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PullReply {
    #[serde(default)]
    pub batch: Option<OutboxBatch>,
    #[serde(default)]
    pub handout: Option<Handout>,
    /// More slices of a full send follow: call again after a short pause.
    #[serde(default)]
    pub more: bool,
}

/// A batch built for one peer, and what has to come back before the cursor moves.
pub struct Prepared {
    pub batch: OutboxBatch,
    pub handout: Handout,
}

/// Most batches one pull applies before the next cycle; the last request of a pull only
/// acknowledges. The push side sends one batch per cycle; the pull side may take a few,
/// since the device that pulls is the one that could not be pushed to and has waited.
pub const PULL_BATCHES_PER_CALL: usize = 4;

/// What one drain to one peer did.
#[derive(Debug, Clone, Default)]
pub struct DrainOutcome {
    pub batches: usize,
    pub entries_sent: usize,
    pub applied_by_peer: usize,
    /// The peer was skipped this cycle (refused a connection within the last two minutes
    /// and has sent no heartbeat). Not an error: reporting it as one re-stamped the
    /// "recently refused" clock and the skip never expired (2026-10-02).
    pub skipped: bool,
    /// A full send (first contact, or a peer behind the queue) has more slices to go.
    /// The auto-sync loop calls again after a short pause instead of waiting for the
    /// next tick: 3,700 rows took 13 cycles, 26 minutes, on 2026-10-06.
    pub more: bool,
}

pub fn content_hash(content: &str) -> String {
    format!("{:x}", Sha256::digest(content.as_bytes()))
}

/// The record that a kit's row was deleted is kept in `deleted_memory_hashes` under its
/// sync_id, written this way (migration 0032 writes the same from its trigger).
pub const KIT_TOMBSTONE_PREFIX: &str = "sync:";
pub fn kit_tombstone_key(sync_id: &str) -> String { format!("{}{}", KIT_TOMBSTONE_PREFIX, sync_id) }

/// A deleted memory's text in the queue, once sealed: "sha256:" and the hash of the text.
const SEALED_PREFIX: &str = "sha256:";

/// The hash a queued deletion travels with: taken from the sealed form, or worked out
/// from the text when the row has not been sealed yet.
fn deleted_text_hash(payload: &str) -> String {
    match payload.strip_prefix(SEALED_PREFIX) {
        Some(h) if h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()) => h.to_string(),
        _ => content_hash(payload),
    }
}

/// The queue keeps a deleted memory's text only until this runs (database review,
/// 2026-12-10): the text is replaced by its hash, which is all the other devices are
/// sent. Until then the text of everything deleted stayed in the database file for seven
/// days with paired devices, and for good on a device with none. Run after a deletion,
/// at start and before the queue is trimmed.
pub async fn seal_deleted_text(pool: &SqlitePool) -> Result<u64, String> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, payload FROM sync_outbox
         WHERE table_name = 'memories' AND op = 'delete' AND payload IS NOT NULL AND payload NOT LIKE 'sha256:%'")
        .fetch_all(pool).await.map_err(|e| format!("outbox: read deleted text: {}", e))?;
    let mut n = 0u64;
    for (id, text) in rows {
        n += sqlx::query("UPDATE sync_outbox SET payload = ? WHERE id = ?")
            .bind(format!("{}{}", SEALED_PREFIX, content_hash(&text))).bind(id)
            .execute(pool).await.map_err(|e| format!("outbox: seal deleted text: {}", e))?.rows_affected();
    }
    Ok(n)
}

/// A memory was deleted on this device: keep the record under the hash of its text, with
/// the time of this deletion (a second deletion of text that was added again is the later
/// one, and the earlier record's time would let an old copy return), and seal the text
/// the queue kept. Needs no sync service: a deletion made with sync off is recorded too.
pub async fn record_memory_tombstones(pool: &SqlitePool, hashes: &[String]) -> Result<(), String> {
    for hash in hashes {
        sqlx::query(
            "INSERT INTO deleted_memory_hashes (content_hash) VALUES (?)
             ON CONFLICT (content_hash) DO UPDATE SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')")
            .bind(hash).execute(pool).await.map_err(|e| format!("Failed to record tombstone: {}", e))?;
    }
    seal_deleted_text(pool).await.map(|_| ())
}

// ============================================================================ build

/// Read the live memory rows for the given sync_ids and serialise every column.
async fn load_memories(pool: &SqlitePool, sync_ids: &[String]) -> Result<Vec<SyncMemory>, String> {
    if sync_ids.is_empty() { return Ok(Vec::new()); }
    let in_clause = sync_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    let sql = format!(
        "SELECT id, user_id, session_id, content, title, source_type, created_at, updated_at,
                parent_scroll_id, chunk_index, namespace, is_syncable, is_shareable,
                embedding, link_count, is_ephemeral, expires_at, sentiment_score, sentiment_label,
                event_type, event_date, entities_detected, original_text,
                collection_id, memory_placement, external_id, temporal_status, provenance_json,
                tags, sync_id, checkin_asked_at, checkin_answer, embedding_scheme
         FROM memories WHERE sync_id IN ({})", in_clause);
    let mut q = sqlx::query(&sql);
    for s in sync_ids { q = q.bind(s); }
    let rows = q.fetch_all(pool).await.map_err(|e| format!("outbox: read memories: {}", e))?;
    Ok(rows.iter().map(|row| {
        let embedding: Option<Vec<f32>> = row.try_get::<Option<Vec<u8>>, _>("embedding").ok().flatten()
            .map(|blob| blob.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect());
        SyncMemory {
            id: row.get("id"),
            user_id: row.get("user_id"),
            session_id: row.get("session_id"),
            content: row.get("content"),
            title: row.get("title"),
            source_type: row.get("source_type"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
            parent_scroll_id: row.get("parent_scroll_id"),
            chunk_index: row.get("chunk_index"),
            namespace: row.get("namespace"),
            is_syncable: row.get("is_syncable"),
            is_shareable: row.get("is_shareable"),
            embedding,
            link_count: row.get("link_count"),
            is_ephemeral: row.get("is_ephemeral"),
            expires_at: row.get("expires_at"),
            sentiment_score: row.get("sentiment_score"),
            sentiment_label: row.get("sentiment_label"),
            event_type: row.get("event_type"),
            // A date that does not parse ("2019", "2026-02") must never kill the sync worker:
            // two such rows from the 2026-10-25 refactor panicked it four times a minute.
            event_date: row.try_get("event_date").unwrap_or(None),
            entities_detected: row.get("entities_detected"),
            original_text: row.get("original_text"),
            collection_id: row.get("collection_id"),
            memory_placement: row.get("memory_placement"),
            external_id: row.get("external_id"),
            temporal_status: row.get("temporal_status"),
            provenance_json: row.get("provenance_json"),
            tags: row.get("tags"),
            sync_id: row.get("sync_id"),
            checkin_asked_at: row.get("checkin_asked_at"),
            checkin_answer: row.get("checkin_answer"),
            embedding_scheme: row.try_get("embedding_scheme").unwrap_or(None),
        }
    }).collect())
}

async fn load_sessions(pool: &SqlitePool, sync_ids: &[String]) -> Result<Vec<SyncConversationSession>, String> {
    if sync_ids.is_empty() { return Ok(Vec::new()); }
    let in_clause = sync_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    let sql = format!(
        "SELECT session_id, user_id, title, started_at, last_active, message_count,
                model_backend, containment_mode, sync_id, pinned, pinned_at, closed_at, title_by_user, title_at
         FROM conversation_sessions WHERE sync_id IN ({})", in_clause);
    let mut q = sqlx::query(&sql);
    for s in sync_ids { q = q.bind(s); }
    let rows = q.fetch_all(pool).await.map_err(|e| format!("outbox: read sessions: {}", e))?;
    Ok(rows.iter().map(|row| SyncConversationSession {
        session_id: row.get("session_id"),
        user_id: row.get("user_id"),
        title: row.get("title"),
        started_at: row.get("started_at"),
        last_active: row.get("last_active"),
        message_count: row.get("message_count"),
        model_backend: row.get("model_backend"),
        containment_mode: row.get("containment_mode"),
        sync_id: row.get("sync_id"),
        pinned: row.try_get::<i64, _>("pinned").ok().map(|v| v != 0),
        pinned_at: row.try_get("pinned_at").ok().flatten(),
        closed_at: row.try_get("closed_at").ok().flatten(),
        title_by_user: row.try_get::<i64, _>("title_by_user").ok().map(|v| v != 0),
        title_at: row.try_get("title_at").ok().flatten(),
    }).collect())
}

async fn load_messages(pool: &SqlitePool, sync_ids: &[String]) -> Result<Vec<SyncConversationMessage>, String> {
    if sync_ids.is_empty() { return Ok(Vec::new()); }
    let in_clause = sync_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    let sql = format!(
        "SELECT session_id, user_id, role, content, created_at,
                model_backend, containment_mode, entry_hash, prev_hash, sync_id, sources_json, input_mode
         FROM conversation_messages WHERE sync_id IN ({}) ORDER BY created_at ASC, id ASC", in_clause);
    let mut q = sqlx::query(&sql);
    for s in sync_ids { q = q.bind(s); }
    let rows = q.fetch_all(pool).await.map_err(|e| format!("outbox: read messages: {}", e))?;
    Ok(rows.iter().map(|row| SyncConversationMessage {
        session_id: row.get("session_id"),
        user_id: row.get("user_id"),
        role: row.get("role"),
        content: row.get("content"),
        created_at: row.get("created_at"),
        model_backend: row.get("model_backend"),
        containment_mode: row.get("containment_mode"),
        entry_hash: row.get("entry_hash"),
        prev_hash: row.get("prev_hash"),
        sync_id: row.get("sync_id"),
        sources_json: row.get("sources_json"),
        input_mode: row.get("input_mode"),
    }).collect())
}

async fn load_secrets(pool: &SqlitePool, names: &[String]) -> Result<Vec<SyncSecret>, String> {
    if names.is_empty() { return Ok(Vec::new()); }
    let in_clause = names.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    let sql = format!("SELECT name, value, updated_at, revision FROM sync_secrets WHERE name IN ({})", in_clause);
    let mut q = sqlx::query(&sql);
    for n in names { q = q.bind(n); }
    let rows = q.fetch_all(pool).await.map_err(|e| format!("outbox: read secrets: {}", e))?;
    Ok(rows.iter().map(|r| SyncSecret { name: r.get("name"), value: r.get("value"), updated_at: r.get("updated_at"), revision: r.get("revision") }).collect())
}

async fn load_links(pool: &SqlitePool, sync_ids: &[String]) -> Result<Vec<SyncLink>, String> {
    if sync_ids.is_empty() { return Ok(Vec::new()); }
    let in_clause = sync_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    let sql = format!(
        "SELECT l.sync_id, s.sync_id AS source_sync_id, t.sync_id AS target_sync_id, l.relation_type, l.confidence,
                l.notes, l.created_by, l.created_at
         FROM memory_links l
         JOIN memories s ON s.id = l.source_memory_id
         JOIN memories t ON t.id = l.target_memory_id
         WHERE l.sync_id IN ({})", in_clause);
    let mut q = sqlx::query(&sql);
    for id in sync_ids { q = q.bind(id); }
    let rows = q.fetch_all(pool).await.map_err(|e| format!("outbox: read links: {}", e))?;
    Ok(rows.iter().map(|r| SyncLink {
        sync_id: r.get("sync_id"), source_sync_id: r.get("source_sync_id"), target_sync_id: r.get("target_sync_id"),
        relation_type: r.get("relation_type"), confidence: r.get("confidence"), notes: r.get("notes"),
        created_by: r.get("created_by"), created_at: r.get("created_at"),
    }).collect())
}

/// This device changed (or first saw) a key: the row gets the current time and a revision
/// one above whatever this device last held for it, so it outranks what it followed on
/// every device, whatever their clocks say (KI-081).
pub async fn record_secret(pool: &SqlitePool, name: &str, value: &str) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO sync_secrets (name, value, updated_at, revision) VALUES (?, ?, ?, 1)
         ON CONFLICT (name) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at,
             revision = sync_secrets.revision + 1")
        .bind(name).bind(value).bind(Utc::now())
        .execute(pool).await.map_err(|e| format!("outbox: record secret: {}", e))?;
    Ok(())
}

pub async fn forget_secret(pool: &SqlitePool, name: &str) -> Result<(), String> {
    sqlx::query("DELETE FROM sync_secrets WHERE name = ?").bind(name)
        .execute(pool).await.map_err(|e| format!("outbox: forget secret: {}", e))?;
    Ok(())
}

/// Bring sync_secrets up to date with what this device actually holds: each propagatable
/// key in the environment (.env is loaded into it at startup), and the backup key if one
/// exists. A key the table lacks, or whose value differs (edited by hand, or set before
/// this table existed), is recorded with the current time. Keys the receiver wrote arrive
/// through apply_secret, which sets both the environment and the row, so they match and
/// are left alone. Called at the start of every drain; cheap.
/// The other direction (2026-10-28, KI-100): a key this device recorded in sync_secrets
/// but no longer holds in its environment (the .env was cut short, or deleted) goes back
/// into the environment and the file. The table is this device's own record of its keys,
/// so nothing is invented. Run once at startup (lib.rs), not in the drain: the sync
/// harness's peers share one process environment, and a restore in the drain would hand
/// one peer's value to the other's seed (b20).
pub async fn restore_env_from_secrets(pool: &SqlitePool) -> Result<usize, String> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT name, value FROM sync_secrets ORDER BY name")
        .fetch_all(pool).await.map_err(|e| format!("outbox: read secrets: {}", e))?;
    let mut restored = 0;
    for (name, value) in rows {
        // The voice profile goes back to its file if the file is missing (2026-11-03).
        if name == crate::wake_profile::WAKE_PROFILE_PUSH_NAME {
            if !crate::wake_profile::has_wake_profile() && crate::wake_profile::install_wake_profile(&value).is_ok() {
                println!("[ZynkSync] wake-word voice profile put back from this device's own records");
                restored += 1;
            }
            continue;
        }
        if crate::kits::is_kit_setting(&name) { continue; } // lives in app_settings, nothing to put back
        if !crate::commands::models::PROPAGATABLE_KEYS.contains(&name.as_str()) || value.trim().is_empty() { continue; }
        let missing = std::env::var(&name).map(|v| v.trim().is_empty()).unwrap_or(true);
        if missing {
            crate::commands::models::apply_env_key(&name, &value)?;
            println!("[ZynkSync] key {} put back from this device's own records", name);
            restored += 1;
        }
    }
    Ok(restored)
}

pub async fn seed_secrets_from_env(pool: &SqlitePool) -> Result<usize, String> {
    let mut held: Vec<(String, String)> = crate::commands::models::PROPAGATABLE_KEYS.iter()
        .filter_map(|k| std::env::var(k).ok().filter(|v| !v.trim().is_empty()).map(|v| (k.to_string(), v)))
        .collect();
    let key_file = crate::db::get_app_data_dir().join("backup.key");
    if let Ok(hex) = std::fs::read_to_string(&key_file) {
        if !hex.trim().is_empty() {
            held.push((crate::commands::models::BACKUP_KEY_PUSH_NAME.to_string(), hex.trim().to_ascii_lowercase()));
        }
    }
    // The taught wake-word voice profile travelled this way from 2026-11-03 to 2026-11-26.
    // It no longer does: each phone keeps the profile taught on its own microphone (a
    // Pixel-taught profile rejected the owner on the OnePlus), and two phones pushing
    // different files under one name would have replaced each other's at every drain.
    // The cloud backup still carries the backing-up device's profile, for a reinstall.
    let mut recorded = 0;
    for (name, value) in held {
        let current: Option<String> = sqlx::query_scalar("SELECT value FROM sync_secrets WHERE name = ?")
            .bind(&name).fetch_optional(pool).await.map_err(|e| format!("outbox: read secret: {}", e))?;
        if current.as_deref() != Some(value.as_str()) {
            record_secret(pool, &name, &value).await?;
            recorded += 1;
        }
    }
    Ok(recorded)
}

/// Collapse the queued rows past `after` into one batch: one entry per (table, sync_id),
/// a delete winning over anything queued before it for the same row. Returns None when
/// nothing is queued. The batch's `through` is the highest outbox id read, so rows that
/// collapsed to nothing (inserted then deleted) still move the cursor.
pub async fn build_batch(pool: &SqlitePool, after: i64) -> Result<Option<OutboxBatch>, String> {
    let rows = sqlx::query(
        "SELECT id, table_name, row_sync_id, op, payload, created_at, deleted_at FROM sync_outbox
         WHERE id > ? ORDER BY id ASC LIMIT ?")
        .bind(after).bind(OUTBOX_BATCH_ROWS)
        .fetch_all(pool).await.map_err(|e| format!("outbox: read queue: {}", e))?;
    if rows.is_empty() { return Ok(None); }

    let through: i64 = rows.last().map(|r| r.get("id")).unwrap_or(after);
    // (table, sync_id) -> (is_delete, delete payload, when deleted)
    let mut latest: HashMap<(String, String), (bool, Option<String>, Option<DateTime<Utc>>)> = HashMap::new();
    for r in &rows {
        let key = (r.get::<String, _>("table_name"), r.get::<String, _>("row_sync_id"));
        let op: String = r.get("op");
        let payload: Option<String> = r.get("payload");
        if op == "delete" {
            // The queue row was written by the delete itself, so its time is the
            // deletion's; a tombstone re-queued by 0020 carries its own.
            let when = r.get::<Option<String>, _>("deleted_at")
                .or_else(|| r.get::<Option<String>, _>("created_at"))
                .and_then(|t| t.parse::<DateTime<Utc>>().ok());
            latest.insert(key, (true, payload, when));
        } else {
            latest.entry(key).or_insert((false, None, None));
        }
    }

    let mut want_memories = Vec::new();
    let mut want_sessions = Vec::new();
    let mut want_messages = Vec::new();
    let mut want_secrets = Vec::new();
    let mut want_links = Vec::new();
    let mut deletes = Vec::new();
    for ((table, sync_id), (is_delete, payload, deleted_at)) in latest {
        if is_delete {
            let (row_sync_id, content_hash) = if table == "memories" {
                match sync_id.strip_prefix("hash:") {
                    Some(h) => (String::new(), Some(h.to_string())),       // re-sent by 0020
                    None => (sync_id, payload.as_deref().map(deleted_text_hash)),
                }
            } else { (sync_id, None) };
            deletes.push(SyncTombstone { table_name: table, row_sync_id, content_hash, deleted_at });
        } else {
            match table.as_str() {
                "memories" => want_memories.push(sync_id),
                "conversation_sessions" => want_sessions.push(sync_id),
                "conversation_messages" => want_messages.push(sync_id),
                "sync_secrets" => want_secrets.push(sync_id),
                "memory_links" => want_links.push(sync_id),
                other => eprintln!("[ZynkSync] outbox: unknown table {} queued, skipped", other),
            }
        }
    }
    // A row queued as insert/update but gone by now was deleted after the window closed;
    // its delete is queued further on and goes next batch. Reading finds nothing: fine.
    let batch = OutboxBatch {
        through,
        memories: load_memories(pool, &want_memories).await?,
        sessions: load_sessions(pool, &want_sessions).await?,
        messages: load_messages(pool, &want_messages).await?,
        deletes,
        secrets: load_secrets(pool, &want_secrets).await?,
        links: load_links(pool, &want_links).await?,
    };
    Ok(Some(batch))
}

/// One capped slice of the live tables for `user_id`: sessions first (messages point at
/// them), then memories, then messages, in a fixed order so successive calls with a
/// growing `offset` walk the whole set. Returns the batch and how many rows exist in
/// all. For a peer that has never been drained to, or one that has been away longer
/// than the queue remembers; the receiver's upsert-by-sync_id makes re-sending safe.
pub async fn build_full_resend(pool: &SqlitePool, user_id: &str, through: i64, offset: usize, limit: usize)
    -> Result<(OutboxBatch, usize, usize), String>
{
    let session_ids: Vec<String> = sqlx::query_scalar(
        "SELECT sync_id FROM conversation_sessions WHERE user_id = ? AND sync_id IS NOT NULL ORDER BY id")
        .bind(user_id).fetch_all(pool).await.map_err(|e| e.to_string())?;
    let memory_ids: Vec<String> = sqlx::query_scalar(
        "SELECT sync_id FROM memories WHERE user_id = ? AND sync_id IS NOT NULL ORDER BY id")
        .bind(user_id).fetch_all(pool).await.map_err(|e| e.to_string())?;
    let message_ids: Vec<String> = sqlx::query_scalar(
        "SELECT sync_id FROM conversation_messages WHERE user_id = ? AND sync_id IS NOT NULL ORDER BY id")
        .bind(user_id).fetch_all(pool).await.map_err(|e| e.to_string())?;
    // Links last: both their memories have gone before them.
    let link_ids: Vec<String> = sqlx::query_scalar(
        "SELECT l.sync_id FROM memory_links l JOIN memories m ON m.id = l.source_memory_id
         WHERE m.user_id = ? AND l.sync_id IS NOT NULL ORDER BY l.id")
        .bind(user_id).fetch_all(pool).await.map_err(|e| e.to_string())?;
    let total = session_ids.len() + memory_ids.len() + message_ids.len() + link_ids.len();
    let all = session_ids.iter().map(|s| ("s", s)).chain(memory_ids.iter().map(|m| ("m", m)))
        .chain(message_ids.iter().map(|x| ("x", x))).chain(link_ids.iter().map(|l| ("l", l)));
    let slice: Vec<(&str, &String)> = all.skip(offset).take(limit).collect();
    let pick = |kind: &str| slice.iter().filter(|(k, _)| *k == kind).map(|(_, id)| (*id).clone()).collect::<Vec<_>>();
    // Keys are few and small, and a device with no key cannot answer: all of them ride
    // with the first slice (KI-055).
    let secrets = if offset == 0 {
        let names: Vec<String> = sqlx::query_scalar("SELECT name FROM sync_secrets ORDER BY name")
            .fetch_all(pool).await.map_err(|e| e.to_string())?;
        load_secrets(pool, &names).await?
    } else { Vec::new() };
    // How many rows of the walk this slice covers — not the batch size, which also
    // carries the keys on the first slice. Advancing by the batch size skipped one row
    // per key and a message never arrived (b08d under load, 2026-10-02).
    let covered = slice.len();
    // So do the deletions this device knows of. A device that joined by first contact
    // used to receive live rows only, and a re-paired laptop with 121 tombstones to the
    // desktop's 131 had nothing to refuse two resurrected memories with (J39, 2026-10-08).
    let deletes = if offset == 0 { load_tombstones(pool).await? } else { Vec::new() };
    let batch = OutboxBatch {
        through,
        sessions: load_sessions(pool, &pick("s")).await?,
        memories: load_memories(pool, &pick("m")).await?,
        messages: load_messages(pool, &pick("x")).await?,
        deletes,
        secrets,
        links: load_links(pool, &pick("l")).await?,
    };
    Ok((batch, total, covered))
}

/// Every deletion this device holds, as tombstones: memories by hash (no row is left to
/// name them by sync_id), threads by session_id.
pub async fn load_tombstones(pool: &SqlitePool) -> Result<Vec<SyncTombstone>, String> {
    let mut out = Vec::new();
    let memories: Vec<(String, String)> = sqlx::query_as(
        "SELECT content_hash, deleted_at FROM deleted_memory_hashes ORDER BY deleted_at")
        .fetch_all(pool).await.map_err(|e| format!("outbox: read tombstones: {}", e))?;
    for (hash, at) in memories {
        let deleted_at = at.parse::<DateTime<Utc>>().ok();
        match hash.strip_prefix(KIT_TOMBSTONE_PREFIX) {
            // A kit's row: named by its sync_id, no text hash.
            Some(sync_id) => out.push(SyncTombstone { table_name: "memories".into(), row_sync_id: sync_id.to_string(),
                content_hash: None, deleted_at }),
            None => out.push(SyncTombstone { table_name: "memories".into(), row_sync_id: String::new(),
                content_hash: Some(hash), deleted_at }),
        }
    }
    let sessions: Vec<(String, String)> = sqlx::query_as(
        "SELECT session_id, deleted_at FROM deleted_sessions ORDER BY deleted_at")
        .fetch_all(pool).await.map_err(|e| format!("outbox: read thread tombstones: {}", e))?;
    for (sid, at) in sessions {
        out.push(SyncTombstone { table_name: "conversation_sessions".into(), row_sync_id: sid,
            content_hash: None, deleted_at: at.parse::<DateTime<Utc>>().ok() });
    }
    Ok(out)
}

/// How far a full send to each (this device, peer) has got, in rows, and where the
/// queue stood when it began. In memory only: an app restart starts the full send
/// over, which the receiver's upsert makes harmless.
///
/// The queue position is fixed at the first slice on purpose. The slices walk the
/// live tables section by section (sessions, memories, messages, links, each by id),
/// so a row written while the send is running lands behind the offset if its section
/// has already been passed, and the slices never reach it. The cursor set at the end
/// must therefore point to the queue's end *at the start*, so the queue path delivers
/// everything written during the send. Taking the end position instead skipped two
/// messages the laptop wrote during a 26-minute first contact (2026-10-06, D11).
static FULL_SEND_OFFSET: std::sync::LazyLock<std::sync::Mutex<HashMap<(String, String), (usize, i64)>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(HashMap::new()));

/// `record_memory_tombstones` for a caller that found no sync service running: the record
/// is written through a connection of its own. Until 2026-12-10 a deletion made while
/// sync was not running left no record at all.
pub async fn record_memory_tombstones_without_service(hashes: &[String]) -> Result<(), String> {
    if hashes.is_empty() { return Ok(()); }
    let pool = SqlitePool::connect(&crate::db::get_db_url()).await.map_err(|e| format!("outbox: open database: {}", e))?;
    let r = record_memory_tombstones(&pool, hashes).await;
    pool.close().await;
    r
}

/// Keep the queue from holding more than it needs when no exchange with another device
/// comes along to trim it (database review, 2026-12-10). A deleted memory's text is
/// sealed; rows past the retention time go; and on a device with no paired device at all
/// the queue is emptied, since nothing reads it and a device that joins later is sent the
/// live tables and the deletion records. Run at start and when a device is removed.
/// Before this the queue was trimmed only inside an exchange, so a device used alone
/// kept a row for every change ever made, with the text of everything deleted.
pub async fn tidy_queue(pool: &SqlitePool) -> Result<(), String> {
    seal_deleted_text(pool).await?;
    // Only a count that was read, and read as zero, empties the queue: a failed read must
    // never throw away rows a paired device has yet to fetch.
    let paired: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM zynk_devices WHERE sync_paired = 1")
        .fetch_one(pool).await.map_err(|e| format!("outbox: count paired devices: {}", e))?;
    if paired == 0 {
        sqlx::query("DELETE FROM sync_outbox").execute(pool).await.map_err(|e| format!("outbox: empty queue: {}", e))?;
    } else {
        let cutoff = Utc::now() - Duration::days(OUTBOX_RETENTION_DAYS);
        sqlx::query("DELETE FROM sync_outbox WHERE created_at < ?")
            .bind(cutoff.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
            .execute(pool).await.map_err(|e| format!("outbox: tidy old: {}", e))?;
    }
    Ok(())
}

// ============================================================================ cursor

/// None when this peer has never acknowledged a batch: first contact.
/// A peer was removed: drop any half-done full send to it, so a re-join starts clean.
pub fn forget_full_send(peer_device_id: &str) {
    FULL_SEND_OFFSET.lock().unwrap().retain(|(_, peer), _| peer != peer_device_id);
}

/// This device has taken another user id: what it sent its partners before does not
/// count, because the live tables are picked by user id and only what stood under the
/// old one went (KI-240). Every partner is at first contact again, so the next round
/// with each sends the live tables once more under the new id. Receiving them twice is
/// harmless: a row is matched by its sync id and the newer copy wins.
pub async fn forget_sent_progress(pool: &SqlitePool, own_device_id: &str) -> Result<u64, String> {
    FULL_SEND_OFFSET.lock().unwrap().retain(|(own, _), _| own != own_device_id);
    let r = sqlx::query("DELETE FROM sync_outbox_cursor").execute(pool).await
        .map_err(|e| format!("outbox: forget cursors: {}", e))?;
    Ok(r.rows_affected())
}

/// A number that stands for one user id, carried in a live-table slice's handout and
/// compared when its receipt comes back. Never 0: that is a handout from an older build.
pub fn identity_mark(user_id: &str) -> i64 {
    let d = Sha256::digest(user_id.as_bytes());
    let mut b = [0u8; 8];
    b.copy_from_slice(&d[..8]);
    (i64::from_be_bytes(b) & i64::MAX).max(1)
}

pub async fn cursor_row(pool: &SqlitePool, peer_device_id: &str) -> Result<Option<i64>, String> {
    sqlx::query_scalar(
        "SELECT last_outbox_id FROM sync_outbox_cursor WHERE peer_device_id = ?")
        .bind(peer_device_id).fetch_optional(pool).await
        .map_err(|e| format!("outbox: read cursor: {}", e))
}

pub async fn cursor_for(pool: &SqlitePool, peer_device_id: &str) -> Result<i64, String> {
    Ok(cursor_row(pool, peer_device_id).await?.unwrap_or(0))
}

pub async fn set_cursor(pool: &SqlitePool, peer_device_id: &str, through: i64) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO sync_outbox_cursor (peer_device_id, last_outbox_id, updated_at)
         VALUES (?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT (peer_device_id) DO UPDATE SET
            last_outbox_id = excluded.last_outbox_id, updated_at = excluded.updated_at")
        .bind(peer_device_id).bind(through)
        .execute(pool).await.map_err(|e| format!("outbox: write cursor: {}", e))?;
    Ok(())
}

/// Drop what every paired peer has acknowledged, and anything older than the retention
/// window. Returns the lowest outbox id still queued (None when the queue is empty), so a
/// caller can tell whether a peer's cursor fell behind what remains.
pub async fn prune_outbox(pool: &SqlitePool, paired_peer_ids: &[String]) -> Result<Option<i64>, String> {
    seal_deleted_text(pool).await?;
    if !paired_peer_ids.is_empty() {
        let in_clause = paired_peer_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        // A paired peer with no cursor row yet has acknowledged nothing: min is 0.
        let sql = format!(
            "SELECT COALESCE(MIN(COALESCE(c.last_outbox_id, 0)), 0)
             FROM (SELECT ? AS peer_device_id{}) p
             LEFT JOIN sync_outbox_cursor c ON c.peer_device_id = p.peer_device_id",
            " UNION ALL SELECT ?".repeat(paired_peer_ids.len() - 1));
        let _ = in_clause;
        let mut q = sqlx::query_scalar::<_, i64>(&sql);
        for p in paired_peer_ids { q = q.bind(p); }
        let acknowledged_by_all = q.fetch_one(pool).await.map_err(|e| format!("outbox: prune: {}", e))?;
        sqlx::query("DELETE FROM sync_outbox WHERE id <= ?")
            .bind(acknowledged_by_all)
            .execute(pool).await.map_err(|e| format!("outbox: prune acknowledged: {}", e))?;
    }
    let cutoff = Utc::now() - Duration::days(OUTBOX_RETENTION_DAYS);
    sqlx::query("DELETE FROM sync_outbox WHERE created_at < ?")
        .bind(cutoff.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .execute(pool).await.map_err(|e| format!("outbox: prune old: {}", e))?;
    let oldest: Option<i64> = sqlx::query_scalar("SELECT MIN(id) FROM sync_outbox")
        .fetch_one(pool).await.map_err(|e| format!("outbox: oldest: {}", e))?;
    Ok(oldest)
}

pub async fn inbox_cursor(pool: &SqlitePool, peer_device_id: &str) -> Result<Option<i64>, String> {
    sqlx::query_scalar("SELECT through FROM sync_inbox_cursor WHERE peer_device_id = ?")
        .bind(peer_device_id).fetch_optional(pool).await.map_err(|e| format!("outbox: read inbox cursor: {}", e))
}

async fn set_inbox_cursor(tx: &mut Transaction<'_, Sqlite>, peer_device_id: &str, through: i64) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO sync_inbox_cursor (peer_device_id, through, updated_at) VALUES (?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT (peer_device_id) DO UPDATE SET through = MAX(sync_inbox_cursor.through, excluded.through), updated_at = excluded.updated_at")
        .bind(peer_device_id).bind(through)
        .execute(&mut **tx).await.map_err(|e| format!("outbox: write inbox cursor: {}", e))?;
    Ok(())
}

/// The sender's cursor for `peer` is ahead of what the peer says it holds: forget it, so
/// the next drain treats the peer as first contact and sends the live tables.
pub async fn reset_cursor_if_ahead(pool: &SqlitePool, peer_device_id: &str, peer_knows: Option<i64>) -> Result<bool, String> {
    let ours = cursor_row(pool, peer_device_id).await?;
    let ahead = match (ours, peer_knows) { (Some(c), None) => c > 0, (Some(c), Some(k)) => c > k, (None, _) => false };
    if ahead {
        sqlx::query("DELETE FROM sync_outbox_cursor WHERE peer_device_id = ?").bind(peer_device_id)
            .execute(pool).await.map_err(|e| format!("outbox: reset cursor: {}", e))?;
        println!("[ZynkSync] outbox: {}… holds less than our cursor says (theirs {:?}, ours {:?}) — starting it over", &peer_device_id[..8.min(peer_device_id.len())], peer_knows, ours);
    }
    Ok(ahead)
}

// ============================================================================ receive

/// Apply one batch from a peer. One transaction; the suppress row keeps the triggers from
/// queuing any of it back. Returns the number of rows written or removed.
pub async fn apply_outbox_batch(pool: &SqlitePool, local_user_id: &str, batch: &OutboxBatch) -> Result<usize, String> {
    apply_outbox_batch_from(pool, local_user_id, None, batch).await.map(|(n, _)| n)
}

/// As above, from a known sender: records how far this device has now heard from it and
/// returns (applied, what it knew before).
pub async fn apply_outbox_batch_from(pool: &SqlitePool, local_user_id: &str, sender_device_id: Option<&str>, batch: &OutboxBatch) -> Result<(usize, Option<i64>), String> {
    let known_before = match sender_device_id { Some(id) => inbox_cursor(pool, id).await?, None => None };
    let mut tx = pool.begin().await.map_err(|e| format!("outbox: begin: {}", e))?;
    sqlx::query("INSERT OR IGNORE INTO sync_suppress (flag) VALUES (1)")
        .execute(&mut *tx).await.map_err(|e| format!("outbox: suppress: {}", e))?;

    let mut applied = 0usize;
    let mut touched_sessions: Vec<String> = Vec::new();

    for m in &batch.memories {
        if apply_memory(&mut tx, local_user_id, m).await? { applied += 1; }
    }
    for s in &batch.sessions {
        if apply_session(&mut tx, local_user_id, s).await? { applied += 1; }
        touched_sessions.push(s.session_id.clone());
    }
    for msg in &batch.messages {
        if apply_message(&mut tx, local_user_id, msg).await? { applied += 1; }
        if !touched_sessions.contains(&msg.session_id) { touched_sessions.push(msg.session_id.clone()); }
    }
    // Every memory's hash, built once per batch and only if a memory deletion is in it:
    // a tombstone also removes a copy of the same text under another name.
    let mut hash_index: Option<HashMap<String, Vec<(i32, Option<DateTime<Utc>>)>>> = None;
    for d in &batch.deletes {
        if apply_delete(&mut tx, d, &mut hash_index).await? { applied += 1; }
    }
    let mut keys_changed = false;
    for sec in &batch.secrets {
        if apply_secret(&mut tx, sec).await? { applied += 1; keys_changed = true; }
    }
    for link in &batch.links {
        if apply_link(&mut tx, link).await? { applied += 1; }
    }
    for sid in &touched_sessions {
        sqlx::query(
            "UPDATE conversation_sessions
             SET message_count = (SELECT COUNT(*) FROM conversation_messages WHERE session_id = ?)
             WHERE session_id = ?")
            .bind(sid).bind(sid)
            .execute(&mut *tx).await.map_err(|e| format!("outbox: recount: {}", e))?;
    }

    if let Some(id) = sender_device_id {
        set_inbox_cursor(&mut tx, id, batch.through).await?;
    }
    sqlx::query("DELETE FROM sync_suppress")
        .execute(&mut *tx).await.map_err(|e| format!("outbox: unsuppress: {}", e))?;
    tx.commit().await.map_err(|e| format!("outbox: commit: {}", e))?;

    // A memory from a device on another version came with a vector this device cannot
    // compare with its own (0034): they are made again in the background.
    #[cfg(not(test))]
    if batch.memories.iter().any(|m| m.embedding.is_some() && m.embedding_scheme.as_deref() != Some(crate::memory::EMBEDDING_SCHEME)) {
        let pool = pool.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::memory::renew_vectors(&pool).await { eprintln!("[Memory] renewal of stored vectors after sync: {}", e); }
        });
    }

    if keys_changed {
        if let Ok(guard) = crate::APP_HANDLE.lock() {
            if let Some(app) = guard.as_ref() {
                let _ = app.emit("api-keys-updated", serde_json::json!({}));
                let _ = app.emit("backup-key-updated", serde_json::json!({}));
                let _ = app.emit("kits-updated", serde_json::json!({}));
            }
        }
    }
    // Tell the screen which threads changed and which were deleted, so an open thread
    // that was deleted on another device closes instead of being written into (D13).
    let deleted_threads: Vec<&str> = batch.deletes.iter()
        .filter(|d| d.table_name == "conversation_sessions").map(|d| d.row_sync_id.as_str()).collect();
    // A thread deleted on another device takes the pictures this device kept for it.
    for sid in &deleted_threads { crate::thread_pictures::forget(&crate::thread_pictures::root(), sid); }
    if !deleted_threads.is_empty() || !touched_sessions.is_empty() {
        if let Ok(guard) = crate::APP_HANDLE.lock() {
            if let Some(app) = guard.as_ref() {
                let _ = app.emit("zynksync-threads-changed",
                    serde_json::json!({ "deleted": deleted_threads, "touched": touched_sessions }));
            }
        }
    }
    // If the deletions emptied the device, drop the Einstein demo persona too, as Clear
    // All does; the old sync path did this and the model otherwise kept addressing the
    // user as "Albert" with no demo memories left (KI-048 follow-up, 2026-09-12).
    if batch.deletes.iter().any(|d| d.table_name == "memories") {
        let remaining: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memories")
            .fetch_one(pool).await.unwrap_or(1);
        if remaining == 0 {
            crate::db::remove_demo_persona_profile();
        }
    }
    Ok((applied, known_before))
}

/// Upsert a memory by sync_id. Unknown sync_id: match by content and adopt the incoming
/// name (permanent — same text is the same memory), else insert under a fresh local id.
/// Last-write-wins by updated_at. A memory this device deleted (tombstoned) and has not
/// since restored is not brought back by a stale copy.
async fn apply_memory(tx: &mut Transaction<'_, Sqlite>, local_user_id: &str, m: &SyncMemory) -> Result<bool, String> {
    let Some(sync_id) = m.sync_id.as_deref() else {
        return Err("outbox: memory without a sync_id".into());
    };
    let embedding: Option<Vec<u8>> = m.embedding.as_ref().map(|v| v.iter().flat_map(|f| f.to_le_bytes()).collect());
    // The scheme the sender's vector was made with (0034); none from a version before 2026-12-26.
    let scheme: Option<&str> = embedding.as_ref().and(m.embedding_scheme.as_deref());
    let tags = m.tags.clone().unwrap_or_else(|| "[]".to_string());

    let existing: Option<(i32, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, updated_at FROM memories WHERE sync_id = ?")
        .bind(sync_id).fetch_optional(&mut **tx).await.map_err(|e| format!("outbox: find memory: {}", e))?;

    // A kit's row (a grocery item, a task, a food log entry) is one row by its sync_id and
    // by nothing else (database review, 2026-12-10). Until then a second "1 cup coffee"
    // logged on the phone took over the first one's row on the desktop, and the food log
    // counted two on one device and one on the other.
    let is_kit = m.source_type.as_deref() == Some("kit");
    let existing = match existing {
        Some(e) => Some(e),
        None if is_kit => None,
        None => {
            // Reconcile by content and adopt the incoming name.
            let by_content: Option<(i32, Option<DateTime<Utc>>)> = sqlx::query_as(
                "SELECT id, updated_at FROM memories WHERE content = ? AND COALESCE(source_type, '') != 'kit' ORDER BY id LIMIT 1")
                .bind(&m.content).fetch_optional(&mut **tx).await.map_err(|e| format!("outbox: find by content: {}", e))?;
            if let Some((id, _)) = by_content {
                sqlx::query("UPDATE memories SET sync_id = ? WHERE id = ?")
                    .bind(sync_id).bind(id)
                    .execute(&mut **tx).await.map_err(|e| format!("outbox: adopt sync_id: {}", e))?;
            }
            by_content
        }
    };

    match existing {
        Some((id, local_updated)) => {
            if let (Some(theirs), Some(ours)) = (m.updated_at, local_updated) {
                if theirs < ours { return Ok(false); }
            }
            // Whose vector is kept. One made with this version's scheme is taken as it comes.
            // One of another scheme cannot be compared with this device's own vectors: when
            // this device already holds a vector of its own scheme for the same words, it
            // keeps that; otherwise the row is stored as it came, with the sender's scheme,
            // and `memory::renew_vectors` makes its vector again after the batch.
            let keep_ours = scheme != Some(crate::memory::EMBEDDING_SCHEME)
                && sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM memories WHERE id = ? AND content = ? AND COALESCE(title, '') = COALESCE(?, '') AND embedding IS NOT NULL AND embedding_scheme = ?")
                    .bind(id).bind(&m.content).bind(&m.title).bind(crate::memory::EMBEDDING_SCHEME)
                    .fetch_one(&mut **tx).await.map_err(|e| format!("outbox: own vector: {}", e))? > 0;
            sqlx::query(
                "UPDATE memories SET
                    session_id = ?, content = ?, title = ?, source_type = ?, created_at = ?, updated_at = ?,
                    parent_scroll_id = ?, chunk_index = ?, namespace = ?, is_syncable = ?, is_shareable = ?,
                    embedding = CASE WHEN ? THEN embedding ELSE ? END,
                    embedding_scheme = CASE WHEN ? THEN embedding_scheme ELSE ? END,
                    is_ephemeral = ?, expires_at = ?, sentiment_score = ?, sentiment_label = ?,
                    event_type = ?, event_date = ?, entities_detected = ?, original_text = ?,
                    collection_id = ?, memory_placement = ?, external_id = ?, temporal_status = ?,
                    provenance_json = ?, tags = ?, checkin_asked_at = ?, checkin_answer = ?
                 WHERE id = ?")
                .bind(&m.session_id).bind(&m.content).bind(&m.title).bind(&m.source_type)
                .bind(m.created_at).bind(m.updated_at.unwrap_or(m.created_at))
                .bind(m.parent_scroll_id).bind(m.chunk_index).bind(&m.namespace).bind(m.is_syncable)
                .bind(m.is_shareable.unwrap_or(false))
                .bind(keep_ours).bind(&embedding).bind(keep_ours).bind(scheme)
                .bind(m.is_ephemeral.unwrap_or(false)).bind(m.expires_at)
                .bind(m.sentiment_score.unwrap_or(0.0)).bind(m.sentiment_label.clone().unwrap_or_else(|| "neutral".into()))
                .bind(&m.event_type).bind(m.event_date)
                .bind(m.entities_detected.as_ref().map(|v| v.to_string()).unwrap_or_else(|| "[]".into()))
                .bind(&m.original_text).bind(&m.collection_id).bind(&m.memory_placement).bind(&m.external_id)
                .bind(&m.temporal_status).bind(&m.provenance_json).bind(&tags)
                .bind(&m.checkin_asked_at).bind(&m.checkin_answer)
                .bind(id)
                .execute(&mut **tx).await.map_err(|e| format!("outbox: update memory: {}", e))?;
            Ok(true)
        }
        None => {
            // Deleted here and not restored since: a stale copy does not bring it back.
            let tombstoned: Option<String> = sqlx::query_scalar(
                "SELECT deleted_at FROM deleted_memory_hashes WHERE content_hash = ?")
                .bind(if is_kit { kit_tombstone_key(sync_id) } else { content_hash(&m.content) })
                .fetch_optional(&mut **tx).await.map_err(|e| format!("outbox: tombstone check: {}", e))?;
            if let Some(deleted_at) = tombstoned {
                let deleted_at = deleted_at.parse::<DateTime<Utc>>().ok();
                let theirs = m.updated_at.unwrap_or(m.created_at);
                if deleted_at.map_or(true, |d| theirs <= d) { return Ok(false); }
            }
            sqlx::query(
                "INSERT INTO memories (user_id, session_id, content, title, source_type, created_at, updated_at,
                    parent_scroll_id, chunk_index, namespace, is_syncable, is_shareable,
                    embedding, is_ephemeral, expires_at, sentiment_score, sentiment_label,
                    event_type, event_date, entities_detected, original_text,
                    collection_id, memory_placement, external_id, temporal_status, provenance_json,
                    tags, sync_id, checkin_asked_at, checkin_answer, embedding_scheme)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
                .bind(local_user_id).bind(&m.session_id).bind(&m.content).bind(&m.title).bind(&m.source_type)
                .bind(m.created_at).bind(m.updated_at.unwrap_or(m.created_at))
                .bind(m.parent_scroll_id).bind(m.chunk_index).bind(&m.namespace).bind(m.is_syncable)
                .bind(m.is_shareable.unwrap_or(false))
                .bind(&embedding).bind(m.is_ephemeral.unwrap_or(false)).bind(m.expires_at)
                .bind(m.sentiment_score.unwrap_or(0.0)).bind(m.sentiment_label.clone().unwrap_or_else(|| "neutral".into()))
                .bind(&m.event_type).bind(m.event_date)
                .bind(m.entities_detected.as_ref().map(|v| v.to_string()).unwrap_or_else(|| "[]".into()))
                .bind(&m.original_text).bind(&m.collection_id).bind(&m.memory_placement).bind(&m.external_id)
                .bind(&m.temporal_status).bind(&m.provenance_json).bind(&tags).bind(sync_id)
                .bind(&m.checkin_asked_at).bind(&m.checkin_answer).bind(scheme)
                .execute(&mut **tx).await.map_err(|e| format!("outbox: insert memory: {}", e))?;
            Ok(true)
        }
    }
}

/// A session's sync_id is its session_id, so the upsert key is the same either way.
async fn apply_session(tx: &mut Transaction<'_, Sqlite>, local_user_id: &str, s: &SyncConversationSession) -> Result<bool, String> {
    let sync_id = s.sync_id.clone().unwrap_or_else(|| s.session_id.clone());
    if session_is_deleted(tx, &s.session_id).await? {
        return Ok(false); // deleted here (or told of the deletion); a stale copy must not revive it
    }
    // Whose title stands (database review, 2026-12-10). A title the person typed is never
    // replaced by one the app made, on any device; a typed one replaces the app's. Between
    // two of the same kind the one set later stands. A title of no known time, from a
    // peer on an older version or from before 0032, follows the old rule: the side whose
    // thread was written to last. Until now only that old rule existed and the typed
    // mark did not travel, so the phone's own naming at the third exchange replaced a
    // title typed on the desktop.
    const TAKE_TITLE: &str = "(CASE
            WHEN conversation_sessions.title_by_user = 1 AND EXCLUDED.title_by_user = 0 THEN 0
            WHEN EXCLUDED.title_by_user = 1 AND conversation_sessions.title_by_user = 0 THEN 1
            WHEN EXCLUDED.title_at IS NOT NULL AND conversation_sessions.title_at IS NOT NULL
                THEN EXCLUDED.title_at > conversation_sessions.title_at
            WHEN EXCLUDED.title_at IS NOT NULL THEN 1
            ELSE EXCLUDED.last_active >= conversation_sessions.last_active END)";
    let sql = format!(
        "INSERT INTO conversation_sessions
             (session_id, user_id, title, started_at, last_active, message_count,
              model_backend, containment_mode, sync_id, pinned, pinned_at, closed_at, title_by_user, title_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (session_id) DO UPDATE SET
             -- A close follows its newest press of New (0029), the same rule as a pin.
             closed_at        = CASE WHEN EXCLUDED.closed_at IS NOT NULL
                                      AND (conversation_sessions.closed_at IS NULL OR EXCLUDED.closed_at > conversation_sessions.closed_at)
                                     THEN EXCLUDED.closed_at ELSE conversation_sessions.closed_at END,
             -- A pin follows its newest change (0025): the incoming one wins only when it is
             -- dated and later than ours; an older peer that sends no pin leaves ours alone.
             pinned           = CASE WHEN EXCLUDED.pinned_at IS NOT NULL
                                      AND (conversation_sessions.pinned_at IS NULL OR EXCLUDED.pinned_at > conversation_sessions.pinned_at)
                                     THEN EXCLUDED.pinned ELSE conversation_sessions.pinned END,
             pinned_at        = CASE WHEN EXCLUDED.pinned_at IS NOT NULL
                                      AND (conversation_sessions.pinned_at IS NULL OR EXCLUDED.pinned_at > conversation_sessions.pinned_at)
                                     THEN EXCLUDED.pinned_at ELSE conversation_sessions.pinned_at END,
             title            = CASE WHEN {take} THEN COALESCE(EXCLUDED.title, conversation_sessions.title)
                                     ELSE conversation_sessions.title END,
             title_by_user    = CASE WHEN {take} AND EXCLUDED.title IS NOT NULL THEN EXCLUDED.title_by_user
                                     ELSE conversation_sessions.title_by_user END,
             title_at         = CASE WHEN {take} AND EXCLUDED.title IS NOT NULL THEN EXCLUDED.title_at
                                     ELSE conversation_sessions.title_at END,
             last_active      = MAX(EXCLUDED.last_active, conversation_sessions.last_active),
             model_backend    = COALESCE(EXCLUDED.model_backend, conversation_sessions.model_backend),
             containment_mode = COALESCE(EXCLUDED.containment_mode, conversation_sessions.containment_mode),
             sync_id          = COALESCE(conversation_sessions.sync_id, EXCLUDED.sync_id)", take = TAKE_TITLE);
    sqlx::query(&sql)
        .bind(&s.session_id).bind(local_user_id).bind(&s.title).bind(s.started_at).bind(s.last_active)
        .bind(s.message_count).bind(&s.model_backend).bind(&s.containment_mode).bind(&sync_id)
        .bind(s.pinned.unwrap_or(false) as i64).bind(&s.pinned_at).bind(&s.closed_at)
        .bind(s.title_by_user.unwrap_or(false) as i64).bind(&s.title_at)
        .execute(&mut **tx).await.map_err(|e| format!("outbox: upsert session {}: {}", s.session_id, e))?;
    Ok(true)
}

/// Upsert a message by sync_id. Unknown sync_id: match by the 0011 key (session, role,
/// second, content) and adopt the incoming name; else insert. The local copy may already
/// carry a name of its own (the 0013 backfill named every row), so the match must not
/// require it to be unnamed — that mistake returned 500s on the first device pass. The thread must exist here
/// (its session travels in the same or an earlier batch); if it does not, the message
/// waits for the next batch rather than failing the whole one.
async fn apply_message(tx: &mut Transaction<'_, Sqlite>, local_user_id: &str, msg: &SyncConversationMessage) -> Result<bool, String> {
    let Some(sync_id) = msg.sync_id.as_deref() else {
        return Err("outbox: message without a sync_id".into());
    };
    if session_is_deleted(tx, &msg.session_id).await? {
        return Ok(false); // its thread was deleted; the message must not recreate anything
    }
    let existing: Option<i64> = sqlx::query_scalar("SELECT id FROM conversation_messages WHERE sync_id = ?")
        .bind(sync_id).fetch_optional(&mut **tx).await.map_err(|e| format!("outbox: find message: {}", e))?;
    let existing = match existing {
        Some(id) => Some(id),
        None => {
            let by_key: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM conversation_messages
                 WHERE session_id = ? AND role = ? AND created_at = ? AND content = ?
                 LIMIT 1")
                .bind(&msg.session_id).bind(&msg.role).bind(msg.created_at).bind(&msg.content)
                .fetch_optional(&mut **tx).await.map_err(|e| format!("outbox: find by key: {}", e))?;
            if let Some(id) = by_key {
                sqlx::query("UPDATE conversation_messages SET sync_id = ? WHERE id = ?")
                    .bind(sync_id).bind(id)
                    .execute(&mut **tx).await.map_err(|e| format!("outbox: adopt message sync_id: {}", e))?;
            }
            by_key
        }
    };
    match existing {
        Some(id) => {
            sqlx::query(
                "UPDATE conversation_messages SET content = ?, model_backend = ?, containment_mode = ?,
                    entry_hash = ?, prev_hash = ?, sources_json = COALESCE(?, sources_json),
                    input_mode = COALESCE(?, input_mode)
                 WHERE id = ?")
                .bind(&msg.content).bind(&msg.model_backend).bind(&msg.containment_mode)
                .bind(&msg.entry_hash).bind(&msg.prev_hash).bind(&msg.sources_json).bind(&msg.input_mode).bind(id)
                .execute(&mut **tx).await.map_err(|e| format!("outbox: update message: {}", e))?;
            Ok(true)
        }
        None => {
            let thread_exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM conversation_sessions WHERE session_id = ?")
                .bind(&msg.session_id).fetch_one(&mut **tx).await.map_err(|e| e.to_string())?;
            if thread_exists == 0 {
                eprintln!("[ZynkSync] outbox: message for unknown thread {} held for a later batch", msg.session_id);
                return Ok(false);
            }
            sqlx::query(
                "INSERT INTO conversation_messages
                     (session_id, user_id, role, content, created_at,
                      model_backend, containment_mode, entry_hash, prev_hash, sync_id, sources_json, input_mode)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
                .bind(&msg.session_id).bind(local_user_id).bind(&msg.role).bind(&msg.content).bind(msg.created_at)
                .bind(&msg.model_backend).bind(&msg.containment_mode).bind(&msg.entry_hash).bind(&msg.prev_hash)
                .bind(sync_id).bind(&msg.sources_json).bind(msg.input_mode.as_deref().unwrap_or("typed"))
                .execute(&mut **tx).await.map_err(|e| format!("outbox: insert message: {}", e))?;
            Ok(true)
        }
    }
}

/// Newest wins (Matt, 2026-10-01): a key arriving with a later updated_at than this
/// device's row replaces it, in the table and in the environment; an older one is ignored.
/// A key this device has never held is taken. The backup key goes to its file, not .env.
async fn apply_secret(tx: &mut Transaction<'_, Sqlite>, sec: &SyncSecret) -> Result<bool, String> {
    let is_backup_key = sec.name == crate::commands::models::BACKUP_KEY_PUSH_NAME;
    let is_wake_profile = sec.name == crate::wake_profile::WAKE_PROFILE_PUSH_NAME;
    // The backup key and the voice profile go to their files, not to .env.
    // A kit's switch and answers (2026-11-28) go to app_settings, not to .env.
    let is_kit = crate::kits::is_kit_setting(&sec.name);
    let to_file = is_backup_key || is_wake_profile || is_kit;
    if !to_file && !crate::commands::models::PROPAGATABLE_KEYS.contains(&sec.name.as_str()) {
        eprintln!("[ZynkSync] outbox: key '{}' is not propagatable, ignored", sec.name);
        return Ok(false);
    }
    // A device signed in to Zynk Backup holds no settings of a storage of its own
    // (`forget_own_storage_when_signed_in`), and takes none from a paired device that still does.
    if crate::commands::models::OWN_STORAGE_KEYS.contains(&sec.name.as_str()) && crate::commands::models::own_storage_retired() {
        return Ok(false);
    }
    let ours: Option<(String, DateTime<Utc>, i64)> = sqlx::query_as("SELECT value, updated_at, revision FROM sync_secrets WHERE name = ?")
        .bind(&sec.name).fetch_optional(&mut **tx).await.map_err(|e| format!("outbox: read secret: {}", e))?;
    if let Some((value, at, rev)) = &ours {
        // Ours stands when it is the higher revision; at equal revisions the later time;
        // at equal time the greater value, so two devices never flip-flop (KI-081).
        let theirs_wins = (sec.revision, sec.updated_at, &sec.value) > (*rev, *at, value);
        if !theirs_wins {
            // Ours stands. If it is the same value, make sure the environment agrees — a
            // row recorded from a key file that was later edited by hand would otherwise
            // leave the two apart. (Also what makes b02 deterministic: both harness peers
            // share one process environment, so the phone "already holds" the key.)
            if value == &sec.value && !to_file {
                let have = std::env::var(&sec.name).ok();
                if have.as_deref() != Some(sec.value.as_str()) {
                    crate::commands::models::apply_env_key(&sec.name, &sec.value)?;
                } else {
                    let env_path = crate::db::get_app_data_dir().join(".env");
                    let on_disk = std::fs::read_to_string(&env_path).unwrap_or_default();
                    if !on_disk.lines().any(|l| l == crate::env_file::format_line(&sec.name, &sec.value)) {
                        crate::commands::models::apply_env_key(&sec.name, &sec.value)?;
                    }
                }
            }
            return Ok(false);
        }
    }
    sqlx::query(
        "INSERT INTO sync_secrets (name, value, updated_at, sync_id, revision) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (name) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at, revision = excluded.revision")
        .bind(&sec.name).bind(&sec.value).bind(sec.updated_at).bind(&sec.name).bind(sec.revision)
        .execute(&mut **tx).await.map_err(|e| format!("outbox: store secret: {}", e))?;
    if is_kit {
        crate::kits::apply_shared_setting(tx, &sec.name, &sec.value).await?;
        println!("[ZynkSync] kit setting {} received", sec.name);
        return Ok(true);
    } else if is_backup_key {
        crate::commands::backup::install_pushed_backup_key(&sec.value)?;
    } else if is_wake_profile {
        // From a device on an older build. A phone that has a profile keeps its own
        // (2026-11-26); one without takes it, and the wake service decides whether a
        // profile taught on another phone model enforces (it does not).
        if crate::wake_profile::has_wake_profile() {
            println!("[ZynkSync] voice profile received; this device keeps the one taught here");
        } else {
            crate::wake_profile::install_wake_profile(&sec.value)?;
        }
    } else {
        crate::commands::models::apply_env_key(&sec.name, &sec.value)?;
    }
    println!("[ZynkSync] ✓ Key {} received ({})", sec.name, if ours.is_some() { "newer than ours" } else { "new here" });
    Ok(true)
}

/// Upsert a link by sync_id, resolving its two memories by theirs. If either memory is
/// not here yet (it may be in a later slice), the link waits for a later batch. An unknown
/// sync_id is matched by (source, target, relation) and adopts the incoming name.
async fn apply_link(tx: &mut Transaction<'_, Sqlite>, link: &SyncLink) -> Result<bool, String> {
    let source: Option<i64> = sqlx::query_scalar("SELECT id FROM memories WHERE sync_id = ?")
        .bind(&link.source_sync_id).fetch_optional(&mut **tx).await.map_err(|e| format!("outbox: link source: {}", e))?;
    let target: Option<i64> = sqlx::query_scalar("SELECT id FROM memories WHERE sync_id = ?")
        .bind(&link.target_sync_id).fetch_optional(&mut **tx).await.map_err(|e| format!("outbox: link target: {}", e))?;
    let (Some(source), Some(target)) = (source, target) else {
        eprintln!("[ZynkSync] outbox: link {} waits — one of its memories is not here yet", &link.sync_id[..8.min(link.sync_id.len())]);
        return Ok(false);
    };
    if source == target { return Ok(false); }
    // An older device may still name a type from before migration 0022; a type that is no
    // longer stored is consumed without a row.
    let Some(relation_type) = crate::memory::normalize_relation_type(&link.relation_type) else { return Ok(true); };
    let existing: Option<i64> = sqlx::query_scalar("SELECT id FROM memory_links WHERE sync_id = ?")
        .bind(&link.sync_id).fetch_optional(&mut **tx).await.map_err(|e| format!("outbox: find link: {}", e))?;
    let existing = match existing {
        Some(id) => Some(id),
        None => {
            let by_key: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM memory_links WHERE source_memory_id = ? AND target_memory_id = ? AND relation_type = ? LIMIT 1")
                .bind(source).bind(target).bind(relation_type)
                .fetch_optional(&mut **tx).await.map_err(|e| format!("outbox: find link by key: {}", e))?;
            if let Some(id) = by_key {
                sqlx::query("UPDATE memory_links SET sync_id = ? WHERE id = ?").bind(&link.sync_id).bind(id)
                    .execute(&mut **tx).await.map_err(|e| format!("outbox: adopt link sync_id: {}", e))?;
            }
            by_key
        }
    };
    match existing {
        Some(id) => {
            sqlx::query("UPDATE memory_links SET confidence = ?, notes = ?, created_by = ? WHERE id = ?")
                .bind(link.confidence).bind(&link.notes).bind(&link.created_by).bind(id)
                .execute(&mut **tx).await.map_err(|e| format!("outbox: update link: {}", e))?;
        }
        None => {
            sqlx::query(
                "INSERT INTO memory_links (source_memory_id, target_memory_id, relation_type, confidence, notes, created_by, created_at, sync_id)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
                .bind(source).bind(target).bind(relation_type).bind(link.confidence).bind(&link.notes)
                .bind(&link.created_by).bind(&link.created_at).bind(&link.sync_id)
                .execute(&mut **tx).await.map_err(|e| format!("outbox: insert link: {}", e))?;
        }
    }
    Ok(true)
}

/// Forget a row by sync_id. A memory's tombstone hash is recorded as well, so the old
/// sync paths (until step 5) and a stale copy arriving later both respect the deletion.
/// Has this thread been deleted here, or has a deletion of it been applied here?
async fn session_is_deleted(tx: &mut Transaction<'_, Sqlite>, session_id: &str) -> Result<bool, String> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deleted_sessions WHERE session_id = ?")
        .bind(session_id).fetch_one(&mut **tx).await.map_err(|e| format!("outbox: tombstone check: {}", e))?;
    Ok(n > 0)
}

/// sha256 of every memory's content -> (id, updated_at), for deleting by text. A kit's
/// rows are left out: one of them is deleted by its sync_id alone.
async fn memory_hash_index(tx: &mut Transaction<'_, Sqlite>) -> Result<HashMap<String, Vec<(i32, Option<DateTime<Utc>>)>>, String> {
    let rows: Vec<(i32, String, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, content, updated_at FROM memories WHERE COALESCE(source_type, '') != 'kit'")
        .fetch_all(&mut **tx).await.map_err(|e| format!("outbox: hash index: {}", e))?;
    let mut index: HashMap<String, Vec<(i32, Option<DateTime<Utc>>)>> = HashMap::new();
    for (id, content, updated) in rows {
        index.entry(content_hash(&content)).or_default().push((id, updated));
    }
    Ok(index)
}

async fn apply_delete(
    tx: &mut Transaction<'_, Sqlite>, d: &SyncTombstone,
    hash_index: &mut Option<HashMap<String, Vec<(i32, Option<DateTime<Utc>>)>>>,
) -> Result<bool, String> {
    let affected = match d.table_name.as_str() {
        "memories" => {
            let deleted_at = d.deleted_at.unwrap_or_else(Utc::now);
            if let Some(h) = &d.content_hash {
                // Keep the earlier of the two times when both sides know of it. Devices
                // on the old code stamped a received deletion with the moment it was
                // applied, not the moment it was made (the laptop holds eleven stamped
                // 17:29 on 2026-10-14 for deletions made days before); taking the later
                // time would let such a stamp outrank a copy re-added in between.
                sqlx::query(
                    "INSERT INTO deleted_memory_hashes (content_hash, deleted_at) VALUES (?, ?)
                     ON CONFLICT (content_hash) DO UPDATE SET deleted_at = MIN(deleted_at, excluded.deleted_at)")
                    .bind(h).bind(deleted_at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
                    .execute(&mut **tx).await.map_err(|e| format!("outbox: record tombstone: {}", e))?;
            }
            let mut n = 0u64;
            if !d.row_sync_id.is_empty() {
                n += sqlx::query("DELETE FROM memories WHERE sync_id = ?")
                    .bind(&d.row_sync_id).execute(&mut **tx).await
                    .map_err(|e| format!("outbox: delete memory: {}", e))?.rows_affected();
            }
            // A deletion that names its row and carries no text is a kit's row. Its record
            // is kept under the row's name, with the time the deletion was made: the
            // trigger stamped this device's clock a moment ago if the row was here. With
            // no row here, the later of two known deletions stands.
            if d.content_hash.is_none() && !d.row_sync_id.is_empty() {
                let sql = if n > 0 {
                    "INSERT INTO deleted_memory_hashes (content_hash, deleted_at) VALUES (?, ?)
                     ON CONFLICT (content_hash) DO UPDATE SET deleted_at = excluded.deleted_at"
                } else {
                    "INSERT INTO deleted_memory_hashes (content_hash, deleted_at) VALUES (?, ?)
                     ON CONFLICT (content_hash) DO UPDATE SET deleted_at = MAX(deleted_at, excluded.deleted_at)"
                };
                sqlx::query(sql)
                    .bind(kit_tombstone_key(&d.row_sync_id)).bind(deleted_at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
                    .execute(&mut **tx).await.map_err(|e| format!("outbox: record row tombstone: {}", e))?;
            }
            // The same text under another name, unless it was changed after the deletion.
            if let Some(h) = &d.content_hash {
                if hash_index.is_none() { *hash_index = Some(memory_hash_index(tx).await?); }
                let copies = hash_index.as_ref().and_then(|i| i.get(h)).cloned().unwrap_or_default();
                for (id, updated) in copies {
                    if updated.map_or(true, |u| u <= deleted_at) {
                        n += sqlx::query("DELETE FROM memories WHERE id = ?")
                            .bind(id).execute(&mut **tx).await
                            .map_err(|e| format!("outbox: delete memory copy: {}", e))?.rows_affected();
                    }
                }
            }
            n
        }
        "conversation_sessions" => {
            // A thread's sync_id is its session_id (0013). Tombstone first, so a reply
            // saved into it on this device, or a stale copy from a peer, cannot bring it back.
            sqlx::query("INSERT OR IGNORE INTO deleted_sessions (session_id) VALUES (?)")
                .bind(&d.row_sync_id).execute(&mut **tx).await.map_err(|e| format!("outbox: record session tombstone: {}", e))?;
            sqlx::query("DELETE FROM conversation_messages WHERE session_id = ?")
                .bind(&d.row_sync_id).execute(&mut **tx).await.map_err(|e| format!("outbox: delete thread messages: {}", e))?;
            sqlx::query("DELETE FROM conversation_sessions WHERE sync_id = ?")
                .bind(&d.row_sync_id).execute(&mut **tx).await
                .map_err(|e| format!("outbox: delete session: {}", e))?.rows_affected()
        }
        "conversation_messages" => sqlx::query("DELETE FROM conversation_messages WHERE sync_id = ?")
            .bind(&d.row_sync_id).execute(&mut **tx).await
            .map_err(|e| format!("outbox: delete message: {}", e))?.rows_affected(),
        "memory_links" => sqlx::query("DELETE FROM memory_links WHERE sync_id = ?")
            .bind(&d.row_sync_id).execute(&mut **tx).await
            .map_err(|e| format!("outbox: delete link: {}", e))?.rows_affected(),
        "sync_secrets" => {
            let n = sqlx::query("DELETE FROM sync_secrets WHERE name = ?")
                .bind(&d.row_sync_id).execute(&mut **tx).await
                .map_err(|e| format!("outbox: delete secret: {}", e))?.rows_affected();
            if n > 0 && d.row_sync_id != crate::commands::models::BACKUP_KEY_PUSH_NAME {
                crate::commands::models::remove_env_key(&d.row_sync_id)?;
            }
            n
        }
        other => { eprintln!("[ZynkSync] outbox: delete for unknown table {}", other); 0 }
    };
    Ok(affected > 0)
}

// ============================================================================ drain

impl ZynkSyncService {
    /// Build the next batch for one peer: a slice of the live tables for a peer at first
    /// contact or behind the queue, otherwise the queued rows past its cursor. None when
    /// nothing is queued. Nothing moves until `acknowledge_batch` has the peer's receipt.
    /// Shared by the push (`drain_outbox_to`) and the pull reply (`handle_pull_outbox`).
    pub(crate) async fn prepare_batch_for(&self, peer_device_id: &str, peer_name: &str, user_id: &str) -> Result<Option<Prepared>, String> {
        if let Err(e) = seed_secrets_from_env(&self.db_pool).await {
            eprintln!("[ZynkSync] outbox: could not record this device's keys: {}", e);
        }
        // The rows are picked under the id this device has now, whatever the caller was
        // holding: a caller with an older id would pick only what is left under that one.
        let own_user_id = self.user_id().unwrap_or_default();
        let user_id: &str = if own_user_id.is_empty() { user_id } else { &own_user_id };

        // Two cases get the live tables rather than the queue: a peer this device has
        // never drained to (first contact — the queue only holds changes made since the
        // outbox existed, and rows that predate it would otherwise never move; found on
        // the first device pass, 2026-10-01), and a peer whose cursor points before what
        // the queue still holds (it missed rows that were pruned). Either way the cursor
        // then starts at the queue's current end, and the queue takes over from there.
        let cursor = cursor_row(&self.db_pool, peer_device_id).await?;
        let (oldest, newest): (Option<i64>, Option<i64>) = sqlx::query_as("SELECT MIN(id), MAX(id) FROM sync_outbox")
            .fetch_one(&self.db_pool).await.map_err(|e| e.to_string())?;
        let behind = match (cursor, oldest) { (Some(c), Some(o)) => c + 1 < o, _ => false };
        if cursor.is_none() || behind {
            // Capped like every other batch, one slice per sync cycle (KI-068); the
            // cursor is written only after the last slice, so a restart starts over.
            let key = (self.identity().device_id, peer_device_id.to_string());
            let (offset, through) = FULL_SEND_OFFSET.lock().unwrap().get(&key).copied()
                .unwrap_or((0, newest.unwrap_or(0)));
            let (batch, total, covered) = build_full_resend(&self.db_pool, user_id, through, offset, OUTBOX_BATCH_ROWS as usize).await?;
            println!("[ZynkSync] outbox: {} to {} — live tables rows {}..{} of {}{} (queue {:?}..{:?})",
                if cursor.is_none() { "first contact" } else { "behind the queue" }, peer_name,
                offset, offset + covered, total, if batch.secrets.is_empty() { String::new() } else { format!(" + {} key(s)", batch.secrets.len()) }, oldest, newest);
            return Ok(Some(Prepared { batch, handout: Handout { through, cursor: identity_mark(user_id), full: Some(FullSlice { next: offset + covered, total }) } }));
        }

        // One batch per call, as the history push was capped before (KI-068): a sync
        // cycle carries at most OUTBOX_BATCH_ROWS queued rows and the rest goes next
        // cycle, so one request can never outgrow the receiver's limit and one sync call
        // never runs unbounded. The auto-sync timer drains a long queue over its cycles.
        let cursor = cursor_for(&self.db_pool, peer_device_id).await?;
        Ok(build_batch(&self.db_pool, cursor).await?
            .map(|batch| { let through = batch.through; Prepared { batch, handout: Handout { through, cursor, full: None } } }))
    }

    /// Record the peer's receipt for a prepared batch: advance a full send by one slice, or
    /// move the cursor (or start the peer over when it knew less than the cursor claimed).
    /// Returns true when more slices of a full send follow.
    pub(crate) async fn acknowledge_batch(&self, peer_device_id: &str, peer_name: &str, handout: &Handout, receipt: &OutboxReceipt) -> Result<bool, String> {
        if let Some(full) = &handout.full {
            let key = (self.identity().device_id, peer_device_id.to_string());
            // A slice picked under a user id this device no longer has held only what
            // stood under that id. Its receipt, arriving after the change, must not mark
            // the peer as served (KI-240): the live tables start over on the next call.
            if handout.cursor != 0 && handout.cursor != identity_mark(&self.user_id().unwrap_or_default()) {
                println!("[ZynkSync] outbox: a slice for {} was picked under an earlier user id — not counted, starting it over", peer_name);
                FULL_SEND_OFFSET.lock().unwrap().remove(&key);
                return Ok(true);
            }
            if full.next >= full.total {
                FULL_SEND_OFFSET.lock().unwrap().remove(&key);
                set_cursor(&self.db_pool, peer_device_id, handout.through).await?;
                return Ok(false);
            }
            FULL_SEND_OFFSET.lock().unwrap().insert(key, (full.next, handout.through));
            prune_outbox(&self.db_pool, &self.paired_peer_ids().await).await?;
            return Ok(true); // the rest of the live tables goes on the next call, a second later
        }
        // The peer applied this batch, but if it knew less beforehand than our cursor
        // claimed (a restored install), what we skipped must go again: start it over
        // next cycle rather than record this batch as the new cursor.
        let cursor = handout.cursor;
        if receipt.known_before.map_or(true, |k| k < cursor) && cursor > 0 {
            println!("[ZynkSync] outbox: {} knew {:?} of our batches, our cursor said {} — starting it over", peer_name, receipt.known_before, cursor);
            sqlx::query("DELETE FROM sync_outbox_cursor WHERE peer_device_id = ?").bind(peer_device_id)
                .execute(&self.db_pool).await.map_err(|e| e.to_string())?;
        } else {
            set_cursor(&self.db_pool, peer_device_id, receipt.through.max(handout.through)).await?;
        }
        Ok(false)
    }

    /// Send this device's queue to one peer, one batch per call, moving the cursor only
    /// on acknowledgement. Returns what was sent and what the peer reported applying.
    pub async fn drain_outbox_to(&self, peer_device_id: &str, user_id: &str) -> Result<DrainOutcome, String> {
        let peer = {
            let peers = self.transport.peers.read().await;
            peers.get(peer_device_id).cloned().ok_or_else(|| format!("Peer {} not found", peer_device_id))?
        };
        if !peer.paired {
            return Err(format!("Device {} is not paired", peer.device_name));
        }
        // A peer that refused a connection in the last two minutes and has sent no
        // heartbeat is off; building it a 300-row slice every cycle only to fail the
        // connect again costs a phone CPU for nothing (the closed laptop, 2026-10-02).
        if !peer.is_online {
            let recent = self.transport.last_conn_error_logged.read().await.get(peer_device_id)
                .map(|t| Utc::now().signed_duration_since(*t).num_seconds() < 120).unwrap_or(false);
            if recent {
                return Ok(DrainOutcome { skipped: true, ..Default::default() });
            }
        }
        let endpoint = format!("{}/api/zynksync/outbox", peer.url);
        let client = self.transport.http_client.read().await.clone();
        let mut outcome = DrainOutcome::default();

        // At most two steps: the last slice of a full send, then the queue batch behind it,
        // so a first contact that fits one slice finishes in one call (b27).
        for _ in 0..2 {
            let Some(prepared) = self.prepare_batch_for(peer_device_id, &peer.device_name, user_id).await? else { break };
            let through = prepared.handout.through;
            let receipt = if prepared.batch.is_empty() {
                OutboxReceipt { through, applied: 0, known_before: Some(through) } // everything collapsed away; just advance
            } else {
                post_batch(&client, &endpoint, peer_device_id, &prepared.batch).await?
            };
            outcome.batches += 1;
            outcome.entries_sent += prepared.batch.len();
            outcome.applied_by_peer += receipt.applied;
            outcome.more = self.acknowledge_batch(peer_device_id, &peer.device_name, &prepared.handout, &receipt).await?;
            if outcome.more { return Ok(outcome); }
            if prepared.handout.full.is_none() { break; }
        }

        prune_outbox(&self.db_pool, &self.paired_peer_ids().await).await?;
        Ok(outcome)
    }

    pub(crate) async fn paired_peer_ids(&self) -> Vec<String> {
        let peers = self.transport.peers.read().await;
        peers.values().filter(|p| p.paired).map(|p| p.device_id.clone()).collect()
    }

    /// Ask a peer for what it holds for this device. Since beta3 each reply carries a batch,
    /// applied here and acknowledged on the next request; a peer on an older build drains
    /// to us by connecting back instead, and its reply is the outcome of that.
    pub async fn pull_outbox_from(&self, peer_device_id: &str) -> Result<DrainOutcome, String> {
        let peer = {
            let peers = self.transport.peers.read().await;
            peers.get(peer_device_id).cloned().ok_or_else(|| format!("Peer {} not found", peer_device_id))?
        };
        let endpoint = format!("{}/api/zynksync/outbox/pull", peer.url);
        let client = self.transport.http_client.read().await.clone();
        let local_user_id = self.user_id().unwrap_or_default();
        let mut outcome = DrainOutcome::default();
        let mut ack: Option<PullAck> = None;

        for step in 0..=PULL_BATCHES_PER_CALL {
            // The request past the cap only acknowledges; the sender builds nothing for it.
            let last = step == PULL_BATCHES_PER_CALL;
            let known_through = inbox_cursor(&self.db_pool, peer_device_id).await?;
            let request = PullRequest { known_through, batch_in_reply: !last, ack: ack.take() };
            let v = post_pull(&client, &endpoint, peer_device_id, &peer.device_name, &request).await?;
            if v.get("batch").is_none() && v.get("handout").is_none() && v.get("batches").is_some() {
                // An older build drained to us by connecting back (or tried to).
                return Ok(DrainOutcome {
                    batches: v["batches"].as_u64().unwrap_or(0) as usize,
                    entries_sent: v["entries_sent"].as_u64().unwrap_or(0) as usize,
                    applied_by_peer: v["applied"].as_u64().unwrap_or(0) as usize,
                    skipped: false,
                    more: v["more"].as_bool().unwrap_or(false),
                });
            }
            let reply: PullReply = serde_json::from_value(v).map_err(|e| format!("outbox pull from {}: bad reply: {}", peer.device_name, e))?;
            outcome.more = reply.more;
            let (Some(batch), Some(handout)) = (reply.batch, reply.handout) else { break };
            if last {
                outcome.more = true; // a batch came with the ack-only request's reply: not applied here, not acknowledged, comes with the next call
                break;
            }
            let (applied, known_before) = apply_outbox_batch_from(&self.db_pool, &local_user_id, Some(peer_device_id), &batch).await?;
            notify_applied(applied);
            outcome.batches += 1;
            outcome.entries_sent += batch.len();
            outcome.applied_by_peer += applied;
            ack = Some(PullAck { handout, applied, known_before });
        }
        Ok(outcome)
    }
}

/// The page learns that memories arrived, as it does after a push into this device.
pub(crate) fn notify_applied(applied: usize) {
    if applied == 0 { return; }
    if let Ok(guard) = crate::APP_HANDLE.lock() {
        if let Some(app) = guard.as_ref() {
            let _ = app.emit("zynksync-memories-updated", serde_json::json!({ "count": applied }));
        }
    }
}

async fn post_pull(client: &reqwest::Client, endpoint: &str, peer_device_id: &str, peer_name: &str, request: &PullRequest) -> Result<serde_json::Value, String> {
    let response = client.post(endpoint)
        .header("x-target-device-id", peer_device_id)
        .json(request)
        .timeout(std::time::Duration::from_secs(120))
        .send().await
        .map_err(|e| format!("outbox pull from {} failed: {}", peer_name, describe(&e)))?;
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        if let Some(note) = misdirected_note(status.as_u16(), &body) {
            return Err(format!("outbox pull from {} went to {}: {}", peer_name, endpoint, note));
        }
        return Err(format!("outbox pull from {} rejected: {} {}", peer_name, status, body.chars().take(300).collect::<String>()));
    }
    response.json().await.map_err(|e| format!("outbox pull from {}: bad reply: {}", peer_name, e))
}

/// A 421 from a peer's address means a different device answers there: the address we
/// hold for the peer is wrong (KI-105). The answer names the device that did answer.
fn misdirected_note(status: u16, body: &str) -> Option<String> {
    if status != 421 { return None; }
    let who = serde_json::from_str::<serde_json::Value>(body).ok()
        .and_then(|v| v["this_device"].as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "another device".to_string());
    Some(format!("a different device ({}) answers at that address, so the address we hold is wrong; it is corrected when the peer's own address answers as it", who))
}

/// reqwest's Display hides the cause ("error sending request for url"); the chain has it.
fn describe(e: &reqwest::Error) -> String {
    let mut out = e.to_string();
    let mut src = std::error::Error::source(e);
    while let Some(s) = src { out.push_str(" <- "); out.push_str(&s.to_string()); src = s.source(); }
    out
}

async fn post_batch(client: &reqwest::Client, endpoint: &str, target_device_id: &str, batch: &OutboxBatch) -> Result<OutboxReceipt, String> {
    let response = client.post(endpoint)
        .header("x-target-device-id", target_device_id)
        .json(batch)
        .timeout(std::time::Duration::from_secs(120))
        .send().await
        .map_err(|e| format!("outbox send failed: {}", describe(&e)))?;
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        if let Some(note) = misdirected_note(status.as_u16(), &body) {
            return Err(format!("outbox batch went to {}: {}", endpoint, note));
        }
        return Err(format!("outbox batch rejected: {} {}", status, body.chars().take(300).collect::<String>()));
    }
    response.json::<OutboxReceipt>().await.map_err(|e| format!("outbox: bad receipt: {}", e))
}
