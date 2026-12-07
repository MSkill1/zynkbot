//! Saving a reply as a document (Matt, 2026-12-06: he had Zynkbot organize search results
//! into a list and could not keep the list).
//!
//! Three ways in, one file out:
//! - the Save button under a reply (`commands::kits::save_reply_document`);
//! - "save that as a document called Outreach plan", typed or spoken: the app saves the
//!   reply before it and answers itself, no model call (`command`);
//! - "make a list of those sites and save it as a document called Outreach plan", or "make
//!   a document called Outreach plan with a list of those sites": the model is asked for the
//!   list only, and the app saves its reply (`request`).
//!
//! The file is Markdown, in the Zynkbot folder: in Documents on a computer, the location the
//! Files app shows as "Zynkbot" on a phone (the same place the food log's file goes). Nothing
//! is sent anywhere. The model is never asked to save anything: it writes, the app keeps.

use once_cell::sync::Lazy;
use regex::Regex;
use std::path::PathBuf;

/// Where saved documents go.
pub fn dir() -> PathBuf {
    #[cfg(target_os = "android")]
    { let data = crate::db::get_app_data_dir(); data.parent().map(|p| p.join("ZynkbotShare")).unwrap_or(data) }
    #[cfg(not(target_os = "android"))]
    { dirs::document_dir().unwrap_or_else(crate::db::get_app_data_dir).join("Zynkbot") }
}

const WHAT: &str = r"(?:that|this|it|the (?:last |previous )?(?:reply|answer|response|list|plan|summary|result)|your (?:last |previous )?(?:reply|answer|response))";
const KIND: &str = r"(?:document|doc|file)";
/// Where a reply can be asked to go: "save it to a folder", "to my documents", "as a file"
/// (KI-128, Matt, 2026-12-07: "create a list from our conversation and save it to a folder"
/// was answered "I don't have that capability").
const PLACE: &str = r"(?:document|doc|file|folder|documents(?: folder)?|zynkbot folder|notes)";
const NAMED: &str = r"(?:called|named|titled|and call it|call it)";

/// The whole message is the request to keep the reply before it: Some(title, if one was given).
pub fn command(message: &str) -> Option<Option<String>> {
    static RE: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r#"(?i)^\s*(?:hey,? zynk[,.]?\s+)?(?:please\s+)?(?:can you\s+|could you\s+|would you\s+)?(?:save|keep|put|store|write)\s+{WHAT}\s+(?:as|to|in|into)\s+(?:a\s+|the\s+|my\s+)?(?:new\s+)?{PLACE}(?:,?\s+{NAMED}\s+(.+?))?\s*(?:,?\s*please)?[.!?]*\s*$"#)).unwrap());
    RE.captures(message.trim()).map(|c| c.get(1).map(|m| clean_title(m.as_str())).filter(|t| !t.is_empty()))
}

/// A request that also asks for the answer to be kept.
#[derive(Debug, PartialEq)]
pub struct Request {
    /// What the model is asked, with the part about saving taken out.
    pub ask: String,
    pub title: Option<String>,
}

/// "…and save it as a document called X" at the end, or "make a document called X with …" at
/// the start. None for a message with neither, and for a bare save command (see `command`).
pub fn request(message: &str) -> Option<Request> {
    static TAIL: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r#"(?is)^(.{{12,}}?)[,.;]?\s+(?:and\s+then\s+|and\s+|then\s+)?(?:please\s+)?(?:save|keep|put|store)\s+(?:that|this|it|them|the (?:list|plan|summary|result|answer|reply))\s+(?:as|to|in|into)\s+(?:a\s+|the\s+|my\s+)?(?:new\s+)?{PLACE}(?:,?\s+{NAMED}\s+(.+?))?\s*[.!?]*\s*$"#)).unwrap());
    static HEAD: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r#"(?is)^\s*(?:please\s+)?(?:can you\s+|could you\s+)?(?:make|create|write|generate|produce)\s+(?:me\s+)?a\s+(?:new\s+)?{KIND}(?:\s+{NAMED}\s+(.+?))?\s*(?:,|:|\s)\s*(with|containing|that contains|that has|that lists|listing|of|about|from|for)\s+(.{{8,}}?)\s*$"#)).unwrap());
    let m = message.trim();
    if command(m).is_some() { return None; }
    if let Some(c) = TAIL.captures(m) {
        let title = c.get(2).map(|t| clean_title(t.as_str())).filter(|t| !t.is_empty());
        return Some(Request { ask: c[1].trim().to_string(), title });
    }
    if let Some(c) = HEAD.captures(m) {
        let title = c.get(1).map(|t| clean_title(t.as_str())).filter(|t| !t.is_empty());
        let rest = c[3].trim();
        let ask = match c[2].to_lowercase().as_str() {
            "about" => format!("Write about {}", rest),
            "from" => format!("Write this up from {}", rest),
            "for" => format!("Write this for {}", rest),
            _ => format!("Write {}", rest),
        };
        return Some(Request { ask, title });
    }
    None
}

fn clean_title(raw: &str) -> String {
    let t = raw.trim().trim_matches(|c: char| c == '"' || c == '\'' || c == '“' || c == '”' || c == '.' || c == '!' || c == '?' || c == ',');
    let t = t.strip_suffix(".md").unwrap_or(t);
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A title from the text itself: its first heading, else the first words of its first line.
pub fn title_from(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let plain: String = line.trim_start_matches('#').replace("**", "").replace('`', "").replace('*', "");
    let words: Vec<&str> = plain.split_whitespace().take(7).collect();
    let t = words.join(" ");
    let t = t.trim_end_matches(|c: char| c == ':' || c == '.' || c == ',' || c == ';').to_string();
    if t.chars().filter(|c| c.is_alphanumeric()).count() < 3 { "Zynkbot document".to_string() } else { t }
}

/// A file name a phone and a Windows computer both accept: letters, digits, spaces, hyphens.
pub fn file_stem(title: &str) -> String {
    let kept: String = title.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { ' ' }).collect();
    let s = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let s: String = s.chars().take(60).collect();
    let s = s.trim().to_string();
    if s.is_empty() { "Zynkbot document".to_string() } else { s }
}

#[derive(Debug, serde::Serialize)]
pub struct Saved { pub name: String, pub path: String, pub on_phone: bool }

/// Write `text` as "<title>.md" in `folder`. An existing file is never overwritten: the new
/// one is "<title> 2.md", then 3, and so on.
pub fn save_in(folder: &std::path::Path, title: Option<&str>, text: &str) -> Result<Saved, String> {
    let cleaned = without_saved_notes(text);
    let body = cleaned.trim();
    if body.is_empty() { return Err("There is nothing to save.".into()); }
    let stem = file_stem(&title.map(str::to_string).unwrap_or_else(|| title_from(body)));
    std::fs::create_dir_all(folder).map_err(|e| format!("Could not make the folder: {}", e))?;
    let mut name = format!("{}.md", stem);
    let mut n = 2;
    while folder.join(&name).exists() { name = format!("{} {}.md", stem, n); n += 1; if n > 500 { return Err("Too many documents with that name.".into()); } }
    let path = folder.join(&name);
    std::fs::write(&path, format!("{}\n", body)).map_err(|e| format!("Could not write the file: {}", e))?;
    println!("[Documents] a reply saved as a document ({} characters)", body.chars().count());
    Ok(Saved { name, path: path.to_string_lossy().to_string(), on_phone: cfg!(target_os = "android") })
}

pub fn save(title: Option<&str>, text: &str) -> Result<Saved, String> { save_in(&dir(), title, text) }

/// The app's sentence after a save, for the screen.
pub fn saved_note(s: &Saved) -> String {
    if s.on_phone { format!("Saved as a document: {}. It is in the Zynkbot folder, which the Files app shows as \"Zynkbot\".", s.name) }
    else { format!("Saved as a document: {}", s.path) }
}

/// True for the app's own line after a save, which is never itself the reply to keep.
pub fn is_saved_note(text: &str) -> bool { let t = text.trim(); t.starts_with("Saved as a document: ") || t.starts_with("Not saved") }

/// A reply without the app's own "Saved as a document: …" lines at its end: a reply that
/// was kept once is kept again as the writing alone (seen in the test copy, 2026-12-06).
pub fn without_saved_notes(text: &str) -> String {
    let mut lines: Vec<&str> = text.trim_end().lines().collect();
    while let Some(last) = lines.last() {
        if last.trim().is_empty() || is_saved_note(last) { lines.pop(); } else { break; }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_save_command_is_read_with_and_without_a_name() {
        assert_eq!(command("Save that as a document"), Some(None));
        assert_eq!(command("save this to a file."), Some(None));
        assert_eq!(command("Please save your last reply as a document called Outreach plan."), Some(Some("Outreach plan".into())));
        assert_eq!(command("Can you save that as a document named \"Beta sites\"?"), Some(Some("Beta sites".into())));
        assert_eq!(command("save the list as a doc, call it Launch boards"), Some(Some("Launch boards".into())));
        assert_eq!(command("Hey Zynk, save that as a document called shopping ideas"), Some(Some("shopping ideas".into())));
        // KI-128: a folder, a file, "my documents" are the same place.
        assert_eq!(command("save that to a folder"), Some(None));
        assert_eq!(command("Put the list in my documents, please."), Some(None));
    }

    #[test]
    fn ordinary_messages_are_not_save_commands() {
        for m in ["Save that for later", "Remember that as my address", "How do I save a file in Rust?", "I saved the document yesterday",
                  "save money on documents", "What is in the document called Outreach plan?", "Make a list of those sites and save it as a document"] {
            assert_eq!(command(m), None, "{}", m);
        }
    }

    #[test]
    fn a_request_that_ends_with_save_it_is_split() {
        assert_eq!(request("Create a list from our conversation and save it to a folder"),
            Some(Request { ask: "Create a list from our conversation".into(), title: None }), "KI-128, Matt's words");
        assert_eq!(request("Organize those search results into a list and save it as a document called Outreach plan."),
            Some(Request { ask: "Organize those search results into a list".into(), title: Some("Outreach plan".into()) }));
        assert_eq!(request("Make a list of the sites we talked about, then save that as a file"),
            Some(Request { ask: "Make a list of the sites we talked about".into(), title: None }));
        assert_eq!(request("Summarize this thread. Save it as a document named Thread summary"),
            Some(Request { ask: "Summarize this thread".into(), title: Some("Thread summary".into()) }));
    }

    #[test]
    fn a_request_that_starts_with_make_a_document_is_split() {
        assert_eq!(request("Make a document called Outreach plan with a list of the sites we talked about"),
            Some(Request { ask: "Write a list of the sites we talked about".into(), title: Some("Outreach plan".into()) }));
        assert_eq!(request("Generate a document that contains a list of the beta sites and their prices"),
            Some(Request { ask: "Write a list of the beta sites and their prices".into(), title: None }));
        assert_eq!(request("Create a document about how ZynkSync pairs two devices"),
            Some(Request { ask: "Write about how ZynkSync pairs two devices".into(), title: None }));
    }

    #[test]
    fn ordinary_messages_are_not_requests() {
        for m in ["What is a document database?", "Save that as a document", "I need to write a document for work tomorrow",
                  "How do I make a document in Word?", "We're out of milk", "Add eggs and save the list for Friday"] {
            assert_eq!(request(m), None, "{}", m);
        }
    }

    #[test]
    fn titles_and_file_names() {
        assert_eq!(title_from("## Getting the word out\n\n1. Discord"), "Getting the word out");
        assert_eq!(title_from("Here is the list you asked for, organized by cost and effort:"), "Here is the list you asked for");
        assert_eq!(title_from("**Plan**"), "Plan");
        assert_eq!(title_from("- "), "Zynkbot document");
        assert_eq!(file_stem("Beta sites: free / paid?"), "Beta sites free paid");
        assert_eq!(file_stem("///"), "Zynkbot document");
    }

    #[test]
    fn saving_never_overwrites() {
        let folder = std::env::temp_dir().join(format!("zynk-doc-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let a = save_in(&folder, Some("Outreach plan"), "# Plan\n\n1. Discord").unwrap();
        let b = save_in(&folder, Some("Outreach plan"), "second").unwrap();
        let c = save_in(&folder, None, "## Launch boards\n- DevHunt").unwrap();
        assert_eq!((a.name.as_str(), b.name.as_str(), c.name.as_str()), ("Outreach plan.md", "Outreach plan 2.md", "Launch boards.md"));
        assert_eq!(std::fs::read_to_string(folder.join("Outreach plan.md")).unwrap(), "# Plan\n\n1. Discord\n");
        assert!(save_in(&folder, None, "   ").is_err());
        // A reply kept before is kept again without the app's own line about the first time.
        let d = save_in(&folder, Some("Again"), "1. One\n2. Two\n\nSaved as a document: /home/u/Documents/Zynkbot/launch sites.md\n").unwrap();
        assert_eq!(std::fs::read_to_string(folder.join(&d.name)).unwrap(), "1. One\n2. Two\n");
        assert!(save_in(&folder, None, "Saved as a document: x.md").is_err());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
