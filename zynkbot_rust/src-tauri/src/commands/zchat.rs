use crate::zchat;
use crate::zynklink;
use crate::user_identity;

async fn get_pool() -> Result<sqlx::SqlitePool, String> {
    sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Database connection failed: {}", e))
}

#[tauri::command]
pub async fn zchat_send_message(
    to_device_id: String,
    message_text: String,
) -> Result<zchat::SendMessageResponse, String> {
    let pool = get_pool().await?;

    let device_id_str = user_identity::get_device_id()?;
    let user_id_str = user_identity::get_user_id()?;

    let device_id = uuid::Uuid::parse_str(&device_id_str)
        .map_err(|e| format!("Invalid device ID: {}", e))?;
    let user_id = uuid::Uuid::parse_str(&user_id_str)
        .map_err(|e| format!("Invalid user ID: {}", e))?;
    let to_device_uuid = uuid::Uuid::parse_str(&to_device_id)
        .map_err(|e| format!("Invalid device ID: {}", e))?;

    let response = zchat::send_message(&pool, device_id, to_device_uuid, message_text, user_id).await?;

    let user_id_clone = user_id_str.clone();
    let device_id_clone = device_id_str.clone();
    let to_device_clone = to_device_id.clone();
    tokio::spawn(async move {
        // Chat goes to any paired device (2026-09-17). A device paired for sync — one
        // of the user's own — is reached over the transport's verified route; a device
        // linked from another user goes over the ZynkLink route, under the certificate
        // the two exchanged when they linked (2026-12-10).
        let via_transport = {
            let guard = crate::ZYNKSYNC_SERVICE.lock().await;
            match guard.as_ref() {
                Some(svc) => Some(svc.deliver_zchat_messages_to_peer(&to_device_clone).await),
                None => None,
            }
        };
        match via_transport {
            Some(Ok(count)) if count > 0 => { println!("[ZChat] Delivered {} message(s) to a synced device", count); return; }
            Some(Ok(_)) => { println!("[ZChat] No messages to deliver"); return; }
            Some(Err(e)) => println!("[ZChat] Not a synced device or unreachable ({}); trying the ZynkLink route", e),
            None => {}
        }
        let db_url = crate::db::get_db_url();
        let pool = match sqlx::SqlitePool::connect(&db_url).await {
            Ok(p) => p,
            Err(e) => {
                println!("[ZChat] Failed to connect to database for delivery: {}", e);
                return;
            }
        };
        let me = match zynklink::LinkIdentity::own().await {
            Ok(me) => me,
            Err(e) => { println!("[ZChat] No certificate to deliver under: {}", e); return; }
        };
        match zynklink::deliver_zchat_to_peer(&pool, &me, &user_id_clone, &device_id_clone, &to_device_clone).await {
            Ok(count) if count > 0 => println!("[ZChat] Delivered {} message(s) to ZynkLink peer", count),
            Ok(_) => println!("[ZChat] No messages to deliver"),
            Err(e) => println!("[ZChat] Failed to deliver (will retry on next send): {}", e),
        }
    });

    Ok(response)
}

/// Get chat messages with a specific device
#[tauri::command]
pub async fn zchat_get_messages(
    device_id: String,
    since: Option<String>,
) -> Result<zchat::GetMessagesResponse, String> {
    let pool = get_pool().await?;

    let current_device_id_str = user_identity::get_device_id()?;
    let current_device_id = uuid::Uuid::parse_str(&current_device_id_str)
        .map_err(|e| format!("Invalid device ID: {}", e))?;

    let device_uuid = uuid::Uuid::parse_str(&device_id)
        .map_err(|e| format!("Invalid device ID: {}", e))?;

    zchat::get_messages(&pool, current_device_id, device_uuid, since).await
}

/// Receive chat messages from remote device (called during sync)
#[tauri::command]
pub async fn zchat_deliver_messages(
    messages: Vec<zchat::DeliverMessageData>,
) -> Result<zchat::DeliverMessagesResponse, String> {
    let pool = get_pool().await?;
    zchat::deliver_messages(&pool, messages).await
}

/// Mark messages as delivered
#[tauri::command]
pub async fn zchat_mark_delivered(message_ids: Vec<String>) -> Result<usize, String> {
    let pool = get_pool().await?;

    let uuids: Result<Vec<uuid::Uuid>, _> = message_ids
        .iter()
        .map(|id| uuid::Uuid::parse_str(id))
        .collect();

    let uuids = uuids.map_err(|e| format!("Invalid message ID: {}", e))?;
    zchat::mark_delivered(&pool, uuids).await
}

/// Mark messages as read
#[tauri::command]
pub async fn zchat_mark_read(message_ids: Vec<String>) -> Result<usize, String> {
    let pool = get_pool().await?;

    let uuids: Result<Vec<uuid::Uuid>, _> = message_ids
        .iter()
        .map(|id| uuid::Uuid::parse_str(id))
        .collect();

    let uuids = uuids.map_err(|e| format!("Invalid message ID: {}", e))?;
    zchat::mark_read(&pool, uuids).await
}

/// Get unread message count from a specific device
#[tauri::command]
pub async fn zchat_get_unread_count(from_device_id: String) -> Result<i64, String> {
    let pool = get_pool().await?;

    let current_device_id_str = user_identity::get_device_id()?;
    let current_device_id = uuid::Uuid::parse_str(&current_device_id_str)
        .map_err(|e| format!("Invalid device ID: {}", e))?;

    let from_device_uuid = uuid::Uuid::parse_str(&from_device_id)
        .map_err(|e| format!("Invalid device ID: {}", e))?;

    zchat::get_unread_count(&pool, current_device_id, from_device_uuid).await
}

/// Mark all unread messages from a device as read
#[tauri::command]
pub async fn zchat_mark_all_read_from_device(from_device_id: String) -> Result<usize, String> {
    let pool = get_pool().await?;

    let current_device_id_str = user_identity::get_device_id()?;
    let current_device_id = uuid::Uuid::parse_str(&current_device_id_str)
        .map_err(|e| format!("Invalid device ID: {}", e))?;

    let from_device_uuid = uuid::Uuid::parse_str(&from_device_id)
        .map_err(|e| format!("Invalid device ID: {}", e))?;

    let message_ids = sqlx::query_scalar::<_, uuid::Uuid>(
        r#"
        SELECT id
        FROM zchat_messages
        WHERE to_device_id = ? AND from_device_id = ? AND read_at IS NULL
        "#,
    )
    .bind(current_device_id)
    .bind(from_device_uuid)
    .fetch_all(&pool)
    .await
    .map_err(|e| format!("Failed to fetch unread messages: {}", e))?;

    if message_ids.is_empty() {
        return Ok(0);
    }

    zchat::mark_read(&pool, message_ids).await
}

#[tauri::command]
pub async fn zchat_clear_history(with_device_id: String) -> Result<(), String> {
    let pool = get_pool().await?;
    let device_uuid = uuid::Uuid::parse_str(&with_device_id)
        .map_err(|e| format!("Invalid device ID: {}", e))?;
    sqlx::query(
        "DELETE FROM zchat_messages WHERE from_device_id = ? OR to_device_id = ?"
    )
    .bind(device_uuid)
    .bind(device_uuid)
    .execute(&pool)
    .await
    .map_err(|e| format!("Failed to clear chat history: {}", e))?;
    Ok(())
}

/// Get undelivered messages to a specific device (for sync)
#[tauri::command]
pub async fn zchat_get_undelivered_messages(
    to_device_id: String,
) -> Result<Vec<zchat::DeliverMessageData>, String> {
    let pool = get_pool().await?;

    let from_device_id_str = user_identity::get_device_id()?;
    let from_device_id = uuid::Uuid::parse_str(&from_device_id_str)
        .map_err(|e| format!("Invalid device ID: {}", e))?;

    let to_device_uuid = uuid::Uuid::parse_str(&to_device_id)
        .map_err(|e| format!("Invalid device ID: {}", e))?;

    zchat::get_undelivered_messages(&pool, from_device_id, to_device_uuid).await
}

/// The commands that take every id as an argument. The others begin by reading this
/// device's own identity files, which a test must not touch; what they call is tested
/// in `crate::zchat`.
#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    /// A data folder of its own for one test, removed when the test ends.
    struct Home { dir: std::path::PathBuf, pool: sqlx::SqlitePool }

    impl Home {
        async fn new() -> Home {
            let dir = std::env::temp_dir().join(format!("zynkbot-zchat-commands-{}", Uuid::new_v4()));
            std::fs::create_dir_all(dir.join("zynkbot")).unwrap();
            std::env::set_var("XDG_DATA_HOME", &dir);
            assert_eq!(crate::db::get_app_data_dir(), dir.join("zynkbot"), "the app is not using the test data folder");
            let pool = get_pool().await.expect("open the test database");
            sqlx::migrate!("./migrations").run(&pool).await.expect("migrate the test database");
            Home { dir, pool }
        }

        async fn count(&self) -> i64 {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM zchat_messages").fetch_one(&self.pool).await.unwrap()
        }
    }

    impl Drop for Home {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); }
    }

    fn on_a_new_database<F: std::future::Future<Output = ()>>(f: F) {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(f)
    }

    fn message(from: Uuid, to: Uuid, owner: Uuid, text: &str) -> zchat::DeliverMessageData {
        zchat::DeliverMessageData {
            id: Uuid::new_v4().to_string(),
            from_device_id: from.to_string(),
            to_device_id: to.to_string(),
            message_text: text.to_string(),
            sent_at: chrono::Utc::now().to_rfc3339(),
            user_id: owner.to_string(),
        }
    }

    #[test]
    fn clearing_a_conversation_takes_both_directions_and_no_other_devices() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let (desk, phone, tablet, owner) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
            zchat::send_message(&home.pool, desk, phone, "In the shed".into(), owner).await.unwrap();
            zchat::send_message(&home.pool, desk, tablet, "Charge the tablet".into(), owner).await.unwrap();
            let got = zchat_deliver_messages(vec![
                message(phone, desk, owner, "Are the posts in?"),
                message(tablet, desk, owner, "Battery is low"),
            ]).await.unwrap();
            assert_eq!((got.success, got.received_count), (true, 2));
            assert_eq!(home.count().await, 4);

            zchat_clear_history(phone.to_string()).await.unwrap();
            assert_eq!(home.count().await, 2);
            assert_eq!(zchat::get_messages(&home.pool, desk, phone, None).await.unwrap().count, 0);
            assert_eq!(zchat::get_messages(&home.pool, desk, tablet, None).await.unwrap().count, 2);

            // A device with no messages, and an id that is no id.
            zchat_clear_history(Uuid::new_v4().to_string()).await.unwrap();
            assert_eq!(home.count().await, 2);
            assert!(zchat_clear_history("the phone".into()).await.unwrap_err().contains("Invalid device ID"));
        });
    }

    #[test]
    fn messages_are_marked_by_the_ids_the_screen_holds() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let (desk, phone, owner) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
            let one = message(phone, desk, owner, "On my way");
            let two = message(phone, desk, owner, "Ten minutes");
            zchat_deliver_messages(vec![one.clone(), two.clone()]).await.unwrap();

            assert_eq!(zchat_mark_read(vec![one.id.clone()]).await.unwrap(), 1);
            assert_eq!(zchat_mark_read(vec![one.id.clone(), two.id.clone()]).await.unwrap(), 1);
            assert_eq!(zchat::get_unread_count(&home.pool, desk, phone).await.unwrap(), 0);
            assert_eq!(zchat_mark_delivered(vec![one.id.clone(), two.id.clone()]).await.unwrap(), 2);
            assert_eq!(zchat_mark_delivered(vec![one.id.clone()]).await.unwrap(), 0);

            // One id in the list that is no id: nothing is marked, and it is said.
            assert!(zchat_mark_read(vec![one.id.clone(), "seven".into()]).await.unwrap_err().contains("Invalid message ID"));
            assert!(zchat_mark_delivered(vec!["seven".into()]).await.unwrap_err().contains("Invalid message ID"));
        });
    }
}
