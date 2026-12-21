use sqlx::{sqlite::SqlitePoolOptions, SqlitePool};
use std::path::PathBuf;

pub fn get_app_data_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        // On Android, HOME is set to the app's data dir (e.g. /data/data/ai.containai.zynkbot).
        // The writable files directory is $HOME/files/. dirs::data_local_dir() returns
        // a read-only system path on Android, so we bypass it entirely.
        let base = std::env::var("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("/data/data/ai.containai.zynkbot"));
        let path = base.join("files").join("zynkbot");
        std::fs::create_dir_all(&path).ok();
        return path;
    }
    #[cfg(not(target_os = "android"))]
    {
        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("zynkbot");
        std::fs::create_dir_all(&data_dir).ok();
        data_dir
    }
}

pub fn get_models_dir() -> PathBuf {
    // Dev/test mode: exe lives under src-tauri/target/. The app binary sits at
    // target/debug/app, but test binaries sit one level deeper at
    // target/debug/deps/<name>-<hash>, so a fixed parent depth resolves wrongly for
    // tests. Walk upward instead and take the first real models/ directory found.
    if let Ok(exe) = std::env::current_exe() {
        let exe_str = exe.to_string_lossy();
        if exe_str.contains("/target/") || exe_str.contains("\\target\\") {
            let mut dir = exe.parent();
            while let Some(d) = dir {
                let candidate = d.join("models");
                if candidate.is_dir() {
                    return candidate;
                }
                dir = d.parent();
            }
        }
    }
    // Installed binary: models live in the app data directory
    get_app_data_dir().join("models")
}

pub fn get_db_path() -> PathBuf {
    get_app_data_dir().join("zynkbot.db")
}

pub fn get_user_profile_path() -> PathBuf {
    get_app_data_dir().join("user_profile.json")
}

/// Remove user_profile.json only if it is the Einstein demo persona (`demo_persona: true`).
/// A real user's profile is never touched. Clear All deletes the file unconditionally; the
/// sync-tombstone path that can empty a device did not, so after the 2026-09-12 test the
/// model kept addressing the user as "Albert" with no demo memories left (KI-048 follow-up).
pub fn remove_demo_persona_profile() -> bool {
    let path = get_user_profile_path();
    let Ok(text) = std::fs::read_to_string(&path) else { return false };
    let is_demo = serde_json::from_str::<serde_json::Value>(&text).ok()
        .and_then(|v| v.get("demo_persona").cloned())
        .map(|d| d.as_bool().unwrap_or(false) || d.as_str().map_or(false, |s| s.eq_ignore_ascii_case("true")))
        .unwrap_or(false);
    if is_demo && std::fs::remove_file(&path).is_ok() {
        println!("[Memory] Removed the demo persona (user_profile.json) — no memories left on this device");
        return true;
    }
    false
}

pub fn get_db_url() -> String {
    format!("sqlite://{}?mode=rwc", get_db_path().display())
}

pub async fn create_pool() -> Result<SqlitePool, sqlx::Error> {
    let url = get_db_url();
    println!("[Rust DB] Opening SQLite database: {}", url);

    // SQLite PRAGMAs that are per-connection must be set via after_connect so every
    // connection checked out of the pool gets them. Setting them only on the pool
    // object (as was done before) applies only to one connection; other connections
    // in the pool silently inherit SQLite defaults (foreign_keys=OFF, etc.).
    let pool = SqlitePoolOptions::new()
        .max_connections(20)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .after_connect(|conn, _meta| Box::pin(async move {
            sqlx::query("PRAGMA journal_mode=WAL").execute(&mut *conn).await?;
            sqlx::query("PRAGMA foreign_keys=ON").execute(&mut *conn).await?;
            sqlx::query("PRAGMA synchronous=NORMAL").execute(&mut *conn).await?;
            sqlx::query("PRAGMA busy_timeout=15000").execute(&mut *conn).await?;
            Ok(())
        }))
        .connect(&url)
        .await?;

    // Run migrations — idempotent, sqlx tracks applied versions in _sqlx_migrations
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .map_err(|e| sqlx::Error::Configuration(format!("Migration failed: {}", e).into()))?;

    println!("[Rust DB] ✅ Connected to SQLite (schema up to date)");
    Ok(pool)
}

#[allow(dead_code)]
pub async fn test_connection(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let result: (i32,) = sqlx::query_as("SELECT 1").fetch_one(pool).await?;
    println!("[Rust DB] Test query result: {}", result.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn test_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .expect("in-memory DB failed");
        sqlx::query("PRAGMA foreign_keys=ON").execute(&pool).await.unwrap();
        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .expect("migration failed");
        pool
    }

    /// The compile-time default from `.cargo/config.toml` (LIBSQLITE3_FLAGS), so every
    /// connection has it, the ninety opened without create_pool() included.
    #[tokio::test]
    async fn deleted_rows_are_overwritten_on_every_connection() {
        let pool = SqlitePoolOptions::new().connect("sqlite::memory:").await.unwrap();
        let on: (i64,) = sqlx::query_as("PRAGMA secure_delete").fetch_one(&pool).await.unwrap();
        assert_eq!(on.0, 1, "secure_delete is off: LIBSQLITE3_FLAGS=-DSQLITE_SECURE_DELETE was not applied at build");
    }

    #[tokio::test]
    async fn migration_creates_all_tables() {
        let pool = test_pool().await;
        let expected = [
            "memories", "memory_links",
            "kb_documents", "kb_chunks",
            "zynk_devices", "zynk_device_pairings", "zynk_sync_state",
            "user_sync_codes",
            "zynk_linked_directories", "zynk_file_manifest", "zynk_link_manifest",
            "zynklink_codes", "zynklink_pairings",
            "zchat_messages",
            "conversation_sessions", "conversation_messages", "message_feedback",
            "zynk_device_certificates",
            "sync_outbox", "sync_outbox_cursor", "sync_suppress", "sync_secrets", "sync_inbox_cursor", "memory_links",
            "cloud_usage",
            "zynk_pending_introductions", "zynk_removed_devices",
        ];
        for table in &expected {
            let exists: (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?"
            )
            .bind(table)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(exists.0, 1, "missing table: {}", table);
        }
    }

    #[tokio::test]
    async fn memory_relationships_view_exists() {
        let pool = test_pool().await;
        let (count,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='view' AND name='memory_relationships'"
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn can_insert_and_query_memory() {
        let pool = test_pool().await;
        sqlx::query(
            "INSERT INTO memories (content, namespace) VALUES (?, ?)"
        )
        .bind("Test memory content")
        .bind("personal")
        .execute(&pool)
        .await
        .expect("insert failed");

        let (content,): (String,) = sqlx::query_as(
            "SELECT content FROM memories WHERE namespace = ?"
        )
        .bind("personal")
        .fetch_one(&pool)
        .await
        .expect("select failed");

        assert_eq!(content, "Test memory content");
    }

    #[tokio::test]
    async fn fts5_table_exists() {
        let pool = test_pool().await;
        let (count,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM sqlite_master WHERE name='conversation_messages_fts'"
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(count, 1);
    }
}
