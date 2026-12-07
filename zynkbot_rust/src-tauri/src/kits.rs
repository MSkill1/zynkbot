//! Kits: packaged, opt-in uses of the memory system (labs/kits/KITS_DESIGN.md, 2026-11-27).
//!
//! A kit is a JSON file shipped with the app (`src-tauri/kits/*.json`): standing
//! instructions that go in front of the prompt while the kit is on, a memory namespace
//! its items live in, a few opening questions whose answers the model is told, and two or
//! three ready-made buttons above the message box. A kit has no code of its own. The one piece of
//! mechanism here is *actions*: a kit may ask the model to end its reply with lines such as
//! `[kit:grocery add | milk | dairy | 1 gallon]`; those lines are taken off the reply and
//! turned into memory rows (one row per item, its state in tags), so "we're out of milk"
//! becomes a list item the same way on every backend, the phone's small model included,
//! without a round through the memory extractor. The memory rows sync, back up and show in
//! the Memory Manager like any other, and "forget this kit" deletes the namespace.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitQuestion {
    pub id: String,
    pub text: String,
    /// A tick list instead of a text box (the Kitchen kit's cupboard, fridge and spice
    /// lists, 2026-12-03); the answer is the ticked entries joined with ", ".
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub options: Vec<String>,
    /// A short heading for a tick list in the Kitchen window ("Cupboard"), 2026-12-04.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitPrompt {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub action: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct KitActions {
    #[serde(default)] pub note: String,
    #[serde(default)] pub examples: Vec<String>,
    /// A whole reply, shown to the model as the shape to copy.
    #[serde(default)] pub worked_example: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Kit {
    pub id: String,
    pub name: String,
    #[serde(default)] pub version: u32,
    #[serde(default)] pub icon: String,
    pub tagline: String,
    /// A one-time purchase on containai.ai (the Kitchen kit, Matt, 2026-12-03): the kit
    /// stays off until a purchase code is entered on the Kits page, or while the kit store
    /// is not live yet (KIT_STORE_LIVE), when it is free for the beta.
    #[serde(default)] pub paid: bool,
    /// What it costs, as the page that describes it before buying says it ("$3.99, one
    /// time"); empty for a free kit (2026-12-06).
    #[serde(default)] pub price: String,
    /// Kits that come with this one for good when it is bought (Matt, 2026-12-06: buying
    /// Diet gives the Scanner kit "free permanently as a thank you").
    #[serde(default)] pub includes: Vec<String>,
    /// The bonus in words, for the description page.
    #[serde(default)] pub bonus: String,
    /// "snapin" for a snap-in (Diet), listed on the Snap-ins page instead of the Kits page
    /// (Matt, 2026-12-06); empty for a kit. The mechanism is the same.
    #[serde(default)] pub kind: String,
    /// On until it is switched off, on a device where nobody has touched its switch: the
    /// To-do list, there from the first day (Matt, 2026-12-06: "the starter item that's in
    /// that slide out panel before you've added any kits or snap-ins").
    #[serde(default)] pub starts_on: bool,
    /// "done" and "remove" find a task by its words when the name is not exact ("the
    /// dentist" for "Call the dentist"), if exactly one item on the list fits. For a list of
    /// phrases (To-do); a grocery list keeps the exact name, where "milk" must not tick "almond milk".
    #[serde(default)] pub loose_match: bool,
    /// A snap-in's family: "personal" (Diet) or "professional", the two headings of the
    /// Snap-ins page (Matt's original plan, taken up 2026-12-06). Empty for a kit.
    #[serde(default)] pub family: String,
    /// What you can say to it, shown once when the kit is switched on and behind a link after (Matt, 2026-11-29).
    #[serde(default)] pub intro: Vec<String>,
    /// What the kit does and where its data lives, in plain words, behind "How it works" on
    /// the Kits page (Matt, 2026-12-03: the raw instructions read like a system prompt).
    #[serde(default)] pub how: Vec<String>,
    pub namespace: String,
    /// Empty for a kit that has a window and no part in the conversation (Scanner): it
    /// adds nothing to the prompt.
    #[serde(default)] pub instructions: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub actions: Option<KitActions>,
    #[serde(default)] pub questions: Vec<KitQuestion>,
    #[serde(default)] pub prompts: Vec<KitPrompt>,
    #[serde(default)] pub sections: Vec<String>,
}

const KIT_FILES: &[&str] = &[
    include_str!("../kits/todo.json"),
    include_str!("../kits/grocery.json"),
    include_str!("../kits/kitchen.json"),
    include_str!("../kits/diet.json"),
    include_str!("../kits/scanner.json"),
];

/// Kits that do not exist yet, shown greyed so the shape of the idea is visible.
pub const FUTURE_KITS: &[(&str, &str)] = &[("Garden", "🌱"), ("Workouts", "🏃"), ("Reading", "📖"), ("Household", "🏠")];

static KITS: Lazy<Vec<Kit>> = Lazy::new(|| {
    KIT_FILES.iter().filter_map(|s| match serde_json::from_str::<Kit>(s) {
        Ok(k) => Some(k),
        Err(e) => { eprintln!("[Kits] a kit file does not parse: {}", e); None }
    }).collect()
});

pub fn all() -> &'static [Kit] { &KITS }
pub fn get(id: &str) -> Option<&'static Kit> { KITS.iter().find(|k| k.id == id) }

// ── settings ─────────────────────────────────────────────────────────────────

fn enabled_key(id: &str) -> String { format!("kit_{}_enabled", id) }
fn answers_key(id: &str) -> String { format!("kit_{}_answers", id) }

async fn setting(pool: &SqlitePool, key: &str) -> Option<String> {
    sqlx::query_scalar("SELECT value FROM app_settings WHERE key = ?").bind(key)
        .fetch_optional(pool).await.ok().flatten()
}

async fn put_setting(pool: &SqlitePool, key: &str, value: &str) -> Result<(), String> {
    sqlx::query("INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, datetime('now')) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at")
        .bind(key).bind(value).execute(pool).await.map_err(|e| format!("Could not save the kit setting: {}", e))?;
    Ok(())
}

/// Off unless switched on. A paid kit whose free days are over and that was not bought is
/// off whatever its switch says; what it kept stays.
pub async fn is_enabled(pool: &SqlitePool, id: &str) -> bool {
    if !switched_on(pool, id).await { return false; }
    match get(id) { Some(k) => access(pool, k).await.0 != Access::Ended, None => false }
}

/// The switch alone, whatever the kit's access.
pub async fn switched_on(pool: &SqlitePool, id: &str) -> bool {
    match setting(pool, &enabled_key(id)).await.as_deref() {
        Some(v) => v == "1",
        // Never switched either way: a kit that starts on (To-do) is on.
        None => get(id).map_or(false, |k| k.starts_on),
    }
}

pub async fn set_enabled(pool: &SqlitePool, id: &str, on: bool) -> Result<(), String> {
    put_shared_setting(pool, &enabled_key(id), if on { "1" } else { "0" }).await
}

/// A kit's on/off switch and its answers are the same on every one of the user's
/// devices (Matt, 2026-11-28: the list made on the Pixel was nowhere on the OnePlus,
/// because the kit was off there). They ride the outbox's key channel: the row goes
/// into sync_secrets, whose trigger queues it, and the receiver's apply_secret writes
/// a `kit_` name to app_settings instead of the .env file.
async fn put_shared_setting(pool: &SqlitePool, key: &str, value: &str) -> Result<(), String> {
    put_setting(pool, key, value).await?;
    crate::sync_outbox::record_secret(pool, key, value).await
}

/// At startup: a kit switched on or answered before these settings travelled (builds up to
/// 2026-11-28) has rows in app_settings but none in sync_secrets, so nothing would reach the
/// other devices until the user touched the switch again. Record each such row once.
pub async fn seed_shared_settings(pool: &SqlitePool) -> Result<usize, String> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT key, value FROM app_settings WHERE key LIKE 'kit\\_%' ESCAPE '\\' \
         AND key NOT IN (SELECT name FROM sync_secrets)")
        .fetch_all(pool).await.map_err(|e| format!("kit settings: {}", e))?;
    let mut n = 0;
    for (k, v) in rows {
        if is_kit_setting(&k) { crate::sync_outbox::record_secret(pool, &k, &v).await?; n += 1; }
    }
    Ok(n)
}

/// True for the settings a kit shares with the user's other devices: `kit_<id>_enabled`,
/// `kit_<id>_answers`, `kit_<id>_unlocked` and `kit_<id>_trial`.
pub fn is_kit_setting(name: &str) -> bool {
    name.starts_with("kit_") && ["_enabled", "_answers", "_unlocked", "_trial"].iter().any(|s| name.ends_with(s))
}

// ── paid kits ────────────────────────────────────────────────────────────────

/// False until the kit store (Stripe on containai.ai, the code worker; labs/kit_store) is
/// live: paid kits are then free for the beta and no code is asked for. Flip to true when
/// the store is up (Matt).
pub const KIT_STORE_LIVE: bool = false;
/// Where a purchase code is checked, once, when it is entered. The only call Zynkbot ever
/// makes to ContainAI; the code is all that is sent.
pub const KIT_STORE_URL: &str = "https://kits.containai.ai";

fn unlocked_key(id: &str) -> String { format!("kit_{}_unlocked", id) }

fn trial_key(id: &str) -> String { format!("kit_{}_trial", id) }

/// Every paid kit and snap-in is free for this many days from the day it is first switched
/// on (Matt, 2026-12-06). No card, no account: the day is a setting that travels to the
/// user's other devices like the switch, so there is one trial, not one per device.
pub const TRIAL_DAYS: i64 = 7;

/// What stands between the user and a kit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    /// Not a paid kit.
    Free,
    /// Paid, and the store is not live: free for the beta, and no trial day is counted.
    Beta,
    /// A purchase code was accepted.
    Owned,
    /// Within the free days (or not started yet).
    Trial,
    /// The free days are over and no code was entered.
    Ended,
}

/// The access and the free days left (0 unless Trial). Pure, so the rules can be tested
/// with the store "live".
pub fn access_from(paid: bool, owned: bool, live: bool, trial_start: Option<chrono::NaiveDate>, today: chrono::NaiveDate) -> (Access, i64) {
    if !paid { return (Access::Free, 0); }
    if owned { return (Access::Owned, 0); }
    if !live { return (Access::Beta, 0); }
    match trial_start {
        None => (Access::Trial, TRIAL_DAYS),
        // A start day in the future (a clock set back) counts as today.
        Some(d) => {
            let left = TRIAL_DAYS - (today - d).num_days().max(0);
            if left > 0 { (Access::Trial, left) } else { (Access::Ended, 0) }
        }
    }
}

/// The kits that bring `id` with them when bought (Diet brings Scanner).
pub fn brought_by(id: &str) -> Vec<&'static Kit> {
    all().iter().filter(|k| k.includes.iter().any(|i| i == id)).collect()
}

/// Bought: its own code was accepted, or the code of a kit that brings it with it.
async fn owned(pool: &SqlitePool, kit: &Kit) -> bool {
    if setting(pool, &unlocked_key(&kit.id)).await.as_deref() == Some("1") { return true; }
    for k in brought_by(&kit.id) {
        if setting(pool, &unlocked_key(&k.id)).await.as_deref() == Some("1") { return true; }
    }
    false
}

pub async fn access(pool: &SqlitePool, kit: &Kit) -> (Access, i64) {
    if !kit.paid { return (Access::Free, 0); }
    let owned = owned(pool, kit).await;
    let start = setting(pool, &trial_key(&kit.id)).await
        .and_then(|d| chrono::NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d").ok());
    access_from(true, owned, KIT_STORE_LIVE, start, chrono::Local::now().date_naive())
}

/// Starts the free days of a paid kit that is switched on, once: today is written if no day
/// is held yet. Nothing is written while the store is not live, so the beta does not use
/// anyone's trial up, and a kit already on when the store opens starts counting then.
pub async fn start_trial_if_due(pool: &SqlitePool, kit: &Kit) -> Result<(), String> {
    if !kit.paid || !KIT_STORE_LIVE { return Ok(()); }
    if owned(pool, kit).await { return Ok(()); }
    if setting(pool, &trial_key(&kit.id)).await.is_some() { return Ok(()); }
    put_shared_setting(pool, &trial_key(&kit.id), &chrono::Local::now().format("%Y-%m-%d").to_string()).await
}

/// A free kit can always be switched on; a paid one while it is owned, in its free days,
/// or while the store is not live.
pub async fn is_unlocked(pool: &SqlitePool, kit: &Kit) -> bool {
    access(pool, kit).await.0 != Access::Ended
}

/// Marks a kit bought, and with it the kits it brings: those are written as bought in
/// their own right, so they stay ("free permanently") whatever becomes of the first.
pub async fn set_unlocked(pool: &SqlitePool, id: &str) -> Result<(), String> {
    put_shared_setting(pool, &unlocked_key(id), "1").await?;
    for extra in get(id).map(|k| k.includes.clone()).unwrap_or_default() {
        put_shared_setting(pool, &unlocked_key(&extra), "1").await?;
    }
    Ok(())
}

/// Checks a purchase code with the kit store and, if it is good, unlocks the kit here and
/// on the user's other devices. Returns the store's reason when it is not.
pub async fn redeem_code(pool: &SqlitePool, kit: &Kit, code: &str) -> Result<(), String> {
    let code = code.trim().to_uppercase();
    if code.len() < 8 { return Err("That does not look like a purchase code.".into()); }
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let resp = client.post(format!("{}/redeem", KIT_STORE_URL))
        .json(&serde_json::json!({ "code": code, "kit": kit.id }))
        .send().await.map_err(|_| "Could not reach containai.ai to check the code. Try again when you are online.".to_string())?;
    let v: serde_json::Value = resp.json().await.map_err(|_| "containai.ai gave an answer Zynkbot could not read.".to_string())?;
    if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
        set_unlocked(pool, &kit.id).await
    } else {
        Err(match v.get("error").and_then(|e| e.as_str()) {
            Some("unknown code") => "That code is not one the store issued. Check it against the thanks page or your receipt.".into(),
            Some("used up") => "That code has been used on as many installs as it allows.".into(),
            Some(other) => format!("The store said: {}", other),
            None => "The store did not accept the code.".into(),
        })
    }
}

/// Write a kit setting that arrived from another device (sync_outbox::apply_secret).
pub async fn apply_shared_setting(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, key: &str, value: &str) -> Result<(), String> {
    sqlx::query("INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, datetime('now')) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at")
        .bind(key).bind(value).execute(&mut **tx).await.map_err(|e| format!("kit setting: {}", e))?;
    Ok(())
}

/// The answers to the opening questions, by question id.
pub async fn answers(pool: &SqlitePool, id: &str) -> serde_json::Map<String, serde_json::Value> {
    setting(pool, &answers_key(id)).await
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub async fn set_answers(pool: &SqlitePool, id: &str, answers: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
    put_shared_setting(pool, &answers_key(id), &serde_json::Value::Object(answers.clone()).to_string()).await
}

pub async fn enabled_kits(pool: &SqlitePool) -> Vec<&'static Kit> {
    let mut out = Vec::new();
    for k in all() { if is_enabled(pool, &k.id).await { out.push(k); } }
    out
}

// ── the prompt block ─────────────────────────────────────────────────────────

/// How long a bought grocery item counts as in the kitchen (the Kitchen kit's pantry).
const PANTRY_DAYS: i64 = 14;

/// What goes in front of the prompt while kits are on: each kit's instructions, what the
/// user answered when switching it on, the items it currently holds, and the action
/// lines the model is asked to end with. None when no kit is on.
/// `message`: the person's words, by which the Kitchen kit's dishes are chosen (meals::line).
pub async fn prompt_block(pool: &SqlitePool, user_id: &str, message: &str) -> Option<String> {
    let kits = enabled_kits(pool).await;
    if kits.is_empty() { return None; }
    let mut parts = Vec::new();
    // The Kitchen kit's note for a dish the message names: last of all (meals::note_for).
    let mut last: Option<String> = None;
    for kit in kits {
        // A kit with a window and nothing to say to the model (Scanner) is not in the prompt.
        if kit.instructions.trim().is_empty() { continue; }
        let answers = answers(pool, &kit.id).await;
        // A kit with actions gets its own list; the Kitchen kit gets the grocery list's
        // items as its pantry (what was bought lately, what is out), 2026-12-03.
        // The Diet snap-in keeps a dated log, not a list: its block carries the goals and the
        // day so far instead (diet.rs, 2026-12-06).
        if kit.id == "diet" {
            parts.push(kit_block_with(kit, &answers, &[], Some(&crate::diet::status(pool, user_id).await)));
            continue;
        }
        // The To-do list is on for everyone from the first day, so its instructions go in
        // only with a message that could be about a task (todo_relevant, 2026-12-06).
        if kit.id == "todo" && !todo_relevant(message, &list_items(pool, user_id, "todo").await) { continue; }
        let items = if kit.actions.is_some() { list_items(pool, user_id, &kit.id).await }
            else if kit.id == "kitchen" { list_items(pool, user_id, "grocery").await } else { Vec::new() };
        let mut block = kit_block(kit, &answers, &items);
        // The Kitchen kit's dishes and what was said of each (meals.rs, 2026-12-06).
        if kit.id == "kitchen" {
            let meals = crate::meals::list(pool, user_id).await;
            if let Some(l) = crate::meals::line(&meals) { block.push('\n'); block.push_str(&l); }
            last = crate::meals::note_for(&meals, message);
        }
        parts.push(block);
    }
    if parts.is_empty() { return None; }
    parts.extend(last);
    Some(parts.join("\n\n"))
}

/// One kit's part of the block, from what the database holds (prompt_block) or from
/// given answers and items (the reply bench, which has no database; 2026-11-28).
pub fn kit_block(kit: &Kit, answers: &serde_json::Map<String, serde_json::Value>, items: &[KitItem]) -> String {
    // The Diet block without a database (the reply bench): goals from the answers, nothing logged.
    let diet = if kit.id == "diet" { Some(crate::diet::status_lines(&[], &crate::diet::goals_from(answers), crate::diet::today())) } else { None };
    kit_block_with(kit, answers, items, diet.as_deref())
}

/// `status`: lines that stand where a list kit's "On the list now" goes (the Diet snap-in's
/// goals and day so far).
pub fn kit_block_with(kit: &Kit, answers: &serde_json::Map<String, serde_json::Value>, items: &[KitItem], status: Option<&str>) -> String {
    let mut s = format!("{} kit is on. {}", kit.name, kit.instructions.trim());
    let said: Vec<String> = kit.questions.iter().filter_map(|q| {
        let a = answers.get(&q.id)?.as_str()?.trim().to_string();
        if a.is_empty() { None } else { Some(format!("{}: {}", q.id, a)) }
    }).collect();
    if !said.is_empty() && status.is_none() { s.push_str(&format!("\nWhat the user told the kit: {}.", said.join("; "))); }
    if kit.id == "kitchen" {
        // The pantry the grocery list implies: bought in the last two weeks and not since put
        // back on the list ("we're out of eggs" puts eggs on the list, so eggs are out).
        let cutoff = (chrono::Utc::now() - chrono::Duration::days(PANTRY_DAYS)).format("%Y-%m-%d").to_string();
        let have: Vec<&str> = items.iter().filter(|i| i.state == "bought" && i.last_bought.as_deref().map_or(false, |d| d >= cutoff.as_str())).map(|i| i.name.as_str()).collect();
        let out: Vec<&str> = items.iter().filter(|i| i.state == "needed").map(|i| i.name.as_str()).collect();
        if !have.is_empty() { s.push_str(&format!("\nIn the kitchen now (bought in the last two weeks): {}.", have.join(", "))); }
        if !out.is_empty() { s.push_str(&format!("\nOut of, not in the kitchen (on the grocery list now): {}.", out.join(", "))); }
    }
    if kit.actions.is_some() && status.is_none() {
        let needed: Vec<&KitItem> = items.iter().filter(|i| i.state == "needed").collect();
        if needed.is_empty() {
            s.push_str("\nThe list is empty right now.");
        } else {
            let mut by_section: Vec<(String, Vec<String>)> = Vec::new();
            for i in &needed {
                let label = match &i.quantity { Some(q) => format!("{} ({})", i.name, q), None => i.name.clone() };
                match by_section.iter_mut().find(|(s, _)| *s == i.section) {
                    Some((_, v)) => v.push(label),
                    None => by_section.push((i.section.clone(), vec![label])),
                }
            }
            if kit.sections.is_empty() {
                // A list with no sections (To-do): the tasks as they stand, newest last.
                let tasks: Vec<String> = needed.iter().rev().map(|i| i.name.clone()).collect();
                s.push_str(&format!("\nOn the list now: {}.", tasks.join("; ")));
            } else {
            let line = by_section.iter().map(|(s, v)| format!("{}: {}", s, v.join(", "))).collect::<Vec<_>>().join("; ");
            s.push_str(&format!("\nOn the list now (needed): {}.", line));
            }
        }
    }
    if let Some(a) = &kit.actions {
        s.push_str(&format!("\n{}\n{}", a.note.trim(), a.examples.join("\n")));
        if !a.worked_example.trim().is_empty() { s.push_str(&format!("\n{}", a.worked_example.trim())); }
    }
    // The Diet block ends with the log itself, after the form and its examples: put before
    // them, the examples were read as the log (reply bench, 2026-12-06).
    if let Some(st) = status { if !st.trim().is_empty() { s.push_str(&format!("\n{}", st.trim())); } }
    s
}

/// The block goes just before the question label the engine ends its prompt with
/// ("USER'S QUESTION:" on the desktop, "USER'S MESSAGE:" on the phone), so it is the last
/// instruction before the question and stays on the system side of the split that
/// local_models.rs makes. A prompt without the label gets it at the end.
pub fn place_block(prompt: &str, block: &str) -> String {
    let at = ["USER'S QUESTION:", "USER'S MESSAGE:"].iter().filter_map(|l| prompt.rfind(l)).max();
    match at {
        Some(i) => format!("{}\n\n{}\n\n{}", prompt[..i].trim_end(), block.trim(), &prompt[i..]),
        None => format!("{}\n\n{}", prompt.trim_end(), block.trim()),
    }
}

// ── actions ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct KitAction { pub kit: String, pub verb: String, pub fields: Vec<String> }

/// Take every `[kit:<id> <verb> | field | field]` line out of the reply and return them.
/// Markdown dressing around a line is ignored; anything else stays as it was.
pub fn take_actions(reply: &mut String) -> Vec<KitAction> {
    let mut actions = Vec::new();
    let mut kept: Vec<&str> = Vec::new();
    for line in reply.lines() {
        let t = line.trim().trim_matches(|c: char| matches!(c, '*' | '_' | '`'));
        match parse_action(t) {
            Some(a) => actions.push(a),
            None => kept.push(line),
        }
    }
    if !actions.is_empty() {
        *reply = kept.join("\n").trim_end().to_string();
    }
    actions
}

fn parse_action(line: &str) -> Option<KitAction> {
    let inner = line.strip_prefix("[kit:")?.strip_suffix(']')?;
    let mut parts = inner.split('|').map(|p| p.trim().to_string());
    let head = parts.next()?;
    let mut head_words = head.split_whitespace();
    let kit = head_words.next()?.to_ascii_lowercase();
    let verb = head_words.next()?.to_ascii_lowercase();
    let fields: Vec<String> = parts.filter(|p| !p.is_empty()).collect();
    if kit.is_empty() || verb.is_empty() { return None; }
    Some(KitAction { kit, verb, fields })
}

/// A sentence for the user when the model wrote only the action lines (small models do):
/// "Added milk and eggs. Ticked off bread." Removals are not here: `removal_note` says
/// them after every reply that took something off, whatever else the model wrote.
/// What a message says the household is out of: "we're out of chicken" gives ["chicken"],
/// "we ran out of milk and eggs" gives both. Empty for a question, for "we're not out of
/// milk", and for things nobody buys at a grocery ("out of time").
pub fn out_of(message: &str) -> Vec<String> {
    let m = message.trim().to_lowercase().replace('\u{2019}', "'");
    if m.ends_with('?') { return vec![]; }
    let words: Vec<&str> = m.split_whitespace().collect();
    let Some(at) = words.windows(2).position(|w| w[0] == "out" && w[1] == "of") else { return vec![] };
    let before = |n: usize| if at >= n { words[at - n].trim_matches(|c: char| !c.is_alphanumeric() && c != '\'') } else { "" };
    let said = match before(1) {
        "we're" | "i'm" | "im" | "ran" | "run" | "running" => true,
        "are" => before(2) == "we", "am" => before(2) == "i",
        "all" => matches!(before(2), "we're" | "i'm" | "are" | "am"),
        _ => false,
    };
    if !said { return vec![]; }
    let rest = words[at + 2..].join(" ");
    let rest = rest.split(|c: char| matches!(c, '.' | '!' | ';')).next().unwrap_or("");
    let rest = [" so ", " but ", " because ", " which ", " again", " right now", " now", " too", " today", " already", " at home", " here", " i think", " as well", " this week", " this morning", " tonight", " since "]
        .iter().fold(format!(" {} ", rest), |r, cut| match r.find(cut) { Some(i) => format!("{} ", &r[..i]), None => r });
    const NOT_GROCERIES: &[&str] = &["time", "luck", "town", "options", "ideas", "money", "patience", "shape", "breath", "office", "house", "control", "stock", "range", "order",
        "business", "touch", "reach", "date", "it", "them", "this", "that", "everything", "things", "stuff", "food", "space", "room", "energy", "gas", "work", "bed", "here", "there", "mind", "pocket", "nowhere", "curiosity"];
    rest.replace(" and ", ",").replace(" or ", ",").split(',').map(|i| {
        let mut i = i.trim().trim_matches(|c: char| !c.is_alphanumeric()).to_string();
        for lead in ["the ", "any ", "my ", "our ", "some "] { if let Some(r) = i.strip_prefix(lead) { i = r.to_string(); } }
        i
    }).filter(|i| !i.is_empty() && i.split_whitespace().count() <= 4 && !NOT_GROCERIES.contains(&i.split_whitespace().next().unwrap_or(""))).collect()
}

/// Food a message says has gone bad or was thrown out: "the chicken went bad", "I was wrong,
/// the chicken is bad", "the milk has spoiled", "I threw out the lettuce" (Matt, 2026-12-06,
/// with his own chicken: "yes, go ahead and fix the chicken is bad"). It is gone from the
/// kitchen, so it is handled as "we're out of it". These words are said of many things
/// ("the weather is bad", "I threw out my back"), so the thing must be a food the table
/// inside the app is sure of; a question, "not bad" and "bad for you" give nothing.
pub fn gone_bad(message: &str) -> Vec<String> {
    let m = message.trim().to_lowercase().replace('\u{2019}', "'");
    if m.ends_with('?') { return vec![]; }
    const DET: &[&str] = &["the", "my", "our", "this", "that", "these", "those", "some"];
    const BAD: &[&[&str]] = &[&["went", "bad"], &["has", "gone", "bad"], &["have", "gone", "bad"], &["is", "bad"], &["are", "bad"], &["went", "off"], &["has", "gone", "off"],
        &["is", "spoiled"], &["are", "spoiled"], &["has", "spoiled"], &["have", "spoiled"], &["spoiled"], &["is", "rotten"], &["are", "rotten"], &["is", "moldy"], &["are", "moldy"],
        &["is", "expired"], &["are", "expired"], &["has", "expired"], &["have", "expired"], &["expired"], &["is", "no", "good"], &["are", "no", "good"]];
    const THREW: &[&str] = &["threw", "tossed", "dumped", "trashed", "throw", "toss"];
    let is_food = |item: &str| !item.is_empty() && item.split_whitespace().count() <= 3 && crate::diet::lookup(item, "").map_or(false, |f| f.sure);
    let mut out: Vec<String> = Vec::new();
    for clause in m.split(|c: char| matches!(c, ',' | '.' | ';' | '!')) {
        let words: Vec<&str> = clause.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')).filter(|w| !w.is_empty()).collect();
        // "the chicken went bad": the words between "the" (or the start) and the verdict.
        for (i, _) in words.iter().enumerate() {
            let Some(pat) = BAD.iter().find(|p| words[i..].starts_with(p)) else { continue };
            if words.get(i + pat.len()) == Some(&"for") { continue; }
            let from = words[..i].iter().rposition(|w| DET.contains(w)).map(|d| d + 1).unwrap_or(0);
            let item = words[from..i].join(" ");
            if is_food(&item) && !out.contains(&item) { out.push(item); }
            break;
        }
        // "I threw out the lettuce", "I had to toss the milk", "threw the chicken away".
        if let Some(t) = words.iter().position(|w| THREW.contains(w)) {
            let rest: Vec<&str> = words[t + 1..].iter().copied().filter(|w| !matches!(*w, "out" | "away")).collect();
            if let Some(d) = rest.iter().position(|w| DET.contains(w)) {
                let stop = rest[d + 1..].iter().position(|w| matches!(*w, "because" | "since" | "so" | "and" | "today" | "yesterday" | "this" | "last" | "it" | "in" | "into")).map(|n| d + 1 + n).unwrap_or(rest.len());
                let item = rest[d + 1..stop].join(" ");
                if is_food(&item) && !out.contains(&item) { out.push(item); }
            }
        }
    }
    out
}

/// The app's own catch for the Grocery kit's plainest sentence (2026-12-06): the 4B model
/// answered "we're out of chicken" with a remark and no line in two of three kit set-ups on
/// the bench, though "we're out of eggs" passed. Whatever the message says the household is
/// out of, and no line of the reply names, gets its Grocery add here. Returns what was added.
pub fn add_missed_out_of(message: &str, actions: &mut Vec<KitAction>) -> Vec<String> {
    let key = |s: &str| s.trim().to_lowercase().trim_end_matches('s').to_string();
    let named: Vec<String> = actions.iter().filter(|a| a.kit == "grocery" || a.kit == "kitchen").filter_map(|a| a.fields.first()).map(|f| key(f)).collect();
    let mut said = out_of(message);
    for i in gone_bad(message) { if !said.contains(&i) { said.push(i); } }
    let missed: Vec<String> = said.into_iter().filter(|i| { let k = key(i); !named.iter().any(|n| n.contains(&k) || k.contains(n.as_str())) }).collect();
    for i in &missed { actions.push(KitAction { kit: "grocery".into(), verb: "add".into(), fields: vec![i.clone()] }); }
    missed
}

// ── the To-do list: when its instructions are sent, and a question that changes nothing ──
// Measured on the phone's model, 2026-12-06 (labs/reply_bench, three runs a case). Asked
// "what's on my to-do list", the model answered with change lines in three runs of three,
// which would have ticked a task: so a question about the list changes nothing, by the
// app. And with the To-do instructions in every prompt the Grocery set scored 42 of 47
// against 43 without, with different cases failing; the same set with no To-do scored 39 on
// a second run, so that difference is noise and proves nothing either way. The gate makes
// the question moot: a message that could not be about a task gets exactly the prompt it
// got before the list existed, and everyone who never uses the list pays nothing for it.
// With both in: 26 of 26 To-do cases, Grocery among them ("remind me to buy bread" is a
// grocery item, "remind me to call the plumber" is a task).

fn stem(w: &str) -> String {
    let w = w.to_lowercase();
    for suf in ["ing", "ed", "es", "s"] { if w.len() > suf.len() + 3 && w.ends_with(suf) { return w[..w.len() - suf.len()].to_string(); } }
    w
}

fn task_words(s: &str) -> Vec<String> {
    const SMALL: [&str; 22] = ["the", "and", "for", "with", "that", "this", "from", "about", "have", "will", "into", "your", "some", "what", "when", "then", "them", "they", "been", "more", "need", "list"];
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() >= 4 && !SMALL.contains(&w.to_lowercase().as_str())).map(stem).collect()
}

/// Could this message be about the to-do list? It names the list, a task or a reminder, or
/// it shares a word with a task that is on the list ("I called the dentist"). Leaning yes: a
/// wrong yes only sends the instructions, as every kit's are sent today; a wrong no means the
/// list does not hear the message.
pub fn todo_relevant(message: &str, items: &[KitItem]) -> bool {
    let m = message.to_lowercase().replace(['\u{2019}', '\u{2018}'], "'");
    const SAID: [&str; 12] = ["to-do", "todo", "to do", "task", "remind me", "forget to", "remember to", "my list", "errand", "chore", "cross off", "tick off"];
    if SAID.iter().any(|p| m.contains(p)) { return true; }
    let said = task_words(&m);
    items.iter().filter(|i| i.state == "needed").any(|i| task_words(&i.name).iter().any(|w| said.contains(w)))
}

/// "What's on my to-do list?", "what do I have to do today": a question that asks for the
/// list and names no change. The app answers it by reading the list, with no model call
/// (chat.rs): asked of the phone's model in the test copy on 2026-12-06, the reply read back
/// "renew my passport", a task from the kit's own example that was not on the list. Narrow on
/// purpose, since the model is not asked: the list must be named, or the message must be one
/// of the plain forms of "what do I have to do". "What do I have to do to renew my passport?"
/// is a question for the model.
pub fn asks_about_todo(message: &str) -> bool {
    let m: String = message.trim().to_lowercase().replace(['\u{2019}', '\u{2018}'], "'").trim_end_matches(|c: char| c == '?' || c == '.' || c == '!' || c == ' ').to_string();
    let names_list = ["to-do list", "todo list", "to do list", "task list", "my tasks", "my to-dos", "my todos", "list of things to do", "list of tasks"].iter().any(|p| m.contains(p));
    let asking = ["what", "which", "read", "show", "tell me", "list ", "do i have", "is there anything", "anything", "how many"].iter().any(|p| m.starts_with(p));
    let changing = ["add ", "put ", "remind", "remove", "take ", "cross", "tick", "check off", "delete", "mark ", "done with", "finished", "forget"].iter().any(|p| m.contains(p));
    let plain = {
        let rest = ["what do i have to do", "what do i need to do", "what have i got to do", "what is left to do", "what's left to do"].iter().find_map(|p| m.strip_prefix(p));
        matches!(rest.map(str::trim), Some("" | "today" | "now" | "tomorrow" | "this week" | "next"))
    };
    (names_list && asking && !changing) || plain
}

/// A wider test than asks_about_todo, for the questions the model does answer ("what's on my
/// list", "do I have any tasks left"): it opens like a question, touches the list, and names
/// no change. Wide is safe here, since all it does is keep a question from changing the list.
fn question_touching_todo(message: &str) -> bool {
    let m = message.trim().to_lowercase().replace(['\u{2019}', '\u{2018}'], "'");
    let about = ["to-do", "todo", "to do", "task", "my list"].iter().any(|p| m.contains(p));
    let asking = ["what", "which", "do i", "is there", "are there", "anything", "how many", "read", "show", "tell me", "list my"].iter().any(|p| m.starts_with(p));
    let changing = ["add ", "put ", "remind", "remove", "take ", "cross", "tick", "check off", "delete", "mark ", "done with", "finished", "forget"].iter().any(|p| m.contains(p));
    about && asking && !changing
}

/// Take the to-do lines out of a reply to a question about the list. Returns whether any went.
/// The second guard: asks_about_todo answers the plain forms before the model is asked.
pub fn drop_todo_lines_on_a_question(message: &str, actions: &mut Vec<KitAction>) -> bool {
    if !asks_about_todo(message) && !question_touching_todo(message) { return false; }
    let before = actions.len();
    actions.retain(|a| a.kit != "todo");
    actions.len() != before
}

/// The list as the app reads it back when the model wrote nothing but lines.
pub fn todo_reading(items: &[KitItem]) -> String {
    let tasks: Vec<&str> = items.iter().filter(|i| i.state == "needed").map(|i| i.name.as_str()).collect();
    match tasks.len() {
        0 => "Your to-do list is empty.".to_string(),
        1 => format!("One thing on your to-do list: {}.", tasks[0]),
        n => format!("{} things on your to-do list: {}.", n, tasks.join("; ")),
    }
}

pub fn describe(actions: &[KitAction]) -> String {
    // The food log's lines are said back by the app with their numbers (diet::logged_note).
    let names = |verbs: &[&str]| -> Vec<String> {
        actions.iter().filter(|a| a.kit != "diet" && verbs.contains(&a.verb.as_str())).filter_map(|a| a.fields.first()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    };
    let join = |v: Vec<String>| -> String {
        match v.len() { 0 => String::new(), 1 => v[0].clone(), n => format!("{} and {}", v[..n - 1].join(", "), v[n - 1]) }
    };
    let mut parts = Vec::new();
    let a = join(names(&["add", "need", "needed"])); if !a.is_empty() { parts.push(format!("Added {}.", a)); }
    let b = join(names(&["bought", "got", "done"])); if !b.is_empty() { parts.push(format!("Ticked off {}.", b)); }
    parts.join(" ")
}

/// What a reply ends with when it took items off a list (KI-114, Matt 2026-11-28): the
/// change is said back in the app's own words, so a wrong removal is heard, and the way to
/// undo it is in the same breath. The list window keeps the item under "Taken off the list".
pub fn removal_note(removed: &[String]) -> Option<String> {
    let names: Vec<String> = removed.iter().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
    match names.len() {
        0 => None,
        1 => Some(format!("Taken off the list: {}. If that's wrong, say \"put {} back\".", names[0], names[0])),
        n => Some(format!("Taken off the list: {} and {}. If that's wrong, say which to put back.", names[..n - 1].join(", "), names[n - 1])),
    }
}

/// What `apply_actions` did: a plain line per action for the log, and the items a removal
/// actually took off (an item that was not on the list is not "taken off").
pub struct Applied { pub log: Vec<String>, pub removed: Vec<String>,
    /// What the Diet snap-in logged, with the numbers the food table gave (diet.rs).
    pub logged: Vec<crate::diet::Entry>,
    /// Food log entries a reply took out again, by name.
    pub unlogged: Vec<String>,
    /// Food log entries a reply gave a new amount.
    pub changed: Vec<crate::diet::Entry>,
    /// Foods a reply meant to change or take out that are not in the log for that day.
    pub not_in_log: Vec<String>,
    /// Food log lines the app refused (diet::said_they_ate).
    pub refused: usize }

/// Apply the actions to the memory rows.
/// `message`: what the user wrote this turn, when there is one; the food log checks its
/// lines against it (diet::said_they_ate).
pub async fn apply_actions(pool: &SqlitePool, user_id: &str, actions: &[KitAction], message: Option<&str>) -> Applied {
    let mut done = Vec::new();
    let mut removed = Vec::new();
    let mut logged = Vec::new();
    let mut unlogged = Vec::new();
    let mut changed = Vec::new();
    let mut not_in_log = Vec::new();
    let mut refused = 0;
    for a in actions {
        let Some(kit) = get(&a.kit) else { done.push(format!("unknown kit {}", a.kit)); continue };
        let item = a.fields.first().map(|s| s.trim()).unwrap_or("");
        if item.is_empty() { done.push(format!("{} {}: no item named", kit.id, a.verb)); continue; }
        // A kit without action lines has nothing to change (the model wrote "[kit:kitchen add | eggs | out]"
        // beside the Grocery line in the bench, 2026-12-06; it would have made a stray row).
        // With one exception: "[kit:kitchen add | eggs | out]" for "we're out of eggs" means what the
        // Kitchen kit says it means, eggs go on the Grocery list, when that kit is on.
        if kit.actions.is_none() {
            let grocery = get("grocery").filter(|_| kit.id == "kitchen" && matches!(a.verb.as_str(), "add" | "need" | "needed" | "out"));
            match grocery {
                Some(g) if is_enabled(pool, "grocery").await => match add_item(pool, user_id, g, item, None, None, None).await {
                    Ok(_) => done.push(format!("grocery: added {} (written as a kitchen line)", item)),
                    Err(e) => done.push(format!("add failed: {}", e)),
                },
                _ => done.push(format!("{} {}: this kit takes no action lines", kit.id, a.verb)),
            }
            continue;
        }
        if kit.id == "diet" {
            let rest: Vec<&str> = a.fields.iter().skip(1).map(|s| s.as_str()).collect();
            // A `log` line for a food already in that day's log, under a message that takes
            // it back or corrects it, is the removal or the change the message asks for.
            let mut verb = a.verb.clone();
            if let (Some(m), true) = (message, matches!(verb.as_str(), "log" | "ate" | "add" | "had")) {
                let intent = crate::diet::intent_of(m);
                if intent != crate::diet::Intent::Log && crate::diet::said_to_change(m, item) {
                    let p = crate::diet::read_fields(item, &rest);
                    if crate::diet::in_log(pool, user_id, &p.food, &p.day).await {
                        verb = if intent == crate::diet::Intent::Remove { "remove".into() } else { "change".into() };
                    } else if intent == crate::diet::Intent::Remove { done.push(format!("diet: not logged, the message takes {} back", item)); refused += 1; continue; }
                }
            }
            match verb.as_str() {
                "log" | "ate" | "add" | "had" => {
                    if let Some(m) = message { if !crate::diet::said_they_ate(m, item) { done.push(format!("diet: not logged, the message does not say {} was eaten", item)); refused += 1; continue; } }
                    let mut p = crate::diet::read_fields(item, &rest);
                    if let (Some(m), Some(n)) = (message, &p.stated) { if !crate::diet::stated_by_user(m, n) { p.stated = None; } }
                    match crate::diet::log(pool, user_id, &p.food, &p.amount, &p.meal, &p.day, p.stated).await {
                        Ok(es) => for e in es { done.push(format!("diet: logged {} {} as {} ({}, {} kcal)", e.amount, e.food, if e.matched.is_empty() { "nothing in the table" } else { &e.matched }, e.source, e.numbers.kcal.round())); logged.push(e); },
                        Err(e) => done.push(format!("diet log failed: {}", e)),
                    }
                }
                "remove" | "delete" | "drop" | "unlog" => {
                    if let Some(m) = message { if !crate::diet::said_to_change(m, item) { done.push(format!("diet: not removed, the message is not about {} in the food log", item)); refused += 1; continue; } }
                    let day = crate::diet::read_fields(item, &rest).day;
                    match crate::diet::remove_by_name(pool, user_id, item, &day).await {
                        Ok(true) => { done.push(format!("diet: removed {}", item)); unlogged.push(item.to_string()); }
                        Ok(false) => { done.push(format!("diet: {} was not in the log for that day", item)); not_in_log.push(item.to_string()); }
                        Err(e) => done.push(format!("diet remove failed: {}", e)),
                    }
                }
                "change" | "update" | "correct" | "set" => {
                    if let Some(m) = message { if !crate::diet::said_to_change(m, item) { done.push(format!("diet: not changed, the message is not about {} in the food log", item)); refused += 1; continue; } }
                    let p = crate::diet::read_fields(item, &rest);
                    if p.amount.trim().is_empty() { done.push(format!("diet: no new amount for {}", item)); continue; }
                    match crate::diet::change_by_name(pool, user_id, &p.food, &p.amount, &p.day).await {
                        Ok(Some(e)) => { done.push(format!("diet: {} is now {} ({} kcal)", e.food, e.amount, e.numbers.kcal.round())); changed.push(e); }
                        Ok(None) => { done.push(format!("diet: {} was not in the log for that day", p.food)); not_in_log.push(p.food.clone()); }
                        Err(e) => done.push(format!("diet change failed: {}", e)),
                    }
                }
                other => done.push(format!("diet: unknown action '{}'", other)),
            }
            continue;
        }
        let r = match a.verb.as_str() {
            "add" | "need" | "needed" => add_item(pool, user_id, kit, item, a.fields.get(1).map(|s| s.as_str()), a.fields.get(2).map(|s| s.as_str()), a.fields.get(3).map(|s| s.as_str())).await.map(|_| format!("{}: added {}", kit.id, item)),
            "bought" | "got" | "done" => set_state_by_name(pool, user_id, kit, item, "bought").await.map(|n| format!("{}: {} bought ({} row)", kit.id, item, n)),
            "remove" | "delete" | "drop" => remove_by_name(pool, user_id, kit, item).await.map(|n| { if n > 0 { removed.push(item.to_string()); } format!("{}: removed {} ({} row)", kit.id, item, n) }),
            other => Err(format!("{}: unknown action '{}'", kit.id, other)),
        };
        match r { Ok(s) => done.push(s), Err(e) => done.push(format!("{} failed: {}", a.verb, e)) }
    }
    Applied { log: done, removed, logged, unlogged, changed, not_in_log, refused }
}

// ── items as memory rows ─────────────────────────────────────────────────────
// One row per distinct item in the kit's namespace. Tags carry everything the list needs:
// `kit:<id>` marks the row as a list item (other memories in the namespace are not),
// `needed`, `bought` or `removed` is the state (a removal keeps the row, so a wrong one can be
// put back: KI-114, Matt 2026-11-28), `section:<s>`, `qty:<q>`, `price:<p>`,
// `last_bought:<date>` and `bought_count:<n>` keep the history for "what do we usually buy".

#[derive(Debug, Clone, Serialize)]
pub struct KitItem {
    pub id: i32,
    pub name: String,
    pub section: String,
    pub quantity: Option<String>,
    pub price: Option<String>,
    pub state: String,
    pub last_bought: Option<String>,
    pub bought_count: u32,
    /// The day the item was ticked in the store and not yet confirmed by "Done shopping"
    /// (2026-12-06). Only a needed item can be in the cart: it is still out of the kitchen.
    pub cart_since: Option<String>,
    pub created_at: String,
    pub updated_at: Option<String>,
}

fn kit_tag(kit: &Kit) -> String { format!("kit:{}", kit.id) }

pub(crate) fn tag_value<'a>(tags: &'a [String], prefix: &str) -> Option<&'a str> {
    tags.iter().find_map(|t| t.strip_prefix(prefix))
}

pub(crate) fn parse_tags(raw: &str) -> Vec<String> { serde_json::from_str(raw).unwrap_or_default() }

fn item_from_row(id: i32, title: Option<String>, tags: &[String], created_at: String, updated_at: Option<String>) -> KitItem {
    let state = if tags.iter().any(|t| t == "bought") { "bought" } else if tags.iter().any(|t| t == "removed") { "removed" } else { "needed" };
    KitItem {
        id,
        name: title.unwrap_or_default(),
        section: tag_value(tags, "section:").unwrap_or("other").to_string(),
        quantity: tag_value(tags, "qty:").map(str::to_string),
        price: tag_value(tags, "price:").map(str::to_string),
        state: state.into(),
        cart_since: if state == "needed" { tag_value(tags, "cart:").map(str::to_string) } else { None },
        last_bought: tag_value(tags, "last_bought:").map(str::to_string),
        bought_count: tag_value(tags, "bought_count:").and_then(|v| v.parse().ok()).unwrap_or(0),
        created_at,
        updated_at,
    }
}

/// The kit's items, newest first.
pub async fn list_items(pool: &SqlitePool, user_id: &str, kit_id: &str) -> Vec<KitItem> {
    let Some(kit) = get(kit_id) else { return Vec::new() };
    let rows: Vec<(i32, Option<String>, String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, title, tags, created_at, updated_at FROM memories \
         WHERE user_id = ? AND namespace = ? AND tags LIKE ? ORDER BY id DESC")
        .bind(user_id).bind(&kit.namespace).bind(format!("%\"{}\"%", kit_tag(kit)))
        .fetch_all(pool).await.unwrap_or_default();
    rows.into_iter().map(|(id, title, tags, c, u)| item_from_row(id, title, &parse_tags(&tags), c, u)).collect()
}

/// The section as the kit names it, or "other".
fn normalise_section(kit: &Kit, section: Option<&str>) -> String {
    let s = section.unwrap_or("").trim().to_ascii_lowercase();
    if kit.sections.is_empty() { return if s.is_empty() { "other".into() } else { s }; }
    kit.sections.iter().find(|k| **k == s)
        .or_else(|| kit.sections.iter().find(|k| !s.is_empty() && (k.contains(&s) || s.contains(k.as_str()))))
        .cloned().unwrap_or_else(|| "other".to_string())
}

fn clean_name(item: &str) -> String {
    let t = item.trim().trim_end_matches('.').trim();
    let mut c = t.chars();
    match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() }
}

async fn find_item(pool: &SqlitePool, user_id: &str, kit: &Kit, name: &str) -> Option<(i32, Vec<String>)> {
    let row: Option<(i32, String)> = sqlx::query_as(
        "SELECT id, tags FROM memories WHERE user_id = ? AND namespace = ? AND tags LIKE ? AND lower(trim(title)) = lower(trim(?)) ORDER BY id DESC LIMIT 1")
        .bind(user_id).bind(&kit.namespace).bind(format!("%\"{}\"%", kit_tag(kit))).bind(name)
        .fetch_optional(pool).await.ok().flatten();
    row.map(|(id, tags)| (id, parse_tags(&tags)))
}

pub(crate) async fn write_tags(pool: &SqlitePool, id: i32, tags: &[String]) -> Result<(), String> {
    sqlx::query("UPDATE memories SET tags = ?, updated_at = datetime('now') WHERE id = ?")
        .bind(serde_json::to_string(tags).unwrap_or_else(|_| "[]".into())).bind(id)
        .execute(pool).await.map_err(|e| e.to_string())?;
    Ok(())
}

fn replace_tag(tags: &mut Vec<String>, prefix: &str, value: Option<&str>) {
    tags.retain(|t| !t.starts_with(prefix));
    if let Some(v) = value { if !v.trim().is_empty() { tags.push(format!("{}{}", prefix, v.trim())); } }
}

/// "cart" is a needed item ticked in the store: it keeps the `needed` tag, so a device on
/// an older build and the kitchen's own reckoning still read it as out, and carries the day
/// in `cart:<date>` until "Done shopping" makes it bought (Matt, 2026-12-06).
fn set_state_tags(tags: &mut Vec<String>, state: &str) {
    tags.retain(|t| t != "needed" && t != "bought" && t != "removed" && !t.starts_with("cart:"));
    if state == "cart" {
        tags.push("needed".to_string());
        tags.push(format!("cart:{}", chrono::Local::now().format("%Y-%m-%d")));
        return;
    }
    tags.push(state.to_string());
    if state == "bought" {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let count: u32 = tag_value(tags, "bought_count:").and_then(|v| v.parse().ok()).unwrap_or(0) + 1;
        replace_tag(tags, "last_bought:", Some(&today));
        replace_tag(tags, "bought_count:", Some(&count.to_string()));
    }
}

/// Add an item, or mark an existing one needed again (keeping its buying history).
pub async fn add_item(pool: &SqlitePool, user_id: &str, kit: &Kit, item: &str, section: Option<&str>, quantity: Option<&str>, price: Option<&str>) -> Result<i32, String> {
    let name = clean_name(item);
    if name.is_empty() { return Err("no item named".into()); }
    let section = normalise_section(kit, section);
    if let Some((id, mut tags)) = find_item(pool, user_id, kit, &name).await {
        set_state_tags(&mut tags, "needed");
        if section != "other" || tag_value(&tags, "section:").is_none() { replace_tag(&mut tags, "section:", Some(&section)); }
        if quantity.is_some() { replace_tag(&mut tags, "qty:", quantity); }
        if price.is_some() { replace_tag(&mut tags, "price:", price); }
        write_tags(pool, id, &tags).await?;
        return Ok(id);
    }
    let content = match quantity { Some(q) if !q.trim().is_empty() => format!("{} ({}) — {}", name, q.trim(), section), _ => format!("{} — {}", name, section) };
    let id = crate::memory::insert_memory(pool, Some(&name), &content, Some("kit"), None, None, None, None,
        Some(user_id), &kit.namespace, true, false, Some(serde_json::json!([])), None, None, None).await.map_err(|e| e.to_string())?;
    let mut tags = vec![kit_tag(kit), "needed".to_string(), format!("section:{}", section)];
    replace_tag(&mut tags, "qty:", quantity);
    replace_tag(&mut tags, "price:", price);
    write_tags(pool, id, &tags).await?;
    Ok(id)
}

/// Mark an item by id as needed, bought or removed.
pub async fn set_state(pool: &SqlitePool, memory_id: i32, state: &str) -> Result<(), String> {
    if state != "needed" && state != "bought" && state != "removed" && state != "cart" { return Err(format!("unknown state '{}'", state)); }
    let raw: Option<String> = sqlx::query_scalar("SELECT tags FROM memories WHERE id = ?").bind(memory_id)
        .fetch_optional(pool).await.map_err(|e| e.to_string())?;
    let Some(raw) = raw else { return Err("no such item".into()) };
    let mut tags = parse_tags(&raw);
    if !tags.iter().any(|t| t.starts_with("kit:")) { return Err("not a kit item".into()); }
    set_state_tags(&mut tags, state);
    write_tags(pool, memory_id, &tags).await
}

/// The one item still on the list whose words hold the words given, or the other way
/// round ("the dentist" for "Call the dentist"), for a kit that asks for it. None when no
/// item fits or more than one does: a guess between two tasks is worse than no change.
async fn find_loose(pool: &SqlitePool, user_id: &str, kit: &Kit, name: &str) -> Option<(i32, Vec<String>)> {
    if !kit.loose_match { return None; }
    const SMALL: [&str; 9] = ["the", "a", "an", "my", "to", "of", "for", "is", "that"];
    let words = |s: &str| -> Vec<String> {
        s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !SMALL.contains(w)).map(|w| w.to_string()).collect()
    };
    let want = words(name);
    if want.is_empty() { return None; }
    let fits: Vec<KitItem> = list_items(pool, user_id, &kit.id).await.into_iter().filter(|i| i.state == "needed").filter(|i| {
        let have = words(&i.name);
        !have.is_empty() && (want.iter().all(|w| have.contains(w)) || have.iter().all(|w| want.contains(w)))
    }).collect();
    if fits.len() != 1 { return None; }
    let raw: Option<String> = sqlx::query_scalar("SELECT tags FROM memories WHERE id = ?").bind(fits[0].id).fetch_optional(pool).await.ok().flatten();
    raw.map(|t| (fits[0].id, parse_tags(&t)))
}

async fn find_item_or_loose(pool: &SqlitePool, user_id: &str, kit: &Kit, name: &str) -> Option<(i32, Vec<String>)> {
    match find_item(pool, user_id, kit, name).await {
        // An exact name that is already done or taken off does not hide a task still on the list.
        Some((id, tags)) if tags.iter().any(|t| t == "needed") || !kit.loose_match => Some((id, tags)),
        exact => find_loose(pool, user_id, kit, name).await.or(exact),
    }
}

async fn set_state_by_name(pool: &SqlitePool, user_id: &str, kit: &Kit, item: &str, state: &str) -> Result<usize, String> {
    match find_item_or_loose(pool, user_id, kit, &clean_name(item)).await {
        Some((id, _)) => { set_state(pool, id, state).await?; Ok(1) }
        None => Ok(0),
    }
}

/// A removal the model asked for keeps the row in the `removed` state: the list window
/// shows it under "Taken off the list" with a Put back button for a week, and the reply
/// says what went (KI-114: "I had milk with breakfast" took milk off the list).
async fn remove_by_name(pool: &SqlitePool, user_id: &str, kit: &Kit, item: &str) -> Result<usize, String> {
    match find_item_or_loose(pool, user_id, kit, &clean_name(item)).await {
        Some((id, tags)) if !tags.iter().any(|t| t == "removed") => { set_state(pool, id, "removed").await?; Ok(1) }
        _ => Ok(0),
    }
}

/// Delete memory rows with the tombstones that keep a synced copy from coming back.
// ── kit rows that stay out of the memory screens ─────────────────────────────
// A kit's rows live in the `memories` table beside real memories. The Grocery list's items
// are shown in the Memory Manager like any memory (decided 2026-11); the food log's rows
// (several a day, and the corrections and weights kept with them) are not: they belong to
// the Food log window. Until 2026-12-06 each screen carried its own copy of that test; this
// is the one place for it, in both forms a caller needs. A new kit whose rows should stay
// out is added here and nowhere else. A test holds the two forms to the same answer.

/// The SQL form: `... WHERE user_id = ? AND {SHOWN_AS_MEMORY}`.
/// (COALESCE: a row with no source type is a memory; without it SQL's NOT of an unknown
/// left such a row in the diet namespace out, which the test below caught.)
pub const SHOWN_AS_MEMORY: &str = "NOT (namespace IN ('diet', 'scanner', 'kitchen') AND COALESCE(source_type, '') = 'kit')";

/// The same test on a row already read.
pub fn shown_as_memory(namespace: &str, source_type: Option<&str>) -> bool {
    !((namespace == "diet" || namespace == "scanner" || namespace == "kitchen") && source_type == Some("kit"))
}

pub(crate) async fn delete_rows(pool: &SqlitePool, ids: &[i32]) -> Result<usize, String> {
    use sha2::{Digest, Sha256};
    let mut hashes = Vec::new();
    let mut n = 0usize;
    for id in ids {
        let content: Option<String> = sqlx::query_scalar("SELECT content FROM memories WHERE id = ?").bind(id)
            .fetch_optional(pool).await.map_err(|e| e.to_string())?;
        let Some(content) = content else { continue };
        hashes.push(format!("{:x}", Sha256::digest(content.as_bytes())));
        n += sqlx::query("DELETE FROM memories WHERE id = ?").bind(id).execute(pool).await.map_err(|e| e.to_string())?.rows_affected() as usize;
    }
    if !hashes.is_empty() {
        if let Some(service) = crate::ZYNKSYNC_SERVICE.lock().await.as_ref() {
            let _ = service.record_tombstones(&hashes).await;
        }
    }
    Ok(n)
}

/// The list window's ✕: the same removal, so it can be put back too.
pub async fn remove_item(pool: &SqlitePool, memory_id: i32) -> Result<(), String> {
    set_state(pool, memory_id, "removed").await
}

/// "Done shopping": everything in the cart is bought, and from now on in the kitchen.
/// Returns how many items that was.
pub async fn finish_shopping(pool: &SqlitePool, user_id: &str, kit_id: &str) -> Result<usize, String> {
    let mut n = 0usize;
    for item in list_items(pool, user_id, kit_id).await {
        if item.cart_since.is_some() { set_state(pool, item.id, "bought").await?; n += 1; }
    }
    Ok(n)
}

/// The ✕ on a row under "Taken off the list": the item goes for good, on every device
/// (Matt, 2026-12-06: the rows had Put back and no way to clear one).
pub async fn forget_item(pool: &SqlitePool, memory_id: i32) -> Result<(), String> {
    let raw: Option<String> = sqlx::query_scalar("SELECT tags FROM memories WHERE id = ?").bind(memory_id)
        .fetch_optional(pool).await.map_err(|e| e.to_string())?;
    let Some(raw) = raw else { return Ok(()) };
    if !parse_tags(&raw).iter().any(|t| t.starts_with("kit:")) { return Err("not a kit item".into()); }
    delete_rows(pool, &[memory_id]).await.map(|_| ())
}

/// "Forget everything from this kit": every memory in its namespace, on every device.
pub async fn forget(pool: &SqlitePool, user_id: &str, kit_id: &str) -> Result<usize, String> {
    let Some(kit) = get(kit_id) else { return Err("unknown kit".into()) };
    let ids: Vec<i32> = sqlx::query_scalar("SELECT id FROM memories WHERE user_id = ? AND namespace = ?")
        .bind(user_id).bind(&kit.namespace).fetch_all(pool).await.map_err(|e| e.to_string())?;
    let n = delete_rows(pool, &ids).await?;
    // The answers go too, on every device: a local write left this device with no tick
    // lists while the others, and its own sync row, kept them (desktop, 2026-12-04).
    put_shared_setting(pool, &answers_key(kit_id), "{}").await?;
    println!("[Kits] {}: forgot {} memories", kit.id, n);
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_snap_in_belongs_to_a_family_and_no_kit_does() {
        for kit in all() {
            if kit.kind == "snapin" { assert!(kit.family == "personal" || kit.family == "professional", "{}", kit.id); }
            else { assert!(kit.family.is_empty(), "{}", kit.id); }
        }
    }

    async fn pool() -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        for m in sqlx::migrate!("./migrations").iter() {
            if m.migration_type.is_down_migration() { continue; }
            sqlx::raw_sql(&m.sql).execute(&pool).await.unwrap_or_else(|e| panic!("migration {} failed: {}", m.version, e));
        }
        pool
    }

    #[tokio::test]
    async fn the_to_do_list_is_on_from_the_start_and_tasks_are_found_by_their_words() {
        let pool = pool().await;
        // Nobody has touched a switch: To-do is on, nothing else is; off stays off.
        assert_eq!(enabled_kits(&pool).await.iter().map(|k| k.id.as_str()).collect::<Vec<_>>(), vec!["todo"]);
        let act = |verb: &str, item: &str| KitAction { kit: "todo".into(), verb: verb.into(), fields: vec![item.into()] };
        apply_actions(&pool, "u", &[act("add", "call the dentist"), act("add", "renew my passport"), act("add", "call the plumber")], None).await;
        let needed = |items: Vec<KitItem>| -> Vec<String> { let mut v: Vec<String> = items.into_iter().filter(|i| i.state == "needed").map(|i| i.name).collect(); v.sort(); v };
        assert_eq!(needed(list_items(&pool, "u", "todo").await), vec!["Call the dentist", "Call the plumber", "Renew my passport"]);
        let block = prompt_block(&pool, "u", "what do I have to do?").await.unwrap();
        assert!(block.starts_with("To-do kit is on.") && block.contains("On the list now: Call the dentist; Renew my passport; Call the plumber."), "{}", block);
        // The instructions go only with a message that could be about a task.
        for yes in ["add book a haircut to my to-do list", "remind me to pay the rent", "I called the dentist", "the passport is done", "what do I have to do today", "don't let me forget to water the plants", "put that on my list"] {
            assert!(prompt_block(&pool, "u", yes).await.is_some(), "{yes}");
        }
        for no in ["what time is it", "I had milk with breakfast", "we're out of coffee", "tell me about the Roman empire", "how was your day"] {
            assert!(prompt_block(&pool, "u", no).await.is_none(), "{no}");
        }
        // A question about the list changes nothing, whatever lines the model wrote; the app reads the list.
        let mut wrote = vec![act("add", "renew my passport"), act("done", "call the dentist"), KitAction { kit: "grocery".into(), verb: "add".into(), fields: vec!["milk".into()] }];
        assert!(drop_todo_lines_on_a_question("what's on my to-do list", &mut wrote));
        assert_eq!(wrote.iter().map(|a| a.kit.as_str()).collect::<Vec<_>>(), vec!["grocery"]);
        let mut wrote = vec![act("done", "call the dentist")];
        assert!(drop_todo_lines_on_a_question("what's on my list", &mut wrote) && wrote.is_empty());
        let mut wrote = vec![act("done", "call the dentist")];
        assert!(!drop_todo_lines_on_a_question("I called the dentist", &mut wrote) && wrote.len() == 1);
        assert!(asks_about_todo("What do I have to do today?") && asks_about_todo("anything on my to-do list") && asks_about_todo("read me my tasks") && asks_about_todo("whats on my todo list"));
        assert!(!asks_about_todo("add milk to my to-do list") && !asks_about_todo("can you remind me to call the dentist?") && !asks_about_todo("I finished the task") && !asks_about_todo("what time is it"));
        // The model is not asked for these, so the test is narrow: a question that only holds the words goes to the model.
        assert!(!asks_about_todo("What do I have to do to renew my passport?") && !asks_about_todo("how do I use the to-do list?") && !asks_about_todo("what's on my list") && !asks_about_todo("what should I do about the plumber"));
        assert_eq!(todo_reading(&list_items(&pool, "u", "todo").await), "3 things on your to-do list: Call the plumber; Renew my passport; Call the dentist.");
        assert_eq!(todo_reading(&[]), "Your to-do list is empty.");
        // Done by other words, when one task fits; "call" fits two, so nothing is ticked.
        apply_actions(&pool, "u", &[act("done", "the passport")], None).await;
        assert_eq!(needed(list_items(&pool, "u", "todo").await), vec!["Call the dentist", "Call the plumber"]);
        apply_actions(&pool, "u", &[act("done", "call")], None).await;
        assert_eq!(needed(list_items(&pool, "u", "todo").await).len(), 2);
        // The longer way of saying a task finds it too, and a removal is said back.
        let gone = apply_actions(&pool, "u", &[act("remove", "call the plumber about the sink")], None).await;
        assert_eq!(gone.removed, vec!["call the plumber about the sink"]);
        assert_eq!(needed(list_items(&pool, "u", "todo").await), vec!["Call the dentist"]);
        // A task done once and added again is on the list again.
        apply_actions(&pool, "u", &[act("add", "renew my passport")], None).await;
        assert_eq!(needed(list_items(&pool, "u", "todo").await), vec!["Call the dentist", "Renew my passport"]);
        // A grocery list keeps the exact name: "milk" does not tick "almond milk".
        set_enabled(&pool, "grocery", true).await.unwrap();
        let g = |verb: &str, item: &str| KitAction { kit: "grocery".into(), verb: verb.into(), fields: vec![item.into()] };
        apply_actions(&pool, "u", &[g("add", "almond milk"), g("bought", "milk")], None).await;
        assert_eq!(needed(list_items(&pool, "u", "grocery").await), vec!["Almond milk"]);
        // Switched off, it is off, and its instructions leave the prompt.
        set_enabled(&pool, "todo", false).await.unwrap();
        assert!(!is_enabled(&pool, "todo").await);
        assert!(!prompt_block(&pool, "u", "add fix the gate to my to-do list").await.unwrap().contains("To-do kit"));
    }

    #[tokio::test]
    async fn the_two_forms_of_the_kit_rows_rule_agree() {
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::query("CREATE TABLE memories (namespace TEXT, source_type TEXT)").execute(&pool).await.unwrap();
        let rows = [("diet", Some("kit")), ("scanner", Some("kit")), ("kitchen", Some("kit")), ("kitchen", Some("conversation")), ("diet", Some("manual")), ("diet", None), ("grocery", Some("kit")), ("personal", Some("conversation")), ("personal", None)];
        for (n, s) in rows { sqlx::query("INSERT INTO memories VALUES (?, ?)").bind(n).bind(s).execute(&pool).await.unwrap(); }
        let shown: Vec<(String, Option<String>)> = sqlx::query_as(&format!("SELECT namespace, source_type FROM memories WHERE {}", SHOWN_AS_MEMORY)).fetch_all(&pool).await.unwrap();
        let by_fn: Vec<(String, Option<String>)> = rows.iter().filter(|(n, s)| shown_as_memory(n, *s)).map(|(n, s)| (n.to_string(), s.map(str::to_string))).collect();
        assert_eq!(shown, by_fn);
        assert_eq!(shown.len(), 6, "the food log's rows, the scanner's remembered names and the Kitchen kit's dishes stay out; Grocery items and a memory about the kitchen are shown");
    }

    #[test]
    fn what_a_message_says_we_are_out_of() {
        let o = |m: &str| out_of(m);
        assert_eq!(o("we're out of chicken"), vec!["chicken"]);
        assert_eq!(o("Hey, we are out of the milk and eggs again."), vec!["milk", "eggs"]);
        assert_eq!(o("I'm all out of olive oil, so pick some up"), vec!["olive oil"]);
        assert_eq!(o("we ran out of coffee today"), vec!["coffee"]);
        assert_eq!(o("We\u{2019}re out of dish soap"), vec!["dish soap"]);
        for no in ["are we out of milk?", "we're not out of milk", "we are not out of eggs", "I'm out of time", "take the trash out of the kitchen", "we're out of town this week", "I had two eggs"] {
            assert!(o(no).is_empty(), "{}", no);
        }
        // Food that went bad or was thrown out is gone from the kitchen too.
        assert_eq!(gone_bad("the chicken went bad"), vec!["chicken"]);
        assert_eq!(gone_bad("I was wrong, the chicken is bad."), vec!["chicken"]);
        assert_eq!(gone_bad("Our milk has spoiled"), vec!["milk"]);
        assert_eq!(gone_bad("I threw out the lettuce because it was slimy"), vec!["lettuce"]);
        assert_eq!(gone_bad("had to toss the ground beef"), vec!["ground beef"]);
        assert_eq!(gone_bad("the eggs expired and I threw the bacon away"), vec!["eggs", "bacon"]);
        for no in ["is the chicken bad?", "the chicken is not bad", "the weather is bad", "I threw out my back", "sugar is bad for you", "that movie was bad", "the chicken was good", "my day went bad"] {
            assert!(gone_bad(no).is_empty(), "{}", no);
        }
        let mut gone = Vec::new();
        assert_eq!(add_missed_out_of("I was wrong, the chicken is bad", &mut gone), vec!["chicken"]);
        assert_eq!((gone[0].kit.as_str(), gone[0].verb.as_str()), ("grocery", "add"));
        // A line the model wrote for the item is left alone; one it missed is added.
        let line = |kit: &str, item: &str| KitAction { kit: kit.into(), verb: "add".into(), fields: vec![item.into()] };
        let mut a = vec![line("grocery", "Eggs")];
        assert_eq!(add_missed_out_of("we're out of milk and eggs", &mut a), vec!["milk"]);
        assert_eq!(a.len(), 2);
        let mut none = vec![];
        assert_eq!(add_missed_out_of("we're out of chicken", &mut none), vec!["chicken"]);
        assert_eq!(describe(&none), "Added chicken.");
        let mut k = vec![line("kitchen", "chicken")];
        assert!(add_missed_out_of("we're out of chicken", &mut k).is_empty());
    }

    #[test]
    fn a_paid_kit_is_free_for_seven_days_then_needs_its_code() {
        let day = |d: &str| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap();
        let today = day("2027-02-10");
        // Free kits and the beta: no days are counted.
        assert_eq!(access_from(false, false, true, None, today), (Access::Free, 0));
        assert_eq!(access_from(true, false, false, Some(day("2026-01-01")), today), (Access::Beta, 0));
        // Store live: seven days from the first switch-on, the first day included.
        assert_eq!(access_from(true, false, true, None, today), (Access::Trial, 7));
        assert_eq!(access_from(true, false, true, Some(today), today), (Access::Trial, 7));
        assert_eq!(access_from(true, false, true, Some(day("2027-02-04")), today), (Access::Trial, 1));
        assert_eq!(access_from(true, false, true, Some(day("2027-02-03")), today), (Access::Ended, 0));
        // A clock set back does not buy more than seven days; a code ends the counting.
        assert_eq!(access_from(true, false, true, Some(day("2027-03-01")), today), (Access::Trial, 7));
        assert_eq!(access_from(true, true, true, Some(day("2026-01-01")), today), (Access::Owned, 0));
        assert!(is_kit_setting("kit_diet_trial") && is_kit_setting("kit_kitchen_unlocked") && !is_kit_setting("kit_diet_other"));
        assert_eq!(get("diet").unwrap().kind, "snapin");
        assert_eq!(get("kitchen").unwrap().kind, "");
    }

    #[test]
    fn the_shipped_kits_parse() {
        let ids: Vec<&str> = all().iter().map(|k| k.id.as_str()).collect();
        assert_eq!(ids, vec!["todo", "grocery", "kitchen", "diet", "scanner"]);
        // To-do: free, on from the start, a list with no sections, and the only kit that starts on.
        let t = get("todo").unwrap();
        assert!(!t.paid && t.starts_on && t.loose_match && t.sections.is_empty() && t.actions.is_some() && t.prompts.iter().any(|p| p.action.as_deref() == Some("open_todo")));
        assert_eq!(all().iter().filter(|k| k.starts_on).count(), 1);
        // Scanner: paid once, a window and no part in the conversation, and Diet brings it.
        let sc = get("scanner").unwrap();
        assert!(sc.paid && !sc.price.is_empty() && sc.instructions.is_empty() && sc.actions.is_none() && sc.prompts.iter().any(|p| p.action.as_deref() == Some("open_scan")));
        assert_eq!(brought_by("scanner").iter().map(|k| k.id.as_str()).collect::<Vec<_>>(), vec!["diet"]);
        assert!(!get("diet").unwrap().bonus.is_empty() && brought_by("diet").is_empty());
        for k in all().iter().filter(|k| k.paid) { assert!(!k.price.is_empty(), "{} is paid and says no price", k.id); }
        let d = get("diet").unwrap();
        assert!(d.paid && d.actions.is_some() && d.prompts.iter().any(|p| p.action.as_deref() == Some("open_diet")));
        // The Diet block carries goals and the day, not a list, and says nothing of an empty list.
        let mut answers = serde_json::Map::new();
        answers.insert("kcal".into(), serde_json::json!("2500")); answers.insert("carbs".into(), serde_json::json!("25"));
        let block = kit_block(d, &answers, &[]);
        assert!(block.contains("Daily goals: 2,500 kcal, at most 25 g carbs.") && block.contains("nothing logged yet") && block.contains("[kit:diet log | oatmeal | 1 cup | breakfast | today]"), "{}", block);
        assert!(!block.contains("The list is empty"), "{}", block);
        assert_eq!(describe(&[KitAction { kit: "diet".into(), verb: "add".into(), fields: vec!["eggs".into()] }]), "", "the app says what the food log took, with its numbers");
        let g = get("grocery").unwrap();
        assert!(g.actions.is_some() && !g.sections.is_empty() && g.prompts.iter().any(|p| p.action.as_deref() == Some("open_list")));
        assert!(get("kitchen").unwrap().actions.is_none());
    }

    #[test]
    fn action_lines_are_taken_off_the_reply() {
        let mut reply = "Added milk and bananas.\n\n[kit:grocery add | milk | dairy | 1 gallon]\n**[kit:grocery add | bananas | produce]**\n".to_string();
        let acts = take_actions(&mut reply);
        assert_eq!(reply, "Added milk and bananas.");
        assert_eq!(acts.len(), 2);
        assert_eq!(acts[0], KitAction { kit: "grocery".into(), verb: "add".into(), fields: vec!["milk".into(), "dairy".into(), "1 gallon".into()] });
        assert_eq!(acts[1].fields, vec!["bananas".to_string(), "produce".to_string()]);
    }

    #[test]
    fn the_block_sits_before_the_question_label() {
        let p = "System text.\n\nUSER'S QUESTION: hi\n\nYOUR RESPONSE:";
        let out = place_block(p, "KIT");
        assert_eq!(out, "System text.\n\nKIT\n\nUSER'S QUESTION: hi\n\nYOUR RESPONSE:");
        assert_eq!(place_block("no label", "KIT"), "no label\n\nKIT");
    }

    #[test]
    fn a_reply_of_only_lines_gets_a_sentence() {
        let mut reply = "[kit:grocery add | bread | bakery]\n[kit:grocery add | chicken thighs | meat and fish]\n[kit:grocery bought | milk]".to_string();
        let acts = take_actions(&mut reply);
        assert_eq!(reply, "");
        assert_eq!(describe(&acts), "Added bread and chicken thighs. Ticked off milk.");
    }

    #[test]
    fn a_reply_without_actions_is_untouched() {
        let mut reply = "Nothing on the list yet. [kit] is not an action, nor is [kit:].".to_string();
        let before = reply.clone();
        assert!(take_actions(&mut reply).is_empty());
        assert_eq!(reply, before);
    }

    #[test]
    fn sections_are_normalised_to_the_kits_names() {
        let g = get("grocery").unwrap();
        assert_eq!(normalise_section(g, Some("Dairy")), "dairy");
        assert_eq!(normalise_section(g, Some("meat")), "meat and fish");
        assert_eq!(normalise_section(g, Some("cleaning")), "other");
        assert_eq!(normalise_section(g, None), "other");
    }

    #[test]
    fn state_tags_keep_the_buying_history() {
        let mut tags = vec!["kit:grocery".to_string(), "needed".to_string(), "section:dairy".to_string()];
        set_state_tags(&mut tags, "bought");
        assert!(tags.contains(&"bought".to_string()) && !tags.contains(&"needed".to_string()));
        assert_eq!(tag_value(&tags, "bought_count:"), Some("1"));
        assert!(tag_value(&tags, "last_bought:").is_some());
        set_state_tags(&mut tags, "needed");
        set_state_tags(&mut tags, "bought");
        assert_eq!(tag_value(&tags, "bought_count:"), Some("2"));
        let item = item_from_row(1, Some("Milk".into()), &tags, "now".into(), None);
        assert_eq!((item.state.as_str(), item.section.as_str(), item.bought_count), ("bought", "dairy", 2));
    }

    #[test]
    fn an_item_in_the_cart_is_still_needed_until_shopping_is_done() {
        let mut tags = vec!["kit:grocery".to_string(), "needed".to_string(), "section:dairy".to_string()];
        set_state_tags(&mut tags, "cart");
        let item = item_from_row(1, Some("milk".into()), &tags, String::new(), None);
        assert_eq!(item.state, "needed");
        assert_eq!(item.cart_since, Some(chrono::Local::now().format("%Y-%m-%d").to_string()));
        assert_eq!(item.bought_count, 0);
        // Unticked in the cart: back on the list, no trace of the cart.
        set_state_tags(&mut tags, "needed");
        assert_eq!(item_from_row(1, Some("milk".into()), &tags, String::new(), None).cart_since, None);
        // Done shopping: bought, counted once, out of the cart.
        set_state_tags(&mut tags, "cart");
        set_state_tags(&mut tags, "bought");
        let item = item_from_row(1, Some("milk".into()), &tags, String::new(), None);
        assert_eq!((item.state.as_str(), item.bought_count, item.cart_since.clone()), ("bought", 1, None));
        assert!(!tags.iter().any(|t| t.starts_with("cart:")));
        // A cart tag left on a bought row by a device on an older build is not a cart.
        tags.push("cart:2026-12-01".to_string());
        assert_eq!(item_from_row(1, Some("milk".into()), &tags, String::new(), None).cart_since, None);
    }

    #[test]
    fn a_removed_item_keeps_its_row_and_can_come_back() {
        // KI-114: "I had milk with breakfast" removed milk; the row stays, put back restores it with its history.
        let mut tags = vec!["kit:grocery".to_string(), "bought".to_string(), "section:dairy".to_string(), "bought_count:3".to_string()];
        set_state_tags(&mut tags, "removed");
        let item = item_from_row(1, Some("Milk".into()), &tags, "now".into(), None);
        assert_eq!(item.state, "removed");
        assert!(!tags.contains(&"bought".to_string()) && !tags.contains(&"needed".to_string()));
        set_state_tags(&mut tags, "needed");
        let item = item_from_row(1, Some("Milk".into()), &tags, "now".into(), None);
        assert_eq!((item.state.as_str(), item.bought_count), ("needed", 3));
        assert_eq!(tags.iter().filter(|t| *t == "removed").count(), 0);
    }

    #[test]
    fn a_removal_is_said_back_with_the_way_to_undo_it() {
        assert_eq!(removal_note(&[]), None);
        assert_eq!(removal_note(&["Milk".into()]).unwrap(), "Taken off the list: milk. If that's wrong, say \"put milk back\".");
        assert_eq!(removal_note(&["Milk".into(), "Eggs".into()]).unwrap(), "Taken off the list: milk and eggs. If that's wrong, say which to put back.");
        // describe() leaves removals to the note, so a reply never says a removal twice.
        let mut reply = "[kit:grocery remove | milk]".to_string();
        let acts = take_actions(&mut reply);
        assert_eq!(describe(&acts), "");
    }
}
