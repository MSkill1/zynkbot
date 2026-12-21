// ZChat - Device-to-Device Messaging
// Enables direct chat between synced devices without cloud storage

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
#[allow(dead_code)]
pub struct ZChatMessage {
    pub id: Uuid,
    pub from_device_id: Uuid,
    pub to_device_id: Uuid,
    pub message_text: String,
    pub sent_at: DateTime<Utc>,
    pub delivered_at: Option<DateTime<Utc>>,
    pub read_at: Option<DateTime<Utc>>,
    pub user_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct ZChatMessageResponse {
    pub id: String,
    pub from_device_id: String,
    pub to_device_id: String,
    pub message_text: String,
    pub sent_at: String,
    pub delivered_at: Option<String>,
    pub read_at: Option<String>,
    pub is_mine: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct SendMessageRequest {
    pub to_device_id: String,
    pub message_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct SendMessageResponse {
    pub success: bool,
    pub message_id: String,
    pub sent_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct GetMessagesResponse {
    pub messages: Vec<ZChatMessageResponse>,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct DeliverMessagesRequest {
    pub messages: Vec<DeliverMessageData>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct DeliverMessageData {
    pub id: String,
    pub from_device_id: String,
    pub to_device_id: String,
    pub message_text: String,
    pub sent_at: String,
    pub user_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct DeliverMessagesResponse {
    pub success: bool,
    pub received_count: usize,
}

/// Send a chat message to a paired device
#[allow(dead_code)]
pub async fn send_message(
    pool: &SqlitePool,
    from_device_id: Uuid,
    to_device_id: Uuid,
    message_text: String,
    user_id: Uuid,
) -> Result<SendMessageResponse, String> {
    if message_text.trim().is_empty() {
        return Err("message_text cannot be empty".to_string());
    }

    // Generate ID here — SQLite has no gen_random_uuid() default
    let id = Uuid::new_v4();

    // Insert message into database
    let result = sqlx::query_as::<_, (Uuid, DateTime<Utc>)>(
        r#"
        INSERT INTO zchat_messages
        (id, from_device_id, to_device_id, message_text, user_id)
        VALUES (?, ?, ?, ?, ?)
        RETURNING id, sent_at
        "#,
    )
    .bind(id)
    .bind(from_device_id)
    .bind(to_device_id)
    .bind(message_text)
    .bind(user_id)
    .fetch_one(pool)
    .await
    .map_err(|e| format!("Failed to send message: {}", e))?;

    println!(
        "[ZChat] Message sent from {}... to {}...",
        &from_device_id.to_string()[..12],
        &to_device_id.to_string()[..12]
    );

    Ok(SendMessageResponse {
        success: true,
        message_id: result.0.to_string(),
        sent_at: result.1.to_rfc3339(),
    })
}

/// Get chat messages with a specific device.
/// Ordered by the moment (`julianday`), not by the stored text of the time: a message this
/// device sent is stored as `2026-12-21 14:05:00`, one it received as
/// `2026-12-21T14:03:00+00:00`, and as text a space sorts before a `T`, so on one day every
/// sent message stood before every received one (KI-247).
#[allow(dead_code)]
pub async fn get_messages(
    pool: &SqlitePool,
    current_device_id: Uuid,
    device_id: Uuid,
    since: Option<String>,
) -> Result<GetMessagesResponse, String> {
    let messages = if let Some(since_str) = since {
        // Parse timestamp
        let since_ts = DateTime::parse_from_rfc3339(&since_str)
            .map_err(|e| format!("Invalid timestamp format: {}", e))?
            .with_timezone(&Utc);

        // Get messages since timestamp
        sqlx::query_as::<_, ZChatMessage>(
            r#"
            SELECT id, from_device_id, to_device_id, message_text,
                   sent_at, delivered_at, read_at, user_id
            FROM zchat_messages
            WHERE ((from_device_id = ? AND to_device_id = ?)
                OR (from_device_id = ? AND to_device_id = ?))
              AND julianday(sent_at) > julianday(?)
              AND id IS NOT NULL
            ORDER BY julianday(sent_at) ASC
            LIMIT 100
            "#,
        )
        .bind(current_device_id)
        .bind(device_id)
        .bind(device_id)
        .bind(current_device_id)
        .bind(since_ts)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to fetch messages: {}", e))?
    } else {
        // Get last 100 messages
        let mut msgs = sqlx::query_as::<_, ZChatMessage>(
            r#"
            SELECT id, from_device_id, to_device_id, message_text,
                   sent_at, delivered_at, read_at, user_id
            FROM zchat_messages
            WHERE ((from_device_id = ? AND to_device_id = ?)
               OR (from_device_id = ? AND to_device_id = ?))
              AND id IS NOT NULL
            ORDER BY julianday(sent_at) DESC
            LIMIT 100
            "#,
        )
        .bind(current_device_id)
        .bind(device_id)
        .bind(device_id)
        .bind(current_device_id)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to fetch messages: {}", e))?;

        // Reverse for chronological order (oldest first)
        msgs.reverse();
        msgs
    };

    // Convert to response format with is_mine flag
    let result_messages: Vec<ZChatMessageResponse> = messages
        .into_iter()
        .map(|msg| ZChatMessageResponse {
            id: msg.id.to_string(),
            from_device_id: msg.from_device_id.to_string(),
            to_device_id: msg.to_device_id.to_string(),
            message_text: msg.message_text,
            sent_at: msg.sent_at.to_rfc3339(),
            delivered_at: msg.delivered_at.map(|dt| dt.to_rfc3339()),
            read_at: msg.read_at.map(|dt| dt.to_rfc3339()),
            is_mine: msg.from_device_id == current_device_id,
        })
        .collect();

    let count = result_messages.len();

    Ok(GetMessagesResponse {
        messages: result_messages,
        count,
    })
}

/// Receive chat messages from remote device (called during sync)
#[allow(dead_code)]
pub async fn deliver_messages(
    pool: &SqlitePool,
    messages: Vec<DeliverMessageData>,
) -> Result<DeliverMessagesResponse, String> {
    if messages.is_empty() {
        return Ok(DeliverMessagesResponse {
            success: true,
            received_count: 0,
        });
    }

    let mut received_count = 0;

    for msg in messages {
        // Parse UUIDs
        let id = Uuid::parse_str(&msg.id).map_err(|e| format!("Invalid message id: {}", e))?;
        let from_device_id = Uuid::parse_str(&msg.from_device_id)
            .map_err(|e| format!("Invalid from_device_id: {}", e))?;
        let to_device_id = Uuid::parse_str(&msg.to_device_id)
            .map_err(|e| format!("Invalid to_device_id: {}", e))?;
        let user_id =
            Uuid::parse_str(&msg.user_id).map_err(|e| format!("Invalid user_id: {}", e))?;

        // Parse timestamp
        let sent_at = DateTime::parse_from_rfc3339(&msg.sent_at)
            .map_err(|e| format!("Invalid timestamp: {}", e))?
            .with_timezone(&Utc);

        // Insert message (skip if duplicate)
        let result = sqlx::query(
            r#"
            INSERT INTO zchat_messages
            (id, from_device_id, to_device_id, message_text, sent_at, user_id)
            VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(id)
        .bind(from_device_id)
        .bind(to_device_id)
        .bind(&msg.message_text)
        .bind(sent_at)
        .bind(user_id)
        .execute(pool)
        .await;

        match result {
            Ok(query_result) => {
                if query_result.rows_affected() > 0 {
                    received_count += 1;
                }
            }
            Err(e) => {
                println!("[ZChat] Failed to insert message {}: {}", msg.id, e);
                continue;
            }
        }
    }

    println!("[ZChat] Received {} new message(s)", received_count);

    Ok(DeliverMessagesResponse {
        success: true,
        received_count,
    })
}

/// Mark messages as delivered
#[allow(dead_code)]
pub async fn mark_delivered(
    pool: &SqlitePool,
    message_ids: Vec<Uuid>,
) -> Result<usize, String> {
    let delivered_at = Utc::now();

    let result = if message_ids.is_empty() {
        return Ok(0);
    } else {
        let in_clause = message_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!(
            "UPDATE zchat_messages SET delivered_at = ? WHERE id IN ({}) AND delivered_at IS NULL",
            in_clause
        );
        let mut q = sqlx::query(&sql).bind(delivered_at);
        // IDs are stored as Uuid (binary BLOB) — see the INSERT in send_message
        // at line 95-113. Binding as id.to_string() (hex) would never match.
        for id in &message_ids { q = q.bind(*id); }
        q.execute(pool).await.map_err(|e| format!("Failed to mark messages as delivered: {}", e))?
    };

    Ok(result.rows_affected() as usize)
}

/// Mark messages as read
#[allow(dead_code)]
pub async fn mark_read(
    pool: &SqlitePool,
    message_ids: Vec<Uuid>,
) -> Result<usize, String> {
    let read_at = Utc::now();

    let result = if message_ids.is_empty() {
        return Ok(0);
    } else {
        let in_clause = message_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!(
            "UPDATE zchat_messages SET read_at = ? WHERE id IN ({}) AND read_at IS NULL",
            in_clause
        );
        let mut q = sqlx::query(&sql).bind(read_at);
        // IDs stored as Uuid (binary BLOB) — id.to_string() would never match.
        for id in &message_ids { q = q.bind(*id); }
        q.execute(pool).await.map_err(|e| format!("Failed to mark messages as read: {}", e))?
    };

    Ok(result.rows_affected() as usize)
}

/// Get count of unread messages from a specific device
#[allow(dead_code)]
pub async fn get_unread_count(
    pool: &SqlitePool,
    current_device_id: Uuid,
    from_device_id: Uuid,
) -> Result<i64, String> {
    let count = sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*)
        FROM zchat_messages
        WHERE to_device_id = ? AND from_device_id = ? AND read_at IS NULL
        "#,
    )
    .bind(current_device_id)
    .bind(from_device_id)
    .fetch_one(pool)
    .await
    .map_err(|e| format!("Failed to get unread count: {}", e))?;

    Ok(count)
}

/// Get undelivered messages to a specific device (for sync)
#[allow(dead_code)]
pub async fn get_undelivered_messages(
    pool: &SqlitePool,
    from_device_id: Uuid,
    to_device_id: Uuid,
) -> Result<Vec<DeliverMessageData>, String> {
    let messages = sqlx::query_as::<_, ZChatMessage>(
        r#"
        SELECT id, from_device_id, to_device_id, message_text,
               sent_at, delivered_at, read_at, user_id
        FROM zchat_messages
        WHERE from_device_id = ? AND to_device_id = ?
          AND delivered_at IS NULL
          AND id IS NOT NULL
        ORDER BY julianday(sent_at) ASC
        LIMIT 100
        "#,
    )
    .bind(from_device_id)
    .bind(to_device_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to fetch undelivered messages: {}", e))?;

    let result: Vec<DeliverMessageData> = messages
        .into_iter()
        .map(|msg| DeliverMessageData {
            id: msg.id.to_string(),
            from_device_id: msg.from_device_id.to_string(),
            to_device_id: msg.to_device_id.to_string(),
            message_text: msg.message_text,
            sent_at: msg.sent_at.to_rfc3339(),
            user_id: msg.user_id.to_string(),
        })
        .collect();

    Ok(result)
}

// ============================================================================
// HTTP route and delivery — served by the transport (crate::transport), 2026-09-17.
// ZChat owns its messages; the transport provides the server, the pinned client
// and the device registry. Delivery goes to any device in the registry, which is
// what lets a user message their own devices as well as a linked user's.
// ============================================================================

use axum::{extract::State, routing::post, Json, Router};
use std::sync::Arc;
use std::time::Duration;
use crate::transport::Transport;

/// ZChat's route bundle: message delivery, verified peers only.
pub fn routes(transport: Arc<Transport>) -> Router {
    Router::new()
        .route("/api/zchat/deliver", post(handle_zchat_deliver))
        .layer(axum::middleware::from_fn_with_state(
            Arc::clone(&transport),
            crate::transport::require_verified_device,
        ))
        .with_state(transport)
}

/// Axum handler for receiving chat messages from a peer device
async fn handle_zchat_deliver(
    State(transport): State<Arc<Transport>>,
    axum::Extension(sender): axum::Extension<crate::tls::VerifiedDevice>,
    Json(messages): Json<Vec<DeliverMessageData>>,
) -> Result<Json<serde_json::Value>, String> {
    println!("[ZChat] Received {} messages from peer", messages.len());
    // A device delivers its own messages, to this device (as the file-sharing route has
    // required since 2026-12-10; this one did not ask, review of 2026-12-11).
    let me = transport.device_id();
    if messages.iter().any(|m| m.from_device_id != sender.device_id || m.to_device_id != me) {
        return Err("A message must be from the device that sends it and for this device".to_string());
    }

    // Call zchat deliver_messages function
    let result = deliver_messages(&transport.db_pool, messages).await?;

    Ok(Json(serde_json::json!({
        "success": true,
        "delivered": result.received_count
    })))
}

/// Deliver undelivered ZChat messages to a specific peer device
pub async fn deliver_to_peer(transport: &Transport, to_device_id: &str) -> Result<usize, String> {
    // Query database for peer device IP address (similar to how ZynkLink does it)
    // Note: device_id column is TEXT, so bind as string
    let peer_info = sqlx::query_as::<_, (Option<String>,)>(
        "SELECT device_ip FROM zynk_devices WHERE device_id = ?"
    )
    .bind(to_device_id)
    .fetch_optional(&transport.db_pool)
    .await
    .map_err(|e| format!("Failed to query peer device: {}", e))?
    .ok_or_else(|| format!("Peer device {} not found in database", to_device_id))?;

    // Get current device ID and parse for zchat functions
    let from_device_id = uuid::Uuid::parse_str(&transport.device_id())
        .map_err(|e| format!("Invalid device ID: {}", e))?;
    let to_device_uuid = uuid::Uuid::parse_str(to_device_id)
        .map_err(|e| format!("Invalid device ID: {}", e))?;

    let device_ip = peer_info.0
        .ok_or_else(|| format!("No IP address found for device {}", to_device_id))?;

    // Get undelivered messages
    let messages = get_undelivered_messages(&transport.db_pool, from_device_id, to_device_uuid).await?;

    if messages.is_empty() {
        return Ok(0);
    }

    println!("[ZChat] Delivering {} messages to {}...", messages.len(), &to_device_id[..8]);

    // Extract message IDs for marking as delivered
    let message_ids: Vec<uuid::Uuid> = messages.iter()
        .filter_map(|m| uuid::Uuid::parse_str(&m.id).ok())
        .collect();

    // Send messages to peer
    let endpoint = format!("https://{}:{}/api/zchat/deliver", device_ip, transport.peer_port_by_ip(&device_ip).await);
    let client = transport.http_client.read().await.clone();
    let response = client
        .post(&endpoint)
        .json(&messages)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("Failed to deliver messages: {}", e))?;

    if !response.status().is_success() {
        let status = response.status();
        let error_text = response.text().await.unwrap_or_default();
        return Err(format!("Message delivery failed with status {}: {}", status, error_text));
    }

    // Mark messages as delivered
    if !message_ids.is_empty() {
        mark_delivered(&transport.db_pool, message_ids).await?;
    }

    println!("[ZChat] ✓ Delivered {} messages to {}...", messages.len(), &to_device_id[..8]);

    Ok(messages.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A database of its own for one test, in a folder that is removed when the test ends.
    /// Every text is made up.
    struct Db { dir: std::path::PathBuf, pool: SqlitePool }

    impl Db {
        async fn new() -> Db {
            let dir = std::env::temp_dir().join(format!("zynkbot-zchat-{}", Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            let pool = SqlitePool::connect(&format!("sqlite://{}?mode=rwc", dir.join("zynkbot.db").display()))
                .await.expect("open the test database");
            sqlx::migrate!("./migrations").run(&pool).await.expect("migrate the test database");
            Db { dir, pool }
        }

        async fn count(&self, sql: &str) -> i64 {
            sqlx::query_scalar::<_, i64>(sql).fetch_one(&self.pool).await.unwrap()
        }

        /// This device sends a message, and the row is dated as if that had been
        /// `minutes_ago`, in the form the database itself gives a new message.
        async fn sent(&self, from: Uuid, to: Uuid, owner: Uuid, text: &str, minutes_ago: i64) -> Uuid {
            let done = send_message(&self.pool, from, to, text.to_string(), owner).await.unwrap();
            let id = Uuid::parse_str(&done.message_id).unwrap();
            sqlx::query("UPDATE zchat_messages SET sent_at = datetime('now', ?) WHERE id = ?")
                .bind(format!("-{} minutes", minutes_ago)).bind(id).execute(&self.pool).await.unwrap();
            id
        }

        /// The other device delivers a message it wrote `minutes_ago`.
        async fn received(&self, from: Uuid, to: Uuid, owner: Uuid, text: &str, minutes_ago: i64) -> Uuid {
            let m = from_another_device(from, to, owner, text, Utc::now() - chrono::Duration::minutes(minutes_ago));
            let id = Uuid::parse_str(&m.id).unwrap();
            assert_eq!(deliver_messages(&self.pool, vec![m]).await.unwrap().received_count, 1);
            id
        }
    }

    impl Drop for Db {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); }
    }

    fn from_another_device(from: Uuid, to: Uuid, owner: Uuid, text: &str, sent: DateTime<Utc>) -> DeliverMessageData {
        DeliverMessageData {
            id: Uuid::new_v4().to_string(),
            from_device_id: from.to_string(),
            to_device_id: to.to_string(),
            message_text: text.to_string(),
            sent_at: sent.to_rfc3339(),
            user_id: owner.to_string(),
        }
    }

    fn texts(r: &GetMessagesResponse) -> Vec<&str> {
        r.messages.iter().map(|m| m.message_text.as_str()).collect()
    }

    /// A computer, a phone, a tablet, and the one person they belong to.
    fn devices() -> (Uuid, Uuid, Uuid, Uuid) {
        (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4())
    }

    #[tokio::test]
    async fn a_message_is_stored_and_shown_in_its_own_conversation() {
        let db = Db::new().await;
        let (desk, phone, tablet, owner) = devices();

        let done = send_message(&db.pool, desk, phone, "The fence posts are in the shed".into(), owner).await.unwrap();
        assert!(done.success);
        let id = Uuid::parse_str(&done.message_id).expect("the message's id");
        DateTime::parse_from_rfc3339(&done.sent_at).expect("the time it was sent");
        send_message(&db.pool, desk, tablet, "Bring the level".into(), owner).await.unwrap();

        let with_phone = get_messages(&db.pool, desk, phone, None).await.unwrap();
        assert_eq!(with_phone.count, 1);
        assert_eq!(texts(&with_phone), ["The fence posts are in the shed"]);
        let m = &with_phone.messages[0];
        assert_eq!(m.id, id.to_string());
        assert_eq!(m.from_device_id, desk.to_string());
        assert_eq!(m.to_device_id, phone.to_string());
        assert!(m.is_mine, "a message this device sent is its own");
        assert_eq!((m.delivered_at.as_deref(), m.read_at.as_deref()), (None, None));

        // Asked from the other end, the same message is not that device's own.
        let other_end = get_messages(&db.pool, phone, desk, None).await.unwrap();
        assert_eq!(texts(&other_end), ["The fence posts are in the shed"]);
        assert!(!other_end.messages[0].is_mine);

        // The conversation with the tablet holds only its own message, and two devices
        // that never wrote to each other have none.
        assert_eq!(texts(&get_messages(&db.pool, desk, tablet, None).await.unwrap()), ["Bring the level"]);
        assert_eq!(get_messages(&db.pool, phone, tablet, None).await.unwrap().count, 0);
    }

    #[tokio::test]
    async fn a_message_of_only_spaces_is_refused() {
        let db = Db::new().await;
        let (desk, phone, _, owner) = devices();
        let refused = send_message(&db.pool, desk, phone, "  \n ".into(), owner).await.unwrap_err();
        assert_eq!(refused, "message_text cannot be empty");
        assert_eq!(db.count("SELECT COUNT(*) FROM zchat_messages").await, 0);
    }

    #[tokio::test]
    async fn what_another_device_delivers_is_stored_once() {
        let db = Db::new().await;
        let (desk, phone, _, owner) = devices();
        let written = Utc::now() - chrono::Duration::minutes(5);
        let first = from_another_device(phone, desk, owner, "On my way", written);
        let second = from_another_device(phone, desk, owner, "Ten minutes", written + chrono::Duration::minutes(1));

        let got = deliver_messages(&db.pool, vec![first.clone(), second.clone()]).await.unwrap();
        assert_eq!((got.success, got.received_count), (true, 2));

        // The other device sends again what it has no confirmation for, with one new
        // message: only the new one is stored.
        let third = from_another_device(phone, desk, owner, "Here", written + chrono::Duration::minutes(2));
        let again = deliver_messages(&db.pool, vec![first.clone(), second, third]).await.unwrap();
        assert_eq!(again.received_count, 1);
        assert_eq!(db.count("SELECT COUNT(*) FROM zchat_messages").await, 3);
        assert_eq!(deliver_messages(&db.pool, vec![]).await.unwrap().received_count, 0);

        // Each keeps the id and the time its sender gave it, and is not this device's own.
        let shown = get_messages(&db.pool, desk, phone, None).await.unwrap();
        assert_eq!(texts(&shown), ["On my way", "Ten minutes", "Here"]);
        assert_eq!(shown.messages[0].id, first.id);
        let kept = DateTime::parse_from_rfc3339(&shown.messages[0].sent_at).unwrap().with_timezone(&Utc);
        assert_eq!(kept.timestamp(), written.timestamp());
        assert!(shown.messages.iter().all(|m| !m.is_mine));

        // A message with no text is left out; one whose id or time cannot be read is an error.
        let empty = from_another_device(phone, desk, owner, "", written);
        assert_eq!(deliver_messages(&db.pool, vec![empty]).await.unwrap().received_count, 0);
        let mut no_id = from_another_device(phone, desk, owner, "Hello", written);
        no_id.id = "seven".into();
        assert!(deliver_messages(&db.pool, vec![no_id]).await.unwrap_err().contains("Invalid message id"));
        let mut no_time = from_another_device(phone, desk, owner, "Hello", written);
        no_time.sent_at = "this morning".into();
        assert!(deliver_messages(&db.pool, vec![no_time]).await.unwrap_err().contains("Invalid timestamp"));
        assert_eq!(db.count("SELECT COUNT(*) FROM zchat_messages").await, 3);
    }

    #[tokio::test]
    async fn a_conversation_is_listed_in_the_order_it_was_written() {
        // What this device sent and what the other one sent, minutes apart on one day.
        let db = Db::new().await;
        let (desk, phone, _, owner) = devices();
        db.received(phone, desk, owner, "Are the posts in?", 9).await;
        db.sent(desk, phone, owner, "In the shed", 7).await;
        db.received(phone, desk, owner, "And the gravel?", 5).await;
        db.sent(desk, phone, owner, "Friday", 3).await;

        let shown = get_messages(&db.pool, desk, phone, None).await.unwrap();
        assert_eq!(texts(&shown), ["Are the posts in?", "In the shed", "And the gravel?", "Friday"]);
        assert_eq!(shown.messages.iter().map(|m| m.is_mine).collect::<Vec<_>>(), [false, true, false, true]);
    }

    #[tokio::test]
    async fn a_message_is_unread_until_it_is_marked_and_is_marked_once() {
        let db = Db::new().await;
        let (desk, phone, tablet, owner) = devices();
        let first = db.received(phone, desk, owner, "On my way", 6).await;
        let second = db.received(phone, desk, owner, "Ten minutes", 5).await;
        db.received(tablet, desk, owner, "Battery is low", 4).await;
        db.sent(desk, phone, owner, "See you then", 3).await;

        assert_eq!(get_unread_count(&db.pool, desk, phone).await.unwrap(), 2);
        assert_eq!(get_unread_count(&db.pool, desk, tablet).await.unwrap(), 1);

        assert_eq!(mark_read(&db.pool, vec![first]).await.unwrap(), 1);
        assert_eq!(get_unread_count(&db.pool, desk, phone).await.unwrap(), 1);
        // Marked again together with the second: only the second is new.
        assert_eq!(mark_read(&db.pool, vec![first, second]).await.unwrap(), 1);
        assert_eq!(mark_read(&db.pool, vec![first, second]).await.unwrap(), 0);
        assert_eq!(mark_read(&db.pool, vec![]).await.unwrap(), 0);
        assert_eq!(mark_read(&db.pool, vec![Uuid::new_v4()]).await.unwrap(), 0, "an id that is not stored");

        assert_eq!(get_unread_count(&db.pool, desk, phone).await.unwrap(), 0);
        assert_eq!(get_unread_count(&db.pool, desk, tablet).await.unwrap(), 1, "another device's messages were marked");
        let shown = get_messages(&db.pool, desk, phone, None).await.unwrap();
        for m in shown.messages.iter().filter(|m| !m.is_mine) {
            DateTime::parse_from_rfc3339(m.read_at.as_deref().expect("a read message has its time")).unwrap();
        }
    }

    #[tokio::test]
    async fn what_the_other_device_has_not_confirmed_waits_oldest_first() {
        let db = Db::new().await;
        let (desk, phone, tablet, owner) = devices();
        let first = db.sent(desk, phone, owner, "The gate code changed", 8).await;
        db.sent(desk, phone, owner, "Ask Alex for it", 6).await;
        db.sent(desk, tablet, owner, "Charge the tablet", 5).await;
        db.received(phone, desk, owner, "Will do", 4).await;

        let waiting = get_undelivered_messages(&db.pool, desk, phone).await.unwrap();
        assert_eq!(waiting.iter().map(|m| m.message_text.as_str()).collect::<Vec<_>>(), ["The gate code changed", "Ask Alex for it"]);
        let m = &waiting[0];
        assert_eq!(m.id, first.to_string());
        assert_eq!((m.from_device_id.as_str(), m.to_device_id.as_str()), (desk.to_string().as_str(), phone.to_string().as_str()));
        assert_eq!(m.user_id, owner.to_string());
        DateTime::parse_from_rfc3339(&m.sent_at).expect("a time the other device can read");

        // The other device confirms the first: it is marked once and waits no longer.
        assert_eq!(mark_delivered(&db.pool, vec![first]).await.unwrap(), 1);
        assert_eq!(mark_delivered(&db.pool, vec![first]).await.unwrap(), 0);
        assert_eq!(mark_delivered(&db.pool, vec![]).await.unwrap(), 0);
        let waiting = get_undelivered_messages(&db.pool, desk, phone).await.unwrap();
        assert_eq!(waiting.iter().map(|m| m.message_text.as_str()).collect::<Vec<_>>(), ["Ask Alex for it"]);
        assert_eq!(get_undelivered_messages(&db.pool, desk, tablet).await.unwrap().len(), 1);

        let shown = get_messages(&db.pool, desk, phone, None).await.unwrap();
        assert!(shown.messages[0].delivered_at.is_some());
        assert!(shown.messages[1].delivered_at.is_none());
    }

    #[tokio::test]
    async fn a_time_that_cannot_be_read_is_an_error() {
        let db = Db::new().await;
        let (desk, phone, _, _) = devices();
        let refused = get_messages(&db.pool, desk, phone, Some("this morning".into())).await.unwrap_err();
        assert!(refused.contains("Invalid timestamp format"), "{}", refused);
    }
}
