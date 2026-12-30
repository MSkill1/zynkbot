//! Zynk Backup, as the app sees it: the backup ContainAI hosts (`services/zynk-backup`).
//!
//! The service holds an email address, whether the subscription is paid, and backup files
//! that were locked on this device before they left it. This file signs a device in with a
//! code sent by email, keeps the pass the service gives back, sends a locked backup up in
//! parts and brings one back. It never sees an unlocked backup: locking and unlocking stay
//! in `backup.rs`, and the key never leaves the person's own devices.
//!
//! Before the service opens to everyone (`OPEN` false) the Storage panel shows the box
//! greyed, with one line, and nothing here is called until a beta tester
//! signs in: the app makes no request to the service on its own. Backups go where they
//! always went. With an empty `SERVICE` every command answers that Zynk Backup is not
//! available and the panel shows none of it.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::time::Duration;

/// Where the service lives.
const SERVICE: &str = "https://zynk-backup.zynk-backup.workers.dev";

/// Whether Zynk Backup is open to everyone in this build. False until the service opens
/// (not tied to version 1.0 since 2026-12-23): the box is greyed ("Not open yet.") and
/// only a beta tester signs in.
const OPEN: bool = false;

/// Whether "Send to ContainAI" shows in Report a problem. True since the service was
/// given a mailbox to pass reports on to (2026-12-11).
const REPORTS_OPEN: bool = true;

/// A debug build may switch either on for a trial (ZYNK_BACKUP_OPEN=1, ZYNK_REPORTS_OPEN=1).
fn switched(built: bool, name: &str) -> bool {
    if cfg!(debug_assertions) {
        if let Ok(v) = std::env::var(name) { return v.trim() == "1"; }
    }
    built
}

/// What a signed-in device keeps: the address it signed in with, and the pass. Both are
/// stored like the app's other keys and travel to the person's paired devices the same
/// way, so signing in on one device signs in all of them. Neither goes into a backup.
pub const EMAIL_KEY: &str = "ZYNK_BACKUP_EMAIL";
pub const PASS_KEY: &str = "ZYNK_BACKUP_PASS";

/// A refusal: the service's short code, and a sentence that can be shown as it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl Refusal {
    fn of(code: &str, message: &str) -> Self {
        Refusal { status: 0, code: code.to_string(), message: message.to_string() }
    }
    fn unreachable() -> Self {
        Refusal::of("unreachable", "Zynk Backup could not be reached. Check the connection and try again.")
    }
    fn unreadable() -> Self {
        Refusal::of("bad_answer", "Zynk Backup gave an answer the app could not read. Try again in a minute.")
    }
    /// The pass is no longer good: the device has to sign in again.
    pub fn signed_out(&self) -> bool {
        self.status == 401
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// An address the app will talk to: https, or the service run on this very machine.
fn usable(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    let https = url.strip_prefix("https://").map_or(false, |rest| !rest.is_empty());
    let here = url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:");
    (https || here).then(|| url.to_string())
}

/// The address in use: the built-in one, or, in a debug build only, one named by
/// ZYNK_BACKUP_URL (the service run on this machine, for trials).
fn address() -> Option<String> {
    let named = if cfg!(debug_assertions) { std::env::var("ZYNK_BACKUP_URL").ok() } else { None };
    usable(named.as_deref().unwrap_or(SERVICE))
}

fn stored(key: &str) -> Option<String> {
    std::env::var(key).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// A backup brought back, still locked.
pub struct Fetched {
    pub id: String,
    pub locked: Vec<u8>,
    /// How the key that locked it was made, as the device that sent it said: a hint.
    pub kdf: String,
    pub created_at: Option<i64>,
}

/// Said by its size, never by its bytes.
impl std::fmt::Debug for Fetched {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Fetched {{ id: {}, {} bytes, kdf: {} }}", self.id, self.locked.len(), self.kdf)
    }
}

/// The service at one address, with this device's pass when it has one.
#[derive(Clone)]
pub struct Service {
    base: String,
    pass: Option<String>,
    http: reqwest::Client,
}

impl Service {
    pub fn at(base: &str, pass: Option<&str>) -> Self {
        let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(15)).build().unwrap_or_default();
        Service { base: base.trim_end_matches('/').to_string(), pass: pass.map(str::to_string), http }
    }

    /// The service with this device's pass. None while Zynk Backup has no address.
    pub fn here() -> Option<Self> {
        address().map(|a| Service::at(&a, stored(PASS_KEY).as_deref()))
    }

    pub fn signed_in(&self) -> bool {
        self.pass.is_some()
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let r = self.http.request(method, format!("{}{}", self.base, path));
        match &self.pass {
            Some(p) => r.bearer_auth(p),
            None => r,
        }
    }

    async fn ask(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value, Refusal> {
        let mut r = self.request(method, path).timeout(Duration::from_secs(30));
        if let Some(b) = body {
            r = r.json(&b);
        }
        read(r.send().await.map_err(|_| Refusal::unreachable())?).await
    }

    /// Ask for a sign-in code to be emailed. The answer is the same whether or not the
    /// address has an account, so nothing is learned from it.
    pub async fn send_code(&self, email: &str) -> Result<(), Refusal> {
        self.ask(reqwest::Method::POST, "/v1/signin/start", Some(json!({ "email": email.trim() }))).await.map(|_| ())
    }

    /// Trade the emailed code for a pass. Gives the pass, and the account as the service
    /// describes it.
    pub async fn sign_in(&self, email: &str, code: &str) -> Result<(String, Value), Refusal> {
        let digits: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
        let v = self.ask(reqwest::Method::POST, "/v1/signin/verify", Some(json!({ "email": email.trim(), "code": digits }))).await?;
        let pass = v.get("token").and_then(|t| t.as_str()).filter(|t| !t.is_empty()).ok_or_else(Refusal::unreadable)?;
        Ok((pass.to_string(), v.get("account").cloned().unwrap_or(Value::Null)))
    }

    /// Pass a problem report on to ContainAI, with an address for an answer if the person
    /// gave one. Sent without this device's pass, whatever `self` holds: a report is not
    /// tied to an account. `security` is the box "This is a security problem": said only
    /// when it was checked, and the service then titles its email as a security report.
    pub async fn send_report(&self, report: &str, contact: Option<&str>, security: bool) -> Result<(), Refusal> {
        let mut body = json!({ "report": report });
        if let Some(c) = contact.map(str::trim).filter(|c| !c.is_empty()) {
            body["contact"] = json!(c);
        }
        if security { body["security"] = json!(true); }
        let r = self.http.post(format!("{}/v1/report", self.base)).timeout(Duration::from_secs(30)).json(&body);
        read(r.send().await.map_err(|_| Refusal::unreachable())?).await.map(|_| ())
    }

    /// The subscription, the account's own salt for a passphrase, and the newest backup.
    pub async fn account(&self) -> Result<Value, Refusal> {
        self.ask(reqwest::Method::GET, "/v1/account", None).await
    }

    /// Give up this pass at the service.
    pub async fn sign_out(&self) -> Result<(), Refusal> {
        self.ask(reqwest::Method::POST, "/v1/signout", None).await.map(|_| ())
    }

    /// "Delete my account": the service ends the subscription, removes every stored backup,
    /// signs every device out and forgets the address. The words go along, so that a
    /// stray or repeated request removes nothing.
    pub async fn delete_account(&self) -> Result<(), Refusal> {
        self.ask(reqwest::Method::POST, "/v1/account/delete", Some(json!({ "confirm": "delete my account" }))).await.map(|_| ())
    }

    /// The payment page for this account: "monthly" or "yearly".
    pub async fn pay_url(&self, plan: &str) -> Result<String, Refusal> {
        url_in(self.ask(reqwest::Method::POST, "/v1/checkout", Some(json!({ "plan": plan }))).await?)
    }

    /// The payment company's page for changing the card or cancelling.
    pub async fn manage_url(&self) -> Result<String, Refusal> {
        url_in(self.ask(reqwest::Method::POST, "/v1/portal", None).await?)
    }

    /// Send one locked backup, in the parts the service asks for. `kdf` says how its key
    /// was made ("raw", "argon2id-v1", "argon2id-v2"), which is not a secret. Gives the
    /// stored backup as the service describes it.
    pub async fn store(&self, locked: &[u8], kdf: &str) -> Result<Value, Refusal> {
        let sha = hex::encode(Sha256::digest(locked));
        let plan = self.ask(reqwest::Method::POST, "/v1/backups", Some(json!({ "size": locked.len(), "kdf": kdf, "sha256": sha }))).await?;
        let id = plan.get("id").and_then(|v| v.as_str()).filter(|v| v.len() == 32 && v.chars().all(|c| c.is_ascii_hexdigit())).ok_or_else(Refusal::unreadable)?.to_string();
        let part = plan.get("part_bytes").and_then(|v| v.as_u64()).filter(|v| *v > 0).ok_or_else(Refusal::unreadable)? as usize;
        let parts = plan.get("parts").and_then(|v| v.as_u64()).ok_or_else(Refusal::unreadable)? as usize;
        // The plan has to add up, or the last part would be the wrong size.
        if parts != locked.len().div_ceil(part) {
            return Err(Refusal::unreadable());
        }
        for (i, piece) in locked.chunks(part).enumerate() {
            self.send_part(&id, i + 1, piece).await?;
        }
        self.ask(reqwest::Method::POST, &format!("/v1/backups/{id}/complete"), None).await
    }

    /// One part, tried up to three times: a part sent again replaces the one before it.
    async fn send_part(&self, id: &str, n: usize, piece: &[u8]) -> Result<(), Refusal> {
        let mut last = Refusal::unreachable();
        for attempt in 0..3u64 {
            if attempt > 0 {
                tokio::time::sleep(RETRY_WAIT * attempt as u32).await;
            }
            let sent = self.request(reqwest::Method::PUT, &format!("/v1/backups/{id}/parts/{n}"))
                .timeout(Duration::from_secs(600))
                .header("content-type", "application/octet-stream")
                .body(piece.to_vec())
                .send()
                .await;
            match sent {
                Err(_) => last = Refusal::unreachable(),
                Ok(resp) => match read(resp).await {
                    Ok(_) => return Ok(()),
                    // Only a fault on the way or at the storage is worth another try.
                    Err(r) if r.status >= 500 => last = r,
                    Err(r) => return Err(r),
                },
            }
        }
        Err(last)
    }

    /// Bring a backup back, still locked: one by its id, or "latest". The bytes are checked
    /// against the fingerprint the sending device gave.
    pub async fn fetch(&self, id: &str) -> Result<Fetched, Refusal> {
        let resp = self.request(reqwest::Method::GET, &format!("/v1/backups/{id}/content"))
            .timeout(Duration::from_secs(1800))
            .send()
            .await
            .map_err(|_| Refusal::unreachable())?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            let body: Option<Value> = resp.json().await.ok();
            return Err(refusal(status, body.as_ref()));
        }
        let head = |k: &str| resp.headers().get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
        let (got_id, kdf, sha, created_at) = (head("x-zynk-backup-id"), head("x-zynk-kdf"), head("x-zynk-sha256"), head("x-zynk-created-at").and_then(|v| v.parse().ok()));
        let locked = resp.bytes().await.map_err(|_| Refusal::unreachable())?.to_vec();
        if let Some(sha) = sha {
            if hex::encode(Sha256::digest(&locked)) != sha {
                return Err(Refusal::of("damaged", "The backup arrived damaged. Nothing was restored. Try again."));
            }
        }
        Ok(Fetched { id: got_id.unwrap_or_else(|| id.to_string()), locked, kdf: kdf.unwrap_or_else(|| "raw".to_string()), created_at })
    }
}

#[cfg(not(test))]
const RETRY_WAIT: Duration = Duration::from_secs(3);
#[cfg(test)]
const RETRY_WAIT: Duration = Duration::from_millis(5);

fn url_in(v: Value) -> Result<String, Refusal> {
    v.get("url").and_then(|u| u.as_str()).filter(|u| u.starts_with("https://")).map(str::to_string).ok_or_else(Refusal::unreadable)
}

/// The answer as JSON, or the refusal it carries.
async fn read(resp: reqwest::Response) -> Result<Value, Refusal> {
    let status = resp.status().as_u16();
    let body: Option<Value> = resp.json().await.ok();
    if (200..300).contains(&status) {
        return body.ok_or_else(Refusal::unreadable);
    }
    Err(refusal(status, body.as_ref()))
}

/// A refusal from the service carries its own sentence. One that does not (a proxy's page
/// in between, an empty answer) gets a sentence of ours.
fn refusal(status: u16, body: Option<&Value>) -> Refusal {
    let said = |k: &str| body.and_then(|b| b.get(k)).and_then(|v| v.as_str()).map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
    Refusal {
        status,
        code: said("error").unwrap_or_else(|| "refused".to_string()),
        message: said("message").unwrap_or_else(|| format!("Zynk Backup did not accept the request (error {status}). Try again in a minute.")),
    }
}

/// When the newest backup at the service was stored, if there is one.
pub fn latest_at(account: &Value) -> Option<chrono::DateTime<chrono::Utc>> {
    let t = account.get("latest")?.get("created_at")?.as_i64()?;
    chrono::DateTime::from_timestamp(t, 0)
}

// ── The key from a passphrase, for Zynk Backup ──────────────────────────────

/// A passphrase for Zynk Backup is at least this many words. We hold the locked files of
/// everybody who subscribes, so a passphrase that falls to guessing matters more here than
/// on storage only its owner can reach.
pub const MIN_WORDS: usize = 4;

/// The key for a passphrase and an account's own salt (the service's `salt`, 32 hex
/// characters or more; not a secret). With a salt per account, a guess has to be worked
/// out again for every person, where one fixed salt would let one run of guesses be tried
/// against everybody's file. The sentence is used exactly as typed apart from the spaces
/// at its two ends.
pub fn key_from_passphrase(passphrase: &str, salt_hex: &str) -> Result<[u8; 32], String> {
    use argon2::{Algorithm, Argon2, Params, Version};
    let phrase = passphrase.trim();
    if phrase.split_whitespace().count() < MIN_WORDS {
        return Err(format!("Use at least {MIN_WORDS} words. A short passphrase can be guessed."));
    }
    let salt = hex::decode(salt_hex.trim()).ok().filter(|s| s.len() >= 16).ok_or("Zynk Backup did not give this account's salt. Try again in a minute.")?;
    let params = Params::new(65536, 3, 1, Some(32)).map_err(|e| format!("Invalid Argon2 params: {e:?}"))?;
    let mut key = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(phrase.as_bytes(), &salt, &mut key)
        .map_err(|e| format!("Key derivation failed: {e:?}"))?;
    Ok(key)
}

/// Said when a passphrase opens nothing.
pub const WRONG_PASSPHRASE: &str = "That passphrase does not open your backup. Nothing was changed. Type the sentence exactly as you first did, with the same capitals, spaces and punctuation.";

/// Which of the keys a passphrase can give opens `locked`: the one made with the account's
/// own salt, or the one made the old way with the one fixed salt (a backup first made on
/// a person's own storage and moved here), as typed and without the spaces at its ends.
fn fitting_key(passphrase: &str, own: [u8; 32], locked: &[u8]) -> Option<([u8; 32], &'static str)> {
    use crate::commands::backup::{opens, passphrase_key_v1};
    if opens(&own, locked) {
        return Some((own, "argon2id-v2"));
    }
    let mut typed = vec![passphrase];
    if passphrase.trim() != passphrase {
        typed.push(passphrase.trim());
    }
    typed.into_iter().filter_map(|p| passphrase_key_v1(p).ok()).find(|k| opens(k, locked)).map(|k| (k, "argon2id-v1"))
}

/// The key a passphrase gives on a device signed in to Zynk Backup, and how it was made.
///
/// With no backup stored yet, the passphrase is being chosen: the key is made with the
/// account's own salt. The same when this device's own key opens the newest backup: the
/// person is changing the passphrase, and the next backup is locked with the new one. On
/// a device that cannot open the newest backup the person is typing the passphrase it was
/// locked with, on a new phone for one: the key has to open it, or nothing is changed.
pub async fn key_for_passphrase(svc: &Service, passphrase: &str, current: Option<[u8; 32]>) -> Result<([u8; 32], &'static str), String> {
    let account = svc.account().await.map_err(|r| r.message)?;
    let salt = account.get("salt").and_then(|s| s.as_str()).unwrap_or("").to_string();
    let typed = passphrase.to_string();
    let own = tokio::task::spawn_blocking(move || key_from_passphrase(&typed, &salt)).await.map_err(|e| format!("Key derivation failed: {e}"))??;
    let locked = match svc.fetch("latest").await {
        Ok(f) => f.locked,
        Err(r) if r.code == "no_backup_yet" => return Ok((own, "argon2id-v2")),
        Err(r) => return Err(r.message),
    };
    if current.map_or(false, |k| crate::commands::backup::opens(&k, &locked)) {
        return Ok((own, "argon2id-v2"));
    }
    let typed = passphrase.to_string();
    tokio::task::spawn_blocking(move || fitting_key(&typed, own, &locked)).await.map_err(|e| format!("Key derivation failed: {e}"))?.ok_or_else(|| WRONG_PASSPHRASE.to_string())
}

// ── What the Storage panel calls ─────────────────────────────────────────────

fn not_available() -> String {
    "Zynk Backup is not available yet.".to_string()
}

/// A Play Store build shows no price and no way to pay (ZYNK_PLAY_BUILD set when it is
/// built): there the app only signs in to a subscription bought on the website. The Kits
/// and Snap-ins pages ask the same question (commands::kits::list_kits).
pub(crate) fn pay_here() -> bool {
    option_env!("ZYNK_PLAY_BUILD").is_none()
}

/// What the panel shows: whether Zynk Backup exists in this build, whether this device is
/// signed in, and the account as the service describes it.
#[tauri::command]
pub async fn zynk_backup_state() -> Result<Value, String> {
    let Some(svc) = Service::here() else { return Ok(json!({ "available": false })) };
    let email = stored(EMAIL_KEY);
    let base = |signed_in: bool| json!({ "available": true, "open": switched(OPEN, "ZYNK_BACKUP_OPEN"), "signed_in": signed_in, "email": email, "pay_here": pay_here() });
    if !svc.signed_in() {
        return Ok(base(false));
    }
    match svc.account().await {
        Ok(account) => {
            let mut v = base(true);
            v["account"] = account;
            Ok(v)
        }
        // The pass was given up elsewhere, or has been replaced: this device signs in again.
        Err(r) if r.signed_out() => {
            let _ = crate::commands::models::remove_api_key(PASS_KEY.to_string()).await;
            let mut v = base(false);
            v["note"] = json!("This device is no longer signed in to Zynk Backup. Sign in again.");
            Ok(v)
        }
        Err(r) => {
            let mut v = base(true);
            v["note"] = json!(r.message);
            Ok(v)
        }
    }
}

/// Whether the Report window may offer "Send to ContainAI": only while the service has
/// an address. Until then the window is as it was, and nothing can be sent from it.
#[tauri::command]
pub async fn problem_report_can_send() -> bool {
    address().is_some() && switched(REPORTS_OPEN, "ZYNK_REPORTS_OPEN")
}

/// What the person is told when a report could not be sent. The service's own sentences
/// are about the report; the two of ours that name Zynk Backup are replaced.
fn report_refusal(r: Refusal) -> String {
    match r.code.as_str() {
        "unreachable" => "ContainAI could not be reached. Check the internet connection, or save the report as a file and send it yourself.".to_string(),
        "refused" | "bad_answer" => format!("The report was not accepted (error {}). Save it as a file and send it yourself.", r.status),
        _ => r.message,
    }
}

/// Send the report shown in the Report window to ContainAI. Called only by the person's
/// own press of Send; nothing else in the app calls it.
#[tauri::command]
pub async fn send_problem_report(report: String, contact: Option<String>, security: Option<bool>) -> Result<(), String> {
    let base = address().ok_or_else(|| "Reports cannot be sent from the app yet. Save the report as a file and send it yourself.".to_string())?;
    Service::at(&base, None).send_report(&report, contact.as_deref(), security.unwrap_or(false)).await.map_err(report_refusal)
}

#[tauri::command]
pub async fn zynk_backup_send_code(email: String) -> Result<(), String> {
    let svc = Service::here().ok_or_else(not_available)?;
    svc.send_code(&email).await.map_err(|r| r.message)
}

/// The code from the email, traded for a pass. The pass and the address are kept, and the
/// paired devices get them the way they get the app's other keys.
#[tauri::command]
pub async fn zynk_backup_sign_in(email: String, code: String) -> Result<Value, String> {
    let svc = Service::here().ok_or_else(not_available)?;
    let (pass, account) = svc.sign_in(&email, &code).await.map_err(|r| r.message)?;
    crate::commands::models::set_api_key(EMAIL_KEY.to_string(), email.trim().to_string()).await?;
    crate::commands::models::set_api_key(PASS_KEY.to_string(), pass).await?;
    Ok(account)
}

/// Sign out: the pass is given up at the service and forgotten here and on the paired
/// devices, which share it. Backups already stored stay where they are.
#[tauri::command]
pub async fn zynk_backup_sign_out() -> Result<(), String> {
    if let Some(svc) = Service::here().filter(|s| s.signed_in()) {
        // Forgotten here whatever the service answers: a device that cannot reach it must
        // still be able to sign out.
        let _ = svc.sign_out().await;
    }
    crate::commands::models::remove_api_key(PASS_KEY.to_string()).await
}

/// Delete my account (Matt, 2026-12-28: "That's an actual hole in the backup feature, not
/// having a delete my account."). Unlike signing out, this has to reach the service: when
/// it cannot, nothing is forgotten here either, and the person reads why and tries again.
/// Afterwards the pass and the address are forgotten here and on the paired devices. The
/// memories on the devices are not touched.
#[tauri::command]
pub async fn zynk_backup_delete_account() -> Result<(), String> {
    let svc = Service::here().filter(|s| s.signed_in()).ok_or("Sign in to Zynk Backup first.")?;
    svc.delete_account().await.map_err(|r| r.message)?;
    crate::commands::models::remove_api_key(PASS_KEY.to_string()).await?;
    let _ = crate::commands::models::remove_api_key(EMAIL_KEY.to_string()).await;
    Ok(())
}

/// Whether this copy names prices and a place to pay: false in a copy built for the Play
/// Store. The tours ask, for the three sentences that name the price of Zynk Backup.
#[tauri::command]
pub fn zynk_backup_pay_here() -> bool {
    pay_here()
}

#[tauri::command]
pub async fn zynk_backup_pay_url(plan: String) -> Result<String, String> {
    if !pay_here() {
        return Err(not_available());
    }
    let svc = Service::here().filter(|s| s.signed_in()).ok_or("Sign in to Zynk Backup first.")?;
    svc.pay_url(&plan).await.map_err(|r| r.message)
}

#[tauri::command]
pub async fn zynk_backup_manage_url() -> Result<String, String> {
    if !pay_here() {
        return Err(not_available());
    }
    let svc = Service::here().filter(|s| s.signed_in()).ok_or("Sign in to Zynk Backup first.")?;
    svc.manage_url().await.map_err(|r| r.message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::{Path, State};
    use axum::http::{HeaderMap, StatusCode};
    use axum::response::IntoResponse;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    /// The service, as far as the app can tell: the same addresses, answers and refusals
    /// as `services/zynk-backup`, kept in memory.
    #[derive(Default)]
    struct Stand {
        /// What was asked, in order: "POST /v1/backups", "PUT part 2 (1000 bytes)", ...
        asked: Vec<String>,
        part_bytes: usize,
        /// The plan the service gives says this many parts, when a test wants it wrong.
        parts_said: Option<usize>,
        parts: BTreeMap<usize, Vec<u8>>,
        /// A part the storage drops, and how many more times it will.
        drop_part: Option<(usize, u32)>,
        /// A refusal for the next request that makes a backup.
        refuse_new: Option<(u16, &'static str, &'static str)>,
        stored: Option<Vec<u8>>,
        kdf: String,
        sha_said: Option<String>,
        /// The fingerprint sent with a download, when a test wants it wrong.
        sha_sent: Option<String>,
        email_asked: Option<String>,
        code_given: Option<String>,
        salt: String,
        signed_out: bool,
        /// Problem reports received: whether a pass came with it, and the body.
        reports: Vec<(bool, Value)>,
        refuse_report: Option<(u16, &'static str, &'static str)>,
    }
    type Shared = Arc<Mutex<Stand>>;
    const PASS: &str = "pass-for-the-test";
    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn refuse(status: u16, code: &str, message: &str) -> axum::response::Response {
        (StatusCode::from_u16(status).unwrap(), axum::Json(json!({ "error": code, "message": message }))).into_response()
    }
    fn signed_in(h: &HeaderMap, s: &Stand) -> bool {
        !s.signed_out && h.get("authorization").and_then(|v| v.to_str().ok()) == Some(&format!("Bearer {PASS}"))
    }
    const SIGN_IN_AGAIN: &str = "This device is not signed in to Zynk Backup. Sign in again.";

    async fn stand(part_bytes: usize) -> (String, Shared) {
        let shared: Shared = Arc::new(Mutex::new(Stand { part_bytes, salt: "00112233445566778899aabbccddeeff".into(), ..Default::default() }));
        let start = |State(s): State<Shared>, axum::Json(b): axum::Json<Value>| async move {
            let mut s = s.lock().unwrap();
            s.asked.push("POST /v1/signin/start".into());
            s.email_asked = b["email"].as_str().map(str::to_string);
            axum::Json(json!({ "ok": true }))
        };
        let verify = |State(s): State<Shared>, axum::Json(b): axum::Json<Value>| async move {
            let mut s = s.lock().unwrap();
            s.asked.push("POST /v1/signin/verify".into());
            s.code_given = b["code"].as_str().map(str::to_string);
            if b["code"] == "12345678" {
                axum::Json(json!({ "token": PASS, "account": { "email": b["email"], "status": "none" } })).into_response()
            } else {
                refuse(400, "bad_code", "That code is not right, or it has run out. Ask for a new one.")
            }
        };
        let account = |State(s): State<Shared>, h: HeaderMap| async move {
            let s = s.lock().unwrap();
            if !signed_in(&h, &s) { return refuse(401, "signed_out", SIGN_IN_AGAIN); }
            let latest = s.stored.as_ref().map(|b| json!({ "id": ID, "size": b.len(), "kdf": s.kdf, "created_at": 1_796_900_000i64 }));
            axum::Json(json!({ "email": "someone@example.com", "status": "active", "can_upload": true, "can_download": true, "salt": s.salt, "latest": latest })).into_response()
        };
        let new_backup = |State(s): State<Shared>, h: HeaderMap, axum::Json(b): axum::Json<Value>| async move {
            let mut s = s.lock().unwrap();
            s.asked.push("POST /v1/backups".into());
            if !signed_in(&h, &s) { return refuse(401, "signed_out", SIGN_IN_AGAIN); }
            if let Some((status, code, message)) = s.refuse_new.take() { return refuse(status, code, message); }
            let size = b["size"].as_u64().unwrap() as usize;
            s.kdf = b["kdf"].as_str().unwrap_or("").to_string();
            s.sha_said = b["sha256"].as_str().map(str::to_string);
            s.parts.clear();
            let parts = s.parts_said.unwrap_or(size.div_ceil(s.part_bytes));
            (StatusCode::CREATED, axum::Json(json!({ "id": ID, "part_bytes": s.part_bytes, "parts": parts }))).into_response()
        };
        let part = |State(s): State<Shared>, Path((_id, n)): Path<(String, usize)>, h: HeaderMap, body: axum::body::Bytes| async move {
            let mut s = s.lock().unwrap();
            s.asked.push(format!("PUT part {n} ({} bytes)", body.len()));
            if !signed_in(&h, &s) { return refuse(401, "signed_out", SIGN_IN_AGAIN); }
            if let Some((which, left)) = s.drop_part {
                if which == n && left > 0 {
                    s.drop_part = Some((which, left - 1));
                    return refuse(502, "storage_refused", "The storage did not take that part. Try again.");
                }
            }
            s.parts.insert(n, body.to_vec());
            axum::Json(json!({ "n": n })).into_response()
        };
        let complete = |State(s): State<Shared>, Path(_id): Path<String>| async move {
            let mut s = s.lock().unwrap();
            s.asked.push("POST complete".into());
            let whole: Vec<u8> = s.parts.values().flatten().copied().collect();
            let view = json!({ "id": ID, "size": whole.len(), "kdf": s.kdf, "created_at": 1_796_900_000i64 });
            s.stored = Some(whole);
            axum::Json(view)
        };
        let content = |State(s): State<Shared>, Path(id): Path<String>, h: HeaderMap| async move {
            let mut s = s.lock().unwrap();
            s.asked.push(format!("GET {id}"));
            if !signed_in(&h, &s) { return refuse(401, "signed_out", SIGN_IN_AGAIN); }
            let Some(bytes) = s.stored.clone() else { return refuse(404, "no_backup_yet", "No backup is stored yet.") };
            let sha = s.sha_sent.clone().unwrap_or_else(|| hex::encode(Sha256::digest(&bytes)));
            ([("x-zynk-backup-id", ID.to_string()), ("x-zynk-kdf", s.kdf.clone()), ("x-zynk-sha256", sha), ("x-zynk-created-at", "1796900000".to_string())], bytes).into_response()
        };
        let checkout = |axum::Json(b): axum::Json<Value>| async move { axum::Json(json!({ "url": format!("https://pay.example/{}", b["plan"].as_str().unwrap_or("")) })) };
        let portal = || async { axum::Json(json!({ "url": "http://not-https.example/manage" })) };
        let signout = |State(s): State<Shared>| async move { s.lock().unwrap().signed_out = true; axum::Json(json!({ "ok": true })) };
        // "Delete my account", as the service does it: the words must come along; then the
        // stored backup is gone and the pass no longer works.
        let delete = |State(s): State<Shared>, h: HeaderMap, axum::Json(b): axum::Json<Value>| async move {
            let mut s = s.lock().unwrap();
            s.asked.push("POST /v1/account/delete".into());
            if !signed_in(&h, &s) { return refuse(401, "signed_out", SIGN_IN_AGAIN); }
            if b["confirm"] != "delete my account" { return refuse(400, "bad_request", "The request was not understood."); }
            s.stored = None;
            s.signed_out = true;
            axum::Json(json!({ "ok": true })).into_response()
        };
        let not_ours = || async { (StatusCode::BAD_GATEWAY, axum::response::Html("<html><body>502 Bad Gateway</body></html>")) };
        let report = |State(s): State<Shared>, h: HeaderMap, axum::Json(b): axum::Json<Value>| async move {
            let mut s = s.lock().unwrap();
            if let Some((status, code, message)) = s.refuse_report.take() { return refuse(status, code, message); }
            s.reports.push((h.contains_key("authorization"), b));
            axum::Json(json!({ "ok": true })).into_response()
        };
        let app = axum::Router::new()
            .route("/v1/signin/start", axum::routing::post(start))
            .route("/v1/signin/verify", axum::routing::post(verify))
            .route("/v1/account", axum::routing::get(account))
            .route("/v1/backups", axum::routing::post(new_backup))
            .route("/v1/backups/:id/parts/:n", axum::routing::put(part))
            .route("/v1/backups/:id/complete", axum::routing::post(complete))
            .route("/v1/backups/:id/content", axum::routing::get(content))
            .route("/v1/checkout", axum::routing::post(checkout))
            .route("/v1/portal", axum::routing::post(portal))
            .route("/v1/signout", axum::routing::post(signout))
            .route("/v1/account/delete", axum::routing::post(delete))
            .route("/v1/report", axum::routing::post(report))
            .route("/gone/v1/report", axum::routing::post(not_ours))
            .route("/gone/v1/account", axum::routing::get(not_ours))
            .with_state(shared.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind the stand-in");
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        tokio::spawn(async move { axum::serve(listener, app).await.expect("the stand-in service"); });
        (base, shared)
    }

    #[test]
    fn only_https_or_this_very_machine_is_talked_to() {
        assert_eq!(usable("https://backup.containai.ai/").as_deref(), Some("https://backup.containai.ai"));
        assert_eq!(usable(" http://127.0.0.1:8787 ").as_deref(), Some("http://127.0.0.1:8787"));
        assert_eq!(usable("http://localhost:8787").as_deref(), Some("http://localhost:8787"));
        for no in ["", "https://", "http://backup.containai.ai", "http://10.0.0.5:8787", "ftp://backup.containai.ai", "backup.containai.ai", "http://127.0.0.1.evil.example:80"] {
            assert_eq!(usable(no), None, "{no}");
        }
        // The built-in address is one the app will talk to.
        assert!(usable(SERVICE).is_some_and(|u| u.starts_with("https://")));
        // Until version 1.0 the box is greyed for everyone but a beta tester; opening
        // it is a deliberate change here. "Send to ContainAI" shows since 2026-12-11.
        assert!(!OPEN);
        assert!(REPORTS_OPEN);
    }

    #[tokio::test]
    async fn signing_in_trades_the_emailed_code_for_a_pass() {
        let (base, shared) = stand(1000).await;
        let svc = Service::at(&base, None);
        assert!(!svc.signed_in());
        svc.send_code("  someone@example.com ").await.unwrap();
        assert_eq!(shared.lock().unwrap().email_asked.as_deref(), Some("someone@example.com"));
        // The code as a person types it from the email, with a space in the middle.
        let (pass, account) = svc.sign_in("someone@example.com", " 1234 5678 ").await.unwrap();
        assert_eq!(shared.lock().unwrap().code_given.as_deref(), Some("12345678"));
        assert_eq!(pass, PASS);
        assert_eq!(account["status"], "none");
        // A wrong code: the service's own sentence is what the person reads.
        let wrong = svc.sign_in("someone@example.com", "0000 0000").await.unwrap_err();
        assert_eq!((wrong.status, wrong.code.as_str()), (400, "bad_code"));
        assert_eq!(wrong.to_string(), "That code is not right, or it has run out. Ask for a new one.");
        // With the pass the account answers; without it, or after signing out, the device signs in again.
        let with = Service::at(&base, Some(&pass));
        assert!(with.signed_in());
        assert_eq!(with.account().await.unwrap()["status"], "active");
        assert!(svc.account().await.unwrap_err().signed_out());
        with.sign_out().await.unwrap();
        assert!(with.account().await.unwrap_err().signed_out());
    }

    #[tokio::test]
    async fn deleting_the_account_sends_the_words_and_needs_the_pass() {
        let (base, shared) = stand(1000).await;
        // Without a pass the service refuses, and says to sign in.
        assert!(Service::at(&base, None).delete_account().await.unwrap_err().signed_out());
        let svc = Service::at(&base, Some(PASS));
        svc.store(b"a locked backup", "argon2id-v2").await.unwrap();
        assert!(shared.lock().unwrap().stored.is_some());
        svc.delete_account().await.unwrap();
        assert!(shared.lock().unwrap().stored.is_none());
        assert_eq!(shared.lock().unwrap().asked.last().map(String::as_str), Some("POST /v1/account/delete"));
        // The pass is worth nothing afterwards.
        assert!(svc.account().await.unwrap_err().signed_out());
    }

    #[tokio::test]
    async fn a_backup_goes_up_in_parts_and_comes_back_the_same() {
        let (base, shared) = stand(1000).await;
        let svc = Service::at(&base, Some(PASS));
        let locked: Vec<u8> = (0..2500u32).map(|i| (i % 251) as u8).collect();
        let view = svc.store(&locked, "argon2id-v2").await.unwrap();
        assert_eq!(view["size"], 2500);
        {
            let s = shared.lock().unwrap();
            assert_eq!(s.asked, ["POST /v1/backups", "PUT part 1 (1000 bytes)", "PUT part 2 (1000 bytes)", "PUT part 3 (500 bytes)", "POST complete"]);
            assert_eq!(s.kdf, "argon2id-v2");
            assert_eq!(s.sha_said.as_deref(), Some(hex::encode(Sha256::digest(&locked)).as_str()));
            assert_eq!(s.stored.as_deref(), Some(locked.as_slice()));
        }
        let back = svc.fetch("latest").await.unwrap();
        assert_eq!(back.locked, locked);
        assert_eq!((back.id.as_str(), back.kdf.as_str(), back.created_at), (ID, "argon2id-v2", Some(1_796_900_000)));
        assert_eq!(latest_at(&svc.account().await.unwrap()).map(|t| t.timestamp()), Some(1_796_900_000));
        // One that is exactly one part long is one part, not one and an empty one.
        shared.lock().unwrap().asked.clear();
        svc.store(&locked[..1000], "raw").await.unwrap();
        assert_eq!(shared.lock().unwrap().asked, ["POST /v1/backups", "PUT part 1 (1000 bytes)", "POST complete"]);
    }

    #[tokio::test]
    async fn a_part_the_storage_drops_is_sent_again_and_a_refusal_is_not() {
        let (base, shared) = stand(1000).await;
        let svc = Service::at(&base, Some(PASS));
        let locked = vec![7u8; 2200];
        // Dropped twice, taken the third time.
        shared.lock().unwrap().drop_part = Some((2, 2));
        svc.store(&locked, "raw").await.unwrap();
        assert_eq!(shared.lock().unwrap().asked.iter().filter(|a| a.starts_with("PUT part 2")).count(), 3);
        assert_eq!(shared.lock().unwrap().stored.as_deref(), Some(locked.as_slice()));
        // Dropped every time: the backup fails with the service's sentence, and nothing is completed.
        { let mut s = shared.lock().unwrap(); s.asked.clear(); s.drop_part = Some((1, 9)); }
        let failed = svc.store(&locked, "raw").await.unwrap_err();
        assert_eq!((failed.status, failed.code.as_str()), (502, "storage_refused"));
        assert_eq!(shared.lock().unwrap().asked, ["POST /v1/backups", "PUT part 1 (1000 bytes)", "PUT part 1 (1000 bytes)", "PUT part 1 (1000 bytes)"]);
        // A subscription that is not paid is said once, in the service's words, with nothing sent.
        { let mut s = shared.lock().unwrap(); s.asked.clear(); s.drop_part = None; s.refuse_new = Some((402, "subscription_inactive", "Zynk Backup is not paid for on this account yet.")); }
        let unpaid = svc.store(&locked, "raw").await.unwrap_err();
        assert_eq!((unpaid.status, unpaid.code.as_str(), unpaid.to_string().as_str()), (402, "subscription_inactive", "Zynk Backup is not paid for on this account yet."));
        assert_eq!(shared.lock().unwrap().asked, ["POST /v1/backups"]);
        // A pass that is no longer good.
        let stale = Service::at(&base, Some("an-old-pass")).store(&locked, "raw").await.unwrap_err();
        assert!(stale.signed_out());
    }

    #[tokio::test]
    async fn a_plan_that_does_not_add_up_and_a_backup_that_arrives_damaged_are_refused() {
        let (base, shared) = stand(1000).await;
        let svc = Service::at(&base, Some(PASS));
        let locked = vec![3u8; 1500];
        shared.lock().unwrap().parts_said = Some(5);
        assert_eq!(svc.store(&locked, "raw").await.unwrap_err().code, "bad_answer");
        assert_eq!(shared.lock().unwrap().asked, ["POST /v1/backups"], "no part is sent on a plan that is wrong");
        shared.lock().unwrap().parts_said = None;
        // Nothing stored yet.
        assert_eq!(svc.fetch("latest").await.unwrap_err().code, "no_backup_yet");
        svc.store(&locked, "raw").await.unwrap();
        shared.lock().unwrap().sha_sent = Some("00".repeat(32));
        let damaged = svc.fetch("latest").await.err().expect("a fingerprint that does not fit");
        assert_eq!(damaged.code, "damaged");
        assert!(damaged.to_string().contains("Nothing was restored"));
    }

    #[tokio::test]
    async fn an_answer_that_is_not_the_services_gets_a_plain_sentence() {
        let (base, _shared) = stand(1000).await;
        // A proxy's own error page in between.
        let gone = Service::at(&format!("{base}/gone"), Some(PASS)).account().await.unwrap_err();
        assert_eq!((gone.status, gone.code.as_str()), (502, "refused"));
        assert_eq!(gone.to_string(), "Zynk Backup did not accept the request (error 502). Try again in a minute.");
        // Nothing listening at all.
        let nobody = Service::at("http://127.0.0.1:9", Some(PASS)).account().await.unwrap_err();
        assert_eq!(nobody.code, "unreachable");
        // The payment page is given as it is; an address that is not https is not opened.
        let svc = Service::at(&base, Some(PASS));
        assert_eq!(svc.pay_url("yearly").await.unwrap(), "https://pay.example/yearly");
        assert_eq!(svc.manage_url().await.unwrap_err().code, "bad_answer");
    }

    #[tokio::test]
    async fn a_problem_report_goes_without_the_pass_and_a_refusal_is_a_sentence_about_the_report() {
        let (base, shared) = stand(1000).await;
        // Signed in or not, the pass does not travel with a report; an empty address is left out.
        Service::at(&base, Some(PASS)).send_report("the report", Some("  sam@example.com "), false).await.unwrap();
        Service::at(&base, None).send_report("another", Some("   "), false).await.unwrap();
        // "This is a security problem" travels only when the box was checked.
        Service::at(&base, None).send_report("a third", None, true).await.unwrap();
        {
            let s = shared.lock().unwrap();
            assert_eq!(s.reports.len(), 3);
            assert_eq!(s.reports[0], (false, json!({ "report": "the report", "contact": "sam@example.com" })));
            assert_eq!(s.reports[1], (false, json!({ "report": "another" })));
            assert_eq!(s.reports[2], (false, json!({ "report": "a third", "security": true })));
        }
        // The service's own sentence is passed on as it is.
        shared.lock().unwrap().refuse_report = Some((400, "bad_email", "That does not look like an email address. Correct it, or leave the box empty."));
        let said = report_refusal(Service::at(&base, None).send_report("x", Some("sam at example"), false).await.unwrap_err());
        assert_eq!(said, "That does not look like an email address. Correct it, or leave the box empty.");
        // Ours never name Zynk Backup: the person was sending a report.
        let gone = report_refusal(Service::at(&format!("{base}/gone"), None).send_report("x", None, false).await.unwrap_err());
        assert_eq!(gone, "The report was not accepted (error 502). Save it as a file and send it yourself.");
        let nobody = report_refusal(Service::at("http://127.0.0.1:9", None).send_report("x", None, false).await.unwrap_err());
        assert!(nobody.starts_with("ContainAI could not be reached."), "{nobody}");
        assert!(!nobody.contains("Zynk Backup") && !gone.contains("Zynk Backup"));
    }

    #[test]
    fn a_passphrase_makes_a_key_with_the_accounts_own_salt() {
        let (salt_a, salt_b) = ("00112233445566778899aabbccddeeff", "ffeeddccbbaa99887766554433221100");
        let phrase = "correct horse battery staple";
        let key = key_from_passphrase(phrase, salt_a).unwrap();
        // The same sentence, the same account: the same key, on any device. The spaces at its two ends do not count.
        assert_eq!(key_from_passphrase("  correct horse battery staple\n", salt_a).unwrap(), key);
        // Another account's salt gives another key, so one run of guesses works against one person only.
        assert_ne!(key_from_passphrase(phrase, salt_b).unwrap(), key);
        // And it is not the key the one fixed salt gives.
        assert_ne!(crate::commands::backup::passphrase_key_v1(phrase).unwrap(), key);
        // Capitals count.
        assert_ne!(key_from_passphrase("Correct horse battery staple", salt_a).unwrap(), key);
        // Fewer than four words is turned down before any work is done; so is an account with no salt.
        assert!(key_from_passphrase("three short words", salt_a).unwrap_err().contains("at least 4 words"));
        assert!(key_from_passphrase(phrase, "").is_err());
        assert!(key_from_passphrase(phrase, "not hex").is_err());
        assert!(key_from_passphrase(phrase, "0011").is_err(), "a salt too short to be one");
    }

    #[tokio::test]
    async fn a_passphrase_is_chosen_changed_or_has_to_open_the_backup() {
        use crate::commands::backup::{encrypt_bytes, opens, passphrase_key_v1};
        let (base, shared) = stand(1000).await;
        let svc = Service::at(&base, Some(PASS));
        let salt = shared.lock().unwrap().salt.clone();
        let phrase = "the quick brown fox jumps";
        let own = key_from_passphrase(phrase, &salt).unwrap();

        // No backup stored yet: the passphrase is being chosen.
        assert_eq!(key_for_passphrase(&svc, phrase, None).await.unwrap(), (own, "argon2id-v2"));
        // Too short is said before anything is fetched.
        assert!(key_for_passphrase(&svc, "too short", None).await.unwrap_err().contains("at least 4 words"));

        // A backup locked with that passphrase, and a new device with no key, or a key of its own making.
        let locked = encrypt_bytes(&own, b"the memories").unwrap();
        svc.store(&locked, "argon2id-v2").await.unwrap();
        assert_eq!(key_for_passphrase(&svc, phrase, None).await.unwrap(), (own, "argon2id-v2"));
        assert_eq!(key_for_passphrase(&svc, phrase, Some([9u8; 32])).await.unwrap(), (own, "argon2id-v2"));
        // Typed a little differently: nothing fits, and it says so.
        assert_eq!(key_for_passphrase(&svc, "the quick brown fox jumped", Some([9u8; 32])).await.unwrap_err(), WRONG_PASSPHRASE);

        // On a device whose own key opens the newest backup, a new sentence is a change of passphrase.
        let (changed, kind) = key_for_passphrase(&svc, "a wholly different sentence now", Some(own)).await.unwrap();
        assert_eq!(kind, "argon2id-v2");
        assert!(changed != own && !opens(&changed, &locked));

        // A backup first made the old way, with the one fixed salt, and moved here: the old key is the one that fits.
        let old = passphrase_key_v1(phrase).unwrap();
        svc.store(&encrypt_bytes(&old, b"the memories").unwrap(), "raw").await.unwrap();
        assert_eq!(key_for_passphrase(&svc, phrase, None).await.unwrap(), (old, "argon2id-v1"));
        // A pass that is no longer good: the device is told to sign in again, in the service's words.
        assert_eq!(key_for_passphrase(&Service::at(&base, Some("an-old-pass")), phrase, None).await.unwrap_err(), SIGN_IN_AGAIN);
    }

    /// The whole way against the service's own code, run on this machine by
    /// `services/zynk-backup/scripts/local_service.mjs`: the address proved by the emailed
    /// code, nothing stored before paying, the payment, a backup of more than two parts up
    /// and back, the passphrase on a new device, the subscription ending, and signing out.
    /// Run with ZYNK_BACKUP_TRIAL=http://127.0.0.1:8791 ZYNK_BACKUP_TRIAL_AID=http://127.0.0.1:8792.
    #[tokio::test]
    #[ignore]
    async fn against_the_service_itself() {
        let (Ok(base), Ok(aid)) = (std::env::var("ZYNK_BACKUP_TRIAL"), std::env::var("ZYNK_BACKUP_TRIAL_AID")) else {
            panic!("name the service and its stand-in: ZYNK_BACKUP_TRIAL and ZYNK_BACKUP_TRIAL_AID");
        };
        let http = reqwest::Client::new();
        let email = format!("trial-{}@example.com", std::process::id());

        // The address is proved by the code in the email.
        let nobody = Service::at(&base, None);
        nobody.send_code(&email).await.expect("a code is asked for");
        let code = http.get(format!("{aid}/last-code")).send().await.unwrap().json::<Value>().await.unwrap()["code"].as_str().expect("the emailed code").to_string();
        let wrong = nobody.sign_in(&email, "0000 0000").await.unwrap_err();
        assert_eq!((wrong.status, wrong.code.as_str()), (400, "bad_code"));
        println!("a wrong code is answered: {wrong}");
        let (pass, account) = nobody.sign_in(&email, &format!("{} {}", &code[..4], &code[4..])).await.expect("the right code gives a pass");
        assert_eq!(account["status"], "none");
        let svc = Service::at(&base, Some(&pass));

        // Nothing is stored before paying.
        let unpaid = svc.store(b"nothing yet", "raw").await.unwrap_err();
        assert_eq!((unpaid.status, unpaid.code.as_str()), (402, "subscription_inactive"));
        println!("a backup before paying is answered: {unpaid}");
        assert!(svc.pay_url("monthly").await.expect("the payment page").starts_with("https://"));
        assert_eq!(http.post(format!("{aid}/paid")).send().await.unwrap().status(), 200, "the payment is reported to the service");
        let account = svc.account().await.unwrap();
        assert_eq!((&account["status"], &account["can_upload"], &account["can_download"]), (&json!("active"), &json!(true), &json!(true)));
        let part = account["part_bytes"].as_u64().expect("the size of a part") as usize;
        assert!(svc.manage_url().await.expect("the page to change the card or cancel").starts_with("https://"));
        let twice = svc.pay_url("yearly").await.unwrap_err();
        assert_eq!(twice.code, "already_subscribed");
        println!("paying twice is answered: {twice}");
        let none = svc.fetch("latest").await.err().expect("nothing is stored yet");
        assert_eq!(none.code, "no_backup_yet");
        println!("a restore with nothing stored is answered: {none}");

        // A passphrase is chosen, and a backup of more than two parts goes up and comes back.
        let phrase = "four words at least here";
        let (key, kind) = key_for_passphrase(&svc, phrase, None).await.unwrap();
        assert_eq!(kind, "argon2id-v2");
        let memories: Vec<u8> = (0..part * 2 + 123_457).map(|i| (i * 31 % 251) as u8).collect();
        let locked = crate::commands::backup::encrypt_bytes(&key, &memories).unwrap();
        let stored = svc.store(&locked, kind).await.expect("the backup is stored");
        assert_eq!(stored["size"].as_u64(), Some(locked.len() as u64));
        let back = svc.fetch("latest").await.unwrap();
        assert!(back.locked == locked, "the backup comes back byte for byte");
        assert_eq!(back.kdf, "argon2id-v2");
        let at = latest_at(&svc.account().await.unwrap()).expect("the account says when the newest backup was stored");
        assert!((chrono::Utc::now() - at).num_seconds().abs() < 300, "stored just now, not {at}");
        println!("{} bytes in parts of {part} went up and came back the same", locked.len());

        // A new device: the passphrase typed again gives the key that opens it; typed wrong, nothing changes.
        assert_eq!(key_for_passphrase(&svc, phrase, None).await.unwrap(), (key, "argon2id-v2"));
        assert_eq!(key_for_passphrase(&svc, "four words at least there", Some([1u8; 32])).await.unwrap_err(), WRONG_PASSPHRASE);

        // The subscription ends: no new backup, and the stored one can still be brought back.
        assert_eq!(http.post(format!("{aid}/ended")).send().await.unwrap().status(), 200, "the end is reported to the service");
        let ended = svc.store(&locked, kind).await.unwrap_err();
        assert_eq!(ended.status, 402);
        println!("a backup after the subscription ends is answered ({}): {ended}", ended.code);
        assert!(svc.fetch("latest").await.unwrap().locked == locked, "the last backup can still be restored");

        // Signing out gives the pass up.
        svc.sign_out().await.unwrap();
        let after = svc.account().await.unwrap_err();
        assert!(after.signed_out());
        println!("after signing out the service answers: {after}");
    }
}
