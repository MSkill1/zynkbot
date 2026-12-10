use aes_gcm::{Aes256Gcm, Key, Nonce, aead::{Aead, KeyInit}};
use hmac::{Hmac, Mac};
use sha2::digest::KeyInit as HmacKeyInit;
use rand::RngCore;
use sha2::{Sha256, Digest};
use chrono::Utc;
use std::collections::BTreeMap;
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};

type HmacSha256 = Hmac<Sha256>;

// --- Key management ---

fn key_path() -> std::path::PathBuf {
    crate::db::get_app_data_dir().join("backup.key")
}

fn key_acknowledged_path() -> std::path::PathBuf {
    crate::db::get_app_data_dir().join("backup_key_acknowledged")
}

fn key_kind_path() -> std::path::PathBuf {
    crate::db::get_app_data_dir().join("backup.key.kind")
}

/// How this device's key was made, as the note beside it says: the hint a backup at Zynk
/// Backup carries for whoever restores it. Not a secret.
pub(crate) fn key_kind() -> String {
    key_kind_of(&std::fs::read_to_string(key_kind_path()).unwrap_or_default())
}

/// "argon2id-v1": a passphrase and the one fixed salt. "argon2id-v2": a passphrase and a
/// Zynk Backup account's own salt. "raw" for everything else: a random key, a saved one,
/// one that came from a paired device, or a key from before the note was kept.
fn key_kind_of(note: &str) -> String {
    match note.trim() { k @ ("argon2id-v1" | "argon2id-v2") => k.to_string(), _ => "raw".to_string() }
}

/// This device's key if it has one. Never makes one.
pub(crate) fn current_key() -> Option<[u8; 32]> {
    let bytes = hex::decode(std::fs::read_to_string(key_path()).ok()?.trim()).ok()?;
    <[u8; 32]>::try_from(bytes.as_slice()).ok()
}

/// Make `key` this device's key, marked as kept, with the note of how it was made. The key
/// it replaces is kept beside it (`keep_previous_key`).
pub(crate) fn set_device_key(key: &[u8; 32], kind: &str) -> Result<(), String> {
    let hex_key = hex::encode(key);
    keep_previous_key(&hex_key);
    std::fs::write(key_path(), &hex_key)
        .map_err(|e| format!("Failed to save derived key: {}", e))?;
    std::fs::write(key_acknowledged_path(), b"1")
        .map_err(|e| format!("Failed to write acknowledged flag: {}", e))?;
    let _ = std::fs::write(key_kind_path(), kind);
    Ok(())
}

fn load_or_create_key() -> Result<[u8; 32], String> {
    let path = key_path();
    if path.exists() {
        let hex_str = std::fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read backup key: {}", e))?;
        let bytes = hex::decode(hex_str.trim())
            .map_err(|e| format!("Invalid backup key format: {}", e))?;
        if bytes.len() != 32 {
            return Err("Backup key has wrong length".to_string());
        }
        let mut key = [0u8; 32];
        key.copy_from_slice(&bytes);
        Ok(key)
    } else {
        let mut key = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut key);
        std::fs::write(&path, hex::encode(&key))
            .map_err(|e| format!("Failed to write backup key: {}", e))?;
        Ok(key)
    }
}

#[tauri::command]
pub async fn get_backup_key() -> Result<String, String> {
    load_or_create_key().map(|k| hex::encode(&k))
}

/// Returns the current backup key and whether the user has acknowledged saving it.
#[tauri::command]
pub async fn get_backup_key_status() -> Result<serde_json::Value, String> {
    let key = load_or_create_key()?;
    let acknowledged = key_acknowledged_path().exists();
    Ok(serde_json::json!({
        "key": hex::encode(&key),
        "acknowledged": acknowledged
    }))
}

/// A backup key pushed from a paired device (see propagate_api_keys). Validated as
/// 32 bytes of hex, written as this device's key, and marked acknowledged.
pub fn install_pushed_backup_key(key_hex: &str) -> Result<(), String> {
    let trimmed = key_hex.trim();
    let bytes = hex::decode(trimmed).map_err(|_| "Backup key is not valid hex".to_string())?;
    if bytes.len() != 32 {
        return Err(format!("Backup key must be 32 bytes, got {}", bytes.len()));
    }
    // The same key coming back from a paired device changes nothing, the note of how it
    // was made included; a different one was made somewhere this device cannot see.
    let same = std::fs::read_to_string(key_path()).map_or(false, |old| old.trim().eq_ignore_ascii_case(trimmed));
    std::fs::write(key_path(), trimmed.to_ascii_lowercase())
        .map_err(|e| format!("Failed to write backup key: {}", e))?;
    std::fs::write(key_acknowledged_path(), b"1")
        .map_err(|e| format!("Failed to write acknowledged flag: {}", e))?;
    if !same { let _ = std::fs::remove_file(key_kind_path()); }
    Ok(())
}

/// The key about to be replaced is kept beside the new one, once, as `backup.key.previous`:
/// a passphrase or a saved key set by mistake on a device that had backups must not destroy
/// the only copy of the key those backups are locked with (2026-12-09).
fn keep_previous_key(new_hex: &str) {
    if let Ok(old) = std::fs::read_to_string(key_path()) {
        if !old.trim().is_empty() && !old.trim().eq_ignore_ascii_case(new_hex.trim()) {
            let _ = std::fs::write(crate::db::get_app_data_dir().join("backup.key.previous"), old.trim());
        }
    }
}

/// What was typed or pasted, as a key: spaces, line breaks and dashes dropped, lower case.
/// None unless it is 64 hex characters.
pub fn read_saved_key(typed: &str) -> Option<String> {
    let k: String = typed.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_ascii_lowercase();
    (k.len() == 64 && k.chars().all(|c| c.is_ascii_hexdigit())).then_some(k)
}

/// "I have a saved key" (KI-157, Matt's go 2026-12-09): the long key a person stored from an
/// earlier device, given to a new one. Until now a key reached a device only by sync from a
/// paired device or from a passphrase, so a stored key could not be used when every device
/// was gone. It becomes this device's key and is marked as kept.
#[tauri::command]
pub async fn use_saved_backup_key(key: String) -> Result<String, String> {
    let Some(k) = read_saved_key(&key) else {
        return Err("That is not a backup key. A key is 64 characters: the digits 0 to 9 and the letters a to f.".to_string());
    };
    keep_previous_key(&k);
    install_pushed_backup_key(&k)?;
    Ok(k)
}

/// Records that the user has saved their backup key.
#[tauri::command]
pub async fn acknowledge_backup_key() -> Result<(), String> {
    std::fs::write(key_acknowledged_path(), b"1")
        .map_err(|e| format!("Failed to write acknowledged flag: {}", e))
}

/// The key a passphrase gives with the one fixed salt, so the same passphrase makes the
/// same key on any device: the way for a person's own storage. The sentence is used
/// exactly as it was typed.
pub(crate) fn passphrase_key_v1(passphrase: &str) -> Result<[u8; 32], String> {
    use argon2::{Argon2, Algorithm, Version, Params};

    // Fixed salt — intentionally deterministic for cross-device recovery
    const SALT: &[u8] = b"zynkbot-backup-v1-key-derivation";

    let params = Params::new(65536, 3, 1, Some(32))
        .map_err(|e| format!("Invalid Argon2 params: {:?}", e))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);

    let mut key = [0u8; 32];
    argon2.hash_password_into(passphrase.as_bytes(), SALT, &mut key)
        .map_err(|e| format!("Key derivation failed: {:?}", e))?;
    Ok(key)
}

/// Derives a 32-byte AES-256 key from a passphrase using Argon2id and saves it as the
/// backup key, so a passphrase typed again on a new device opens the backup. On a device
/// signed in to Zynk Backup the key is made with the account's own salt, and on a device
/// that is restoring it has to open the stored backup (`zynk_backup::key_for_passphrase`).
#[tauri::command]
pub async fn derive_key_from_passphrase(passphrase: String) -> Result<String, String> {
    if passphrase.trim().is_empty() {
        return Err("Passphrase cannot be empty".to_string());
    }
    if let Some(svc) = crate::commands::zynk_backup::Service::here().filter(|s| s.signed_in()) {
        let (key, kind) = crate::commands::zynk_backup::key_for_passphrase(&svc, &passphrase, current_key()).await?;
        set_device_key(&key, kind)?;
        return Ok(hex::encode(key));
    }
    let key = passphrase_key_v1(&passphrase)?;
    set_device_key(&key, "argon2id-v1")?;
    Ok(hex::encode(&key))
}

// --- Encryption ---

pub(crate) fn encrypt_bytes(key: &[u8; 32], plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher.encrypt(nonce, plaintext)
        .map_err(|e| format!("Encryption failed: {:?}", e))?;
    let mut result = nonce_bytes.to_vec();
    result.extend_from_slice(&ciphertext);
    Ok(result)
}

/// What Restore says when this device's key does not open the backup (Matt, 2026-12-09, on
/// the passphrase: a sentence typed a little differently from the first time answered
/// "Decryption failed — wrong key or corrupted data"). One answer for the three ways it
/// happens: a passphrase typed differently, a saved key copied wrongly, and a new device
/// that was never given the key (Restore then made a key of its own).
pub(crate) const WRONG_KEY: &str = "The key on this device does not open your backup. Nothing was restored, and nothing on this device was changed. If you use a passphrase: tap Storage, then Key, then \"Use passphrase instead\", and type your sentence exactly as you first did, with the same capitals, spaces and punctuation. If you saved the long key instead: tap Storage, then Key, then \"I have a saved key\". Then press Restore again.";

/// Open a backup with this device's key; a key that does not fit is said in plain words.
fn open_backup(key: &[u8; 32], data: &[u8]) -> Result<Vec<u8>, String> {
    decrypt_bytes(key, data).map_err(|e| if e.starts_with("Decryption failed") { WRONG_KEY.to_string() } else { e })
}

/// Whether `key` opens `data`.
pub(crate) fn opens(key: &[u8; 32], data: &[u8]) -> bool {
    decrypt_bytes(key, data).is_ok()
}

fn decrypt_bytes(key: &[u8; 32], data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 12 {
        return Err("Encrypted data too short".to_string());
    }
    let (nonce_bytes, ciphertext) = data.split_at(12);
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let nonce = Nonce::from_slice(nonce_bytes);
    cipher.decrypt(nonce, ciphertext)
        .map_err(|_| "Decryption failed — wrong key or corrupted data".to_string())
}

// --- AWS Sig V4 (minimal, for R2/S3 PUT and GET) ---

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = <HmacSha256 as HmacKeyInit>::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn sha256_hex(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

struct R2Config {
    endpoint: String,
    bucket: String,
    access_key: String,
    secret_key: String,
}

/// Where this device's backup goes: storage of the person's own, or Zynk Backup.
enum Destination {
    Own(R2Config),
    Zynk(crate::commands::zynk_backup::Service),
}

/// A device signed in to Zynk Backup backs up there, and restores from there: signing in
/// is the choice, and signing out goes back to the person's own storage, whose settings
/// are kept all along. `Service::here` gives nothing while Zynk Backup has no address, so
/// until then this is the person's own storage and nothing else.
fn destination() -> Result<Destination, String> {
    match crate::commands::zynk_backup::Service::here().filter(|s| s.signed_in()) {
        Some(svc) => Ok(Destination::Zynk(svc)),
        None => load_r2_config().map(Destination::Own),
    }
}

/// What Backup and Restore answer where no storage is arranged. The window asks first and
/// says it in its own words (MemoryManagerModal `notSetUp`); this is for every other way in.
/// Until 2026-12-09 it read "R2 backup not configured — add R2_ENDPOINT in Settings → API
/// Keys", which named a place the storage details had left on 2026-10-25.
pub const NOT_SET_UP: &str = "Cloud backup is not set up on this device. Open Storage in the Memory Manager and add the storage details.";

fn load_r2_config() -> Result<R2Config, String> {
    let need = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty()).ok_or_else(|| NOT_SET_UP.to_string());
    Ok(R2Config {
        endpoint: need("R2_ENDPOINT")?,
        bucket: std::env::var("R2_BUCKET").unwrap_or_else(|_| "zynkbot-backups".to_string()),
        access_key: need("R2_ACCESS_KEY_ID")?,
        secret_key: need("R2_SECRET_ACCESS_KEY")?,
    })
}

// Returns signed headers for an S3 PUT or GET request.
// `path` must start with `/` and include the bucket: `/{bucket}/{key}`
fn sig_v4_headers(
    method: &str,
    host: &str,
    path: &str,
    payload: &[u8],
    access_key: &str,
    secret_key: &str,
) -> BTreeMap<String, String> {
    sig_v4_headers_q(method, host, path, "", payload, access_key, secret_key)
}

/// As above, with a canonical query string (already sorted and URL-encoded) for a LIST.
fn sig_v4_headers_q(
    method: &str,
    host: &str,
    path: &str,
    query: &str,
    payload: &[u8],
    access_key: &str,
    secret_key: &str,
) -> BTreeMap<String, String> {
    let now = Utc::now();
    let datetime = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date = now.format("%Y%m%d").to_string();
    const REGION: &str = "auto";
    const SERVICE: &str = "s3";

    let payload_hash = sha256_hex(payload);
    let canonical_headers = format!(
        "host:{}\nx-amz-content-sha256:{}\nx-amz-date:{}\n",
        host, payload_hash, datetime
    );
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";

    let canonical_request = format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        method, path, query, canonical_headers, signed_headers, payload_hash
    );

    let credential_scope = format!("{}/{}/{}/aws4_request", date, REGION, SERVICE);
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{}\n{}\n{}",
        datetime,
        credential_scope,
        sha256_hex(canonical_request.as_bytes())
    );

    let signing_key = {
        let k1 = hmac_sha256(format!("AWS4{}", secret_key).as_bytes(), date.as_bytes());
        let k2 = hmac_sha256(&k1, REGION.as_bytes());
        let k3 = hmac_sha256(&k2, SERVICE.as_bytes());
        hmac_sha256(&k3, b"aws4_request")
    };

    let signature = hex::encode(hmac_sha256(&signing_key, string_to_sign.as_bytes()));

    let mut headers = BTreeMap::new();
    headers.insert("Authorization".to_string(), format!(
        "AWS4-HMAC-SHA256 Credential={}/{}, SignedHeaders={}, Signature={}",
        access_key, credential_scope, signed_headers, signature
    ));
    headers.insert("x-amz-date".to_string(), datetime);
    headers.insert("x-amz-content-sha256".to_string(), payload_hash);
    headers
}

async fn r2_put(cfg: &R2Config, object_key: &str, data: Vec<u8>) -> Result<(), String> {
    let endpoint = cfg.endpoint.trim_end_matches('/');
    let host = endpoint
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let path = format!("/{}/{}", cfg.bucket, object_key);
    let url = format!("{}{}", endpoint, path);

    let headers = sig_v4_headers("PUT", host, &path, &data, &cfg.access_key, &cfg.secret_key);

    let mut req = reqwest::Client::new().put(&url).body(data);
    for (k, v) in &headers {
        req = req.header(k, v);
    }

    let resp = req.send().await.map_err(|e| format!("R2 PUT request failed: {}", e))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(r2_refusal("write", status.as_u16(), &body, &cfg.bucket));
    }
    Ok(())
}

/// What Cloudflare's refusal means, in words a person can act on (KI-148, 2026-12-08: a token
/// made read-only answered Backup with "R2 PUT error 403 Forbidden" and a page of XML).
fn r2_refusal(doing: &str, status: u16, body: &str, bucket: &str) -> String {
    let code = body.split("<Code>").nth(1).and_then(|s| s.split("</Code>").next()).unwrap_or("").trim();
    match (status, code) {
        (403, "AccessDenied") => format!(
            "Cloudflare accepted this key, but the key is not allowed to {} the bucket \"{}\". In Cloudflare, under R2 API tokens, give the token the permission \"Object Read & Write\" for this bucket, then try again.",
            if doing == "write" { "write to" } else { "read" }, bucket),
        (403, "SignatureDoesNotMatch") => "Cloudflare did not accept the Secret Access Key. Copy it again from the token's page in Cloudflare. It is shown only once, when the token is made, so a new token may be needed.".to_string(),
        (401, _) | (403, "InvalidAccessKeyId") => "Cloudflare does not know this Access Key ID. Copy it again from the token's page in Cloudflare.".to_string(),
        (404, "NoSuchBucket") => format!("There is no bucket named \"{}\" in this Cloudflare account. Create it under R2, or correct the bucket name here.", bucket),
        _ => format!("R2 {} error {}: {}", if doing == "write" { "PUT" } else { "GET" }, status, body),
    }
}

/// Try the saved key: write a small object and take it away again. Asked for when the
/// storage details are saved, so a key that cannot write is found then, not at a backup.
#[tauri::command]
pub async fn check_r2_key() -> Result<(), String> {
    let cfg = load_r2_config()?;
    const NAME: &str = "zynkbot-key-check";
    match tokio::time::timeout(std::time::Duration::from_secs(20), r2_put(&cfg, NAME, b"ok".to_vec())).await {
        Ok(r) => r?,
        Err(_) => return Err("Cloudflare did not answer in 20 seconds. The details are saved; check the endpoint URL and the connection.".to_string()),
    }
    // Taking it away again is a courtesy: a two-byte object left behind harms nothing.
    let endpoint = cfg.endpoint.trim_end_matches('/');
    let host = endpoint.trim_start_matches("https://").trim_start_matches("http://");
    let path = format!("/{}/{}", cfg.bucket, NAME);
    let mut req = reqwest::Client::new().delete(format!("{}{}", endpoint, path)).timeout(std::time::Duration::from_secs(15));
    for (k, v) in &sig_v4_headers("DELETE", host, &path, &[], &cfg.access_key, &cfg.secret_key) { req = req.header(k, v); }
    let _ = req.send().await;
    Ok(())
}

/// When the object in the bucket was last written (its Last-Modified header); None when the
/// bucket has no such object. For the backup reminder.
async fn r2_last_modified(cfg: &R2Config, object_key: &str) -> Result<Option<chrono::DateTime<Utc>>, String> {
    let endpoint = cfg.endpoint.trim_end_matches('/');
    let host = endpoint.trim_start_matches("https://").trim_start_matches("http://");
    let path = format!("/{}/{}", cfg.bucket, object_key);
    let url = format!("{}{}", endpoint, path);
    let headers = sig_v4_headers("HEAD", host, &path, &[], &cfg.access_key, &cfg.secret_key);
    let mut req = reqwest::Client::new().head(&url).timeout(std::time::Duration::from_secs(15));
    for (k, v) in &headers { req = req.header(k, v); }
    let resp = req.send().await.map_err(|e| format!("R2 HEAD request failed: {}", e))?;
    if resp.status() == 404 { return Ok(None); }
    if !resp.status().is_success() { return Err(format!("R2 HEAD error {}", resp.status())); }
    let when = resp.headers().get("last-modified").and_then(|v| v.to_str().ok())
        .and_then(|s| chrono::DateTime::parse_from_rfc2822(s).ok())
        .map(|t| t.with_timezone(&Utc));
    Ok(when)
}

async fn r2_get(cfg: &R2Config, object_key: &str) -> Result<Vec<u8>, String> {
    let endpoint = cfg.endpoint.trim_end_matches('/');
    let host = endpoint
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let path = format!("/{}/{}", cfg.bucket, object_key);
    let url = format!("{}{}", endpoint, path);

    let headers = sig_v4_headers("GET", host, &path, &[], &cfg.access_key, &cfg.secret_key);

    let mut req = reqwest::Client::new().get(&url);
    for (k, v) in &headers {
        req = req.header(k, v);
    }

    let resp = req.send().await.map_err(|e| format!("R2 GET request failed: {}", e))?;
    if resp.status() == 404 {
        return Err("No backup found on this account. Back up first.".to_string());
    }
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(r2_refusal("read", status.as_u16(), &body, &cfg.bucket));
    }
    resp.bytes().await
        .map(|b| b.to_vec())
        .map_err(|e| format!("Failed to read R2 response: {}", e))
}


// --- Device identity and the backup (KI-050, KI-092) ---
//
// A reinstalled phone mints a new device id, so it reappears on every peer beside its
// old entry, which the peers show as "(old)". For six days in October 2026 the identity
// (ids, name, TLS certificate and key, known peers) rode in the backup as
// `device-<device_id>.enc` so a restored install was the old device; that was withdrawn
// on 2026-10-08 (1d180cc): Restore restores memories, nothing else, and a reinstall
// pairs again by code. The backup is one object, `backup.enc`.

#[tauri::command]
pub async fn get_r2_config_status() -> Result<serde_json::Value, String> {
    let own = load_r2_config().is_ok();
    // Signed in to Zynk Backup counts as set up: Backup and Restore have somewhere to go.
    // `offered` says the service exists at all, so "not set up" can name it as a way.
    let svc = crate::commands::zynk_backup::Service::here();
    let zynk = svc.as_ref().map_or(false, |s| s.signed_in());
    Ok(serde_json::json!({ "configured": own || zynk, "zynk": zynk, "offered": svc.is_some() }))
}

#[tauri::command]
pub async fn backup_memories_to_r2(user_id: String) -> Result<serde_json::Value, String> {
    let key = load_or_create_key()?;
    let dest = destination()?;

    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await
        .map_err(|e| format!("DB connect failed: {}", e))?;

    let rows: Vec<(
        Option<String>, String, Option<String>, Option<String>, Option<String>, String,
        bool, bool, bool, Option<String>, Option<String>, Option<String>, String,
        Option<Vec<u8>>,
    )> = sqlx::query_as(
        "SELECT title, content, source_type, session_id, user_id, namespace,
                is_syncable, is_shareable, is_ephemeral, entities_detected,
                event_type, original_text, CAST(created_at AS TEXT), embedding
         FROM memories
         WHERE user_id = ? AND namespace != '_zynkbot'
         ORDER BY created_at"
    )
    .bind(&user_id)
    .fetch_all(&pool)
    .await
    .map_err(|e| format!("Query failed: {}", e))?;

    let count = rows.len();
    let memories_json: Vec<serde_json::Value> = rows.into_iter().map(|r| {
        let embedding_b64 = r.13.as_ref().map(|b| BASE64.encode(b));
        serde_json::json!({
            "title": r.0,
            "content": r.1,
            "source_type": r.2,
            "session_id": r.3,
            "user_id": r.4,
            "namespace": r.5,
            "is_syncable": r.6,
            "is_shareable": r.7,
            "is_ephemeral": r.8,
            "entities_detected": r.9,
            "event_type": r.10,
            "original_text": r.11,
            "created_at": r.12,
            "embedding_b64": embedding_b64,
        })
    }).collect();

    let session_rows: Vec<(String, String, Option<String>, String, String, i64, Option<String>, Option<String>, i64)> = sqlx::query_as(
        "SELECT session_id, user_id, title, CAST(started_at AS TEXT), CAST(last_active AS TEXT),
                message_count, model_backend, containment_mode, pinned
         FROM conversation_sessions
         WHERE user_id = ?
         ORDER BY started_at"
    )
    .bind(&user_id)
    .fetch_all(&pool)
    .await
    .map_err(|e| format!("Session query failed: {}", e))?;

    let sessions_json: Vec<serde_json::Value> = session_rows.into_iter().map(|r| {
        serde_json::json!({
            "session_id": r.0,
            "user_id": r.1,
            "title": r.2,
            "started_at": r.3,
            "last_active": r.4,
            "message_count": r.5,
            "model_backend": r.6,
            "containment_mode": r.7,
            "pinned": r.8,
        })
    }).collect();

    let message_rows: Vec<(String, String, String, String, String, Option<String>, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT session_id, user_id, role, content, CAST(created_at AS TEXT),
                model_backend, containment_mode, entry_hash, prev_hash
         FROM conversation_messages
         WHERE user_id = ?
         ORDER BY session_id, created_at"
    )
    .bind(&user_id)
    .fetch_all(&pool)
    .await
    .map_err(|e| format!("Message query failed: {}", e))?;

    let session_count = sessions_json.len();
    let message_count = message_rows.len();
    let messages_json: Vec<serde_json::Value> = message_rows.into_iter().map(|r| {
        serde_json::json!({
            "session_id": r.0,
            "user_id": r.1,
            "role": r.2,
            "content": r.3,
            "created_at": r.4,
            "model_backend": r.5,
            "containment_mode": r.6,
            "entry_hash": r.7,
            "prev_hash": r.8,
        })
    }).collect();

    // Relationship links (Matt, 2026-11-09). The backup carried memories alone; after the
    // fresh installs of 2 November every device descended from one backup file, which is
    // how every link made before then was lost. Each end is named by the hash of its
    // memory's text, the key the restore matches memories by (ids differ between devices).
    let link_rows: Vec<(String, String, String, f64, Option<String>, String, String, Option<String>)> = sqlx::query_as(
        "SELECT s.content, t.content, l.relation_type, l.confidence, l.notes, l.created_by,
                CAST(l.created_at AS TEXT), l.sync_id
         FROM memory_links l
         JOIN memories s ON s.id = l.source_memory_id
         JOIN memories t ON t.id = l.target_memory_id
         WHERE s.user_id = ? AND t.user_id = ? AND s.namespace != '_zynkbot' AND t.namespace != '_zynkbot'
         ORDER BY l.id"
    )
    .bind(&user_id)
    .bind(&user_id)
    .fetch_all(&pool)
    .await
    .map_err(|e| format!("Link query failed: {}", e))?;
    let link_count = link_rows.len();
    let links_json: Vec<serde_json::Value> = link_rows.into_iter().map(|r| {
        serde_json::json!({
            "source_hash": sha256_hex(r.0.as_bytes()),
            "target_hash": sha256_hex(r.1.as_bytes()),
            "relation_type": r.2,
            "confidence": r.3,
            "notes": r.4,
            "created_by": r.5,
            "created_at": r.6,
            "sync_id": r.7,
        })
    }).collect();

    // The API keys, model choices and search settings this device holds (Matt,
    // 2026-11-02: a fresh install restored from the cloud should come back with its
    // keys). The storage settings and the backup key stay out: both are needed to
    // reach the backup in the first place.
    let mut keys_json: Vec<serde_json::Value> = backup_key_names().iter()
        .filter_map(|k| std::env::var(k).ok().filter(|v| !v.trim().is_empty()).map(|v| serde_json::json!({ "name": k, "value": v })))
        .collect();
    // The taught wake-word voice profile rides with the keys (2026-11-03), so a fresh
    // install restored from the cloud wakes to its owner's voice without teaching again.
    if let Some(profile) = crate::wake_profile::read_wake_profile() {
        keys_json.push(serde_json::json!({ "name": crate::wake_profile::WAKE_PROFILE_PUSH_NAME, "value": profile }));
    }
    let key_count = keys_json.len();

    let bundle = serde_json::json!({
        "version": 2,
        "memories": memories_json,
        "links": links_json,
        "keys": keys_json,
        "conversations": {
            "sessions": sessions_json,
            "messages": messages_json,
        }
    });

    let payload = serde_json::to_vec(&bundle)
        .map_err(|e| format!("Serialization failed: {}", e))?;
    let encrypted = encrypt_bytes(&key, &payload)?;

    match &dest {
        Destination::Own(cfg) => r2_put(cfg, "backup.enc", encrypted).await?,
        // Locked like any other backup before it leaves; the service gets the locked bytes
        // and the note of how the key was made, never the key.
        Destination::Zynk(svc) => { svc.store(&encrypted, &key_kind()).await.map_err(|r| r.message)?; }
    }
    println!("[Backup] Backed up {} memories, {} links, {} sessions, {} messages, {} keys for user {}",
        count, link_count, session_count, message_count, key_count, user_id);
    // This device's own record of the backup, for the reminder when the bucket cannot be
    // asked. Written before the pool closes: until 2026-11-26 the pool was already closed
    // here, so both writes failed silently and the reminder never re-armed (code review).
    if let Err(e) = sqlx::query("INSERT INTO app_settings (key, value, updated_at) VALUES ('last_backup_at', ?, datetime('now')) \
                         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at")
        .bind(Utc::now().to_rfc3339()).execute(&pool).await { eprintln!("[Backup] could not record last_backup_at: {}", e); }
    if let Err(e) = sqlx::query("DELETE FROM app_settings WHERE key = 'backup_reminder_snoozed_until'").execute(&pool).await { eprintln!("[Backup] could not clear the snooze: {}", e); }
    pool.close().await;
    Ok(serde_json::json!({
        "success": true,
        "count": count,
        "link_count": link_count,
        "session_count": session_count,
        "message_count": message_count,
        "message": format!("Backed up {} memories, {} links, {} conversations ({} messages)", count, link_count, session_count, message_count)
    }))
}

/// The backup reminder (Matt, 2026-11-12). Due when backup storage is set up, memories have
/// changed since the last backup, and that backup is more than a week old or there has never
/// been one. The backup's date is read from the bucket, so a backup made on any device
/// counts; when the bucket cannot be reached, this device's own record is used, and with
/// neither the reminder is not due (a backup could not run either). "Later" quiets it for a
/// week. No setting.
#[tauri::command]
pub async fn get_backup_reminder(user_id: String) -> Result<serde_json::Value, String> {
    let not_due = |why: &str| serde_json::json!({ "due": false, "why": why });
    let dest = match destination() { Ok(d) => d, Err(_) => return Ok(not_due("not set up")) };
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await
        .map_err(|e| format!("DB connect failed: {}", e))?;
    let now = Utc::now();
    let snoozed: Option<String> = sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'backup_reminder_snoozed_until'")
        .fetch_optional(&pool).await.unwrap_or(None);
    if let Some(until) = snoozed.and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok()) {
        if until.with_timezone(&Utc) > now { pool.close().await; return Ok(not_due("later")); }
    }
    let asked = match &dest {
        Destination::Own(cfg) => r2_last_modified(cfg, "backup.enc").await,
        Destination::Zynk(svc) => svc.account().await.map(|a| crate::commands::zynk_backup::latest_at(&a)).map_err(|r| r.message),
    };
    let last: Option<chrono::DateTime<Utc>> = match asked {
        Ok(t) => t,
        Err(e) => {
            println!("[Backup] reminder: the storage could not be asked ({}); using this device's record", e);
            let own: Option<String> = sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'last_backup_at'")
                .fetch_optional(&pool).await.unwrap_or(None);
            match own.and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok()) {
                Some(t) => Some(t.with_timezone(&Utc)),
                None => { pool.close().await; return Ok(not_due("unreachable")); }
            }
        }
    };
    // Memory rows carry RFC 3339 times; compared on their first 19 characters, in UTC.
    let changed: i64 = match last {
        Some(t) => sqlx::query_scalar(
            "SELECT COUNT(*) FROM memories WHERE user_id = ? AND namespace != '_zynkbot' AND replace(substr(updated_at, 1, 19), 'T', ' ') > ?")
            .bind(&user_id).bind(t.format("%Y-%m-%d %H:%M:%S").to_string()).fetch_one(&pool).await.unwrap_or(0),
        None => sqlx::query_scalar("SELECT COUNT(*) FROM memories WHERE user_id = ? AND namespace != '_zynkbot'")
            .bind(&user_id).fetch_one(&pool).await.unwrap_or(0),
    };
    pool.close().await;
    let days_since = last.map(|t| (now - t).num_days());
    let due = changed > 0 && days_since.map(|d| d >= 7).unwrap_or(true);
    Ok(serde_json::json!({
        "due": due,
        "configured": true,
        "changed": changed,
        "last_backup_at": last.map(|t| t.to_rfc3339()),
        "days_since": days_since,
    }))
}

/// "Later" on the backup reminder: nothing for a week.
#[tauri::command]
pub async fn snooze_backup_reminder() -> Result<(), String> {
    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await
        .map_err(|e| format!("DB connect failed: {}", e))?;
    let until = (Utc::now() + chrono::Duration::days(7)).to_rfc3339();
    sqlx::query("INSERT INTO app_settings (key, value, updated_at) VALUES ('backup_reminder_snoozed_until', ?, datetime('now')) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at")
        .bind(until).execute(&pool).await.map_err(|e| e.to_string())?;
    pool.close().await;
    Ok(())
}

#[tauri::command]
pub async fn restore_memories_from_r2(user_id: String) -> Result<serde_json::Value, String> {
    let key = load_or_create_key()?;
    let encrypted = match destination()? {
        Destination::Own(cfg) => r2_get(&cfg, "backup.enc").await?,
        Destination::Zynk(svc) => svc.fetch("latest").await.map_err(|r| r.message)?.locked,
    };
    let plaintext = open_backup(&key, &encrypted)?;
    let parsed: serde_json::Value = serde_json::from_slice(&plaintext)
        .map_err(|e| format!("Failed to parse backup data: {}", e))?;

    // v1 payload was a raw array of memories; v2 wraps memories + conversations.
    // Backups before 2026-11-09 have no "links".
    let (memories, links, sessions, messages): (Vec<serde_json::Value>, Vec<serde_json::Value>, Vec<serde_json::Value>, Vec<serde_json::Value>) = match &parsed {
        serde_json::Value::Array(arr) => (arr.clone(), Vec::new(), Vec::new(), Vec::new()),
        serde_json::Value::Object(_) => {
            let memories = parsed.get("memories").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let links = parsed.get("links").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let sessions = parsed.get("conversations").and_then(|c| c.get("sessions")).and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let messages = parsed.get("conversations").and_then(|c| c.get("messages")).and_then(|v| v.as_array()).cloned().unwrap_or_default();
            (memories, links, sessions, messages)
        }
        _ => return Err("Unexpected backup payload shape".to_string()),
    };

    let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await
        .map_err(|e| format!("DB connect failed: {}", e))?;

    let RestoredMemories { inserted, skipped, deleted_since } = restore_memories_into(&pool, &user_id, &memories).await;
    let links_back = restore_links_into(&pool, &user_id, &links).await;
    let mut sessions_inserted = 0usize;
    let mut sessions_skipped = 0usize;
    let mut messages_inserted = 0usize;
    let mut messages_skipped = 0usize;

    // Restore conversation sessions (skip if session_id already exists).
    for sess in &sessions {
        let session_id = match sess["session_id"].as_str() {
            Some(s) if !s.is_empty() => s,
            _ => { sessions_skipped += 1; continue; }
        };

        let exists: bool = sqlx::query_scalar(
            "SELECT COUNT(*) > 0 FROM conversation_sessions WHERE session_id = ?"
        )
        .bind(session_id)
        .fetch_one(&pool)
        .await
        .unwrap_or(false);

        if exists { sessions_skipped += 1; continue; }

        let result = sqlx::query(
            "INSERT INTO conversation_sessions (
                session_id, user_id, title, started_at, last_active,
                message_count, model_backend, containment_mode, pinned
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)"
        )
        .bind(session_id)
        .bind(&user_id)
        .bind(sess["title"].as_str())
        .bind(sess["started_at"].as_str())
        .bind(sess["last_active"].as_str())
        .bind(sess["message_count"].as_i64().unwrap_or(0))
        .bind(sess["model_backend"].as_str())
        .bind(sess["containment_mode"].as_str())
        .bind(sess["pinned"].as_i64().unwrap_or(0))   // older backups: not pinned
        .execute(&pool)
        .await;

        match result {
            Ok(_) => sessions_inserted += 1,
            Err(e) => eprintln!("[Backup] Session insert failed: {}", e),
        }
    }

    // Restore conversation messages (skip if same session_id + created_at + role exists).
    for msg in &messages {
        let session_id = match msg["session_id"].as_str() {
            Some(s) if !s.is_empty() => s,
            _ => { messages_skipped += 1; continue; }
        };
        let role = match msg["role"].as_str() {
            Some(r) if !r.is_empty() => r,
            _ => { messages_skipped += 1; continue; }
        };
        let created_at = match msg["created_at"].as_str() {
            Some(c) if !c.is_empty() => c,
            _ => { messages_skipped += 1; continue; }
        };
        let content = match msg["content"].as_str() {
            Some(c) => c,
            _ => { messages_skipped += 1; continue; }
        };

        let exists: bool = sqlx::query_scalar(
            "SELECT COUNT(*) > 0 FROM conversation_messages
             WHERE session_id = ? AND created_at = ? AND role = ?"
        )
        .bind(session_id)
        .bind(created_at)
        .bind(role)
        .fetch_one(&pool)
        .await
        .unwrap_or(false);

        if exists { messages_skipped += 1; continue; }

        let result = sqlx::query(
            "INSERT OR IGNORE INTO conversation_messages (
                session_id, user_id, role, content, created_at,
                model_backend, containment_mode, entry_hash, prev_hash
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)"
        )
        .bind(session_id)
        .bind(&user_id)
        .bind(role)
        .bind(content)
        .bind(created_at)
        .bind(msg["model_backend"].as_str())
        .bind(msg["containment_mode"].as_str())
        .bind(msg["entry_hash"].as_str())
        .bind(msg["prev_hash"].as_str())
        .execute(&pool)
        .await;

        match result {
            Ok(_) => messages_inserted += 1,
            Err(e) => eprintln!("[Backup] Message insert failed: {}", e),
        }
    }

    pool.close().await;

    // Keys from the backup that this device does not hold yet. A key already here
    // wins. Recorded as a secret too, so a later sync carries it to the peers.
    let mut keys_restored = 0usize;
    if let Some(keys) = parsed.get("keys").and_then(|v| v.as_array()) {
        let allowed = backup_key_names();
        for k in keys {
            let (Some(name), Some(value)) = (k.get("name").and_then(|v| v.as_str()), k.get("value").and_then(|v| v.as_str())) else { continue };
            if value.trim().is_empty() { continue; }
            if name == crate::wake_profile::WAKE_PROFILE_PUSH_NAME {
                // The voice profile: a phone that already has one keeps it.
                if crate::wake_profile::has_wake_profile() { continue; }
                match crate::wake_profile::install_wake_profile(value) {
                    Ok(()) => {
                        crate::commands::models::record_secret(name, Some(value)).await;
                        println!("[Backup] Wake-word voice profile put back from the backup");
                        keys_restored += 1;
                    }
                    Err(e) => eprintln!("[Backup] Could not put back the voice profile: {}", e),
                }
                continue;
            }
            if !allowed.contains(&name) { continue; }
            let missing = std::env::var(name).map(|v| v.trim().is_empty()).unwrap_or(true);
            if !missing { continue; }
            match crate::commands::models::apply_env_key(name, value) {
                Ok(()) => {
                    crate::commands::models::record_secret(name, Some(value)).await;
                    println!("[Backup] Key {} put back from the backup", name);
                    keys_restored += 1;
                }
                Err(e) => eprintln!("[Backup] Could not put back key {}: {}", name, e),
            }
        }
    }

    // Push to peers: clear their tombstones then sync the restored memories.
    if inserted > 0 {
        let service_opt = {
            let guard = crate::ZYNKSYNC_SERVICE.lock().await;
            guard.as_ref().map(std::sync::Arc::clone)
        };
        if let Some(service) = service_opt {
            // Restored rows keep the backup's time. A peer that deleted one of them
            // after the backup holds a later tombstone and refuses it: deletions win.
            let peers = service.get_peers().await;
            for peer in peers.iter().filter(|p| p.paired) {
                match service.sync_bidirectional(&peer.device_id, &user_id).await {
                    Ok(r) => println!("[Backup] Synced {} memories to {}", r.memories_sent, r.peer_device_name),
                    Err(e) => eprintln!("[Backup] Sync to {} failed: {}", peer.device_name, e),
                }
            }
        }
    }

    println!(
        "[Backup] Restored {} memories ({} skipped, {} deleted since the backup), {} links ({} already here, {} to memories not here), {} sessions ({} skipped), {} messages ({} skipped) for user {}",
        inserted, skipped, deleted_since, links_back.inserted, links_back.skipped, links_back.unmatched, sessions_inserted, sessions_skipped, messages_inserted, messages_skipped, user_id
    );
    let deleted_note = if deleted_since > 0 {
        format!(", {} deleted since the backup stayed deleted", deleted_since)
    } else { String::new() };
    Ok(serde_json::json!({
        "success": true,
        "inserted": inserted,
        "skipped": skipped,
        "deleted_since_backup": deleted_since,
        "links_inserted": links_back.inserted,
        "sessions_inserted": sessions_inserted,
        "sessions_skipped": sessions_skipped,
        "messages_inserted": messages_inserted,
        "messages_skipped": messages_skipped,
        "keys_restored": keys_restored,
        "message": format!(
            "Restored {} memories ({} already here{}){}, {} conversations ({} messages){}",
            inserted, skipped, deleted_note,
            if links_back.inserted > 0 { format!(", {} links", links_back.inserted) } else { String::new() },
            sessions_inserted, messages_inserted,
            if keys_restored > 0 { format!(", {} keys", keys_restored) } else { String::new() }
        )
    }))
}

/// The settings a backup carries: the provider keys, model choices and web-search
/// settings that travel between paired devices, minus the storage settings and the
/// Zynk Backup sign-in: those are what reaches the backup in the first place.
fn backup_key_names() -> Vec<&'static str> {
    crate::commands::models::PROPAGATABLE_KEYS.iter().copied().filter(|k| !k.starts_with("R2_") && !k.starts_with("ZYNK_BACKUP_")).collect()
}

/// What restoring the memories of a backup did.
#[derive(Debug, Default, PartialEq)]
pub struct RestoredMemories {
    pub inserted: usize,
    /// Already on this device (same text), or unusable.
    pub skipped: usize,
    /// In the backup, but deleted on this device after it was taken: left deleted.
    pub deleted_since: usize,
}

/// Put a backup's memories into the database. The restore brings back what the backup
/// holds minus anything deleted since it was taken: a memory with a tombstone here is
/// skipped and counted, never revived (Matt, 2026-10-14, reversing the 10-08 call that
/// restored rows should win; J39 showed two deleted memories returning to every device).
/// Restored rows keep the backup's created_at as their updated_at, so a peer's later
/// deletion outranks them when they sync out.
/// Every restored row belongs to the user doing the restore. A fresh install has a new
/// user id; keeping the backup's id put 851 memories where the app never looked
/// (desktop, 2026-11-02).
pub async fn restore_memories_into(pool: &sqlx::SqlitePool, user_id: &str, memories: &[serde_json::Value]) -> RestoredMemories {
    let mut out = RestoredMemories::default();
    for mem in memories {
        let content = match mem["content"].as_str() {
            Some(c) if !c.is_empty() => c.to_string(),
            _ => { out.skipped += 1; continue; }
        };

        let exists: bool = sqlx::query_scalar(
            "SELECT COUNT(*) > 0 FROM memories WHERE content = ? AND user_id = ?"
        )
        .bind(&content)
        .bind(user_id)
        .fetch_one(pool)
        .await
        .unwrap_or(false);
        if exists { out.skipped += 1; continue; }

        // Deleted here after it was made: stays deleted. A memory made again after the
        // deletion (same text, later created_at) is not the one that was deleted.
        let hash = format!("{:x}", Sha256::digest(content.as_bytes()));
        let deleted_at: Option<String> = sqlx::query_scalar(
            "SELECT deleted_at FROM deleted_memory_hashes WHERE content_hash = ?"
        )
        .bind(&hash)
        .fetch_optional(pool)
        .await
        .unwrap_or(None);
        if let Some(deleted_at) = deleted_at {
            let made = mem["created_at"].as_str().and_then(|t| t.parse::<chrono::DateTime<Utc>>().ok());
            let deleted = deleted_at.parse::<chrono::DateTime<Utc>>().ok();
            let made_after = matches!((made, deleted), (Some(m), Some(d)) if m > d);
            if !made_after { out.deleted_since += 1; continue; }
        }

        // Resolve embedding: use the backup's embedding_b64 if present; otherwise
        // regenerate locally from content so semantic recall works after restore.
        let embedding_bytes: Option<Vec<u8>> = mem["embedding_b64"]
            .as_str()
            .and_then(|s| BASE64.decode(s).ok())
            .or_else(|| {
                match crate::llm::local_embeddings::generate_local_embedding(&crate::memory::embedding_text(mem["title"].as_str(), &content)) {
                    Ok(vec) => Some(vec.iter().flat_map(|f| f.to_le_bytes()).collect()),
                    Err(e) => {
                        eprintln!("[Backup] Embedding regen failed for restored memory: {}", e);
                        None
                    }
                }
            });

        let now = Utc::now().to_rfc3339();
        let created_at = mem["created_at"].as_str().map(String::from).unwrap_or_else(|| now.clone());
        let result = sqlx::query(
            "INSERT INTO memories (
                title, content, source_type, session_id, user_id, namespace,
                is_syncable, is_shareable, is_ephemeral, entities_detected,
                event_type, original_text, created_at, updated_at, embedding
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        )
        .bind(mem["title"].as_str())
        .bind(&content)
        .bind(mem["source_type"].as_str())
        .bind(mem["session_id"].as_str())
        .bind(user_id)
        .bind(mem["namespace"].as_str().unwrap_or("general"))
        .bind(mem["is_syncable"].as_bool().unwrap_or(true))
        .bind(mem["is_shareable"].as_bool().unwrap_or(false))
        .bind(mem["is_ephemeral"].as_bool().unwrap_or(false))
        .bind(mem["entities_detected"].as_str().unwrap_or("[]"))   // NOT NULL; absent from some backups
        .bind(mem["event_type"].as_str())
        .bind(mem["original_text"].as_str())
        .bind(&created_at)
        .bind(&created_at)
        .bind(&embedding_bytes)
        .execute(pool)
        .await;

        match result {
            Ok(_) => out.inserted += 1,
            Err(e) => eprintln!("[Backup] Insert failed for memory: {}", e),
        }
    }
    out
}

/// What restoring the links of a backup did.
#[derive(Debug, Default, PartialEq)]
pub struct RestoredLinks {
    pub inserted: usize,
    /// Already here (same sync id, or the same pair and type), or unusable.
    pub skipped: usize,
    /// One end is not on this device: deleted since the backup, or never restored.
    pub unmatched: usize,
}

/// Put a backup's relationship links back between the memories now on this device
/// (2026-11-09). Each end is matched by the hash of its text, since memory ids differ
/// between devices; a link whose memory is not here is left out and counted. A link
/// already present, by sync id or by the same pair and type, is skipped. Inserted links
/// go to the peers through the outbox like any other link.
pub async fn restore_links_into(pool: &sqlx::SqlitePool, user_id: &str, links: &[serde_json::Value]) -> RestoredLinks {
    let mut out = RestoredLinks::default();
    if links.is_empty() { return out; }
    let rows: Vec<(i64, String)> = sqlx::query_as("SELECT id, content FROM memories WHERE user_id = ?")
        .bind(user_id).fetch_all(pool).await.unwrap_or_default();
    let by_hash: std::collections::HashMap<String, i64> = rows.into_iter().map(|(id, c)| (sha256_hex(c.as_bytes()), id)).collect();
    for link in links {
        let (Some(sh), Some(th), Some(kind)) = (link["source_hash"].as_str(), link["target_hash"].as_str(), link["relation_type"].as_str()) else { out.skipped += 1; continue; };
        let (Some(&source), Some(&target)) = (by_hash.get(sh), by_hash.get(th)) else { out.unmatched += 1; continue; };
        if source == target { out.skipped += 1; continue; }
        let sync_id = link["sync_id"].as_str().map(str::to_string);
        if let Some(sid) = &sync_id {
            let have: Option<i64> = sqlx::query_scalar("SELECT id FROM memory_links WHERE sync_id = ?")
                .bind(sid).fetch_optional(pool).await.unwrap_or(None);
            if have.is_some() { out.skipped += 1; continue; }
        }
        let same: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM memory_links WHERE source_memory_id = ? AND target_memory_id = ? AND relation_type = ?")
            .bind(source).bind(target).bind(kind).fetch_optional(pool).await.unwrap_or(None);
        if same.is_some() { out.skipped += 1; continue; }
        let created_at = link["created_at"].as_str().map(String::from).unwrap_or_else(|| Utc::now().to_rfc3339());
        let result = sqlx::query(
            "INSERT INTO memory_links (source_memory_id, target_memory_id, relation_type, confidence, notes, created_by, created_at, sync_id)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(source).bind(target).bind(kind)
            .bind(link["confidence"].as_f64().unwrap_or(0.5).clamp(0.0, 1.0))
            .bind(link["notes"].as_str())
            .bind(link["created_by"].as_str().unwrap_or("system"))
            .bind(&created_at)
            .bind(&sync_id)
            .execute(pool).await;
        match result {
            Ok(_) => out.inserted += 1,
            Err(e) => { eprintln!("[Backup] Insert failed for link: {}", e); out.skipped += 1; }
        }
    }
    out
}

#[cfg(test)]
mod restore_tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn pool() -> sqlx::SqlitePool {
        let pool = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        pool
    }

    fn backed_up(content: &str) -> serde_json::Value {
        serde_json::json!({
            "content": content, "title": content, "created_at": "2026-10-01T12:00:00+00:00",
            "embedding_b64": BASE64.encode([0u8; 8]),
        })
    }

    /// A memory deleted after the backup was taken stays deleted; the rest come back
    /// with the backup's time, not now.
    #[tokio::test]
    async fn restore_leaves_what_was_deleted_since_the_backup_deleted() {
        let pool = pool().await;
        let deleted = "My favourite colour is orange";
        sqlx::query("INSERT INTO deleted_memory_hashes (content_hash) VALUES (?)")
            .bind(format!("{:x}", Sha256::digest(deleted.as_bytes()))).execute(&pool).await.unwrap();
        let backup = vec![backed_up("The spare key is with the neighbour"), backed_up(deleted), backed_up("")];

        let r = restore_memories_into(&pool, "u1", &backup).await;
        assert_eq!(r, RestoredMemories { inserted: 1, skipped: 1, deleted_since: 1 });

        let rows: Vec<(String, String)> = sqlx::query_as("SELECT content, updated_at FROM memories").fetch_all(&pool).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "The spare key is with the neighbour");
        assert!(rows[0].1.starts_with("2026-10-01T12:00:00"), "restored row must keep the backup's time, got {}", rows[0].1);
        // The tombstone is untouched: a second restore skips it again.
        let again = restore_memories_into(&pool, "u1", &backup).await;
        assert_eq!(again, RestoredMemories { inserted: 0, skipped: 2, deleted_since: 1 });

        // The same text made again after the deletion is a new memory and comes back.
        let mut remade = backed_up(deleted);
        remade["created_at"] = serde_json::json!("2099-01-01T00:00:00+00:00");
        let r = restore_memories_into(&pool, "u1", &[remade]).await;
        assert_eq!(r, RestoredMemories { inserted: 1, skipped: 0, deleted_since: 0 });
    }

    /// Links come back between the memories they joined, matched by text, once each; a
    /// link to a memory deleted since the backup is left out; the restored link is queued
    /// for the peers (2026-11-09).
    #[tokio::test]
    async fn restore_puts_links_back_between_the_restored_memories() {
        let pool = pool().await;
        let a = "The spare key is with the neighbour";
        let b = "The neighbour is called Dana";
        let gone = "My favourite colour is orange";
        sqlx::query("INSERT INTO deleted_memory_hashes (content_hash) VALUES (?)")
            .bind(sha256_hex(gone.as_bytes())).execute(&pool).await.unwrap();
        let link = |s: &str, t: &str, kind: &str| serde_json::json!({
            "source_hash": sha256_hex(s.as_bytes()), "target_hash": sha256_hex(t.as_bytes()), "relation_type": kind,
            "confidence": 0.8, "created_by": "llm", "created_at": "2026-10-01T12:00:00+00:00",
            "sync_id": format!("{}{}", &sha256_hex(s.as_bytes())[..16], &sha256_hex(t.as_bytes())[..16]),
        });
        let links = vec![link(a, b, "related"), link(a, gone, "contradicts")];
        restore_memories_into(&pool, "u1", &[backed_up(a), backed_up(b), backed_up(gone)]).await;

        let r = restore_links_into(&pool, "u1", &links).await;
        assert_eq!(r, RestoredLinks { inserted: 1, skipped: 0, unmatched: 1 });
        let rows: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT s.content, t.content, l.relation_type FROM memory_links l \
             JOIN memories s ON s.id = l.source_memory_id JOIN memories t ON t.id = l.target_memory_id")
            .fetch_all(&pool).await.unwrap();
        assert_eq!(rows, vec![(a.to_string(), b.to_string(), "related".to_string())]);
        let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_outbox WHERE table_name = 'memory_links' AND op = 'insert'")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(queued, 1, "the restored link goes to the peers");

        let again = restore_links_into(&pool, "u1", &links).await;
        assert_eq!(again, RestoredLinks { inserted: 0, skipped: 1, unmatched: 1 }, "a second restore adds nothing");
        assert_eq!(restore_links_into(&pool, "u1", &[]).await, RestoredLinks::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A backup opened with the wrong key (a passphrase typed differently, most often) is
    /// answered with what to do, in the window's own names for the controls.
    #[test]
    fn a_key_that_does_not_fit_is_said_in_plain_words() {
        let (right, wrong) = ([7u8; 32], [8u8; 32]);
        let locked = encrypt_bytes(&right, b"{\"version\":2}").unwrap();
        assert_eq!(open_backup(&right, &locked).unwrap(), b"{\"version\":2}".to_vec());
        let said = open_backup(&wrong, &locked).unwrap_err();
        assert_eq!(said, WRONG_KEY);
        assert!(said.contains("Nothing was restored") && said.contains("exactly as you first did"));
        assert!(!said.contains("Decryption") && !said.contains("corrupted"), "{said}");
        // The controls it names are in the window under those names.
        let window = include_str!("../../../src/components/MemoryManagerModal.jsx");
        let storage = include_str!("../../../src/components/CloudBackupSettings.jsx");
        for name in ["Use passphrase instead", "I have a saved key"] { assert!(said.contains(name) && window.contains(name), "{name}"); }
        assert!(storage.contains("<Icon name=\"key\" /> Key") && window.contains("Storage {showStorage"), "the Key button in the Storage panel");
        // A file too short to be a backup is still said as that.
        assert_eq!(open_backup(&right, b"short").unwrap_err(), "Encrypted data too short");
    }

    #[test]
    fn a_saved_key_is_read_however_it_was_pasted() {
        let key = "0123456789abcdef".repeat(4);
        assert_eq!(read_saved_key(&key).as_deref(), Some(key.as_str()));
        // Capitals, spaces, line breaks and dashes from a note or a password manager.
        let pasted = format!("  {}\n{} - {} ", &key[..20].to_uppercase(), &key[20..40], &key[40..]);
        assert_eq!(read_saved_key(&pasted).as_deref(), Some(key.as_str()));
        // Not a key: too short, a letter outside a to f, a passphrase.
        for no in [&key[..63], "g123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef", "my dog is called rex", ""] {
            assert!(read_saved_key(no).is_none(), "{no}");
        }
    }
    use super::r2_refusal;

    #[test]
    fn a_refusal_from_cloudflare_says_what_to_change() {
        let xml = |code: &str| format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><Error><Code>{}</Code><Message>x</Message></Error>", code);
        // Matt's case, 2026-12-08: a token made read-only.
        let w = r2_refusal("write", 403, &xml("AccessDenied"), "zynkbot-backups");
        assert!(w.contains("not allowed to write to the bucket \"zynkbot-backups\"") && w.contains("Object Read & Write") && !w.contains("<Code>"), "{}", w);
        assert!(r2_refusal("read", 403, &xml("AccessDenied"), "b").contains("not allowed to read the bucket \"b\""));
        assert!(r2_refusal("write", 403, &xml("SignatureDoesNotMatch"), "b").contains("Secret Access Key"));
        assert!(r2_refusal("write", 401, "", "b").contains("Access Key ID") && r2_refusal("write", 403, &xml("InvalidAccessKeyId"), "b").contains("Access Key ID"));
        assert!(r2_refusal("write", 404, &xml("NoSuchBucket"), "my-bucket").contains("no bucket named \"my-bucket\""));
        // Anything else is shown as it came.
        assert_eq!(r2_refusal("write", 500, "oops", "b"), "R2 PUT error 500: oops");
    }
}
