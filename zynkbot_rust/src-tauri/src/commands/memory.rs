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
    if date_from.is_some() { sql.push_str(" AND date(created_at) >= ?"); }
    if date_to.is_some() { sql.push_str(" AND date(created_at) <= ?"); }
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
                updated_at = CURRENT_TIMESTAMP
            WHERE id = ?"
        )
        .bind(title.as_deref())
        .bind(content.as_deref())
        .bind(content.as_deref())
        .bind(namespace.as_deref())
        .bind(&emb)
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
            entities_detected, original_text,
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
    // Memories the enrich job has not reached carry only the name-finder's raw output in
    // entities_detected, a column that syncs and is backed up (memory_entities is neither).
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
        .filter(|m| m.similarity.unwrap_or(0.0) > 0.35 && m.id != exclude_memory_id)
        .collect();

    println!("[Rust] Found {} candidates (>35%) for duplicate check", candidates.len());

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
