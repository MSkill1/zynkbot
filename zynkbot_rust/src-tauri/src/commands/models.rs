use serde::{Deserialize, Serialize};
use tauri::Emitter;

#[derive(Serialize, Deserialize, Clone)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub model_type: String,
}

/// Get available models — scans for API keys and local GGUF files
#[tauri::command]
pub async fn get_models() -> Result<Vec<ModelInfo>, String> {
    let mut models = Vec::new();

    if std::env::var("ANTHROPIC_API_KEY").is_ok() {
        models.push(ModelInfo {
            id: "anthropic".to_string(),
            name: "Anthropic Claude".to_string(),
            model_type: "api".to_string(),
        });
    }

    if std::env::var("OPENAI_API_KEY").is_ok() {
        models.push(ModelInfo {
            id: "openai".to_string(),
            name: "OpenAI GPT".to_string(),
            model_type: "api".to_string(),
        });
    }

    if std::env::var("XAI_API_KEY").is_ok() {
        models.push(ModelInfo {
            id: "xai".to_string(),
            name: "xAI Grok".to_string(),
            model_type: "api".to_string(),
        });
    }

    if std::env::var("MISTRAL_API_KEY").is_ok() {
        models.push(ModelInfo {
            id: "mistral".to_string(),
            name: "Mistral".to_string(),
            model_type: "api".to_string(),
        });
    }

    if std::env::var("CUSTOM_API_URL").is_ok() {
        let model_name = std::env::var("CUSTOM_MODEL")
            .unwrap_or_else(|_| "custom model".to_string());
        models.push(ModelInfo {
            id: "custom".to_string(),
            name: format!("Custom / Ollama ({})", model_name),
            model_type: "api".to_string(),
        });
    }

    if let Ok(model_path) = std::env::var("LOCAL_MODEL_PATH") {
        let model_name = std::path::Path::new(&model_path)
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("Local Model");

        models.push(ModelInfo {
            id: model_path.clone(),
            name: model_name.to_string(),
            model_type: "local".to_string(),
        });
    }

    let user_models_dir = crate::db::get_models_dir().join("user");

    println!("[RUST] Scanning for user models in: {}", user_models_dir.display());

    if let Ok(entries) = std::fs::read_dir(&user_models_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(extension) = path.extension() {
                    if extension.eq_ignore_ascii_case("gguf") {
                        let model_name = path.file_stem()
                            .and_then(|n| n.to_str())
                            .unwrap_or("Local Model");

                        let model_path = path.to_string_lossy().to_string();

                        if !models.iter().any(|m| m.id == model_path) {
                            println!("[RUST] Found local chat model: {}", model_name);
                            models.push(ModelInfo {
                                id: model_path,
                                name: model_name.to_string(),
                                model_type: "local".to_string(),
                            });
                        }
                    }
                }
            }
        }
    } else {
        eprintln!("[RUST] User models directory not found: {}", user_models_dir.display());
        eprintln!("[RUST] Create it with: mkdir -p {}", user_models_dir.display());
    }

    Ok(models)
}

/// Open the local models/user/ folder in the system file manager
#[tauri::command]
pub async fn open_models_folder() -> Result<(), String> {
    let user_models_dir = crate::db::get_models_dir().join("user");

    if !user_models_dir.exists() {
        std::fs::create_dir_all(&user_models_dir)
            .map_err(|e| format!("Failed to create models directory: {}", e))?;
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(user_models_dir)
            .spawn()
            .map_err(|e| format!("Failed to open folder: {}", e))?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(user_models_dir)
            .spawn()
            .map_err(|e| format!("Failed to open folder: {}", e))?;
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(user_models_dir)
            .spawn()
            .map_err(|e| format!("Failed to open folder: {}", e))?;
    }

    Ok(())
}

/// List all downloaded user model filenames
#[tauri::command]
pub async fn list_user_models() -> Result<Vec<String>, String> {
    let user_models_dir = crate::db::get_models_dir().join("user");
    let mut names = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&user_models_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(ext) = path.extension() {
                    if ext.eq_ignore_ascii_case("gguf") {
                        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                            names.push(name.to_string());
                        }
                    }
                }
            }
        }
    }
    Ok(names)
}

/// One model file on this device, for the Current Model page's list (2026-10-23).
#[derive(Debug, serde::Serialize)]
pub struct LocalModelFile {
    pub filename: String,
    pub path: String,
    pub size_bytes: u64,
}

/// The model files the engine can see, with sizes. Until 2026-10-23 a phone had no
/// way to see or remove a model once it was on the device (Matt: "I don't even know
/// where that folder is").
#[tauri::command]
pub async fn list_local_model_files() -> Result<Vec<LocalModelFile>, String> {
    let user_models_dir = crate::db::get_models_dir().join("user");
    let mut files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&user_models_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || !path.extension().map_or(false, |e| e.eq_ignore_ascii_case("gguf")) { continue; }
            let Some(filename) = path.file_name().and_then(|n| n.to_str()) else { continue };
            let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            files.push(LocalModelFile { filename: filename.to_string(), path: path.to_string_lossy().to_string(), size_bytes });
        }
    }
    files.sort_by(|a, b| a.filename.to_lowercase().cmp(&b.filename.to_lowercase()));
    Ok(files)
}

/// The folder the engine scans for models, created if missing. The desktop downloads a
/// model from a linked device straight into it; a phone downloads into its share folder
/// first (so the model can be passed on) and then installs it from there.
#[tauri::command]
pub async fn models_user_dir() -> Result<String, String> {
    let dir = crate::db::get_models_dir().join("user");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create the models folder: {}", e))?;
    Ok(dir.to_string_lossy().to_string())
}

/// Make a model file available to the engine without taking it away from where it is
/// (Matt, 2026-10-23: a model in the share folder stays there so it can be traded on
/// over Wi-Fi). The file is linked into the models folder, which lists the same file
/// in two places while using the space once; when the two folders are on different
/// filesystems it is copied instead. Returns the installed path and how it got there.
#[tauri::command]
pub async fn add_model_from_file(path: String) -> Result<serde_json::Value, String> {
    let models_user = crate::db::get_models_dir().join("user");
    let (installed, how) = install_model_file(std::path::Path::new(&path), &models_user)?;
    println!("[RUST] Model {} ({}): {}", installed.display(), how, path);
    Ok(serde_json::json!({ "path": installed.to_string_lossy(), "how": how }))
}

pub(crate) fn install_model_file(src: &std::path::Path, models_user: &std::path::Path) -> Result<(std::path::PathBuf, &'static str), String> {
    if !src.is_file() { return Err(format!("Model file not found: {}", src.display())); }
    if !src.extension().map_or(false, |e| e.eq_ignore_ascii_case("gguf")) {
        return Err("Only .gguf model files can be added".to_string());
    }
    let filename = src.file_name().ok_or("Model file has no name")?;
    std::fs::create_dir_all(models_user).map_err(|e| format!("Could not create the models folder: {}", e))?;
    let dest = models_user.join(filename);
    if dest.exists() {
        let same = match (std::fs::canonicalize(src), std::fs::canonicalize(&dest)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        let same = same || same_file(src, &dest);
        if same { return Ok((dest, "already")); }
        return Err(format!("A model named {} is already installed; remove it first", filename.to_string_lossy()));
    }
    match std::fs::hard_link(src, &dest) {
        Ok(()) => Ok((dest, "linked")),
        Err(_) => {
            std::fs::copy(src, &dest).map_err(|e| format!("Could not copy the model into the models folder: {}", e))?;
            Ok((dest, "copied"))
        }
    }
}

#[cfg(unix)]
fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(ma), Ok(mb)) => ma.dev() == mb.dev() && ma.ino() == mb.ino(),
        _ => false,
    }
}
#[cfg(not(unix))]
fn same_file(_a: &std::path::Path, _b: &std::path::Path) -> bool { false }

/// Move a model out of the models folder to a place the user chose (desktop "Move to…";
/// Android does this through the system picker in MainActivity). A rename when the
/// destination is on the same filesystem, otherwise copy then delete.
#[tauri::command]
pub async fn move_user_model(filename: String, destination_path: String) -> Result<String, String> {
    let models_user = crate::db::get_models_dir().join("user");
    let dest = move_model_file(&models_user, &filename, std::path::Path::new(&destination_path))?;
    println!("[RUST] Moved user model {} to {}", filename, dest.display());
    Ok(dest.to_string_lossy().to_string())
}

pub(crate) fn move_model_file(models_user: &std::path::Path, filename: &str, destination: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let src = models_user.join(filename);
    if !src.starts_with(models_user) || filename.contains('/') || filename.contains('\\') {
        return Err("Invalid filename".to_string());
    }
    if !src.is_file() { return Err(format!("Model file not found: {}", filename)); }
    let dest = if destination.is_dir() { destination.join(filename) } else { destination.to_path_buf() };
    if dest.exists() { return Err(format!("{} already exists", dest.display())); }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Could not create {}: {}", parent.display(), e))?;
    }
    if std::fs::rename(&src, &dest).is_err() {
        std::fs::copy(&src, &dest).map_err(|e| format!("Could not copy the model: {}", e))?;
        std::fs::remove_file(&src).map_err(|e| format!("Copied, but could not remove the original: {}", e))?;
    }
    Ok(dest)
}

#[cfg(test)]
mod model_file_tests {
    use super::*;
    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("zynk_model_files_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn a_model_in_the_share_is_linked_not_moved_and_adding_again_is_a_no_op() {
        let d = scratch("link");
        let share = d.join("share"); let models = d.join("models/user");
        std::fs::create_dir_all(&share).unwrap();
        let src = share.join("tiny.gguf"); std::fs::write(&src, b"GGUF").unwrap();
        let (dest, how) = install_model_file(&src, &models).unwrap();
        assert!(src.is_file(), "the share copy stays");
        assert_eq!(std::fs::read(&dest).unwrap(), b"GGUF");
        assert!(how == "linked" || how == "copied");
        let (_, again) = install_model_file(&src, &models).unwrap();
        assert_eq!(again, "already");
        let other = share.join("other.txt"); std::fs::write(&other, b"x").unwrap();
        assert!(install_model_file(&other, &models).is_err(), "only .gguf");
    }
    #[test]
    fn a_different_file_with_the_same_name_is_refused() {
        let d = scratch("clash");
        let models = d.join("models/user"); std::fs::create_dir_all(&models).unwrap();
        std::fs::write(models.join("m.gguf"), b"installed").unwrap();
        let src = d.join("m.gguf"); std::fs::write(&src, b"different").unwrap();
        let err = install_model_file(&src, &models).unwrap_err();
        assert!(err.contains("already installed"), "{}", err);
    }
    #[test]
    fn moving_a_model_out_leaves_the_models_folder_and_refuses_bad_names() {
        let d = scratch("move");
        let models = d.join("models/user"); std::fs::create_dir_all(&models).unwrap();
        std::fs::write(models.join("m.gguf"), b"GGUF").unwrap();
        let out = d.join("elsewhere");
        let dest = move_model_file(&models, "m.gguf", &out.join("kept.gguf")).unwrap();
        assert_eq!(dest, out.join("kept.gguf"));
        assert!(!models.join("m.gguf").exists());
        assert_eq!(std::fs::read(&dest).unwrap(), b"GGUF");
        assert!(move_model_file(&models, "../m.gguf", &out).is_err());
        assert!(move_model_file(&models, "missing.gguf", &out).is_err());
    }
}

/// Delete a user model file by filename
#[tauri::command]
pub async fn delete_user_model(filename: String) -> Result<(), String> {
    let user_models_dir = crate::db::get_models_dir().join("user");
    let path = user_models_dir.join(&filename);

    if !path.starts_with(&user_models_dir) {
        return Err("Invalid filename".to_string());
    }
    if !path.exists() {
        return Err(format!("Model file not found: {}", filename));
    }

    std::fs::remove_file(&path)
        .map_err(|e| format!("Failed to delete model: {}", e))?;

    println!("[RUST] Deleted user model: {}", filename);
    Ok(())
}

/// Get configured API keys (returns values for current session)
#[tauri::command]
pub async fn get_api_keys() -> Result<serde_json::Value, String> {
    let mut keys = serde_json::Map::new();

    if let Ok(key) = std::env::var("ANTHROPIC_API_KEY") {
        keys.insert("ANTHROPIC_API_KEY".to_string(), serde_json::json!(key));
    }
    if let Ok(key) = std::env::var("OPENAI_API_KEY") {
        keys.insert("OPENAI_API_KEY".to_string(), serde_json::json!(key));
    }
    if let Ok(key) = std::env::var("XAI_API_KEY") {
        keys.insert("XAI_API_KEY".to_string(), serde_json::json!(key));
    }
    if let Ok(url) = std::env::var("CUSTOM_API_URL") {
        keys.insert("CUSTOM_API_URL".to_string(), serde_json::json!(url));
    }
    if let Ok(key) = std::env::var("CUSTOM_API_KEY") {
        keys.insert("CUSTOM_API_KEY".to_string(), serde_json::json!(key));
    }
    if let Ok(model) = std::env::var("CUSTOM_MODEL") {
        keys.insert("CUSTOM_MODEL".to_string(), serde_json::json!(model));
    }
    if let Ok(model) = std::env::var("ANTHROPIC_MODEL") {
        keys.insert("ANTHROPIC_MODEL".to_string(), serde_json::json!(model));
    }
    if let Ok(model) = std::env::var("OPENAI_MODEL") {
        keys.insert("OPENAI_MODEL".to_string(), serde_json::json!(model));
    }
    if let Ok(model) = std::env::var("XAI_MODEL") {
        keys.insert("XAI_MODEL".to_string(), serde_json::json!(model));
    }
    if let Ok(key) = std::env::var("MISTRAL_API_KEY") {
        keys.insert("MISTRAL_API_KEY".to_string(), serde_json::json!(key));
    }
    if let Ok(model) = std::env::var("MISTRAL_MODEL") {
        keys.insert("MISTRAL_MODEL".to_string(), serde_json::json!(model));
    }
    // Web search for local models (2026-10-27).
    for k in ["BRAVE_SEARCH_API_KEY", "SEARXNG_URL"] {
        if let Ok(v) = std::env::var(k) {
            keys.insert(k.to_string(), serde_json::json!(v));
        }
    }
    if let Ok(v) = std::env::var("R2_ENDPOINT") {
        keys.insert("R2_ENDPOINT".to_string(), serde_json::json!(v));
    }
    if let Ok(v) = std::env::var("R2_ACCESS_KEY_ID") {
        keys.insert("R2_ACCESS_KEY_ID".to_string(), serde_json::json!(v));
    }
    if let Ok(v) = std::env::var("R2_SECRET_ACCESS_KEY") {
        keys.insert("R2_SECRET_ACCESS_KEY".to_string(), serde_json::json!(v));
    }
    if let Ok(v) = std::env::var("R2_BUCKET") {
        keys.insert("R2_BUCKET".to_string(), serde_json::json!(v));
    }
    Ok(serde_json::json!(keys))
}

/// What a check of a newly pasted OpenAI key found (the first-run walk, 2026-12-11).
/// `models` is the status of a request for the model list, which only needs a key that
/// OpenAI accepts. `chat` is the status and body of one tiny chat request, which also
/// needs credit on the account. Ok("ok"): accepted and able to answer. Ok("no_credit"):
/// the key is right and the account has no credit yet. Err: a sentence for the person.
/// A chat answer that is neither success nor "no credit" does not fail the check: the
/// key was accepted, and the cause (a model not offered to this account, a busy
/// minute) is not one a newcomer can act on here.
pub(crate) fn openai_key_verdict(models: u16, chat: Option<(u16, &str)>) -> Result<&'static str, String> {
    match models {
        200..=299 => {}
        401 | 403 => return Err("OpenAI did not accept this key. Copy it again, whole, from the page where you made it.".to_string()),
        429 => return Err("OpenAI is busy or limiting requests just now. Try again in a minute.".to_string()),
        other => return Err(format!("OpenAI answered with an error (status {}). Try again in a minute.", other)),
    }
    match chat {
        Some((429, body)) if body.contains("insufficient_quota") || body.contains("billing") => Ok("no_credit"),
        _ => Ok("ok"),
    }
}

/// Check an OpenAI key before it is saved: one request for the model list and one chat
/// request of two words. Nothing of the person's is sent, and the key is never logged.
#[tauri::command]
pub async fn check_openai_key(value: String) -> Result<String, String> {
    let key = value.trim();
    if key.is_empty() {
        return Err("Paste the key first.".to_string());
    }
    let unreachable = |_| "Could not reach OpenAI. Check the internet connection and try again.".to_string();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let models = client.get("https://api.openai.com/v1/models").bearer_auth(key).send().await.map_err(unreachable)?;
    let models_status = models.status().as_u16();
    if !(200..=299).contains(&models_status) {
        return openai_key_verdict(models_status, None).map(str::to_string);
    }
    let chat = client
        .post("https://api.openai.com/v1/chat/completions")
        .bearer_auth(key)
        .json(&serde_json::json!({
            "model": "gpt-6-luna",
            "messages": [{ "role": "user", "content": "Say OK" }],
            "max_completion_tokens": 16
        }))
        .send()
        .await;
    let chat = match chat {
        Ok(r) => {
            let status = r.status().as_u16();
            let body = r.text().await.unwrap_or_default();
            Some((status, body))
        }
        Err(_) => None,
    };
    println!("[API Keys] OpenAI key check: models {}, chat {:?}", models_status, chat.as_ref().map(|c| c.0));
    openai_key_verdict(models_status, chat.as_ref().map(|(s, b)| (*s, b.as_str()))).map(str::to_string)
}

#[cfg(test)]
mod key_check_tests {
    use super::openai_key_verdict;

    #[test]
    fn a_key_openai_refuses_is_said_plainly_and_nothing_else_is_asked() {
        let e = openai_key_verdict(401, None).unwrap_err();
        assert!(e.contains("did not accept this key"));
        assert!(openai_key_verdict(500, None).unwrap_err().contains("status 500"));
        assert!(openai_key_verdict(429, None).unwrap_err().contains("Try again"));
    }

    #[test]
    fn an_accepted_key_with_no_credit_is_told_apart_from_one_that_can_answer() {
        let no_credit = r#"{"error":{"message":"You exceeded your current quota","type":"insufficient_quota","code":"insufficient_quota"}}"#;
        assert_eq!(openai_key_verdict(200, Some((429, no_credit))), Ok("no_credit"));
        assert_eq!(openai_key_verdict(200, Some((200, "{}"))), Ok("ok"));
        // A busy minute, a model this account is not offered, or no answer at all: the key
        // was accepted, so the walk goes on.
        assert_eq!(openai_key_verdict(200, Some((429, r#"{"error":{"type":"rate_limit_exceeded"}}"#))), Ok("ok"));
        assert_eq!(openai_key_verdict(200, Some((404, "{}"))), Ok("ok"));
        assert_eq!(openai_key_verdict(200, None), Ok("ok"));
    }
}

/// Set an API key in the .env file and current session
#[tauri::command]
pub async fn set_api_key(key: String, value: String) -> Result<(), String> {
    println!("[API Keys] Saving {} (value length: {} chars)", key, value.len());
    apply_env_key(&key, &value)?;
    if PROPAGATABLE_KEYS.contains(&key.as_str()) {
        record_secret(&key, Some(&value)).await;
    }
    println!("[API Keys] ✅ Saved {}", key);
    Ok(())
}

/// Persist the model/backend the user selected in the app so paths that cannot see
/// the WebView's localStorage — the native Android voice pipeline — use the same one.
/// Stored as ZYNK_MODEL_BACKEND in the same .env set_api_key writes, and applied to the
/// process env immediately. Called by the frontend whenever the selection changes.
#[tauri::command]
pub async fn set_preferred_backend(backend: String) -> Result<(), String> {
    let backend = backend.trim().to_string();
    if backend.is_empty() {
        return Err("backend must not be empty".to_string());
    }
    let env_path = crate::db::get_app_data_dir().join(".env");
    // Quoted when needed: a bare Windows path made the whole file unreadable (KI-083).
    crate::env_file::upsert(&env_path, "ZYNK_MODEL_BACKEND", &backend)?;
    std::env::set_var("ZYNK_MODEL_BACKEND", &backend);
    println!("[Backend] Preferred backend set to '{}'", backend);
    Ok(())
}

/// Remove an API key from the .env file
#[tauri::command]
pub async fn remove_api_key(key: String) -> Result<(), String> {
    remove_env_key(&key)?;
    if PROPAGATABLE_KEYS.contains(&key.as_str()) {
        record_secret(&key, None).await;
    }
    println!("[API Keys] ✅ Removed {}", key);
    Ok(())
}

/// Push an API key to all active sync peers over the existing cert-pinned channel.
#[tauri::command]
pub async fn propagate_api_key(key: String, value: String) -> Result<serde_json::Value, String> {
    propagate_api_keys(vec![(key, value)]).await
}

/// Settings of a cloud service the app no longer offers. DeepSeek's was offered from
/// 2026-12-07 to 2026-12-09 and taken out for its data policy (CHANGELOG, "Removed").
pub const REMOVED_KEYS: &[&str] = &["DEEPSEEK_API_KEY", "DEEPSEEK_MODEL"];

/// A key saved for a removed service has no use in the app, so it does not stay in the key
/// file, in this run, or in what a backup and a key push carry (PROPAGATABLE_KEYS no longer
/// names it). Called once at start-up, after the file is loaded. Returns how many settings
/// were taken out; the values are never printed.
pub fn forget_removed_keys(env_path: &std::path::Path) -> usize {
    let mut gone = 0;
    for key in REMOVED_KEYS {
        let in_run = std::env::var(key).is_ok();
        let in_file = std::fs::read_to_string(env_path)
            .map(|t| t.lines().any(|l| l.starts_with(&format!("{}=", key))))
            .unwrap_or(false);
        if in_run { std::env::remove_var(key); }
        if in_file {
            if let Err(e) = crate::env_file::remove(env_path, key) {
                eprintln!("[Models] could not take {} out of the key file: {}", key, e);
                continue;
            }
        }
        if in_run || in_file { gone += 1; }
    }
    if gone > 0 {
        println!("[Models] {} setting(s) of DeepSeek's cloud service taken out of the key file: the service was removed from Zynkbot on 2026-12-09", gone);
    }
    gone
}

/// The four settings of a backup storage of one's own, a Cloudflare R2 bucket.
pub const OWN_STORAGE_KEYS: &[&str] = &["R2_ENDPOINT", "R2_ACCESS_KEY_ID", "R2_SECRET_ACCESS_KEY", "R2_BUCKET"];

/// A device signed in to Zynk Backup sends Backup and Restore there (`destination` in
/// `commands/backup.rs`), so the settings of a storage of its own have no use on it.
pub fn own_storage_retired() -> bool {
    crate::commands::zynk_backup::Service::here().map_or(false, |s| s.signed_in())
}

/// Matt, 2026-12-21, signed in to Zynk Backup with the Cloudflare details of his earlier
/// storage still saved on every device: "go ahead and delete the saved Cloudflare details".
/// No screen removes them, and taking them out of one device by hand does not last: a
/// paired device that still holds them hands them back. So a signed-in device takes the
/// four out of its key file, out of this run and out of its own record at start-up, and
/// `apply_secret` takes none back while the device is signed in. A device that is not
/// signed in keeps them: its Backup still goes to that storage. What is stored in the
/// bucket itself is not touched. Returns how many of the four were held; no value is printed.
pub async fn forget_own_storage_when_signed_in(pool: &sqlx::SqlitePool) -> usize {
    if !own_storage_retired() { return 0; }
    let env_path = crate::db::get_app_data_dir().join(".env");
    let file = std::fs::read_to_string(&env_path).unwrap_or_default();
    let mut gone = 0;
    for key in OWN_STORAGE_KEYS {
        let in_run = std::env::var(key).is_ok();
        let in_file = file.lines().any(|l| l.starts_with(&format!("{}=", key)));
        let in_record = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM sync_secrets WHERE name = ?")
            .bind(key).fetch_one(pool).await.unwrap_or(0) > 0;
        if !(in_run || in_file || in_record) { continue; }
        if let Err(e) = remove_env_key(key) {
            eprintln!("[Models] could not take {} out of the key file: {}", key, e);
            continue;
        }
        if let Err(e) = crate::sync_outbox::forget_secret(pool, key).await {
            eprintln!("[Models] could not take {} out of this device's record: {}", key, e);
            continue;
        }
        gone += 1;
    }
    if gone > 0 {
        println!("[Models] {} setting(s) of a backup storage of one's own taken out: this device is signed in to Zynk Backup", gone);
    }
    gone
}

/// Push several keys to every paired peer in one pass.
///
/// Name under which the backup encryption key rides along with an API-key push.
pub const BACKUP_KEY_PUSH_NAME: &str = "ZYNKBOT_BACKUP_KEY";

/// The keys that travel between a user's devices. CUSTOM_* are deliberately absent: the
/// custom endpoint is machine-local (a phone reaches Ollama through this desktop's proxy,
/// which substitutes the desktop's model), so a pushed URL or model name would only mislead.
pub const PROPAGATABLE_KEYS: &[&str] = &[
    "ANTHROPIC_API_KEY", "ANTHROPIC_MODEL",
    "OPENAI_API_KEY",    "OPENAI_MODEL",
    "XAI_API_KEY",       "XAI_MODEL",
    "MISTRAL_API_KEY",   "MISTRAL_MODEL",
    "R2_ENDPOINT",       "R2_ACCESS_KEY_ID", "R2_SECRET_ACCESS_KEY", "R2_BUCKET",
    // Web search for local models (2026-10-27): a Brave key, or a SearXNG server address.
    "BRAVE_SEARCH_API_KEY", "SEARXNG_URL",
    // The Zynk Backup sign-in (zynk_backup.rs): signing in on one device signs in the
    // person's paired devices. Kept out of the backup itself (backup::backup_key_names).
    "ZYNK_BACKUP_EMAIL", "ZYNK_BACKUP_PASS",
];

/// Write one key into this device's .env and the process environment. Used by the
/// Settings save, the old push route and the outbox receiver, so they cannot drift.
pub fn apply_env_key(key: &str, value: &str) -> Result<(), String> {
    let env_path = crate::db::get_app_data_dir().join(".env");
    crate::env_file::upsert(&env_path, key, value)?;
    std::env::set_var(key, value);
    Ok(())
}

/// Remove one key from this device's .env and the process environment.
pub fn remove_env_key(key: &str) -> Result<(), String> {
    let env_path = crate::db::get_app_data_dir().join(".env");
    crate::env_file::remove(&env_path, key)?;
    std::env::remove_var(key);
    Ok(())
}

/// Record a key in sync_secrets so the outbox carries it to every device (0014). Best
/// effort: the .env write has already happened, and the next drain re-seeds from the
/// environment anyway, so a failure here only delays the sync by a cycle.
pub async fn record_secret(name: &str, value: Option<&str>) {
    let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await else { return };
    let _ = match value {
        Some(v) => crate::sync_outbox::record_secret(&pool, name, v).await,
        None => crate::sync_outbox::forget_secret(&pool, name).await,
    };
    pool.close().await;
}

/// The UI used to call propagate_api_key once per key, and each call re-ran the
/// whole peer loop. With the shared client's 30s timeout, a single unreachable
/// peer cost 30s x number-of-keys — around 8.5 minutes for a full key set, which
/// read as a frozen button. One pass over the peers with a short timeout instead.
#[tauri::command]
pub async fn propagate_api_keys(entries: Vec<(String, String)>) -> Result<serde_json::Value, String> {
    // The cloud-backup encryption key travels with the API keys. Without it a peer
    // receives the R2 credentials but keeps its own random backup key, so it can
    // list the backup and never decrypt it, and its Memory Manager keeps asking
    // for a passphrase that was set on another phone (OnePlus, 2026-09-07). The
    // receiver stores this one as backup.key + the acknowledged flag, not in .env.
    let mut entries = entries;
    if let Ok(key_hex) = crate::commands::backup::get_backup_key().await {
        if !key_hex.trim().is_empty() && !entries.iter().any(|(k, _)| k == BACKUP_KEY_PUSH_NAME) {
            entries.push((BACKUP_KEY_PUSH_NAME.to_string(), key_hex));
        }
    }
    // Since step 5 of the sync rebuild this records each key with the current time and
    // the outbox carries it to every paired device on the next cycle — the one that is
    // off gets it when it returns, which the old direct push never managed (KI-055).
    // Recording with "now" is also what makes a pressed button mean "this value wins".
    for (key, value) in &entries {
        record_secret(key, Some(value)).await;
    }
    let peers = {
        let guard = crate::ZYNKSYNC_SERVICE.lock().await;
        match guard.as_ref() {
            Some(service) => service.get_peers().await.into_iter().filter(|p| p.paired).count(),
            None => 0,
        }
    };
    Ok(serde_json::json!({
        "succeeded": entries.len() * peers,
        "failed": 0,
        "total": entries.len() * peers,
        "peers": peers,
        "unreachable": Vec::<String>::new(),
        "queued": true,
    }))
}

/// Fetch the list of models from a custom OpenAI-compatible endpoint (Ollama, llama-server, etc.)
#[tauri::command]
pub async fn fetch_custom_models(base_url: String, api_key: String) -> Result<Vec<String>, String> {
    let models_url = format!("{}/models", base_url.trim_end_matches('/'));
    println!("[Custom] Fetching models from: {}", models_url);

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    let mut req = client.get(&models_url);
    if !api_key.is_empty() {
        req = req.header("Authorization", format!("Bearer {}", api_key));
    }

    let response = req.send().await.map_err(|e| {
        format!("Can't reach {} — is the server running? ({})", base_url, e)
    })?;

    if !response.status().is_success() {
        return Err(format!(
            "Server returned {} — is this an OpenAI-compatible endpoint?",
            response.status()
        ));
    }

    let json: serde_json::Value = response.json().await
        .map_err(|e| format!("Invalid response from server: {}", e))?;

    let models = json["data"].as_array()
        .ok_or_else(|| "Unexpected response format — expected {\"data\": [...]}".to_string())?
        .iter()
        .filter_map(|m| m["id"].as_str().map(|s| s.to_string()))
        .collect::<Vec<_>>();

    println!("[Custom] Found {} model(s): {:?}", models.len(), models);
    Ok(models)
}


fn strip_ansi_codes(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            // consume ESC [ ... <final byte>
            if chars.peek() == Some(&'[') {
                chars.next();
                for ch in chars.by_ref() {
                    if ch.is_ascii_alphabetic() { break; }
                }
            }
        } else {
            result.push(c);
        }
    }
    result
}

#[derive(serde::Serialize)]
pub struct OllamaStatus {
    /// "running" | "installed_not_running" | "not_installed"
    pub state: String,
    pub models: Vec<String>,
}

/// Probe the local Ollama at startup or on demand. Uses Ollama's own HTTP API, so it works
/// identically on Windows, Linux and Mac no matter where Ollama stores its model files —
/// Zynkbot never reads that directory. "installed_not_running" is distinguished from
/// "not_installed" by looking for the CLI in the standard install locations (see ollama_binary).
#[tauri::command]
pub async fn ollama_status() -> OllamaStatus {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(1500))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    match client.get("http://localhost:11434/api/tags").send().await {
        Ok(resp) if resp.status().is_success() => {
            let models = resp
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|j| {
                    j.get("models").and_then(|m| m.as_array()).map(|arr| {
                        arr.iter()
                            .filter_map(|m| m.get("name").and_then(|n| n.as_str()).map(String::from))
                            .collect::<Vec<String>>()
                    })
                })
                .unwrap_or_default();
            OllamaStatus { state: "running".to_string(), models }
        }
        _ => {
            let installed = ollama_binary().is_file();
            OllamaStatus {
                state: if installed { "installed_not_running" } else { "not_installed" }.to_string(),
                models: vec![],
            }
        }
    }
}

/// Locate the `ollama` CLI. PATH first; then the stock install locations, because a
/// desktop app launched before Ollama was installed (or from a launcher with a minimal
/// environment) does not see the PATH entry the installer added, and `Command::new("ollama")`
/// fails with "program not found" even though Ollama is running (KI-046).
fn ollama_binary() -> std::path::PathBuf {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            candidates.push(dir.join(if cfg!(windows) { "ollama.exe" } else { "ollama" }));
        }
    }
    #[cfg(windows)]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(std::path::Path::new(&local).join("Programs").join("Ollama").join("ollama.exe"));
    }
    #[cfg(windows)]
    candidates.push(std::path::PathBuf::from(r"C:\Program Files\Ollama\ollama.exe"));
    #[cfg(not(windows))]
    for p in ["/usr/local/bin/ollama", "/usr/bin/ollama", "/opt/homebrew/bin/ollama",
              "/Applications/Ollama.app/Contents/Resources/ollama"] {
        candidates.push(std::path::PathBuf::from(p));
    }
    candidates.into_iter().find(|c| c.is_file())
        .unwrap_or_else(|| std::path::PathBuf::from("ollama"))
}

/// Run `ollama stop <model_name>` to unload the model from GPU/RAM.
/// Returns immediately; does not stream progress.
#[tauri::command]
pub async fn stop_ollama_model(model_name: String) -> Result<String, String> {
    if model_name.is_empty()
        || !model_name.chars().all(|c| c.is_alphanumeric() || ":.-_/".contains(c))
    {
        return Err(format!("Invalid model name: {}", model_name));
    }

    let output = std::process::Command::new(ollama_binary())
        .args(["stop", &model_name])
        .output()
        .map_err(|e| format!("Failed to run ollama: {}", e))?;

    if output.status.success() {
        Ok(format!("✅ {} stopped", model_name))
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!("ollama stop failed: {}", stderr.trim()))
    }
}

/// Run `ollama pull <model_name>` and stream progress via "ollama-pull-progress" events
#[tauri::command]
pub async fn pull_ollama_model(app: tauri::AppHandle, model_name: String) -> Result<(), String> {
    // Basic validation — allow alphanumeric, colon, dash, underscore, dot, slash
    if model_name.is_empty()
        || !model_name.chars().all(|c| c.is_alphanumeric() || ":.-_/".contains(c))
    {
        return Err(format!("Invalid model name: {}", model_name));
    }

    let _ = app.emit("ollama-pull-progress", format!("⬇ Pulling {}...\n", model_name));

    let (tx, mut rx) = tokio::sync::mpsc::channel::<Result<String, String>>(64);

    let name = model_name.clone();
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        let mut child = match std::process::Command::new(ollama_binary())
            .args(["pull", &name])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.blocking_send(Err(format!(
                    "Failed to start ollama ({}): {} — is Ollama installed? Restart Zynkbot if you installed it while the app was open.",
                    ollama_binary().display(), e)));
                return;
            }
        };

        if let Some(stdout) = child.stdout.take() {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(l) => {
                        let clean = strip_ansi_codes(&l);
                        if !clean.trim().is_empty() {
                            let _ = tx.blocking_send(Ok(clean));
                        }
                    }
                    Err(_) => break,
                }
            }
        }

        match child.wait() {
            Ok(status) if status.success() => {
                let _ = tx.blocking_send(Ok(format!("✅ {} pulled successfully.", name)));
            }
            Ok(status) => {
                let code = status.code().unwrap_or(-1);
                let _ = tx.blocking_send(Err(format!("ollama pull exited with code {}", code)));
            }
            Err(e) => {
                let _ = tx.blocking_send(Err(format!("Error waiting for ollama: {}", e)));
            }
        }
    });

    while let Some(msg) = rx.recv().await {
        match msg {
            Ok(line) => {
                let _ = app.emit("ollama-pull-progress", line);
            }
            Err(err) => {
                let _ = app.emit("ollama-pull-progress", format!("❌ {}", err));
                return Err(err);
            }
        }
    }

    Ok(())
}
