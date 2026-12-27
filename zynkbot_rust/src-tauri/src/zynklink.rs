#![allow(dead_code)]

/// ZynkLink - Device-to-Device File Sharing
///
/// Pure Rust implementation of file sharing between paired Zynkbot devices
///
/// Features:
/// - Share local directories with other devices
/// - Browse and download files from paired devices
/// - Directory scanning and indexing
/// - HTTP-based file serving
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use chrono::{DateTime, Utc};
use tokio::fs;
use once_cell::sync::Lazy;
use std::collections::HashSet;
use tokio::sync::Mutex;

/// In-memory set of paused linked device IDs (session-only, clears on restart).
static PAUSED_LINKS: Lazy<Mutex<HashSet<String>>> =
    Lazy::new(|| Mutex::new(HashSet::new()));

pub async fn set_link_paused(device_id: &str, paused: bool) {
    let mut set = PAUSED_LINKS.lock().await;
    if paused {
        set.insert(device_id.to_string());
    } else {
        set.remove(device_id);
    }
}

pub async fn is_link_paused(device_id: &str) -> bool {
    PAUSED_LINKS.lock().await.contains(device_id)
}

/// Represents a shared directory
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct SharedDirectory {
    pub id: i32,
    pub device_id: String,
    pub local_path: String,
    pub share_name: String,
    pub is_readable: bool,
    pub is_writable: bool,
    pub created_at: DateTime<Utc>,
}

/// Represents a file in a shared directory
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct SharedFile {
    pub id: i32,
    pub share_id: i32,
    pub relative_path: String,
    pub file_size: i64,
    pub last_modified: DateTime<Utc>,
    pub indexed_at: DateTime<Utc>,
}

/// Request to share a new directory
#[derive(Debug, Deserialize)]
pub struct ShareDirectoryRequest {
    pub local_path: String,
    pub share_name: String,
    pub is_readable: bool,
    pub is_writable: bool,
}

/// Response when sharing a directory
#[derive(Debug, Serialize)]
pub struct ShareDirectoryResponse {
    pub success: bool,
    pub share_id: Option<i32>,
    pub error: Option<String>,
}

/// Request to scan a directory for files
#[derive(Debug, Deserialize)]
pub struct ScanDirectoryRequest {
    pub max_files: Option<usize>,
}

/// Response with list of files
#[derive(Debug, Serialize)]
pub struct ListFilesResponse {
    pub files: Vec<SharedFile>,
}

/// Response with list of shared directories
#[derive(Debug, Serialize)]
pub struct ListDirectoriesResponse {
    pub shared_directories: Vec<SharedDirectory>,
}

/// Share a local directory
pub async fn share_directory(
    pool: &SqlitePool,
    device_id: &str,
    request: ShareDirectoryRequest,
) -> Result<ShareDirectoryResponse, String> {
    // Verify directory exists and is accessible
    let path = Path::new(&request.local_path);
    if !path.exists() {
        return Ok(ShareDirectoryResponse {
            success: false,
            share_id: None,
            error: Some("Directory does not exist".to_string()),
        });
    }

    if !path.is_dir() {
        return Ok(ShareDirectoryResponse {
            success: false,
            share_id: None,
            error: Some("Path is not a directory".to_string()),
        });
    }

    // Insert into database or update if already exists
    let result = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO zynk_linked_directories (device_id, local_path, share_name, is_readable, is_writable, created_at)
         VALUES (?, ?, ?, ?, ?, datetime('now'))
         ON CONFLICT (device_id, local_path)
         DO UPDATE SET
             share_name = EXCLUDED.share_name,
             is_readable = EXCLUDED.is_readable,
             is_writable = EXCLUDED.is_writable,
             updated_at = datetime('now')
         RETURNING id"
    )
    .bind(device_id)
    .bind(&request.local_path)
    .bind(&request.share_name)
    .bind(request.is_readable)
    .bind(request.is_writable)
    .fetch_one(pool)
    .await
    .map_err(|e| format!("Failed to share directory: {}", e))?;

    Ok(ShareDirectoryResponse {
        success: true,
        share_id: Some(result.0),
        error: None,
    })
}

/// Unshare a directory
pub async fn unshare_directory(
    pool: &SqlitePool,
    device_id: &str,
    share_id: i32,
) -> Result<serde_json::Value, String> {
    // First delete all file entries
    sqlx::query("DELETE FROM zynk_file_manifest WHERE shared_directory_id = ?")
        .bind(share_id)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to delete file entries: {}", e))?;

    // Delete the share (only if owned by this device)
    let result = sqlx::query(
        "DELETE FROM zynk_linked_directories WHERE id = ? AND device_id = ?"
    )
    .bind(share_id)
    .bind(device_id)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to unshare directory: {}", e))?;

    if result.rows_affected() == 0 {
        return Err("Share not found or not owned by this device".to_string());
    }

    Ok(serde_json::json!({
        "success": true
    }))
}

/// List directories shared by this device
pub async fn list_my_shared_directories(
    pool: &SqlitePool,
    device_id: &str,
) -> Result<ListDirectoriesResponse, String> {
    let directories = sqlx::query_as::<_, SharedDirectory>(
        "SELECT id, device_id, local_path, share_name, is_readable, is_writable, created_at
         FROM zynk_linked_directories
         WHERE device_id = ?
         ORDER BY created_at DESC"
    )
    .bind(device_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to list shared directories: {}", e))?;

    Ok(ListDirectoriesResponse {
        shared_directories: directories,
    })
}

/// List directories shared by ZynkLink paired users (remote directories)
pub async fn list_remote_directories(
    pool: &SqlitePool,
    current_user_id: &str,
) -> Result<ListDirectoriesResponse, String> {
    // Get all device IDs from ZynkLink paired users
    let paired_device_ids = sqlx::query_as::<_, (String,)>(
        "SELECT
            CASE WHEN user1_id = ? THEN device2_id ELSE device1_id END as device_id
         FROM zynklink_pairings
         WHERE (user1_id = ? OR user2_id = ?) AND is_active = 1"
    )
    .bind(current_user_id)
    .bind(current_user_id)
    .bind(current_user_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to get ZynkLink paired devices: {}", e))?;

    if paired_device_ids.is_empty() {
        return Ok(ListDirectoriesResponse {
            shared_directories: vec![],
        });
    }

    // Get shared directories from ZynkLink paired devices
    let device_ids: Vec<String> = paired_device_ids.into_iter().map(|r| r.0).collect();

    let directories = if device_ids.is_empty() {
        vec![]
    } else {
        let in_clause = device_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!(
            "SELECT id, device_id, local_path, share_name, is_readable, is_writable, created_at
             FROM zynk_linked_directories
             WHERE device_id IN ({}) ORDER BY created_at DESC",
            in_clause
        );
        let mut q = sqlx::query_as::<_, SharedDirectory>(&sql);
        for id in &device_ids { q = q.bind(id); }
        q.fetch_all(pool).await.map_err(|e| format!("Failed to list remote directories: {}", e))?
    };

    Ok(ListDirectoriesResponse {
        shared_directories: directories,
    })
}

/// Scan a directory and index all files.
/// Collects all file records into memory first, then atomically clears and
/// replaces the manifest — so a failed scan never leaves the manifest empty.
pub async fn scan_directory(
    pool: &SqlitePool,
    device_id: &str,
    share_id: i32,
    max_files: Option<usize>,
) -> Result<serde_json::Value, String> {
    // Get the share
    let share = sqlx::query_as::<_, SharedDirectory>(
        "SELECT id, device_id, local_path, share_name, is_readable, is_writable, created_at
         FROM zynk_linked_directories
         WHERE id = ? AND device_id = ?"
    )
    .bind(share_id)
    .bind(device_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to get share: {}", e))?;

    let share = share.ok_or_else(|| "Share not found or not owned by this device".to_string())?;

    let base_path = PathBuf::from(&share.local_path);
    let max = max_files.unwrap_or(1000);

    // Collect all files into memory first; if this fails, the existing manifest is untouched.
    let mut collected: Vec<(String, i64, DateTime<Utc>)> = Vec::new();
    collect_files_recursive(&base_path, &base_path, &mut collected, max)
        .await
        .map_err(|e| format!("Failed to scan directory: {}", e))?;

    let files_indexed = collected.len();

    // Scan succeeded — now atomically replace the manifest.
    sqlx::query("DELETE FROM zynk_file_manifest WHERE shared_directory_id = ?")
        .bind(share_id)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to clear file entries: {}", e))?;

    for (relative_path, file_size, last_modified) in collected {
        sqlx::query(
            "INSERT INTO zynk_file_manifest (shared_directory_id, relative_path, file_size, last_modified, indexed_at)
             VALUES (?, ?, ?, ?, datetime('now'))"
        )
        .bind(share_id)
        .bind(&relative_path)
        .bind(file_size)
        .bind(last_modified)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to insert file record: {}", e))?;
    }

    Ok(serde_json::json!({
        "success": true,
        "files_indexed": files_indexed
    }))
}

/// Path of `path` below `base`, always written with "/" separators.
///
/// The manifest built from this is sent to other devices, and Android and Linux treat
/// a backslash as an ordinary filename character. Taking `to_string_lossy()` of the
/// relative path stored a Windows host's subfolder file as "sub\file.txt", which a peer
/// reads as one oddly named file rather than a file in a folder. The components are
/// joined instead of replacing "\" with "/" because a backslash is a legal character in
/// a Linux filename and must survive there.
fn portable_relative_path(base: &Path, path: &Path) -> Result<String, String> {
    let relative = path.strip_prefix(base).map_err(|e| e.to_string())?;
    Ok(relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/"))
}

#[cfg(test)]
mod portable_relative_path_tests {
    use super::portable_relative_path;
    use std::path::Path;

    #[test]
    fn top_level_file_has_no_separator() {
        let got = portable_relative_path(Path::new("share"), Path::new("share").join("file.txt").as_path());
        assert_eq!(got.unwrap(), "file.txt");
    }

    #[test]
    fn nested_file_is_joined_with_forward_slashes() {
        let path = Path::new("share").join("sub").join("dir").join("file.txt");
        let got = portable_relative_path(Path::new("share"), &path);
        assert_eq!(got.unwrap(), "sub/dir/file.txt");
    }

    #[test]
    fn path_outside_the_base_is_an_error() {
        assert!(portable_relative_path(Path::new("share"), Path::new("elsewhere").join("f.txt").as_path()).is_err());
    }

    /// The regression this exists for: a real Windows path with drive letter and "\".
    #[cfg(windows)]
    #[test]
    fn windows_backslash_path_becomes_forward_slashes() {
        let got = portable_relative_path(
            Path::new(r"C:\Users\x\share"),
            Path::new(r"C:\Users\x\share\sub\file.txt"),
        );
        assert_eq!(got.unwrap(), "sub/file.txt");
    }

    /// A backslash inside a Linux filename is data, not a separator; a blanket
    /// replace("\\", "/") would corrupt it.
    #[cfg(not(windows))]
    #[test]
    fn backslash_in_a_linux_filename_is_preserved() {
        let got = portable_relative_path(Path::new("share"), Path::new("share/a\\b.txt"));
        assert_eq!(got.unwrap(), "a\\b.txt");
    }
}

/// Recursively collect file metadata into `out`; returns Err if the root directory
/// cannot be read (caller decides whether to abort or ignore).
async fn collect_files_recursive(
    base_path: &Path,
    current_path: &Path,
    out: &mut Vec<(String, i64, DateTime<Utc>)>,
    max_files: usize,
) -> Result<(), String> {
    if out.len() >= max_files {
        return Ok(());
    }

    let mut entries = fs::read_dir(current_path)
        .await
        .map_err(|e| format!("Failed to read directory: {}", e))?;

    // Entries whose metadata cannot be read. On Android 11+ that is every file another
    // app put in the folder: scoped storage lets Zynkbot read only files it created
    // itself (KI-015). They used to vanish without a trace; now they are named once
    // per scan so a "my file isn't showing" report can be checked against the log.
    let mut unreadable: Vec<String> = Vec::new();

    while let Some(entry) = entries.next_entry().await.map_err(|e| e.to_string())? {
        if out.len() >= max_files {
            break;
        }

        let path = entry.path();
        let metadata = match fs::metadata(&path).await {
            Ok(m) => m,
            Err(_) => {
                unreadable.push(entry.file_name().to_string_lossy().to_string());
                continue;
            }
        };

        if metadata.is_file() {
            let relative_path = portable_relative_path(base_path, &path)?;

            let file_size = metadata.len() as i64;
            let last_modified = metadata.modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| DateTime::<Utc>::from_timestamp(d.as_secs() as i64, 0).unwrap_or_default())
                .unwrap_or_else(Utc::now);

            out.push((relative_path, file_size, last_modified));
        } else if metadata.is_dir() {
            Box::pin(collect_files_recursive(base_path, &path, out, max_files)).await?;
        }
    }

    if !unreadable.is_empty() {
        println!("[ZynkLink] {} file(s) in {} skipped: not readable by Zynkbot (added by another app; KI-015): {}",
            unreadable.len(), current_path.display(), unreadable.join(", "));
    }
    Ok(())
}

/// List files in a shared directory
pub async fn list_files(
    pool: &SqlitePool,
    share_id: i32,
) -> Result<ListFilesResponse, String> {
    let files = sqlx::query_as::<_, SharedFile>(
        "SELECT id, shared_directory_id as share_id, relative_path, file_size, last_modified, indexed_at
         FROM zynk_file_manifest
         WHERE shared_directory_id = ?
         ORDER BY relative_path"
    )
    .bind(share_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to list files: {}", e))?;

    Ok(ListFilesResponse { files })
}

/// Get the full filesystem path for a file in a share
/// For a request from another device: the share must be one this device shares
/// (review, 2026-12-11: the lookup below did not ask whose row it was).
pub async fn get_shared_file_path(
    pool: &SqlitePool,
    device_id: &str,
    share_id: i32,
    relative_path: &str,
) -> Result<PathBuf, String> {
    let mine: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM zynk_linked_directories WHERE id = ? AND device_id = ?")
        .bind(share_id).bind(device_id).fetch_one(pool).await
        .map_err(|e| format!("Failed to get share: {}", e))?;
    if mine == 0 { return Err("Share not found".to_string()); }
    get_file_path(pool, share_id, relative_path).await
}

pub async fn get_file_path(
    pool: &SqlitePool,
    share_id: i32,
    relative_path: &str,
) -> Result<PathBuf, String> {
    // Get the share
    let share = sqlx::query_as::<_, SharedDirectory>(
        "SELECT id, device_id, local_path, share_name, is_readable, is_writable, created_at
         FROM zynk_linked_directories
         WHERE id = ?"
    )
    .bind(share_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to get share: {}", e))?;

    let share = share.ok_or_else(|| "Share not found".to_string())?;

    if !share.is_readable {
        return Err("Share is not readable".to_string());
    }

    // Construct full path
    let base_path = PathBuf::from(&share.local_path);
    let full_path = base_path.join(relative_path);

    // Security check: ensure path is within share directory
    let canonical_base = base_path.canonicalize()
        .map_err(|e| format!("Failed to canonicalize base path: {}", e))?;
    let canonical_full = full_path.canonicalize()
        .map_err(|e| format!("Failed to canonicalize file path: {}", e))?;

    if !canonical_full.starts_with(&canonical_base) {
        return Err("Path traversal detected".to_string());
    }

    // Verify file exists
    if !canonical_full.is_file() {
        return Err("File not found or is not a file".to_string());
    }

    Ok(canonical_full)
}

// =============================================================================
// ZynkLink Code Generation & Acceptance
// =============================================================================

/// Generate a ZynkLink code for file sharing (6-digit, matches ZynkSync format)
pub async fn generate_zynklink_code(
    pool: &SqlitePool,
    user_id: &str,
    device_id: &str,
) -> Result<String, String> {
    println!("[ZynkLink] Generating code for user: {}..., device: {}...", &user_id[..8], &device_id[..8]);

    // Generate unique 6-digit code (matching ZynkSync format)
    let code = loop {
        let random_num = rand::random::<u32>() % 900000 + 100000;
        let candidate = format!("{:06}", random_num);

        // Check if code already exists
        let exists = sqlx::query("SELECT code FROM zynklink_codes WHERE code = ?")
            .bind(&candidate)
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("Database query failed: {}", e))?;

        if exists.is_none() {
            break candidate;
        }
    };

    // One code waits at a time (2026-12-10). The device that shows a code has to answer
    // the linking exchange with one code in mind (pair_exchange.rs), so a new code ends
    // any older one that nobody has used.
    sqlx::query("UPDATE zynklink_codes SET is_active = 0 WHERE is_active = 1 AND accepted_by_user_id IS NULL")
        .execute(pool).await.map_err(|e| format!("Failed to end the earlier code: {}", e))?;


    // Insert into database (expires in 5 minutes, matching ZynkSync)
    sqlx::query(
        "INSERT INTO zynklink_codes (code, creator_user_id, creator_device_id, expires_at, is_active)
         VALUES (?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+5 minutes'), true)"
    )
    .bind(&code)
    .bind(user_id)
    .bind(device_id)
    .execute(pool)
    .await
    .map_err(|e| {
        println!("[ZynkLink] Database insert failed: {}", e);
        format!("Failed to generate ZynkLink code: {}", e)
    })?;

    println!("[ZynkLink] Code inserted successfully (expires in 5 min)");

    Ok(code)
}

/// Accept a ZynkLink code and create file sharing pairing
pub async fn accept_zynklink_code(
    conn: &mut sqlx::SqliteConnection,
    code: &str,
    acceptor_user_id: &str,
    acceptor_device_id: &str,
) -> Result<serde_json::Value, String> {
    // Get the code from database
    let code_record = sqlx::query_as::<_, (String, String, String, bool, Option<String>)>(
        "SELECT creator_user_id, creator_device_id, code, is_active, accepted_by_user_id
         FROM zynklink_codes
         WHERE code = ? AND (expires_at IS NULL OR datetime(expires_at) > datetime('now'))"
    )
    .bind(code)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|e| format!("Failed to fetch code: {}", e))?;

    let (creator_user_id, creator_device_id, _code, is_active, accepted_by) = code_record
        .ok_or_else(|| "Invalid or expired ZynkLink code".to_string())?;

    // Check if code is already used
    if !is_active {
        return Err("This ZynkLink code has already been used".to_string());
    }

    if accepted_by.is_some() {
        return Err("This ZynkLink code has already been accepted".to_string());
    }

    // Can't accept your own code from the same device
    // Allow same user_id (user linking their own devices), but not same device_id
    if creator_device_id == acceptor_device_id {
        return Err("You cannot accept your own ZynkLink code from the same device".to_string());
    }

    // Mark code as accepted
    // In one statement, so of two devices that both proved the code only one is linked.
    let taken = sqlx::query(
        "UPDATE zynklink_codes
         SET accepted_by_user_id = ?, accepted_by_device_id = ?, accepted_at = datetime('now'), is_active = false
         WHERE code = ? AND is_active = 1 AND accepted_by_user_id IS NULL"
    )
    .bind(acceptor_user_id)
    .bind(acceptor_device_id)
    .bind(code)
    .execute(&mut *conn)
    .await
    .map_err(|e| format!("Failed to mark code as accepted: {}", e))?;
    if taken.rows_affected() != 1 {
        return Err("This ZynkLink code has already been used".to_string());
    }

    // Create bidirectional pairing (user1 < user2 for consistency)
    let (user1_id, user2_id, device1_id, device2_id) = if creator_user_id.as_str() < acceptor_user_id {
        (creator_user_id.clone(), acceptor_user_id.to_string(), creator_device_id.clone(), acceptor_device_id.to_string())
    } else {
        (acceptor_user_id.to_string(), creator_user_id.clone(), acceptor_device_id.to_string(), creator_device_id.clone())
    };

    // Insert pairing (ON CONFLICT do nothing if already paired)
    sqlx::query(
        "INSERT INTO zynklink_pairings (user1_id, user2_id, device1_id, device2_id, is_active)
         VALUES (?, ?, ?, ?, true)
         ON CONFLICT (device1_id, device2_id) DO UPDATE SET is_active = true, linked_at = datetime('now')"
    )
    .bind(&user1_id)
    .bind(&user2_id)
    .bind(&device1_id)
    .bind(&device2_id)
    .execute(&mut *conn)
    .await
    .map_err(|e| format!("Failed to create ZynkLink pairing: {}", e))?;

    Ok(serde_json::json!({
        "success": true,
        "message": format!("Successfully linked for file sharing with user {}",
                         if creator_user_id == acceptor_user_id { &user2_id } else { &creator_user_id })
    }))
}

/// List all users linked for file sharing
pub async fn list_zynklink_pairings(
    pool: &SqlitePool,
    user_id: &str,
    device_id: &str,
) -> Result<serde_json::Value, String> {
    let pairings = sqlx::query_as::<_, (String, String, Option<String>, DateTime<Utc>, Option<DateTime<Utc>>, bool)>(
        "SELECT
            CASE WHEN user1_id = ? THEN user2_id ELSE user1_id END as linked_user_id,
            CASE WHEN device1_id = ? THEN device2_id ELSE device1_id END as linked_device_id,
            zd.device_name,
            zp.linked_at,
            zd.last_seen_at,
            (zd.tls_cert_der IS NULL OR length(zd.tls_cert_der) = 0) as no_certificate
         FROM zynklink_pairings zp
         LEFT JOIN zynk_devices zd ON (CASE WHEN device1_id = ? THEN device2_id ELSE device1_id END) = zd.device_id
         WHERE (device1_id = ? OR device2_id = ?) AND is_active = 1
         ORDER BY zp.linked_at DESC"
    )
    .bind(user_id)
    .bind(device_id)
    .bind(device_id)
    .bind(device_id)
    .bind(device_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to fetch ZynkLink pairings: {}", e))?;

    let now = Utc::now();
    let mut linked_users: Vec<serde_json::Value> = Vec::new();
    for (linked_user_id, linked_device_id, device_name, linked_at, last_seen_at, no_certificate) in pairings {
        let is_online = last_seen_at
            .map(|seen| (now - seen).num_seconds() < 20)
            .unwrap_or(false);
        let is_paused = is_link_paused(&linked_device_id).await;
        linked_users.push(serde_json::json!({
            "user_id": linked_user_id,
            "device_id": linked_device_id,
            "device_name": device_name,
            "linked_at": linked_at,
            "is_online": is_online,
            "last_seen_at": last_seen_at,
            "is_paused": is_paused,
            // Linked before devices exchanged certificates (2026-12-10): nothing can be
            // asked of it until the two link again, and the page says so.
            "needs_relink": no_certificate
        }));
    }

    Ok(serde_json::json!({
        "linked_users": linked_users
    }))
}

/// Deliver undelivered ZChat messages to a ZynkLink-paired device
pub async fn deliver_zchat_to_peer(
    pool: &SqlitePool,
    me: &LinkIdentity,
    current_user_id: &str,
    current_device_id: &str,
    to_device_id: &str,
) -> Result<usize, String> {
    use crate::zchat;
    use uuid::Uuid;

    // Get the paired device's IP address — must match BOTH current and target device IDs
    // so messages are never misrouted when a device has multiple ZynkLink pairings.
    let device_info = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT
            CASE WHEN device1_id = ? THEN device2_id ELSE device1_id END as paired_device_id,
            zd.device_ip
         FROM zynklink_pairings zp
         LEFT JOIN zynk_devices zd ON (CASE WHEN device1_id = ? THEN device2_id ELSE device1_id END) = zd.device_id
         WHERE (user1_id = ? OR user2_id = ?)
           AND (device1_id = ? OR device2_id = ?)
           AND (device1_id = ? OR device2_id = ?)
           AND is_active = 1"
    )
    .bind(current_device_id)
    .bind(current_device_id)
    .bind(current_user_id)
    .bind(current_user_id)
    .bind(current_device_id)
    .bind(current_device_id)
    .bind(to_device_id)
    .bind(to_device_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to get paired device info: {}", e))?;

    let (paired_device_id, device_ip_opt) = device_info
        .ok_or_else(|| format!("No ZynkLink pairing found for device {}", &to_device_id[..8]))?;

    if is_link_paused(&paired_device_id).await {
        return Ok(0);
    }

    let device_ip = device_ip_opt
        .ok_or_else(|| format!("No IP address registered for device {}", &paired_device_id[..8]))?;

    // Get current device ID for the "from" field
    let from_device_id = crate::user_identity::get_device_id()?;
    let from_device_uuid = Uuid::parse_str(&from_device_id)
        .map_err(|e| format!("Invalid device ID: {}", e))?;
    let to_device_uuid = Uuid::parse_str(to_device_id)
        .map_err(|e| format!("Invalid device ID: {}", e))?;

    // Get undelivered messages for this device
    let messages = zchat::get_undelivered_messages(pool, from_device_uuid, to_device_uuid).await?;

    if messages.is_empty() {
        return Ok(0);
    }

    println!("[ZynkLink] Delivering {} message(s) to device {}... at {}",
        messages.len(), &to_device_id[..8], device_ip);

    // Over a connection that accepts the linked device's certificate and no other.
    let (client, base) = client_for(pool, me, to_device_id, std::time::Duration::from_secs(10)).await?;
    let url = format!("{base}/api/zynklink/deliver-chat");
    let response = match client
        .post(&url)
        .json(&messages)
        .send()
        .await {
        Ok(resp) => {
            // Update last_seen_at on successful connection
            let _ = sqlx::query(
                "UPDATE zynk_devices SET last_seen_at = datetime('now') WHERE device_id = ?"
            )
            .bind(to_device_id)
            .execute(pool)
            .await;
            resp
        },
        Err(_e) => {
            // Device is offline - messages will remain queued for later delivery
            println!("[ZynkLink] Device {} is offline - messages queued for delivery when device comes back online", &to_device_id[..8]);
            return Err(format!("Device is offline - message will be delivered when device reconnects"));
        }
    };

    if !response.status().is_success() {
        return Err(format!("HTTP error: {}", response.status()));
    }

    // Mark messages as delivered
    let message_ids: Vec<Uuid> = messages
        .iter()
        .filter_map(|m| Uuid::parse_str(&m.id).ok())
        .collect();
    zchat::mark_delivered(pool, message_ids).await?;

    println!("[ZynkLink] ✓ Delivered {} message(s)", messages.len());
    Ok(messages.len())
}

// ============================================================================
// HTTP routes — served by the transport (crate::transport), 2026-09-17.
// ZynkLink owns these handlers and its own tables (zynklink_pairings, shares);
// the transport provides the server, certificates and the device registry.
// ============================================================================

use axum::{extract::{ConnectInfo, State}, routing::post, Json, Router, http::StatusCode};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use std::sync::Arc;
use crate::transport::{Transport, DEFAULT_SYNC_PORT};
use tauri::Emitter;

/// ZynkLink's route bundle. The linking routes are open (a device that is not yet
/// linked must reach them); every other route is for a device whose certificate was
/// exchanged when it linked, and for no one else (`require_linked_device`).
pub fn routes(transport: Arc<Transport>) -> Router {
    let open = Router::new()
        .route("/api/zynklink/link/begin", post(handle_link_begin))
        .route("/api/zynklink/link/finish", post(handle_link_finish))
        .route("/api/zynklink/verify-code", post(handle_link_the_old_way))
        .route("/api/zynklink/accept-code", post(handle_link_the_old_way));
    let linked_only = Router::new()
        .route("/api/zynklink/directories", post(handle_zynklink_directories))
        .route("/api/zynklink/files", post(handle_zynklink_files))
        .route("/api/zynklink/download", post(handle_zynklink_download))
        .route("/api/zynklink/deliver-chat", post(handle_zynklink_deliver_chat))
        .route("/api/zynklink/notify-unpaired", post(handle_zynklink_notify_unpaired))
        .route_layer(axum::middleware::from_fn_with_state(Arc::clone(&transport), require_linked_device));
    open.merge(linked_only).with_state(transport)
}

/// What a linked device is told while the person here has paused sharing with it.
pub(crate) const LINK_PAUSED: &str = "Sharing with this device is paused on the other side.";
pub(crate) const NOT_LINKED: &str = "Not linked: this device does not know yours by its certificate. Link the two devices again under ZynkLink.";
pub(crate) const LINKED_THE_OLD_WAY: &str = "This device was linked by an older Zynkbot, before devices exchanged certificates. Unlink it under ZynkLink and link it again.";

/// Lets a request through only when it came over a connection whose certificate is that
/// of a device linked with this one (an active row in zynklink_pairings naming both).
/// Until 2026-12-10 these routes let a request in on a user id named in its body, which
/// anyone on the network who had seen that id could name.
async fn require_linked_device(
    State(transport): State<Arc<Transport>>,
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let refused = || (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": NOT_LINKED }))).into_response();
    let Some(cert) = req.extensions().get::<crate::tls::PeerCertDer>().cloned() else { return refused() };
    let me = transport.device_id();
    let known: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT d.device_id, d.owner_user_id, d.device_ip FROM zynk_devices d
         WHERE d.tls_cert_der = ? AND d.device_id != ?
           AND EXISTS (SELECT 1 FROM zynklink_pairings p WHERE p.is_active = 1
                       AND ((p.device1_id = d.device_id AND p.device2_id = ?) OR (p.device2_id = d.device_id AND p.device1_id = ?)))
         LIMIT 1")
        .bind(&cert.0).bind(&me).bind(&me).bind(&me)
        .fetch_optional(&transport.db_pool).await.ok().flatten();
    let Some((device_id, user_id, known_ip)) = known else { return refused() };
    // A phone's address changes; a request that proved its certificate carries the true one.
    if let Some(ConnectInfo(addr)) = req.extensions().get::<ConnectInfo<std::net::SocketAddr>>().cloned() {
        let ip = addr.ip().to_string();
        if !addr.ip().is_loopback() && known_ip.as_deref() != Some(ip.as_str()) {
            let _ = sqlx::query("UPDATE zynk_devices SET device_ip = ? WHERE device_id = ?")
                .bind(&ip).bind(&device_id).execute(&transport.db_pool).await;
        }
    }
    let _ = sqlx::query("UPDATE zynk_devices SET last_seen_at = datetime('now') WHERE device_id = ?")
        .bind(&device_id).execute(&transport.db_pool).await;
    req.extensions_mut().insert(crate::tls::LinkedDevice { device_id, user_id: user_id.unwrap_or_default() });
    next.run(req).await
}

/// What this device needs to call a linked one: its own certificate and key, to show,
/// and its id and port, to say.
#[derive(Clone)]
pub struct LinkIdentity { pub cert_pem: String, pub key_pem: String, pub device_id: String, pub port: u16 }

impl LinkIdentity {
    pub fn of(transport: &Transport) -> Self {
        Self { cert_pem: transport.cert_pem.clone(), key_pem: transport.key_pem.clone(), device_id: transport.device_id(), port: transport.port() }
    }
    /// This app's own: from the running service, or from where the service takes it.
    pub async fn own() -> Result<Self, String> {
        if let Some(service) = crate::ZYNKSYNC_SERVICE.lock().await.as_ref() {
            return Ok(Self::of(&service.transport));
        }
        let (cert_pem, key_pem, _) = crate::tls::load_or_generate_cert(&crate::db::get_app_data_dir())?;
        Ok(Self { cert_pem, key_pem, device_id: crate::user_identity::get_device_id()?, port: DEFAULT_SYNC_PORT })
    }
}

/// A client for one linked device, and that device's address ("https://ip:port"). The
/// client accepts the certificate that device gave when it linked and no other, and
/// shows this device's own. One client for one device: a linked device may be another
/// person's, and must not be able to answer in place of any other device.
pub async fn client_for(pool: &SqlitePool, me: &LinkIdentity, device_id: &str, timeout: std::time::Duration) -> Result<(reqwest::Client, String), String> {
    let row: Option<(Option<String>, Option<i64>, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT device_ip, port, tls_cert_der FROM zynk_devices WHERE device_id = ?")
        .bind(device_id).fetch_optional(pool).await
        .map_err(|e| format!("Failed to look up the linked device: {}", e))?;
    let (ip, port, cert) = row.ok_or("That device is not linked with this one")?;
    let cert = cert.filter(|c| !c.is_empty()).ok_or(LINKED_THE_OLD_WAY)?;
    let ip = ip.filter(|i| !i.is_empty()).ok_or("No IP address available for remote device")?;
    let port = port.filter(|p| *p > 0 && *p < 65536).map(|p| p as u16).unwrap_or(DEFAULT_SYNC_PORT);
    let tls = crate::tls::build_pinned_client_config_with_cert(vec![cert], &me.cert_pem, &me.key_pem)
        .map_err(|e| format!("Failed to prepare this device's certificate: {}", e))?;
    let mut headers = reqwest::header::HeaderMap::new();
    if let Ok(v) = reqwest::header::HeaderValue::from_str(&me.device_id) { headers.insert("x-device-id", v); }
    if let Ok(v) = reqwest::header::HeaderValue::from_str(&me.port.to_string()) { headers.insert("x-device-port", v); }
    let client = reqwest::ClientBuilder::new()
        .use_preconfigured_tls(tls)
        .timeout(timeout)
        .connect_timeout(std::time::Duration::from_secs(5))
        .http1_only()
        .default_headers(headers)
        .build()
        .map_err(|e| format!("Failed to build the client for the linked device: {}", e))?;
    Ok((client, format!("https://{}:{}", ip, port)))
}

/// What a linked device's refusal means to the person, when it is one of ours.
pub fn link_refusal(status: reqwest::StatusCode) -> String {
    if status.as_u16() == 401 { NOT_LINKED.replace("this device does not know yours", "the other device does not know this one") }
    else { format!("HTTP error: {}", status) }
}

// ---------------------------------------------------------------------------
// Linking (2026-12-10). Two devices link for file sharing with the six-digit code one of
// them shows. The code is never sent: the two run the exchange of pair_exchange.rs on it
// and say what they have to say sealed under the key it gives. Each tells the other its
// certificate, and from then on each knows the other by that certificate.
//
// Until this date the joining device sent the code in a request (verify-code, then
// accept-code) to whoever answered at the address, no certificate was exchanged, and
// every later file request was let in on a user id named in its body.
// ---------------------------------------------------------------------------

pub(crate) const NO_LIVE_LINK_CODE: &str = "Invalid or expired ZynkLink code";
pub(crate) const LINK_THIS_IS_NEWER: &str = "This device has a newer Zynkbot that links another way. Update Zynkbot on the other device, then link again.";
pub(crate) const LINK_OTHER_IS_OLDER: &str = "The other device has an older Zynkbot that links another way. Update Zynkbot on it, then link again.";
pub(crate) const KNOWN_BY_ANOTHER_CERTIFICATE: &str = "That device is already known here by another certificate. Remove it under ZynkLink (and under ZynkSync if it is one of your own), then link again.";

/// The two routes devices linked through until 2026-12-10: told to update, nothing read.
async fn handle_link_the_old_way() -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, LINK_THIS_IS_NEWER.to_string())
}

/// The code this device is showing, if one is waiting.
async fn live_link_code(pool: &SqlitePool) -> Option<String> {
    sqlx::query_scalar(
        "SELECT code FROM zynklink_codes
         WHERE is_active = 1 AND accepted_by_user_id IS NULL
           AND (expires_at IS NULL OR datetime(expires_at) > datetime('now'))
         ORDER BY id DESC LIMIT 1")
        .fetch_optional(pool).await.ok().flatten()
}

/// First request of a link: the joining device's message of the exchange for this one's.
async fn handle_link_begin(
    State(transport): State<Arc<Transport>>,
    Json(request): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let their_message = request.get("message").and_then(|v| v.as_str())
        .and_then(|b64| BASE64.decode(b64).ok())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing linking message".to_string()))?;
    let code = live_link_code(&transport.db_pool).await
        .ok_or_else(|| (StatusCode::NOT_FOUND, NO_LIVE_LINK_CODE.to_string()))?;
    let (run, my_message) = crate::pair_exchange::begin(crate::pair_exchange::Side::Shows, crate::pair_exchange::Purpose::FileSharing, &code);
    let sealer = run.finish(&their_message).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let id = transport.keep_pair_run(sealer, code).await;
    Ok(Json(serde_json::json!({ "run": id, "message": BASE64.encode(&my_message) })))
}

/// A wrong file-sharing code was sent. Guesses are counted for the whole device, and the
/// fifth cancels every code still waiting (security review 2026-12-10, S3: there was no
/// limit, so a million codes could be tried while one was live).
async fn wrong_link_code(transport: &Transport) -> (StatusCode, String) {
    if transport.wrong_guess("link").await {
        let _ = sqlx::query("UPDATE zynklink_codes SET is_active = 0 WHERE is_active = 1").execute(&transport.db_pool).await;
        println!("[ZynkLink] ⛔ File-sharing codes cancelled after {} wrong guesses", crate::transport::CODE_GUESSES);
        return (StatusCode::TOO_MANY_REQUESTS, crate::transport::TOO_MANY_GUESSES.to_string());
    }
    (StatusCode::NOT_FOUND, "Invalid or expired ZynkLink code".to_string())
}

/// Whether `code` is a file-sharing code that can still be accepted.
async fn link_code_is_live(pool: &SqlitePool, code: &str) -> bool {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM zynklink_codes WHERE code = ? AND is_active = 1 AND accepted_by_user_id IS NULL
           AND (expires_at IS NULL OR datetime(expires_at) > datetime('now'))")
        .bind(code).fetch_one(pool).await.unwrap_or(0) > 0
}

/// Whether a device may be written down with this certificate. A device already known by
/// another certificate is refused: otherwise someone handed a link code could name one
/// of the owner's own synced devices and put a certificate of theirs in its place.
/// A device known with no certificate yet (linked by an older Zynkbot) takes this one.
pub(crate) async fn certificate_fits(pool: &SqlitePool, device_id: &str, cert_der: &[u8]) -> Result<(), String> {
    let known: Option<(Option<Vec<u8>>, bool)> = sqlx::query_as(
        "SELECT tls_cert_der, COALESCE(sync_paired, 0) FROM zynk_devices WHERE device_id = ?")
        .bind(device_id).fetch_optional(pool).await
        .map_err(|e| format!("Database query failed: {}", e))?;
    match known {
        Some((Some(held), _)) if held.as_slice() != cert_der => Err(KNOWN_BY_ANOTHER_CERTIFICATE.to_string()),
        Some((None, true)) => Err(KNOWN_BY_ANOTHER_CERTIFICATE.to_string()),
        _ => Ok(()),
    }
}

/// Second request of a link: what the joining device says of itself, sealed. It opens
/// only when that device used the code shown here; a request that does not open is a
/// wrong guess.
async fn handle_link_finish(
    State(transport): State<Arc<Transport>>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    Json(request): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let bad = |what: &str| (StatusCode::BAD_REQUEST, what.to_string());
    let id = request.get("run").and_then(|v| v.as_str()).ok_or_else(|| bad("Missing linking run"))?;
    let sealed = request.get("sealed").and_then(|v| v.as_str())
        .and_then(|b64| BASE64.decode(b64).ok())
        .ok_or_else(|| bad("Missing sealed linking request"))?;
    let (sealer, code) = transport.take_pair_run(id).await
        .ok_or_else(|| bad("The linking took too long. Try again."))?;
    let plain = match sealer.open(&sealed) {
        Ok(p) => p,
        Err(_) => return Err(wrong_link_code(&transport).await),
    };
    let said: serde_json::Value = serde_json::from_slice(&plain).map_err(|_| bad("The linking request could not be read"))?;
    let field = |name: &str| said.get(name).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_string);
    let acceptor_user_id = field("acceptor_user_id").ok_or_else(|| bad("Missing acceptor_user_id parameter"))?;
    let acceptor_device_id = field("acceptor_device_id").ok_or_else(|| bad("Missing acceptor_device_id parameter"))?;
    let acceptor_cert = field("acceptor_cert_der").and_then(|b64| BASE64.decode(b64).ok()).filter(|c| !c.is_empty())
        .ok_or_else(|| bad("Missing acceptor_cert_der parameter"))?;
    let acceptor_device_name = field("acceptor_device_name")
        .unwrap_or_else(|| format!("Remote Device {}", &acceptor_device_id[..8.min(acceptor_device_id.len())]));
    // Where the request really came from, and the port that device says it serves on.
    let acceptor_device_ip = addr.ip().to_string();
    let acceptor_port = said.get("acceptor_port").and_then(|v| v.as_i64()).filter(|p| *p > 0 && *p < 65536).unwrap_or(DEFAULT_SYNC_PORT as i64);

    // The code was proved; it may still have run out or been used since the run began.
    if !link_code_is_live(&transport.db_pool, &code).await {
        return Err((StatusCode::NOT_FOUND, NO_LIVE_LINK_CODE.to_string()));
    }
    transport.guesses_start_again("link").await;
    if acceptor_device_id == transport.device_id() {
        return Err(bad("You cannot accept your own ZynkLink code from the same device"));
    }
    certificate_fits(&transport.db_pool, &acceptor_device_id, &acceptor_cert).await.map_err(|e| (StatusCode::CONFLICT, e))?;

    // The device is written down with its certificate and the code is taken, together
    // or not at all: of two devices that both proved the code, one is linked and the
    // other leaves no trace. sync_paired is not touched: a link gives no sync.
    let internal = |e: sqlx::Error| (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to save the linked device: {}", e));
    let mut tx = transport.db_pool.begin().await.map_err(internal)?;
    sqlx::query(
        "INSERT INTO zynk_devices (device_id, device_name, device_ip, owner_user_id, is_paired, port, tls_cert_der, created_at, last_seen_at)
         VALUES (?, ?, ?, ?, true, ?, ?, datetime('now'), datetime('now'))
         ON CONFLICT (device_id) DO UPDATE
         SET device_ip = excluded.device_ip, owner_user_id = excluded.owner_user_id, device_name = excluded.device_name,
             port = excluded.port, is_paired = true, tls_cert_der = excluded.tls_cert_der, last_seen_at = datetime('now')")
        .bind(&acceptor_device_id).bind(&acceptor_device_name).bind(&acceptor_device_ip).bind(&acceptor_user_id).bind(acceptor_port).bind(&acceptor_cert)
        .execute(&mut *tx).await.map_err(internal)?;
    let mut result = accept_zynklink_code(&mut *tx, &code, &acceptor_user_id, &acceptor_device_id).await
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    tx.commit().await.map_err(internal)?;

    // This device's own address, for the joining device to keep.
    let creator_device_ip = {
        use std::net::UdpSocket;
        UdpSocket::bind("0.0.0.0:0").ok()
            .and_then(|s| s.connect("8.8.8.8:80").ok().and_then(|_| s.local_addr().ok()))
            .map(|a| a.ip().to_string())
    };
    if let Some(ref ip) = creator_device_ip {
        let _ = sqlx::query("UPDATE zynk_devices SET device_ip = ?, last_seen_at = datetime('now') WHERE device_id = ?")
            .bind(ip).bind(transport.device_id()).execute(&transport.db_pool).await;
    }
    if let Some(obj) = result.as_object_mut() {
        if let Some(ip) = creator_device_ip { obj.insert("creator_device_ip".into(), serde_json::json!(ip)); }
        obj.insert("user_id".into(), serde_json::json!(transport.user_id().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?));
        obj.insert("device_id".into(), serde_json::json!(transport.device_id()));
        obj.insert("device_name".into(), serde_json::json!(transport.device_name()));
        obj.insert("cert_der".into(), serde_json::json!(BASE64.encode(&transport.cert_der)));
    }
    if let Ok(guard) = crate::APP_HANDLE.lock() {
        if let Some(app) = guard.as_ref() {
            let _ = app.emit("zynklink-pairing-updated", serde_json::json!({
                "acceptor_user_id": acceptor_user_id, "acceptor_device_id": acceptor_device_id }));
        }
    }
    let sealed_answer = sealer.seal(result.to_string().as_bytes()).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(serde_json::json!({ "sealed": BASE64.encode(&sealed_answer) })))
}

/// This device, as it describes itself to a device it links with.
pub struct LinkSelf { pub user_id: String, pub device_id: String, pub device_name: String, pub cert_der: Vec<u8>, pub port: u16 }

/// The joining device's side of a link: run the exchange with the device at `host:port`
/// on the code typed here, tell it who this device is, and write down who it is, with the
/// certificate it sent. Nothing is written when the code was wrong.
pub async fn link_with_code(pool: &SqlitePool, me: &LinkSelf, host: &str, port: u16, code: &str) -> Result<serde_json::Value, String> {
    // No certificate can be checked yet: the two devices have not met. Trust comes from
    // the exchange, not from this connection.
    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Failed to build link client: {}", e))?;
    let base = format!("https://{}:{}/api/zynklink/link", host, port);
    let refusal = |status: reqwest::StatusCode, body: String| -> String {
        if matches!(status.as_u16(), 401 | 405) || (status.as_u16() == 404 && !body.contains("ZynkLink code")) { LINK_OTHER_IS_OLDER.to_string() }
        else if body.trim().is_empty() { format!("status {}", status) } else { body }
    };

    let (run, my_message) = crate::pair_exchange::begin(crate::pair_exchange::Side::Joins, crate::pair_exchange::Purpose::FileSharing, code);
    let begun = client.post(format!("{base}/begin"))
        .json(&serde_json::json!({ "message": BASE64.encode(&my_message) }))
        .send().await.map_err(|e| format!("Failed to reach remote device: {}", e))?;
    if !begun.status().is_success() {
        let status = begun.status();
        return Err(format!("Code verification failed: {}", refusal(status, begun.text().await.unwrap_or_default())));
    }
    let begun: serde_json::Value = begun.json().await.map_err(|e| format!("Failed to parse response: {}", e))?;
    let their_message = begun.get("message").and_then(|v| v.as_str()).and_then(|b64| BASE64.decode(b64).ok())
        .ok_or("The other device sent no linking message")?;
    let run_id = begun.get("run").and_then(|v| v.as_str()).ok_or("The other device named no linking run")?.to_string();
    let sealer = run.finish(&their_message)?;

    let local_ip = {
        use std::net::UdpSocket;
        UdpSocket::bind("0.0.0.0:0").ok()
            .and_then(|s| s.connect("8.8.8.8:80").ok().and_then(|_| s.local_addr().ok()))
            .map(|a| a.ip().to_string()).unwrap_or_else(|| "unknown".to_string())
    };
    let said = serde_json::json!({
        "acceptor_user_id": me.user_id, "acceptor_device_id": me.device_id,
        "acceptor_port": me.port, "acceptor_device_name": me.device_name,
        "acceptor_cert_der": BASE64.encode(&me.cert_der),
    });
    let finished = client.post(format!("{base}/finish"))
        .json(&serde_json::json!({ "run": run_id, "sealed": BASE64.encode(sealer.seal(said.to_string().as_bytes())?) }))
        .send().await.map_err(|e| format!("Failed to create pairing: {}", e))?;
    if !finished.status().is_success() {
        let status = finished.status();
        return Err(format!("Pairing acceptance failed: {}", refusal(status, finished.text().await.unwrap_or_default())));
    }
    let finished: serde_json::Value = finished.json().await.map_err(|e| format!("Failed to parse accept response: {}", e))?;
    let sealed_answer = finished.get("sealed").and_then(|v| v.as_str()).and_then(|b64| BASE64.decode(b64).ok())
        .ok_or("The other device's answer was not sealed")?;
    let answer: serde_json::Value = serde_json::from_slice(&sealer.open(&sealed_answer)?)
        .map_err(|e| format!("The other device's answer could not be read: {}", e))?;
    let text = |name: &str| answer.get(name).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_string);
    let remote_user_id = text("user_id").ok_or("The other device did not say whose it is")?;
    let remote_device_id = text("device_id").ok_or("The other device did not name itself")?;
    let remote_cert = text("cert_der").and_then(|b64| BASE64.decode(b64).ok()).filter(|c| !c.is_empty())
        .ok_or("The other device sent no certificate")?;
    let remote_name = text("device_name")
        .unwrap_or_else(|| format!("Remote Device {}", &remote_device_id[..8.min(remote_device_id.len())]));
    // The address that was typed here is the one that reached it.
    let remote_ip = host.to_string();
    certificate_fits(pool, &remote_device_id, &remote_cert).await?;

    // This device's own row (the pairing table refers to it), then the other device's.
    sqlx::query(
        "INSERT INTO zynk_devices (device_id, device_name, device_ip, owner_user_id, is_paired, port, created_at, last_seen_at)
         VALUES (?, ?, ?, ?, true, ?, datetime('now'), datetime('now'))
         ON CONFLICT (device_id) DO UPDATE
         SET device_ip = excluded.device_ip, owner_user_id = excluded.owner_user_id, last_seen_at = datetime('now')")
        .bind(&me.device_id).bind(&me.device_name).bind(&local_ip).bind(&me.user_id).bind(me.port as i64)
        .execute(pool).await.map_err(|e| format!("Failed to ensure local device entry: {}", e))?;
    sqlx::query(
        "INSERT INTO zynk_devices (device_id, device_name, device_ip, owner_user_id, is_paired, port, tls_cert_der, created_at, last_seen_at)
         VALUES (?, ?, ?, ?, true, ?, ?, datetime('now'), datetime('now'))
         ON CONFLICT (device_id) DO UPDATE
         SET device_ip = excluded.device_ip, owner_user_id = excluded.owner_user_id, port = excluded.port,
             device_name = COALESCE(NULLIF(excluded.device_name, ''), device_name),
             is_paired = true, tls_cert_der = excluded.tls_cert_der, last_seen_at = datetime('now')")
        .bind(&remote_device_id).bind(&remote_name).bind(&remote_ip).bind(&remote_user_id).bind(port as i64).bind(&remote_cert)
        .execute(pool).await.map_err(|e| format!("Failed to ensure remote device entry: {}", e))?;
    let (user1_id, user2_id, device1_id, device2_id) = if me.user_id.as_str() < remote_user_id.as_str() {
        (me.user_id.clone(), remote_user_id.clone(), me.device_id.clone(), remote_device_id.clone())
    } else {
        (remote_user_id.clone(), me.user_id.clone(), remote_device_id.clone(), me.device_id.clone())
    };
    sqlx::query(
        "INSERT INTO zynklink_pairings (user1_id, user2_id, device1_id, device2_id, is_active)
         VALUES (?, ?, ?, ?, 1)
         ON CONFLICT (device1_id, device2_id) DO UPDATE SET is_active = 1, linked_at = datetime('now')")
        .bind(&user1_id).bind(&user2_id).bind(&device1_id).bind(&device2_id)
        .execute(pool).await.map_err(|e| format!("Failed to create local pairing: {}", e))?;
    Ok(serde_json::json!({
        "success": true,
        "message": format!("Successfully linked for file sharing with user {}", remote_user_id),
        "remote_user_id": remote_user_id,
        "remote_device_id": remote_device_id
    }))
}

/// List shared directories from a device
async fn handle_zynklink_directories(
    State(transport): State<Arc<Transport>>,
    axum::Extension(linked): axum::Extension<crate::tls::LinkedDevice>,
    Json(_request): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    if is_link_paused(&linked.device_id).await {
        return Err((StatusCode::FORBIDDEN, Json(serde_json::json!({"error": LINK_PAUSED}))));
    }
    let local_device_id = Ok::<String, String>(transport.device_id())
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": e}))))?;
    let mut response = list_my_shared_directories(
        &transport.db_pool,
        &local_device_id
    ).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": e}))))?;
    // Another person's device is told what a shared folder is called, not where it is
    // on this device (review, 2026-12-11: the full path went out), and not the folders
    // that are not shared for reading.
    response.shared_directories.retain(|d| d.is_readable);
    for d in response.shared_directories.iter_mut() { d.local_path = String::new(); }

    serde_json::to_value(response)
        .map(Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": e.to_string()}))))
}

/// List files in a shared directory
async fn handle_zynklink_files(
    State(transport): State<Arc<Transport>>,
    axum::Extension(linked): axum::Extension<crate::tls::LinkedDevice>,
    Json(request): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let share_id = request.get("share_id")
        .and_then(|s| s.as_i64())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Missing share_id parameter"}))))? as i32;

    println!("[ZynkLink] File list request for share_id: {}", share_id);
    if is_link_paused(&linked.device_id).await {
        return Err((StatusCode::FORBIDDEN, Json(serde_json::json!({"error": LINK_PAUSED}))));
    }
    // Only a folder this device shares, and shares for reading (review, 2026-12-11:
    // the list checked neither).
    let mine: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM zynk_linked_directories WHERE id = ? AND device_id = ? AND is_readable = 1")
        .bind(share_id).bind(transport.device_id())
        .fetch_one(&transport.db_pool).await.unwrap_or(0);
    if mine == 0 {
        return Err((StatusCode::NOT_FOUND, Json(serde_json::json!({"error": "Share not found"}))));
    }

    // Rescan before answering, so a device asking what we share sees the folder as it
    // is now rather than as it was when this side last opened its own ZynkLink menu
    // (two images moved into the laptop's folder were invisible from the desktop,
    // 2026-09-22). Throttled: "Shared With Me" asks every device at once, and a few
    // devices opening it within seconds of each other should not each cause a walk.
    let recently_scanned: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM zynk_file_manifest
         WHERE shared_directory_id = ? AND indexed_at > datetime('now', '-5 seconds')"
    )
    .bind(share_id)
    .fetch_one(&transport.db_pool)
    .await
    .unwrap_or(0);
    if recently_scanned == 0 {
        if let Err(e) = scan_directory(&transport.db_pool, &transport.device_id(), share_id, Some(1000)).await {
            eprintln!("[ZynkLink] Rescan before file list failed, serving the last index: {}", e);
        }
    }

    // List files in the shared directory
    let response = list_files(
        &transport.db_pool,
        share_id
    ).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": e}))))?;

    serde_json::to_value(response)
        .map(Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": e.to_string()}))))
}

/// Download a file from a shared directory
async fn handle_zynklink_download(
    State(transport): State<Arc<Transport>>,
    axum::Extension(linked): axum::Extension<crate::tls::LinkedDevice>,
    Json(request): Json<serde_json::Value>,
) -> Result<axum::response::Response, (StatusCode, Json<serde_json::Value>)> {
    use tokio::io::AsyncReadExt;

    let share_id = request.get("share_id")
        .and_then(|s| s.as_i64())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Missing share_id parameter"}))))? as i32;

    let relative_path = request.get("relative_path")
        .and_then(|p| p.as_str())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Missing relative_path parameter"}))))?;

    println!("[ZynkLink] Download request for share_id: {}, path: {}", share_id, relative_path);

    if is_link_paused(&linked.device_id).await {
        return Err((StatusCode::FORBIDDEN, Json(serde_json::json!({"error": LINK_PAUSED}))));
    }
    let file_path = get_shared_file_path(
        &transport.db_pool,
        &transport.device_id(),
        share_id,
        relative_path
    ).await.map_err(|e| (StatusCode::NOT_FOUND, Json(serde_json::json!({"error": e}))))?;

    // Open the file and read metadata for the Content-Length header. Previously this
    // function read the entire file into a single Vec<u8> via tokio::fs::read(), which
    // allocated as many GBs as the file is large — a 4GB gguf transfer would allocate
    // 4GB on the sender. Now we stream 64KB chunks via futures::stream::unfold so
    // memory stays bounded regardless of file size.
    let file = tokio::fs::File::open(&file_path).await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": format!("Failed to open file: {}", e)}))))?;
    let file_size = file.metadata().await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": format!("Failed to read file metadata: {}", e)}))))?
        .len();

    let filename = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("download")
        .to_string();

    println!("[ZynkLink] Streaming {} ({} bytes) from {}", filename, file_size, file_path.display());
    if file_size == 0 {
        eprintln!("[ZynkLink] ⚠️ {} is empty on disk — the receiver will get an empty file", filename);
    }

    // Tell the page a transfer is being served, so the phone holds its screen on while it
    // sends (App.jsx listens; MainActivity.keepScreenOn; 2026-10-23). The guard travels
    // with the stream and fires "end" when the stream is dropped, whether the download
    // finished or the connection broke.
    fn emit_serving(name: &str) {
        if let Ok(guard) = crate::APP_HANDLE.lock() {
            if let Some(app) = guard.as_ref() { let _ = app.emit(name, serde_json::json!({})); }
        }
    }
    struct ServingGuard;
    impl Drop for ServingGuard { fn drop(&mut self) { emit_serving("zynklink:serving:end"); } }
    emit_serving("zynklink:serving:start");
    let stream = futures::stream::unfold((file, ServingGuard), |(mut file, guard)| async move {
        let mut buf = vec![0u8; 65536];
        match file.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(buf), (file, guard)))
            }
            Err(e) => Some((Err(e), (file, guard))),
        }
    });

    axum::response::Response::builder()
        .header("Content-Type", "application/octet-stream")
        .header("Content-Length", file_size.to_string())
        .header("Content-Disposition", format!("attachment; filename=\"{}\"", filename))
        .body(axum::body::Body::from_stream(stream))
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": e.to_string()}))))
}

/// Receive and store chat messages from a ZynkLink-paired device
async fn handle_zynklink_deliver_chat(
    State(transport): State<Arc<Transport>>,
    axum::Extension(linked): axum::Extension<crate::tls::LinkedDevice>,
    Json(messages): Json<Vec<crate::zchat::DeliverMessageData>>,
) -> Result<axum::Json<crate::zchat::DeliverMessagesResponse>, (StatusCode, String)> {
    // A linked device delivers its own messages to this device, and nothing else: not a
    // message in another device's name, and not one addressed elsewhere.
    let me = transport.device_id();
    if messages.iter().any(|m| !m.from_device_id.eq_ignore_ascii_case(&linked.device_id) || !m.to_device_id.eq_ignore_ascii_case(&me)) {
        return Err((StatusCode::FORBIDDEN, "A message was not from the linked device or not for this one".to_string()));
    }
    println!("[ZynkLink] Received {} chat message(s) for delivery", messages.len());

    // Call zchat deliver_messages function
    let result = crate::zchat::deliver_messages(&transport.db_pool, messages).await
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    println!("[ZynkLink] ✓ Delivered {} message(s)", result.received_count);
    Ok(axum::Json(result))
}

/// Handle notification that a remote device has unlinked.
/// Removes the local pairing record and emits a UI refresh event.
async fn handle_zynklink_notify_unpaired(
    State(transport): State<Arc<Transport>>,
    axum::Extension(linked): axum::Extension<crate::tls::LinkedDevice>,
) -> Result<axum::Json<serde_json::Value>, String> {
    // The device that unlinks is the one whose certificate the request came under;
    // nothing in the request can name another.
    let unlinked_device_id = linked.device_id.as_str();
    match clear_link_data(&transport, unlinked_device_id).await {
        Ok(_) => println!("[ZynkLink] ✓ Remote unlink: cleared link data for peer {}", &unlinked_device_id[..unlinked_device_id.len().min(8)]),
        Err(e) => println!("[ZynkLink] Note: clear_link_data on notify-unpaired failed (non-fatal): {}", e),
    }

    if let Ok(guard) = crate::APP_HANDLE.lock() {
        if let Some(app) = guard.as_ref() {
            let _ = app.emit("zynklink-pairing-updated", serde_json::json!({
                "unlinked": true,
                "remote_device_id": unlinked_device_id
            }));
        }
    }

    Ok(axum::Json(serde_json::json!({ "success": true })))
}

/// Clear ZynkLink pairing data for a device. Called by revoke_zynklink_pairing.
/// Preserves ZynkSync pairing if sync_paired = 1.
pub async fn clear_link_data(transport: &Transport, device_id: &str) -> Result<(), String> {
    println!("[ZynkLink] Clearing link data for device: {}", &device_id[..device_id.len().min(8)]);

    let device_uuid = uuid::Uuid::parse_str(device_id)
        .map_err(|e| format!("Invalid device ID: {}", e))?;

    let mut tx = transport.db_pool.begin().await
        .map_err(|e| format!("Failed to start link removal transaction: {}", e))?;

    // ZynkLink-specific tables

    // zynk_file_manifest — child of zynk_linked_directories
    sqlx::query("DELETE FROM zynk_file_manifest WHERE shared_directory_id IN (SELECT id FROM zynk_linked_directories WHERE device_id = ?)")
        .bind(device_id).execute(&mut *tx).await
        .map_err(|e| format!("Failed to delete file manifests: {}", e))?;

    // zynk_link_manifest — child of zynk_linked_directories
    sqlx::query("DELETE FROM zynk_link_manifest WHERE linked_directory_id IN (SELECT id FROM zynk_linked_directories WHERE device_id = ?)")
        .bind(device_id).execute(&mut *tx).await
        .map_err(|e| format!("Failed to delete link manifests: {}", e))?;

    // zynk_linked_directories
    sqlx::query("DELETE FROM zynk_linked_directories WHERE device_id = ?")
        .bind(device_id).execute(&mut *tx).await
        .map_err(|e| format!("Failed to delete linked directories: {}", e))?;

    // zynklink_codes
    sqlx::query("DELETE FROM zynklink_codes WHERE creator_device_id = ? OR accepted_by_device_id = ?")
        .bind(device_id).bind(device_id).execute(&mut *tx).await
        .map_err(|e| format!("Failed to delete ZynkLink codes: {}", e))?;

    // zynklink_pairings
    sqlx::query("DELETE FROM zynklink_pairings WHERE device1_id = ? OR device2_id = ?")
        .bind(device_id).bind(device_id).execute(&mut *tx).await
        .map_err(|e| format!("Failed to delete ZynkLink pairings: {}", e))?;

    // zchat_messages — UUID blob columns
    sqlx::query("DELETE FROM zchat_messages WHERE from_device_id = ? OR to_device_id = ?")
        .bind(device_uuid).bind(device_uuid).execute(&mut *tx).await
        .map_err(|e| format!("Failed to delete chat history: {}", e))?;

    // Check if sync pairing is still active
    let sync_paired: Option<i64> = sqlx::query_scalar(
        "SELECT sync_paired FROM zynk_devices WHERE device_id = ?"
    )
    .bind(device_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| format!("Failed to check sync_paired: {}", e))?
    .flatten();

    if sync_paired == Some(1) {
        // Sync is still active — just clear the link flag
        sqlx::query("UPDATE zynk_devices SET is_paired = 0 WHERE device_id = ?")
            .bind(device_id).execute(&mut *tx).await
            .map_err(|e| format!("Failed to clear is_paired: {}", e))?;
    } else {
        // No sync either — delete the device row entirely
        sqlx::query("DELETE FROM zynk_devices WHERE device_id = ?")
            .bind(device_id).execute(&mut *tx).await
            .map_err(|e| format!("Failed to delete device row: {}", e))?;
        // Remove from in-memory peers map (device is gone entirely)
        let mut peers_map = transport.peers.write().await;
        peers_map.remove(device_id);
        // Must drop write lock before committing
        drop(peers_map);
    }

    tx.commit().await
        .map_err(|e| format!("Failed to commit link removal: {}", e))?;

    println!("[ZynkLink] ✓ Cleared link data for device {}", &device_id[..device_id.len().min(8)]);
    Ok(())
}
