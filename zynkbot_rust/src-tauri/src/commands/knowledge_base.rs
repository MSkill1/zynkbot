use crate::knowledge_base;
use crate::kb_rag;
use tauri::Emitter;

/// Scan knowledge base directory and return list of files
#[tauri::command]
pub async fn scan_knowledge_base(directory: String) -> Result<Vec<knowledge_base::KnowledgeBaseFile>, String> {
    knowledge_base::scan_knowledge_base_directory(&directory)
}

/// Search knowledge base for query terms
#[tauri::command]
pub async fn search_knowledge_base(
    directory: String,
    query: String,
) -> Result<Vec<knowledge_base::KnowledgeBaseSearchResult>, String> {
    knowledge_base::search_knowledge_base(&directory, &query)
}

/// Read a specific knowledge base file
#[tauri::command]
pub async fn read_knowledge_base_file(file_path: String) -> Result<String, String> {
    knowledge_base::read_knowledge_base_file(&file_path)
}

/// Get the KB folder path for a user
#[tauri::command]
pub async fn get_kb_folder_path(user_id: String) -> Result<String, String> {
    let path = kb_rag::get_kb_folder_path(&user_id)?;
    Ok(path.to_string_lossy().to_string())
}

/// Open KB folder in file explorer (cross-platform)
#[tauri::command]
pub async fn open_kb_folder_in_explorer(user_id: String) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = user_id;
        return Err("Opening folders is not supported on Android".to_string());
    }

    #[cfg(not(target_os = "android"))]
    {
        let path = kb_rag::get_kb_folder_path(&user_id)?;
        let path_str = path.to_string_lossy().to_string();

        #[cfg(target_os = "windows")]
        let command = "explorer";
        #[cfg(target_os = "macos")]
        let command = "open";
        #[cfg(target_os = "linux")]
        let command = "xdg-open";

        std::process::Command::new(command)
            .arg(&path_str)
            .spawn()
            .map_err(|e| format!("Failed to open folder with {}: {}", command, e))?;

        println!("[KB] Opened folder: {}", path_str);
        Ok(())
    }
}

/// Open an external file in the default system editor
#[tauri::command]
pub async fn open_external_file(path: String) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = path;
        return Err("Opening files externally is not supported on Android".to_string());
    }

    #[cfg(not(target_os = "android"))]
    {
        let candidate = std::path::PathBuf::from(&path);
        let full_path = if candidate.is_absolute() {
            candidate
        } else {
            crate::db::get_app_data_dir().join(&path)
        };

        if !full_path.exists() {
            return Err(format!("File not found: {}", full_path.display()));
        }

        let path_str = full_path.to_string_lossy().to_string();

        #[cfg(target_os = "windows")]
        let command = "cmd";
        #[cfg(target_os = "windows")]
        let args = vec!["/C", "start", "", &path_str];
        #[cfg(target_os = "macos")]
        let command = "open";
        #[cfg(target_os = "macos")]
        let args = vec![&path_str];
        #[cfg(target_os = "linux")]
        let command = "xdg-open";
        #[cfg(target_os = "linux")]
        let args = vec![&path_str];

        std::process::Command::new(command)
            .args(&args)
            .spawn()
            .map_err(|e| format!("Failed to open file: {}", e))?;

        println!("[External] Opened file: {}", path_str);
        Ok(())
    }
}

/// Open an external folder in the system file explorer
#[tauri::command]
pub async fn open_external_folder(path: String) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = path;
        return Err("Opening folders is not supported on Android".to_string());
    }

    #[cfg(not(target_os = "android"))]
    {
        let candidate = std::path::PathBuf::from(&path);
        let full_path = if candidate.is_absolute() {
            candidate
        } else {
            crate::db::get_app_data_dir().join(&path)
        };

        if !full_path.exists() {
            return Err(format!("Folder not found: {}", full_path.display()));
        }

        let path_str = full_path.to_string_lossy().to_string();

        #[cfg(target_os = "windows")]
        let command = "explorer";
        #[cfg(target_os = "macos")]
        let command = "open";
        #[cfg(target_os = "linux")]
        let command = "xdg-open";

        std::process::Command::new(command)
            .arg(&path_str)
            .spawn()
            .map_err(|e| format!("Failed to open folder: {}", e))?;

        println!("[External] Opened folder: {}", path_str);
        Ok(())
    }
}

/// Open a URL in the default system browser
#[tauri::command]
pub async fn open_external_url(url: String) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = url;
        return Err("Opening URLs externally is not supported on Android".to_string());
    }

    #[cfg(not(target_os = "android"))]
    {
        #[cfg(target_os = "windows")]
        let command = "start";
        #[cfg(target_os = "macos")]
        let command = "open";
        #[cfg(target_os = "linux")]
        let command = "xdg-open";

        std::process::Command::new(command)
            .arg(&url)
            .spawn()
            .map_err(|e| format!("Failed to open URL: {}", e))?;

        println!("[External] Opened URL: {}", url);
        Ok(())
    }
}

/// Index a document: chunk it, generate embeddings, store in vector DB
#[tauri::command]
pub async fn index_kb_document(
    app: tauri::AppHandle,
    user_id: String,
    file_path: String,
) -> Result<i32, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Database connection failed: {}", e))?;

    let progress_cb: Box<dyn Fn(usize, usize) + Send + Sync> = Box::new(move |current, total| {
        let _ = app.emit("kb:indexing_progress", serde_json::json!({ "current": current, "total": total }));
    });

    kb_rag::index_document(&pool, &user_id, &file_path, Some(progress_cb)).await
}

/// List all indexed KB documents for a user
#[tauri::command]
pub async fn list_kb_documents(user_id: String) -> Result<Vec<kb_rag::KBDocument>, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Database connection failed: {}", e))?;

    kb_rag::list_kb_documents(&pool, &user_id).await
}

/// Remove a document from the index
#[tauri::command]
pub async fn remove_kb_document(user_id: String, file_path: String) -> Result<(), String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Database connection failed: {}", e))?;

    kb_rag::remove_document_index(&pool, &user_id, &file_path).await
}

/// Remove a file from the Knowledge Base for good: its index and the copy in the KB
/// folder. The trash in the manager only forgot the contents and the file came back
/// as "available to index", with no way to get rid of it on a phone (Matt, 2026-09-20).
#[tauri::command]
pub async fn delete_kb_file(user_id: String, file_path: String) -> Result<(), String> {
    let kb_dir = kb_rag::get_kb_folder_path(&user_id)?;
    let target = std::path::Path::new(&file_path);
    let inside = match (target.canonicalize(), kb_dir.canonicalize()) {
        (Ok(t), Ok(d)) => t.starts_with(&d),
        _ => false,
    };
    if !inside {
        return Err("Only files inside the Knowledge Base folder can be deleted here".to_string());
    }
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Database connection failed: {}", e))?;
    // Not indexed is fine; the file is what we are removing.
    let _ = kb_rag::remove_document_index(&pool, &user_id, &file_path).await;
    std::fs::remove_file(target).map_err(|e| format!("Could not delete the file: {}", e))
}

/// Clear all indexed documents for a user
#[tauri::command]
pub async fn clear_all_kb_documents(user_id: String) -> Result<i64, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Database connection failed: {}", e))?;

    kb_rag::clear_all_documents(&pool, &user_id).await
}

/// Semantic search in knowledge base
#[tauri::command]
pub async fn search_kb(
    user_id: String,
    query: String,
    top_k: Option<usize>,
) -> Result<Vec<kb_rag::KBSearchResult>, String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Database connection failed: {}", e))?;

    let k = top_k.unwrap_or(10);
    kb_rag::search_kb_chunks(&pool, &user_id, &query, k, false).await
}

#[tauri::command]
pub async fn index_snapin_notes(
    patient_name: String,
    session_title: String,
    notes_content: String,
    user_id: String,
) -> Result<String, String> {
    let safe_patient = patient_name
        .to_lowercase()
        .replace(" ", "_")
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect::<String>();

    let safe_session = session_title
        .replace(" ", "_")
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
        .collect::<String>();

    let file_path = format!(
        "snap_ins/therapist/{}/{}.txt",
        safe_patient,
        safe_session
    );

    println!("[Snap-in] Indexing notes at path: {}", file_path);

    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url())
        .await
        .map_err(|e| format!("Database connection failed: {}", e))?;

    kb_rag::index_text_as_document(
        &pool,
        &user_id,
        &file_path,
        &notes_content
    ).await?;

    println!("[Snap-in] Successfully indexed notes for {}", patient_name);

    Ok(format!(
        "✅ Session notes indexed for {}\nStored at: {}",
        patient_name,
        file_path
    ))
}

/// The commands a screen calls, on a data folder of the test's own. The commands that
/// open a folder, a file or a web address in another program are left out: a test must
/// not open anything on the screen. Every text is made up.
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    const FENCE: &str = "The fence along the north side needs twelve cedar posts. Each post is set in gravel, \
not concrete, so that water drains away. The gate hangs on the third post from the road.";
    const BREAD: &str = "Sourdough needs a starter that is fed twice a day. Bake the loaf at 230 degrees for \
forty minutes, with the lid on for the first twenty.";

    /// A data folder of its own for one test, removed when the test ends.
    struct Home { dir: std::path::PathBuf, pool: sqlx::SqlitePool }

    impl Home {
        async fn new() -> Home {
            let dir = std::env::temp_dir().join(format!("zynkbot-kb-commands-{}", uuid::Uuid::new_v4()));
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

        /// A file in that person's Knowledge Base folder; its full path.
        fn file(&self, user: &str, name: &str, text: &str) -> String {
            let folder = kb_rag::get_kb_folder_path(user).unwrap();
            assert!(folder.starts_with(&self.dir), "the Knowledge Base folder is outside the test folder");
            let path = folder.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path.to_string_lossy().to_string()
        }

        async fn index(&self, user: &str, path: &str) -> i32 {
            kb_rag::index_document(&self.pool, user, path, None).await.expect("index the file")
        }

        async fn count(&self, sql: &str) -> i64 {
            sqlx::query_scalar::<_, i64>(sql).fetch_one(&self.pool).await.unwrap()
        }
    }

    impl Drop for Home {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); }
    }

    fn on_a_new_database<F: std::future::Future<Output = ()>>(f: F) {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(f)
    }

    fn names(list: &[kb_rag::KBDocument]) -> Vec<&str> {
        list.iter().map(|d| d.file_name.as_str()).collect()
    }

    #[test]
    fn a_file_in_the_folder_is_indexed_listed_and_found_by_what_it_says() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let folder = get_kb_folder_path("sam".into()).await.unwrap();
            assert!(folder.ends_with("knowledge_base/sam") && std::path::Path::new(&folder).is_dir());
            let fence = home.file("sam", "fence.txt", FENCE);
            let bread = home.file("sam", "bread.md", BREAD);

            // The screen is told how far the indexing is: nothing done of all, then all of all.
            let steps: Arc<Mutex<Vec<(usize, usize)>>> = Arc::new(Mutex::new(Vec::new()));
            let seen = Arc::clone(&steps);
            let id = kb_rag::index_document(&home.pool, "sam", &fence,
                Some(Box::new(move |done, all| seen.lock().unwrap().push((done, all))))).await.unwrap();
            let steps = steps.lock().unwrap().clone();
            let all = steps[0].1;
            assert!(all >= 1);
            assert_eq!((steps[0], *steps.last().unwrap()), ((0, all), (all, all)));
            home.index("sam", &bread).await;

            let listed = list_kb_documents("sam".into()).await.unwrap();
            assert_eq!(names(&listed), ["bread.md", "fence.txt"]);
            let doc = &listed[1];
            assert_eq!((doc.id, doc.user_id.as_str(), doc.file_path.as_str()), (id, "sam", fence.as_str()));
            assert_eq!(doc.file_size, FENCE.len() as i64);
            assert_eq!(doc.chunk_count as usize, all);
            assert_eq!(doc.status, "indexed");
            assert!(doc.error_message.as_deref().unwrap_or("").is_empty(), "an indexed file carries an error message");

            // Found by what it says, in other words than its own.
            let found = search_kb("sam".into(), "How many posts does the fence need?".into(), Some(1)).await.unwrap();
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].file_name, "fence.txt");
            assert_eq!(found[0].file_path, fence);
            assert!(found[0].content.contains("twelve cedar posts"));
            let found = search_kb("sam".into(), "How long does the loaf stay in the oven?".into(), None).await.unwrap();
            assert_eq!(found[0].file_name, "bread.md");

            // Another person's folder holds nothing, and a search of it finds nothing.
            assert!(list_kb_documents("alex".into()).await.unwrap().is_empty());
            assert!(search_kb("alex".into(), "fence posts".into(), None).await.unwrap().is_empty());
        });
    }

    #[test]
    fn the_apps_own_pages_are_searched_only_when_asked_and_never_listed() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            kb_rag::index_text_as_document(&home.pool, "_system", "docs/guide.md",
                "The Tour button is at the top of Getting Started.").await.unwrap();

            let with = kb_rag::search_kb_chunks(&home.pool, "sam", "Where is the Tour button?", 5, true).await.unwrap();
            assert_eq!(with.len(), 1);
            assert_eq!(with[0].file_name, "guide.md");
            let without = kb_rag::search_kb_chunks(&home.pool, "sam", "Where is the Tour button?", 5, false).await.unwrap();
            assert!(without.is_empty());
            assert!(list_kb_documents("_system".into()).await.unwrap().is_empty());
            assert!(list_kb_documents("sam".into()).await.unwrap().is_empty());
        });
    }

    #[test]
    fn indexing_a_file_again_replaces_what_was_indexed() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let path = home.file("sam", "fence.txt", FENCE);
            let first = home.index("sam", &path).await;

            // The file is rewritten, and is now long enough for several pieces.
            let longer = "The gravel for the path comes on Friday. Rake it level before the roller goes over it. ".repeat(20);
            std::fs::write(&path, &longer).unwrap();
            let second = home.index("sam", &path).await;
            assert_eq!(second, first, "the same file became a second document");

            let listed = list_kb_documents("sam".into()).await.unwrap();
            assert_eq!(names(&listed), ["fence.txt"]);
            assert_eq!(listed[0].file_size, longer.len() as i64);
            assert!(listed[0].chunk_count >= 2);
            assert_eq!(home.count("SELECT COUNT(*) FROM kb_chunks").await, listed[0].chunk_count as i64);
            // Nothing of the old text is left, in the pieces or in the word index.
            assert_eq!(home.count("SELECT COUNT(*) FROM kb_chunks WHERE content LIKE '%cedar%'").await, 0);
            assert_eq!(home.count("SELECT COUNT(*) FROM kb_chunks_fts WHERE kb_chunks_fts MATCH 'cedar'").await, 0);
            assert!(home.count("SELECT COUNT(*) FROM kb_chunks_fts WHERE kb_chunks_fts MATCH 'gravel'").await >= 2);
        });
    }

    #[test]
    fn forgetting_a_file_leaves_it_in_the_folder_and_deleting_takes_it_away() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let fence = home.file("sam", "fence.txt", FENCE);
            let bread = home.file("sam", "bread.md", BREAD);
            home.index("sam", &fence).await;
            home.index("sam", &bread).await;

            // Forgotten: out of the index, still in the folder. One never indexed is no error.
            remove_kb_document("sam".into(), fence.clone()).await.unwrap();
            assert_eq!(names(&list_kb_documents("sam".into()).await.unwrap()), ["bread.md"]);
            assert!(std::path::Path::new(&fence).exists());
            assert_eq!(home.count("SELECT COUNT(*) FROM kb_chunks WHERE content LIKE '%cedar%'").await, 0);
            remove_kb_document("sam".into(), fence.clone()).await.unwrap();

            // Deleted: out of the index and out of the folder, indexed or not.
            delete_kb_file("sam".into(), bread.clone()).await.unwrap();
            assert!(!std::path::Path::new(&bread).exists());
            assert!(list_kb_documents("sam".into()).await.unwrap().is_empty());
            assert_eq!(home.count("SELECT COUNT(*) FROM kb_chunks").await, 0);
            delete_kb_file("sam".into(), fence.clone()).await.unwrap();
            assert!(!std::path::Path::new(&fence).exists());
        });
    }

    #[test]
    fn only_a_file_inside_ones_own_folder_can_be_deleted() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let refusal = "Only files inside the Knowledge Base folder can be deleted here";
            let own = home.file("sam", "fence.txt", FENCE);
            let folder = get_kb_folder_path("sam".into()).await.unwrap();

            // A file elsewhere, named outright and named by climbing out of the folder.
            let elsewhere = home.dir.join("zynkbot").join("notes.txt");
            std::fs::write(&elsewhere, "Not a Knowledge Base file").unwrap();
            assert_eq!(delete_kb_file("sam".into(), elsewhere.to_string_lossy().to_string()).await.unwrap_err(), refusal);
            assert_eq!(delete_kb_file("sam".into(), format!("{}/../../notes.txt", folder)).await.unwrap_err(), refusal);
            assert!(elsewhere.exists());

            // Another person's file, and a file that is not there.
            assert_eq!(delete_kb_file("alex".into(), own.clone()).await.unwrap_err(), refusal);
            assert!(std::path::Path::new(&own).exists());
            assert_eq!(delete_kb_file("sam".into(), format!("{}/gone.txt", folder)).await.unwrap_err(), refusal);
        });
    }

    #[test]
    fn clearing_takes_one_persons_documents_and_their_pieces() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let fence = home.file("sam", "fence.txt", FENCE);
            let bread = home.file("sam", "bread.md", BREAD);
            let other = home.file("alex", "bread.md", BREAD);
            home.index("sam", &fence).await;
            home.index("sam", &bread).await;
            home.index("alex", &other).await;

            assert_eq!(clear_all_kb_documents("sam".into()).await.unwrap(), 2);
            assert!(list_kb_documents("sam".into()).await.unwrap().is_empty());
            assert_eq!(names(&list_kb_documents("alex".into()).await.unwrap()), ["bread.md"]);
            assert_eq!(home.count("SELECT COUNT(*) FROM kb_chunks").await,
                home.count("SELECT COALESCE(SUM(chunk_count), 0) FROM kb_documents").await, "pieces were left behind");
            assert_eq!(home.count("SELECT COUNT(*) FROM kb_chunks_fts WHERE kb_chunks_fts MATCH 'cedar'").await, 0);
            // The files themselves are not touched.
            assert!(std::path::Path::new(&fence).exists() && std::path::Path::new(&bread).exists());
            assert_eq!(clear_all_kb_documents("sam".into()).await.unwrap(), 0);
        });
    }

    #[test]
    fn the_folder_scan_lists_the_kinds_of_file_the_app_reads() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            home.file("sam", "fence.txt", FENCE);
            home.file("sam", "bread.md", BREAD);
            home.file("sam", "plans/gate.PDF", "not a real one, only listed");
            home.file("sam", "tool.exe", "not listed");
            home.file("sam", "no_ending", "not listed");
            let folder = get_kb_folder_path("sam".into()).await.unwrap();

            let mut found = scan_knowledge_base(folder.clone()).await.unwrap();
            found.sort_by(|a, b| a.name.cmp(&b.name));
            assert_eq!(found.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["bread.md", "fence.txt", "gate.PDF"]);
            assert_eq!(found[1].size, FENCE.len() as u64);
            assert_eq!(found[1].file_type, "txt");
            assert!(found[2].path.ends_with("plans/gate.PDF"));
            assert!(found[1].modified.parse::<u64>().is_ok(), "the time a file was changed, in seconds");

            assert!(scan_knowledge_base(format!("{}/nowhere", folder)).await.unwrap_err().contains("Directory does not exist"));
            assert!(scan_knowledge_base(found[1].path.clone()).await.unwrap_err().contains("Path is not a directory"));
        });
    }

    #[test]
    fn a_snap_ins_notes_are_indexed_under_a_path_made_from_their_names() {
        let _env = crate::chat_harness_tests::hold_env();
        on_a_new_database(async {
            let home = Home::new().await;
            let said = index_snapin_notes("Sam Example-Lee".into(), "Session 3: the plan!".into(),
                "Talked about the fence project and a plan for the week.".into(), "alex".into()).await.unwrap();
            let path = "snap_ins/therapist/sam_examplelee/Session_3_the_plan.txt";
            assert!(said.contains("Sam Example-Lee") && said.contains(path), "{}", said);

            let listed = list_kb_documents("alex".into()).await.unwrap();
            assert_eq!(listed.len(), 1);
            assert_eq!((listed[0].file_path.as_str(), listed[0].status.as_str()), (path, "indexed"));
            assert_eq!(home.count("SELECT COUNT(*) FROM kb_chunks").await, listed[0].chunk_count as i64);
            // Such notes are not part of what a Knowledge Base search reads.
            assert!(search_kb("alex".into(), "the fence project".into(), None).await.unwrap().is_empty());
        });
    }
}
