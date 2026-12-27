use crate::Memory;
use crate::memory;

/// List memories with optional filters
#[tauri::command]
pub async fn list_memories(
    user_id: Option<String>,
    session_id: Option<String>,
    namespace: Option<String>,
    event_type: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
) -> Result<Vec<Memory>, String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    let mut sql = String::from(
        "SELECT
            id, title, content, source_type, session_id, created_at, updated_at,
            parent_scroll_id, chunk_index, user_id, namespace,
            is_syncable, is_shareable,
            event_type, event_date,
            link_count, is_ephemeral, expires_at,
            entities_detected, original_text, tags, temporal_status,
            NULL as similarity
        FROM memories
        WHERE TRUE
        AND namespace != '_zynkbot'
        AND user_id != 'system'"
    );
    // Food log entries (several a day) and the corrections kept for them are shown in the Food
    // log window, not in the Memory Manager or Recent Memories (Matt, 2026-12-06); the rule
    // for which kit rows stay out is kits::SHOWN_AS_MEMORY, the one place for it.
    sql.push_str(" AND ");
    sql.push_str(crate::kits::SHOWN_AS_MEMORY);

    if user_id.is_some() { sql.push_str(" AND user_id = ?"); }
    if session_id.is_some() { sql.push_str(" AND session_id = ?"); }
    if namespace.is_some() { sql.push_str(" AND namespace = ?"); }
    if event_type.is_some() { sql.push_str(" AND event_type = ?"); }
    // The day on this device's clock, as the list shows it: by the day in world time, a
    // memory said in the evening was found under the next day's date (2026-12-23).
    if date_from.is_some() { sql.push_str(" AND date(created_at, 'localtime') >= ?"); }
    if date_to.is_some() { sql.push_str(" AND date(created_at, 'localtime') <= ?"); }
    sql.push_str(" ORDER BY datetime(created_at) DESC");

    let mut query = sqlx::query_as::<_, memory::Memory>(&sql);
    if let Some(uid) = user_id.as_ref() { query = query.bind(uid); }
    if let Some(sid) = session_id.as_ref() { query = query.bind(sid); }
    if let Some(ns) = namespace.as_ref() { query = query.bind(ns); }
    if let Some(event) = event_type.as_ref() { query = query.bind(event); }
    if let Some(from) = date_from.as_ref() { query = query.bind(from); }
    if let Some(to) = date_to.as_ref() { query = query.bind(to); }

    let db_memories = query
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("Failed to query memories: {}", e))?;

    pool.close().await;

    let memories: Vec<Memory> = db_memories
        .iter()
        .map(|mem| Memory {
            id: mem.id,
            title: mem.title.clone(),
            content: mem.content.clone(),
            source_type: mem.source_type.clone(),
            session_id: mem.session_id.clone(),
            user_id: mem.user_id.clone(),
            namespace: mem.namespace.clone(),
            is_syncable: Some(mem.is_syncable),
            is_shareable: Some(mem.is_shareable),
            created_at: mem.created_at.to_rfc3339(),
            updated_at: mem.updated_at.map(|dt| dt.to_rfc3339()),
            similarity: None,
            event_type: mem.event_type.clone(),
            event_date: mem.event_date.map(|dt| dt.to_string()),
            link_count: Some(mem.link_count),
            is_ephemeral: Some(mem.is_ephemeral),
            expires_at: mem.expires_at.map(|dt| dt.to_string()),
            entities_detected: mem.entities_detected.clone(),
            original_text: mem.original_text.clone(),
            temporal_status: mem.temporal_status.clone(),
        })
        .collect();

    Ok(memories)
}

/// Update a memory — regenerates embedding if content changed
#[tauri::command]
pub async fn update_memory(
    memory_id: i32,
    title: Option<String>,
    content: Option<String>,
    namespace: Option<String>,
) -> Result<bool, String> {
    println!("[Rust] update_memory called for ID: {}", memory_id);

    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    let namespace_check: Option<String> = sqlx::query_scalar(
        "SELECT namespace FROM memories WHERE id = ?"
    )
    .bind(memory_id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| format!("Failed to check memory namespace: {}", e))?;

    if namespace_check == Some("_zynkbot".to_string()) {
        pool.close().await;
        return Err("Cannot edit system memories. These are core Zynkbot identity memories.".to_string());
    }

    let embedding_vec = if let Some(ref new_content) = content {
        println!("[Rust] Content updated, regenerating embedding...");
        let existing_title: Option<String> = sqlx::query_scalar("SELECT title FROM memories WHERE id = ?").bind(memory_id).fetch_optional(&pool).await.ok().flatten();
        let content_clone = crate::memory::embedding_text(title.as_deref().or(existing_title.as_deref()), new_content);
        let embedding = tokio::task::spawn_blocking(move || {
            crate::llm::local_embeddings::generate_local_embedding(&content_clone)
        })
        .await
        .map_err(|e| format!("Failed to run embedding task: {}", e))?
        .map_err(|e| format!("Failed to generate embedding: {}", e))?;

        Some(embedding.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>())
    } else {
        None
    };

    let result = if let Some(emb) = embedding_vec {
        sqlx::query(
            "UPDATE memories
            SET title = COALESCE(?, title),
                content = COALESCE(?, content),
                original_text = COALESCE(?, original_text),
                namespace = COALESCE(?, namespace),
                embedding = ?,
                embedding_scheme = ?,
                updated_at = CURRENT_TIMESTAMP
            WHERE id = ?"
        )
        .bind(title.as_deref())
        .bind(content.as_deref())
        .bind(content.as_deref())
        .bind(namespace.as_deref())
        .bind(&emb)
        .bind(crate::memory::EMBEDDING_SCHEME)
        .bind(memory_id)
        .execute(&pool)
        .await
    } else {
        sqlx::query(
            "UPDATE memories
            SET title = COALESCE(?, title),
                content = COALESCE(?, content),
                original_text = COALESCE(?, original_text),
                namespace = COALESCE(?, namespace),
                updated_at = CURRENT_TIMESTAMP
            WHERE id = ?"
        )
        .bind(title.as_deref())
        .bind(content.as_deref())
        .bind(content.as_deref())
        .bind(namespace.as_deref())
        .bind(memory_id)
        .execute(&pool)
        .await
    };

    pool.close().await;

    match result {
        Ok(r) => {
            let updated = r.rows_affected() > 0;
            println!("[Rust] Updated {} row(s)", r.rows_affected());
            // The edit reaches the other devices through the outbox (the UPDATE above
            // queued it); no push here since step 5 of the sync rebuild.
            let _ = (updated, &title, &content, &namespace);
            Ok(updated)
        }
        Err(e) => Err(format!("Failed to update memory: {}", e)),
    }
}

/// Answer a card about two memories that are both already stored (the on-device model's
/// store-first card, 2026-10-23). Decisions: keep_new (the old one becomes history, linked
/// "updates"), keep_old (the new one is deleted), not_a_contradiction (no link between
/// them), keep_both (the link stays "contradicts"), keep_both_related (the link becomes
/// "related"; the "Is this an update?" card's keep-both), both_with_explanation (the
/// explanation is stored and linked "resolves" to both).
#[tauri::command]
pub async fn resolve_stored_conflict(
    new_memory_id: i32,
    old_memory_id: i32,
    decision: String,
    explanation: Option<String>,
    user_id: String,
    session_id: String,
) -> Result<serde_json::Value, String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;
    let unlink = |pool: sqlx::SqlitePool| async move {
        sqlx::query("DELETE FROM memory_links WHERE (source_memory_id = ? AND target_memory_id = ?) OR (source_memory_id = ? AND target_memory_id = ?)")
            .bind(new_memory_id).bind(old_memory_id).bind(old_memory_id).bind(new_memory_id)
            .execute(&pool).await.map(|_| ()).map_err(|e| format!("Failed to remove the link: {}", e))
    };
    println!("[Rust] Stored-pair resolution: {} (new #{}, old #{})", decision, new_memory_id, old_memory_id);
    match decision.as_str() {
        "keep_new" => {
            unlink(pool.clone()).await?;
            memory::set_temporal_status(&pool, old_memory_id, Some("superseded"))
                .await.map_err(|e| format!("Failed to mark the old memory as replaced: {}", e))?;
            let _ = memory::create_memory_link(&pool, new_memory_id, old_memory_id, "updates", 0.95,
                Some("The user chose the new memory on the card"), "user").await;
            Ok(serde_json::json!({ "success": true, "action": "kept_new" }))
        }
        "keep_old" => {
            unlink(pool.clone()).await?;
            delete_memory(new_memory_id).await?;
            Ok(serde_json::json!({ "success": true, "action": "kept_old" }))
        }
        "not_a_contradiction" => {
            unlink(pool.clone()).await?;
            Ok(serde_json::json!({ "success": true, "action": "not_a_contradiction" }))
        }
        "keep_both" => Ok(serde_json::json!({ "success": true, "action": "kept_both" })),
        "keep_both_related" => {
            sqlx::query("UPDATE memory_links SET relation_type = 'related' WHERE (source_memory_id = ? AND target_memory_id = ?) OR (source_memory_id = ? AND target_memory_id = ?)")
                .bind(new_memory_id).bind(old_memory_id).bind(old_memory_id).bind(new_memory_id)
                .execute(&pool).await.map_err(|e| format!("Failed to relabel the link: {}", e))?;
            Ok(serde_json::json!({ "success": true, "action": "kept_both_related" }))
        }
        "both_with_explanation" => {
            let expl = explanation.unwrap_or_default();
            if expl.trim().is_empty() {
                return Ok(serde_json::json!({ "success": true, "action": "kept_both" }));
            }
            let expl_clone = expl.clone();
            let expl_embedding = tokio::task::spawn_blocking(move || {
                crate::llm::local_embeddings::generate_local_embedding(&expl_clone)
            }).await
            .map_err(|e| format!("Failed to generate embedding: {}", e))?
            .map_err(|e| format!("Failed to generate embedding: {}", e))?;
            let explanation_id = memory::insert_memory(
                &pool,
                Some("Resolution of contradictory memories"),
                &expl,
                Some("user_explanation"),
                Some(&session_id),
                Some(expl_embedding),
                None, None,
                Some(&user_id),
                "personal",
                true, false,
                None, None, None,
                Some(&expl),
            ).await.map_err(|e| format!("Failed to store the explanation: {}", e))?;
            let _ = memory::create_memory_link(&pool, explanation_id, new_memory_id, "resolves", 0.95, Some("Resolves contradiction"), "user").await;
            let _ = memory::create_memory_link(&pool, explanation_id, old_memory_id, "resolves", 0.95, Some("Resolves contradiction"), "user").await;
            Ok(serde_json::json!({ "success": true, "action": "both_with_explanation", "explanation_id": explanation_id }))
        }
        other => Err(format!("Unknown decision: {}", other)),
    }
}

/// Make a replaced memory current again (Memory Manager "Undo replacement", 2026-10-23).
/// Clears temporal_status and removes the "updates" link(s) that pointed at it, so both
/// memories stand as current; the user can still delete either one.
#[tauri::command]
pub async fn restore_memory(memory_id: i32) -> Result<bool, String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;
    memory::set_temporal_status(&pool, memory_id, None)
        .await
        .map_err(|e| format!("Failed to restore memory: {}", e))?;
    sqlx::query("DELETE FROM memory_links WHERE relation_type = 'updates' AND target_memory_id = ?")
        .bind(memory_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("Failed to remove the replacing link: {}", e))?;
    println!("[Rust] restore_memory: memory #{} is current again", memory_id);
    Ok(true)
}

/// A passing fact the user wants kept: clears its expiry so it stays in recall, and
/// bumps updated_at so the change syncs (2026-10-26).
#[tauri::command]
pub async fn keep_memory(memory_id: i32) -> Result<bool, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;
    sqlx::query("UPDATE memories SET is_ephemeral = 0, expires_at = NULL, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(memory_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("Failed to keep memory: {}", e))?;
    println!("[Rust] keep_memory: memory #{} no longer expires", memory_id);
    Ok(true)
}

/// Delete a memory and propagate deletion to synced devices
#[tauri::command]
pub async fn delete_memory(memory_id: i32) -> Result<bool, String> {
    println!("[Rust] delete_memory called for ID: {}", memory_id);

    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    let namespace: Option<String> = sqlx::query_scalar(
        "SELECT namespace FROM memories WHERE id = ?"
    )
    .bind(memory_id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| format!("Failed to check memory namespace: {}", e))?;

    if namespace == Some("_zynkbot".to_string()) {
        pool.close().await;
        return Err("Cannot delete system memories. These are core Zynkbot identity memories.".to_string());
    }

    let content_hash: Option<String> = sqlx::query_scalar::<_, String>(
        "SELECT content FROM memories WHERE id = ?"
    )
    .bind(memory_id)
    .fetch_optional(&pool)
    .await
    .ok()
    .flatten()
    .map(|content| {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(content.as_bytes()))
    });

    if let Some(ref hash) = content_hash {
        println!("[Rust] Memory content hash: {}", hash);
    }

    let result = sqlx::query("DELETE FROM memories WHERE id = ?")
        .bind(memory_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("Failed to delete memory: {}", e))?;

    pool.close().await;

    let success = result.rows_affected() > 0;
    println!("[Rust] Deleted {} row(s)", result.rows_affected());

    if success {
        if let Some(hash) = content_hash {
            let zynksync_service = crate::ZYNKSYNC_SERVICE.lock().await;
            if let Some(service) = zynksync_service.as_ref() {
                // Always record tombstone so future syncs can't resurrect this memory,
                // regardless of whether auto-sync is currently enabled.
                // The deletion itself reaches the other devices through the outbox; the
                // local tombstone is what stops a stale copy coming back here.
                let _ = service.record_tombstones(&[hash.clone()]).await;
            } else {
                // No sync service: the record is written all the same, so the deletion
                // holds when sync is switched on later.
                let _ = crate::sync_outbox::record_memory_tombstones_without_service(&[hash.clone()]).await;
            }
        } else {
            println!("[Rust] ⚠ Could not get content hash - deletion not propagated to other devices");
        }
    }

    Ok(success)
}

/// Get a single memory by ID
#[tauri::command]
pub async fn get_memory(memory_id: i32) -> Result<Option<Memory>, String> {
    println!("[Rust] get_memory called for ID: {}", memory_id);

    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    let db_memory = sqlx::query_as::<_, memory::Memory>(
        "SELECT
            id, title, content, source_type, session_id, created_at, updated_at,
            parent_scroll_id, chunk_index, user_id, namespace,
            is_syncable, is_shareable,
            event_type, event_date,
            link_count, is_ephemeral, expires_at,
            entities_detected, original_text, tags, temporal_status,
            NULL as similarity
        FROM memories
        WHERE id = ?"
    )
    .bind(memory_id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| format!("Failed to query memory: {}", e))?;

    pool.close().await;

    let memory = db_memory.map(|mem| Memory {
        id: mem.id,
        title: mem.title.clone(),
        content: mem.content.clone(),
        source_type: mem.source_type.clone(),
        session_id: mem.session_id.clone(),
        user_id: mem.user_id.clone(),
        namespace: mem.namespace.clone(),
        is_syncable: Some(mem.is_syncable),
        is_shareable: Some(mem.is_shareable),
        created_at: mem.created_at.to_rfc3339(),
        updated_at: mem.updated_at.map(|dt| dt.to_rfc3339()),
        similarity: None,
        event_type: mem.event_type.clone(),
        event_date: mem.event_date.map(|dt| dt.to_string()),
        link_count: Some(mem.link_count),
        is_ephemeral: Some(mem.is_ephemeral),
        expires_at: mem.expires_at.map(|dt| dt.to_string()),
        entities_detected: mem.entities_detected.clone(),
        original_text: mem.original_text.clone(),
        temporal_status: mem.temporal_status.clone(),
    });

    Ok(memory)
}

/// Get memory links with full memory details
#[tauri::command]
pub async fn get_memory_links(memory_id: i32) -> Result<serde_json::Value, String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    #[derive(sqlx::FromRow)]
    struct LinkWithMemory {
        id: i32,
        source_memory_id: i32,
        target_memory_id: i32,
        relation_type: String,
        confidence: f32,
        created_at: chrono::DateTime<chrono::Utc>,
        notes: Option<String>,
        created_by: String,
        related_memory_id: i32,
        related_memory_title: Option<String>,
        related_memory_content: String,
    }

    let query = "
        SELECT
            ml.id,
            ml.source_memory_id,
            ml.target_memory_id,
            ml.relation_type,
            ml.confidence,
            ml.created_at,
            ml.notes,
            ml.created_by,
            CASE
                WHEN ml.source_memory_id = ? THEN ml.target_memory_id
                ELSE ml.source_memory_id
            END as related_memory_id,
            CASE
                WHEN ml.source_memory_id = ? THEN m_target.title
                ELSE m_source.title
            END as related_memory_title,
            CASE
                WHEN ml.source_memory_id = ? THEN m_target.content
                ELSE m_source.content
            END as related_memory_content
        FROM memory_links ml
        LEFT JOIN memories m_source ON ml.source_memory_id = m_source.id
        LEFT JOIN memories m_target ON ml.target_memory_id = m_target.id
        WHERE ml.source_memory_id = ? OR ml.target_memory_id = ?
        ORDER BY ml.created_at DESC
    ";

    let rows = sqlx::query_as::<_, LinkWithMemory>(query)
        .bind(memory_id)
        .bind(memory_id)
        .bind(memory_id)
        .bind(memory_id)
        .bind(memory_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("Failed to query memory links: {}", e))?;

    pool.close().await;

    let links: Vec<serde_json::Value> = rows.iter().map(|row| {
        serde_json::json!({
            "id": row.id,
            "source_memory_id": row.source_memory_id,
            "target_memory_id": row.target_memory_id,
            "relation_type": row.relation_type,
            "confidence": row.confidence,
            "created_at": row.created_at.format("%Y-%m-%dT%H:%M:%S%.fZ").to_string(),
            "notes": row.notes,
            "created_by": row.created_by,
            "related_memory_id": row.related_memory_id,
            "related_memory": {
                "id": row.related_memory_id,
                "title": row.related_memory_title,
                "content": row.related_memory_content
            }
        })
    }).collect();

    Ok(serde_json::json!({
        "links": links,
        "count": links.len()
    }))
}

/// Get the graph of related memories to a given depth
#[tauri::command]
pub async fn get_memory_graph(memory_id: i32, depth: Option<i32>) -> Result<serde_json::Value, String> {
    println!("[Rust] get_memory_graph called for memory_id: {}, depth: {:?}", memory_id, depth);

    let depth_param = depth.unwrap_or(1);
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    let graph_data = memory::get_memory_graph(&pool, memory_id, depth_param)
        .await
        .map_err(|e| format!("Failed to get memory graph: {}", e))?;

    pool.close().await;

    println!("[Rust] Found {} related memories in graph", graph_data.len());

    let nodes: Vec<serde_json::Value> = graph_data.iter().map(|(rel, mem)| {
        serde_json::json!({
            "memory_id": mem.id,
            "title": mem.title,
            "content": mem.content,
            "namespace": mem.namespace,
            "relation_type": rel.relation_type,
            "confidence": rel.confidence,
            "direction": rel.direction,
        })
    }).collect();

    Ok(serde_json::json!({
        "center_memory_id": memory_id,
        "depth": depth_param,
        "nodes": nodes,
        "count": nodes.len()
    }))
}

/// Create a relationship link between two memories
#[tauri::command]
pub async fn create_memory_link(
    source_memory_id: i32,
    target_memory_id: i32,
    relation_type: String,
    confidence: Option<f64>,
    notes: Option<String>,
) -> Result<serde_json::Value, String> {
    println!("[Rust] create_memory_link called: {} -> {} ({})",
             source_memory_id, target_memory_id, relation_type);

    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    let link_id = memory::create_memory_link(
        &pool,
        source_memory_id,
        target_memory_id,
        &relation_type,
        confidence.unwrap_or(0.8) as f32,
        notes.as_deref(),
        "user"
    )
    .await
    .map_err(|e| format!("Failed to create memory link: {}", e))?;

    pool.close().await;

    println!("[Rust] Successfully created memory link with ID: {}", link_id);

    Ok(serde_json::json!({
        "success": true,
        "link_id": link_id,
        "source_memory_id": source_memory_id,
        "target_memory_id": target_memory_id,
        "relation_type": relation_type
    }))
}

/// Delete a memory link by ID
#[tauri::command]
pub async fn delete_memory_link(link_id: i32) -> Result<serde_json::Value, String> {
    println!("[Rust] delete_memory_link called for link_id: {}", link_id);

    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    let rows_affected = memory::delete_memory_link(&pool, link_id)
        .await
        .map_err(|e| format!("Failed to delete memory link: {}", e))?;

    pool.close().await;

    println!("[Rust] Deleted {} link(s)", rows_affected);

    Ok(serde_json::json!({
        "success": rows_affected > 0,
        "rows_affected": rows_affected
    }))
}

/// Get contradicting memories for a given memory
#[tauri::command]
pub async fn get_memory_contradictions(memory_id: i32) -> Result<serde_json::Value, String> {
    println!("[Rust] get_memory_contradictions called for memory_id: {}", memory_id);

    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    let contradictions = sqlx::query_as::<_, memory::MemoryLink>(
        "SELECT id, source_memory_id, target_memory_id, relation_type,
                confidence, created_at, notes, created_by
         FROM memory_links
         WHERE relation_type = 'contradicts'
         AND (source_memory_id = ? OR target_memory_id = ?)
         ORDER BY confidence DESC"
    )
    .bind(memory_id)
    .bind(memory_id)
    .fetch_all(&pool)
    .await
    .map_err(|e| format!("Failed to query contradictions: {}", e))?;

    pool.close().await;

    println!("[Rust] Found {} contradictions", contradictions.len());

    Ok(serde_json::json!({
        "memory_id": memory_id,
        "contradictions": contradictions,
        "count": contradictions.len()
    }))
}

/// List namespaces with memory counts
#[tauri::command]
pub async fn get_namespaces(user_id: Option<String>) -> Result<serde_json::Value, String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    let counts = |filter: &str| format!("SELECT namespace, COUNT(*) as count FROM memories WHERE {}{} GROUP BY namespace ORDER BY count DESC", filter, crate::kits::SHOWN_AS_MEMORY);
    let (by_user, everyone) = (counts("user_id = ? AND "), counts(""));
    let query = if let Some(ref uid) = user_id {
        sqlx::query_as::<_, (String, i64)>(&by_user)
        .bind(uid)
    } else {
        sqlx::query_as::<_, (String, i64)>(&everyone)
    };

    let namespaces = query
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("Failed to query namespaces: {}", e))?;

    pool.close().await;

    let namespace_list: Vec<serde_json::Value> = namespaces
        .iter()
        .map(|(ns, count)| serde_json::json!({"namespace": ns, "count": count}))
        .collect();

    Ok(serde_json::json!({
        "namespaces": namespace_list,
        "total": namespace_list.len()
    }))
}

/// Update an existing memory link
/// Change the message a memory came from ("What you said"). Every fact that came from the
/// same message shares that text and is grouped by it in the Memory Manager, so the new
/// wording is written to all of them (2026-10-26). Returns how many rows changed.
#[tauri::command]
pub async fn update_memory_original_text(memory_id: i32, original_text: String) -> Result<i64, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await.map_err(|e| format!("Failed to connect to database: {}", e))?;
    let row: Option<(Option<String>, Option<String>, String)> = sqlx::query_as(
        "SELECT user_id, original_text, namespace FROM memories WHERE id = ?")
        .bind(memory_id).fetch_optional(&pool).await.map_err(|e| format!("Failed to read memory: {}", e))?;
    let Some((user_id, old_text, namespace)) = row else { pool.close().await; return Err("Memory not found".into()); };
    if namespace == "_zynkbot" { pool.close().await; return Err("Cannot edit system memories.".into()); }
    let new_text = original_text.trim().to_string();
    let stored: Option<String> = if new_text.is_empty() { None } else { Some(new_text) };
    let result = match (&user_id, old_text.as_deref().map(str::trim).filter(|t| !t.is_empty())) {
        (Some(uid), Some(old)) => sqlx::query(
            "UPDATE memories SET original_text = ?, updated_at = datetime('now') WHERE (id = ? OR (user_id = ? AND trim(original_text) = ?)) AND namespace != '_zynkbot'")
            .bind(&stored).bind(memory_id).bind(uid).bind(old).execute(&pool).await,
        _ => sqlx::query("UPDATE memories SET original_text = ?, updated_at = datetime('now') WHERE id = ?")
            .bind(&stored).bind(memory_id).execute(&pool).await,
    }.map_err(|e| format!("Failed to update: {}", e))?;
    pool.close().await;
    println!("[Rust] update_memory_original_text: {} memories changed", result.rows_affected());
    Ok(result.rows_affected() as i64)
}

/// Cards raised and not yet answered, oldest first, each as the event payload plus card_id.
#[tauri::command]
pub async fn list_pending_memory_cards(user_id: String) -> Result<Vec<serde_json::Value>, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await.map_err(|e| format!("Failed to connect to database: {}", e))?;
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, payload_json FROM memory_cards WHERE user_id = ? AND answered_at IS NULL ORDER BY id LIMIT 20")
        .bind(&user_id).fetch_all(&pool).await.map_err(|e| format!("Failed to read cards: {}", e))?;
    pool.close().await;
    Ok(rows.into_iter().filter_map(|(id, json)| {
        let mut v: serde_json::Value = serde_json::from_str(&json).ok()?;
        v["card_id"] = serde_json::json!(id);
        Some(v)
    }).collect())
}

/// The user answered (or deliberately dismissed) a card.
#[tauri::command]
pub async fn answer_memory_card(card_id: i64, decision: String) -> Result<bool, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await.map_err(|e| format!("Failed to connect to database: {}", e))?;
    let r = sqlx::query("UPDATE memory_cards SET answered_at = datetime('now'), decision = ? WHERE id = ? AND answered_at IS NULL")
        .bind(&decision).bind(card_id).execute(&pool).await.map_err(|e| format!("Failed to update card: {}", e))?;
    pool.close().await;
    Ok(r.rows_affected() > 0)
}

#[tauri::command]
pub async fn update_memory_link(
    link_id: i32,
    relation_type: Option<String>,
    strength: Option<f32>,
    notes: Option<String>,
) -> Result<serde_json::Value, String> {
    println!("[Rust] update_memory_link called for link_id: {}", link_id);

    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    let result = sqlx::query(
        "UPDATE memory_links
        SET relation_type = COALESCE(?, relation_type),
            confidence = COALESCE(?, confidence),
            notes = COALESCE(?, notes)
        WHERE id = ?"
    )
    .bind(relation_type.as_deref())
    .bind(strength)
    .bind(notes.as_deref())
    .bind(link_id)
    .execute(&pool)
    .await
    .map_err(|e| format!("Failed to update memory link: {}", e))?;

    pool.close().await;

    println!("[Rust] Updated {} link(s)", result.rows_affected());

    Ok(serde_json::json!({
        "success": result.rows_affected() > 0,
        "rows_affected": result.rows_affected()
    }))
}

/// Get the full memory graph for a user (all nodes and edges)
#[tauri::command]
pub async fn get_full_memory_graph(
    user_id: Option<String>,
    namespace: Option<String>,
) -> Result<serde_json::Value, String> {
    println!("[Rust] get_full_memory_graph called - user_id: {:?}, namespace: {:?}", user_id, namespace);

    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    let mut sql = String::from(
        "SELECT id, title, content, namespace, original_text, created_at, temporal_status, entities_detected FROM memories WHERE TRUE"
    );
    if user_id.is_some() { sql.push_str(" AND user_id = ?"); }
    if namespace.is_some() { sql.push_str(" AND namespace = ?"); }

    #[derive(sqlx::FromRow)]
    struct MemoryNode {
        id: i32,
        title: Option<String>,
        content: String,
        namespace: String,
        /// The message the fact came from; facts from one message share it and the graph
        /// draws them as one cluster (2026-10-26).
        original_text: Option<String>,
        created_at: String,
        temporal_status: Option<String>,
        /// The name-finder's raw spans, written at storage on every device.
        entities_detected: Option<String>,
    }

    let mut query = sqlx::query_as::<_, MemoryNode>(&sql);
    if let Some(ref uid) = user_id { query = query.bind(uid); }
    if let Some(ref ns) = namespace { query = query.bind(ns); }

    let memories = query
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("Failed to query memories: {}", e))?;

    let memory_ids: Vec<i32> = memories.iter().map(|m| m.id).collect();

    let links = if memory_ids.is_empty() {
        Vec::new()
    } else {
        let in_clause = memory_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!(
            "SELECT ml.id, ml.source_memory_id, ml.target_memory_id,
                    ml.relation_type, ml.confidence, ml.created_at,
                    ml.notes, ml.created_by
             FROM memory_links ml
             WHERE ml.source_memory_id IN ({}) AND ml.target_memory_id IN ({})",
            in_clause, in_clause
        );
        let mut q = sqlx::query_as::<_, memory::MemoryLink>(&sql);
        for id in &memory_ids { q = q.bind(id); }
        for id in &memory_ids { q = q.bind(id); }
        q.fetch_all(&pool)
            .await
            .map_err(|e| format!("Failed to query memory links: {}", e))?
    };

    // The people, places and things each memory mentions (memory_entities, 0011). The
    // map draws a hub for each one with two or more memories, so a life clusters around
    // Vermont and Alexandra rather than hanging as loose dots (Matt, 2026-11-03).
    let entity_rows: Vec<(i32, String, String, String)> = if memory_ids.is_empty() {
        Vec::new()
    } else {
        let in_clause = memory_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!(
            "SELECT memory_id, name, canonical, kind FROM memory_entities WHERE memory_id IN ({}) ORDER BY id",
            in_clause
        );
        let mut q = sqlx::query_as::<_, (i32, String, String, String)>(&sql);
        for id in &memory_ids { q = q.bind(id); }
        q.fetch_all(&pool).await.map_err(|e| format!("Failed to query memory entities: {}", e))?
    };
    // A memory with no rows in memory_entities (one stored before the pipeline of 2026-10-24
    // wrote them, or one that came by sync or from a backup) carries only the name-finder's raw
    // output in entities_detected, a column that syncs and is backed up (memory_entities is neither).
    let covered: std::collections::HashSet<i32> = entity_rows.iter().map(|r| r.0).collect();
    let mut entity_rows = entity_rows;
    for m in &memories {
        if covered.contains(&m.id) { continue; }
        if let Some(raw) = m.entities_detected.as_deref() {
            for (name, kind) in named_things_from_ner(raw) {
                entity_rows.push((m.id, name.clone(), name.to_lowercase(), kind));
            }
        }
    }
    let mut entities = group_entities(entity_rows);
    // The name-finder misses many plain mentions ("vermont" in lower case, a name mid-
    // sentence), so a thing it has found in two memories is also looked for, as a whole
    // word, in the text of every other memory.
    let texts: Vec<(i32, String)> = memories.iter().map(|m| (m.id, m.content.to_lowercase())).collect();
    widen_by_text(&mut entities, &texts);
    {
        let mut top: Vec<(usize, String)> = entities.iter()
            .map(|e| (e["memory_ids"].as_array().map_or(0, |a| a.len()), e["name"].as_str().unwrap_or("").to_string()))
            .collect();
        top.sort_by(|a, b| b.0.cmp(&a.0));
        let shown: Vec<String> = top.iter().take(12).map(|(n, name)| format!("{} {}", name, n)).collect();
        println!("[Rust] Map hubs: {}", shown.join(", "));
    }

    pool.close().await;

    println!("[Rust] Found {} memories, {} links and {} named things", memories.len(), links.len(), entities.len());

    let nodes: Vec<serde_json::Value> = memories
        .iter()
        .map(|m| serde_json::json!({
            "id": m.id,
            "title": m.title,
            "content": m.content,
            "namespace": m.namespace,
            "original_text": m.original_text,
            "created_at": m.created_at,
            "temporal_status": m.temporal_status
        }))
        .collect();

    let edges: Vec<serde_json::Value> = links
        .iter()
        .map(|l| serde_json::json!({
            "id": l.id,
            "source_memory_id": l.source_memory_id,
            "target_memory_id": l.target_memory_id,
            "relation_type": l.relation_type,
            "confidence": l.confidence
        }))
        .collect();

    Ok(serde_json::json!({
        "memories": nodes,
        "links": edges,
        "entities": entities,
        "memory_count": nodes.len(),
        "link_count": edges.len()
    }))
}

/// One entry per distinct thing (by its canonical name), with the memories that mention
/// it, in first-seen order. The name shown is the first spelling seen.
pub(crate) fn group_entities(rows: Vec<(i32, String, String, String)>) -> Vec<serde_json::Value> {
    let mut order: Vec<String> = Vec::new();
    let mut by_key: std::collections::HashMap<String, (String, String, Vec<i32>)> = std::collections::HashMap::new();
    for (memory_id, name, _canonical, kind) in rows {
        let canonical = map_key(&name);
        if canonical.chars().count() < 3 || is_map_noise(&canonical) { continue; }
        let entry = by_key.entry(canonical.clone()).or_insert_with(|| {
            order.push(canonical.clone());
            (name, kind, Vec::new())
        });
        if !entry.2.contains(&memory_id) { entry.2.push(memory_id); }
    }
    order.into_iter().map(|key| {
        let (name, kind, ids) = by_key.remove(&key).expect("grouped");
        serde_json::json!({ "key": key, "name": name, "kind": kind, "memory_ids": ids })
    }).collect()
}

/// Every entity already in two memories gains the memories whose text contains its key as
/// a whole word. Texts are lower case; the key is the map key (already lower case).
pub(crate) fn widen_by_text(entities: &mut [serde_json::Value], texts: &[(i32, String)]) {
    let is_word = |c: char| c.is_alphanumeric();
    for e in entities.iter_mut() {
        let key = e["key"].as_str().unwrap_or("").to_string();
        let kind = e["kind"].as_str().unwrap_or("thing");
        let mut ids: Vec<i32> = e["memory_ids"].as_array().map(|a| a.iter().filter_map(|v| v.as_i64().map(|n| n as i32)).collect()).unwrap_or_default();
        // Only people, places and organisations: a "thing" is often an ordinary word
        // ("gate", "level", "American") that would gather everything.
        if ids.len() < 2 || key.len() < 4 || kind == "thing" { continue; }
        for (id, text) in texts {
            if ids.contains(id) { continue; }
            let mut from = 0;
            let mut hit = false;
            while let Some(pos) = text[from..].find(&key) {
                let start = from + pos;
                let end = start + key.len();
                let before_ok = start == 0 || !text[..start].chars().next_back().map_or(false, is_word);
                let after_ok = end >= text.len() || !text[end..].chars().next().map_or(false, is_word);
                if before_ok && after_ok { hit = true; break; }
                from = end;
            }
            if hit { ids.push(*id); }
        }
        e["memory_ids"] = serde_json::json!(ids);
    }
}

/// The grouping key for a name on the map: lower case, common Latin accents folded
/// (Avendaño and Avendano are one person), a possessive stripped (Baldur's -> baldur),
/// outer punctuation trimmed.
pub(crate) fn map_key(name: &str) -> String {
    let folded: String = name.trim().chars().flat_map(|c| c.to_lowercase()).map(|c| match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a', 'é' | 'è' | 'ê' | 'ë' => 'e', 'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o', 'ú' | 'ù' | 'û' | 'ü' => 'u', 'ñ' => 'n', 'ç' => 'c', 'ß' => 's',
        '’' | '‘' => '\'', _ => c,
    }).collect();
    let trimmed = folded.trim_matches(|c: char| !c.is_alphanumeric());
    let no_possessive = trimmed.strip_suffix("'s").unwrap_or(trimmed);
    no_possessive.trim_matches(|c: char| !c.is_alphanumeric()).to_string()
}

/// Names the name-finder marks that are not a thing in anyone's life: the speaker and
/// the assistant, honorifics on their own, days, months, the odd pronoun.
pub(crate) fn is_map_noise(key: &str) -> bool {
    const NOISE: &[&str] = &[
        "user", "use", "you", "zynkbot", "mr", "mrs", "ms", "dr", "sir", "the", "and",
        "today", "tomorrow", "yesterday", "tonight", "week", "month", "year",
        "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday",
        "january", "february", "march", "april", "may", "june", "july", "august",
        "september", "october", "november", "december",
    ];
    NOISE.contains(&key)
}

/// Names out of the name-finder's raw spans (`[{"word","label","score","start","end"}]`,
/// labels B-PER/I-PER, B-LOC, B-ORG, B-MISC): a span's pieces are joined into one name
/// ("Dr" + "Harper" -> "Dr Harper"), word-pieces, short tokens and weak scores dropped.
pub(crate) fn named_things_from_ner(raw: &str) -> Vec<(String, String)> {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(raw) else { return Vec::new() };
    let label_of = |it: &serde_json::Value| it.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string();
    // The finder also writes whole names with a bare label ("Elden Ring ", MISC) beside
    // the word pieces; when it has, those are the names, and the pieces are not.
    let whole: Vec<&serde_json::Value> = items.iter()
        .filter(|it| { let l = label_of(it); !l.is_empty() && !l.starts_with("B-") && !l.starts_with("I-") })
        .collect();
    if !whole.is_empty() {
        return whole.into_iter().filter_map(|it| {
            let name = it.get("word").and_then(|v| v.as_str())?.trim();
            let score = it.get("score").and_then(|v| v.as_f64()).unwrap_or(1.0);
            if name.chars().count() < 3 || name.contains("##") || score < 0.6 { return None; }
            let label = label_of(it);
            let kind = if label.contains("PER") { "person" } else if label.contains("LOC") { "place" } else if label.contains("ORG") { "org" } else { "thing" };
            Some((name.to_string(), kind.to_string()))
        }).collect();
    }
    let mut out: Vec<(String, String, i64)> = Vec::new(); // name, kind, end offset
    for it in items {
        let Some(word) = it.get("word").and_then(|v| v.as_str()).map(str::trim) else { continue };
        let label = it.get("label").and_then(|v| v.as_str()).unwrap_or("");
        let score = it.get("score").and_then(|v| v.as_f64()).unwrap_or(1.0);
        let start = it.get("start").and_then(|v| v.as_i64()).unwrap_or(-1);
        let end = it.get("end").and_then(|v| v.as_i64()).unwrap_or(-1);
        if word.is_empty() || word.starts_with("##") || score < 0.6 { continue; }
        let kind = if label.contains("PER") { "person" } else if label.contains("LOC") { "place" } else if label.contains("ORG") { "org" } else { "thing" };
        let continues = label.starts_with("I-")
            && out.last().map_or(false, |(_, k, prev_end)| k == kind && start >= 0 && start - *prev_end <= 1);
        if continues {
            let last = out.last_mut().unwrap();
            if start == last.2 { last.0.push_str(word); } else { last.0.push(' '); last.0.push_str(word); }
            last.2 = end;
        } else {
            out.push((word.to_string(), kind.to_string(), end));
        }
    }
    out.into_iter()
        .filter(|(name, _, _)| name.chars().count() >= 3)
        .map(|(name, kind, _)| (name, kind))
        .collect()
}

#[cfg(test)]
mod graph_tests {
    use super::{group_entities, named_things_from_ner};

    #[test]
    fn name_finder_spans_become_whole_names() {
        let raw = r###"[{"end":2,"label":"B-PER","score":0.63,"start":0,"word":"Dr"},
                      {"end":9,"label":"I-PER","score":0.99,"start":3,"word":"Harper"},
                      {"end":20,"label":"B-LOC","score":0.98,"start":13,"word":"Vermont"},
                      {"end":24,"label":"B-MISC","score":0.3,"start":22,"word":"Ox"},
                      {"end":30,"label":"B-ORG","score":0.9,"start":26,"word":"##ing"}]"###;
        assert_eq!(named_things_from_ner(raw), vec![
            ("Dr Harper".to_string(), "person".to_string()),
            ("Vermont".to_string(), "place".to_string()),
        ]);
        assert!(named_things_from_ner("not json").is_empty());
        // Whole names beside the pieces: the whole names win, the pieces are dropped
        let both = r###"[{"end":3,"label":"B-ORG","score":0.55,"start":0,"word":"Use"},
                       {"end":46,"label":"B-ORG","score":0.89,"start":41,"word":"Elden"},
                       {"end":51,"label":"I-MISC","score":0.51,"start":47,"word":"Ring"},
                       {"end":11,"label":"MISC","score":0.85,"start":0,"word":"Elden Ring "},
                       {"end":20,"label":"LOC","score":0.97,"start":13,"word":"Vermont"}]"###;
        assert_eq!(named_things_from_ner(both), vec![
            ("Elden Ring".to_string(), "thing".to_string()),
            ("Vermont".to_string(), "place".to_string()),
        ]);
    }

    #[test]
    fn a_known_thing_is_found_in_the_text_of_other_memories_as_a_whole_word() {
        let mut ents = vec![
            serde_json::json!({ "key": "vermont", "name": "Vermont", "kind": "place", "memory_ids": [1, 2] }),
            serde_json::json!({ "key": "gate", "name": "Gate", "kind": "thing", "memory_ids": [1, 6] }),
        ];
        let texts = vec![
            (1, "i live in vermont".to_string()),
            (3, "the vermont trip was good".to_string()),
            (4, "vermonters are friendly".to_string()),
            (5, "vermont.".to_string()),
            (6, "baldur's gate".to_string()),
        ];
        super::widen_by_text(&mut ents, &texts);
        assert_eq!(ents[0]["memory_ids"], serde_json::json!([1, 2, 3, 5]), "whole-word mentions join, 'vermonters' does not");
        assert_eq!(ents[1]["memory_ids"], serde_json::json!([1, 6]), "a thing is not widened, only people, places and organisations");
    }

    #[test]
    fn map_keys_fold_accents_and_possessives() {
        assert_eq!(super::map_key("Avendaño"), "avendano");
        assert_eq!(super::map_key("Baldur’s"), "baldur");
        assert_eq!(super::map_key("Baldur's Gate"), "baldur's gate");
        assert_eq!(super::map_key(" Vermont, "), "vermont");
        assert!(super::is_map_noise("user") && super::is_map_noise("mrs") && !super::is_map_noise("marta"));
    }

    #[test]
    fn things_are_grouped_by_canonical_name_with_their_memories() {
        let rows = vec![
            (1, "Vermont".to_string(), "vermont".to_string(), "place".to_string()),
            (2, "vermont".to_string(), "vermont".to_string(), "place".to_string()),
            (2, "Alexandra".to_string(), "alexandra".to_string(), "person".to_string()),
            (2, "Vermont".to_string(), "vermont".to_string(), "place".to_string()),
            (3, "User".to_string(), "user".to_string(), "person".to_string()),
            (3, "September".to_string(), "september".to_string(), "thing".to_string()),
        ];
        let out = group_entities(rows);
        assert_eq!(out.len(), 2, "the speaker and a month are not things on the map");
        assert_eq!(out[0]["name"], "Vermont");
        assert_eq!(out[0]["kind"], "place");
        assert_eq!(out[0]["memory_ids"], serde_json::json!([1, 2]));
        assert_eq!(out[1]["key"], "alexandra");
        assert_eq!(out[1]["memory_ids"], serde_json::json!([2]));
    }
}

/// Delete expired ephemeral memories (HIPAA compliance)
#[tauri::command]
pub async fn cleanup_expired_memories() -> Result<serde_json::Value, String> {
    println!("[Rust] cleanup_expired_memories called");

    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    let result = sqlx::query(
        "DELETE FROM memories
        WHERE is_ephemeral = 1
        AND expires_at IS NOT NULL
        AND expires_at < CURRENT_TIMESTAMP"
    )
    .execute(&pool)
    .await
    .map_err(|e| format!("Failed to cleanup expired memories: {}", e))?;

    pool.close().await;

    let deleted_count = result.rows_affected();
    println!("[Rust] Cleaned up {} expired memories", deleted_count);

    Ok(serde_json::json!({
        "success": true,
        "deleted_count": deleted_count,
        "message": format!("Deleted {} expired ephemeral memories", deleted_count)
    }))
}

/// Pre-check memory for duplicates using hybrid search + pure cosine similarity
#[tauri::command]
pub async fn pre_check_memory(
    content: String,
    user_id: String,
    exclude_memory_id: i32,
) -> Result<serde_json::Value, String> {
    println!("[Rust] 🔍 Smart duplicate check - extracting keywords from input...");

    let content_for_keywords = content.clone();
    let query_entities = tokio::task::spawn_blocking(move || {
        use crate::nlp_enhancer::NLPEnhancer;
        let enhancer = NLPEnhancer::new();
        enhancer.extract_keywords(&content_for_keywords)
    })
    .await
    .map_err(|e| format!("Failed to extract keywords: {}", e))?;

    println!("[Rust] Extracted {} keywords for duplicate check: {:?}", query_entities.len(), query_entities);

    let content_clone = content.clone();
    let query_embedding = tokio::task::spawn_blocking(move || {
        crate::llm::local_embeddings::generate_local_embedding(&content_clone)
    })
    .await
    .map_err(|e| format!("Failed to run embedding task: {}", e))?
    .map_err(|e| format!("Failed to generate embedding: {}", e))?;

    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    let _query_entities_clone = query_entities.clone();
    let query_embedding_clone = query_embedding.clone();

    let similar_memories = memory::hybrid_search(
        &pool,
        query_embedding,
        query_entities,
        &memory::QueryHints::default(),
        Some(&user_id),
        None,
        None,
        10,
    )
    .await
    .map_err(|e| format!("Failed to search for similar memories: {}", e))?;

    let candidates: Vec<crate::memory::Memory> = similar_memories
        .into_iter()
        .filter(|m| m.similarity.unwrap_or(0.0) > memory::RECALL_BAR && m.id != exclude_memory_id)
        .collect();

    println!("[Rust] Found {} candidates (above the search bar) for duplicate check", candidates.len());

    if candidates.is_empty() {
        return Ok(serde_json::json!({
            "has_duplicate": false,
            "has_contradiction": false,
            "count": 0
        }));
    }

    println!("[Rust] 🔍 Checking for duplicates using pure cosine similarity...");
    for candidate in &candidates {
        let candidate_embedding_query = sqlx::query_as::<_, (Vec<u8>,)>(
            "SELECT embedding FROM memories WHERE id = ?"
        )
        .bind(candidate.id)
        .fetch_one(&pool)
        .await;

        if let Ok((candidate_blob,)) = candidate_embedding_query {
            let candidate_embedding_vec = crate::blob_to_f32(&candidate_blob);

            let pure_similarity = crate::llm::local_embeddings::cosine_similarity(
                &query_embedding_clone,
                &candidate_embedding_vec
            );

            let hybrid_score = candidate.similarity.unwrap_or(0.0);
            println!("[Rust]   Memory {} - Pure cosine: {:.3}, Hybrid score: {:.3}",
                     candidate.id, pure_similarity, hybrid_score);

            if hybrid_score > 0.98 || pure_similarity > 0.93 {
                println!("[Rust] 🔄 DUPLICATE DETECTED: Memory {} - Hybrid: {:.1}%, Pure cosine: {:.1}%",
                         candidate.id, hybrid_score * 100.0, pure_similarity * 100.0);
                return Ok(serde_json::json!({
                    "has_duplicate": true,
                    "duplicate_memory_id": candidate.id,
                    "duplicate_content": candidate.content,
                    "duplicate_title": candidate.title,
                    "similarity": pure_similarity,
                    "message": "This memory appears to be a duplicate of an existing memory."
                }));
            }
        }
    }

    println!("[Rust] ✅ No duplicates detected - trusting LLM for contradiction detection");
    Ok(serde_json::json!({
        "has_duplicate": false,
        "has_contradiction": false,
        "message": "No duplicates detected. LLM will handle contradiction detection."
    }))
}

/// Resolve conflict between memories — user chooses which to keep or merge
#[tauri::command]
pub async fn resolve_conflict(
    new_content: String,
    existing_memory_id: i32,
    resolution: String,
    user_id: String,
    explanation: Option<String>,
    new_memory_id: Option<i32>,
) -> Result<serde_json::Value, String> {
    // Accepted for wire-contract parity; resolution paths currently work from
    // existing_memory_id. Do not rename to `_new_content` — see tests/command_contract.rs
    let _ = new_content;
    println!("[Rust] resolve_conflict called - resolution: {}, explanation: {:?}", resolution, explanation);

    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    match resolution.as_str() {
        "memoryA" => {
            println!("[Rust] Resolution: Keep OLD memory #{}, delete new", existing_memory_id);

            if let Some(new_id) = new_memory_id {
                println!("[Rust] Deleting already-stored new memory #{}", new_id);

                let result = sqlx::query("DELETE FROM memories WHERE id = ?")
                    .bind(new_id)
                    .execute(&pool)
                    .await
                    .map_err(|e| format!("Failed to delete new memory: {}", e))?;

                println!("[Rust] ✅ Deleted {} row(s) - new memory discarded", result.rows_affected());
            } else {
                println!("[Rust] ✅ No new memory was stored (conflict detected before storage)");
            }
        }
        "memoryB" => {
            println!("[Rust] Resolution: Keep NEW memory, delete OLD #{}", existing_memory_id);

            // Get content hash BEFORE deletion so we can propagate to peers
            let old_content: Option<String> = sqlx::query_scalar(
                "SELECT content FROM memories WHERE id = ?"
            )
            .bind(existing_memory_id)
            .fetch_optional(&pool)
            .await
            .unwrap_or(None);

            let result = sqlx::query("DELETE FROM memories WHERE id = ?")
                .bind(existing_memory_id)
                .execute(&pool)
                .await
                .map_err(|e| format!("Failed to delete existing memory: {}", e))?;

            println!("[Rust] ✅ Deleted {} row(s) - old memory discarded", result.rows_affected());

            // Propagate deletion to paired peers via ZynkSync
            if result.rows_affected() > 0 {
                if let Some(content) = old_content {
                    use sha2::{Digest, Sha256};
                    let content_hash = format!("{:x}", Sha256::digest(content.as_bytes()));
                    let service = {
                        let g = crate::ZYNKSYNC_SERVICE.lock().await;
                        g.as_ref().cloned()
                    };
                    if let Some(service) = service {
                        // Peers learn of it from the outbox; the tombstone stays local.
                        let _ = service.record_tombstones(&[content_hash]).await;
                    } else {
                        let _ = crate::sync_outbox::record_memory_tombstones_without_service(&[content_hash]).await;
                    }
                }
            }
        }
        "both" => {
            println!("[Rust] Resolution: Keep BOTH memories with explanation");

            let actual_new_memory_id = new_memory_id
                .ok_or_else(|| "New memory ID required for 'both' resolution".to_string())?;

            println!("[Rust] Using already-stored new memory with ID: {}", actual_new_memory_id);

            if let Some(explanation_text) = explanation {
                let explanation_id = memory::insert_memory(
                    &pool,
                    Some("Explanation of conflicting memories"),
                    &explanation_text,
                    Some("user"),
                    None,
                    None,
                    None,
                    None,
                    Some(&user_id),
                    "default",
                    true,
                    false,
                    None,
                    None,
                    None,
                    None,
                )
                .await
                .map_err(|e| format!("Failed to store explanation: {}", e))?;

                println!("[Rust] Stored explanation memory with ID: {}", explanation_id);

                memory::create_memory_link(
                    &pool,
                    explanation_id,
                    actual_new_memory_id,
                    "elaborates",
                    0.95,
                    Some("Explanation elaborates on relationship between conflicting memories"),
                    "user"
                )
                .await
                .map_err(|e| format!("Failed to create explanation->new link: {}", e))?;

                memory::create_memory_link(
                    &pool,
                    explanation_id,
                    existing_memory_id,
                    "elaborates",
                    0.95,
                    Some("Explanation elaborates on relationship between conflicting memories"),
                    "user"
                )
                .await
                .map_err(|e| format!("Failed to create explanation->existing link: {}", e))?;

                println!("[Rust] ✅ Created elaboration links to memories {} and {}", actual_new_memory_id, existing_memory_id);

                sqlx::query("UPDATE memories SET updated_at = datetime('now') WHERE id = ? OR id = ?")
                    .bind(actual_new_memory_id)
                    .bind(existing_memory_id)
                    .execute(&pool)
                    .await
                    .map_err(|e| format!("Failed to update timestamps: {}", e))?;

                println!("[Rust] ✅ Updated timestamps to trigger relationship sync");
            } else {
                memory::create_memory_link(
                    &pool,
                    actual_new_memory_id,
                    existing_memory_id,
                    "elaborates",
                    0.85,
                    Some("User confirmed both memories are correct and related"),
                    "user"
                )
                .await
                .map_err(|e| format!("Failed to create elaborates link: {}", e))?;

                println!("[Rust] ✅ Created elaborates link between memories {} and {}", actual_new_memory_id, existing_memory_id);

                sqlx::query("UPDATE memories SET updated_at = datetime('now') WHERE id = ? OR id = ?")
                    .bind(actual_new_memory_id)
                    .bind(existing_memory_id)
                    .execute(&pool)
                    .await
                    .map_err(|e| format!("Failed to update timestamps: {}", e))?;

                println!("[Rust] ✅ Updated timestamps to trigger relationship sync");
            }
        }
        _ => {
            pool.close().await;
            return Err(format!("Unknown resolution strategy: {}", resolution));
        }
    }

    pool.close().await;

    Ok(serde_json::json!({
        "success": true,
        "resolution": resolution,
        "message": format!("Conflict resolved with strategy: {}", resolution)
    }))
}

/// NEW: Resolve memory conflict (v2) - For refactored flow where memory isn't stored yet
#[tauri::command]
pub async fn resolve_memory_conflict_v2(
    pending_memory_json: String,
    conflicting_memory_id: i32,
    decision: String,
    explanation: Option<String>,
    relationships_json: String,
    user_id: String,
    session_id: String,
) -> Result<serde_json::Value, String> {
    println!("[Rust] resolve_memory_conflict_v2 called - decision: {}, explanation: {:?}", decision, explanation);

    let pending: crate::PendingMemory = serde_json::from_str(&pending_memory_json)
        .map_err(|e| format!("Failed to parse pending memory: {}", e))?;

    let relationships: Vec<crate::RelationshipClassification> = serde_json::from_str(&relationships_json)
        .map_err(|e| format!("Failed to parse relationships: {}", e))?;

    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    match decision.as_str() {
        "keep_old" => {
            println!("[Rust] Resolution: Keep OLD memory #{}, discard new", conflicting_memory_id);
            Ok(serde_json::json!({
                "success": true,
                "action": "kept_old",
                "message": "Kept existing memory, new statement discarded"
            }))
        }

        "keep_new" => {
            // Since 2026-10-23 "keep new" is an update, not a deletion: the old memory is
            // marked replaced and kept as history (out of recall, "REPLACED" in Memory
            // Manager, "Undo replacement" to undo), linked from the new one with
            // "updates". Only the user deletes memories, and only in Memory Manager.
            println!("[Rust] Resolution: Keep NEW memory, OLD #{} becomes history", conflicting_memory_id);

            let new_memory_id = crate::store_pending_memory(&pool, &pending, &user_id, &session_id).await?;

            memory::set_temporal_status(&pool, conflicting_memory_id, Some("superseded"))
                .await
                .map_err(|e| format!("Failed to mark the old memory as replaced: {}", e))?;
            let _ = memory::create_memory_link(
                &pool,
                new_memory_id,
                conflicting_memory_id,
                "updates",
                0.95,
                Some("The user chose the new memory on the conflict card"),
                "user",
            ).await;

            for rel in relationships.iter().filter(|r| r.memory_id != conflicting_memory_id && r.relationship_type != "none") {
                let _ = memory::create_memory_link(
                    &pool,
                    new_memory_id,
                    rel.memory_id,
                    &rel.relationship_type,
                    rel.confidence.unwrap_or(0.75),
                    Some(&rel.reason),
                    "llm",
                ).await;
            }

            println!("[Rust] ✅ Stored new memory #{} and created relationships", new_memory_id);

            Ok(serde_json::json!({
                "success": true,
                "action": "kept_new",
                "new_memory_id": new_memory_id,
                "message": "New memory stored; the old one is kept as history"
            }))
        }

        "not_a_contradiction" => {
            println!("[Rust] Resolution: Not a contradiction — storing new memory, no contradiction link");

            let new_memory_id = crate::store_pending_memory(&pool, &pending, &user_id, &session_id).await?;

            for rel in relationships.iter().filter(|r| r.relationship_type != "contradicts" && r.relationship_type != "none") {
                let _ = memory::create_memory_link(
                    &pool,
                    new_memory_id,
                    rel.memory_id,
                    &rel.relationship_type,
                    rel.confidence.unwrap_or(0.75),
                    Some(&rel.reason),
                    "llm",
                ).await;
            }

            println!("[Rust] ✅ Stored new memory #{} without contradiction link", new_memory_id);

            Ok(serde_json::json!({
                "success": true,
                "action": "not_a_contradiction",
                "new_memory_id": new_memory_id,
                "message": "Both memories kept, contradiction edge removed"
            }))
        }

        "keep_both" => {
            // When the card was the "Is this an update?" form (the local model's "updates"
            // turned into a question, reason "Possibly an update…"), "keep both" means the
            // two are about the same thing and both stand: a "related" link, not a
            // contradiction (2026-10-23).
            let was_update_question = relationships.iter()
                .any(|r| r.memory_id == conflicting_memory_id && r.reason.starts_with("Possibly an update"));
            let link_type = if was_update_question { "related" } else { "contradicts" };
            println!("[Rust] Resolution: keep both memories, linked as {}", link_type);

            let new_memory_id = crate::store_pending_memory(&pool, &pending, &user_id, &session_id).await?;

            memory::create_memory_link(
                &pool,
                new_memory_id,
                conflicting_memory_id,
                link_type,
                0.95,
                Some("user_acknowledged"),
                "user",
            ).await
            .map_err(|e| format!("Failed to create {} link: {}", link_type, e))?;

            println!("[Rust] ✅ Created {} relationship: {} <-> {}", link_type, new_memory_id, conflicting_memory_id);

            for rel in relationships.iter().filter(|r| r.relationship_type != "contradicts" && r.relationship_type != "none") {
                let _ = memory::create_memory_link(
                    &pool,
                    new_memory_id,
                    rel.memory_id,
                    &rel.relationship_type,
                    rel.confidence.unwrap_or(0.75),
                    Some(&rel.reason),
                    "llm",
                ).await;
            }

            Ok(serde_json::json!({
                "success": true,
                "action": "kept_both",
                "new_memory_id": new_memory_id,
                "message": "Both memories stored with contradiction relationship"
            }))
        }

        "both_with_explanation" => {
            println!("[Rust] Resolution: Resolve with explanation");

            let new_memory_id = crate::store_pending_memory(&pool, &pending, &user_id, &session_id).await?;

            memory::create_memory_link(
                &pool,
                new_memory_id,
                conflicting_memory_id,
                "contradicts",
                0.95,
                Some("resolved:explained"),
                "user",
            ).await
            .map_err(|e| format!("Failed to create contradiction link: {}", e))?;

            println!("[Rust] ✅ Created contradicts relationship: {} <-> {}", new_memory_id, conflicting_memory_id);

            if let Some(expl) = explanation {
                if !expl.trim().is_empty() {
                    let expl_clone = expl.clone();
                    let expl_embedding = tokio::task::spawn_blocking(move || {
                        crate::llm::local_embeddings::generate_local_embedding(&expl_clone)
                    }).await
                    .map_err(|e| format!("Failed to generate embedding: {}", e))?
                    .map_err(|e| format!("Failed to generate embedding: {}", e))?;

                    let combined_entities = {
                        let mut seen_words = std::collections::HashSet::new();
                        let mut merged: Vec<serde_json::Value> = Vec::new();
                        for mem_id in [new_memory_id, conflicting_memory_id] {
                            if let Ok(Some(mem)) = memory::get_memory(&pool, mem_id).await {
                                if let Some(serde_json::Value::Array(ents)) = mem.entities_detected {
                                    for ent in ents {
                                        let word = ent.get("word")
                                            .and_then(|w| w.as_str())
                                            .unwrap_or("")
                                            .to_lowercase();
                                        if !word.is_empty() && seen_words.insert(word) {
                                            merged.push(ent);
                                        }
                                    }
                                }
                            }
                        }
                        Some(serde_json::Value::Array(merged))
                    };

                    println!("[Rust] Attempting to store explanation memory: '{}'", expl);
                    let explanation_result = memory::insert_memory(
                        &pool,
                        Some("Resolution of contradictory memories"),
                        &expl,
                        Some("user_explanation"),
                        Some(&session_id),
                        Some(expl_embedding),
                        None, None,
                        Some(&user_id),
                        "personal",
                        true, false,
                        combined_entities, None, None,
                        Some(&expl),
                    ).await;
                    let explanation_id = match explanation_result {
                        Ok(id) => id,
                        Err(e) => {
                            println!("[Rust] ❌ Failed to store explanation memory: {}", e);
                            return Err(format!("Failed to store explanation: {}", e));
                        }
                    };

                    let _ = memory::create_memory_link(&pool, explanation_id, new_memory_id, "resolves", 0.95, Some("Resolves contradiction"), "user").await;
                    let _ = memory::create_memory_link(&pool, explanation_id, conflicting_memory_id, "resolves", 0.95, Some("Resolves contradiction"), "user").await;

                    println!("[Rust] ✅ Stored resolution memory #{} with resolves edges", explanation_id);
                }
            }

            for rel in relationships.iter().filter(|r| r.relationship_type != "contradicts" && r.relationship_type != "none") {
                let _ = memory::create_memory_link(
                    &pool,
                    new_memory_id,
                    rel.memory_id,
                    &rel.relationship_type,
                    rel.confidence.unwrap_or(0.75),
                    Some(&rel.reason),
                    "llm",
                ).await;
            }

            Ok(serde_json::json!({
                "success": true,
                "action": "resolved_with_explanation",
                "new_memory_id": new_memory_id,
                "message": "Both memories stored, contradiction resolved with explanation"
            }))
        }

        _ => Err(format!("Invalid decision: '{}'. Must be one of: keep_old, keep_new, not_a_contradiction, keep_both, both_with_explanation", decision))
    }
}

/// Where a memory came from: the conversation it was made in and, when it can be
/// found, the user message that produced it (Matt, 2026-10-16: "I was looking at a
/// memory and could not remember what the response was").
#[derive(serde::Serialize)]
pub struct MemorySource {
    pub session_id: Option<String>,
    pub session_exists: bool,
    pub session_title: Option<String>,
    pub message_id: Option<i64>,
}

#[tauri::command]
pub async fn find_memory_source(memory_id: i32) -> Result<MemorySource, String> {
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url).await.map_err(|e| e.to_string())?;
    let row: Option<(Option<String>, String, Option<String>)> = sqlx::query_as(
        "SELECT session_id, CAST(created_at AS TEXT), original_text FROM memories WHERE id = ?")
        .bind(memory_id).fetch_optional(&pool).await.map_err(|e| e.to_string())?;
    let Some((session_id, created_at, original_text)) = row else { return Err("Memory not found".into()); };
    let Some(session_id) = session_id.filter(|s| !s.is_empty()) else {
        return Ok(MemorySource { session_id: None, session_exists: false, session_title: None, message_id: None });
    };
    let title: Option<(Option<String>,)> = sqlx::query_as("SELECT title FROM conversation_sessions WHERE session_id = ?")
        .bind(&session_id).fetch_optional(&pool).await.map_err(|e| e.to_string())?;
    let Some((session_title,)) = title else {
        return Ok(MemorySource { session_id: Some(session_id), session_exists: false, session_title: None, message_id: None });
    };
    // The message that produced the memory: the user's words it was extracted from
    // when they were kept verbatim; otherwise the last user message before the memory
    // was written (extraction runs after the reply, so that is the exchange); otherwise
    // the start of the thread.
    let mut message_id: Option<i64> = None;
    if let Some(text) = original_text.as_deref().filter(|t| !t.trim().is_empty()) {
        message_id = sqlx::query_scalar(
            "SELECT id FROM conversation_messages WHERE session_id = ? AND role = 'user' AND content = ? ORDER BY created_at LIMIT 1")
            .bind(&session_id).bind(text).fetch_optional(&pool).await.map_err(|e| e.to_string())?;
    }
    if message_id.is_none() {
        message_id = sqlx::query_scalar(
            "SELECT id FROM conversation_messages WHERE session_id = ? AND role = 'user'
               AND julianday(created_at) <= julianday(?) + 5.0 / 86400.0
             ORDER BY created_at DESC LIMIT 1")
            .bind(&session_id).bind(&created_at).fetch_optional(&pool).await.map_err(|e| e.to_string())?;
    }
    if message_id.is_none() {
        message_id = sqlx::query_scalar(
            "SELECT id FROM conversation_messages WHERE session_id = ? ORDER BY created_at LIMIT 1")
            .bind(&session_id).fetch_optional(&pool).await.map_err(|e| e.to_string())?;
    }
    Ok(MemorySource { session_id: Some(session_id), session_exists: true, session_title, message_id })
}

#[cfg(test)]
mod command_tests {
    //! The Memory Manager's commands, each run against a throwaway database (2026-12-21;
    //! until then no test reached them). A command opens the database by itself through
    //! `crate::db::get_db_url()`, so each test points the app's data folder at a new temp
    //! folder with XDG_DATA_HOME. That variable belongs to the whole process, so a test
    //! holds the chat harness's lock while it runs, and it refuses to go on unless the app
    //! really uses the new folder. The people and what they say are made up.
    use super::*;
    use sqlx::SqlitePool;

    struct Home { dir: std::path::PathBuf, pool: SqlitePool }

    impl Home {
        async fn new() -> Home {
            let dir = std::env::temp_dir().join(format!("zynkbot-memory-commands-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(dir.join("zynkbot")).unwrap();
            std::env::set_var("XDG_DATA_HOME", &dir);
            assert_eq!(crate::db::get_app_data_dir(), dir.join("zynkbot"), "the app is not using the test data folder");
            let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(4)
                .after_connect(|conn, _| Box::pin(async move {
                    sqlx::query("PRAGMA busy_timeout=15000").execute(&mut *conn).await?;
                    Ok(())
                }))
                .connect(&crate::db::get_db_url()).await.expect("open the test database");
            sqlx::migrate!("./migrations").run(&pool).await.expect("migrate the test database");
            Home { dir, pool }
        }

        /// One memory of `user` in `namespace`; `said` is the message it came from.
        async fn add(&self, user: &str, namespace: &str, title: &str, content: &str, said: Option<&str>) -> i32 {
            memory::insert_memory(&self.pool, Some(title), content, Some("conversation"), Some("talk-1"), None, None, None,
                Some(user), namespace, true, false, Some(serde_json::json!([])), None, None, said).await.expect("store a memory")
        }

        async fn run(&self, sql: &str) {
            sqlx::query(sql).execute(&self.pool).await.unwrap_or_else(|e| panic!("{}: {}", sql, e));
        }

        async fn text(&self, sql: &str) -> Option<String> {
            sqlx::query_scalar::<_, Option<String>>(sql).fetch_optional(&self.pool).await
                .unwrap_or_else(|e| panic!("{}: {}", sql, e)).flatten()
        }

        async fn count(&self, sql: &str) -> i64 {
            sqlx::query_scalar::<_, i64>(sql).fetch_one(&self.pool).await.unwrap_or_else(|e| panic!("{}: {}", sql, e))
        }

        async fn column(&self, column: &str, id: i32) -> Option<String> {
            self.text(&format!("SELECT {} FROM memories WHERE id = {}", column, id)).await
        }
    }

    impl Drop for Home {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); }
    }

    fn on_a_new_database<F: std::future::Future<Output = ()>>(f: F) {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(f)
    }

    fn ids(list: &[Memory]) -> Vec<i32> { list.iter().map(|m| m.id).collect() }

    fn s(v: &str) -> Option<String> { Some(v.to_string()) }

    #[test]
    fn the_list_leaves_out_zynkbots_own_memories_and_the_rows_a_kit_keeps() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let dog = home.add("sam", "personal", "Dog", "Sam has a dog named Biscuit", None).await;
            let fences = home.add("sam", "work", "Work", "Sam builds fences", None).await;
            let bike = home.add("alex", "personal", "Bike", "Alex rides a bike to work", None).await;
            let own = home.add("system", "_zynkbot", "About Zynkbot", "Zynkbot keeps memories on the device", None).await;
            // A row a kit keeps (a logged lunch), and beside it a memory in the same
            // namespace that was said in conversation.
            let lunch = home.add("sam", "diet", "Lunch", "Two eggs", None).await;
            home.run(&format!("UPDATE memories SET source_type = 'kit' WHERE id = {}", lunch)).await;
            let sugar = home.add("sam", "diet", "Sugar", "Sam eats no sugar", None).await;

            let all = ids(&list_memories(None, None, None, None, None, None).await.unwrap());
            for id in [dog, fences, bike, sugar] { assert!(all.contains(&id), "memory {} is missing from {:?}", id, all); }
            assert!(!all.contains(&own), "Zynkbot's own memory is listed");
            assert!(!all.contains(&lunch), "a kit's row is listed as a memory");
        });
    }

    #[test]
    fn the_list_is_newest_first_and_each_filter_narrows_it() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let dog = home.add("sam", "personal", "Dog", "Sam has a dog named Biscuit", None).await;
            let fences = home.add("sam", "work", "Work", "Sam builds fences", None).await;
            let dentist = home.add("sam", "personal", "Dentist", "Sam sees the dentist on Friday", None).await;
            let bike = home.add("alex", "personal", "Bike", "Alex rides a bike to work", None).await;
            home.run(&format!("UPDATE memories SET created_at = '2026-03-01 09:00:00' WHERE id = {}", dog)).await;
            home.run(&format!("UPDATE memories SET created_at = '2026-03-02 09:00:00', session_id = 'talk-2' WHERE id = {}", fences)).await;
            home.run(&format!("UPDATE memories SET created_at = '2026-03-03 09:00:00', event_type = 'appointment' WHERE id = {}", dentist)).await;
            home.run(&format!("UPDATE memories SET created_at = '2026-03-04 09:00:00' WHERE id = {}", bike)).await;

            assert_eq!(ids(&list_memories(None, None, None, None, None, None).await.unwrap()), vec![bike, dentist, fences, dog]);
            assert_eq!(ids(&list_memories(s("sam"), None, None, None, None, None).await.unwrap()), vec![dentist, fences, dog]);
            assert_eq!(ids(&list_memories(s("sam"), None, s("personal"), None, None, None).await.unwrap()), vec![dentist, dog]);
            assert_eq!(ids(&list_memories(None, s("talk-2"), None, None, None, None).await.unwrap()), vec![fences]);
            assert_eq!(ids(&list_memories(None, None, None, s("appointment"), None, None).await.unwrap()), vec![dentist]);
            assert_eq!(ids(&list_memories(None, None, None, None, s("2026-03-02"), s("2026-03-03")).await.unwrap()), vec![dentist, fences]);
            assert!(list_memories(s("nobody"), None, None, None, None, None).await.unwrap().is_empty());
        });
    }

    /// The Memory Manager's dates are days on this device's clock (2026-12-23): a memory
    /// said at 8:30 in the evening in New York is found under that day, where the list
    /// shows it. On a machine set to world time the two days are the same.
    #[test]
    fn the_date_filter_goes_by_the_day_on_this_clock() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let walk = home.add("sam", "personal", "Walk", "Sam walked Biscuit by the river", None).await;
            home.run(&format!("UPDATE memories SET created_at = '2026-03-02T01:30:00+00:00' WHERE id = {}", walk)).await;
            let at = chrono::DateTime::parse_from_rfc3339("2026-03-02T01:30:00+00:00").unwrap().with_timezone(&chrono::Utc);
            let day = crate::conversation_engine::stored_day(at);
            let (on, before, after) = (day.to_string(), (day - chrono::Duration::days(1)).to_string(), (day + chrono::Duration::days(1)).to_string());
            assert_eq!(ids(&list_memories(None, None, None, None, s(&on), s(&on)).await.unwrap()), vec![walk]);
            assert!(list_memories(None, None, None, None, s(&after), s(&after)).await.unwrap().is_empty(), "not under the day after");
            assert!(list_memories(None, None, None, None, s(&before), s(&before)).await.unwrap().is_empty(), "nor under the day before");
        });
    }

    #[test]
    fn one_memory_is_read_with_its_fields_and_a_missing_one_is_none() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let dog = home.add("sam", "personal", "Dog", "Sam has a dog named Biscuit", Some("I got a dog, Biscuit")).await;
            let got = get_memory(dog).await.unwrap().expect("the memory is there");
            assert_eq!((got.id, got.title.as_deref(), got.content.as_str(), got.namespace.as_str()),
                       (dog, Some("Dog"), "Sam has a dog named Biscuit", "personal"));
            assert_eq!(got.user_id.as_deref(), Some("sam"));
            assert_eq!(got.original_text.as_deref(), Some("I got a dog, Biscuit"));
            assert!(get_memory(dog + 1000).await.unwrap().is_none());
        });
    }

    #[test]
    fn a_replaced_memory_read_alone_says_it_was_replaced() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let old = home.add("sam", "personal", "Home", "Sam lives in Dover", None).await;
            memory::set_temporal_status(&home.pool, old, Some("superseded")).await.unwrap();
            let listed = list_memories(s("sam"), None, None, None, None, None).await.unwrap();
            assert_eq!(listed[0].temporal_status.as_deref(), Some("superseded"), "the list");
            let got = get_memory(old).await.unwrap().expect("the memory is there");
            assert_eq!(got.temporal_status.as_deref(), Some("superseded"), "the memory read alone");
        });
    }

    #[test]
    fn an_edit_changes_what_is_given_and_leaves_the_rest() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let dog = home.add("sam", "personal", "Dog", "Sam has a dog named Biscuit", Some("I got a dog, Biscuit")).await;

            assert!(update_memory(dog, s("The dog"), None, None).await.unwrap());
            assert_eq!(home.column("title", dog).await.as_deref(), Some("The dog"));
            assert_eq!(home.column("content", dog).await.as_deref(), Some("Sam has a dog named Biscuit"));
            assert_eq!(home.column("namespace", dog).await.as_deref(), Some("personal"));
            assert_eq!(home.column("original_text", dog).await.as_deref(), Some("I got a dog, Biscuit"));

            assert!(update_memory(dog, None, None, s("family")).await.unwrap());
            assert_eq!(home.column("namespace", dog).await.as_deref(), Some("family"));
            assert_eq!(home.column("title", dog).await.as_deref(), Some("The dog"));

            // No such memory: nothing changes, and the command says so.
            assert!(!update_memory(dog + 1000, s("x"), None, None).await.unwrap());

            // Zynkbot's own memories cannot be edited.
            let own = home.add("system", "_zynkbot", "About Zynkbot", "Zynkbot keeps memories on the device", None).await;
            let refused = update_memory(own, s("x"), None, None).await.unwrap_err();
            assert!(refused.contains("Cannot edit system memories"), "{}", refused);
            assert_eq!(home.column("title", own).await.as_deref(), Some("About Zynkbot"));
        });
    }

    #[test]
    fn an_edit_of_the_text_stores_the_new_text_with_a_new_embedding() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let pet = home.add("sam", "personal", "Pet", "Sam has a dog named Biscuit", None).await;
            assert_eq!(home.count(&format!("SELECT COUNT(*) FROM memories WHERE id = {} AND embedding IS NULL", pet)).await, 1);

            assert!(update_memory(pet, None, s("Sam has a cat named Pepper"), None).await.unwrap());
            assert_eq!(home.column("content", pet).await.as_deref(), Some("Sam has a cat named Pepper"));
            assert_eq!(home.column("title", pet).await.as_deref(), Some("Pet"));
            let bytes = home.count(&format!("SELECT COALESCE(length(embedding), 0) FROM memories WHERE id = {}", pet)).await;
            assert!(bytes > 0 && bytes % 4 == 0, "the embedding is {} bytes", bytes);
        });
    }

    #[test]
    fn a_passing_fact_that_is_kept_stays_and_the_cleanup_takes_only_what_ran_out() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let parked = home.add("sam", "personal", "Parking", "Sam parked on level 3", None).await;
            let parcel = home.add("sam", "personal", "Parcel", "A parcel comes on Friday", None).await;
            let code = home.add("sam", "personal", "Gate code", "The gate code is on the fridge", None).await;
            for (id, when) in [(parked, "-1 day"), (parcel, "+1 day"), (code, "-1 day")] {
                home.run(&format!("UPDATE memories SET is_ephemeral = 1, expires_at = datetime('now', '{}') WHERE id = {}", when, id)).await;
            }

            assert!(keep_memory(code).await.unwrap());
            assert_eq!(home.count(&format!("SELECT COUNT(*) FROM memories WHERE id = {} AND is_ephemeral = 0 AND expires_at IS NULL", code)).await, 1);

            let done = cleanup_expired_memories().await.unwrap();
            assert_eq!(done["deleted_count"], 1, "{}", done);
            let left = ids(&list_memories(None, None, None, None, None, None).await.unwrap());
            assert!(!left.contains(&parked), "the fact that ran out is still there");
            assert!(left.contains(&parcel) && left.contains(&code), "{:?}", left);
        });
    }

    #[test]
    fn deleting_a_memory_takes_its_links_with_it_and_records_the_deletion() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let dog = home.add("sam", "personal", "Dog", "Sam has a dog named Biscuit", None).await;
            let vet = home.add("sam", "personal", "Vet", "Biscuit sees the vet in May", None).await;
            create_memory_link(vet, dog, "related".into(), None, None).await.unwrap();

            assert!(delete_memory(dog).await.unwrap());
            assert_eq!(home.count(&format!("SELECT COUNT(*) FROM memories WHERE id = {}", dog)).await, 0);
            assert_eq!(home.count("SELECT COUNT(*) FROM memory_links").await, 0, "a link to the deleted memory is left");
            // The deletion is recorded by the text's fingerprint, so that a sync cannot
            // bring the memory back.
            use sha2::{Digest, Sha256};
            let print = format!("{:x}", Sha256::digest("Sam has a dog named Biscuit".as_bytes()));
            assert_eq!(home.count(&format!("SELECT COUNT(*) FROM deleted_memory_hashes WHERE content_hash = '{}'", print)).await, 1);

            assert!(!delete_memory(dog).await.unwrap(), "a second delete of the same memory claims to have deleted it");

            let own = home.add("system", "_zynkbot", "About Zynkbot", "Zynkbot keeps memories on the device", None).await;
            let refused = delete_memory(own).await.unwrap_err();
            assert!(refused.contains("Cannot delete system memories"), "{}", refused);
            assert_eq!(home.count(&format!("SELECT COUNT(*) FROM memories WHERE id = {}", own)).await, 1);
        });
    }

    #[test]
    fn a_link_is_made_read_from_both_ends_changed_and_removed() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let dog = home.add("sam", "personal", "Dog", "Sam has a dog named Biscuit", None).await;
            let vet = home.add("sam", "personal", "Vet", "Sam has no pets", None).await;

            let made = create_memory_link(vet, dog, "contradicts".into(), None, s("said in May")).await.unwrap();
            assert_eq!(made["success"], true);
            let link = made["link_id"].as_i64().unwrap() as i32;

            let from_vet = get_memory_links(vet).await.unwrap();
            assert_eq!(from_vet["count"], 1);
            assert_eq!(from_vet["links"][0]["related_memory"]["id"], dog);
            assert_eq!(from_vet["links"][0]["related_memory"]["title"], "Dog");
            assert_eq!(from_vet["links"][0]["relation_type"], "contradicts");
            assert_eq!(from_vet["links"][0]["created_by"], "user");
            let confidence = from_vet["links"][0]["confidence"].as_f64().unwrap();
            assert!((confidence - 0.8).abs() < 0.001, "a link made with no confidence given has {}", confidence);
            let from_dog = get_memory_links(dog).await.unwrap();
            assert_eq!(from_dog["links"][0]["related_memory"]["id"], vet, "read from the other end, the link shows the first memory");

            assert_eq!(get_memory_contradictions(dog).await.unwrap()["count"], 1);
            let near = get_memory_graph(vet, None).await.unwrap();
            assert_eq!((&near["depth"], &near["count"]), (&serde_json::json!(1), &serde_json::json!(1)), "{}", near);
            assert_eq!(near["nodes"][0]["memory_id"], dog);

            let changed = update_memory_link(link, s("related"), Some(0.5), None).await.unwrap();
            assert_eq!(changed["success"], true);
            assert_eq!(get_memory_contradictions(dog).await.unwrap()["count"], 0);
            assert_eq!(home.text(&format!("SELECT notes FROM memory_links WHERE id = {}", link)).await.as_deref(), Some("said in May"));

            // A kind of link the app does not store is refused.
            let refused = create_memory_link(vet, dog, "supports".into(), None, None).await.unwrap_err();
            assert!(refused.contains("Invalid relation_type"), "{}", refused);

            assert_eq!(delete_memory_link(link).await.unwrap()["success"], true);
            assert_eq!(delete_memory_link(link).await.unwrap()["success"], false);
            assert_eq!(get_memory_links(vet).await.unwrap()["count"], 0);
        });
    }

    /// Two stored memories that contradict each other, as the on-device model's card finds them.
    async fn pair(home: &Home, n: usize) -> (i32, i32) {
        let old = home.add("sam", "personal", "Home", &format!("Sam lives in Dover ({})", n), None).await;
        let new = home.add("sam", "personal", "Home", &format!("Sam lives in Salem ({})", n), None).await;
        memory::create_memory_link(&home.pool, new, old, "contradicts", 0.9, None, "system").await.unwrap();
        (new, old)
    }

    fn links_between(a: i32, b: i32) -> String {
        format!("SELECT COUNT(*) FROM memory_links WHERE (source_memory_id = {a} AND target_memory_id = {b}) OR (source_memory_id = {b} AND target_memory_id = {a})")
    }

    async fn choose(new: i32, old: i32, decision: &str, explanation: Option<&str>) -> Result<serde_json::Value, String> {
        resolve_stored_conflict(new, old, decision.to_string(), explanation.map(str::to_string), "sam".into(), "talk-1".into()).await
    }

    #[test]
    fn a_card_about_two_stored_memories_does_what_was_chosen() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;

            // The new one is right: the old one becomes history, linked "updates".
            let (new, old) = pair(&home, 1).await;
            assert_eq!(choose(new, old, "keep_new", None).await.unwrap()["action"], "kept_new");
            assert_eq!(home.column("temporal_status", old).await.as_deref(), Some("superseded"));
            assert_eq!(home.count(&links_between(new, old)).await, 1);
            assert_eq!(home.text(&format!("SELECT relation_type FROM memory_links WHERE source_memory_id = {} AND target_memory_id = {}", new, old)).await.as_deref(), Some("updates"));
            // "Undo replacement" in the Memory Manager makes the old one current again.
            assert!(restore_memory(old).await.unwrap());
            assert_eq!(home.column("temporal_status", old).await, None);
            assert_eq!(home.count(&links_between(new, old)).await, 0);

            // The old one is right: the new one is deleted.
            let (new, old) = pair(&home, 2).await;
            assert_eq!(choose(new, old, "keep_old", None).await.unwrap()["action"], "kept_old");
            assert_eq!(home.count(&format!("SELECT COUNT(*) FROM memories WHERE id = {}", new)).await, 0);
            assert_eq!(home.count(&format!("SELECT COUNT(*) FROM memories WHERE id = {}", old)).await, 1);

            // Not a contradiction: both stay, with no link between them.
            let (new, old) = pair(&home, 3).await;
            assert_eq!(choose(new, old, "not_a_contradiction", None).await.unwrap()["action"], "not_a_contradiction");
            assert_eq!(home.count(&links_between(new, old)).await, 0);
            assert_eq!(home.count(&format!("SELECT COUNT(*) FROM memories WHERE id IN ({}, {})", new, old)).await, 2);

            // Keep both: the link stays as it was.
            let (new, old) = pair(&home, 4).await;
            assert_eq!(choose(new, old, "keep_both", None).await.unwrap()["action"], "kept_both");
            assert_eq!(home.text(&format!("SELECT relation_type FROM memory_links WHERE source_memory_id = {}", new)).await.as_deref(), Some("contradicts"));

            // Keep both, as related: the link is renamed.
            let (new, old) = pair(&home, 5).await;
            assert_eq!(choose(new, old, "keep_both_related", None).await.unwrap()["action"], "kept_both_related");
            assert_eq!(home.text(&format!("SELECT relation_type FROM memory_links WHERE source_memory_id = {}", new)).await.as_deref(), Some("related"));

            // An explanation left empty stores nothing.
            let (new, old) = pair(&home, 6).await;
            let before = home.count("SELECT COUNT(*) FROM memories").await;
            assert_eq!(choose(new, old, "both_with_explanation", Some("   ")).await.unwrap()["action"], "kept_both");
            assert_eq!(home.count("SELECT COUNT(*) FROM memories").await, before);

            // A choice the app does not know is an error, not a silent success.
            let refused = choose(new, old, "merge", None).await.unwrap_err();
            assert!(refused.contains("Unknown decision"), "{}", refused);
        });
    }

    #[test]
    fn an_explanation_for_two_memories_is_stored_and_linked_to_both() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let (new, old) = pair(&home, 1).await;
            let done = choose(new, old, "both_with_explanation", Some("Sam moved in June")).await.unwrap();
            assert_eq!(done["action"], "both_with_explanation");
            let explanation = done["explanation_id"].as_i64().unwrap() as i32;
            assert_eq!(home.column("content", explanation).await.as_deref(), Some("Sam moved in June"));
            assert_eq!(home.column("source_type", explanation).await.as_deref(), Some("user_explanation"));
            assert_eq!(home.column("user_id", explanation).await.as_deref(), Some("sam"));
            assert_eq!(home.count(&format!(
                "SELECT COUNT(*) FROM memory_links WHERE source_memory_id = {} AND relation_type = 'resolves' AND target_memory_id IN ({}, {})",
                explanation, new, old)).await, 2);
            assert_eq!(home.count(&links_between(new, old)).await, 1, "the two memories keep their own link");
        });
    }

    #[test]
    fn the_words_you_said_change_for_every_fact_that_came_from_that_message() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let said = "I got a dog and I build fences now";
            let dog = home.add("sam", "personal", "Dog", "Sam has a dog", Some(said)).await;
            let work = home.add("sam", "work", "Work", "Sam builds fences", Some(said)).await;
            let bike = home.add("sam", "personal", "Bike", "Sam has a bike", Some("I have a bike")).await;
            let other = home.add("alex", "personal", "Dog", "Alex has a dog", Some(said)).await;

            assert_eq!(update_memory_original_text(dog, "  I got a dog and I build decks now  ".into()).await.unwrap(), 2);
            for id in [dog, work] {
                assert_eq!(home.column("original_text", id).await.as_deref(), Some("I got a dog and I build decks now"));
            }
            assert_eq!(home.column("original_text", bike).await.as_deref(), Some("I have a bike"));
            assert_eq!(home.column("original_text", other).await.as_deref(), Some(said), "another person's memory was changed");

            // Emptied, the words are taken off that one memory.
            assert_eq!(update_memory_original_text(bike, "   ".into()).await.unwrap(), 1);
            assert_eq!(home.column("original_text", bike).await, None);

            assert_eq!(update_memory_original_text(bike + 1000, "x".into()).await.unwrap_err(), "Memory not found");
            let own = home.add("system", "_zynkbot", "About Zynkbot", "Zynkbot keeps memories on the device", Some("x")).await;
            assert_eq!(update_memory_original_text(own, "y".into()).await.unwrap_err(), "Cannot edit system memories.");
            assert_eq!(home.column("original_text", own).await.as_deref(), Some("x"));
        });
    }

    #[test]
    fn a_card_waits_until_it_is_answered_and_is_answered_once() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            for (user, payload) in [
                ("sam", r#"{"kind":"contradiction","new_memory_id":1}"#),
                ("sam", "not json"),
                ("sam", r#"{"kind":"update","new_memory_id":2}"#),
                ("alex", r#"{"kind":"contradiction","new_memory_id":3}"#),
            ] {
                sqlx::query("INSERT INTO memory_cards (user_id, payload_json) VALUES (?, ?)")
                    .bind(user).bind(payload).execute(&home.pool).await.unwrap();
            }

            let waiting = list_pending_memory_cards("sam".into()).await.unwrap();
            assert_eq!(waiting.len(), 2, "a card that cannot be read is passed over: {:?}", waiting);
            assert_eq!((&waiting[0]["kind"], &waiting[1]["kind"]), (&serde_json::json!("contradiction"), &serde_json::json!("update")));
            let first = waiting[0]["card_id"].as_i64().unwrap();

            assert!(answer_memory_card(first, "keep_new".into()).await.unwrap());
            assert!(!answer_memory_card(first, "keep_old".into()).await.unwrap(), "a card was answered twice");
            assert_eq!(home.text(&format!("SELECT decision FROM memory_cards WHERE id = {}", first)).await.as_deref(), Some("keep_new"));

            let waiting = list_pending_memory_cards("sam".into()).await.unwrap();
            assert_eq!(waiting.len(), 1);
            assert_eq!(waiting[0]["kind"], "update");
            assert_eq!(list_pending_memory_cards("alex".into()).await.unwrap().len(), 1);
        });
    }

    #[test]
    fn namespaces_are_counted_for_one_person_without_the_rows_a_kit_keeps() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            home.add("sam", "personal", "Dog", "Sam has a dog named Biscuit", None).await;
            home.add("sam", "personal", "Bike", "Sam has a bike", None).await;
            home.add("sam", "work", "Work", "Sam builds fences", None).await;
            home.add("alex", "personal", "Bike", "Alex rides a bike to work", None).await;
            let lunch = home.add("sam", "diet", "Lunch", "Two eggs", None).await;
            home.run(&format!("UPDATE memories SET source_type = 'kit' WHERE id = {}", lunch)).await;

            let sams = get_namespaces(s("sam")).await.unwrap();
            assert_eq!(sams["total"], 2, "{}", sams);
            assert_eq!(sams["namespaces"][0], serde_json::json!({"namespace": "personal", "count": 2}));
            assert_eq!(sams["namespaces"][1], serde_json::json!({"namespace": "work", "count": 1}));
            let everyone = get_namespaces(None).await.unwrap();
            assert_eq!(everyone["namespaces"][0], serde_json::json!({"namespace": "personal", "count": 3}));
        });
    }

    #[test]
    fn a_memorys_source_is_its_conversation_and_the_message_it_came_from() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;

            // A memory made outside any conversation.
            let loose = home.add("sam", "personal", "Bike", "Sam has a bike", None).await;
            home.run(&format!("UPDATE memories SET session_id = NULL WHERE id = {}", loose)).await;
            let source = find_memory_source(loose).await.unwrap();
            assert!(source.session_id.is_none() && !source.session_exists && source.message_id.is_none());

            // A memory whose conversation is no longer there.
            let orphan = home.add("sam", "personal", "Car", "Sam drives a truck", None).await;
            let source = find_memory_source(orphan).await.unwrap();
            assert_eq!(source.session_id.as_deref(), Some("talk-1"));
            assert!(!source.session_exists && source.message_id.is_none());

            home.run("INSERT INTO conversation_sessions (session_id, user_id, title) VALUES ('talk-2', 'sam', 'Fence plans')").await;
            for (role, text, at) in [
                ("user", "I got a dog, Biscuit", "2026-03-01 09:00:00"),
                ("assistant", "Congratulations!", "2026-03-01 09:00:05"),
                ("user", "The fence needs forty posts", "2026-03-01 09:10:00"),
            ] {
                sqlx::query("INSERT INTO conversation_messages (session_id, user_id, role, content, created_at) VALUES ('talk-2', 'sam', ?, ?, ?)")
                    .bind(role).bind(text).bind(at).execute(&home.pool).await.unwrap();
            }
            let first = home.count("SELECT id FROM conversation_messages WHERE content = 'I got a dog, Biscuit'").await;
            let last = home.count("SELECT id FROM conversation_messages WHERE content = 'The fence needs forty posts'").await;

            // The message with the same words, even when the memory was written later.
            let dog = home.add("sam", "personal", "Dog", "Sam has a dog named Biscuit", Some("I got a dog, Biscuit")).await;
            home.run(&format!("UPDATE memories SET session_id = 'talk-2', created_at = '2026-03-01 09:10:30' WHERE id = {}", dog)).await;
            let source = find_memory_source(dog).await.unwrap();
            assert!(source.session_exists);
            assert_eq!(source.session_title.as_deref(), Some("Fence plans"));
            assert_eq!(source.message_id, Some(first));

            // Words that match no message: the last thing the person said before the
            // memory was written.
            let posts = home.add("sam", "work", "Posts", "The fence needs forty posts", Some("reworded since")).await;
            home.run(&format!("UPDATE memories SET session_id = 'talk-2', created_at = '2026-03-01 09:10:03' WHERE id = {}", posts)).await;
            assert_eq!(find_memory_source(posts).await.unwrap().message_id, Some(last));

            // Written before anything was said: the start of the conversation.
            let early = home.add("sam", "work", "Plan", "Sam plans a fence", None).await;
            home.run(&format!("UPDATE memories SET session_id = 'talk-2', created_at = '2026-02-28 08:00:00' WHERE id = {}", early)).await;
            assert_eq!(find_memory_source(early).await.unwrap().message_id, Some(first));

            assert_eq!(find_memory_source(early + 1000).await.err().as_deref(), Some("Memory not found"));
        });
    }

    #[test]
    fn the_whole_map_holds_one_persons_memories_and_the_links_among_them() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let dog = home.add("sam", "personal", "Dog", "Sam walks Biscuit in Dover", Some("I walk Biscuit in Dover")).await;
            let vet = home.add("sam", "personal", "Vet", "Biscuit sees the vet in Dover", None).await;
            let bike = home.add("alex", "personal", "Bike", "Alex rides a bike to work", None).await;
            memory::create_memory_link(&home.pool, vet, dog, "related", 0.7, None, "system").await.unwrap();
            memory::create_memory_link(&home.pool, bike, dog, "related", 0.7, None, "system").await.unwrap();
            memory::set_temporal_status(&home.pool, vet, Some("superseded")).await.unwrap();

            let map = get_full_memory_graph(s("sam"), None).await.unwrap();
            assert_eq!(map["memory_count"], 2, "{}", map);
            assert_eq!(map["link_count"], 1, "a link to another person's memory is no part of this person's map");
            let node = |id: i32| map["memories"].as_array().unwrap().iter().find(|m| m["id"] == id).cloned().unwrap();
            assert_eq!(node(dog)["original_text"], "I walk Biscuit in Dover");
            assert_eq!(node(vet)["temporal_status"], "superseded");

            let everyone = get_full_memory_graph(None, None).await.unwrap();
            assert_eq!((&everyone["memory_count"], &everyone["link_count"]), (&serde_json::json!(3), &serde_json::json!(2)));
            let work = get_full_memory_graph(s("sam"), s("work")).await.unwrap();
            assert_eq!((&work["memory_count"], &work["link_count"]), (&serde_json::json!(0), &serde_json::json!(0)));
        });
    }

    /// A memory that waits for the card's answer, as the screen hands it back.
    fn waiting(content: &str) -> String {
        serde_json::json!({ "content": content, "title": "Home", "embedding": vec![0.0f32; 384], "original_text": content }).to_string()
    }

    /// What the model said of the new memory's relations to stored ones.
    fn relations(list: &[(i32, &str, &str)]) -> String {
        serde_json::Value::Array(list.iter().map(|(id, kind, reason)| serde_json::json!({
            "memory_id": id, "relationship_type": kind, "reason": reason, "confidence": 0.9
        })).collect()).to_string()
    }

    /// The card's answer when the new memory is not stored yet (a cloud model is in use).
    async fn answer(new_text: &str, old: i32, decision: &str, explanation: Option<&str>, relations: String) -> Result<serde_json::Value, String> {
        resolve_memory_conflict_v2(waiting(new_text), old, decision.to_string(), explanation.map(str::to_string),
            relations, "sam".into(), "talk-1".into()).await
    }

    fn link_kind(from: i32, to: i32) -> String {
        format!("SELECT relation_type FROM memory_links WHERE source_memory_id = {} AND target_memory_id = {}", from, to)
    }

    fn stored(done: &serde_json::Value) -> i32 {
        done["new_memory_id"].as_i64().unwrap_or_else(|| panic!("no new memory in {}", done)) as i32
    }

    #[test]
    fn the_card_for_a_memory_not_yet_stored_does_what_was_chosen() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let dover = home.add("sam", "personal", "Home", "Sam lives in Dover", None).await;
            let job = home.add("sam", "work", "Work", "Sam builds fences in Dover", None).await;
            let all = "SELECT COUNT(*) FROM memories";
            let two_towns = || relations(&[(dover, "contradicts", "two towns")]);

            // The old one is right: the new statement is not stored at all.
            let before = home.count(all).await;
            let done = answer("Sam lives in Salem", dover, "keep_old", None, two_towns()).await.unwrap();
            assert_eq!(done["action"], "kept_old");
            assert_eq!(home.count(all).await, before);

            // Not a contradiction: the new one is stored with no link to the old one, and
            // with the other link the model found. A relation of the kind "none" makes no link.
            let done = answer("Sam has a cabin in Salem", dover, "not_a_contradiction", None,
                relations(&[(dover, "contradicts", "two towns"), (job, "related", "the same person's places"), (dover, "none", "")])).await.unwrap();
            assert_eq!(done["action"], "not_a_contradiction");
            let cabin = stored(&done);
            assert_eq!(home.column("content", cabin).await.as_deref(), Some("Sam has a cabin in Salem"));
            assert_eq!(home.column("user_id", cabin).await.as_deref(), Some("sam"));
            assert_eq!(home.column("original_text", cabin).await.as_deref(), Some("Sam has a cabin in Salem"));
            assert_eq!(home.text(&link_kind(cabin, dover)).await, None);
            assert_eq!(home.text(&link_kind(cabin, job)).await.as_deref(), Some("related"));
            assert_eq!(home.count(&format!("SELECT COUNT(*) FROM memory_links WHERE source_memory_id = {}", cabin)).await, 1);

            // Keep both: stored, and linked as a contradiction the person has seen.
            let done = answer("Sam lives in Salem in winter", dover, "keep_both", None, two_towns()).await.unwrap();
            assert_eq!(done["action"], "kept_both");
            let winter = stored(&done);
            assert_eq!(home.text(&link_kind(winter, dover)).await.as_deref(), Some("contradicts"));
            assert_eq!(home.text(&format!("SELECT notes FROM memory_links WHERE source_memory_id = {}", winter)).await.as_deref(), Some("user_acknowledged"));

            // Keep both on the "Is this an update?" form: the two are linked as related.
            let done = answer("Sam rents a room in Salem", dover, "keep_both", None,
                relations(&[(dover, "contradicts", "Possibly an update: a newer home")])).await.unwrap();
            let room = stored(&done);
            assert_eq!(home.text(&link_kind(room, dover)).await.as_deref(), Some("related"));
            assert_eq!(home.count(&format!("SELECT COUNT(*) FROM memory_links WHERE source_memory_id = {}", room)).await, 1);

            // The new one is right: it is stored, and the old one becomes history.
            let done = answer("Sam lives in Salem", dover, "keep_new", None,
                relations(&[(dover, "contradicts", "two towns"), (job, "related", "the same person's places")])).await.unwrap();
            assert_eq!(done["action"], "kept_new");
            let salem = stored(&done);
            assert_eq!(home.column("temporal_status", dover).await.as_deref(), Some("superseded"));
            assert_eq!(home.text(&link_kind(salem, dover)).await.as_deref(), Some("updates"));
            assert_eq!(home.text(&link_kind(salem, job)).await.as_deref(), Some("related"));
            assert_eq!(home.column("temporal_status", salem).await, None);

            // A choice the app does not know, and a memory it cannot read, are errors.
            let before = home.count(all).await;
            let refused = answer("Sam lives in Salem", dover, "merge", None, two_towns()).await.unwrap_err();
            assert!(refused.contains("Invalid decision"), "{}", refused);
            let refused = resolve_memory_conflict_v2("not json".into(), dover, "keep_both".into(), None, two_towns(), "sam".into(), "talk-1".into()).await.unwrap_err();
            assert!(refused.contains("Failed to parse pending memory"), "{}", refused);
            assert_eq!(home.count(all).await, before, "a refused answer stored something");
        });
    }

    #[test]
    fn the_card_for_a_memory_not_yet_stored_keeps_an_explanation_linked_to_both() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let dover = home.add("sam", "personal", "Home", "Sam lives in Dover", None).await;

            let done = answer("Sam lives in Salem", dover, "both_with_explanation", Some("Sam moved in June"),
                relations(&[(dover, "contradicts", "two towns")])).await.unwrap();
            assert_eq!(done["action"], "resolved_with_explanation");
            let salem = stored(&done);
            assert_eq!(home.text(&link_kind(salem, dover)).await.as_deref(), Some("contradicts"));
            let explanation = home.count("SELECT id FROM memories WHERE source_type = 'user_explanation'").await as i32;
            assert_eq!(home.column("content", explanation).await.as_deref(), Some("Sam moved in June"));
            assert_eq!(home.count(&format!(
                "SELECT COUNT(*) FROM memory_links WHERE source_memory_id = {} AND relation_type = 'resolves' AND target_memory_id IN ({}, {})",
                explanation, salem, dover)).await, 2);

            // With the box left empty the two are stored and linked, and nothing more.
            let before = home.count("SELECT COUNT(*) FROM memories").await;
            let done = answer("Sam lives in Salem in winter", dover, "both_with_explanation", Some("  "),
                relations(&[(dover, "contradicts", "two towns")])).await.unwrap();
            assert_eq!(home.text(&link_kind(stored(&done), dover)).await.as_deref(), Some("contradicts"));
            assert_eq!(home.count("SELECT COUNT(*) FROM memories").await, before + 1);
        });
    }
}
