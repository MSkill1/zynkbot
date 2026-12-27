//! "Report a problem": assemble a plain-text bug report the user can paste
//! into a GitHub issue. Built entirely on the device from the running app's
//! own state; nothing is sent anywhere by this code.

/// The version line shown at the top of About: "0.9.7-beta2 (build e63cda1)".
/// A tester asked which version he had and the app said it nowhere (2026-12-05).
#[tauri::command]
pub fn app_version(app: tauri::AppHandle) -> String {
    version_line(&app.package_info().version.to_string())
}

fn version_line(version: &str) -> String {
    match option_env!("ZYNKBOT_GIT_HASH") {
        Some(git) if git != "unknown" => format!("{version} (build {git})"),
        _ => version.to_string(),
    }
}

/// `description` is the user's own words; `device` is a platform string the
/// page supplies (Android model from the Kotlin bridge, or the browser's
/// platform on desktop); `backend` is the model selection in use; `thread`
/// is the current conversation as text, included only when the user ticked
/// the box; `log_lines` caps the captured log tail.
#[tauri::command]
pub async fn build_problem_report(
    app: tauri::AppHandle,
    description: String,
    device: String,
    backend: String,
    thread: Option<String>,
    log_lines: Option<usize>,
    include_wake: Option<bool>,
) -> Result<String, String> {
    let version = app.package_info().version.to_string();
    let git = option_env!("ZYNKBOT_GIT_HASH").unwrap_or("unknown");
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S UTC");
    let n = log_lines.unwrap_or(300).min(2000);
    let include_conversation = thread.as_ref().map(|t| !t.trim().is_empty()).unwrap_or(false);
    // The on-disk log (KI-082) reaches back days; the ring buffer only holds the
    // last 800 lines and is the fallback when the file could not be opened.
    let (lines, source) = match crate::app_log::recent_from_disk(n) {
        Some(l) if !l.is_empty() => (l, "from the on-disk log"),
        _ => (crate::app_log::recent(n), "from memory; the on-disk log was not readable"),
    };
    let logs: Vec<String> = lines.into_iter().map(|l| report_log_line(l, include_conversation)).collect();

    let mut out = String::new();
    out.push_str("## Zynkbot problem report\n\n");
    out.push_str(&format!("- Version: {version} (build {git})\n"));
    out.push_str(&format!("- Platform: {} {}\n", std::env::consts::OS, std::env::consts::ARCH));
    if !device.trim().is_empty() {
        out.push_str(&format!("- Device: {}\n", device.trim()));
    }
    if !backend.trim().is_empty() {
        out.push_str(&format!("- Model backend: {}\n", backend.trim()));
    }
    out.push_str(&format!("- Reported: {now}\n"));
    out.push_str(&format!("- Full log on the device: {}\n\n", crate::app_log::file_path().display()));
    out.push_str("### What happened\n\n");
    out.push_str(if description.trim().is_empty() { "(not described)" } else { description.trim() });
    out.push_str("\n\n");
    if let Some(t) = thread.filter(|t| !t.trim().is_empty()) {
        out.push_str("### Conversation\n\n```\n");
        out.push_str(&crate::app_log::redact(t.trim()));
        out.push_str("\n```\n\n");
    }
    out.push_str(&format!("### Last {} log lines ({}, {})\n\n```\n", logs.len(), source, if include_conversation { "credentials masked; ids cut short; memory titles and contents omitted" } else { "credentials masked; ids cut short; message text, memory titles and contents omitted" }));
    out.push_str(&logs.join("\n"));
    out.push_str("\n```\n");
    // Hey Zynk's own log (Android; WakeLog.kt, 2026-10-24): every wake heard, kept or
    // ignored and why. Lives beside the Rust log; absent on the desktop. Included only
    // when the user ticks the box, since a chat problem has no use for it, and its
    // transcript lines (what the user said hands-free) are masked unless the conversation
    // box is ticked too.
    let wake_path = crate::app_log::file_path().with_file_name("wake.log");
    if let (true, Some(wake)) = (include_wake.unwrap_or(false), crate::app_log::tail_lines(&wake_path, 200.min(n)).filter(|l| !l.is_empty())) {
        let wake: Vec<String> = wake.into_iter()
            .map(|l| crate::app_log::redact(&l))
            .map(|l| crate::app_log::shorten_ids(&l))
            .map(|l| if include_conversation { l } else { mask_wake_transcript(&l) })
            .collect();
        out.push_str(&format!("\n### Hey Zynk: last {} lines\n\n```\n", wake.len()));
        out.push_str(&wake.join("\n"));
        out.push_str("\n```\n");
    }
    Ok(out)
}

/// One line of the app's log as a report carries it.
fn report_log_line(line: String, include_conversation: bool) -> String {
    let l = crate::app_log::redact(&line);
    // A line of binary read as text (a photo, 2026-10-25) is dropped, not pasted.
    let l = drop_binary_looking(l);
    // Without the conversation box ticked, the log tail must not carry the user's
    // words either. What it says of memories (titles, snippets, linking reasons) is
    // left out of every report: ticking the box shares the conversation, not the
    // memory (Matt, 2026-12-09).
    let l = if include_conversation { crate::app_log::scrub_memory_text(&l) } else { crate::app_log::scrub_user_text(&l) };
    // The ids of the user and the device, and the certificate's fingerprint, are cut to
    // their first characters (Matt, 2026-12-16).
    crate::app_log::shorten_ids(&l)
}

#[cfg(test)]
mod report_line_tests {
    use super::report_log_line;

    #[test]
    fn a_report_line_carries_ids_cut_short_with_the_box_ticked_or_not() {
        let user = "3f2a9c1e-7b4d-4e8a-9c6f-0a1b2c3d4e5f";
        let device = "9d8c7b6a-5f4e-4d3c-8b2a-1f0e9d8c7b6a";
        let fp = (0..32u32).map(|i| format!("{:02X}", (i * 7 + 3) % 256)).collect::<Vec<_>>().join(":");
        for ticked in [true, false] {
            let a = report_log_line(format!("[HTTP Server] ✅ Identity: user_id={user}, device_id={device}"), ticked);
            assert_eq!(a, "[HTTP Server] ✅ Identity: user_id=3f2a9c1e…, device_id=9d8c7b6a…");
            let b = report_log_line(format!("[TLS] Loaded existing certificate (fingerprint: {fp})"), ticked);
            assert_eq!(b, "[TLS] Loaded existing certificate (fingerprint: 03:0A:11:18…)");
            assert!(!a.contains(&user[9..]) && !a.contains(&device[9..]) && !b.contains(&fp[12..]));
        }
    }

    #[test]
    fn a_report_line_still_loses_keys_and_message_text() {
        let key = report_log_line("OPENAI_API_KEY=sk-test-0123456789abcdef".to_string(), true);
        assert!(!key.contains("0123456789abcdef"), "{key}");
        assert_eq!(report_log_line("▶ what is for dinner".to_string(), false), "▶ [message text omitted]");
    }
}

/// Where a report saved as a file goes on a computer: `Zynkbot/reports` in the person's
/// Documents. On a phone no file is kept: the page hands the text to the system's share
/// sheet (MainActivity `shareTextFile`), because the phone's Zynkbot folder is one that
/// linked devices can see.
pub fn reports_dir() -> std::path::PathBuf {
    dirs::document_dir().unwrap_or_else(crate::db::get_app_data_dir).join("Zynkbot").join("reports")
}

/// A name the page may choose, reduced to what is safe as a file name: letters, digits,
/// dot, dash and underscore, no folders, never empty, always ending `.txt`.
pub fn safe_report_name(name: &str) -> String {
    let base: String = name.rsplit(|c| c == '/' || c == '\\').next().unwrap_or("")
        .chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')).collect();
    let base = base.trim_matches('.').to_string();
    let stem = base.strip_suffix(".txt").unwrap_or(&base);
    let stem: String = stem.chars().take(80).collect();
    format!("{}.txt", if stem.is_empty() { "zynkbot-report" } else { &stem })
}

/// Write the report into `dir` and say where it is.
pub fn write_report_in(dir: &std::path::Path, file_name: &str, text: &str) -> Result<std::path::PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {}", dir.display(), e))?;
    let path = dir.join(safe_report_name(file_name));
    std::fs::write(&path, text).map_err(|e| format!("Cannot write {}: {}", path.display(), e))?;
    Ok(path)
}

/// "Save as a file" on the Report a problem page (Matt, 2026-12-09: "I didn't realize how
/// long that report was. Maybe it should generate a text file instead of just a copy").
/// Nothing is sent anywhere: the file is written on this computer and its place returned.
#[tauri::command]
pub async fn save_problem_report(file_name: String, text: String) -> Result<serde_json::Value, String> {
    let path = write_report_in(&reports_dir(), &file_name, &text)?;
    println!("[Report] saved as a file: {} ({} characters)", path.display(), text.chars().count());
    Ok(serde_json::json!({ "path": path.to_string_lossy(), "folder": path.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default() }))
}

#[cfg(test)]
mod report_file_tests {
    use super::{safe_report_name, write_report_in};
    #[test]
    fn a_report_name_cannot_leave_its_folder_and_always_ends_txt() {
        assert_eq!(safe_report_name("zynkbot-report-2026-12-09-1954.txt"), "zynkbot-report-2026-12-09-1954.txt");
        assert_eq!(safe_report_name("../../etc/passwd"), "passwd.txt");
        assert_eq!(safe_report_name("C:\\Users\\x\\evil name!.txt"), "evilname.txt");
        assert_eq!(safe_report_name(""), "zynkbot-report.txt");
        assert_eq!(safe_report_name("..."), "zynkbot-report.txt");
        assert_eq!(safe_report_name(&"a".repeat(300)).len(), 84);
    }
    #[test]
    fn the_file_holds_the_report_as_it_was_shown() {
        let dir = std::env::temp_dir().join(format!("zynkbot-report-{}", uuid::Uuid::new_v4()));
        let text = "## Zynkbot problem report\n\n- Version: test\n";
        let path = write_report_in(&dir, "zynkbot-report-test.txt", text).unwrap();
        assert_eq!(path, dir.join("zynkbot-report-test.txt"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A wake-log line with any quoted transcript replaced: `Screen-off transcript: "..."`,
/// `Answering natively: "..."`, `Delivering transcript to app: "..."` carry the user's
/// spoken words; the scores and reasons around them are what a report needs.
fn mask_wake_transcript(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    if !(lower.contains("transcript") || lower.contains("answering natively")) { return line.to_string(); }
    match (line.find('"'), line.rfind('"')) {
        (Some(a), Some(b)) if b > a => format!("{}\"[spoken text omitted]\"{}", &line[..a], &line[b + 1..]),
        _ => line.to_string(),
    }
}

#[cfg(test)]
mod wake_mask_tests {
    use super::mask_wake_transcript;
    #[test]
    fn transcript_lines_are_masked_and_others_kept() {
        assert_eq!(mask_wake_transcript(r#"10-24 12:00:00.000 I/WakeWordService: Answering natively: "set a timer for two minutes""#),
            r#"10-24 12:00:00.000 I/WakeWordService: Answering natively: "[spoken text omitted]""#);
        let kept = "10-24 12:00:00.000 I/WakeWordService: Detection ignored: verifier says not the owner (0.012 <= 0.50)";
        assert_eq!(mask_wake_transcript(kept), kept);
    }
}

/// Very long lines, or lines full of replacement characters, are not log text.
fn drop_binary_looking(line: String) -> String {
    let n = line.chars().count();
    let bad = line.matches('\u{FFFD}').count();
    if n > 4000 || (n > 40 && bad * 10 > n) {
        format!("[line dropped: {} characters of binary-looking text]", n)
    } else { line }
}
