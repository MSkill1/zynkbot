/// ZynkSync - Device-to-Device Memory Synchronization
///
/// Pure Rust implementation providing automatic memory synchronization across devices
///
/// Features:
/// - Manual device management (add devices by IP:port)
/// - Automatic sync loop (configurable interval)
/// - Conflict resolution: every row travels with its `updated_at` and the newer one wins on
///   both devices (sync_outbox.rs); deletions are tombstones a stale copy cannot undo
/// - Background async processing with tokio
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio::time::{Duration, interval};
use sqlx::{SqlitePool, Row};
use chrono::{DateTime, Utc};

/// Bind a TCP listener with SO_REUSEADDR and retry-on-failure. When the app is
/// force-closed and quickly reopened, the previous process's socket may still
/// be in TIME_WAIT holding port 57963. SO_REUSEADDR lets us reclaim it; the
/// retry loop covers the brief window before the kernel releases it.
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use axum::{
    routing::{post, any},
    Router,
    Json,
    extract::{State, ConnectInfo, Request},
    http::StatusCode,
    response::{Response, IntoResponse},
    body::Body,
};
use crate::tls::VerifiedDevice;
use std::net::SocketAddr;
use tauri::Emitter;
pub use crate::transport::{DEFAULT_SYNC_PORT, PeerDevice, SyncIdentity, split_host_port};

/// How often the auto-sync loop looks for a local change between timer ticks.
pub const OUTBOX_POLL_SECS: u64 = 2;
/// Longest a burst of edits can hold a kicked cycle back.
pub const OUTBOX_SETTLE_MAX_SECS: u64 = 6;
/// Pause between the slices of a first contact, and the most slices one cycle runs.
pub const FULL_SEND_SLICE_PAUSE_SECS: u64 = 1;
pub const FULL_SEND_MAX_ROUNDS: usize = 200;
/// Heartbeat to a silent peer: 15 s, doubling per failure, at most two minutes.
const HEARTBEAT_BACKOFF_BASE_SECS: u64 = 15;
const HEARTBEAT_BACKOFF_MAX_SECS: u64 = 120;
/// Sync with an unreachable peer: a minute, doubling per failure, at most ten minutes.
const SYNC_BACKOFF_BASE_SECS: u64 = 60;
const SYNC_BACKOFF_MAX_SECS: u64 = 600;
use crate::transport::Transport;






/// Represents a memory record for synchronization
/// Contains ALL fields from the memories table for complete sync
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncMemory {
    pub id: i32,
    pub user_id: String,
    pub session_id: Option<String>,  // Nullable in database
    pub content: String,
    pub title: Option<String>,
    pub source_type: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
    pub parent_scroll_id: Option<i32>,
    pub chunk_index: Option<i32>,
    pub namespace: String,
    pub is_syncable: bool,
    pub is_shareable: Option<bool>,
    pub embedding: Option<Vec<f32>>,  // CRITICAL: Vector embedding for semantic search
    pub link_count: Option<i32>,
    pub is_ephemeral: Option<bool>,
    pub expires_at: Option<DateTime<Utc>>,
    pub sentiment_score: Option<f32>,
    pub sentiment_label: Option<String>,
    pub event_type: Option<String>,
    pub event_date: Option<DateTime<Utc>>,
    pub entities_detected: Option<serde_json::Value>,  // NER entities for hybrid search
    #[serde(default)]
    pub original_text: Option<String>,
    #[serde(default)]
    pub collection_id: Option<String>,
    #[serde(default = "default_memory_placement")]
    pub memory_placement: String,
    #[serde(default)]
    pub external_id: Option<String>,
    #[serde(default)]
    pub temporal_status: Option<String>,
    #[serde(default)]
    pub provenance_json: Option<String>,
    /// JSON array text, as stored (0011). Travels since the outbox rebuild (KI-030).
    #[serde(default)]
    pub tags: Option<String>,
    /// Check-in mark (0027): when this memory was asked about and what the user answered.
    #[serde(default)]
    pub checkin_asked_at: Option<String>,
    #[serde(default)]
    pub checkin_answer: Option<String>,
    /// The row's name on every device (0013).
    #[serde(default)]
    pub sync_id: Option<String>,
    /// The scheme the vector was made with (`memory::EMBEDDING_SCHEME`, 0034). A device on
    /// a version before 2026-12-26 sends none: its vectors are of the old kind, which this
    /// device cannot compare with its own, so it makes its own (`sync_outbox::apply_memory`).
    #[serde(default)]
    pub embedding_scheme: Option<String>,
}

fn default_memory_placement() -> String {
    "retrieved".to_string()
}

/// Result of a synchronization operation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncResult {
    pub peer_device_id: String,
    pub peer_device_name: String,
    pub memories_sent: usize,
    pub memories_received: usize,
    pub conversations_sent: usize,
    pub conflicts_resolved: usize,
    pub success: bool,
    pub error: Option<String>,
    /// A first contact (or catch-up) in either direction has more slices to send.
    #[serde(default)]
    pub more_to_send: bool,
}

/// Conversation session payload for cross-device sync
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConversationSession {
    pub session_id: String,
    pub user_id: String,
    pub title: Option<String>,
    pub started_at: DateTime<Utc>,
    pub last_active: DateTime<Utc>,
    pub message_count: i32,
    pub model_backend: Option<String>,
    pub containment_mode: Option<String>,
    /// The row's name on every device (0013); equals session_id.
    #[serde(default)]
    pub sync_id: Option<String>,
    /// Pinned, and when that was last changed (0025). Absent from an older peer: no change.
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub pinned_at: Option<String>,
    /// When New was last pressed on the thread (0029); closed while at or after last_active.
    #[serde(default)]
    pub closed_at: Option<String>,
    /// The person typed this title (0030), and when the title was last set (0032). Absent
    /// from an older peer: its title is taken as the app's own, of no known time.
    #[serde(default)]
    pub title_by_user: Option<bool>,
    #[serde(default)]
    pub title_at: Option<String>,
}

/// Conversation message payload for cross-device sync
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConversationMessage {
    pub session_id: String,
    pub user_id: String,
    pub role: String,
    pub content: String,
    pub created_at: DateTime<Utc>,
    pub model_backend: Option<String>,
    pub containment_mode: Option<String>,
    pub entry_hash: Option<String>,
    pub prev_hash: Option<String>,
    /// Sources behind a searched or page-read answer, JSON text (0028).
    #[serde(default)]
    pub sources_json: Option<String>,
    /// How the line was entered: typed, dictated, hands_free or system (0011). Absent
    /// from peers older than 2026-10-31, who then keep whatever the receiver has.
    #[serde(default)]
    pub input_mode: Option<String>,
    /// The row's name on every device (0013).
    #[serde(default)]
    pub sync_id: Option<String>,
}


/// Core ZynkSync service managing device synchronization
pub struct ZynkSyncService {
    /// Everything shared with ZynkLink and ZChat: identity, certificate, server,
    /// pinned client, device registry, presence. See crate::transport.
    pub(crate) transport: Arc<Transport>,

    /// Unique identifier for this device (copy of transport.identity().device_id)
    device_id: String,

    /// SQLite connection pool
    pub(crate) db_pool: SqlitePool,


    /// Whether auto-sync is enabled
    auto_sync_enabled: Arc<RwLock<bool>>,

    /// Sync interval in seconds
    sync_interval_secs: u64,

    /// Set while the auto-sync loop is running. start_auto_sync was called from three
    /// places (startup, the Sync panel, a peer's resume notice) and each call spawned a
    /// loop that never ended, so the desktop ran seven and synced seven times a minute,
    /// the Pixel fifteen (first device pass, 2026-10-02). One loop per service.
    auto_sync_loop_running: Arc<std::sync::atomic::AtomicBool>,
}

impl ZynkSyncService {
    /// Create a new ZynkSync service instance
    pub fn new(
        identity: SyncIdentity,
        port: Option<u16>,
        db_pool: SqlitePool,
        sync_interval_secs: Option<u64>,
        cert_pem: String,
        key_pem: String,
        cert_der: Vec<u8>,
    ) -> Self {
        let device_id = identity.device_id.clone();
        let transport = Arc::new(Transport::new(identity, port, db_pool.clone(), cert_pem, key_pem, cert_der));
        Self {
            transport,
            device_id,
            db_pool,
            auto_sync_enabled: Arc::new(RwLock::new(false)),
            sync_interval_secs: sync_interval_secs.unwrap_or(300),
            auto_sync_loop_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    // ---- identity, port, client and registry live in the transport; these keep
    //      their names so commands and the UI do not change ----

    #[allow(dead_code)] // the chat and link services will take this
    pub fn transport(&self) -> Arc<Transport> { Arc::clone(&self.transport) }
    #[allow(dead_code)]
    pub fn identity(&self) -> SyncIdentity { self.transport.identity() }
    pub fn user_id(&self) -> Result<String, String> { self.transport.user_id() }
    pub fn device_name(&self) -> String { self.transport.device_name() }
    pub fn set_user_id(&self, user_id: &str) { self.transport.set_user_id(user_id) }

    /// This device joins another user's devices: everything it already holds moves under
    /// the shared user id, so it stays visible here and travels to the peers. Before, the
    /// rows stayed under the old id and vanished from view and from sync (KI-011, b07).
    /// Plain UPDATEs, so the 0013 triggers queue each row for the drain.
    pub async fn adopt_user_id(&self, new_user_id: &str) -> Result<usize, String> {
        let old = self.user_id().unwrap_or_default();
        if old == new_user_id { return Ok(0); }
        let mut moved = 0usize;
        for table in ["memories", "conversation_sessions", "conversation_messages"] {
            let r = sqlx::query(&format!("UPDATE {} SET user_id = ? WHERE user_id = ?", table))
                .bind(new_user_id).bind(&old)
                .execute(&self.db_pool).await
                .map_err(|e| format!("re-key {}: {}", table, e))?;
            moved += r.rows_affected() as usize;
        }
        self.transport.set_user_id(new_user_id);
        if moved > 0 {
            println!("[ZynkSync] Adopted user id {}…: {} existing row(s) moved under it and queued for the peers", &new_user_id[..8.min(new_user_id.len())], moved);
        }
        // What a partner was handed before this moment was picked under the old id, so
        // it does not count as sent (KI-240, 2026-12-20: a phone that had left and typed
        // a code again handed the host its memories and no conversation while the
        // question about the shared identity was still on its screen, and then counted
        // the host as served). Every partner gets the live tables once more.
        let forgotten = crate::sync_outbox::forget_sent_progress(&self.db_pool, &self.identity().device_id).await?;
        if forgotten > 0 {
            println!("[ZynkSync] The user id changed: {} partner(s) are sent the live tables once more under the new one", forgotten);
        }
        Ok(moved)
    }
    pub fn set_device_name(&self, name: &str) { self.transport.set_device_name(name) }
    pub fn port(&self) -> u16 { self.transport.port() }
    pub async fn peer_port_by_id(&self, device_id: &str) -> u16 { self.transport.peer_port_by_id(device_id).await }
    pub async fn rebuild_http_client(&self) -> Result<(), String> { self.transport.rebuild_http_client().await }
    pub async fn get_http_client(&self) -> reqwest::Client { self.transport.get_http_client().await }
    pub async fn get_peer_client_for_url(&self, url: &str) -> Option<reqwest::Client> { self.transport.get_peer_client_for_url(url).await }
    pub async fn load_devices(&self) -> Result<(), String> { self.transport.load_devices().await }
    pub async fn get_peers(&self) -> Vec<PeerDevice> { self.transport.get_peers().await }
    pub async fn send_goodbye_to_peers(&self) { self.transport.send_goodbye_to_peers().await }

    /// Rebuild the shared HTTP client to trust all currently stored peer certificates.
    /// Called at startup (after load_devices) and after each new pairing.

    /// Return a clone of the shared DB pool for use by Tauri commands that need DB access
    pub fn get_db_pool(&self) -> SqlitePool {
        self.db_pool.clone()
    }


    /// Returns the mTLS-capable HTTP client if `url` points to a known paired peer,
    /// otherwise returns None. Used by chat/memory callers to transparently upgrade to mTLS.

    /// Generate a new 6-digit pairing code
    pub async fn generate_pairing_code(&self) -> Result<String, String> {
        // Use rand::random() instead of thread_rng() for Send compatibility
        let code = format!("{:06}", rand::random::<u32>() % 1000000);

        // Store in memory
        {
            let mut pairing_code = self.transport.pairing_code.write().await;
            *pairing_code = Some(code.clone());
        }

        // Store in database with 10-minute expiration
        let expires_at = Utc::now() + chrono::Duration::minutes(10);
        sqlx::query(
            "INSERT INTO zynk_devices (device_id, device_name, pairing_code, pairing_code_expires_at, is_paired, port, created_at, last_seen_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (device_id) DO UPDATE
             SET pairing_code = ?, pairing_code_expires_at = ?"
        )
        .bind(&self.device_id)
        .bind(&self.device_name())
        .bind(&code)
        .bind(expires_at)
        .bind(true)  // This device is always paired with itself (it's the host)
        .bind(self.port() as i32)
        .bind(Utc::now())
        .bind(Utc::now())
        .bind(&code)        // ON CONFLICT SET pairing_code = ?
        .bind(expires_at)   // ON CONFLICT SET pairing_code_expires_at = ?
        .execute(&self.db_pool)
        .await
        .map_err(|e| format!("Failed to store pairing code: {}", e))?;

        self.transport.guesses_start_again("pairing").await;
        println!("[ZynkSync] Generated a pairing code (expires in 10 minutes)");
        Ok(code)
    }

    /// Get the current pairing code (always generates a fresh one)
    pub async fn get_pairing_code(&self) -> Result<String, String> {
        // Always generate a fresh code with new 10-minute expiration
        // This ensures codes are never expired when shown to user
        self.generate_pairing_code().await
    }

    /// Load devices from database

    /// Add a device manually using IP address and pairing code
    /// Returns the peer device info including the host's user_id for identity sync
    pub async fn add_device(&self, host_ip: &str, pairing_code: &str) -> Result<PeerDevice, String> {
        // Validate pairing code format (6 digits)
        if pairing_code.len() != 6 || !pairing_code.chars().all(|c| c.is_numeric()) {
            return Err("Invalid pairing code. Must be 6 digits.".to_string());
        }

        let (host, port) = split_host_port(host_ip, DEFAULT_SYNC_PORT);
        // port: from host_ip ("ip:port") or the default

        // Try to contact the device and verify pairing code
        let url = format!("https://{}:{}", host, port);
        let begin_endpoint = format!("{}/api/zynksync/pair/begin", url);
        let finish_endpoint = format!("{}/api/zynksync/pair/finish", url);

        // Get client's user_id for validation
        let client_user_id = match self.user_id() {
            Ok(uid) => {
                println!("[ZynkSync] Client user_id: {}", uid);
                Some(uid)
            }
            Err(e) => {
                println!("[ZynkSync] ⚠ Warning: Could not get client user_id: {}", e);
                None
            }
        };

        // Get client's memory count for smart security check
        let client_memory_count = if let Some(ref uid) = client_user_id {
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) as count FROM memories WHERE user_id = ?"
            )
            .bind(uid)
            .fetch_one(&self.db_pool)
            .await
            .unwrap_or(0)
        } else {
            0
        };

        println!("[ZynkSync] Client has {} memories", client_memory_count);

        // Send pairing code for verification WITH our device info (timeout after 5 seconds)
        // NOTE: We don't send client_ip anymore - the server extracts it from the TCP connection
        println!("[ZynkSync] Beginning the pairing exchange with: {}", begin_endpoint);
        // What this device says of itself. It is sent sealed under the key the exchange
        // gives (pair_exchange.rs); the code itself is never sent.
        let mut request_body = serde_json::json!({
            "client_device_id": self.device_id,
            "client_device_name": self.device_name(),
            "client_port": self.port(),
            "client_memory_count": client_memory_count,
            "client_cert_der": BASE64.encode(&self.transport.cert_der),
        });

        // Include client_user_id if available
        if let Some(ref uid) = client_user_id {
            request_body["client_user_id"] = serde_json::json!(uid);
        }

        // Send our existing peer list so the host can join our mesh too (bidirectional introduction)
        let client_peers: Vec<serde_json::Value> = sqlx::query(
            "SELECT device_id, device_name, device_ip, port, tls_cert_der FROM zynk_devices WHERE sync_paired = 1"
        )
        .fetch_all(&self.db_pool)
        .await
        .unwrap_or_default()
        .iter()
        .filter_map(|row| {
            let dev_id: String = row.try_get("device_id").ok()?;
            let dev_name: String = row.try_get("device_name").ok()?;
            let ip: String = row.try_get("device_ip").ok()?;
            let port_val: i32 = row.try_get("port").ok()?;
            let cert: Option<Vec<u8>> = row.try_get("tls_cert_der").ok().flatten();
            Some(serde_json::json!({
                "device_id": dev_id,
                "device_name": dev_name,
                "ip": ip,
                "port": port_val,
                "cert_der": cert.map(|d| BASE64.encode(&d)),
            }))
        })
        .collect();
        // The devices this one syncs with before the pairing: each is told of the device
        // paired with below (`announce`).
        let partners_before: Vec<String> = client_peers.iter()
            .filter_map(|p| p.get("device_id").and_then(|v| v.as_str()).map(String::from))
            .collect();
        if !client_peers.is_empty() {
            request_body["client_peers"] = serde_json::json!(client_peers);
            println!("[ZynkSync] Sending {} peer(s) to host for bidirectional mesh introduction", client_peers.len());
        }

        // TOFU (Trust On First Use): accept any cert for the initial pairing request.
        // The peer cert cannot be pinned before pairing completes — that's a chicken-and-egg
        // problem inherent to first contact. Security here comes from the 6-digit pairing code,
        // which the user verifies out-of-band. After pairing, the cert is stored in zynk_devices
        // and all subsequent connections use cert pinning via PinnedCertVerifier. This is the
        // only place in the codebase where invalid-cert acceptance is intentional and necessary.
        let tofu_client = reqwest::ClientBuilder::new()
            .danger_accept_invalid_certs(true)
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| format!("Failed to build pairing client: {}", e))?;

        // First request: this device's message of the exchange for the other's.
        let (run, my_message) = crate::pair_exchange::begin(crate::pair_exchange::Side::Joins, crate::pair_exchange::Purpose::OwnDevices, pairing_code);
        let begun = tofu_client
            .post(&begin_endpoint)
            .json(&serde_json::json!({ "message": BASE64.encode(&my_message) }))
            .send()
            .await
            .map_err(|e| format!("Could not connect to device: {}", e))?;
        if matches!(begun.status().as_u16(), 404 | 405) {
            return Err(format!("Pairing failed: {}", OTHER_DEVICE_IS_OLDER));
        }
        if !begun.status().is_success() {
            let status = begun.status();
            let error_body = begun.text().await.unwrap_or_default();
            let reason = serde_json::from_str::<serde_json::Value>(&error_body).ok()
                .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
                .unwrap_or_else(|| format!("status {}", status));
            return Err(format!("Pairing failed: {}", reason));
        }
        let begun: serde_json::Value = begun.json().await.map_err(|e| format!("Pairing failed: the other device's answer could not be read: {}", e))?;
        let their_message = begun.get("message").and_then(|v| v.as_str())
            .and_then(|b64| BASE64.decode(b64).ok())
            .ok_or("Pairing failed: the other device sent no pairing message")?;
        let run_id = begun.get("run").and_then(|v| v.as_str()).ok_or("Pairing failed: the other device named no pairing run")?.to_string();
        let sealer = run.finish(&their_message).map_err(|e| format!("Pairing failed: {}", e))?;
        let sealed_request = sealer.seal(request_body.to_string().as_bytes()).map_err(|e| format!("Pairing failed: {}", e))?;

        // Second request: what this device says of itself, sealed.
        let response = tofu_client
            .post(&finish_endpoint)
            .json(&serde_json::json!({ "run": run_id, "sealed": BASE64.encode(&sealed_request) }))
            .send()
            .await
            .map_err(|e| format!("Could not connect to device: {}", e))?;

        // Log response details
        let status = response.status();
        println!("[ZynkSync] Received response with status: {}", status);

        if !status.is_success() {
            // Try to read error response body for debugging
            let error_body = response.text().await.unwrap_or_else(|_| "Could not read error body".to_string());
            #[cfg(debug_assertions)]
            println!("[ZynkSync] Error response body: {}", error_body);
            // The host answers a refused pairing with {"error": "..."}; show that reason.
            let reason = serde_json::from_str::<serde_json::Value>(&error_body).ok()
                .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
                .unwrap_or_else(|| format!("status {}: {}", status, error_body));
            return Err(format!("Pairing failed: {}", reason));
        }

        // Get the raw response text first for debugging
        let response_text = response.text().await
            .map_err(|e| format!("Could not read response body: {}", e))?;

        #[cfg(debug_assertions)]
        println!("[ZynkSync] Received response body ({} bytes): {}", response_text.len(), response_text);

        // The answer is sealed under the same key: it opens only when the other device
        // used the code typed here, so the certificate inside is that device's own.
        let sealed_answer = serde_json::from_str::<serde_json::Value>(&response_text).ok()
            .and_then(|v| v.get("sealed").and_then(|s| s.as_str()).and_then(|b64| BASE64.decode(b64).ok()))
            .ok_or("Pairing failed: the other device's answer was not sealed")?;
        let opened = sealer.open(&sealed_answer).map_err(|e| format!("Pairing failed: {}", e))?;
        let device_info: serde_json::Value = serde_json::from_slice(&opened)
            .map_err(|e| format!("Pairing failed: the other device's answer could not be read: {}", e))?;

        #[cfg(debug_assertions)]
        println!("[ZynkSync] Successfully parsed response JSON: {}", serde_json::to_string_pretty(&device_info).unwrap_or_default());

        // Check for security warning in response
        if let Some(warning) = device_info.get("warning") {
            let warning_msg = warning.get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Identity change detected");
            let severity = warning.get("severity")
                .and_then(|s| s.as_str())
                .unwrap_or("medium");

            println!("[ZynkSync] ⚠️ PAIRING WARNING ({}): {}", severity, warning_msg);
            #[cfg(debug_assertions)]
            println!("[ZynkSync] Full warning: {}", serde_json::to_string_pretty(&warning).unwrap_or_default());

            // Emit Tauri event for frontend to display
            match crate::APP_HANDLE.lock() {
                Ok(app_handle_guard) => {
                    if let Some(app_handle) = app_handle_guard.as_ref() {
                        match app_handle.emit("zynksync://warning", warning.clone()) {
                            Ok(_) => println!("[ZynkSync] Warning event emitted to frontend"),
                            Err(e) => println!("[ZynkSync] Failed to emit warning event: {}", e),
                        }
                    }
                }
                Err(e) => println!("[ZynkSync] Failed to lock APP_HANDLE: {}", e),
            }

            // Log to help user understand what's happening
            println!("[ZynkSync] → This device will adopt the host's identity");
            println!("[ZynkSync] → Existing memories will be synced to the new identity");
        }

        // Extract device info from verification response
        let device_id = device_info.get("device_id")
            .and_then(|v| v.as_str())
            .ok_or("Device did not provide device_id")?
            .to_string();

        let device_name = device_info.get("device_name")
            .and_then(|v| v.as_str())
            .ok_or("Device did not provide device_name")?
            .to_string();

        // Extract host's user_id for identity sync (optional field)
        let host_user_id = device_info.get("user_id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        if let Some(ref uid) = host_user_id {
            println!("[ZynkSync] Host user_id received: {}", uid);
            println!("[ZynkSync] ⚠ Identity sync will be handled by frontend with user confirmation");
        } else {
            println!("[ZynkSync] ⚠ Warning: Host did not provide user_id (identity won't be synced)");
        }

        // If device is already in the peers map, evict it first so re-pairing works cleanly
        // (e.g. after a Remove that didn't fully propagate, or an IP/cert refresh).
        {
            let mut peers_map = self.transport.peers.write().await;
            if peers_map.contains_key(&device_id) {
                println!("[ZynkSync] Device {} already known — evicting for re-pair", &device_id[..8.min(device_id.len())]);
                peers_map.remove(&device_id);
            }
        }

        // Extract the host's TLS cert DER from the pairing response (base64 encoded)
        let peer_cert_der: Option<Vec<u8>> = device_info
            .get("cert_der")
            .and_then(|v| v.as_str())
            .and_then(|b64| BASE64.decode(b64).ok());

        match peer_cert_der.as_ref() {
            Some(der) if !der.is_empty() =>
                println!("[TLS] Received peer cert ({} bytes) — storing for pinning", der.len()),
            // No certificate, no pairing: nothing later could tell that device from another.
            _ => return Err("The other device sent no certificate, so it was not paired".to_string()),
        }

        // Store in database
        // IMPORTANT: Store the HOST's user_id (not the client's) for proper identity tracking
        sqlx::query(
            "INSERT INTO zynk_devices (device_id, device_name, device_ip, port, device_platform, is_paired, sync_paired, owner_user_id, tls_cert_der, last_seen_at, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (device_id) DO UPDATE
             SET device_name = ?, device_ip = ?, port = ?, is_paired = ?, sync_paired = ?, owner_user_id = ?, tls_cert_der = ?, last_seen_at = ?"
        )
        .bind(&device_id)
        .bind(&device_name)
        .bind(&host)
        .bind(port as i32)
        .bind("")  // device_platform - not critical for manual addition
        .bind(true)  // is_paired
        .bind(true)  // sync_paired - this is a ZynkSync pairing
        .bind(host_user_id.as_deref())
        .bind(peer_cert_der.as_deref())
        .bind(Utc::now())
        .bind(Utc::now())
        // ON CONFLICT UPDATE values
        .bind(&device_name)
        .bind(&host)
        .bind(port as i32)
        .bind(true)
        .bind(true)  // sync_paired
        .bind(host_user_id.as_deref())
        .bind(peer_cert_der.as_deref())
        .bind(Utc::now())
        .execute(&self.db_pool)
        .await
        .map_err(|e| format!("Failed to save device: {}", e))?;

        // Rebuild the shared HTTP client to trust this peer's certificate going forward
        if let Err(e) = self.rebuild_http_client().await {
            println!("[TLS] Warning: could not rebuild HTTP client after pairing: {}", e);
        }

        // Add to peers map
        let peer = PeerDevice {
            device_id: device_id.clone(),
            device_name: device_name.clone(),
            host: host.clone(),
            port,
            url: url.clone(),
            last_seen: Utc::now(),
            paired: true,
            pairing_code: None,
            user_id: host_user_id,  // Include host's user_id for identity sync
            is_online: false,
            last_synced: None,
        };

        {
            let mut peers_map = self.transport.peers.write().await;
            peers_map.insert(device_id.clone(), peer.clone());
        }

        println!("[ZynkSync] Added device: {} ({})", device_name, device_id);

        // A pairing made here by hand ends any earlier removal of that device.
        self.forget_removed(&device_id).await;

        // This device's own partners hear of the new device from this device. A device
        // takes another only from one it already trusts (`handle_introduce`), and of the
        // two that have just paired, this is the one its partners trust. Until 2026-12-20
        // nothing told them: the other side tried to, naming this device as the one
        // vouching, which the review of 2026-12-11 rightly stopped. So a code shown on a
        // device outside the network and typed on one inside left the rest of the network
        // not knowing the new device, while the new device listed them all (KI-237; Matt,
        // 19 December: OnePlus showed, Pixel typed, the desktop refused the OnePlus).
        let partners_before: Vec<String> = partners_before.into_iter().filter(|id| *id != device_id).collect();
        if !partners_before.is_empty() {
            self.announce(&partners_before, std::slice::from_ref(&device_id), Duration::from_secs(3)).await;
        }

        // Mesh pairing: host included its peer list — connect to each peer directly.
        // The host vouches for them; we pre-trust their certs and send an introduce request.
        if let Some(peers_array) = device_info.get("peers").and_then(|p| p.as_array()) {
            let intro_peers: Vec<serde_json::Value> = peers_array.clone();
            if !intro_peers.is_empty() {
                println!("[ZynkSync] Host introduced {} peer(s) — joining mesh", intro_peers.len());
                let our_user_id = self.user_id().ok();

                // Step 1: store all introduced peer certs in DB so the HTTP client can trust them
                for peer_json in &intro_peers {
                    let peer_id = match peer_json.get("device_id").and_then(|v| v.as_str()) {
                        Some(id) => id, None => continue,
                    };
                    let peer_name = peer_json.get("device_name").and_then(|v| v.as_str()).unwrap_or("unknown");
                    let peer_ip = peer_json.get("ip").and_then(|v| v.as_str()).unwrap_or("");
                    let peer_port = peer_json.get("port").and_then(|v| v.as_i64()).unwrap_or(DEFAULT_SYNC_PORT as i64) as i32;
                    let peer_cert_der: Option<Vec<u8>> = peer_json.get("cert_der")
                        .and_then(|v| v.as_str())
                        .and_then(|b64| BASE64.decode(b64).ok());

                    // A device brought along by a pairing comes with its certificate, and
                    // one already known here by another certificate keeps it (review,
                    // 2026-12-11: a pairing could put new certificates on known devices,
                    // a device linked for file sharing among them). It is never this
                    // device itself.
                    if peer_id == self.device_id { continue; }
                    match peer_cert_der.as_deref() {
                        Some(cert) if crate::zynklink::certificate_fits(&self.db_pool, peer_id, cert).await.is_ok() => {}
                        _ => {
                            println!("[ZynkSync] Not taking an introduced device: no certificate, or it is known here by another");
                            continue;
                        }
                    }
                    sqlx::query(
                        "INSERT INTO zynk_devices (device_id, device_name, device_ip, port, is_paired, sync_paired, tls_cert_der, last_seen_at, created_at)
                         VALUES (?, ?, ?, ?, 1, 1, ?, ?, ?)
                         ON CONFLICT (device_id) DO UPDATE
                         SET device_name = excluded.device_name,
                             device_ip = excluded.device_ip,
                             sync_paired = 1,
                             tls_cert_der = excluded.tls_cert_der,
                             last_seen_at = excluded.last_seen_at"
                    )
                    .bind(peer_id).bind(peer_name).bind(peer_ip).bind(peer_port)
                    .bind(peer_cert_der.as_deref()).bind(Utc::now()).bind(Utc::now())
                    .execute(&self.db_pool)
                    .await.ok();
                    println!("[ZynkSync] Pre-trusted introduced peer: {} ({})", peer_name, peer_id);
                }

                // Step 2: rebuild client to trust all newly stored certs
                self.rebuild_http_client().await.ok();

                // Step 3: send introduce request to each peer (best-effort)
                let our_cert_b64 = BASE64.encode(&self.transport.cert_der);
                let our_id = self.device_id.clone();
                let our_name = self.device_name();
                let host_id = device_id.clone(); // the host who introduced us

                for peer_json in &intro_peers {
                    let peer_id = match peer_json.get("device_id").and_then(|v| v.as_str()) {
                        Some(id) => id.to_string(), None => continue,
                    };
                    let peer_name = peer_json.get("device_name").and_then(|v| v.as_str()).unwrap_or("unknown").to_string();
                    let peer_ip = peer_json.get("ip").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let peer_port_num = peer_json.get("port").and_then(|v| v.as_i64()).unwrap_or(DEFAULT_SYNC_PORT as i64) as u16;

                    // Skip already known
                    {
                        let map = self.transport.peers.read().await;
                        if map.contains_key(&peer_id) { continue; }
                    }

                    if peer_ip.is_empty() { continue; }

                    // The host vouched for this peer and step 1 stored it as paired, so hold
                    // it in memory as well: the panel lists it and our server answers its
                    // requests. Until 2026-10-15 it was added only once the introduction
                    // below had succeeded, so a peer that refused us once stayed off the
                    // list until the next restart while its own pulls from us failed with
                    // "peer not found".
                    {
                        let mut map = self.transport.peers.write().await;
                        map.entry(peer_id.clone()).or_insert_with(|| PeerDevice {
                            device_id: peer_id.clone(),
                            device_name: peer_name.clone(),
                            host: peer_ip.clone(),
                            port: peer_port_num,
                            url: format!("https://{}:{}", peer_ip, peer_port_num),
                            last_seen: Utc::now(),
                            paired: true,
                            pairing_code: None,
                            user_id: None,
                            is_online: false,
                            last_synced: None,
                        });
                    }

                    let intro_url = format!("https://{}:{}/api/zynksync/introduce", peer_ip, peer_port_num);
                    let http_client = self.transport.http_client.read().await.clone();
                    let mut payload = serde_json::json!({
                        "new_device_id": our_id,
                        "new_device_name": our_name,
                        "new_device_cert_der": our_cert_b64,
                        "introducer_device_id": host_id,
                    });
                    if let Some(ref uid) = our_user_id {
                        payload["new_device_user_id"] = serde_json::json!(uid);
                    }

                    // Introduce ourselves so the peer can address us. The host now tells its
                    // peers about us before it answers us, but a peer can still be slow or
                    // asleep, so a refusal is retried twice in the background (1.5 s, then
                    // 4 s) instead of being final.
                    match http_client.post(&intro_url).json(&payload).send().await {
                        Ok(resp) if resp.status().is_success() => println!("[ZynkSync] ✓ Introduced to peer: {}", peer_name),
                        first => {
                            let why = match first {
                                Ok(r) => format!("returned {}", r.status()),
                                Err(e) => format!("offline: {}", e),
                            };
                            println!("[ZynkSync] Peer {} introduction {} — retrying shortly", peer_name, why);
                            let (client, url, payload, name) = (http_client.clone(), intro_url.clone(), payload.clone(), peer_name.clone());
                            tokio::spawn(async move {
                                for (attempt, wait_ms) in [(2u8, 1500u64), (3, 4000)] {
                                    tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
                                    match client.post(&url).json(&payload).send().await {
                                        Ok(resp) if resp.status().is_success() => {
                                            println!("[ZynkSync] ✓ Introduced to peer: {} (attempt {})", name, attempt);
                                            return;
                                        }
                                        Ok(r) => println!("[ZynkSync] Peer {} introduction returned {} (attempt {})", name, r.status(), attempt),
                                        Err(e) => println!("[ZynkSync] Peer {} offline during introduction (attempt {}): {}", name, attempt, e),
                                    }
                                }
                                println!("[ZynkSync] Peer {} not introduced; it learns of us from the host or on its next contact", name);
                            });
                        }
                    }
                }
            }
        }

        Ok(peer)
    }

    /// Clear ZynkSync pairing data for a device. No peer notification — called directly
    /// by `handle_notify_unsynced` to avoid a round-trip loop, and by `leave_sync_network()`.
    /// Preserves ZynkLink data (zynk_linked_directories, zynk_file_manifest, etc.).
    /// If `is_paired = 0` (no ZynkLink either) the device row is deleted entirely.
    /// If `is_paired = 1` (ZynkLink still active) the row is kept with sync_paired = 0.
    pub(crate) async fn clear_sync_data_db_only(&self, device_id: &str) -> Result<(), String> {
        println!("[ZynkSync] Clearing sync data for device: {}", &device_id[..device_id.len().min(8)]);

        let mut tx = self.db_pool.begin().await
            .map_err(|e| format!("Failed to start sync removal transaction: {}", e))?;

        // ZynkSync-specific tables only — do NOT touch ZynkLink tables.

        // zynk_sync_state — no FK to zynk_devices, CASCADE would never reach it
        sqlx::query("DELETE FROM zynk_sync_state WHERE source_device_id = ? OR target_device_id = ?")
            .bind(device_id).bind(device_id).execute(&mut *tx).await
            .map_err(|e| format!("Failed to delete sync state: {}", e))?;

        // zynk_device_pairings
        sqlx::query("DELETE FROM zynk_device_pairings WHERE device_a_id = ? OR device_b_id = ?")
            .bind(device_id).bind(device_id).execute(&mut *tx).await
            .map_err(|e| format!("Failed to delete device pairings: {}", e))?;

        // zynk_device_certificates — no FK to zynk_devices, CASCADE would never reach it
        sqlx::query("DELETE FROM zynk_device_certificates WHERE device_id = ?")
            .bind(device_id).execute(&mut *tx).await
            .map_err(|e| format!("Failed to delete device certificates: {}", e))?;

        // user_sync_codes — no FK to zynk_devices, CASCADE would never reach it
        sqlx::query("DELETE FROM user_sync_codes WHERE device_id = ?")
            .bind(device_id).execute(&mut *tx).await
            .map_err(|e| format!("Failed to delete user sync codes: {}", e))?;

        // Outbox position markers for this peer. Kept, a device that re-joined after
        // the queue had been pruned to empty looked "already caught up" (its row said 0,
        // the queue had no rows, so neither first contact nor behind) and got no full
        // re-send; the laptop's row sat at 0 from its 2026-10-15 re-join through the one
        // on 10-16. Forgotten, the next contact is a first contact both ways: our drain
        // to it sends the live tables, and its first batch to us finds we know nothing
        // of its queue, so it starts over too.
        sqlx::query("DELETE FROM sync_outbox_cursor WHERE peer_device_id = ?")
            .bind(device_id).execute(&mut *tx).await
            .map_err(|e| format!("Failed to delete outbox cursor: {}", e))?;
        sqlx::query("DELETE FROM sync_inbox_cursor WHERE peer_device_id = ?")
            .bind(device_id).execute(&mut *tx).await
            .map_err(|e| format!("Failed to delete inbox cursor: {}", e))?;
        // Removal notices that waited for this device: it is no sync partner now, and its
        // heartbeat, which delivered them, is not answered any more.
        sqlx::query("DELETE FROM zynk_pending_removals WHERE target_peer_id = ?")
            .bind(device_id).execute(&mut *tx).await
            .map_err(|e| format!("Failed to delete waiting removal notices: {}", e))?;
        // Introductions that waited for this device, or that were about it: it is told of
        // nobody now, and nobody is told of it.
        sqlx::query("DELETE FROM zynk_pending_introductions WHERE target_peer_id = ? OR new_device_id = ?")
            .bind(device_id).bind(device_id).execute(&mut *tx).await
            .map_err(|e| format!("Failed to delete waiting introductions: {}", e))?;

        // Check if ZynkLink is still active for this device by querying zynklink_pairings
        // directly — do not read is_paired, which is a ZynkSync-managed column and would
        // couple the two independent trust systems.
        let has_link: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM zynklink_pairings
             WHERE (device1_id = ? OR device2_id = ?) AND is_active = 1"
        )
        .bind(device_id)
        .bind(device_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| format!("Failed to check ZynkLink pairing: {}", e))?;

        if has_link > 0 {
            // ZynkLink still active: keep the device row and its certificate, which is what
            // the link is recognised by. Sync is shut by sync_paired alone: a sync route
            // asks for a certificate AND sync_paired = 1 (transport::inject_verified_device).
            // Clearing the certificate here broke the link on both sides (review, 2026-12-11).
            sqlx::query("UPDATE zynk_devices SET sync_paired = 0 WHERE device_id = ?")
                .bind(device_id).execute(&mut *tx).await
                .map_err(|e| format!("Failed to clear sync_paired: {}", e))?;
        } else {
            // No ZynkLink either — delete the device row entirely
            sqlx::query("DELETE FROM zynk_devices WHERE device_id = ?")
                .bind(device_id).execute(&mut *tx).await
                .map_err(|e| format!("Failed to remove device from database: {}", e))?;
        }

        tx.commit().await
            .map_err(|e| format!("Failed to commit sync data removal: {}", e))?;
        crate::sync_outbox::forget_full_send(device_id);

        // Remove from in-memory peers map and online-status map
        {
            let mut peers_map = self.transport.peers.write().await;
            peers_map.remove(device_id);
        }
        {
            let mut map = self.transport.peer_last_seen.write().await;
            map.remove(device_id);
        }

        // The records of what was deleted stay (database review, 2026-12-10). They were
        // cleared here when the last device left, "for a clean slate", and so a device
        // unpaired and paired again brought back every memory deleted while it was away:
        // its first send carries all it holds, and nothing here said no. The queue for
        // the other devices is another matter: with no device left it has no reader, and
        // a device that joins later is sent the live tables.
        if let Err(e) = crate::sync_outbox::tidy_queue(&self.db_pool).await {
            eprintln!("[ZynkSync] could not tidy the queue after removing a device: {}", e);
        }

        println!("[ZynkSync] ✓ Cleared sync data for device {}", &device_id[..device_id.len().min(8)]);
        Ok(())
    }


    /// Leave the sync network entirely: notify all peers to remove this device,
    /// then clear all local peer data. The device_id parameter is ignored —
    /// pressing Unsync always departs the full mesh, not just one connection.
    /// Remove a specific remote device from this device and all other peers in the mesh.
    /// Used when an admin device wants to expel a ghost or unwanted peer.
    /// Kept for existing callers; ZynkLink owns this now (zynklink::clear_link_data).
    pub async fn clear_link_data(&self, device_id: &str) -> Result<(), String> {
        crate::zynklink::clear_link_data(&self.transport, device_id).await
    }

    pub async fn expel_device(&self, target_device_id: &str) -> Result<(), String> {
        // Get the target's IP before clearing it
        let target_row: Option<(String, i64)> = sqlx::query_as::<_, (String, i64)>(
            "SELECT device_ip, port FROM zynk_devices WHERE device_id = ?"
        )
        .bind(target_device_id)
        .fetch_optional(&self.db_pool)
        .await
        .ok()
        .flatten();
        let target_port: u16 = target_row.as_ref().map(|(_, p)| *p as u16).unwrap_or(DEFAULT_SYNC_PORT);
        let target_ip: Option<String> = target_row.map(|(ip, _)| ip);

        // Collect all OTHER sync-paired peers (everyone except the target)
        let other_peers: Vec<(String, String, String, i64)> = sqlx::query_as::<_, (String, String, String, i64)>(
            "SELECT device_id, device_name, device_ip, port FROM zynk_devices WHERE sync_paired = 1 AND device_id != ?"
        )
        .bind(target_device_id)
        .fetch_all(&self.db_pool)
        .await
        .unwrap_or_default();

        println!("[ZynkSync] Expelling device {} — notifying {} other peer(s)",
            &target_device_id[..8.min(target_device_id.len())], other_peers.len());

        // Remove target from local DB immediately
        self.clear_sync_data_db_only(target_device_id).await.ok();
        note_removed(&self.db_pool, target_device_id).await;

        let local_device_id = self.device_id.clone();
        let target_id = target_device_id.to_string();
        let http_client = self.transport.http_client.read().await.clone();
        let db_pool = self.db_pool.clone();

        tokio::spawn(async move {
            // Tell every other peer to remove the target via cascade field
            let cascade_payload = serde_json::json!({
                "removed_device_id": local_device_id,
                "cascade_device_id": target_id
            });
            for (peer_id, peer_name, peer_ip, peer_port) in &other_peers {
                // A device that cannot be told now is told when it is next heard from
                // (`flush_pending_removals_for_peer`, at its heartbeat). The table and the
                // delivery were there since July 2026 and nothing wrote to the table after
                // 2026-07-24, so a device that was off when another was removed went on
                // taking that device's sync once it was back (found 2026-12-19).
                let wait = if peer_ip.is_empty() { true } else {
                    let url = format!("https://{}:{}/api/zynksync/notify-unsynced", peer_ip, peer_port);
                    match http_client.post(&url).json(&cascade_payload).send().await {
                        Ok(r) if r.status().is_success() => {
                            println!("[ZynkSync] ✓ {} will remove expelled device", peer_name);
                            false
                        }
                        Ok(r) => {
                            println!("[ZynkSync] {} returned {} on expel cascade", peer_name, r.status());
                            r.status().is_server_error()
                        }
                        Err(_) => {
                            println!("[ZynkSync] {} offline — it is told to remove the expelled device when it is next heard from", peer_name);
                            true
                        }
                    }
                };
                if wait { queue_removal(&db_pool, peer_id, peer_ip, &local_device_id, &target_id).await; }
            }

            // Best-effort: notify the expelled device itself so its UI clears. It is
            // addressed by IP, and a stale entry (a reinstalled phone's old identity,
            // KI-050) shares its IP with the live one — so name the intended target,
            // and the receiver ignores it unless the target is itself (2026-09-13: the
            // live OnePlus dropped the desktop when the ghost OnePlus was deleted).
            if let Some(ip) = target_ip {
                if !ip.is_empty() {
                    let url = format!("https://{}:{}/api/zynksync/notify-unsynced", ip, target_port);
                    let self_payload = serde_json::json!({
                        "removed_device_id": local_device_id,
                        "target_device_id": target_id
                    });
                    let _ = http_client.post(&url).json(&self_payload).send().await;
                }
            }
        });

        Ok(())
    }

    /// Leave the sync network: tell every sync-paired peer and clear their pairings here.
    /// Until 2026-11-12 this was `remove_device(id)`, which ignored its argument; the two
    /// commands that passed one (`unpair_device`, `remove_zynksync_device`) had no caller
    /// in the app and are gone. One device is expelled with `expel_device`.
    pub async fn leave_sync_network(&self) -> Result<(), String> {
        // Collect ALL sync-paired peers before clearing anything
        let all_peers: Vec<(String, String, String, i64)> = sqlx::query_as::<_, (String, String, String, i64)>(
            "SELECT device_id, device_name, device_ip, port FROM zynk_devices WHERE sync_paired = 1"
        )
        .fetch_all(&self.db_pool)
        .await
        .unwrap_or_default();

        if all_peers.is_empty() {
            println!("[ZynkSync] remove_device: no peers — nothing to do");
            return Ok(());
        }

        println!("[ZynkSync] Leaving sync network — notifying {} peer(s)", all_peers.len());

        // Clear ALL peers from local DB and in-memory maps
        for (peer_id, _, _, _) in &all_peers {
            self.clear_sync_data_db_only(peer_id).await.ok();
        }

        let local_device_id = self.device_id.clone();
        let http_client = self.transport.http_client.read().await.clone();

        tokio::spawn(async move {
            // Tell every peer: "remove me from your list"
            let payload = serde_json::json!({ "removed_device_id": local_device_id });
            for (peer_id, peer_name, peer_ip, peer_port) in &all_peers {
                if peer_ip.is_empty() { continue; }
                let url = format!("https://{}:{}/api/zynksync/notify-unsynced", peer_ip, peer_port);
                match http_client.post(&url).json(&payload).send().await {
                    Ok(r) if r.status().is_success() =>
                        println!("[ZynkSync] ✓ {} acknowledged our network departure", peer_name),
                    Ok(r) =>
                        println!("[ZynkSync] {} returned {} on unsync", peer_name, r.status()),
                    Err(e) =>
                        println!("[ZynkSync] {} offline during unsync (they will see us gone next heartbeat): {}", &peer_id[..8.min(peer_id.len())], e),
                }
            }
        });

        Ok(())
    }

    /// Update sync timestamp after successful sync
    /// Records which direction the sync happened (local_is_active determines direction)
    async fn update_sync_timestamp(&self, peer_device_id: &str, local_is_active: bool) -> Result<(), String> {
        let local_device_id = &self.device_id;
        let now = chrono::Utc::now();

        // Order device IDs consistently (smaller first) as per table constraint
        let (device_a, device_b) = if local_device_id.as_str() < peer_device_id {
            (local_device_id.as_str(), peer_device_id)
        } else {
            (peer_device_id, local_device_id.as_str())
        };

        // Determine which timestamp to update based on sync direction
        // If local_is_active: local pushed to remote (a_to_b if local is a, b_to_a if local is b)
        let update_a_to_b = if local_device_id.as_str() < peer_device_id {
            // Local is device_a
            local_is_active
        } else {
            // Local is device_b
            !local_is_active
        };

        if update_a_to_b {
            sqlx::query(
                "INSERT INTO zynk_device_pairings (device_a_id, device_b_id, last_sync_a_to_b, paired_at)
                 VALUES (?, ?, ?, ?)
                 ON CONFLICT (device_a_id, device_b_id)
                 DO UPDATE SET last_sync_a_to_b = ?"
            )
            .bind(device_a)
            .bind(device_b)
            .bind(now)
            .bind(now)
            .bind(now)  // ON CONFLICT SET last_sync_a_to_b = ?
            .execute(&self.db_pool)
            .await
            .map_err(|e| format!("Failed to update sync timestamp: {}", e))?;
        } else {
            sqlx::query(
                "INSERT INTO zynk_device_pairings (device_a_id, device_b_id, last_sync_b_to_a, paired_at)
                 VALUES (?, ?, ?, ?)
                 ON CONFLICT (device_a_id, device_b_id)
                 DO UPDATE SET last_sync_b_to_a = ?"
            )
            .bind(device_a)
            .bind(device_b)
            .bind(now)
            .bind(now)
            .bind(now)  // ON CONFLICT SET last_sync_b_to_a = ?
            .execute(&self.db_pool)
            .await
            .map_err(|e| format!("Failed to update sync timestamp: {}", e))?;
        }

        Ok(())
    }

    /// Clear all paired devices (used during shutdown or reset)
    #[allow(dead_code)]
    pub async fn clear_all_devices(&self) -> Result<i64, String> {
        println!("[ZynkSync] Clearing all devices...");

        // Clear from database
        let result = sqlx::query("DELETE FROM zynk_devices")
            .execute(&self.db_pool)
            .await
            .map_err(|e| format!("Failed to clear devices: {}", e))?;

        let count = result.rows_affected() as i64;

        // Clear from peers map
        {
            let mut peers_map = self.transport.peers.write().await;
            peers_map.clear();
        }

        println!("[ZynkSync] ✓ Cleared {} device(s) from database and memory", count);
        Ok(count)
    }

    /// Receive and store memories from a peer device.
    /// Memories are written under the local user_id so they are immediately visible
    /// regardless of which user_id the sending device used.
    /// Kept for the existing ZChat command; the work lives in zchat::deliver_to_peer.
    pub async fn deliver_zchat_messages_to_peer(&self, to_device_id: &str) -> Result<usize, String> {
        crate::zchat::deliver_to_peer(&self.transport, to_device_id).await
    }

    // -------------------------------------------------------------------------
    // Conversation history sync
    // -------------------------------------------------------------------------

    /// Bidirectional sync: drain this device's outbox to the peer, then pull the peer's.
    /// (The pre-outbox "active device wins" inventory compare is gone; 2026-10-01.)
    pub async fn sync_bidirectional(&self, peer_id: &str, user_id: &str) -> Result<SyncResult, String> {
        let peer = {
            let peers_map = self.transport.peers.read().await;
            peers_map.get(peer_id).cloned()
                .ok_or_else(|| format!("Peer {} not found", peer_id))?
        };

        if !peer.paired {
            return Err(format!("Device {} is not paired", peer.device_name));
        }

        // Since the outbox rebuild (step 2, 2026-10-01) a sync is a drain in each
        // direction: what changed here goes to the peer, then the peer sends what
        // changed there (sync_outbox.rs). Nothing is compared table against table any
        // more. The inventory, fetch and delete-by-hash routes stay until step 5.
        let pushed = self.drain_outbox_to(&peer.device_id, user_id).await?;
        if pushed.skipped {
            // Quietly: the peer refused a connection moments ago and is silent. The next
            // cycle tries again once two minutes have passed or a heartbeat arrives.
            return Ok(SyncResult {
                peer_device_id: peer.device_id, peer_device_name: peer.device_name,
                memories_sent: 0, memories_received: 0, conversations_sent: 0, conflicts_resolved: 0,
                success: false, error: Some("skipped: peer silent since it last refused a connection".into()),
                more_to_send: false,
            });
        }
        let pulled = self.pull_outbox_from(&peer.device_id).await?;

        // Keeps is_first_sync() honest for the paths that still consult it.
        self.update_sync_timestamp(&peer.device_id, true).await?;
        // The sync panel's "last synced" line (2026-10-28): a round that finished cleanly.
        self.transport.peer_last_synced.write().await.insert(peer.device_id.clone(), Utc::now());

        if pushed.entries_sent > 0 || pulled.entries_sent > 0 {
            println!("[ZynkSync] ✓ Sync with {} - sent {} ({} batches), received {} ({} batches)",
                peer.device_name, pushed.entries_sent, pushed.batches, pulled.entries_sent, pulled.batches);
        }
        Ok(SyncResult {
            more_to_send: pushed.more || pulled.more,
            peer_device_id: peer.device_id,
            peer_device_name: peer.device_name,
            memories_sent: pushed.entries_sent,
            memories_received: pulled.entries_sent,
            conversations_sent: 0,
            conflicts_resolved: 0,
            success: true,
            error: None,
        })
    }

    /// Record content hashes as tombstones so they are never resurrected by sync.
    pub async fn record_tombstones(&self, hashes: &[String]) -> Result<(), String> {
        crate::sync_outbox::record_memory_tombstones(&self.db_pool, hashes).await
    }

    /// Start background task for periodic message delivery retry
    pub async fn start_message_delivery_loop(self: Arc<Self>) {
        println!("[ZChat] Starting message delivery loop (interval: 30s)");

        let mut interval_timer = interval(Duration::from_secs(30));

        loop {
            interval_timer.tick().await;

            // Check if auto-sync is enabled (use same flag for message delivery)
            {
                let enabled = self.auto_sync_enabled.read().await;
                if !*enabled {
                    continue;
                }
            }

            // Get all paired devices
            let peers = {
                let peers_map = self.transport.peers.read().await;
                peers_map.values().cloned().collect::<Vec<_>>()
            };

            // Try to deliver undelivered messages to each peer
            for peer in peers {
                if peer.paired {
                    match self.deliver_zchat_messages_to_peer(&peer.device_id).await {
                        Ok(0) => {}, // No messages to deliver
                        Ok(count) => println!("[ZChat] ✓ Delivered {} message(s) to {}", count, peer.device_name),
                        Err(e) if e.contains("No IP address") => {}, // Silent - common when device offline
                        Err(e) => println!("[ZChat] Delivery retry failed for {}: {}", peer.device_name, e),
                    }
                }
            }
        }
    }

    /// Tell each of `targets` (devices this one already syncs with) about each of `about`
    /// (devices it has just paired with). A device takes another only from one it already
    /// trusts (`handle_introduce`), so after a pairing each of the two devices tells its
    /// own partners. Every notice is written down first and crossed off when it has
    /// arrived; one that does not arrive goes out when its device is next heard from
    /// (`flush_pending_introductions_for_peer`, at the heartbeat). The notices go out
    /// together, each bounded by `wait`.
    pub(crate) async fn announce(&self, targets: &[String], about: &[String], wait: Duration) {
        let mut sends = Vec::new();
        for target in targets {
            for new in about {
                if target == new || *target == self.device_id || *new == self.device_id { continue; }
                // A pairing made now is news of now, whatever waited for the pair before.
                if let Err(e) = sqlx::query(
                    "INSERT INTO zynk_pending_introductions (target_peer_id, new_device_id) VALUES (?, ?)
                     ON CONFLICT (target_peer_id, new_device_id) DO UPDATE SET created_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')")
                    .bind(target).bind(new).execute(&self.db_pool).await {
                    eprintln!("[ZynkSync] could not write down an introduction to deliver: {}", e);
                }
                sends.push(self.deliver_introduction(target.clone(), new.clone(), wait, false));
            }
        }
        futures::future::join_all(sends).await;
    }

    /// One notice: `target_id` is told of `new_id`. True when nothing is left to do for the
    /// pair, false when the notice waits. `late` marks a notice that waited: it carries the
    /// time it was written, and the device told refuses it if it has removed that device
    /// since (`notice_predates_removal`).
    async fn deliver_introduction(&self, target_id: String, new_id: String, wait: Duration, late: bool) -> bool {
        type About = (String, Option<String>, Option<i64>, Option<Vec<u8>>, Option<String>);
        let about: Option<About> = sqlx::query_as(
            "SELECT device_name, device_ip, port, tls_cert_der, owner_user_id FROM zynk_devices WHERE device_id = ? AND sync_paired = 1")
            .bind(&new_id).fetch_optional(&self.db_pool).await.ok().flatten();
        let target: Option<(String, Option<String>, Option<i64>)> = sqlx::query_as(
            "SELECT device_name, device_ip, port FROM zynk_devices WHERE device_id = ? AND sync_paired = 1")
            .bind(&target_id).fetch_optional(&self.db_pool).await.ok().flatten();
        // One of the two is no sync partner here any more (removed since the notice was
        // written): there is nothing to say, now or later. This is what keeps a device
        // removed here from ever being introduced by a notice from before.
        let (Some((new_name, new_ip, new_port, new_cert, owner)), Some((target_name, target_ip, target_port))) = (about, target) else {
            self.forget_introduction(&target_id, &new_id).await;
            return true;
        };
        // No address or certificate to pass on yet, or nowhere to send it: it waits.
        let (Some(new_ip), Some(new_cert), Some(target_ip)) = (
            new_ip.filter(|ip| !ip.is_empty()), new_cert.filter(|c| !c.is_empty()), target_ip.filter(|ip| !ip.is_empty()),
        ) else { return false };

        let mut payload = serde_json::json!({
            "new_device_id": new_id,
            "new_device_name": new_name,
            "new_device_cert_der": BASE64.encode(&new_cert),
            "introducer_device_id": self.device_id,
            "new_device_ip": new_ip,
            "new_device_port": new_port.unwrap_or(DEFAULT_SYNC_PORT as i64),
        });
        if let Some(uid) = owner { payload["new_device_user_id"] = serde_json::json!(uid); }
        if late {
            let since: Option<String> = sqlx::query_scalar(
                "SELECT created_at FROM zynk_pending_introductions WHERE target_peer_id = ? AND new_device_id = ?")
                .bind(&target_id).bind(&new_id).fetch_optional(&self.db_pool).await.ok().flatten();
            // Crossed off in the meantime (it arrived by the first try): nothing to do.
            let Some(since) = since else { return true };
            payload["kept_since"] = serde_json::json!(since);
        }

        let url = format!("https://{}:{}/api/zynksync/introduce", target_ip, target_port.unwrap_or(DEFAULT_SYNC_PORT as i64));
        let client = self.transport.http_client.read().await.clone();
        // The device meant is named: an address is only where it was last seen, and another
        // device answering there refuses (421) instead of taking the notice in its place.
        let sent = client.post(&url).header("x-target-device-id", &target_id).json(&payload).timeout(wait).send().await;
        let done = match sent {
            Ok(r) if r.status().is_success() => {
                // A refusal comes back as plain words under a success status (the route's
                // error is a String). Only an answer that names the answering device took
                // the notice. A refusal is final: asking again would not change it.
                let body = r.text().await.unwrap_or_default();
                let took = serde_json::from_str::<serde_json::Value>(&body).ok().map_or(false, |v| v.get("device_id").is_some());
                if took {
                    println!("[ZynkSync] ✓ Told {} about {}", target_name, new_name);
                } else {
                    println!("[ZynkSync] {} did not take the introduction of {}: {}", target_name, new_name, body.chars().take(120).collect::<String>());
                }
                true
            }
            Ok(r) => {
                println!("[ZynkSync] {} answered {} to the introduction of {}; it is told when it is next heard from", target_name, r.status(), new_name);
                false
            }
            Err(e) => {
                println!("[ZynkSync] {} was not reached with the introduction of {}; it is told when it is next heard from ({})", target_name, new_name, e);
                false
            }
        };
        if done { self.forget_introduction(&target_id, &new_id).await; }
        done
    }

    async fn forget_introduction(&self, target_id: &str, new_id: &str) {
        let _ = sqlx::query("DELETE FROM zynk_pending_introductions WHERE target_peer_id = ? AND new_device_id = ?")
            .bind(target_id).bind(new_id).execute(&self.db_pool).await;
    }

    /// Deliver the introductions that waited for a peer that has just answered.
    pub(crate) async fn flush_pending_introductions_for_peer(&self, peer_id: &str) {
        let waiting: Vec<String> = sqlx::query_scalar(
            "SELECT new_device_id FROM zynk_pending_introductions WHERE target_peer_id = ? ORDER BY id")
            .bind(peer_id).fetch_all(&self.db_pool).await.unwrap_or_default();
        for new_id in waiting {
            self.deliver_introduction(peer_id.to_string(), new_id, Duration::from_secs(5), true).await;
        }
    }

    /// A device paired here by hand, or introduced by a partner at a pairing, is no
    /// removed device any more.
    pub(crate) async fn forget_removed(&self, device_id: &str) {
        let _ = sqlx::query("DELETE FROM zynk_removed_devices WHERE device_id = ?")
            .bind(device_id).execute(&self.db_pool).await;
    }

    /// Deliver any queued cascade-remove notifications for a peer that just came online.
    /// A device that was paired again since it was removed is not removed by a notice from
    /// before: such a notice is dropped here and never sent.
    pub(crate) async fn flush_pending_removals_for_peer(&self, peer_id: &str, peer_ip: &str) {
        if let Err(e) = sqlx::query(
            "DELETE FROM zynk_pending_removals WHERE target_peer_id = ?
               AND cascade_device_id IN (SELECT device_id FROM zynk_devices WHERE sync_paired = 1)")
            .bind(peer_id).execute(&self.db_pool).await {
            eprintln!("[ZynkSync] could not drop removal notices for devices paired again: {}", e);
        }
        let pending = sqlx::query(
            "SELECT id, sender_device_id, cascade_device_id FROM zynk_pending_removals WHERE target_peer_id = ?"
        )
        .bind(peer_id)
        .fetch_all(&self.db_pool)
        .await
        .unwrap_or_default();

        if pending.is_empty() { return; }
        println!("[ZynkSync] Retrying {} queued removal(s) for peer {}", pending.len(), &peer_id[..8.min(peer_id.len())]);

        let http_client = self.transport.http_client.read().await.clone();
        let peer_port = self.peer_port_by_id(peer_id).await;
        let mut delivered_ids: Vec<i64> = Vec::new();

        for row in &pending {
            let row_id: i64 = row.try_get("id").unwrap_or(0);
            let sender_id: String = row.try_get("sender_device_id").unwrap_or_default();
            let cascade_id: String = row.try_get("cascade_device_id").unwrap_or_default();

            let url = format!("https://{}:{}/api/zynksync/notify-unsynced", peer_ip, peer_port);
            let payload = serde_json::json!({
                "removed_device_id": sender_id,
                "cascade_device_id": cascade_id,
            });

            match http_client.post(&url).json(&payload).send().await {
                Ok(r) if r.status().is_success() => {
                    println!("[ZynkSync] ✓ Delivered deferred cascade-remove to peer {}", &peer_id[..8.min(peer_id.len())]);
                    delivered_ids.push(row_id);
                }
                _ => {} // Still unreachable — keep for next heartbeat
            }
        }

        for id in delivered_ids {
            sqlx::query("DELETE FROM zynk_pending_removals WHERE id = ?")
                .bind(id)
                .execute(&self.db_pool)
                .await.ok();
        }
    }

    /// Send a heartbeat ping to all paired peers
    pub async fn start_heartbeat_loop(self: Arc<Self>) {
        let mut interval_timer = interval(Duration::from_secs(15));
        loop {
            interval_timer.tick().await;

            let enabled = self.auto_sync_enabled.read().await;
            if !*enabled { continue; }
            drop(enabled);

            let peers = {
                let peers_map = self.transport.peers.read().await;
                peers_map.values().cloned().collect::<Vec<_>>()
            };

            for peer in peers {
                if !peer.paired { continue; }
                // A peer that has not answered is pinged less and less often (15 s doubling
                // to two minutes); its own heartbeat reaching us clears that at once.
                if self.transport.backoff_active(&peer.device_id).await { continue; }
                self.heartbeat_once(&peer).await;
            }
        }
    }

    /// One heartbeat to one peer, and what follows from its answer. True when the peer
    /// accepted it.
    pub(crate) async fn heartbeat_once(&self, peer: &PeerDevice) -> bool {
        let url = format!("https://{}:{}/api/presence/heartbeat", peer.host, peer.port);
        let body = serde_json::json!({ "device_id": self.device_id });
        let client = self.transport.http_client.read().await.clone();
        let result = client
            .post(&url)
            .json(&body)
            .timeout(Duration::from_secs(5))
            .send()
            .await;
        // Only an answer that accepts the heartbeat counts. A device that has removed
        // this one, or has never heard of it, answers 401. Until 2026-12-20 any answer
        // at all counted, so the panel showed such a device as online while it refused
        // every sync (the desktop on Matt's OnePlus, 19 December, KI-237).
        let accepted = matches!(&result, Ok(r) if r.status().is_success());
        if accepted {
            self.transport.backoff_clear(&peer.device_id).await;
            {
                let mut map = self.transport.peer_last_seen.write().await;
                map.insert(peer.device_id.clone(), Utc::now());
            }
            // Deliver any cascade-remove notifications that failed when peer was offline
            self.flush_pending_removals_for_peer(&peer.device_id, &peer.host).await;
            // And any device it has not yet been told of (it was off at the pairing).
            self.flush_pending_introductions_for_peer(&peer.device_id).await;
        } else {
            self.transport.backoff_note_failure(&peer.device_id, HEARTBEAT_BACKOFF_BASE_SECS, HEARTBEAT_BACKOFF_MAX_SECS).await;
        }
        accepted
    }

    /// Send goodbye signal to all paired peers (called on clean shutdown)

    /// Start automatic synchronization loop
    /// The outbox's AUTOINCREMENT sequence: rises with every queued change, never
    /// falls (pruning deletes rows, not the sequence).
    async fn outbox_sequence(&self) -> i64 {
        sqlx::query_scalar::<_, i64>("SELECT COALESCE((SELECT seq FROM sqlite_sequence WHERE name = 'sync_outbox'), 0)")
            .fetch_one(&self.db_pool).await.unwrap_or(0)
    }

    /// Resolves once the outbox has grown past `since` (polled every `OUTBOX_POLL_SECS`).
    async fn outbox_changed(&self, since: i64) {
        loop {
            tokio::time::sleep(Duration::from_secs(OUTBOX_POLL_SECS)).await;
            if self.outbox_sequence().await > since {
                return;
            }
        }
    }

    /// Wait until the outbox has been quiet for one poll, or `OUTBOX_SETTLE_MAX_SECS`
    /// have passed — so a burst of edits goes in one cycle, not one each.
    async fn outbox_settle(&self) {
        let started = std::time::Instant::now();
        let mut seq = self.outbox_sequence().await;
        while started.elapsed() < Duration::from_secs(OUTBOX_SETTLE_MAX_SECS) {
            tokio::time::sleep(Duration::from_secs(OUTBOX_POLL_SECS)).await;
            let now = self.outbox_sequence().await;
            if now == seq {
                return;
            }
            seq = now;
        }
    }

    pub async fn start_auto_sync(self: Arc<Self>) {
        use std::sync::atomic::Ordering;
        {
            let mut enabled = self.auto_sync_enabled.write().await;
            *enabled = true;
        }
        if self.auto_sync_loop_running.swap(true, Ordering::SeqCst) {
            println!("[ZynkSync] Auto-sync loop already running — resumed, not duplicated");
            return;
        }
        println!("[ZynkSync] Starting auto-sync loop (interval: {}s)", self.sync_interval_secs);

        let mut interval_timer = interval(Duration::from_secs(self.sync_interval_secs));
        // A cycle that outlasts the interval (a long first-contact slice) must not be
        // followed by a burst of catch-up ticks.
        interval_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last_outbox_seq = self.outbox_sequence().await;

        loop {
            // Wake on the timer, or within seconds of a local change. A change is a
            // new outbox row (the triggers write one for every memory, message,
            // thread, link or key change), seen as a higher AUTOINCREMENT sequence —
            // pruning cannot move that backwards. Before 2026-10-06 changes waited
            // for the next tick, so a memory took one to two minutes to reach the
            // other devices; the old push path felt instant, and users noticed.
            let kicked = tokio::select! {
                _ = interval_timer.tick() => false,
                _ = self.outbox_changed(last_outbox_seq) => true,
            };
            if kicked {
                // Let a burst of edits settle (a few seconds at most), then push the
                // timer out so the safety cycle does not follow straight after.
                self.outbox_settle().await;
                interval_timer.reset();
            }
            last_outbox_seq = self.outbox_sequence().await;

            // Check if still enabled
            {
                let enabled = self.auto_sync_enabled.read().await;
                if !*enabled {
                    println!("[ZynkSync] Auto-sync stopped");
                    self.auto_sync_loop_running.store(false, Ordering::SeqCst);
                    break;
                }
            }

            // Get all peers
            let peers = {
                let peers_map = self.transport.peers.read().await;
                peers_map.values().cloned().collect::<Vec<_>>()
            };

            if peers.is_empty() {
                continue;
            }

            // Auto-sync trigger — detail logged per-peer below

            // Get current user_id for syncing
            let user_id = match self.user_id() {
                Ok(id) => id,
                Err(e) => {
                    eprintln!("[ZynkSync] ✗ Failed to get user_id: {}", e);
                    continue;
                }
            };

            // Bidirectional sync with each peer (outbox each way, newest row wins)
            for peer in peers {
                // An unreachable peer is left alone for a growing while (a minute, doubling
                // to ten) rather than built a slice every cycle; the heartbeat, or the peer
                // reaching us, ends the wait.
                if self.transport.backoff_active(&peer.device_id).await { continue; }
                // A first contact goes slice after slice, a second apart, instead of one
                // slice per tick (KI-068 keeps each request at 300 rows; the pacing was
                // never the point). Capped so a peer that always says "more" cannot pin
                // the loop on itself.
                let mut rounds = 0usize;
                let result = loop {
                    let r = self.sync_bidirectional(&peer.device_id, &user_id).await;
                    match &r {
                        Ok(res) if res.more_to_send && rounds < FULL_SEND_MAX_ROUNDS => {
                            rounds += 1;
                            tokio::time::sleep(Duration::from_secs(FULL_SEND_SLICE_PAUSE_SECS)).await;
                            continue;
                        }
                        _ => break r,
                    }
                };
                match result {
                    Ok(result) => {
                        self.transport.backoff_clear(&peer.device_id).await;
                        if result.memories_sent > 0 || result.memories_received > 0 {
                            println!("[ZynkSync] ✓ Auto-synced with {} - sent: {}, received: {}",
                                peer.device_name, result.memories_sent, result.memories_received);
                        }
                        if result.memories_received > 0 {
                            if let Ok(guard) = crate::APP_HANDLE.lock() {
                                if let Some(app) = guard.as_ref() {
                                    let _ = app.emit("zynksync-memories-updated",
                                        serde_json::json!({ "count": result.memories_received }));
                                }
                            }
                        }
                    }
                    Err(e) => {
                        // Debounce connection/TLS errors: only log once per 30 s per peer to
                        // avoid flooding logcat when a known-paired device is temporarily
                        // unreachable (e.g. TLS HandshakeFailure from a paired IP).
                        let is_conn_error = e.contains("HandshakeFailure")
                            || e.contains("handshake")
                            || e.contains("tls")
                            || e.contains("TLS")
                            || e.contains("connection")
                            || e.contains("connect")
                            || e.contains("tcp")
                            || e.contains("network")
                            || e.contains("os error")
                            || e.contains("unreachable")
                            || e.contains("refused")
                            || e.contains("timed out");
                        if is_conn_error {
                            let wait = self.transport.backoff_note_failure(&peer.device_id, SYNC_BACKOFF_BASE_SECS, SYNC_BACKOFF_MAX_SECS).await;
                            if wait >= SYNC_BACKOFF_MAX_SECS {
                                println!("[ZynkSync] {} unreachable; next try in {} min", peer.device_name, wait / 60);
                            }
                            let should_log = {
                                let map = self.transport.last_conn_error_logged.read().await;
                                match map.get(&peer.device_id) {
                                    Some(last) => Utc::now().signed_duration_since(*last).num_seconds() >= 30,
                                    None => true,
                                }
                            };
                            if should_log {
                                eprintln!("[ZynkSync] ✗ Auto-sync failed with {} (connection error — suppressing repeats for 30 s): {}",
                                    peer.device_name, e);
                                self.transport.last_conn_error_logged.write().await.insert(peer.device_id.clone(), Utc::now());
                                // A peer the heartbeat says is alive, yet connections to it
                                // fail: the pooled connections are the likely culprit (its
                                // app restarted; the desktop kept failing for 25 minutes on
                                // 2026-10-01). Start a fresh client — the heartbeat has
                                // already shown the peer itself answers.
                                if peer.is_online {
                                    match self.rebuild_http_client().await {
                                        Ok(()) => println!("[ZynkSync] {} is online but unreachable — HTTP client rebuilt", peer.device_name),
                                        Err(err) => eprintln!("[ZynkSync] HTTP client rebuild failed: {}", err),
                                    }
                                }
                            }
                        } else {
                            eprintln!("[ZynkSync] ✗ Auto-sync failed with {}: {}", peer.device_name, e);
                        }
                    }
                }
            }
        }
    }

    /// Stop automatic synchronization (HTTP server keeps running for ZynkLink)
    pub async fn stop_auto_sync(&self) {
        // Stop auto-sync loop only - HTTP server stays running for ZynkLink
        let mut enabled = self.auto_sync_enabled.write().await;
        *enabled = false;
        println!("[ZynkSync] Auto-sync disabled (HTTP server still running for ZynkLink)");
    }

    /// Broadcast a pause signal to all sync-paired peers so they also pause
    pub async fn broadcast_pause_to_peers(&self) -> usize {
        println!("[ZynkSync] Broadcasting pause to all paired devices");
        let peers = {
            let peers_map = self.transport.peers.read().await;
            peers_map.values().filter(|p| p.paired).cloned().collect::<Vec<_>>()
        };
        let mut count = 0;
        for peer in peers {
            let endpoint = format!("{}/api/zynksync/pause", peer.url);
            let client = self.transport.http_client.read().await.clone();
            match client
                .post(&endpoint)
                .header("X-Device-ID", &self.device_id)
                .timeout(Duration::from_secs(5))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => {
                    count += 1;
                    println!("[ZynkSync] ✓ Pause broadcast to {}", peer.device_name);
                }
                Ok(r) => eprintln!("[ZynkSync] ✗ Pause rejected by {}: {}", peer.device_name, r.status()),
                Err(e) => eprintln!("[ZynkSync] ✗ Could not reach {} for pause: {}", peer.device_name, e),
            }
        }
        count
    }

    /// Tell every paired device that a reminder's ring was stopped here (todo.rs, KI-151).
    /// All at once and briefly: a device that is off or out of reach must not hold up the
    /// one ringing in the next room. Returns how many took it.
    pub async fn broadcast_ring_stopped(&self, at: i64, name: &str) -> usize {
        let peers = {
            let peers_map = self.transport.peers.read().await;
            peers_map.values().filter(|p| p.paired).cloned().collect::<Vec<_>>()
        };
        let client = self.transport.http_client.read().await.clone();
        let body = serde_json::json!({ "at": at, "name": name });
        let sends = peers.iter().map(|peer| {
            let (client, body) = (client.clone(), body.clone());
            let endpoint = format!("{}/api/zynksync/ring-stopped", peer.url);
            async move {
                matches!(client.post(&endpoint).header("X-Device-ID", &self.device_id).json(&body)
                    .timeout(Duration::from_secs(4)).send().await, Ok(r) if r.status().is_success())
            }
        });
        let took = futures::future::join_all(sends).await.into_iter().filter(|ok| *ok).count();
        println!("[ZynkSync] a reminder's ring was stopped here: {} of {} paired devices told", took, peers.len());
        took
    }

    /// Broadcast a resume signal to all sync-paired peers so they also resume
    pub async fn broadcast_resume_to_peers(&self) -> usize {
        println!("[ZynkSync] Broadcasting resume to all paired devices");
        let peers = {
            let peers_map = self.transport.peers.read().await;
            peers_map.values().filter(|p| p.paired).cloned().collect::<Vec<_>>()
        };
        let mut count = 0;
        for peer in peers {
            let endpoint = format!("{}/api/zynksync/resume", peer.url);
            let client = self.transport.http_client.read().await.clone();
            match client
                .post(&endpoint)
                .header("X-Device-ID", &self.device_id)
                .timeout(Duration::from_secs(5))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => {
                    count += 1;
                    println!("[ZynkSync] ✓ Resume broadcast to {}", peer.device_name);
                }
                Ok(r) => eprintln!("[ZynkSync] ✗ Resume rejected by {}: {}", peer.device_name, r.status()),
                Err(e) => eprintln!("[ZynkSync] ✗ Could not reach {} for resume: {}", peer.device_name, e),
            }
        }
        count
    }

    /// Check if auto-sync is currently enabled
    pub async fn is_auto_sync_enabled(&self) -> bool {
        let enabled = self.auto_sync_enabled.read().await;
        *enabled
    }

    /// Get list of peer devices

    /// Request pairing with a peer device (generates code on this device)
    pub async fn request_pairing(&self, peer_id: &str) -> Result<String, String> {
        let pairing_code = self.generate_pairing_code().await?;

        // Update peer with pairing code
        {
            let mut peers_map = self.transport.peers.write().await;
            if let Some(peer) = peers_map.get_mut(peer_id) {
                peer.pairing_code = Some(pairing_code.clone());
                println!("[ZynkSync] Generated a pairing code for {}", peer.device_name);
            } else {
                return Err(format!("Peer {} not found", peer_id));
            }
        }

        Ok(pairing_code)
    }

    /// Verify pairing code and authorize peer
    pub async fn verify_pairing_code(&self, peer_id: &str, code: &str) -> Result<(), String> {
        let mut peers_map = self.transport.peers.write().await;

        if let Some(peer) = peers_map.get_mut(peer_id) {
            match &peer.pairing_code {
                Some(expected_code) if expected_code == code => {
                    peer.paired = true;
                    peer.pairing_code = None;  // Clear code after successful pairing

                    // Also clear pairing code from database
                    let _ = sqlx::query(
                        "UPDATE zynk_devices SET pairing_code = NULL, pairing_code_expires_at = NULL
                         WHERE device_id = ?"
                    )
                    .bind(&self.device_id)
                    .execute(&self.db_pool)
                    .await;

                    println!("[ZynkSync] ✓ Paired with {} ({})", peer.device_name, peer.device_id);
                    Ok(())
                }
                Some(_) => Err("Incorrect pairing code".to_string()),
                None => Err("No pairing code set. Request pairing first.".to_string()),
            }
        } else {
            Err(format!("Peer {} not found", peer_id))
        }
    }

    /// Start HTTP server to receive sync requests from peers
    /// Returns the actual port the server is listening on
    /// This device's own row in zynk_devices. zynk_device_pairings references it, so
    /// a device that never generated a pairing code (a phone that only ever entered
    /// one) could not record its sync timestamps: every sync it started failed with a
    /// foreign-key error. Found by the two-peer harness, 2026-09-17.

    pub async fn start_http_server(self: Arc<Self>) -> Result<u16, String> {
        // Clean up any old process using port 57963 (handles hot reload issues)
        // NOTE: Port cleanup is now handled in lib.rs start_zynksync() before creating the service
        // Self::cleanup_port_57963();

        // Public routes — reachable without a client cert (pairing bootstrap only).
        let transport = self.transport.clone();

        // ZynkSync's own routes: pairing and sync codes are public (a device that is
        // not yet paired must reach them); everything else needs a verified peer.
        let sync_public = Router::new()
            .route("/api/zynksync/info", axum::routing::get(handle_device_info))
            .route("/api/zynksync/pair/begin", post(handle_pair_begin))
            .route("/api/zynksync/pair/finish", post(handle_pair_finish))
            .route("/api/zynksync/verify-pairing", post(handle_verify_pairing))
            .with_state(Arc::clone(&self));

        let sync_protected = Router::new()
            .route("/api/zynksync/introduce", post(handle_introduce))
            .route("/api/zynksync/notify-unsynced", post(handle_notify_unsynced))
            .route("/api/zynksync/outbox", post(handle_receive_outbox))
            .route("/api/zynksync/outbox/pull", post(handle_pull_outbox))
            .route("/api/presence/heartbeat", post(handle_heartbeat))
            .route("/api/presence/goodbye", post(handle_goodbye))
            .route("/api/zynksync/pause", post(handle_pause))
            .route("/api/zynksync/resume", post(handle_resume))
            .route("/api/zynksync/ring-stopped", post(handle_ring_stopped))
            .route("/api/ollama/*path", any(handle_ollama_proxy))
            // A history or memory push can exceed the 2 MB default (KI-068). Applies to
            // the routes above it, which is how axum layers work.
            .layer(axum::extract::DefaultBodyLimit::max(32 * 1024 * 1024))
            .layer(axum::middleware::from_fn_with_state(
                Arc::clone(&transport),
                crate::transport::require_verified_device,
            ))
            .with_state(Arc::clone(&self));

        // The other two services register their own bundles with the transport.
        let app = Router::new()
            .merge(sync_public)
            .merge(sync_protected)
            .merge(crate::zynklink::routes(Arc::clone(&transport)))
            .merge(crate::zchat::routes(Arc::clone(&transport)))
            .layer(axum::middleware::from_fn_with_state(
                Arc::clone(&transport),
                crate::transport::inject_verified_device,
            ));

        self.transport.clone().serve(app).await
    }
}



/// Axum handler for getting device info (used when adding devices manually)
async fn handle_device_info(
    State(service): State<Arc<ZynkSyncService>>,
) -> Result<Json<serde_json::Value>, String> {
    Ok(Json(serde_json::json!({
        "device_id": service.device_id,
        "device_name": service.device_name(),
        "version": "1.0.0"
    })))
}

/// Pairing, the showing device's side (2026-12-10, pair_exchange.rs). The code is never
/// sent. The joining device begins a run with its message and gets this device's
/// message back; it then sends what it has to say sealed under the key the two messages
/// give. That opens here only when the joining device used the code this device shows.
/// A sealed request that does not open is a wrong guess: the fifth cancels the code. A
/// run begun and never ended tells its caller nothing and is not counted.
///
/// A refusal answers 400 with `{"error": "..."}`.
async fn handle_pair_begin(
    State(service): State<Arc<ZynkSyncService>>,
    Json(request): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, Json<serde_json::Value>)> {
    pair_begin_inner(service, request).await.map(Json).map_err(|e| {
        (axum::http::StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": e })))
    })
}

async fn pair_begin_inner(service: Arc<ZynkSyncService>, request: serde_json::Value) -> Result<serde_json::Value, String> {
    let their_message = request.get("message").and_then(|v| v.as_str())
        .and_then(|b64| BASE64.decode(b64).ok())
        .ok_or("Missing pairing message")?;
    let code: Option<String> = sqlx::query_scalar(
        "SELECT pairing_code FROM zynk_devices
         WHERE device_id = ? AND pairing_code IS NOT NULL
           AND datetime(pairing_code_expires_at) > datetime('now')")
        .bind(&service.device_id)
        .fetch_optional(&service.db_pool).await
        .map_err(|e| format!("Database query failed: {}", e))?;
    let code = code.ok_or(NO_LIVE_CODE)?;
    let (run, my_message) = crate::pair_exchange::begin(crate::pair_exchange::Side::Shows, crate::pair_exchange::Purpose::OwnDevices, &code);
    let sealer = run.finish(&their_message)?;
    let id = service.transport.keep_pair_run(sealer, code).await;
    Ok(serde_json::json!({ "run": id, "message": BASE64.encode(&my_message) }))
}

pub(crate) const NO_LIVE_CODE: &str = "Invalid or expired pairing code";
pub(crate) const PAIRING_TOOK_TOO_LONG: &str = "The pairing took too long. Try again.";
pub(crate) const OTHER_DEVICE_IS_OLDER: &str = "The other device has an older Zynkbot that pairs another way. Update Zynkbot on it, then pair again.";
pub(crate) const THIS_DEVICE_IS_NEWER: &str = "This device has a newer Zynkbot that pairs another way. Update Zynkbot on the other device, then pair again.";

async fn handle_pair_finish(
    State(service): State<Arc<ZynkSyncService>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(request): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, Json<serde_json::Value>)> {
    // The address the connection really came from, not one named in the request.
    pair_finish_inner(service, addr.ip().to_string(), request).await.map(Json).map_err(|e| {
        (axum::http::StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": e })))
    })
}

async fn pair_finish_inner(service: Arc<ZynkSyncService>, client_ip: String, request: serde_json::Value) -> Result<serde_json::Value, String> {
    let id = request.get("run").and_then(|v| v.as_str()).ok_or("Missing pairing run")?;
    let sealed = request.get("sealed").and_then(|v| v.as_str())
        .and_then(|b64| BASE64.decode(b64).ok())
        .ok_or("Missing sealed pairing request")?;
    let (sealer, code) = service.transport.take_pair_run(id).await.ok_or(PAIRING_TOOK_TOO_LONG)?;
    let plain = match sealer.open(&sealed) {
        Ok(p) => p,
        Err(_) => {
            // A wrong code. Guesses are counted for the code, whoever sends them: the
            // fifth cancels it.
            if service.transport.wrong_guess("pairing").await {
                *service.transport.pairing_code.write().await = None;
                sqlx::query("UPDATE zynk_devices SET pairing_code = NULL, pairing_code_expires_at = NULL WHERE device_id = ?")
                    .bind(&service.device_id).execute(&service.db_pool).await.ok();
                println!("[ZynkSync] ⛔ Pairing code cancelled after {} wrong guesses (the last from {})", crate::transport::CODE_GUESSES, client_ip);
                return Err(crate::transport::TOO_MANY_GUESSES.to_string());
            }
            println!("[ZynkSync] ✗ A pairing request sealed with another code from {}", client_ip);
            return Err(NO_LIVE_CODE.to_string());
        }
    };
    let inner: serde_json::Value = serde_json::from_slice(&plain).map_err(|_| "The pairing request could not be read")?;
    // A code pairs one device, once, and not after its time: it is ended here in one
    // statement, so of two requests sealed with the same code only one goes on.
    let ended = sqlx::query(
        "UPDATE zynk_devices SET pairing_code = NULL, pairing_code_expires_at = NULL
         WHERE device_id = ? AND pairing_code = ?
           AND datetime(pairing_code_expires_at) > datetime('now')")
        .bind(&service.device_id).bind(&code)
        .execute(&service.db_pool).await
        .map_err(|e| format!("Database query failed: {}", e))?;
    if ended.rows_affected() != 1 { return Err(NO_LIVE_CODE.to_string()); }
    *service.transport.pairing_code.write().await = None;
    service.transport.guesses_start_again("pairing").await;
    let answer = accept_paired_device(service, client_ip, inner).await?;
    let sealed_answer = sealer.seal(answer.to_string().as_bytes())?;
    Ok(serde_json::json!({ "sealed": BASE64.encode(&sealed_answer) }))
}

/// The route devices paired through until 2026-12-10. A device with an older Zynkbot
/// that calls it is told to update; nothing it sends is read.
async fn handle_verify_pairing() -> (axum::http::StatusCode, Json<serde_json::Value>) {
    (axum::http::StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": THIS_DEVICE_IS_NEWER })))
}

/// The joining device proved it knows the code (pair_finish_inner): take it into this
/// device's list with the certificate it sent, and answer with this device's own. This
/// is bidirectional pairing: the showing device lists the joining one by itself.
async fn accept_paired_device(
    service: Arc<ZynkSyncService>,
    client_ip: String,
    request: serde_json::Value,
) -> Result<serde_json::Value, String> {

    // Extract client device info (for bidirectional pairing)
    let client_device_id = request.get("client_device_id")
        .and_then(|v| v.as_str())
        .ok_or("Missing client_device_id parameter")?;

    let client_device_name = request.get("client_device_name")
        .and_then(|v| v.as_str())
        .ok_or("Missing client_device_name parameter")?;

    // Extract client's user_id for validation (optional for backwards compatibility)
    let client_user_id = request.get("client_user_id")
        .and_then(|v| v.as_str());

    // Extract client's TLS cert DER (base64 encoded) for certificate pinning
    let client_cert_der: Option<Vec<u8>> = request
        .get("client_cert_der")
        .and_then(|v| v.as_str())
        .and_then(|b64| BASE64.decode(b64).ok());
    println!("[TLS] Client cert received: {} bytes", client_cert_der.as_ref().map_or(0, |d| d.len()));
    // A pairing writes down a device by its certificate, which is how every later
    // request from it is recognised. One without a certificate could never be
    // recognised, and one in this device's own name is not another device
    // (review, 2026-12-11).
    if client_cert_der.as_ref().map_or(true, |d| d.is_empty()) {
        return Err("The joining device sent no certificate".to_string());
    }
    if client_device_id == service.device_id {
        return Err("The joining device gave this device's own id".to_string());
    }


    println!("[ZynkSync] Verifying pairing code [REDACTED] for client: {} ({}) from IP: {}",
        client_device_name, client_device_id, client_ip);

    if let Some(client_uid) = client_user_id {
        println!("[ZynkSync] Client provided user_id: {}", client_uid);
    } else {
        println!("[ZynkSync] ⚠ Warning: Client did not provide user_id (security validation disabled)");
    }

    println!("[ZynkSync] ✓ Pairing code verified! Auto-adding client: {} ({})",
        client_device_name, client_device_id);

    // BIDIRECTIONAL PAIRING: Automatically add the client device to our peer list
    let port: u16 = request.get("client_port").and_then(|v| v.as_u64()).map(|p| p as u16).unwrap_or(DEFAULT_SYNC_PORT);
    let peer = PeerDevice {
        device_id: client_device_id.to_string(),
        device_name: client_device_name.to_string(),
        host: client_ip.to_string(),
        port,
        url: format!("https://{}:{}", client_ip, port),
        last_seen: Utc::now(),
        paired: true,
        pairing_code: None,
        user_id: None,  // Not relevant - this is the HOST adding the CLIENT
        is_online: false,
        last_synced: None,
    };

    // Store client device with its TLS cert for future pinned connections
    sqlx::query(
        "INSERT INTO zynk_devices (device_id, device_name, device_ip, port, device_platform, is_paired, sync_paired, tls_cert_der, last_seen_at, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (device_id) DO UPDATE
         SET device_name = excluded.device_name,
             device_ip = excluded.device_ip,
             port = excluded.port,
             is_paired = excluded.is_paired,
             sync_paired = excluded.sync_paired,
             tls_cert_der = excluded.tls_cert_der,
             last_seen_at = excluded.last_seen_at"
    )
    .bind(client_device_id)
    .bind(client_device_name)
    .bind(&client_ip)
    .bind(port as i32)
    .bind("")  // device_platform
    .bind(true)  // is_paired
    .bind(true)  // sync_paired
    .bind(client_cert_der.as_deref())
    .bind(Utc::now())
    .bind(Utc::now())
    .execute(&service.db_pool)
    .await
    .map_err(|e| format!("Failed to save client device: {}", e))?;

    // Rebuild HTTP client to trust this client's cert for future requests
    if let Err(e) = service.rebuild_http_client().await {
        println!("[TLS] Warning: could not rebuild HTTP client after bidirectional pairing: {}", e);
    }

    // Add to peers map
    {
        let mut peers_map = service.transport.peers.write().await;
        peers_map.insert(client_device_id.to_string(), peer);
    }

    println!("[ZynkSync] ✓ Bidirectional pairing complete - client added to peer list");
    // A pairing made here by hand ends any earlier removal of that device.
    service.forget_removed(client_device_id).await;

    // Get host's user_id for identity sync and security validation
    let host_user_id = match service.user_id() {
        Ok(uid) => {
            println!("[ZynkSync] Host user_id: {}", uid);
            Some(uid)
        }
        Err(e) => {
            println!("[ZynkSync] Warning: Could not get host user_id: {} (pairing will proceed without identity validation)", e);
            None
        }
    };

    // SMART SECURITY CHECK: Evaluate pairing safety
    // Option 4: Allow if user_ids match OR client has 0 memories (new device)
    // Warn if user_ids mismatch AND client has existing memories
    let client_memory_count = request.get("client_memory_count")
        .and_then(|v| v.as_i64())
        .unwrap_or(0) as i32;

    let mut warning_info: Option<serde_json::Value> = None;

    if let (Some(ref host_uid), Some(client_uid)) = (host_user_id.as_ref(), client_user_id) {
        if host_uid.as_str() != client_uid {
            // Different user_ids detected
            if client_memory_count > 0 {
                // WARN: Client has existing memories and will adopt new identity
                println!("[ZynkSync] ⚠️ WARNING: user_id mismatch with existing data - host: {}, client: {}, client memories: {}",
                    host_uid, client_uid, client_memory_count);

                warning_info = Some(serde_json::json!({
                    "type": "identity_change",
                    "message": format!(
                        "This device will adopt the identity of '{}' and sync {} existing memories. \
                         Your current device identity will be replaced.",
                        host_uid, client_memory_count
                    ),
                    "client_user_id": client_uid,
                    "host_user_id": host_uid,
                    "client_memory_count": client_memory_count,
                    "severity": "high"
                }));
            } else {
                // OK: New device (no memories), safe to adopt identity
                println!("[ZynkSync] ✓ New device setup: user_id will change from {} to {} (0 memories)",
                    client_uid, host_uid);
            }
        } else {
            // OK: Same user, multiple devices
            println!("[ZynkSync] ✓ Security: user_id validated - both devices belong to user {}", host_uid);
        }
    } else if client_user_id.is_none() {
        println!("[ZynkSync] ⚠ Warning: Client did not provide user_id - security validation skipped");
    } else if host_user_id.is_none() {
        println!("[ZynkSync] ⚠ Warning: Host user_id not available - security validation skipped");
    }

    // This device's own sync partners as they stand now, before the joining device's are
    // taken in below. They are the ones told of the joining device further down.
    let partners_before: Vec<String> = sqlx::query_scalar(
        "SELECT device_id FROM zynk_devices WHERE sync_paired = 1 AND device_id != ? AND device_id != ?")
        .bind(client_device_id).bind(&service.device_id)
        .fetch_all(&service.db_pool).await.unwrap_or_default();

    // REVERSE MESH: Pre-trust peers the client already knows so the host joins their mesh too.
    // We do this synchronously so these peers appear in the mesh_peers response and the
    // background task can introduce the host to them with the right trust chain.
    let client_peers_vec: Vec<serde_json::Value> = request
        .get("client_peers")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    if !client_peers_vec.is_empty() {
        println!("[ZynkSync] Client sent {} peer(s) — pre-trusting for reverse mesh", client_peers_vec.len());
        for peer_val in &client_peers_vec {
            let peer_id = match peer_val.get("device_id").and_then(|v| v.as_str()) {
                Some(id) => id.to_string(),
                None => continue,
            };
            if peer_id == service.device_id { continue; }
            let peer_name = peer_val.get("device_name").and_then(|v| v.as_str()).unwrap_or("unknown").to_string();
            let peer_ip = match peer_val.get("ip").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                Some(ip) => ip.to_string(),
                None => continue,
            };
            let peer_cert: Option<Vec<u8>> = peer_val.get("cert_der")
                .and_then(|v| v.as_str())
                .and_then(|b64| BASE64.decode(b64).ok());
            let peer_port: u16 = peer_val.get("port").and_then(|v| v.as_u64()).map(|p| p as u16).unwrap_or(DEFAULT_SYNC_PORT);
            // As on the joining side: with its certificate, and never over another one.
            match peer_cert.as_deref() {
                Some(cert) if crate::zynklink::certificate_fits(&service.db_pool, &peer_id, cert).await.is_ok() => {}
                _ => {
                    println!("[ZynkSync] Not taking a device the joining side named: no certificate, or it is known here by another");
                    continue;
                }
            }

            sqlx::query(
                "INSERT INTO zynk_devices (device_id, device_name, device_ip, port, is_paired, sync_paired, tls_cert_der, last_seen_at, created_at)
                 VALUES (?, ?, ?, ?, 1, 1, ?, ?, ?)
                 ON CONFLICT (device_id) DO UPDATE
                 SET device_name = excluded.device_name,
                     device_ip = excluded.device_ip,
                     sync_paired = 1,
                     tls_cert_der = excluded.tls_cert_der,
                     last_seen_at = excluded.last_seen_at"
            )
            .bind(&peer_id).bind(&peer_name).bind(&peer_ip)
            .bind(peer_port as i32).bind(peer_cert.as_deref())
            .bind(Utc::now()).bind(Utc::now())
            .execute(&service.db_pool).await.ok();

            {
                let mut map = service.transport.peers.write().await;
                if !map.contains_key(&peer_id) {
                    map.insert(peer_id.clone(), PeerDevice {
                        device_id: peer_id.clone(),
                        device_name: peer_name.clone(),
                        host: peer_ip.clone(),
                        port: peer_port,
                        url: format!("https://{}:{}", peer_ip, peer_port),
                        last_seen: Utc::now(),
                        paired: true,
                        pairing_code: None,
                        user_id: None,
                        is_online: false,
                        last_synced: None,
                    });
                }
            }
            println!("[ZynkSync] Pre-trusted client's peer: {} ({})", peer_name, &peer_id[..8.min(peer_id.len())]);
        }
        if let Err(e) = service.rebuild_http_client().await {
            println!("[TLS] Warning: could not rebuild HTTP client after reverse mesh pre-trust: {}", e);
        }
    }

    // Collect existing peers to include in response (mesh pairing)
    let mesh_peers: Vec<serde_json::Value> = {
        let rows = sqlx::query(
            "SELECT device_id, device_name, device_ip, port, tls_cert_der
             FROM zynk_devices
             WHERE sync_paired = 1 AND device_id != ? AND device_id != ?"
        )
        .bind(client_device_id)
        .bind(&service.device_id)
        .fetch_all(&service.db_pool)
        .await
        .unwrap_or_default();

        rows.iter().filter_map(|row| {
            let dev_id: String = row.try_get("device_id").ok()?;
            let dev_name: String = row.try_get("device_name").ok()?;
            let ip: String = row.try_get("device_ip").ok()?;
            let port_val: i32 = row.try_get("port").ok()?;
            let cert: Option<Vec<u8>> = row.try_get("tls_cert_der").ok().flatten();
            Some(serde_json::json!({
                "device_id": dev_id,
                "device_name": dev_name,
                "ip": ip,
                "port": port_val,
                "cert_der": cert.map(|d| BASE64.encode(&d)),
            }))
        }).collect()
    };

    if !mesh_peers.is_empty() {
        println!("[ZynkSync] Sending {} peer(s) to new device for mesh pairing", mesh_peers.len());
    }

    // Tell our own peers about the new device BEFORE answering it. The new device
    // introduces itself to them the moment it has our answer, and a peer that has
    // not heard from us yet refuses it (401 on 2026-10-15, laptop → OnePlus: the
    // OnePlus then stayed off the laptop's list until a restart). Notices go out
    // together and each is bounded, so an unreachable peer delays the answer by
    // 3 s at most; a notice that does not arrive is kept and goes out when that peer
    // is next heard from (since 2026-12-20; until then a device that was off during a
    // pairing never heard of the new device at all).
    //
    // All of them are told, also those the new device names as its own partners already.
    // Until 2026-12-20 those were left out, on the new device's word. It can be wrong: a
    // device removed while it was off still lists everyone, and Matt's OnePlus that
    // morning listed the desktop, which refused it. Such a device typed a code and the
    // devices that had dropped it were never told (KI-237, tests K9 and K10). A peer
    // that does hold the new device ignores the notice.
    //
    // The new device's own peers, taken in above, hear of this device from the new device
    // itself (`add_device`): it is the one they trust. Until 2026-12-20 this device
    // introduced itself to them here, in the background, naming the new device as the
    // one vouching. Since the review of 2026-12-11 a device cannot be named as vouching
    // by another, so that request was refused every time (KI-237).
    service.announce(&partners_before, &[client_device_id.to_string()], Duration::from_secs(3)).await;

    // Return this host's device info including TLS cert, user_id, and peer list
    let mut response = serde_json::json!({
        "device_id": service.device_id,
        "device_name": service.device_name(),
        "cert_der": BASE64.encode(&service.transport.cert_der),
        "peers": mesh_peers,
    });

    if let Some(uid) = host_user_id {
        response["user_id"] = serde_json::json!(uid);
    }

    // Include warning info if present (frontend will display confirmation dialog)
    if let Some(warning) = warning_info {
        response["warning"] = warning;
    }

    // Log the exact response we're about to send for debugging
    #[cfg(debug_assertions)]
    println!("[ZynkSync] Sending response to client: {}", serde_json::to_string_pretty(&response).unwrap_or_else(|_| "Failed to serialize".to_string()));

    // Validate that the response is proper JSON before sending
    match serde_json::to_string(&response) {
        Ok(json_str) => {
            println!("[ZynkSync] Response validated as proper JSON ({} bytes)", json_str.len());
        }
        Err(e) => {
            println!("[ZynkSync] ERROR: Response is not valid JSON: {}", e);
            return Err(format!("Failed to serialize response: {}", e));
        }
    }

    Ok(response)
}

/// Axum handler for mesh pairing introductions.
/// When device C pairs with B, B notifies A via this endpoint so A auto-pairs with C.
/// Trust rule: only accept introductions from devices already in our sync_paired list.
async fn handle_introduce(
    State(service): State<Arc<ZynkSyncService>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    axum::Extension(sender): axum::Extension<crate::tls::VerifiedDevice>,
    Json(request): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, String> {
    let new_device_id = request.get("new_device_id")
        .and_then(|v| v.as_str())
        .ok_or("Missing new_device_id")?;
    let new_device_name = request.get("new_device_name")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");
    let introducer_device_id = request.get("introducer_device_id")
        .and_then(|v| v.as_str())
        .ok_or("Missing introducer_device_id")?;
    let new_cert_der: Option<Vec<u8>> = request.get("new_device_cert_der")
        .and_then(|v| v.as_str())
        .and_then(|b64| BASE64.decode(b64).ok());

    // Prefer the IP the introducer explicitly declared in the payload (it knows the new device's
    // real address). Fall back to addr.ip() only for self-introductions where sender == new device.
    let new_device_ip = request.get("new_device_ip")
        .and_then(|v| v.as_str())
        .filter(|ip| !ip.is_empty())
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| addr.ip().to_string());
    let new_device_port: u16 = request.get("new_device_port").and_then(|v| v.as_u64()).map(|p| p as u16).unwrap_or(DEFAULT_SYNC_PORT);

    // Who is introducing is the device whose certificate this connection showed, not a
    // name in the request (review, 2026-12-11: any paired device could introduce in
    // another's name). A device may also speak of itself, which changes nothing.
    if introducer_device_id != sender.device_id && new_device_id != sender.device_id {
        println!("[ZynkSync] ✗ Rejected introduction: the request names an introducer that is not its sender");
        return Err("The introducer named is not the device that sent this".to_string());
    }
    // A device already known by another certificate keeps it. Without this an
    // introduction could put a new certificate on a device linked for file sharing
    // only, and make it a synced one.
    if let Some(cert) = new_cert_der.as_deref() {
        crate::zynklink::certificate_fits(&service.db_pool, new_device_id, cert).await?;
    } else {
        return Err("An introduction must carry the new device's certificate".to_string());
    }

    // Reject introductions from devices we don't already trust
    let introducer_trusted: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM zynk_devices WHERE device_id = ? AND sync_paired = 1"
    )
    .bind(introducer_device_id)
    .fetch_one(&service.db_pool)
    .await
    .unwrap_or(0);

    if introducer_trusted == 0 {
        println!("[ZynkSync] ✗ Rejected introduction from untrusted introducer: {}", &introducer_device_id[..8.min(introducer_device_id.len())]);
        return Err("Introducer not in trusted peer list".to_string());
    }

    // A notice that waited for this device says since when (`kept_since`). If its device
    // was removed here after that, the notice is from before the removal, sent by a device
    // that had not heard of it yet, and is refused. A notice sent at a pairing carries no
    // such time and is taken as before: somebody has just paired that device by hand.
    if let Some(since) = request.get("kept_since").and_then(|v| v.as_str()) {
        let removed_at: Option<String> = sqlx::query_scalar("SELECT removed_at FROM zynk_removed_devices WHERE device_id = ?")
            .bind(new_device_id).fetch_optional(&service.db_pool).await.ok().flatten();
        if removed_at.as_deref().map_or(false, |at| notice_predates_removal(since, at)) {
            println!("[ZynkSync] ✗ Rejected introduction: that device was removed here after the notice was written");
            return Err(REMOVED_SINCE.to_string());
        }
    }

    println!("[ZynkSync] ✓ Trusted introduction of {} ({}) via {}", new_device_name, &new_device_id[..8.min(new_device_id.len())], &introducer_device_id[..8.min(introducer_device_id.len())]);

    // Skip if already paired with this device
    let already: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM zynk_devices WHERE device_id = ? AND sync_paired = 1"
    )
    .bind(new_device_id)
    .fetch_one(&service.db_pool)
    .await
    .unwrap_or(0);

    if already == 0 {
        sqlx::query(
            "INSERT INTO zynk_devices (device_id, device_name, device_ip, port, is_paired, sync_paired, tls_cert_der, last_seen_at, created_at)
             VALUES (?, ?, ?, ?, 1, 1, ?, ?, ?)
             ON CONFLICT (device_id) DO UPDATE
             SET device_name = excluded.device_name,
                 device_ip = excluded.device_ip,
                 sync_paired = 1,
                 tls_cert_der = excluded.tls_cert_der,
                 last_seen_at = excluded.last_seen_at"
        )
        .bind(new_device_id)
        .bind(new_device_name)
        .bind(&new_device_ip)
        .bind(new_device_port as i32)
        .bind(new_cert_der.as_deref())
        .bind(Utc::now())
        .bind(Utc::now())
        .execute(&service.db_pool)
        .await
        .map_err(|e| format!("Failed to save introduced device: {}", e))?;

        // Rebuild HTTP client to trust the new peer's cert
        service.rebuild_http_client().await.ok();

        // Add to in-memory peers map
        let mut map = service.transport.peers.write().await;
        if !map.contains_key(new_device_id) {
            map.insert(new_device_id.to_string(), PeerDevice {
                device_id: new_device_id.to_string(),
                device_name: new_device_name.to_string(),
                host: new_device_ip.clone(),
                port: new_device_port,
                url: format!("https://{}:{}", new_device_ip, new_device_port),
                last_seen: Utc::now(),
                paired: true,
                pairing_code: None,
                user_id: None,
                is_online: false,
                last_synced: None,
            });
        }
        println!("[ZynkSync] ✓ Mesh-paired with introduced device: {}", new_device_name);
        service.forget_removed(new_device_id).await;
    } else {
        println!("[ZynkSync] Already paired with {} — introduction ignored", new_device_name);
    }

    // Respond with our own cert so the new device can pin us
    Ok(Json(serde_json::json!({
        "device_id": service.device_id,
        "device_name": service.device_name(),
        "cert_der": BASE64.encode(&service.transport.cert_der),
    })))
}

/// Axum handler for heartbeat pings — updates last_seen_at for the sender
async fn handle_heartbeat(
    State(service): State<Arc<ZynkSyncService>>,
    axum::Extension(sender): axum::Extension<crate::tls::VerifiedDevice>,
    Json(_body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, String> {
    // The sender is the device whose certificate the connection showed; the id in the
    // body is no longer read (review, 2026-12-11).
    let device_id = sender.device_id.as_str();

    sqlx::query(
        "UPDATE zynk_devices SET last_seen_at = datetime('now') WHERE device_id = ?"
    )
    .bind(device_id)
    .execute(&service.db_pool)
    .await
    .map_err(|e| format!("Failed to update last_seen_at: {}", e))?;

    {
        let mut map = service.transport.peer_last_seen.write().await;
        map.insert(device_id.to_string(), Utc::now());
    }

    Ok(Json(serde_json::json!({ "ok": true })))
}

/// Axum handler for goodbye signal — marks sender as offline immediately
async fn handle_goodbye(
    State(service): State<Arc<ZynkSyncService>>,
    axum::Extension(sender): axum::Extension<crate::tls::VerifiedDevice>,
    Json(_body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, String> {
    let device_id = sender.device_id.as_str();

    sqlx::query(
        "UPDATE zynk_devices SET last_seen_at = '1970-01-01T00:00:00.000Z' WHERE device_id = ?"
    )
    .bind(device_id)
    .execute(&service.db_pool)
    .await
    .map_err(|e| format!("Failed to set offline: {}", e))?;

    {
        let mut map = service.transport.peer_last_seen.write().await;
        map.remove(device_id);
    }

    Ok(Json(serde_json::json!({ "ok": true })))
}

/// Axum handler: pause auto-sync on this device (called by a peer broadcasting pause)
async fn handle_pause(
    State(service): State<Arc<ZynkSyncService>>,
    headers: axum::http::HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let device_id = headers.get("x-device-id")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Missing X-Device-ID header"}))))?;
    check_sync_authorized(&service.db_pool, device_id, &headers).await?;

    service.stop_auto_sync().await;
    if let Err(e) = crate::save_sync_state(false).await {
        eprintln!("[ZynkSync] Failed to persist pause state: {}", e);
    }
    if let Ok(app_guard) = crate::APP_HANDLE.lock() {
        if let Some(app) = app_guard.as_ref() {
            let _ = app.emit("zynksync-status-changed", serde_json::json!({"status": "paused"}));
        }
    }
    println!("[ZynkSync] ✅ Paused by peer {}", device_id);
    Ok(Json(serde_json::json!({"success": true, "action": "paused"})))
}

/// Axum handler: a paired device says a reminder's ring was stopped there (todo.rs, KI-151).
async fn handle_ring_stopped(
    State(service): State<Arc<ZynkSyncService>>,
    headers: axum::http::HeaderMap,
    Json(payload): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let device_id = headers.get("x-device-id")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Missing X-Device-ID header"}))))?;
    check_sync_authorized(&service.db_pool, device_id, &headers).await?;
    let at = payload.get("at").and_then(|v| v.as_i64())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Missing at"}))))?;
    let name = payload.get("name").and_then(|v| v.as_str()).unwrap_or("");
    crate::todo::ring_stopped_elsewhere(&service.db_pool, at, name).await;
    Ok(Json(serde_json::json!({"success": true})))
}

/// Axum handler: resume auto-sync on this device (called by a peer broadcasting resume)
async fn handle_resume(
    State(service): State<Arc<ZynkSyncService>>,
    headers: axum::http::HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let device_id = headers.get("x-device-id")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Missing X-Device-ID header"}))))?;
    check_sync_authorized(&service.db_pool, device_id, &headers).await?;

    let was_running = service.is_auto_sync_enabled().await;

    {
        let mut enabled = service.auto_sync_enabled.write().await;
        *enabled = true;
    }
    if let Err(e) = crate::save_sync_state(true).await {
        eprintln!("[ZynkSync] Failed to persist resume state: {}", e);
    }
    if let Ok(app_guard) = crate::APP_HANDLE.lock() {
        if let Some(app) = app_guard.as_ref() {
            let _ = app.emit("zynksync-status-changed", serde_json::json!({"status": "running"}));
        }
    }

    // If the auto-sync loop had already exited, restart it along with peers and client
    if !was_running {
        println!("[ZynkSync] Auto-sync loop was stopped — restarting via peer resume from {}", device_id);
        let svc = Arc::clone(&service);
        tokio::spawn(async move {
            if let Err(e) = svc.load_devices().await {
                eprintln!("[ZynkSync] Resume: failed to load devices: {}", e);
            }
            if let Err(e) = svc.rebuild_http_client().await {
                eprintln!("[ZynkSync] Resume: failed to rebuild HTTP client: {}", e);
            }
            svc.start_auto_sync().await;
        });
    } else {
        // Loop is running but may have stale peers; reload devices and do an immediate sync
        let svc = Arc::clone(&service);
        let resuming_peer = device_id.to_string();
        tokio::spawn(async move {
            if let Err(e) = svc.load_devices().await {
                eprintln!("[ZynkSync] Resume: failed to reload devices: {}", e);
                return;
            }
            if let Err(e) = svc.rebuild_http_client().await {
                eprintln!("[ZynkSync] Resume: failed to rebuild HTTP client: {}", e);
            }
            // Immediate sync with the peer that just resumed
            let user_id = match service.user_id() {
                Ok(id) => id,
                Err(e) => { eprintln!("[ZynkSync] Resume: failed to get user_id: {}", e); return; }
            };
            match svc.sync_bidirectional(&resuming_peer, &user_id).await {
                Ok(r) => println!("[ZynkSync] ✓ Immediate post-resume sync with {}: sent={}, received={}",
                    resuming_peer, r.memories_sent, r.memories_received),
                Err(e) => eprintln!("[ZynkSync] ✗ Post-resume sync failed: {}", e),
            }
        });
    }

    println!("[ZynkSync] ✅ Resumed by peer {}", device_id);
    Ok(Json(serde_json::json!({"success": true, "action": "resumed"})))
}

/// Notes, with the time, that a device was removed from the network this device is in:
/// removed here by hand, removed by another device that says so, or gone by its own
/// leaving. An introduction of that device that waited somewhere since before this moment
/// is refused from now on (`handle_introduce`); a pairing by hand ends the note
/// (`forget_removed`).
async fn note_removed(pool: &sqlx::SqlitePool, device_id: &str) {
    if let Err(e) = sqlx::query(
        "INSERT INTO zynk_removed_devices (device_id) VALUES (?)
         ON CONFLICT (device_id) DO UPDATE SET removed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')")
        .bind(device_id).execute(pool).await {
        eprintln!("[ZynkSync] could not note the removal of a device: {}", e);
    }
}
/// What a device answers to an introduction that is older than its removal of that device.
pub(crate) const REMOVED_SINCE: &str = "That device was removed here after this notice was written";

/// Whether a notice written at `kept_since` is from before (or the moment of) a removal at
/// `removed_at`. Both are times as the database writes them, in UTC. A time that cannot
/// be read counts as before: the removal stands.
pub(crate) fn notice_predates_removal(kept_since: &str, removed_at: &str) -> bool {
    let read = |t: &str| chrono::DateTime::parse_from_rfc3339(t).ok();
    match (read(kept_since), read(removed_at)) {
        (Some(kept), Some(removed)) => kept <= removed,
        _ => true,
    }
}

/// A removal notice that could not be delivered waits here for the device: `peer_id` is
/// told, when it is next heard from, to remove `removed_id`. One row for the pair, however
/// often it is tried.
async fn queue_removal(pool: &sqlx::SqlitePool, peer_id: &str, peer_ip: &str, sender_id: &str, removed_id: &str) {
    let done = async {
        sqlx::query("DELETE FROM zynk_pending_removals WHERE target_peer_id = ? AND cascade_device_id = ?")
            .bind(peer_id).bind(removed_id).execute(pool).await?;
        sqlx::query("INSERT INTO zynk_pending_removals (target_peer_id, target_peer_ip, sender_device_id, cascade_device_id) VALUES (?, ?, ?, ?)")
            .bind(peer_id).bind(peer_ip).bind(sender_id).bind(removed_id).execute(pool).await
    }.await;
    if let Err(e) = done { eprintln!("[ZynkSync] could not keep a removal notice for a device that is off: {}", e); }
}

/// Axum handler for unsync push notification.
/// Called by the peer that initiated the unsync; removes them from our device list
/// and emits a UI event so the frontend refreshes without the user having to act.
async fn handle_notify_unsynced(
    State(service): State<Arc<ZynkSyncService>>,
    axum::Extension(sender): axum::Extension<crate::tls::VerifiedDevice>,
    Json(payload): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, String> {
    let removed_device_id = payload.get("removed_device_id")
        .and_then(|v| v.as_str())
        .ok_or("Missing removed_device_id")?;
    // The device that says "I removed you" is the one whose certificate this connection
    // showed (review, 2026-12-11).
    if removed_device_id != sender.device_id {
        return Err("The device named is not the device that sent this".to_string());
    }

    // A "you were removed" notice names its target since 2026-09-13; if it is not us,
    // it was meant for a stale entry that shared our address — leave our peers alone.
    if let Some(target) = payload.get("target_device_id").and_then(|v| v.as_str()) {
        if target != service.device_id {
            println!("[ZynkSync] Ignoring removal notice addressed to {} (we are {})",
                &target[..8.min(target.len())], &service.device_id[..8.min(service.device_id.len())]);
            return Ok(Json(serde_json::json!({"success": true, "ignored": true})));
        }
    }

    // cascade_device_id: a third device we're being asked to remove (mesh cascade)
    // If absent, we remove the sender (removed_device_id) as before.
    let target_id = payload.get("cascade_device_id")
        .and_then(|v| v.as_str())
        .unwrap_or(removed_device_id);

    if target_id != removed_device_id {
        println!("[ZynkSync] Cascade remove: {} asked us to remove {}",
            &removed_device_id[..8.min(removed_device_id.len())],
            &target_id[..8.min(target_id.len())]);
    } else {
        println!("[ZynkSync] Peer {} initiated unsync — removing from local list", &removed_device_id[..removed_device_id.len().min(8)]);
    }

    // A cascade may name one of this person's other synced devices and nothing else:
    // not this device itself, and not a device that is only linked for file sharing
    // (review, 2026-12-11: either could be named, and the row was then cleared).
    if target_id != removed_device_id {
        let synced: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM zynk_devices WHERE device_id = ? AND sync_paired = 1")
            .bind(target_id).fetch_one(&service.db_pool).await.unwrap_or(0);
        if target_id == service.device_id || synced == 0 {
            // A device this one never synced with can still be brought here later, by an
            // introduction that waited on a device that has not heard of the removal. The
            // removal is noted, so that such a notice is refused (`handle_introduce`).
            if target_id != service.device_id { note_removed(&service.db_pool, target_id).await; }
            println!("[ZynkSync] Ignoring a cascade removal that names this device or a device that is not synced");
            return Ok(Json(serde_json::json!({"success": true, "ignored": true})));
        }
    }

    // Best-effort — device may already be gone or never fully paired.
    // Call db_only to avoid firing a return notification (round-trip loop).
    match service.clear_sync_data_db_only(target_id).await {
        Ok(_) => println!("[ZynkSync] ✓ Removed peer device on their request"),
        Err(e) => println!("[ZynkSync] Note: clear_sync_data_db_only on notify-unsynced failed (non-fatal): {}", e),
    }
    // A device removed from the network this one stays in, or one that left it, is noted
    // as removed (see `note_removed`). Not when this device is itself the one removed:
    // then its partners go off its list below, and none of them was removed from anything.
    let this_device_removed = target_id == removed_device_id
        && payload.get("target_device_id").and_then(|v| v.as_str()) == Some(service.device_id.as_str());
    if !this_device_removed { note_removed(&service.db_pool, target_id).await; }

    // "I removed you", with this device named: the sender told every other device of the
    // network to drop this one too (`expel_device`), and they refuse it from then on. Until
    // 2026-12-19 only the sender was taken off the list here. Matt that day removed the
    // OnePlus on the desktop: the OnePlus went on listing the Pixel and the laptop as
    // connected, and asked the Pixel for a sync every half minute that the Pixel refused
    // with 401. The removed device is out of the whole network, and its list says so: every
    // sync partner goes, with no notice sent to any of them. A device that merely left
    // ("remove me", no target named) is one device gone, as before.
    let named_us = target_id == removed_device_id
        && payload.get("target_device_id").and_then(|v| v.as_str()) == Some(service.device_id.as_str());
    if named_us {
        let rest: Vec<String> = sqlx::query_scalar("SELECT device_id FROM zynk_devices WHERE sync_paired = 1")
            .fetch_all(&service.db_pool).await.unwrap_or_default();
        for id in &rest {
            if let Err(e) = service.clear_sync_data_db_only(id).await {
                println!("[ZynkSync] Note: could not take a device off the list after being removed (non-fatal): {}", e);
            }
        }
        println!("[ZynkSync] This device was removed from the network: {} other device(s) taken off its list", rest.len());
    }

    let removed_device_id = target_id.to_string();

    if let Ok(guard) = crate::APP_HANDLE.lock() {
        if let Some(app) = guard.as_ref() {
            let _ = app.emit("zynksync-device-removed", serde_json::json!({
                "device_id": removed_device_id
            }));
            // Unlink is now a unified teardown, so the ZynkLink panel must refresh too.
            let _ = app.emit("zynklink-pairing-updated", serde_json::json!({
                "unlinked": true
            }));
        }
    }

    Ok(Json(serde_json::json!({ "success": true })))
}


// The two routes that paired by a "sync code" sent in the request (verify-sync-code and
// consume-sync-code) were removed on 2026-12-10 with their three commands: no page of
// the app had called them since ZynkSync pairing took their place, and a code sent in a
// request is what pair_exchange.rs does away with.

// =============================================================================
// ZynkLink HTTP Handlers - File Sharing Between Devices
// =============================================================================



/// Check that the requesting device_id has an active entry in zynk_device_pairings.
/// Used to reject sync requests from devices that have been removed on this side.
async fn check_sync_authorized(
    pool: &sqlx::SqlitePool,
    device_id: &str,
    headers: &axum::http::HeaderMap,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    // Check zynk_devices (not zynk_device_pairings) because the pairing row is
    // created by the first sync itself — using it as the gate causes a
    // chicken-and-egg rejection of every first sync from a newly added device.
    // zynk_devices.sync_paired=1 is set during the ZynkSync pairing handshake and
    // cleared by clear_sync_data_db_only(), so it's the correct liveness indicator.
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM zynk_devices WHERE device_id = ? AND sync_paired = 1"
    )
    .bind(device_id)
    .fetch_one(pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": e.to_string()}))))?;

    if count == 0 {
        println!("[ZynkSync] Rejected sync from unpaired device {}", &device_id[..device_id.len().min(8)]);
        return Err((StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error": "Device not paired"}))));
    }

    // Pick up a rename from the sender's x-device-name header on every authorized
    // request, so renaming a device propagates to already-paired peers at their next
    // contact instead of requiring an unpair/re-pair (which wipes sync state and, if
    // the device is also ZynkLinked, its chat history).
    if let Some(name) = headers.get("x-device-name").and_then(|v| v.to_str().ok()) {
        let name = name.trim();
        if !name.is_empty() {
            let _ = sqlx::query(
                "UPDATE zynk_devices SET device_name = ? WHERE device_id = ? AND device_name != ?"
            )
            .bind(name)
            .bind(device_id)
            .bind(name)
            .execute(pool)
            .await;
        }
    }
    Ok(())
}






/// A peer's outbox batch (sync_outbox.rs). Applied in one transaction under
/// sync_suppress; the receipt's `through` is what the sender records as its cursor.
async fn handle_receive_outbox(
    State(service): State<Arc<ZynkSyncService>>,
    headers: axum::http::HeaderMap,
    Json(batch): Json<crate::sync_outbox::OutboxBatch>,
) -> Result<Json<crate::sync_outbox::OutboxReceipt>, (StatusCode, Json<serde_json::Value>)> {
    let device_id = headers.get("x-device-id")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Missing X-Device-ID header"}))))?;
    check_sync_authorized(&service.db_pool, device_id, &headers).await?;

    let local_user_id = service.user_id().unwrap_or_default();
    let (applied, known_before) = crate::sync_outbox::apply_outbox_batch_from(&service.db_pool, &local_user_id, Some(device_id), &batch).await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": e}))))?;
    if applied > 0 {
        if let Ok(guard) = crate::APP_HANDLE.lock() {
            if let Some(app) = guard.as_ref() {
                let _ = app.emit("zynksync-memories-updated", serde_json::json!({ "count": applied }));
            }
        }
    }
    Ok(Json(crate::sync_outbox::OutboxReceipt { through: batch.through, applied, known_before }))
}

/// A peer asking for what we hold for it. Since beta3 the batch goes back in the reply
/// (`batch_in_reply`): the caller applies it and acknowledges it on its next request, so a
/// device that can call out but cannot be called (a PC behind a VPN tunnel and its firewall,
/// Mike 2026-12-04) is a full participant. A caller on an older build sends no flag and is
/// drained to by connecting back to its recorded address, as before.
async fn handle_pull_outbox(
    State(service): State<Arc<ZynkSyncService>>,
    headers: axum::http::HeaderMap,
    body: Option<Json<crate::sync_outbox::PullRequest>>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let device_id = headers.get("x-device-id")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Missing X-Device-ID header"}))))?
        .to_string();
    check_sync_authorized(&service.db_pool, &device_id, &headers).await?;
    let internal = |e: String| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": e})));

    // A peer that holds less than our cursor for it says (a restored install) starts over.
    let request = body.map(|Json(b)| b).unwrap_or_default();
    crate::sync_outbox::reset_cursor_if_ahead(&service.db_pool, &device_id, request.known_through).await.map_err(internal)?;

    let user_id = service.user_id().unwrap_or_default();
    if !request.batch_in_reply && request.ack.is_none() {
        let outcome = service.drain_outbox_to(&device_id, &user_id).await.map_err(internal)?;
        return Ok(Json(serde_json::json!({
            "batches": outcome.batches,
            "entries_sent": outcome.entries_sent,
            "applied": outcome.applied_by_peer,
            "more": outcome.more
        })));
    }

    let peer_name = service.transport.peers.read().await.get(&device_id).map(|p| p.device_name.clone())
        .unwrap_or_else(|| device_id.chars().take(8).collect());
    let mut more = false;
    if let Some(ack) = request.ack {
        let receipt = crate::sync_outbox::OutboxReceipt { through: ack.handout.through, applied: ack.applied, known_before: ack.known_before };
        more = service.acknowledge_batch(&device_id, &peer_name, &ack.handout, &receipt).await.map_err(internal)?;
        crate::sync_outbox::prune_outbox(&service.db_pool, &service.paired_peer_ids().await).await.map_err(internal)?;
    }
    if !request.batch_in_reply {
        return Ok(Json(serde_json::to_value(crate::sync_outbox::PullReply { batch: None, handout: None, more }).unwrap_or_default()));
    }
    let mut reply = crate::sync_outbox::PullReply { batch: None, handout: None, more };
    if let Some(prepared) = service.prepare_batch_for(&device_id, &peer_name, &user_id).await.map_err(internal)? {
        if prepared.batch.is_empty() {
            // Everything collapsed away: acknowledge on the spot, as a push does, so the cursor moves.
            let through = prepared.handout.through;
            let receipt = crate::sync_outbox::OutboxReceipt { through, applied: 0, known_before: Some(through) };
            reply.more = service.acknowledge_batch(&device_id, &peer_name, &prepared.handout, &receipt).await.map_err(internal)?;
        } else {
            reply.more = prepared.handout.full.as_ref().map_or(false, |f| f.next < f.total);
            reply.batch = Some(prepared.batch);
            reply.handout = Some(prepared.handout);
        }
    }
    Ok(Json(serde_json::to_value(reply).unwrap_or_default()))
}


// =============================================================================
// Ollama endpoints
// =============================================================================


// Proxy — forwards /api/ollama/* to localhost:11434 for LAN inference

async fn handle_ollama_proxy(
    State(_service): State<Arc<ZynkSyncService>>,
    request: Request,
) -> Response {
    // Check that local Ollama is configured
    if std::env::var("CUSTOM_API_URL").is_err() {
        return (StatusCode::SERVICE_UNAVAILABLE,
            "Ollama not configured on this device").into_response();
    }
    // The desktop decides which Ollama model paired devices use. Remote devices never
    // pick a model: whatever they send is replaced below with this machine's selection,
    // so changing it here propagates to every phone on the next request.
    let desktop_model = std::env::var("CUSTOM_MODEL").unwrap_or_default();
    if desktop_model.trim().is_empty() {
        return (StatusCode::SERVICE_UNAVAILABLE,
            "No Ollama model selected on the desktop — pick one in Settings → API Keys → Custom / Ollama").into_response();
    }

    // Strip /api/ollama prefix to get the target path
    let uri = request.uri().clone();
    let path = uri.path().trim_start_matches("/api/ollama");
    let query = uri.query().map(|q| format!("?{}", q)).unwrap_or_default();

    // Block Ollama admin operations — paired devices may only use inference and model discovery.
    // Administrative endpoints (pull, push, create, copy, delete) could exhaust disk or cause
    // unintended changes to the host's model library.
    const BLOCKED: &[&str] = &[
        "/api/pull", "/api/push", "/api/create", "/api/copy", "/api/delete",
    ];
    if BLOCKED.iter().any(|b| path == *b || path.starts_with(&format!("{}/", b))) {
        return (
            StatusCode::FORBIDDEN,
            "Administrative Ollama operations are not available via remote proxy",
        ).into_response();
    }

    let target_url = format!("http://localhost:11434{}{}", path, query);

    // Who is asking: the verified peer's name (the log used to print our own id).
    let caller = request.extensions().get::<VerifiedDevice>()
        .map(|v| v.device_name.clone())
        .unwrap_or_else(|| "unverified device".to_string());

    // Read request body
    let method_str = request.method().as_str().to_string();
    let req_content_type = request.headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/json")
        .to_string();
    let body_bytes = match axum::body::to_bytes(request.into_body(), 10 * 1024 * 1024).await {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("Failed to read body: {}", e)).into_response(),
    };

    // Replace the caller's model with the desktop's selection (chat/completions,
    // generate, embeddings — anything that carries a "model" field).
    let body_bytes = match serde_json::from_slice::<serde_json::Value>(&body_bytes) {
        Ok(mut json) if json.get("model").is_some() => {
            let requested = json["model"].as_str().unwrap_or("").to_string();
            if requested != desktop_model {
                println!("[OllamaProxy] {} asked for '{}'; using desktop selection '{}'",
                    caller, requested, desktop_model);
            }
            json["model"] = serde_json::Value::String(desktop_model.clone());
            axum::body::Bytes::from(json.to_string())
        }
        _ => body_bytes,
    };

    // Forward to local Ollama
    let client = reqwest::Client::new();
    let method = match reqwest::Method::from_bytes(method_str.as_bytes()) {
        Ok(m) => m,
        Err(_) => return (StatusCode::BAD_REQUEST, "Invalid HTTP method").into_response(),
    };

    let mut builder = client.request(method, &target_url)
        .header("content-type", &req_content_type);
    if !body_bytes.is_empty() {
        builder = builder.body(body_bytes.to_vec());
    }

    let ollama_response = match builder.send().await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[OllamaProxy] Failed to reach Ollama: {}", e);
            return (StatusCode::BAD_GATEWAY,
                format!("Can't reach Ollama — is it running? ({})", e)).into_response();
        }
    };

    let status = StatusCode::from_u16(ollama_response.status().as_u16())
        .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let content_type = ollama_response.headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/json")
        .to_string();

    // Stream response body back to caller
    let stream = ollama_response.bytes_stream();
    Response::builder()
        .status(status)
        .header("content-type", content_type)
        .header("access-control-allow-origin", "*")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
