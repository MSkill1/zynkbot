//! Once-a-day version check (Matt, 2026-11-26). The page calls this at most once a
//! day when the switch is on and the containment mode is not HIPAA. It fetches one
//! small static file from containai.ai that names the newest release. The request
//! carries the running version and the platform (in the query and the user agent) and
//! nothing else: no identifier, no account, nothing from the user's data. The server's
//! ordinary access log then shows how many copies of each version are in use, which is
//! the only thing learned. Disclosed in docs/FEATURES.md and on containai.ai/zynkbot/privacy/.
//!
//! A beta is told about a newer beta (Matt, 2026-12-06: "make the change to compare the
//! beta numbers"). The file names the newest release in `version` and the newest beta in
//! `beta` with its page in `beta_url`; a copy that is itself a pre-release takes whichever
//! is newer, a copy of a full release only ever the release. Before this, beta 2 could
//! not learn of beta 3: the file named 0.9.6, and one beta never outranked another.

use std::time::Duration;

const LATEST_URL: &str = "https://containai.ai/zynkbot/latest.json";
const RELEASES_PAGE: &str = "https://containai.ai/zynkbot/";

#[derive(serde::Serialize)]
pub struct UpdateCheck {
    /// The version this build runs.
    pub current: String,
    /// The newest release named by the site, if the file could be read.
    pub latest: Option<String>,
    /// True when `latest` is newer than `current`.
    pub newer: bool,
    /// Where to get it.
    pub url: String,
}

/// A version split for comparing: the dotted numbers, and for a pre-release the word
/// and number after the dash ("0.9.7-beta3" gives [0, 9, 7] and ("beta", 3)).
fn parts(v: &str) -> (Vec<u64>, Option<(String, u64)>) {
    let v = v.trim().trim_start_matches('v');
    let (nums, pre) = match v.find('-') {
        Some(i) => (&v[..i], Some(&v[i + 1..])),
        None => (v, None),
    };
    let pre = pre.map(|p| {
        let word: String = p.chars().take_while(|c| !c.is_ascii_digit()).collect::<String>().trim_end_matches('.').to_lowercase();
        let n: String = p.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
        (word, n.parse::<u64>().unwrap_or(0))
    });
    (nums.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect(), pre)
}

/// Numeric compare of dotted versions. A release outranks its own pre-release ("0.9.7"
/// is newer than "0.9.7-beta2"), and of two pre-releases of one version the later one
/// is newer ("0.9.7-beta3" over "0.9.7-beta2", "beta10" over "beta9", "rc1" over any beta).
fn is_newer(latest: &str, current: &str) -> bool {
    let (l, l_pre) = parts(latest);
    let (c, c_pre) = parts(current);
    let n = l.len().max(c.len());
    for i in 0..n {
        let a = l.get(i).copied().unwrap_or(0);
        let b = c.get(i).copied().unwrap_or(0);
        if a != b {
            return a > b;
        }
    }
    match (l_pre, c_pre) {
        (None, Some(_)) => true,
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// What the site's file offers this copy: the newest release, and for a copy that is
/// itself a pre-release also the newest beta, whichever of the two is newer. A copy of a
/// full release is never offered a beta. Each comes with its own page.
fn offered(body: &serde_json::Value, current: &str) -> (Option<String>, String) {
    let text = |k: &str| body.get(k).and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let release = text("version");
    let page = text("url").unwrap_or_else(|| RELEASES_PAGE.to_string());
    if current.contains('-') {
        if let Some(beta) = text("beta") {
            let over_release = release.as_deref().map(|r| is_newer(&beta, r)).unwrap_or(true);
            if over_release {
                return (Some(beta), text("beta_url").unwrap_or(page));
            }
        }
    }
    (release, page)
}

/// The last answer, kept in `<app data dir>/update_check.json` so the page can ask on
/// every start and the site is still read at most once a day. A result for another
/// version (the app was updated since) does not count.
#[derive(serde::Serialize, serde::Deserialize)]
struct Cached {
    checked_at: u64,
    current: String,
    latest: Option<String>,
    url: String,
}

const DAY_SECS: u64 = 24 * 60 * 60;

fn cache_path() -> std::path::PathBuf {
    crate::db::get_app_data_dir().join("update_check.json")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn read_cache(current: &str) -> Option<Cached> {
    let text = std::fs::read_to_string(cache_path()).ok()?;
    let c: Cached = serde_json::from_str(&text).ok()?;
    if c.current != current || now_secs().saturating_sub(c.checked_at) >= DAY_SECS {
        return None;
    }
    Some(c)
}

fn write_cache(c: &Cached) {
    if let Ok(text) = serde_json::to_string(c) {
        let _ = std::fs::write(cache_path(), text);
    }
}

#[tauri::command]
pub async fn check_for_update(app: tauri::AppHandle) -> Result<UpdateCheck, String> {
    let current = app.package_info().version.to_string();
    let platform = std::env::consts::OS;
    if let Some(c) = read_cache(&current) {
        let newer = c.latest.as_deref().map(|l| is_newer(l, &current)).unwrap_or(false);
        return Ok(UpdateCheck { current, latest: c.latest, newer, url: c.url });
    }
    let url = format!("{LATEST_URL}?v={current}&p={platform}");
    let client = reqwest::Client::builder()
        .user_agent(format!("Zynkbot/{current} ({platform})"))
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let body: serde_json::Value = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("version check: {e}"))?
        .error_for_status()
        .map_err(|e| format!("version check: {e}"))?
        .json()
        .await
        .map_err(|e| format!("version check: {e}"))?;
    let (latest, page) = offered(&body, &current);
    let newer = latest.as_deref().map(|l| is_newer(l, &current)).unwrap_or(false);
    log::info!("Version check: running {current} on {platform}, newest {}{}", latest.as_deref().unwrap_or("?"), if newer { " (newer)" } else { "" });
    write_cache(&Cached { checked_at: now_secs(), current: current.clone(), latest: latest.clone(), url: page.clone() });
    Ok(UpdateCheck { current, latest, newer, url: page })
}

#[cfg(test)]
mod tests {
    use super::{is_newer, offered};

    #[test]
    fn one_beta_outranks_another() {
        assert!(is_newer("0.9.7-beta3", "0.9.7-beta2"));
        assert!(!is_newer("0.9.7-beta2", "0.9.7-beta2"));
        assert!(!is_newer("0.9.7-beta2", "0.9.7-beta3"));
        assert!(is_newer("0.9.7-beta10", "0.9.7-beta9"));
        assert!(is_newer("0.9.7-rc1", "0.9.7-beta9"));
        assert!(is_newer("0.9.7-beta.3", "0.9.7-beta2"));
        assert!(!is_newer("0.9.6", "0.9.7-beta2"));
    }

    #[test]
    fn a_beta_is_offered_a_beta_and_a_release_never_is() {
        let file = serde_json::json!({
            "version": "0.9.6", "url": "https://containai.ai/zynkbot/",
            "beta": "0.9.7-beta3", "beta_url": "https://example.org/beta3",
        });
        // A beta copy: the newer beta, with the beta's own page.
        let (latest, page) = offered(&file, "0.9.7-beta2");
        assert_eq!((latest.as_deref(), page.as_str()), (Some("0.9.7-beta3"), "https://example.org/beta3"));
        assert!(is_newer(latest.as_deref().unwrap(), "0.9.7-beta2"));
        // The newest beta itself is offered nothing newer.
        let (latest, _) = offered(&file, "0.9.7-beta3");
        assert!(!is_newer(latest.as_deref().unwrap(), "0.9.7-beta3"));
        // A full release is never offered a beta.
        let (latest, page) = offered(&file, "0.9.6");
        assert_eq!((latest.as_deref(), page.as_str()), (Some("0.9.6"), "https://containai.ai/zynkbot/"));
        // Once the release is out it wins over its own betas, for a beta copy too.
        let out = serde_json::json!({ "version": "0.9.7", "url": "https://containai.ai/zynkbot/", "beta": "0.9.7-beta3", "beta_url": "https://example.org/beta3" });
        let (latest, page) = offered(&out, "0.9.7-beta3");
        assert_eq!((latest.as_deref(), page.as_str()), (Some("0.9.7"), "https://containai.ai/zynkbot/"));
        // The file as it was before the beta line: unchanged behaviour.
        let old = serde_json::json!({ "version": "0.9.6", "url": "https://containai.ai/zynkbot/" });
        let (latest, _) = offered(&old, "0.9.7-beta2");
        assert_eq!(latest.as_deref(), Some("0.9.6"));
        // A beta with no page of its own uses the release page.
        let bare = serde_json::json!({ "version": "0.9.6", "beta": "0.9.7-beta3" });
        assert_eq!(offered(&bare, "0.9.7-beta2").1, super::RELEASES_PAGE);
    }

    #[test]
    fn version_order() {
        assert!(is_newer("0.9.7", "0.9.6"));
        assert!(is_newer("1.0.0", "0.9.6"));
        assert!(!is_newer("0.9.6", "0.9.6"));
        assert!(!is_newer("0.9.5", "0.9.6"));
        assert!(is_newer("0.9.7", "0.9.7-beta2"));
        assert!(!is_newer("0.9.7-beta2", "0.9.7"));
        assert!(is_newer("v0.10.0", "0.9.6"));
    }
}
