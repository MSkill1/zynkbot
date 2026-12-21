use std::sync::Arc;
use crate::zynksync::{PeerDevice, SyncResult};

/// Delete zynk_devices entries whose device_ip matches the local device's own IP.
/// These are corrupt rows created by the handle_introduce bug (addr.ip() used instead
/// of the IP from the request body), causing devices to try to connect to themselves.
pub async fn purge_self_referential_devices(pool: &sqlx::SqlitePool) {
    use std::net::UdpSocket;
    let local_ip = UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| { s.connect("8.8.8.8:80")?; Ok(s) })
        .and_then(|s| s.local_addr())
        .map(|a| a.ip().to_string())
        .ok();

    let Some(ip) = local_ip else {
        println!("[ZynkSync] Could not determine local IP — skipping corruption check");
        return;
    };

    match sqlx::query("DELETE FROM zynk_devices WHERE device_ip = ?")
        .bind(&ip)
        .execute(pool)
        .await
    {
        Ok(r) if r.rows_affected() > 0 => {
            println!(
                "[ZynkSync] ✓ Purged {} corrupt device entry/entries (device_ip = {} = local IP). \
                 Re-link those devices via ZynkLink to restore.",
                r.rows_affected(), ip
            );
        }
        Ok(_) => {}
        Err(e) => eprintln!("[ZynkSync] Warning: self-IP purge query failed: {}", e),
    }
}

/// Start ZynkSync auto-sync loop (HTTP server already running from app launch)
#[tauri::command]
pub async fn start_zynksync() -> Result<String, String> {
    println!("[ZynkSync] Starting auto-sync loop...");

    let service = {
        let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
        match global_service.as_ref() {
            Some(svc) => {
                if svc.is_auto_sync_enabled().await {
                    println!("[ZynkSync] ⚠️ Auto-sync already running");
                    return Err("ZynkSync auto-sync is already running. Stop it first.".to_string());
                }
                Arc::clone(svc)
            }
            None => {
                println!("[ZynkSync] ❌ HTTP server not running");
                return Err("HTTP server not started. Please restart the app.".to_string());
            }
        }
    };

    purge_self_referential_devices(&service.get_db_pool()).await;

    if let Err(e) = service.load_devices().await {
        println!("[ZynkSync] ⚠️ Failed to load devices: {}", e);
    }
    if let Err(e) = service.rebuild_http_client().await {
        println!("[ZynkSync] ⚠️ Failed to rebuild HTTP client with peer certs: {}", e);
    }

    // No pairing code is made at a start: the ZynkSync page asks for one when it is opened.

    let service_clone = Arc::clone(&service);
    tokio::spawn(async move {
        service_clone.start_auto_sync().await;
    });

    let service_clone = Arc::clone(&service);
    tokio::spawn(async move {
        service_clone.start_message_delivery_loop().await;
    });

    let service_clone = Arc::clone(&service);
    tokio::spawn(async move {
        service_clone.start_heartbeat_loop().await;
    });

    println!("[ZynkSync] ✅ Auto-sync started successfully");

    if let Err(e) = crate::save_sync_state(true).await {
        eprintln!("[ZynkSync] ⚠️ Failed to save sync state: {}", e);
    }

    // Broadcast resume to all paired peers (non-blocking)
    let service_for_broadcast = Arc::clone(&service);
    tokio::spawn(async move {
        service_for_broadcast.broadcast_resume_to_peers().await;
    });

    let device_id = crate::user_identity::get_device_id()
        .map_err(|e| format!("Failed to get device ID: {}", e))?;
    Ok(device_id)
}

/// Stop ZynkSync auto-sync loop (HTTP server keeps running for ZynkLink)
#[tauri::command]
pub async fn stop_zynksync() -> Result<(), String> {
    println!("[ZynkSync] Stopping auto-sync...");

    let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
    if let Some(service) = global_service.as_ref() {
        if !service.is_auto_sync_enabled().await {
            println!("[ZynkSync] ⚠️ Auto-sync not running");
            return Err("ZynkSync auto-sync is not running".to_string());
        }

        service.stop_auto_sync().await;
        println!("[ZynkSync] ✅ Auto-sync stopped (HTTP server still running for ZynkLink)");

        // Broadcast pause to all paired peers
        let paused_count = service.broadcast_pause_to_peers().await;
        println!("[ZynkSync] Pause broadcast to {} peer(s)", paused_count);

        if let Err(e) = crate::save_sync_state(false).await {
            eprintln!("[ZynkSync] ⚠️ Failed to save sync state: {}", e);
        }

        Ok(())
    } else {
        Err("HTTP server not started. Please restart the app.".to_string())
    }
}

/// Check if ZynkSync auto-sync is running
#[tauri::command]
pub async fn get_zynksync_status() -> Result<bool, String> {
    let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
    match global_service.as_ref() {
        Some(service) => Ok(service.is_auto_sync_enabled().await),
        None => Ok(false),
    }
}

/// Get list of discovered peer devices
#[tauri::command]
pub async fn get_zynksync_peers() -> Result<Vec<PeerDevice>, String> {
    let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
    match global_service.as_ref() {
        Some(service) => Ok(service.get_peers().await),
        None => Ok(Vec::new()),
    }
}

/// Manually trigger sync to a specific peer
#[tauri::command]
pub async fn sync_to_peer(peer_id: String, user_id: Option<String>) -> Result<SyncResult, String> {
    let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
    match global_service.as_ref() {
        Some(service) => {
            let uid = user_id.or_else(|| service.user_id().ok()).unwrap_or_default();
            service.sync_bidirectional(&peer_id, &uid).await
        }
        None => Err("ZynkSync not started".to_string()),
    }
}

/// Receive memories from a peer device
#[tauri::command]
pub async fn request_device_pairing(peer_id: String) -> Result<String, String> {
    let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
    match global_service.as_ref() {
        Some(service) => service.request_pairing(&peer_id).await,
        None => Err("ZynkSync not started".to_string()),
    }
}

/// Verify pairing code and authorize peer
#[tauri::command]
pub async fn verify_pairing_code(peer_id: String, code: String) -> Result<(), String> {
    let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
    match global_service.as_ref() {
        Some(service) => service.verify_pairing_code(&peer_id, &code).await,
        None => Err("ZynkSync not started".to_string()),
    }
}

/// Add a device manually by IP address and pairing code
#[tauri::command]
pub async fn add_zynksync_device(host_ip: String, pairing_code: String) -> Result<PeerDevice, String> {
    let service = {
        let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
        match global_service.as_ref() {
            Some(s) => std::sync::Arc::clone(s),
            None => return Err("ZynkSync not started".to_string()),
        }
    };
    let peer = service.add_device(&host_ip, &pairing_code).await?;
    if let Err(e) = service.rebuild_http_client().await {
        eprintln!("[ZynkSync] Warning: failed to rebuild HTTP client after pairing: {}", e);
    }
    Ok(peer)
}

/// Expel a remote device from this device and all other peers in the mesh.
#[tauri::command]
pub async fn expel_zynksync_device(device_id: String) -> Result<serde_json::Value, String> {
    let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
    match global_service.as_ref() {
        Some(service) => {
            service.expel_device(&device_id).await?;
            Ok(serde_json::json!({ "success": true }))
        }
        None => Err("ZynkSync not started".to_string()),
    }
}

/// Leave the sync network and stamp what this device holds with a fresh user_id.
/// Returns the new user_id so the frontend can update its state.
#[tauri::command]
pub async fn unsync_and_reset_identity() -> Result<String, String> {
    let old_user_id = crate::user_identity::get_user_id()
        .map_err(|e| format!("Failed to get identity: {}", e))?;

    {
        let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
        if let Some(service) = global_service.as_ref() {
            service.leave_sync_network().await?;
        }
    }

    let new_user_id = uuid::Uuid::new_v4().to_string();

    // Everything this device holds moves under the new id: its memories, and its
    // conversations with their messages. Until 2026-12-20 only the memories moved
    // (KI-240): History, which lists by user id, was empty on a device that had left,
    // and the conversations stayed behind when it joined a network again. The running
    // service does the moving, as it does when a device joins, and forgets what it
    // had sent each partner.
    {
        let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
        if let Some(service) = global_service.as_ref() {
            service.adopt_user_id(&new_user_id).await?;
        }
    }
    // And whatever still stands under the id on file moves here: all of it when no
    // service runs, nothing when the service held the same id and has moved it.
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Database connection failed: {}", e))?;
    for table in ["memories", "conversation_sessions", "conversation_messages"] {
        sqlx::query(&format!("UPDATE {} SET user_id = ? WHERE user_id = ?", table))
            .bind(&new_user_id)
            .bind(&old_user_id)
            .execute(&pool)
            .await
            .map_err(|e| format!("Failed to re-stamp {}: {}", table, e))?;
    }
    pool.close().await;

    crate::user_identity::set_user_id(&new_user_id)
        .map_err(|e| format!("Failed to set new identity: {}", e))?;
    if let Some(svc) = crate::ZYNKSYNC_SERVICE.lock().await.as_ref() { svc.set_user_id(&new_user_id); }

    println!("[ZynkSync] ✓ Left network — new user_id: {}…", &new_user_id[..8]);
    Ok(new_user_id)
}

/// Get this device's pairing code for sharing
#[tauri::command]
pub async fn get_zynksync_pairing_code() -> Result<String, String> {
    let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
    match global_service.as_ref() {
        Some(service) => service.get_pairing_code().await,
        None => Err("ZynkSync not started".to_string()),
    }
}

/// Force all paired peers to sync to this device's state (including deletions)
#[tauri::command]
pub async fn broadcast_sync_to_all_peers(user_id: String) -> Result<Vec<SyncResult>, String> {
    let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
    let service = match global_service.as_ref() {
        Some(svc) => Arc::clone(svc),
        None => return Err("ZynkSync not started".to_string()),
    };

    drop(global_service);

    let peers = service.get_peers().await;
    let paired_peers: Vec<_> = peers.into_iter().filter(|p| p.paired).collect();

    if paired_peers.is_empty() {
        return Ok(Vec::new());
    }

    println!("[ZynkSync] Broadcasting sync to {} paired devices", paired_peers.len());

    let mut results = Vec::new();
    for peer in paired_peers {
        match service.sync_bidirectional(&peer.device_id, &user_id).await {
            Ok(result) => {
                println!("[ZynkSync] ✓ Synced with {}: sent={}, received={}",
                    peer.device_name, result.memories_sent, result.memories_received);
                results.push(result);
            }
            Err(e) => {
                println!("[ZynkSync] ✗ Failed to sync with {}: {}", peer.device_name, e);
                results.push(SyncResult {
                    more_to_send: false,
                    peer_device_id: peer.device_id,
                    peer_device_name: peer.device_name,
                    memories_sent: 0,
                    memories_received: 0,
                    conversations_sent: 0,
                    conflicts_resolved: 0,
                    success: false,
                    error: Some(e),
                });
            }
        }
    }

    Ok(results)
}

/// Get the local IP address of this device
#[tauri::command]
pub async fn get_local_ip() -> Result<String, String> {
    use std::net::UdpSocket;

    match UdpSocket::bind("0.0.0.0:0") {
        Ok(socket) => {
            match socket.connect("8.8.8.8:80") {
                Ok(_) => {
                    match socket.local_addr() {
                        Ok(addr) => Ok(addr.ip().to_string()),
                        Err(e) => Err(format!("Failed to get local address: {}", e))
                    }
                }
                Err(e) => Err(format!("Failed to connect: {}", e))
            }
        }
        Err(e) => Err(format!("Failed to bind socket: {}", e))
    }
}

/// Clear all memories for a specific user
#[tauri::command]
pub async fn clear_all_memories(user_id: String, propagate: Option<bool>) -> Result<serde_json::Value, String> {
    let should_propagate = propagate.unwrap_or(true);

    println!("[Memory] Clearing all memories for user: {} (propagate: {})", user_id, should_propagate);

    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Database connection failed: {}", e))?;

    let content_hashes = if should_propagate {
        let contents: Vec<String> = sqlx::query_scalar::<_, String>(
            "SELECT content FROM memories WHERE user_id = ?"
        )
        .bind(&user_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("Failed to get memory contents: {}", e))?;
        use sha2::{Digest, Sha256};
        contents.iter().map(|c| format!("{:x}", Sha256::digest(c.as_bytes()))).collect()
    } else {
        Vec::new()
    };

    if should_propagate && !content_hashes.is_empty() {
        println!("[Memory] Found {} memories to delete and propagate", content_hashes.len());
    } else if !should_propagate {
        println!("[Memory] Deletion propagation disabled (identity adoption cleanup)");
    }

    // Record all tombstones BEFORE deleting so any batch sync that fires during
    // propagation sees a complete tombstone set and doesn't re-pull from peers.
    if should_propagate && !content_hashes.is_empty() {
        let service = {
            let g = crate::ZYNKSYNC_SERVICE.lock().await;
            g.as_ref().cloned()
        };
        if let Some(service) = service {
            if let Err(e) = service.record_tombstones(&content_hashes).await {
                eprintln!("[Memory] Warning: failed to pre-record tombstones: {}", e);
            } else {
                println!("[Memory] Pre-recorded {} tombstones before deletion", content_hashes.len());
            }
        }
    }

    let result = sqlx::query("DELETE FROM memories WHERE user_id = ?")
        .bind(&user_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("Failed to clear memories: {}", e))?;

    let deleted_count = result.rows_affected();
    println!("[Memory] Deleted {} memories from local database", deleted_count);

    if should_propagate && !content_hashes.is_empty() {
        println!("[Memory] Propagating {} deletions to paired devices...", content_hashes.len());

        let service = {
            let global_service = crate::ZYNKSYNC_SERVICE.lock().await;
            global_service.as_ref().cloned()
        };

        if let Some(service) = service {
            // The deletions reach the peers through the outbox; the tombstones stay local.
            let _ = service.record_tombstones(&content_hashes).await;
            println!("[Memory] ✓ {} tombstone(s) recorded; peers learn of the deletions on their next sync", content_hashes.len());
        } else {
            // No sync service: the records are written all the same.
            let _ = crate::sync_outbox::record_memory_tombstones_without_service(&content_hashes).await;
            println!("[Memory] ⚠️ ZynkSync not initialized - deletions not propagated");
        }
    }

    let profile_path = crate::db::get_user_profile_path();
    if profile_path.exists() {
        std::fs::remove_file(&profile_path).ok();
        println!("[Memory] Deleted user_profile.json");
    }

    Ok(serde_json::json!({
        "success": true,
        "deleted_count": deleted_count
    }))
}
