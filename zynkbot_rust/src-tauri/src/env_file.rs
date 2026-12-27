//! The settings file (`.env` in the app data folder): one `KEY=value` per line.
//!
//! Written by `apply_env_key`, `remove_env_key` and `set_preferred_backend`; read
//! at startup by `load`, and by the Android side (`EnvFile.kt`, which tolerates a
//! quoted value). Before 2026-10-06 the file was read with the `dotenv` crate,
//! which treats a backslash as an escape and stops at the first line it cannot
//! parse. On Windows the local-model path (`C:\Users\...`) is the first line, so
//! the whole file was ignored at every start and the laptop showed no cloud
//! models although every key had arrived (KI-083). Now: a value that needs it is
//! written in quotes, and the loader reads line by line, skipping only the line
//! that is broken.

use std::path::Path;

/// The settings files read at a start, in the order they are read. A released build
/// reads its own file in the data folder and no other. Until 2026-12-23 a start that
/// found no file of its own went on to look in the folder it was started from and in
/// five folders above it, a leftover of development: from a Linux menu that folder is
/// the person's home folder, so a `.env` lying there or in a project folder had its keys
/// loaded, cloud models showed as available and one was chosen. A development build
/// (`debug`) keeps looking, which is what `tauri dev` in the source tree relies on.
pub fn startup_files(data_dir: &Path, started_in: &Path, debug: bool) -> Vec<std::path::PathBuf> {
    let own = data_dir.join(".env");
    if own.exists() {
        return vec![own];
    }
    if !debug {
        return Vec::new();
    }
    let mut found = Vec::new();
    for rel in ["../../.env", "../../../.env", ".env", "../../../../../../.env"] {
        let p = started_in.join(rel);
        if p.exists() {
            found.push(p);
            break;
        }
    }
    let mut dir = started_in.to_path_buf();
    for _ in 0..5 {
        let p = dir.join(".env");
        if p.exists() {
            found.push(p);
            break;
        }
        if !dir.pop() {
            break;
        }
    }
    found
}

/// `KEY=value`, quoting the value when a plain write would not read back as is.
pub fn format_line(key: &str, value: &str) -> String {
    format!("{}={}", key, quote_value(value))
}

fn needs_quotes(value: &str) -> bool {
    value.is_empty()
        || value != value.trim()
        || value.chars().any(|c| matches!(c, '\\' | '"' | '\'' | '$' | '#' | ' ' | '\t'))
}

/// Single quotes when the value has none (nothing inside them is interpreted);
/// double quotes with `\`, `"` and `$` escaped otherwise.
pub fn quote_value(value: &str) -> String {
    if !needs_quotes(value) {
        return value.to_string();
    }
    if !value.contains('\'') {
        return format!("'{}'", value);
    }
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' | '"' | '$' => { out.push('\\'); out.push(c); }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One line → `(key, value)`. Blank lines, comments and lines without `=` give
/// `None`. Single quotes are literal; double quotes honour `\\`, `\"`, `\$`;
/// an unquoted value is taken as is, backslashes included.
pub fn parse_line(line: &str) -> Option<(String, String)> {
    let line = line.trim_end_matches('\r');
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let trimmed = trimmed.strip_prefix("export ").map(str::trim).unwrap_or(trimmed);
    let (key, raw) = trimmed.split_once('=')?;
    let key = key.trim();
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let raw = raw.trim();
    let value = if let Some(inner) = raw.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')) {
        inner.to_string()
    } else if let Some(inner) = raw.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some(n @ ('\\' | '"' | '$' | '\'')) => out.push(n),
                    Some('n') => out.push('\n'),
                    Some(n) => { out.push('\\'); out.push(n); }
                    None => out.push('\\'),
                }
            } else {
                out.push(c);
            }
        }
        out
    } else {
        raw.to_string()
    };
    Some((key.to_string(), value))
}

/// Load every readable line into the process environment (never overriding a
/// variable that is already set, as `dotenv` did not). Returns how many were set
/// and the 1-based numbers of the lines that could not be read.
pub fn load(path: &Path) -> std::io::Result<(usize, Vec<usize>)> {
    let content = std::fs::read_to_string(path)?;
    let mut loaded = 0;
    let mut skipped = Vec::new();
    for (i, line) in content.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        match parse_line(line) {
            Some((k, v)) => {
                if std::env::var_os(&k).is_none() {
                    std::env::set_var(&k, &v);
                }
                loaded += 1;
            }
            None => skipped.push(i + 1),
        }
    }
    Ok((loaded, skipped))
}

/// Read the file's lines for a rewrite. A missing file is empty; any other failure is an
/// error, never an empty file (2026-10-28: a read that failed was treated as "nothing
/// there", and the rewrite that followed left the desktop's .env with one line of
/// fourteen; KI-100).
fn read_lines(path: &Path) -> Result<Vec<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(c) => Ok(c.lines().map(|s| s.to_string()).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("Could not read .env file at {:?}: {}", path, e)),
    }
}

/// ".env" + ".bak" = ".env.bak" (with_extension would make ".env.env.bak" of a dotfile).
fn sibling(path: &Path, suffix: &str) -> std::path::PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| ".env".to_string());
    path.with_file_name(format!("{}{}", name, suffix))
}

/// Readable and writable by this user only (KI-176, 2026-12-10). The keys file, its spare
/// copy and the backup key were written with the account's default mode, which on most
/// Linux desktops lets every other account on the computer read them. Unix only: Windows
/// keeps the folder under the user's own profile, Android in the app's private storage.
pub fn make_private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            let mode = if meta.is_dir() { 0o700 } else { 0o600 };
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
        }
    }
    #[cfg(not(unix))]
    { let _ = path; }
}

/// A new file that is private from its first byte, then the content.
pub fn write_private(path: &Path, content: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); }
    let mut f = o.open(path)?;
    make_private(path); // an older file keeps its mode through open(): close it too
    f.write_all(content)?;
    f.sync_all()
}

/// The app's data folder and the key files in it, closed to other accounts. Run at start,
/// so files written before 2026-12-10 are closed as well.
pub fn close_data_folder(dir: &Path) {
    make_private(dir);
    for name in [".env", ".env.bak", ".env.tmp", "backup.key", "backup.key.previous"] {
        make_private(&dir.join(name));
    }
}

/// Write the whole file at once: the new content goes to a sibling temp file and is
/// renamed over the old one, so a kill mid-write leaves the old file, not a cut one. The
/// previous content, when there was any, is kept beside it as `.env.bak`.
fn write_atomic(path: &Path, lines: &[String]) -> Result<(), String> {
    if let Ok(old) = std::fs::read_to_string(path) {
        if !old.trim().is_empty() {
            let bak = sibling(path, ".bak");
            if let Err(e) = write_private(&bak, old.as_bytes()) {
                eprintln!("[Dotenv] could not keep a backup at {:?}: {}", bak, e);
            }
        }
    }
    let tmp = sibling(path, ".tmp");
    let mut content = lines.join("\n");
    content.push('\n');
    write_private(&tmp, content.as_bytes()).map_err(|e| format!("Failed to write .env file at {:?}: {}", tmp, e))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Failed to replace .env file at {:?}: {}", path, e))
}

/// One change to the file at a time in this process. Two keys arriving at once (two
/// paired devices each sending one) both read the file, both wrote the one temp file and
/// both renamed it: the second rename found nothing ("No such file or directory") and
/// that sync round failed; had the timing been a little different, the first key would
/// have been written over by a copy of the file that never held it (2026-12-10).
static ONE_WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Replace or append `KEY=value` in the file (other lines untouched).
pub fn upsert(path: &Path, key: &str, value: &str) -> Result<(), String> {
    let _one = ONE_WRITER.lock().unwrap_or_else(|e| e.into_inner());
    let mut lines = read_lines(path)?;
    let before = lines.len();
    let prefix = format!("{}=", key);
    let line = format_line(key, value);
    match lines.iter_mut().find(|l| l.starts_with(&prefix)) {
        Some(existing) => *existing = line,
        None => lines.push(line),
    }
    if lines.len() < before {
        return Err(format!("Refusing to rewrite {:?}: {} lines would become {}", path, before, lines.len()));
    }
    write_atomic(path, &lines)
}

/// Drop every `KEY=` line from the file.
pub fn remove(path: &Path, key: &str) -> Result<(), String> {
    let _one = ONE_WRITER.lock().unwrap_or_else(|e| e.into_inner());
    let lines = read_lines(path)?;
    let prefix = format!("{}=", key);
    let removed = lines.iter().filter(|l| l.starts_with(&prefix)).count();
    let kept: Vec<String> = lines.iter().filter(|l| !l.starts_with(&prefix)).cloned().collect();
    if kept.len() + removed != lines.len() {
        return Err(format!("Refusing to rewrite {:?}: unexpected line count", path));
    }
    write_atomic(path, &kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(v: &str) {
        let line = format_line("K", v);
        let (k, back) = parse_line(&line).expect(&line);
        assert_eq!(k, "K");
        assert_eq!(back, v, "line was {line}");
    }

    #[test]
    fn values_read_back_exactly_as_written() {
        round_trip(r"C:\Users\matts\AppData\Local\zynkbot\models\user\Qwen3-8B-Q4_K_M.gguf");
        round_trip("sk-ant-api03-plainkey");
        round_trip("has a space");
        round_trip("hash#inside");
        round_trip("dollar$inside");
        round_trip("it's");
        round_trip(r#"both ' and " and \ and $"#);
        round_trip("");
        round_trip(" padded ");
    }

    #[test]
    fn plain_values_stay_plain_and_windows_paths_get_quotes() {
        assert_eq!(format_line("A", "sk-plain"), "A=sk-plain");
        assert_eq!(format_line("P", r"C:\x\y"), r"P='C:\x\y'");
    }

    #[test]
    fn an_old_unquoted_windows_path_still_reads() {
        // Files written before this module hold the path bare; it must not be lost.
        let (k, v) = parse_line(r"ZYNK_MODEL_BACKEND=C:\Users\m\model.gguf").unwrap();
        assert_eq!(k, "ZYNK_MODEL_BACKEND");
        assert_eq!(v, r"C:\Users\m\model.gguf");
    }

    #[test]
    fn comments_blanks_and_junk_are_skipped_not_fatal() {
        assert!(parse_line("# comment").is_none());
        assert!(parse_line("   ").is_none());
        assert!(parse_line("no equals sign here").is_none());
        assert!(parse_line("bad key!=x").is_none());
        assert_eq!(parse_line("export X=1"), Some(("X".into(), "1".into())));
        assert_eq!(parse_line("Y=2\r"), Some(("Y".into(), "2".into())));
    }

    #[test]
    fn load_sets_every_good_line_and_reports_the_bad_one() {
        let dir = std::env::temp_dir().join(format!("zynkbot-envfile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(".env");
        std::fs::write(&p, "ZB_T_PATH=C:\\Users\\m\\model.gguf\nthis line is broken\nZB_T_KEY=sk-test\n\n# note\nZB_T_Q='a b'\n").unwrap();
        let (loaded, skipped) = load(&p).unwrap();
        assert_eq!(loaded, 3);
        assert_eq!(skipped, vec![2]);
        assert_eq!(std::env::var("ZB_T_PATH").unwrap(), r"C:\Users\m\model.gguf");
        assert_eq!(std::env::var("ZB_T_KEY").unwrap(), "sk-test");
        assert_eq!(std::env::var("ZB_T_Q").unwrap(), "a b");
        for k in ["ZB_T_PATH", "ZB_T_KEY", "ZB_T_Q"] { std::env::remove_var(k); }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A settings file that is not Zynkbot's own, in the folder the app was started from
    /// or above it, is not read by a released build (2026-12-23).
    #[test]
    fn a_released_build_reads_only_its_own_settings_file() {
        let base = std::env::temp_dir().join(format!("zynkbot-envfile-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let data = base.join("data");
        let started = base.join("home").join("a").join("b");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&started).unwrap();
        std::fs::write(started.join(".env"), "ZB_T_FOREIGN=1\n").unwrap();
        std::fs::write(base.join("home").join(".env"), "ZB_T_FOREIGN=2\n").unwrap();

        assert!(startup_files(&data, &started, false).is_empty(), "a released build with no file of its own reads none");
        let dev = startup_files(&data, &started, true);
        assert!(!dev.is_empty() && dev.iter().all(|p| !p.starts_with(&data)), "a development build keeps looking: {:?}", dev);

        std::fs::write(data.join(".env"), "ZB_T_OWN=1\n").unwrap();
        for debug in [false, true] {
            assert_eq!(startup_files(&data, &started, debug), vec![data.join(".env")], "its own file, and only that one");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn upsert_and_remove_keep_other_lines() {
        let dir = std::env::temp_dir().join(format!("zynkbot-envfile-up-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(".env");
        upsert(&p, "A", "1").unwrap();
        upsert(&p, "B", r"C:\path").unwrap();
        upsert(&p, "A", "2").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "A=2\nB='C:\\path'\n");
        remove(&p, "A").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "B='C:\\path'\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod rewrite_tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_keys_file_its_spare_copy_and_the_folder_are_this_user_s_alone() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let d = tmp_dir("private");
        let p = d.join(".env");
        // A file left by an earlier version, readable by everyone.
        std::fs::write(&p, "A=1\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o664)).unwrap();
        std::fs::write(d.join("backup.key"), "00").unwrap();
        std::fs::set_permissions(&d.join("backup.key"), std::fs::Permissions::from_mode(0o664)).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o775)).unwrap();
        close_data_folder(&d);
        assert_eq!((mode(&d), mode(&p), mode(&d.join("backup.key"))), (0o700, 0o600, 0o600));
        // A rewrite keeps it so, and the spare copy is private too.
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o664)).unwrap();
        upsert(&p, "B", "two").unwrap();
        assert_eq!((mode(&p), mode(&d.join(".env.bak"))), (0o600, 0o600));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "A=1\nB=two\n");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn tmp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("zynk_envfile_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn upsert_keeps_every_other_line_and_leaves_a_backup() {
        let d = tmp_dir("upsert");
        let p = d.join(".env");
        std::fs::write(&p, "A=1\nB=2\nC=3").unwrap();
        upsert(&p, "B", "two").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "A=1\nB=two\nC=3\n");
        upsert(&p, "D", "4").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap().lines().count(), 4);
        assert_eq!(std::fs::read_to_string(d.join(".env.bak")).unwrap(), "A=1\nB=two\nC=3\n");
        assert!(!d.join(".env.tmp").exists());
    }

    #[test]
    fn keys_written_at_the_same_moment_all_arrive() {
        let d = tmp_dir("together");
        let path = d.join(".env");
        let threads: Vec<_> = (0..24).map(|i| {
            let path = path.clone();
            std::thread::spawn(move || upsert(&path, &format!("KEY_{i}"), &format!("value-{i}")))
        }).collect();
        for t in threads { t.join().unwrap().expect("every write succeeds"); }
        let text = std::fs::read_to_string(&path).unwrap();
        for i in 0..24 { assert!(text.contains(&format!("KEY_{i}=value-{i}")), "KEY_{i} is missing"); }
        assert_eq!(text.lines().count(), 24);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_unreadable_file_is_an_error_not_an_empty_one() {
        let d = tmp_dir("unreadable");
        let p = d.join(".env");
        // Not UTF-8: read_to_string fails. The old code took that as an empty file and
        // wrote one line over it.
        std::fs::write(&p, [b'A', b'=', 0xff, b'\n', b'B', b'=', b'2']).unwrap();
        let before = std::fs::read(&p).unwrap();
        assert!(upsert(&p, "C", "3").unwrap_err().contains("Could not read"));
        assert_eq!(std::fs::read(&p).unwrap(), before);
    }

    #[test]
    fn remove_drops_only_that_key_and_a_missing_file_is_empty() {
        let d = tmp_dir("remove");
        let p = d.join(".env");
        std::fs::write(&p, "A=1\nB=2\nB=old\nC=3\n").unwrap();
        remove(&p, "B").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "A=1\nC=3\n");
        let fresh = d.join("new.env");
        upsert(&fresh, "K", "v").unwrap();
        assert_eq!(std::fs::read_to_string(&fresh).unwrap(), "K=v\n");
    }
}
