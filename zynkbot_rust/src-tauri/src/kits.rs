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
use std::collections::HashMap;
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
    /// The kit's symbol in the app's icon set (components/Icon.jsx), 2026-12-07; the emoji in `icon` is the fallback.
    #[serde(default)] pub lucide: String,
    pub tagline: String,
    /// A one-time purchase on containai.ai (the Kitchen kit, Matt, 2026-12-03): the kit
    /// stays off until a purchase code is entered on the Kits page, or while the kit store
    /// is not live yet (KIT_STORE_LIVE), when it is free for the beta.
    #[serde(default)] pub paid: bool,
    /// What it costs, as the page that describes it before buying says it ("$5, one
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
    /// The kit's items can carry how many to get: "2 Powerade zero" typed or said is the
    /// item "Powerade zero" with the amount 2 (split_count, 2026-12-07).
    #[serde(default, skip_serializing)] pub counts: bool,
    /// Where the kit files a thing by its name: section, then the words that belong there
    /// (filed_section, 2026-12-07). The app's own table, used before the model's guess.
    #[serde(default, skip_serializing)] pub filing: HashMap<String, Vec<String>>,
    /// When the kit's instructions are sent (route_kits, 2026-12-07). A kit without one is
    /// sent with every message, as all were before.
    #[serde(default, skip_serializing)] pub route: Option<Route>,
    /// What the kit keeps and the request the app carries out for it (Commands, 2026-12-25).
    #[serde(default, skip_serializing)] pub commands: Option<Commands>,
}

/// What a message has to do to get a kit's instructions (Matt, 2026-12-07: "Is it possible
/// to only send the relevant prompt from each kit?", then "extend the routing ... to
/// grocery, kitchen, and diet. And any snippets or kits in the future"). Data, like the rest
/// of a kit: a new kit brings its own.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Route {
    /// Words and phrases; one at the start of a word of the message sends the kit
    /// ("calorie" is found in "calories").
    #[serde(default)] pub words: Vec<String>,
    /// Sentences of the kind the kit is for. A message close to one of them in meaning, by
    /// the sentence model that already runs for memory search, sends the kit. This is what
    /// catches the wording nobody listed ("there's no bread left").
    #[serde(default)] pub like: Vec<String>,
    /// Kits that come along whenever this one is sent: the Kitchen kit's instructions
    /// speak of the Grocery kit's change lines.
    #[serde(default)] pub with: Vec<String>,
}

/// What a kit brings to the conversation while kits by plain sentences are set aside
/// (by_sentence_on, 2026-12-25): what it keeps, by the name a model is told (guard), and the
/// request the app itself carries out for it, in a person's words. Data, like the rest of a
/// kit (Matt, 2026-12-24: "as you purchase a new kit or snap-in, you gain access to new
/// commands"). The reading of each request is code: todo_asked and asks_about_todo for the
/// To-do list, grocery_asked and asks_about_grocery for the Grocery list.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Commands {
    /// What the kit keeps: "grocery list", "food log".
    #[serde(default)] pub keeps: String,
    /// The request a model is told of, as the way to change what the kit keeps from the
    /// conversation: "add ... to the grocery list". Empty for a kit whose changes are all
    /// made in its window.
    #[serde(default)] pub say: Vec<String>,
}

const KIT_FILES: &[&str] = &[
    include_str!("../kits/todo.json"),
    include_str!("../kits/grocery.json"),
    include_str!("../kits/kitchen.json"),
    include_str!("../kits/diet.json"),
    include_str!("../kits/scanner.json"),
];

/// Kits that do not exist yet, shown greyed so the shape of the idea is visible.
pub const FUTURE_KITS: &[(&str, &str)] = &[
    ("Calendar", "📅"), ("Medications", "💊"), ("Journal", "📓"), ("Gifts and Birthdays", "🎁"),
    ("Home Log", "🏠"), ("Pets", "🐾"), ("Garden", "🌱"), ("Workouts", "🏃"),
];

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

/// Switching a kit on switches on the kits that come with it: Diet brings the Scanner kit
/// (Matt, 2026-12-12: "we say the scanner kit comes with Diet", and it was nowhere, because
/// `includes` only decided who owns it). One that is on already, or that may not be
/// switched on, is left as it is. Switching the first kit off leaves the others alone.
/// Returns the ids that were switched on.
pub async fn bring_along(pool: &SqlitePool, kit: &Kit) -> Result<Vec<String>, String> {
    let mut brought = Vec::new();
    for id in &kit.includes {
        let Some(k) = get(id) else { continue };
        if switched_on(pool, id).await || !is_unlocked(pool, k).await { continue; }
        set_enabled(pool, id, true).await?;
        start_trial_if_due(pool, k).await?;
        brought.push(id.clone());
    }
    Ok(brought)
}

/// The Kitchen kit's example recipe (recipes::EXAMPLE_NAME), put among the person's recipes
/// once: the first time the Kitchen window lists them. The mark that it was done travels to
/// the person's other devices like the kit's switch, so a second device does not add it
/// again, and removing the recipe does not bring it back. True when it was added now.
pub async fn example_recipe_once(pool: &SqlitePool, user_id: &str) -> bool {
    const KEY: &str = "kit_kitchen_example";
    if setting(pool, KEY).await.is_some() || !is_enabled(pool, "kitchen").await { return false; }
    if put_shared_setting(pool, KEY, "1").await.is_err() { return false; }
    matches!(crate::recipes::add(pool, user_id, crate::recipes::EXAMPLE_NAME, crate::recipes::EXAMPLE_TEXT).await, Ok((_, crate::recipes::How::New)))
}

/// A kit's on/off switch and its answers are the same on every one of the user's
/// devices (Matt, 2026-11-28: the list made on the Pixel was nowhere on the OnePlus,
/// because the kit was off there). They ride the outbox's key channel: the row goes
/// into sync_secrets, whose trigger queues it, and the receiver's apply_secret writes
/// a `kit_` name to app_settings instead of the .env file.
pub(crate) async fn put_shared_setting(pool: &SqlitePool, key: &str, value: &str) -> Result<(), String> {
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
/// `kit_<id>_answers`, `kit_<id>_unlocked` and `kit_<id>_trial`; the Kitchen kit's mark that
/// its example recipe was added, and the days its fridge and freezer things came in
/// (`kit_kitchen_since`, kitchen_since.rs). A build that does not know an ending leaves such
/// a setting alone when a paired device sends it.
pub fn is_kit_setting(name: &str) -> bool {
    name.starts_with("kit_") && ["_enabled", "_answers", "_unlocked", "_trial", "_example", "_since"].iter().any(|s| name.ends_with(s))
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
    put_shared_setting(pool, &answers_key(id), &serde_json::Value::Object(answers.clone()).to_string()).await?;
    // The Kitchen kit's fridge and freezer: a thing new to its list gets today as the day it
    // came in, whoever wrote the list (kitchen_since.rs).
    if id == "kitchen" { crate::kitchen_since::stamp(pool).await; }
    Ok(())
}

pub async fn enabled_kits(pool: &SqlitePool) -> Vec<&'static Kit> {
    let mut out = Vec::new();
    for k in all() { if is_enabled(pool, &k.id).await { out.push(k); } }
    out
}

// ── kits by plain sentences, set aside ───────────────────────────────────────
// Until 2026-12-24 a kit worked by plain sentences in the conversation: the app judged which
// kits a message could be for (route_kits, below), put their instructions and lists in front
// of the message, and applied the lines the model wrote back. Matt, 2026-12-24: "what you're
// doing is adding kits and instructions to the prompt and then telling the large language
// model to ignore them if they're not relevant. Obviously, especially as we add more kits,
// this is not going to work", and: "we need to ... separate regular usage of your Zynkbot
// for your day-to-day activities and memories of you from when maybe kit-specific actions
// are required." His phone's log of that evening: the To-do, Grocery and Kitchen kits went
// with each of his eight messages between 7:17 and 10:30 PM, a general-knowledge question
// among them, with 8,653 characters where the size was read. What let them in was built
// never to miss a request: a word of the message was a word of a task on his list (19 times
// that day for the To-do kit), one of his two messages before had been a kit's (14 times for
// the To-do kit, 11 for the Grocery kit), or the message was a little like a kit's example
// sentences. Each of these lets in more the longer the lists and the more kits there are.
//
// So, on his word ("Build commands only", 2026-12-25): in the conversation a kit acts only on
// the fixed requests the app reads itself, typed as they stand or spoken after the wake word
// ("the voice commands are the secondary functionality ... The primary thing is that the app
// works through typed instructions"). Everything else is done in the kit's own window. No
// kit's text goes to a model with a conversation message, except with a sentence that the
// kit's own window sends by a button (own_window_kits); a model that answers is told instead
// that what the kits keep is the app's (guard).
//
// Nothing of the path by plain sentences is taken out. It stands behind this one switch and
// its tests run with the switch on (Matt, 2026-12-25: "We did a lot of good work on trying to
// get the kits and snap-ins to work with voice. I don't necessarily want to just throw all of
// that out because we almost had it working ... keep that work as a potential path forward
// after version 1"). Switched on, the app picks kits and applies a model's lines as it did up
// to commit 2a89b56.

/// Do kits work by plain sentences in the conversation? Not in the app, since 2026-12-25.
pub const BY_SENTENCE_IN_APP: bool = false;

#[cfg(test)]
thread_local! { static BY_SENTENCE_IN_THIS_TEST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) }; }

/// Whether kits work by plain sentences: BY_SENTENCE_IN_APP, or in a test what the test chose.
pub fn by_sentence_on() -> bool {
    #[cfg(test)]
    { if let Some(on) = BY_SENTENCE_IN_THIS_TEST.with(|c| c.get()) { return on; } }
    BY_SENTENCE_IN_APP
}

/// What `by_sentence_in_this_test` gives back: the choice lasts until this is dropped.
#[cfg(test)]
pub struct BySentence(Option<bool>);
#[cfg(test)]
impl Drop for BySentence { fn drop(&mut self) { BY_SENTENCE_IN_THIS_TEST.with(|c| c.set(self.0)); } }

/// For a test of the path that is set aside (or of the app without it): kits by plain
/// sentences on or off on this test's thread, for as long as the value returned is held.
#[cfg(test)]
pub fn by_sentence_in_this_test(on: bool) -> BySentence { BySentence(BY_SENTENCE_IN_THIS_TEST.with(|c| c.replace(Some(on)))) }

/// Why a kit goes with a sentence of its own window.
pub const OWN_WINDOW: &str = "a sentence its own window sends";

/// Is this a sentence that the kit's own window sends by a button? The Kitchen's question
/// what to make and "Something else" after it (dinner_ideas.rs), its Meal prep sentence and
/// the short choice that follows it (prep.rs), and its plan for the week while that is in
/// the app (meals.rs). The app knows these sentences as its own: nothing is judged.
fn own_sentence(kit: &Kit, message: &str, earlier: &[String]) -> bool {
    kit.id == "kitchen" && (crate::dinner_ideas::asks_what_to_make(message) || crate::dinner_ideas::follows_a_dinner_question(message, earlier)
        || crate::prep::note(message, earlier).is_some() || (crate::meals::week_plan_on() && crate::meals::plan_asked(message)))
}

/// The kits whose text goes with a message while kits by plain sentences are set aside: the
/// kit whose own window sent the sentence, and the kits that come along with it.
pub fn own_window_kits(kits: &[&Kit], message: &str, earlier: &[String]) -> Vec<(String, String)> {
    with_those_brought(kits, kits.iter().map(|k| own_sentence(k, message, earlier).then(|| OWN_WINDOW.to_string())).collect())
}

/// The order in which a model is told what the kits keep: the order of the measured wording.
const TOLD_IN: [&str; 4] = ["grocery", "todo", "kitchen", "diet"];

fn in_words(things: &[String]) -> String {
    match things.len() { 0 => String::new(), 1 => things[0].clone(), n => format!("{} and {}", things[..n - 1].join(", "), things[n - 1]) }
}

/// What a model is told while kits are on and none of their text goes with the message: what
/// the kits keep is the app's, so it must not say that it changed any of it, and it says how
/// the change is made instead. `on`: the kits that are switched on. None when none of them
/// keeps anything.
///
/// Measured 2026-12-24 and 25 with a made-up conversation that shows earlier list replies
/// ("Added milk to your grocery list.") and with no kit's text (labs/reply_bench/
/// cases_guard.json, two replies a case). Without this text the Claude model of Matt's phone
/// said it had added, checked off or logged something that it had not in 8 replies of 8; with
/// it, in none of 8, and in none of 24 on the models of the three other companies. An ordinary
/// question was answered as before in 8 replies of 8. The wording measured is the one below
/// with all four kits on (labs/reply_bench/swaps_guard.json; a test keeps the two the same).
/// Not right yet: two replies of one model put the kitchen and the food log in one window,
/// one reply of another made up a request that does not exist ("log ... for lunch"), and the
/// food log's window is called Diet, which the text does not say.
pub fn guard(on: &[&Kit]) -> Option<String> {
    let mut held: Vec<(usize, &Commands)> = on.iter().filter_map(|k| {
        let c = k.commands.as_ref().filter(|c| !c.keeps.trim().is_empty())?;
        Some((TOLD_IN.iter().position(|id| *id == k.id).unwrap_or(TOLD_IN.len()), c))
    }).collect();
    // A kit that is not among the four measured keeps its place after them.
    held.sort_by_key(|(place, _)| *place);
    let held: Vec<&Commands> = held.into_iter().map(|(_, c)| c).collect();
    if held.is_empty() { return None; }
    let one = held.len() == 1;
    let keeps = in_words(&held.iter().map(|c| c.keeps.trim().to_string()).collect::<Vec<_>>());
    let say: Vec<String> = held.iter().flat_map(|c| c.say.iter().map(|s| format!("\"{}\"", s.trim()))).collect();
    let how = match say.len() {
        0 => "in its own window under Kits & snap-ins".to_string(),
        1 => format!("{} works as a typed or spoken request, and everything else is done in that list's own window under Kits & snap-ins", say[0]),
        _ => format!("{} work as typed or spoken requests, and everything else is done in that list's own window under Kits & snap-ins", in_words(&say)),
    };
    Some(format!("The user's {keeps} {are} kept by the app. You cannot see or change {them} in this conversation, so never say that you added, removed, checked off or logged something, whatever earlier replies in the conversation look like. When a message asks for such a change, or tells you something that belongs on {one_of}, say in one short sentence that you cannot do that from here and how it is done: {how}.",
        are = if one { "is" } else { "are" }, them = if one { "it" } else { "them" }, one_of = if one { "it" } else { "one of them" }))
}

// ── the prompt block ─────────────────────────────────────────────────────────

/// How long a bought grocery item counts as in the kitchen (the Kitchen kit's pantry).
pub const PANTRY_DAYS: i64 = 14;

/// What goes in front of the prompt while kits are on: each kit's instructions, what the
/// user answered when switching it on, the items it currently holds, and the action
/// lines the model is asked to end with. None when no kit is on.
/// `message`: the person's words, by which the Kitchen kit's dishes are chosen (meals::line).
pub async fn prompt_block(pool: &SqlitePool, user_id: &str, message: &str, earlier: &[String]) -> Option<String> {
    prompt_block_for(pool, user_id, message, earlier, false).await
}

/// The same, told which kind of model will read it. `cloud`: a cloud model gets a saved
/// recipe whole and the way to hand over recipes to keep (recipes.rs, 2026-12-09); the
/// phone's own model gets neither the long text nor the extra instruction.
pub async fn prompt_block_for(pool: &SqlitePool, user_id: &str, message: &str, earlier: &[String], cloud: bool) -> Option<String> {
    let routed = route_for(pool, user_id, message, earlier).await?;
    block_of(pool, user_id, message, earlier, cloud, &routed).await
}

/// The kits a message could be for, found before any of their text is put together.
pub struct Routed {
    on: Vec<&'static Kit>,
    /// The kits to send, each with why (route_kits).
    pub sent: Vec<(String, String)>,
    names: HashMap<String, Vec<String>>,
    /// Where each thing on the grocery list stands, by its name in small letters (grocery_standing).
    standing: HashMap<String, &'static str>,
    ms: u128,
    /// For a model on the device, when one kit was kept of several: those left out, and how
    /// the one was chosen.
    narrowed: Option<(Vec<String>, String)>,
}

impl Routed {
    /// The ids of the kits to send.
    pub fn ids(&self) -> Vec<String> { self.sent.iter().map(|(id, _)| id.clone()).collect() }

    /// For a model on the device: one kit at most (one_kit_start). What the app can settle
    /// itself it settles here; Some(question) when the model is to be asked which kit,
    /// and its reply then goes to `answered`.
    pub fn one_kit(&mut self, message: &str, earlier: &[String]) -> Option<String> {
        match one_kit_start(&self.on, &self.sent, message, earlier, &self.names, &self.standing) {
            OneKit::Settled(kept, how) => { if let Some(how) = how { self.keep(kept, how); } None }
            OneKit::Ask(question) => Some(question),
        }
    }

    /// The model's reply to the question of `one_kit`; None when no reply came.
    pub fn answered(&mut self, message: &str, earlier: &[String], reply: Option<&str>, seconds: f32) {
        let like = |kit: &Kit, m: &str| if m == message { like_score(kit, m) } else { like_score_if_held(kit, m) };
        let (kept, how) = one_kit_answered(&self.on, &self.sent, message, earlier, &self.names, &like, reply);
        self.keep(kept, format!("{how}, {seconds:.1} s"));
    }

    fn keep(&mut self, kept: Vec<(String, String)>, how: String) {
        let left: Vec<String> = self.sent.iter().filter(|(id, _)| !kept.iter().any(|(k, _)| k == id)).map(|(id, _)| id.clone()).collect();
        self.sent = kept;
        self.narrowed = Some((left, how));
    }
}

/// Which of the kits that are on this message could be for (route_kits). None when no kit
/// with anything to say to a model is on.
pub async fn route_for(pool: &SqlitePool, user_id: &str, message: &str, earlier: &[String]) -> Option<Routed> {
    let on: Vec<&'static Kit> = enabled_kits(pool).await.into_iter()
        // A kit with a window and nothing to say to the model (Scanner) is not in the prompt.
        .filter(|k| !k.instructions.trim().is_empty()).collect();
    if on.is_empty() { return None; }
    let started = std::time::Instant::now();
    let mut names: HashMap<String, Vec<String>> = HashMap::new();
    // Set aside (by_sentence_on): a kit goes only with a sentence its own window sends, and
    // what the kits hold is not read for a message that is none.
    let by_sentence = by_sentence_on();
    let sent = if by_sentence {
        for kit in &on { if kit.route.is_some() { names.insert(kit.id.clone(), route_names(pool, user_id, kit, message, earlier).await); } }
        route_kits(&on, message, earlier, &names, &|kit, m| if m == message { like_score(kit, m) } else { like_score_if_held(kit, m) })
    } else { own_window_kits(&on, message, earlier) };
    let mut standing: HashMap<String, &'static str> = HashMap::new();
    if (by_sentence || !sent.is_empty()) && on.iter().any(|k| k.id == "grocery") {
        for i in list_items(pool, user_id, "grocery").await { if let Some(how) = grocery_standing(&i.state, i.low, i.last_bought.as_deref()) { standing.insert(i.name.to_lowercase(), how); } }
    }
    Some(Routed { on, sent, names, standing, ms: started.elapsed().as_millis(), narrowed: None })
}

/// The text of the kits `routed` holds, for the prompt. None when there is none to send.
pub async fn block_of(pool: &SqlitePool, user_id: &str, message: &str, earlier: &[String], cloud: bool, routed: &Routed) -> Option<String> {
    let (on, sent) = (routed.on.clone(), &routed.sent);
    let left: &[String] = routed.narrowed.as_ref().map_or(&[], |(l, _)| l.as_slice());
    let not_sent: Vec<&str> = on.iter().filter(|k| !sent.iter().any(|(id, _)| id == &k.id) && !left.contains(&k.id)).map(|k| k.id.as_str()).collect();
    println!("[Kits] sent: {}; not sent: {} ({} ms)",
        if sent.is_empty() { "none".to_string() } else { sent.iter().map(|(id, why)| format!("{id} ({why})")).collect::<Vec<_>>().join(", ") },
        if not_sent.is_empty() { "none".to_string() } else { not_sent.join(", ") }, routed.ms);
    if let Some((left, how)) = &routed.narrowed {
        println!("[Kits] one kit at most for the model on this device: {}; left out: {}", how, if left.is_empty() { "none".to_string() } else { left.join(", ") });
    }
    let mut parts = Vec::new();
    // The Kitchen kit's recipe for a dish the message names, with the person's note as its
    // last line: last of all (recipes::note_for; meals::note_for for a note from before 2026-12-20).
    let mut last: Option<String> = None;
    for kit in on {
        if !sent.iter().any(|(id, _)| id == &kit.id) { continue; }
        let answers = answers(pool, &kit.id).await;
        // A kit with actions gets its own list; the Kitchen kit gets the grocery list's
        // items as its pantry (what was bought lately, what is out), 2026-12-03.
        // The Diet snap-in keeps a dated log, not a list: its block carries the goals and the
        // day so far instead (diet.rs, 2026-12-06).
        if kit.id == "diet" {
            parts.push(kit_block_with(kit, &answers, &[], Some(&crate::diet::status(pool, user_id).await)));
            continue;
        }
        let items = if kit.actions.is_some() { list_items(pool, user_id, &kit.id).await }
            else if kit.id == "kitchen" { list_items(pool, user_id, "grocery").await } else { Vec::new() };
        // The Meal prep button's message asks for dishes from what the kitchen holds: a thing in
        // the fridge or the freezer that waits for "Still there?" is not among it
        // (kitchen_since.rs). Any other message for the Kitchen kit is told the lists as they stand.
        let (answers, items) = if kit.id == "kitchen" && crate::prep::asked(message) {
            let (a, g, waiting) = crate::kitchen_since::for_suggesting(pool, &answers, &items).await;
            if waiting > 0 { println!("[Kits] kitchen: {} thing(s) wait for \"Still there?\" and are left out of the meal prep request", waiting); }
            (a, g)
        } else { (answers, items) };
        let mut block = kit_block(kit, &answers, &items);
        // The Kitchen kit's leftovers (meals.rs). Until 2026-12-20 the last eight dishes and
        // how each went were told here too.
        if kit.id == "kitchen" {
            let meals = crate::meals::list(pool, user_id).await;
            if let Some(l) = crate::meals::line(&meals) { block.push('\n'); block.push_str(&l); }
            // The week's dinners, and how to write a plan when one is asked for (2026-12-07).
            // Set aside for 1.0 (meals::WEEK_PLAN_IN_APP): the model is then told of no plan and asked for none.
            if crate::meals::week_plan_on() {
                if let Some(l) = crate::meals::plan_line(&crate::meals::week(pool, user_id).await) { block.push('\n'); block.push_str(&l); }
                if crate::meals::plan_asked(message) { block.push('\n'); block.push_str(&crate::meals::plan_instructions()); }
            }
            // The saved recipes by name, and the text of the one the message names (recipes.rs, 2026-12-09).
            let recipes = crate::recipes::list(pool, user_id).await;
            if let Some(l) = crate::recipes::line_for(&recipes, message, cloud) { block.push('\n'); block.push_str(&l); }
            // And for meal prep: what to do with the ask, and with the choice after it (prep.rs, 2026-12-18).
            // ("What can I make?" and "something else" after it do not come here: they are a
            // request of their own, dinner_ideas.rs, 2026-12-20.)
            let notes: Vec<String> = crate::meals::note_for(&meals, message).into_iter().chain(crate::recipes::note_for(&recipes, message, cloud))
                .chain(crate::prep::note(message, earlier).map(String::from)).collect();
            last = if notes.is_empty() { None } else { Some(notes.join("\n\n")) };
        }
        parts.push(block);
    }
    if parts.is_empty() { return None; }
    // How much each kit adds, in the order sent: on the phone's own model the kits' text was
    // three quarters of a prompt that took 89 seconds to read (Matt, OnePlus, 2026-12-18).
    println!("[Kits] sizes in characters: {}{}", parts.iter().map(|p| p.chars().count().to_string()).collect::<Vec<_>>().join(" + "),
        last.as_ref().map_or(String::new(), |l| format!(" + a note of {}", l.chars().count())));
    parts.extend(last);
    Some(parts.join("\n\n"))
}

/// The names a kit holds, for route_kits: the things on its list (Grocery, To-do), the
/// dishes made (Kitchen), the foods logged today (Diet). A message that says one of them is
/// for that kit. `message`, `earlier`: as prompt_block has them; the Kitchen kit's saved
/// recipes are among its names only when one of these says the recipe's name itself.
async fn route_names(pool: &SqlitePool, user_id: &str, kit: &Kit, message: &str, earlier: &[String]) -> Vec<String> {
    match kit.id.as_str() {
        "kitchen" => {
            // A dish made is named by any word of its name. A saved recipe is named by its
            // name as it is said (recipes::find): a recipe's name often comes from a reply's
            // heading, and "Quick", "Easy" or "Sunday" alone should not bring the kitchen
            // into a message (2026-12-09).
            let recipes = crate::recipes::list(pool, user_id).await;
            let from = earlier.len().saturating_sub(2);
            let named: Vec<String> = std::iter::once(message).chain(earlier[from..].iter().map(String::as_str))
                .filter_map(|m| crate::recipes::find(&recipes, m)).map(|r| r.name.clone()).collect();
            crate::meals::list(pool, user_id).await.into_iter().map(|m| m.name).chain(named).collect()
        }
        "diet" => { let today = crate::diet::today().format("%Y-%m-%d").to_string(); crate::diet::entries(pool, user_id, &today, &today).await.into_iter().map(|e| e.food).collect() }
        _ if kit.actions.is_some() => list_items(pool, user_id, &kit.id).await.into_iter().filter(|i| i.state != "removed").map(|i| i.name).collect(),
        _ => Vec::new(),
    }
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
        // On the grocery list: out of the kitchen, unless there is still some (the `low`
        // tag, KI-165: "I have peanut butter, but add it to the grocery list anyway").
        let out: Vec<&str> = items.iter().filter(|i| i.state == "needed" && !i.low).map(|i| i.name.as_str()).collect();
        let low: Vec<&str> = items.iter().filter(|i| i.state == "needed" && i.low).map(|i| i.name.as_str()).collect();
        // A thing running low is named with what the kitchen holds, marked: in a line of its
        // own ("Running low, still some in the kitchen: Peanut butter") the phone's model still
        // answered "No, you don't have peanut butter" (reply bench, 2026-12-09, k19 and k22).
        let held: Vec<String> = have.iter().map(|n| n.to_string()).chain(low.iter().map(|n| format!("{} (running low)", n))).collect();
        if !held.is_empty() { s.push_str(&format!("\nIn the kitchen now{}: {}.", if have.is_empty() { "" } else { " (bought in the last two weeks)" }, held.join(", "))); }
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
                let tasks: Vec<String> = needed.iter().rev().map(|i| task_words_with_time(i)).collect();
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

/// The block goes just before the label the engine ends its prompt with ("USER'S MESSAGE:";
/// "USER'S QUESTION:" for a custom server and for the Kitchen's own questions), so it is the
/// last instruction before the message and stays on the system side of the split that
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
/// "Added milk and eggs. Checked off bread." Removals are not here: `removal_note` says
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
    things_named(&words[at + 2..].join(" "))
}

/// A plain statement that a kit which is on acts on as it stands: "we're out of milk",
/// "we're running low on coffee", "I bought eggs", "I had two eggs and a slice of toast",
/// "I made chili last night". With a model on the device, words heard after the wake word
/// are answered only when they are a question, a request or one of these
/// (voice_prefs::device_answers, KI-166), so each test here asks for the speaker's own
/// "I" or "we" and for a food: a line of television must not pass.
/// `on`: the ids of the kits that are switched on.
pub fn heard_statement(message: &str, on: &[&str]) -> bool {
    let has = |id: &str| on.contains(&id);
    let shops = has("grocery") || has("kitchen");
    (shops && (!out_of(message).is_empty() || !low_on(message).is_empty()))
        || (shops && crate::diet::own_food_after(message, &["bought", "got", "picked"]))
        || (has("diet") && (crate::diet::own_food_after(message, &["had", "ate", "drank", "eaten"]) || crate::diet::someone_elses_food(message)))
        || (has("kitchen") && crate::diet::own_food_after(message, &["made", "cooked", "baked", "grilled", "roasted", "fried", "froze"]))
}

/// The things named after "out of" or "low on", to the end of the sentence: "milk and eggs
/// so add them" is milk and eggs. Things nobody buys at a grocery ("time") are left out.
fn things_named(rest: &str) -> Vec<String> {
    let rest = rest.split(|c: char| matches!(c, '.' | '!' | ';')).next().unwrap_or("");
    let rest = [" so ", " but ", " because ", " which ", " again", " right now", " now", " too", " today", " already", " at home", " here", " i think", " as well", " this week", " this morning", " tonight", " since "]
        .iter().fold(format!(" {} ", rest), |r, cut| match r.find(cut) { Some(i) => format!("{} ", &r[..i]), None => r });
    const NOT_GROCERIES: &[&str] = &["time", "luck", "town", "options", "ideas", "money", "patience", "shape", "breath", "office", "house", "control", "stock", "range", "order",
        "business", "touch", "reach", "date", "it", "them", "this", "that", "everything", "things", "stuff", "food", "space", "room", "energy", "gas", "work", "bed", "here", "there", "mind", "pocket", "nowhere", "curiosity",
        "battery", "cash", "fuel", "funds", "sleep", "staff", "supplies",
        // "We might run out of gas or something" put Something on the list (Matt, 2026-12-19).
        "something", "anything", "nothing", "whatever", "somewhere", "anywhere"];
    rest.replace(" and ", ",").replace(" or ", ",").split(',').map(|i| {
        let mut i = i.trim().trim_matches(|c: char| !c.is_alphanumeric()).to_string();
        for lead in ["the ", "any ", "my ", "our ", "some "] { if let Some(r) = i.strip_prefix(lead) { i = r.to_string(); } }
        i
    }).filter(|i| !i.is_empty() && i.split_whitespace().count() <= 4 && !NOT_GROCERIES.contains(&i.split_whitespace().next().unwrap_or("")))
        // What follows "and" may be another thing or the start of something else said
        // ("eggs and running low on milk", "dish soap, and we're out of eggs"): not a thing.
        .filter(|i| !OTHER_WORDS.contains(&i.split_whitespace().next().unwrap_or("")) && !i.contains(" out of ") && !i.contains(" low on ")).collect()
}

/// A first word that begins something else said, not the name of a thing.
const OTHER_WORDS: &[&str] = &["we", "we're", "we've", "i", "i'm", "i've", "im", "they", "they're", "it's", "running", "getting", "almost", "nearly", "also", "please", "can", "could",
    "add", "put", "get", "then", "maybe", "just", "there's", "there", "you", "let's", "don't", "do"];

// ── Running low: on the grocery list, and still some in the kitchen ─────────────────────
// Matt, 2026-12-09 (KI-165): "I have peanut butter, but add it to the grocery list anyway
// because I'm running low." Until then the kitchen read everything on the grocery list as
// out of the kitchen, and told him that garlic powder he has was "on your grocery list as
// out".
//
// A needed grocery item carries the tag `low` when there is still some of it: the message
// that put it on the list said so ("running low on", "almost out of", "I have it but add it
// anyway"), or said nothing either way of a thing the kitchen holds (ticked on one of the
// Kitchen kit's lists, in its freezer, or bought in the last two weeks). "We're out of
// eggs", "the milk went bad" and "we don't have any rice" take the tag away. Bought or
// taken off the list, the tag goes with it. A build from before this ignores the tag and
// reads the item as out, as it always did.

/// Things a message says are running low and not gone: "we're running low on milk", "almost
/// out of butter and eggs", "I'm about to run out of rice". Empty for a question and for
/// "we're not low on milk".
pub fn low_on(message: &str) -> Vec<String> {
    let m = message.trim().to_lowercase().replace('\u{2019}', "'");
    if m.ends_with('?') { return vec![]; }
    let words: Vec<&str> = m.split_whitespace().collect();
    let clean = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'').to_string();
    let mut out: Vec<String> = Vec::new();
    for at in 0..words.len().saturating_sub(1) {
        let (a, b) = (clean(words[at]), clean(words[at + 1]));
        let before = |n: usize| if at >= n { clean(words[at - n]) } else { String::new() };
        let (b1, b2) = (before(1), before(2));
        let cue = match (a.as_str(), b.as_str()) {
            ("low", "on") => true,
            ("short", "on") => matches!(b1.as_str(), "running" | "getting" | "we're" | "i'm" | "are" | "am" | "bit" | "little"),
            // "Almost out of", "running out of", "about to run out of": some is left. Plain
            // "out of" and "ran out of" are `out_of`.
            ("out", "of") => matches!(b1.as_str(), "almost" | "nearly" | "practically" | "running") || (b1 == "about" && b2 != "talking") || (b1 == "run" && b2 == "to"),
            _ => false,
        };
        if !cue || (1..=4).any(|n| matches!(before(n).as_str(), "not" | "never" | "aren't" | "isn't" | "wasn't" | "weren't")) { continue; }
        for t in things_named(&words[at + 2..].join(" ")) { if !out.contains(&t) { out.push(t); } }
    }
    out
}

/// What a message says is left of a thing it puts on the grocery list: Some(true) when there
/// is still some ("running low on milk", "I have peanut butter but add it anyway"),
/// Some(false) when there is none ("we're out of eggs", "the milk went bad", "we don't have
/// any rice"), None when it does not say. `lone`: the thing is the only one the message
/// adds, so words that name nothing ("add it anyway, I'm running low") are about it.
pub fn says_left(message: &str, item: &str, lone: bool) -> Option<bool> {
    let m = message.trim().to_lowercase().replace(['\u{2019}', '\u{2018}'], "'");
    let is = |named: &[String]| named.iter().any(|n| crate::freezer::same(n, item));
    // Named after the words themselves.
    if is(&low_on(&m)) { return Some(true); }
    if is(&out_of(&m)) || is(&gone_bad(&m)) { return Some(false); }
    // Said in a part of the message that names the thing, or in a message about one thing.
    let item_words: Vec<String> = item.to_lowercase().split_whitespace().map(|w| crate::freezer::singular(w.trim_matches(|c: char| !c.is_alphanumeric()))).filter(|w| !w.is_empty()).collect();
    let names = |part: &str| {
        let words: Vec<String> = part.split_whitespace().map(|w| crate::freezer::singular(w.trim_matches(|c: char| !c.is_alphanumeric()))).collect();
        !item_words.is_empty() && item_words.iter().all(|w| words.contains(w))
    };
    const NONE: &[&str] = &["don't have any", "do not have any", "dont have any", "haven't got any", "have no ", "there's no ", "there is no ", "there are no ", "no more ", "used the last", "used up",
        "finished the", "finished off", "all gone", " is gone", " are gone", "none left", "nothing left", "ran out", "all out", "completely out", "totally out", "fresh out"];
    const SOME: &[&str] = &["running low", "run low", "getting low", "low on", "almost out", "nearly out", "just about out", "running out", "about to run out", "not much left", "not many left",
        "not a lot left", "a little left", "a few left", "a bit left", "some left", "only a little", "only a few", "only one left", "one left", "down to my last", "down to our last", "down to the last",
        "still have", "still got", "anyway", "before we run out", "before i run out", "almost gone", "nearly gone", "almost empty", "nearly empty", "half left", "don't have much", "don't have many",
        "don't have enough", "do not have much", "do not have enough", "not enough"];
    let has_but = |part: &str| ["i have ", "we have ", "i've got ", "we've got ", "i do have ", "we do have ", "i already have ", "we already have "].iter().any(|h| part.find(h).map_or(false, |i| part[i..].contains(" but ")));
    let none_in = |part: &str| NONE.iter().any(|c| part.contains(c)) || ((part.contains("don't have") || part.contains("do not have") || part.contains("haven't got")) && !SOME.iter().any(|c| part.contains(c)));
    let some_in = |part: &str| SOME.iter().any(|c| part.contains(c));
    let padded = format!(" {} ", m);
    let parts: Vec<&str> = padded.split(|c: char| matches!(c, ',' | '.' | ';' | '!' | '?')).filter(|p| !p.trim().is_empty()).collect();
    for part in parts.iter().filter(|p| names(p)) {
        if none_in(part) { return Some(false); }
        if some_in(part) { return Some(true); }
    }
    if lone {
        if none_in(&padded) { return Some(false); }
        if some_in(&padded) || has_but(&padded) { return Some(true); }
    }
    None
}

/// Whether the kitchen holds a thing by its own lists: ticked in the cupboard, the fridge or
/// the spice rack, or counted in the freezer. Only with the Kitchen kit on.
pub async fn kitchen_holds(pool: &SqlitePool, thing: &str) -> bool {
    if !is_enabled(pool, "kitchen").await { return false; }
    let answers = answers(pool, "kitchen").await;
    let ticked = ["cupboard", "fridge", "spices"].iter().any(|shelf| answers.get(*shelf).and_then(|v| v.as_str()).unwrap_or("").split(',').any(|h| crate::freezer::same(h, thing)));
    ticked || crate::freezer::entries(&answers).iter().any(|(n, c)| *c > 0 && crate::freezer::same(n, thing))
}

/// Put a thing on the Grocery list, as `add_item` does, and settle whether there is still
/// some of it in the kitchen (the `low` tag). What the message says of it decides; when it
/// does not say, a thing already on the list stays as it was, and a thing new to the list is
/// low when the kitchen holds it and out when it does not.
pub async fn add_grocery(pool: &SqlitePool, user_id: &str, g: &Kit, item: &str, section: Option<&str>, quantity: Option<&str>, price: Option<&str>, message: Option<&str>, lone: bool) -> Result<i32, String> {
    // The name as `add_item` will keep it ("2 powerade zero" is "Powerade zero").
    let named = if g.counts && quantity.map_or(true, |q| q.trim().is_empty()) { split_count(item).0 } else { item.to_string() };
    let name = clean_name(&named);
    let was = find_item(pool, user_id, g, &name).await.map(|(_, tags)| tags);
    let on_list = was.as_ref().map_or(false, |t| t.iter().any(|x| x == "needed"));
    let was_low = was.as_ref().map_or(false, |t| t.iter().any(|x| x == "low"));
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(PANTRY_DAYS)).format("%Y-%m-%d").to_string();
    let bought_lately = was.as_ref().map_or(false, |t| t.iter().any(|x| x == "bought") && tag_value(t, "last_bought:").map_or(false, |d| d >= cutoff.as_str()));
    let held = bought_lately || kitchen_holds(pool, &name).await;
    let id = add_item(pool, user_id, g, item, section, quantity, price).await?;
    let low = match message.and_then(|m| says_left(m, &name, lone)) { Some(said) => said, None if on_list => was_low, None => held };
    set_low(pool, id, low).await?;
    Ok(id)
}

/// Mark a grocery item as running low, or take the mark away.
pub async fn set_low(pool: &SqlitePool, memory_id: i32, low: bool) -> Result<(), String> {
    let raw: Option<String> = sqlx::query_scalar("SELECT tags FROM memories WHERE id = ?").bind(memory_id).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    let Some(raw) = raw else { return Err("no such item".into()) };
    let mut tags = parse_tags(&raw);
    let had = tags.iter().any(|t| t == "low");
    if had == low { return Ok(()); }
    if low { tags.push("low".to_string()); } else { tags.retain(|t| t != "low"); }
    write_tags(pool, memory_id, &tags).await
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

// ── which kits a message is for ──────────────────────────────────────────────
// Until 2026-12-07 every kit that was on put its instructions in front of every message:
// about a thousand words with Grocery, Kitchen and Diet on, read before "what time is it",
// and a kit could act on a message meant for another. Now a kit is sent when the message
// could be for it, by any of: a word of its own (Route::words); the name of something it
// holds (an item on the list, a dish, a food logged today); closeness in meaning to one of
// its example sentences (Route::like); or the same for one of the two messages before, so
// "and two of those" still reaches the kit the conversation is in. Leaning yes throughout:
// a wrong yes sends instructions that every message used to carry; a wrong no means the
// kit does not hear the message. Measured in labs/reply_bench (route_cases.json and every
// kit case there: kits::tests::route_bench).

fn stem(w: &str) -> String {
    let w = w.to_lowercase();
    for suf in ["ing", "ed", "es", "s"] { if w.len() > suf.len() + 2 && w.ends_with(suf) { return w[..w.len() - suf.len()].to_string(); } }
    w
}

/// The words of a name or a message that can stand for it: three letters or more, not one
/// of the small words, without their endings.
fn name_words(s: &str) -> Vec<String> {
    const SMALL: [&str; 40] = ["the", "and", "for", "with", "that", "this", "from", "about", "have", "has", "had", "will", "into", "your", "some", "what", "when", "then", "them", "they", "been", "more", "need", "list", "any", "are", "was", "you", "our", "its", "not", "but", "can", "get", "got", "out", "all", "one", "two", "new"];
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() >= 3 && !SMALL.contains(&w.to_lowercase().as_str())).map(stem).collect()
}

/// The message in the form the route words are looked for in: lower case, plain
/// apostrophes, anything that is not a letter, a digit, an apostrophe or a hyphen as a
/// space, and a space at each end.
fn route_text(message: &str) -> String {
    let m: String = message.to_lowercase().replace(['\u{2019}', '\u{2018}'], "'").chars().map(|c| if c.is_alphanumeric() || c == '\'' || c == '-' { c } else { ' ' }).collect();
    format!(" {} ", m.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// How much closer in meaning a message has to be to one of a kit's example sentences than
/// to any of ORDINARY_TALK (all-MiniLM-L6-v2 as local_embeddings runs it, cosine). A
/// difference and not a height, because with this model two unrelated sentences already
/// score about 0.5: "what time is it" was 0.53 from the Grocery examples and "good morning"
/// 0.65 from the Diet ones (route_bench, 2026-12-07, first run with a plain height of 0.50).
pub const LIKE_AT: f32 = -0.05;

/// Sentences that are for no kit: the other side of the comparison in like_score. Kept
/// apart from the test messages in labs/reply_bench, which must stay unseen.
const ORDINARY_TALK: &[&str] = &[
    "what's the time right now", "what's today's date", "how's the weather looking", "tell me a joke", "who was the first president",
    "how tall is Mount Everest", "what does this word mean", "hello there", "good night", "thank you very much", "okay sounds good",
    "never mind", "what did I tell you about my brother", "do you remember my doctor's name", "when is my appointment",
    "my daughter starts school on Monday", "I got a new job at the hospital", "we went to the lake over the weekend",
    "the car needs new brakes", "I'm feeling tired today", "what's in the news", "how do I reset my router",
    "write a short poem about autumn", "summarize this article for me", "how do you spell necessary", "what is 15 percent of 80",
    "convert 5 miles to kilometers", "who is the governor of Ohio", "what should I watch on TV", "my back hurts from the gardening",
    "the dog chewed up my slippers", "I paid 300 dollars for the tires", "where did I park", "which street does Ruth live on",
    "what's my wifi password", "how old is my nephew", "did the team win yesterday", "what's the price of gas", "play some music",
    "how does photosynthesis work", "what year did the war end", "I'm going on vacation next month", "my friend is coming over on Saturday",
    "what is that person's name again", "what do you know about me", "how are you doing", "I planted tomatoes by the fence",
    "what's happening this week", "who is coming on Thursday", "what did I say about the furnace",
    // "make" and "tonight" outside the kitchen (2026-12-20): the two words came off the Kitchen
    // kit's list, and its examples alone still drew in "make the text bigger".
    "how do I make a backup of my photos", "make the font larger", "can you make this paragraph shorter", "make a list of things to pack",
    "make me a schedule for Saturday", "how do I make a spreadsheet", "is the game on tonight", "are we going out tonight",
];

static LIKE_VECTORS: Lazy<std::sync::Mutex<HashMap<String, Vec<f32>>>> = Lazy::new(|| std::sync::Mutex::new(HashMap::new()));

/// A sentence's vector, kept: a kit's examples are computed once, and a message is asked
/// about by every kit and again as "the message before" on the next two turns.
fn vector_of(text: &str) -> Option<Vec<f32>> {
    if let Some(v) = LIKE_VECTORS.lock().unwrap_or_else(|e| e.into_inner()).get(text) { return Some(v.clone()); }
    let v = crate::llm::local_embeddings::generate_local_embedding(text).ok()?;
    let mut kept = LIKE_VECTORS.lock().unwrap_or_else(|e| e.into_inner());
    // Messages come and go; the fixed sentences stay.
    if kept.len() > 400 { let fixed = fixed_sentences(); kept.retain(|k, _| fixed.contains(&k.as_str())); }
    kept.insert(text.to_string(), v.clone());
    Some(v)
}

/// The sentences every message is compared with: the kits' examples and ordinary talk.
fn fixed_sentences() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = all().iter().flat_map(|k| k.route.iter().flat_map(|r| r.like.iter().map(|s| s.as_str()))).collect();
    v.extend(ORDINARY_TALK.iter().copied());
    v
}

/// True while warm_routing is still computing; like_score then answers None, which sends
/// every kit as before there was routing, so a message never waits for it.
static WARMING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Make the vectors of the fixed sentences ready, so no message waits for them. In the test
/// copy the first message after a start waited 3.5 seconds for them on a desktop processor;
/// on the Pixel computing all 77 at startup took 51 seconds (2026-12-07). So they are
/// computed once per device and kept in `kit_routing_vectors.json` in the app's data
/// folder; a later start reads the file and computes one sentence to check that the file is
/// this sentence model's. Done once, on a thread of its own, by whichever start asks first:
/// the app's setup, or on the phone the voice service that runs without the app's screen.
pub fn warm_routing() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        WARMING.store(true, std::sync::atomic::Ordering::SeqCst);
        std::thread::spawn(|| {
            let start = std::time::Instant::now();
            let fixed = fixed_sentences();
            let file = crate::db::get_app_data_dir().join("kit_routing_vectors.json");
            let mut kept: HashMap<String, Vec<f32>> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            // The file is trusted only if this device's sentence model gives the same vector for one of its sentences.
            if let Some(first) = fixed.first() {
                let same = match (kept.get(*first), crate::llm::local_embeddings::generate_local_embedding(first).ok()) {
                    (Some(old), Some(new)) => old.len() == new.len() && crate::llm::local_embeddings::cosine_similarity(old, &new) > 0.999,
                    _ => false,
                };
                if !same { kept.clear(); }
            }
            let from_file = fixed.iter().filter(|t| kept.contains_key(**t)).count();
            {
                let mut held = LIKE_VECTORS.lock().unwrap_or_else(|e| e.into_inner());
                for t in &fixed { if let Some(v) = kept.get(*t) { held.insert(t.to_string(), v.clone()); } }
            }
            if from_file < fixed.len() {
                // Let the rest of the start finish first; this is the slow part, once.
                std::thread::sleep(std::time::Duration::from_secs(8));
                let all: HashMap<String, Vec<f32>> = fixed.iter().filter_map(|t| vector_of(t).map(|v| (t.to_string(), v))).collect();
                if all.len() == fixed.len() {
                    let tmp = file.with_extension("json.tmp");
                    let written = serde_json::to_vec(&all).ok().and_then(|b| std::fs::write(&tmp, b).ok()).and_then(|_| std::fs::rename(&tmp, &file).ok());
                    if written.is_none() { eprintln!("[Kits] routing: could not keep the vectors in {}", file.display()); }
                }
            }
            WARMING.store(false, std::sync::atomic::Ordering::SeqCst);
            println!("[Kits] routing ready: {} sentences, {} from the kept file ({:.1}s)", fixed.len(), from_file, start.elapsed().as_secs_f32());
        });
    });
}

/// How much closer the message is to the kit's example sentences than to ordinary talk
/// (the best of each); None when the sentence model cannot be run (then route_kits sends
/// the kit, as before there was routing).
pub fn like_score(kit: &Kit, message: &str) -> Option<f32> {
    let like = kit.route.as_ref().map(|r| r.like.as_slice()).unwrap_or(&[]);
    if like.is_empty() { return Some(-1.0); }
    if WARMING.load(std::sync::atomic::Ordering::SeqCst) { return None; }
    like_from(like, &vector_of(message.trim())?)
}
fn like_from(like: &[String], m: &[f32]) -> Option<f32> {
    let cos = crate::llm::local_embeddings::cosine_similarity;
    let (mut near, mut ordinary) = (-1.0f32, -1.0f32);
    for example in like { near = near.max(cos(m, &vector_of(example)?)); }
    for line in ORDINARY_TALK { ordinary = ordinary.max(cos(m, &vector_of(line)?)); }
    Some(near - ordinary)
}

// On a phone the sentence model takes most of a second for one sentence (the OnePlus log,
// 2026-12-07: 0.83 s each), and the chat path already computes the message's vector for
// memory search. So routing computes nothing per message in the app: chat.rs hands that
// vector over (remember_vector), and a message before this one is scored only if its
// vector is still held, which it is when it was sent in this run of the app. After a
// restart the two messages before count by their words and by what the kit holds only.

/// Keep a vector the caller has already computed for this text.
pub fn remember_vector(text: &str, v: &[f32]) {
    let mut kept = LIKE_VECTORS.lock().unwrap_or_else(|e| e.into_inner());
    if kept.len() > 400 { let fixed = fixed_sentences(); kept.retain(|k, _| fixed.contains(&k.as_str())); }
    kept.insert(text.trim().to_string(), v.to_vec());
}

/// like_score for a message before this one: no vector held, no score ("not like"), and nothing computed.
pub fn like_score_if_held(kit: &Kit, message: &str) -> Option<f32> {
    let like = kit.route.as_ref().map(|r| r.like.as_slice()).unwrap_or(&[]);
    if like.is_empty() { return Some(-1.0); }
    if WARMING.load(std::sync::atomic::Ordering::SeqCst) { return None; }
    let held = LIKE_VECTORS.lock().unwrap_or_else(|e| e.into_inner()).get(message.trim()).cloned();
    match held { Some(m) => like_from(like, &m), None => Some(-1.0) }
}

// The To-do kit has no example sentences, on purpose (2026-12-07). A task can be about
// anything, so its examples sat close to ordinary remarks about life: "my sister has to
// renew her passport this month" matched "remind me to renew my passport" (0.25 over
// ordinary talk), the instructions were sent, and the phone's model added the sister's
// passport to the list in two runs of three. With the examples the To-do cases scored 24 of
// 26 twice; by its words and its tasks alone, 26 of 26. Asking for a task has its own words
// ("remind me", "to-do", "don't let me forget"); a grocery item or a meal does not, which
// is why those kits keep their examples.

/// Why one message, by itself, is for this kit; None when nothing in it says so.
fn routed_by(kit: &Kit, route: &Route, message: &str, names: &[String], like: &dyn Fn(&Kit, &str) -> Option<f32>) -> Option<String> {
    let text = route_text(message);
    if let Some(w) = route.words.iter().find(|w| text.contains(&format!(" {}", w.to_lowercase()))) { return Some(format!("said \"{}\"", w.trim())); }
    // What the app's own catch for the Grocery kit would act on is the kit's (add_missed_out_of).
    if kit.id == "grocery" && (!out_of(message).is_empty() || !gone_bad(message).is_empty()) { return Some("says something is out".into()); }
    let said = name_words(message);
    if names.iter().any(|n| name_words(n).iter().any(|w| said.contains(w))) { return Some("names something it holds".into()); }
    match like(kit, message) {
        Some(score) if score >= LIKE_AT => Some(format!("like its examples, by {:.2}", score)),
        Some(_) => None,
        None => Some("the sentence model did not run".into()),
    }
}

/// The kits whose instructions go with this message, each with the reason, in the order
/// given. `earlier`: the person's messages before this one, oldest first (the last two
/// count). `names`: what each kit holds, by kit id. `like`: like_score, or a stand-in in tests.
pub fn route_kits(kits: &[&Kit], message: &str, earlier: &[String], names: &HashMap<String, Vec<String>>, like: &dyn Fn(&Kit, &str) -> Option<f32>) -> Vec<(String, String)> {
    let none: Vec<String> = Vec::new();
    let why: Vec<Option<String>> = kits.iter().map(|kit| {
        let Some(route) = kit.route.as_ref() else { return Some("always".to_string()); };
        let names = names.get(&kit.id).unwrap_or(&none);
        if let Some(w) = routed_by(kit, route, message, names, like) { return Some(w); }
        let from = earlier.len().saturating_sub(2);
        earlier[from..].iter().rev().find_map(|e| routed_by(kit, route, e, names, like)).map(|_| "the conversation is in it".to_string())
    }).collect();
    with_those_brought(kits, why)
}

/// The kits to send, each with why, and with them the kits that come along with one that is
/// sent (`route.with`).
fn with_those_brought(kits: &[&Kit], mut why: Vec<Option<String>>) -> Vec<(String, String)> {
    loop {
        let mut more = false;
        for i in 0..kits.len() {
            if why[i].is_none() { continue; }
            for w in kits[i].route.as_ref().map(|r| r.with.clone()).unwrap_or_default() {
                if let Some(j) = kits.iter().position(|k| k.id == w) { if why[j].is_none() { why[j] = Some(format!("with {}", kits[i].id)); more = true; } }
            }
        }
        if !more { break; }
    }
    kits.iter().zip(why).filter_map(|(k, w)| w.map(|w| (k.id.clone(), w))).collect()
}

// ── one kit for a model on the device ───────────────────────────────────────
// A model on the device gets one kit at most (Matt, 2026-12-18). Four kits went with "What
// can I make for dinner tonight?" on his phone that day: 3,046 tokens that took 96 seconds
// to read, for a question that is the Kitchen's alone; and a model of that size follows
// whichever kit's rules it met last. Which kit: when the app's own reading of the message
// does not settle it, the model is asked, in a question of some 110 tokens that it reads
// apart from the conversation (local_models::aside), and that kit goes alone. Measured on
// the 181 messages of the routing check that need one kit, all four kits on: the kit needed
// was the one sent for 9 in 10 asked this way, for 3 in 4 choosing by the kits' words alone
// (pick_one; "add" and "put" are the Grocery kit's words and stand in most to-do requests).
// The app's own checks after the reply go by every kit that fitted, sent or not (chat.rs).

/// How strongly one message, by itself, points at a kit: how many of the kit's own words it
/// says, whether it names a thing the kit holds, and how near it is to the kit's examples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pull { pub tier: u8, pub words: usize, pub like: f32 }

fn pull_of(kit: &Kit, message: &str, names: &[String], like: &dyn Fn(&Kit, &str) -> Option<f32>) -> Pull {
    let Some(route) = kit.route.as_ref() else { return Pull { tier: 0, words: 0, like: -1.0 }; };
    let text = route_text(message);
    let mut words = route.words.iter().filter(|w| text.contains(&format!(" {}", w.to_lowercase()))).count();
    if kit.id == "grocery" && (!out_of(message).is_empty() || !gone_bad(message).is_empty()) { words += 1; }
    let said = name_words(message);
    let named = names.iter().any(|n| name_words(n).iter().any(|w| said.contains(w)));
    let score = like(kit, message).unwrap_or(-1.0);
    let tier = if words > 0 { 3 } else if named { 2 } else if score >= LIKE_AT { 1 } else { 0 };
    Pull { tier, words: words + named as usize, like: score }
}

/// The kit a message points at most strongly, of those route_kits found for it: by the kit's
/// own words in it (the more of them, the stronger), then by a thing the kit holds that it
/// names, then by its nearness to the kit's examples. A message that points at none
/// ("thanks", "and a dozen of those") stays with the kit the message before it pointed at.
/// What a model on the device gets when it gave no answer to which_kit_question.
pub fn pick_one(kits: &[&Kit], sent: &[(String, String)], message: &str, earlier: &[String], names: &HashMap<String, Vec<String>>, like: &dyn Fn(&Kit, &str) -> Option<f32>) -> Option<(String, String)> {
    let none: Vec<String> = Vec::new();
    let strongest = |m: &str| -> Option<(usize, Pull)> {
        let mut best: Option<(usize, Pull)> = None;
        for (i, (id, _)) in sent.iter().enumerate() {
            let Some(kit) = kits.iter().find(|k| &k.id == id) else { continue; };
            let p = pull_of(kit, m, names.get(id).unwrap_or(&none), like);
            if p.tier == 0 { continue; }
            let better = match &best { None => true, Some((_, b)) => (p.tier, p.words) > (b.tier, b.words) || ((p.tier, p.words) == (b.tier, b.words) && p.like > b.like) };
            if better { best = Some((i, p)); }
        }
        best
    };
    if sent.len() == 1 { return Some(sent[0].clone()); }
    if let Some((i, _)) = strongest(message) { return Some(sent[i].clone()); }
    let from = earlier.len().saturating_sub(2);
    earlier[from..].iter().rev().find_map(|e| strongest(e)).map(|(i, _)| sent[i].clone())
}

/// What a kit is for, in words a small model can choose by; a message that is for it; and
/// how a thing it holds is introduced (which_kit_question).
fn about_kit(kit: &Kit) -> (&str, &'static str, &'static str) {
    match kit.id.as_str() {
        "grocery" => ("the shopping list, things to buy, things that ran out or went bad", "we're out of eggs", ON_THE_LIST),
        "todo" => ("tasks, reminders, things that got done", "remind me to take the bins out at 7", "On the to-do list now"),
        "kitchen" => ("cooking and what is in the kitchen", "what can I make tonight?", "A dish made lately"),
        "diet" => ("what the person ate or drank", "I had two eggs and toast", "Eaten today"),
        _ => (kit.tagline.as_str(), "", "Kept there now"),
    }
}

const ON_THE_LIST: &str = "On the shopping list now";

/// Where a thing on the grocery list stands, as the Kitchen kit's pantry reads it
/// (kit_block_with): bought in the last two weeks, it is at home; on the list and marked low,
/// there is still some; on the list, it is to be bought. None for what is neither (bought
/// long ago). Told to the model with the thing's name: "On the shopping list now" for a
/// thing that was bought sent "Do I have any peanut butter?" to the shopping list, or to no
/// kit (reply bench, 2026-12-18).
pub fn grocery_standing(state: &str, low: bool, last_bought: Option<&str>) -> Option<&'static str> {
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(PANTRY_DAYS)).format("%Y-%m-%d").to_string();
    match state {
        "needed" if low => Some("At home, running low"),
        "needed" => Some(ON_THE_LIST),
        "bought" if last_bought.map_or(false, |d| d >= cutoff.as_str()) => Some("At home now"),
        _ => None,
    }
}

/// The question a model on the device is asked when a message could be for more than one
/// kit: which one. `held`: things the kits hold that the message names, each with how it
/// is introduced (held_for). Some 500 characters with three kits to choose from; a shorter
/// wording (no "ran out or went bad", no "things that got done") was right for two messages
/// fewer of the 181, and a longer one with two examples a kit was no better
/// (which_kit_bench, 2026-12-18).
pub fn which_kit_question(candidates: &[&Kit], message: &str, before: Option<&str>, held: &[(String, String)]) -> String {
    let cut = |t: &str, n: usize| -> String { let t = t.trim().replace('"', "'"); if t.chars().count() > n { format!("{}...", t.chars().take(n).collect::<String>()) } else { t } };
    let mut q = String::from("Sort one message. The choices:\n");
    for k in candidates { q.push_str(&format!("- {}: {}\n", k.id, about_kit(k).0)); }
    q.push_str("- none: anything else\n\nExamples:\n");
    for k in candidates { let e = about_kit(k).1; if !e.is_empty() { q.push_str(&format!("\"{}\" -> {{\"for\": \"{}\"}}\n", e, k.id)); } }
    q.push_str("\"who wrote Moby Dick?\" -> {\"for\": \"none\"}\n\n");
    for (how, thing) in held { q.push_str(&format!("{}: \"{}\"\n", how, cut(thing, 60))); }
    if let Some(b) = before { q.push_str(&format!("The message before this one was: \"{}\"\n", cut(b, 200))); }
    q.push_str(&format!("The message: \"{}\"\nReply with the JSON only.", cut(message, 300)));
    q
}

/// The model's answer to which_kit_question: Some(Some(id)) for one of the candidates,
/// Some(None) for "none", None when it names neither.
pub fn which_kit_answer(reply: &str, candidates: &[&Kit]) -> Option<Option<String>> {
    let low = reply.to_lowercase().replace("to-do", "todo").replace("to do", "todo");
    // The first of the choices the reply names, wherever it stands.
    let mut first: Option<(usize, Option<String>)> = low.find("none").map(|at| (at, None));
    for k in candidates {
        if let Some(at) = low.find(k.id.as_str()) { if first.as_ref().map_or(true, |(b, _)| at < *b) { first = Some((at, Some(k.id.clone()))); } }
    }
    first.map(|(_, k)| k)
}

/// What is settled about the one kit before any question is asked (one_kit_start).
pub enum OneKit {
    /// Nothing for the model to choose: the kits to send, and how that was settled when
    /// more than one fitted.
    Settled(Vec<(String, String)>, Option<String>),
    /// More than one kit fits: the question for the model.
    Ask(String),
}

/// One kit at most for a model on the device: what the app settles itself, and the question
/// for the model when it cannot. `sent`: what route_kits found.
pub fn one_kit_start(on: &[&Kit], sent: &[(String, String)], message: &str, earlier: &[String], names: &HashMap<String, Vec<String>>, standing: &HashMap<String, &'static str>) -> OneKit {
    if sent.len() < 2 { return OneKit::Settled(sent.to_vec(), None); }
    // "We're out of eggs", "the milk went bad": the app puts the thing on the list itself,
    // whatever the model replies (add_missed_out_of). The Grocery kit's, with no question.
    if PRE_RULE.load(std::sync::atomic::Ordering::Relaxed) && (!out_of(message).is_empty() || !gone_bad(message).is_empty()) && todo_asked(message).is_none() {
        if let Some(g) = sent.iter().find(|(id, _)| id == "grocery") { return OneKit::Settled(vec![g.clone()], Some("the message says something is out, the Grocery kit's".into())); }
    }
    // The sentences the Kitchen window's own buttons send: "What can I make tonight?",
    // "Something else" after it, and meal prep. The app reads these itself (dinner_ideas.rs,
    // prep.rs), so it knows whose they are.
    if PRE_RULE.load(std::sync::atomic::Ordering::Relaxed)
        && (crate::dinner_ideas::asks_what_to_make(message) || crate::dinner_ideas::follows_a_dinner_question(message, earlier) || crate::prep::note(message, earlier).is_some()) {
        if let Some(k) = sent.iter().find(|(id, _)| id == "kitchen") { return OneKit::Settled(vec![k.clone()], Some("a question the Kitchen kit's own buttons ask".into())); }
    }
    let candidates = choices(on, sent, message);
    OneKit::Ask(which_kit_question(&candidates, message, earlier.last().map(|s| s.as_str()), &held_for(&candidates, message, names, standing)))
}

/// How a question opens, for asks_what_is_there.
const QUESTION_OPENERS: &[&str] = &["what", "which", "is ", "are ", "am i ", "do i ", "do we ", "did i ", "did we ", "does ", "have i ", "have we ", "can i ", "can we ",
    "could i ", "could we ", "anything", "any ", "how many", "how much", "how long", "how do", "how should", "when ", "where "];

/// A question that asks what is there and asks for no change: it opens like a question,
/// gives no order, and does not speak of a list.
fn asks_what_is_there(message: &str) -> bool {
    let m = message.trim().to_lowercase().replace(['\u{2019}', '\u{2018}'], "'");
    QUESTION_OPENERS.iter().any(|p| m.starts_with(p))
        && !["if not", "otherwise", "go ahead", "add ", "put ", "remove", "cross", "delete", "take "].iter().any(|p| m.contains(p))
        && !m.contains("list")
}

/// The kits the model is given to choose from, of those that fit. Grocery and Kitchen are
/// one subject to a small model, the food in the house, and no wording of the question kept
/// "Do I have any peanut butter?" and "Is there any garlic powder left?" from the shopping
/// list (three wordings tried, reply bench, 2026-12-18; answered from there, the reply was a
/// guess). So where both fit, a question that asks for no change is not offered the Grocery
/// kit: with a model on the device a question changes nothing on that list in any case
/// (drop_grocery_lines_on_a_question), and the Kitchen kit shows the model the same list
/// read as a pantry: what was bought, what is running low, what is out.
fn choices<'a>(on: &[&'a Kit], sent: &[(String, String)], message: &str) -> Vec<&'a Kit> {
    let fits = |id: &str| sent.iter().any(|(k, _)| k == id);
    let no_grocery = fits("grocery") && fits("kitchen") && asks_what_is_there(message);
    on.iter().copied().filter(|k| fits(&k.id) && !(no_grocery && k.id == "grocery")).collect()
}

/// For each of `candidates`, one thing it holds that the message names, if any, with how it
/// is introduced to the model. `standing`: where each thing on the grocery list stands, by
/// its name in small letters (grocery_standing); a thing with no entry there is left out.
fn held_for(candidates: &[&Kit], message: &str, names: &HashMap<String, Vec<String>>, standing: &HashMap<String, &'static str>) -> Vec<(String, String)> {
    let said = name_words(message);
    let none: Vec<String> = Vec::new();
    candidates.iter().filter_map(|k| {
        let thing = names.get(&k.id).unwrap_or(&none).iter().find(|n| name_words(n).iter().any(|w| said.contains(w)))?;
        let how = if k.id == "grocery" { *standing.get(&thing.to_lowercase())? } else { about_kit(k).2 };
        Some((how.to_string(), thing.clone()))
    }).collect()
}

/// Off in the measuring test only, to see what the rule above is worth.
static PRE_RULE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The kit kept after the model's reply to the question of one_kit_start, and how it was
/// chosen, for the log. `reply`: None when no reply came (the model could not be asked, or
/// the person pressed Stop); then, and when the reply names none of the choices, the kit
/// the message's own words point at most strongly is kept (pick_one).
pub fn one_kit_answered(on: &[&Kit], sent: &[(String, String)], message: &str, earlier: &[String], names: &HashMap<String, Vec<String>>,
    like: &dyn Fn(&Kit, &str) -> Option<f32>, reply: Option<&str>) -> (Vec<(String, String)>, String) {
    let candidates = choices(on, sent, message);
    match reply.and_then(|r| which_kit_answer(r, &candidates)) {
        Some(Some(id)) => (sent.iter().filter(|(k, _)| k == &id).cloned().collect(), format!("the model was asked which of {} and said {}", sent.len(), id)),
        Some(None) => (Vec::new(), format!("the model was asked which of {} and said none of them", sent.len())),
        None => {
            // By its own words, among the same choices the model had.
            let offered: Vec<(String, String)> = sent.iter().filter(|(id, _)| candidates.iter().any(|k| &k.id == id)).cloned().collect();
            let kept: Vec<(String, String)> = pick_one(on, &offered, message, earlier, names, like).into_iter().collect();
            let by = kept.first().map_or("none".to_string(), |(id, _)| id.clone());
            (kept, format!("{}; by the message's own words: {}", if reply.is_some() { "the model's answer named none of the choices" } else { "no answer came from the model" }, by))
        }
    }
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
    let tasks: Vec<String> = items.iter().filter(|i| i.state == "needed").map(task_words_with_time).collect();
    match tasks.len() {
        0 => "Your to-do list is empty.".to_string(),
        1 => format!("One thing on your to-do list: {}.", tasks[0]),
        n => format!("{} things on your to-do list: {}.", n, tasks.join("; ")),
    }
}

// ── the Grocery list, read by the app for a model on the device ──────────────
// Measured on the phone's model, 2026-12-09 (labs/reply_bench, typed, three runs a case,
// four ways of asking with two or three things on the list): five replies of twelve were
// the kit's own example lines and nothing else, which the app does not apply, so the person
// was told "Sorry, I lost my thread there"; two read out the example's milk and bananas as
// if they were on the list, one of them leaving out the coffee that was; five were right.
// A second measurement the same evening, the same four in the standard set: none of twelve
// right (a local model's runs differ with the minute in the prompt). It is what the To-do
// list did on 2026-12-06, and the answer is the same: the app reads the list. Only for a
// model on the device: a cloud model reads the list right, and can say more about it than
// its items.

/// The words a question for the whole grocery list is made of. Every word of the message
/// must be one of them, so that anything else named ("for the party", "besides milk", an
/// item, "add", "remove") leaves the message to the model.
const GROCERY_ASK_WORDS: &[&str] = &["what", "what's", "whats", "which", "is", "are", "does", "do", "on", "in", "my", "our", "the", "grocery",
    "groceries", "shopping", "list", "read", "me", "us", "back", "show", "tell", "say", "i", "we", "have", "got", "need", "to", "buy", "it",
    "anything", "there", "how", "many", "things", "items", "left", "still", "all", "right", "now", "currently", "today", "again", "far",
    "moment", "please", "can", "could", "you", "of", "at", "from", "store", "shop", "hey", "hi", "zynk", "ok", "okay", "so", "and"];

/// "What's on my grocery list?", "read me the shopping list", "what do I need to buy": a
/// question that asks for the whole list and names nothing else. With a model on the device
/// the app answers it by reading the list, with no model call (chat.rs). Narrow on purpose,
/// since the model is not asked: "is there milk on my grocery list", "what's on my grocery
/// list for the party" and "how do I read the grocery list" are questions for the model.
pub fn asks_about_grocery(message: &str) -> bool {
    let low = message.to_lowercase().replace(['\u{2019}', '\u{2018}'], "'");
    let all: Vec<&str> = low.split(|c: char| !(c.is_alphanumeric() || c == '\'')).map(|w| w.trim_matches('\'')).filter(|w| !w.is_empty()).collect();
    if all.is_empty() || !all.iter().all(|w| GROCERY_ASK_WORDS.contains(w)) { return false; }
    let mut words = &all[..];
    while let Some(first) = words.first() { if ["hey", "hi", "zynk", "ok", "okay", "so", "and", "please", "now"].contains(first) { words = &words[1..]; } else { break; } }
    if words.len() > 2 && matches!(words[0], "can" | "could") && words[1] == "you" { words = &words[2..]; }
    let Some(first) = words.first().copied() else { return false };
    let said = format!(" {} ", words.join(" ")).replace(" grocery store ", " store ").replace(" grocery shop ", " shop ");
    let has = |p: &str| said.contains(&format!(" {p} "));
    // "How" asks for the list only as "how many": "how do I read the grocery list" asks how.
    if has("how to") || (first == "how" && words.get(1).copied() != Some("many")) { return false; }
    let names_list = ["grocery list", "groceries list", "shopping list", "list of groceries"].iter().any(|p| has(p));
    let asks = matches!(first, "what" | "what's" | "whats" | "which" | "read" | "show" | "tell" | "is" | "are" | "do" | "how" | "anything");
    let to_buy = matches!(first, "what" | "what's" | "whats" | "which" | "is" | "do" | "how" | "anything")
        && ["need to buy", "have to buy", "left to buy", "need from the store", "need at the store", "need from the shop", "need at the shop", "groceries do"].iter().any(|p| has(p));
    asks && (names_list || to_buy)
}

/// The grocery list as the app reads it out: what is still to buy, in the order of the
/// store's sections and oldest first within one, each with its amount where one was given.
/// What was ticked in the store and is waiting for "Done shopping" is named apart.
pub fn grocery_reading(items: &[KitItem]) -> String {
    let sections = get("grocery").map(|k| k.sections.clone()).unwrap_or_default();
    let mut needed: Vec<&KitItem> = items.iter().filter(|i| i.state == "needed").collect();
    needed.reverse();                                                                               // list_items gives the newest first
    needed.sort_by_key(|i| sections.iter().position(|s| *s == i.section).unwrap_or(sections.len()));  // stable: oldest first within a section
    let words = |i: &&KitItem| match i.quantity.as_deref().map(str::trim).filter(|q| !q.is_empty()) { Some(q) => format!("{}, {}", i.name, q), None => i.name.clone() };
    let to_buy: Vec<String> = needed.iter().filter(|i| i.cart_since.is_none()).map(words).collect();
    let in_cart: Vec<String> = needed.iter().filter(|i| i.cart_since.is_some()).map(words).collect();
    let cart = if in_cart.is_empty() { String::new() } else { format!(" Already in the cart: {}.", in_cart.join("; ")) };
    match to_buy.len() {
        0 if in_cart.is_empty() => "Your grocery list is empty.".to_string(),
        0 => format!("Nothing is left to buy on your grocery list.{}", cart),
        1 => format!("One thing on your grocery list: {}.{}", to_buy[0], cart),
        n => format!("{} things on your grocery list: {}.{}", n, to_buy.join("; "), cart),
    }
}

/// A wider test than asks_about_grocery, for the questions about the list that are left to
/// the model ("is there milk on my grocery list", "did I put bread on the shopping list"):
/// it opens like a question, names the list, and asks for no change. Wide is safe here,
/// since all it does is keep a question from changing the list.
fn question_touching_grocery(message: &str) -> bool {
    let m = message.trim().to_lowercase().replace(['\u{2019}', '\u{2018}'], "'");
    let about = ["grocery list", "groceries list", "shopping list", "list of groceries"].iter().any(|p| m.contains(p));
    let asking = ["what", "which", "is ", "are ", "do i ", "do we ", "did i ", "did we ", "does ", "have i ", "have we ", "anything", "how many", "read", "show", "tell me"].iter().any(|p| m.starts_with(p));
    // "Did I put bread on the list" asks about the past; "put bread on the list" does not.
    let past = ["did ", "have i ", "have we "].iter().any(|p| m.starts_with(p));
    let changing = ["if not", "otherwise", "go ahead", "remove", "take ", "cross", "tick", "check off", "delete", "mark ", "forget", "bought", "i got", "we got", "got the",
        "out of", "ran out", "run out", "all out", "we're out", "i'm out", "running low", "low on", "we need", "i need", "pick up", "used up", "used the last", "finished"].iter().any(|p| m.contains(p))
        || (!past && ["add ", "put "].iter().any(|p| m.contains(p)));
    about && asking && !changing
}

/// With a model on the device, take the grocery lines out of a reply to a question about
/// the list. Returns whether any went. Measured on the phone's model, 2026-12-09 (six such
/// questions, three runs each): "did I put bread on my shopping list" came back as an add
/// line and nothing else in three runs of three, and "is there milk on my grocery list" in
/// two, so the app would have answered a question with "Added bread to your grocery list".
/// The second guard: asks_about_grocery answers the plain forms before the model is asked.
pub fn drop_grocery_lines_on_a_question(message: &str, actions: &mut Vec<KitAction>) -> bool {
    if !asks_about_grocery(message) && !question_touching_grocery(message) { return false; }
    let before = actions.len();
    actions.retain(|a| a.kit != "grocery");
    actions.len() != before
}

// ── the Grocery list: the request the app reads itself ──────────────────────
// "Add ketchup to the grocery list" (Matt's own example, 2026-12-24: "Hey Zynk," wait for
// the tone, "add ketchup to the grocery list"). Until kits by plain sentences were set aside
// a model wrote the line for it; now the app reads the sentence, as it reads "add ... to my
// to-do list" (plainly_asked), and each thing goes on the list as a line typed into the
// Grocery window does (add_grocery): "2 Powerade" is two of them, "one pound of rice" is rice
// with its amount.

/// How a message names the Grocery list after the things.
static GROCERY_ENDS: Lazy<Vec<String>> = Lazy::new(|| {
    let mut ends: Vec<String> = Vec::new();
    // "to my grocery list", "on the shopping list", and as people type it, "to grocery list".
    for to in ["to", "on", "onto", "in"] { for whose in ["my ", "the ", "our ", ""] { for name in ["grocery list", "groceries list", "shopping list", "list of groceries", "groceries"] {
        ends.push(format!(" {to} {whose}{name}"));
    } } }
    ends
});

/// The plain way of asking for things on the Grocery list, read by the app: "add ketchup to
/// the grocery list", "put milk and eggs on my shopping list", "please add 2 Powerade and a
/// dozen eggs to the grocery list". The things in the person's words, one each; None for
/// anything less plain (a model answers it, and is told it cannot change the list: guard).
pub fn grocery_asked(message: &str) -> Option<Vec<String>> {
    let m = message.trim().replace(['\u{2019}', '\u{2018}'], "'");
    let m = m.trim_end_matches(|c: char| c == '.' || c == '!' || c == '?' || c.is_whitespace());
    let low = m.to_lowercase();
    // The words are cut out of the message by where they stand in its small letters.
    if low.len() != m.len() { return None; }
    let mut at = 0;
    for lead in ["hey zynk, ", "hey zynk ", "please ", "can you ", "could you ", "will you ", "would you ", "please "] { if low[at..].starts_with(lead) { at += lead.len(); } }
    let mut end = low.len();
    for tail in [", please", " please", " for me"] { if low[at..end].ends_with(tail) { end -= tail.len(); } }
    let lead = ["add ", "put "].iter().find(|p| low[at..end].starts_with(**p))?;
    let list = GROCERY_ENDS.iter().find(|e| low[at..end].ends_with(e.as_str()))?;
    let said = m.get(at + lead.len()..end - list.len())?;
    let things = grocery_things(said);
    (!things.is_empty()).then_some(things)
}

/// The things named in what stands between "add" and the list: "milk, eggs and bread" is
/// three, "macaroni and cheese" is one (diet::one_food). Empty when any of them names nothing
/// the app could put on a list ("that", "the ingredients for the chili", "everything we
/// talked about"): then the app adds nothing, and a model answers.
fn grocery_things(said: &str) -> Vec<String> {
    // Words that point at something said elsewhere, as a thing's first word.
    const POINTS: &[&str] = &["that", "this", "it", "them", "these", "those", "everything", "something", "anything", "whatever", "what", "all", "both", "each", "every", "ingredients", "items", "things", "stuff"];
    // Words that name no thing, as the whole of it or as its last word.
    const NO_THING: &[&str] = &["one", "some", "more", "groceries", "food", "list", "ingredients", "items", "things", "stuff"];
    let mut out: Vec<String> = Vec::new();
    for part in said.split(|c: char| c == ',' || c == ';') {
        // Cut at each "and"; two neighbours that are one food by name stay together.
        let mut runs: Vec<Vec<&str>> = vec![Vec::new()];
        for w in part.split_whitespace() { if w.eq_ignore_ascii_case("and") || w == "&" { runs.push(Vec::new()); } else { runs.last_mut().unwrap().push(w); } }
        let runs: Vec<String> = runs.into_iter().map(|r| r.join(" ")).filter(|r| !r.is_empty()).collect();
        let mut i = 0;
        while i < runs.len() {
            let pair = runs.get(i + 1).map(|next| format!("{} and {}", runs[i], next));
            match pair { Some(p) if crate::diet::one_food(&p) => { out.push(p); i += 2; } _ => { out.push(runs[i].clone()); i += 1; } }
        }
    }
    let things: Vec<String> = out.into_iter().map(|t| {
        let mut t = t.trim().trim_matches(|c: char| c == '"' || c == '\'' || c == ':').trim().to_string();
        for lead in ["some more ", "some ", "the ", "more "] { if t.to_lowercase().starts_with(lead) { t = t[lead.len()..].trim().to_string(); break; } }
        // "an onion" is "onion"; "a dozen eggs" and "a bag of ice" keep their amount (split_count).
        for article in ["a ", "an "] { if t.to_lowercase().starts_with(article) && split_count(&t).1.is_none() { t = t[article.len()..].trim().to_string(); break; } }
        t
    }).filter(|t| !t.is_empty()).collect();
    let names_a_thing = |t: &String| {
        let low = t.to_lowercase();
        let words: Vec<&str> = low.split_whitespace().collect();
        t.chars().filter(|c| c.is_alphabetic()).count() >= 2 && words.len() <= 7
            && !POINTS.contains(&words[0]) && !NO_THING.contains(&words[words.len() - 1])
    };
    if things.iter().all(names_a_thing) { things } else { Vec::new() }
}

/// "milk, eggs and bread": the things as the reply says them.
pub fn things_in_words(things: &[String]) -> String { in_words(things) }

// ── a reply that copied the kit's example ────────────────────────────────────
// Measured 2026-12-07 (labs/reply_bench, cases_todo r03 and x07): with two kits' blocks in
// the prompt the phone's model sometimes answers with the kit's own worked example and not
// the message. "Remind me to take the chicken out of the freezer at 4" came back as "User:
// add renew my passport to my to-do list / Reply: / Added renew my passport. / [kit:todo add
// | renew my passport]" in two runs of three, which would have put a passport on the list;
// "I had toast and coffee this morning" came back with the Grocery example's milk. The same
// copying is what read out a passport that was not on the list on 2026-12-06. So the app
// checks: a change line that repeats a line of its kit's example, under a message that says
// nothing of that item, is not applied; and the plainest ways of asking for a task are read
// by the app when the reply has no add of its own.

/// The change lines of a kit's worked example.
fn example_actions(kit: &Kit) -> Vec<KitAction> {
    let mut text = kit.actions.as_ref().map(|a| a.worked_example.clone()).unwrap_or_default();
    take_actions(&mut text)
}

/// Take out the lines that repeat the kit's example under a message that does not name
/// the item. Returns what was taken out.
pub fn drop_copied_examples(message: &str, actions: &mut Vec<KitAction>) -> Vec<String> {
    let said = name_words(message);
    let low = |s: &str| s.trim().to_lowercase();
    let mut dropped = Vec::new();
    actions.retain(|a| {
        let (Some(kit), Some(item)) = (get(&a.kit), a.fields.first()) else { return true };
        let copied = example_actions(kit).iter().any(|e| e.verb == a.verb && e.fields.first().map(|f| low(f)) == Some(low(item)));
        if copied && !name_words(item).iter().any(|w| said.contains(w)) { dropped.push(format!("{} {} {}", a.kit, a.verb, item.trim())); false } else { true }
    });
    dropped
}

/// Said by the app in HIPAA mode to a plain request for a task ("remind me to call the
/// dentist"): kits are off in that mode, so nothing is saved, and the model, asked, may
/// answer as if a reminder were set (Matt, 2026-12-21).
pub const OFF_IN_HIPAA: &str = "Kits and snap-ins are off in HIPAA mode. Nothing was saved.";

/// The plainest ways of asking for a task, read by the app: "remind me to X", "don't let me
/// forget to X", "add X to my to-do list", "put X on my to-do list". The task in the
/// person's words, or None for anything less plain (the model's to read).
pub fn todo_asked(message: &str) -> Option<String> {
    if let Some(t) = alarm_task(message) { return Some(t); }
    if let Some(t) = reminder_wanted(message) { return Some(t); }
    plainly_asked(message)
}

/// How a message names the To-do list after the task: "add X to my to-do list".
const LIST_ENDS: [&str; 12] = [" to my to-do list", " on my to-do list", " to the to-do list", " on the to-do list", " to my todo list", " on my todo list", " to my to do list", " on my to do list", " to my task list", " on my task list", " to my list of things to do", " on my list of things to do"];

/// A reminder asked for with other words in front: "I want to be reminded every day at 8 am
/// to take my vitamins", "I'd like you to remind me to call the vet at 4", "I need a
/// recurring reminder to pay the cleaner every Friday at noon", "I'd like a weekly reminder
/// to write the newsletter on Mondays at 2 pm" (KI-161, 2026-12-09: the phone's model
/// answered these "Added ..." with no line, so nothing was added, or wrote its line, from
/// one measurement to the next; the same day in the desktop test copy "I would like a weekly
/// reminder to water the plants on Mondays at 2 pm" was answered "Added weekly reminder ..."
/// and the list stayed empty). What follows is read as it is after "remind me". What
/// "daily" or "weekly" says of the reminder goes into the task's own words when they do not
/// say how often themselves; "a recurring reminder" for a task that does not say how often
/// is left to the model, which can ask. One plain sentence only: anything with a second
/// sentence or a question inside it is the model's to read.
fn reminder_wanted(message: &str) -> Option<String> {
    static RE: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(concat!(
        r"(?i)^\s*(?:(?:hey\s+)?zynk(?:bot)?,?\s+)?(?:please\s+)?(?:",
        // "I want to be reminded ...", "I'd like you to remind me ..."
        r"(?:i(?:'d| would)\s+(?:like|love)|i\s+(?:want|need))\s+(?:(?:you\s+)?to\s+(?:please\s+)?remind\s+me|to\s+be\s+reminded)",
        r"|",
        // "I'd like a weekly reminder ...", "can I get a reminder ...", "set a daily reminder ...",
        // "I'd like you to set a weekly reminder ..."
        r"(?:(?:i(?:'d| would)\s+(?:like|love)|i\s+(?:want|need))(?:\s+you\s+to\s+(?:please\s+)?(?:set|make|create|add|schedule|give)(?:\s+me)?(?:\s+up)?)?",
        r"|(?:can|could|may)\s+i\s+(?:please\s+)?(?:have|get)",
        r"|(?:(?:can|could|will|would)\s+you\s+)?(?:please\s+)?(?:set|make|create|add|schedule|give)(?:\s+me)?(?:\s+up)?)",
        r"\s+(?:an?|the)\s+(?:(?P<adj>daily|nightly|weekly|monthly|yearly|annual|hourly|recurring|repeating|regular|standing)\s+)?reminder",
        r")\s+(?P<rest>.+?)[\s.!?]*$"
    )).unwrap());
    let m = message.trim().replace(['\u{2019}', '\u{2018}'], "'");
    let c = RE.captures(&m)?;
    let adj = c.name("adj").map(|a| a.as_str().to_lowercase());
    let mut rest = c.name("rest")?.as_str().trim().to_string();
    let plain = rest.to_lowercase().replace("a.m.", "am").replace("p.m.", "pm");
    if plain.contains(['?', '!']) || plain.contains(". ") { return None; }
    // "... to my to-do list" after it is the list, not the task.
    let low = rest.to_lowercase();
    if let Some(e) = LIST_ENDS.iter().find(|e| low.ends_with(**e)) { rest.truncate(rest.len() - e.len()); }
    // "A reminder for every Sunday at 6 pm to call my mom": what follows "for" says when.
    let rest = if rest.to_lowercase().starts_with("for ") { rest[4..].to_string() } else { rest };
    let task = plainly_asked(&format!("remind me {}", rest.trim()))?;
    let Some(adj) = adj else { return Some(task) };
    if crate::todo::says_often(&task) { return Some(task); }
    let often = match adj.as_str() { "daily" => "every day", "nightly" => "every night", "weekly" => "every week", "monthly" => "every month", "yearly" | "annual" => "every year", "hourly" => "every hour", _ => return None };
    Some(format!("{task} {often}"))
}

/// The plainest ways themselves: `todo_asked` without the two readings above it.
fn plainly_asked(message: &str) -> Option<String> {
    let m = message.trim().replace(['\u{2019}', '\u{2018}'], "'");
    let m = m.trim_end_matches(|c: char| c == '.' || c == '!' || c == '?' || c.is_whitespace());
    let low = m.to_lowercase();
    let mut at = 0;
    for lead in ["hey zynk, ", "hey zynk ", "please ", "can you ", "could you ", "will you "] { if low[at..].starts_with(lead) { at += lead.len(); } }
    let (low, m) = (&low[at..], &m[at..]);
    // "Remind me every Friday at nine to write the blog post", "remind me at 3 pm to call the
    // vet", "remind me every day to take my pills at 8": the time, or how often, said first.
    // It is put last, the way the task's own words carry it, when what stands between
    // "remind me" and "to" says when and nothing else (todo::only_a_time).
    if low.starts_with("remind me ") && !low.starts_with("remind me to ") { return when_first(&m["remind me ".len()..]); }
    let task = if let Some(rest) = ["remind me to ", "don't let me forget to ", "do not let me forget to "].iter().find_map(|p| low.strip_prefix(p)) {
        &m[m.len() - rest.len()..]
    } else if let Some(lead) = ["add ", "put "].iter().find(|p| low.starts_with(**p)) {
        let end = LIST_ENDS.iter().find(|e| low.ends_with(**e))?;
        &m[lead.len()..m.len() - end.len()]
    } else { return None };
    let task = task.trim().trim_end_matches(" please").trim();
    // "Remind me to do that" names nothing.
    if task.is_empty() || matches!(task.to_lowercase().as_str(), "that" | "this" | "it" | "do that" | "do this" | "do it") { return None; }
    Some(task.to_string())
}

/// "<when> to <task>", the time or how often said first ("every Friday at nine to write the
/// blog post", "at 3 pm to call the vet", "every month on the 1st at 9 to pay the rent"): the
/// task with its when put last, the way a task's own words carry it. None unless what stands
/// before the "to" says when and nothing else (todo::only_a_time) and what follows names
/// something to do.
fn when_first(rest: &str) -> Option<String> {
    let now = chrono::Local::now().naive_local();
    let b = rest.as_bytes();
    // Each " to ", the last first: "every Monday to Friday at 8 to take my pills" has two,
    // and words that say when can run no further than the task.
    for cut in (0..b.len().saturating_sub(3)).rev() {
        if !(b[cut] == b' ' && b[cut + 1].eq_ignore_ascii_case(&b't') && b[cut + 2].eq_ignore_ascii_case(&b'o') && b[cut + 3] == b' ') { continue; }
        let (when, task) = (rest[..cut].trim(), rest[cut + 4..].trim().trim_end_matches(" please").trim());
        let names_a_task = task.chars().filter(|c| c.is_alphabetic()).count() >= 3 && !task.starts_with(|c: char| c.is_ascii_digit())
            && !matches!(task.to_lowercase().as_str(), "that" | "this" | "it" | "do that" | "do this" | "do it");
        if names_a_task && crate::todo::only_a_time(when, now) { return Some(format!("{task} {}", when.trim_end_matches(','))); }
    }
    None
}

/// "Call my mechanic at 3 o'clock, can you set a timer or alarm?", "I need to call the vet
/// at 4 pm, set me an alarm": a task with a time, asked for as an alarm (KI-127, Matt's test
/// 2026-12-07: the phone's model answered the alarm question, "I cannot set a timer", or
/// "I'll set an alarm", and left the task out). The alarm clause is taken away; what is left
/// must carry a time and name something to do. The app adds it and sets the reminder.
/// "Set up a reminder for every Sunday at 6 pm to call my mom" is the same asked the other way
/// round (2026-12-09: the phone's model answered "I can't set up reminders or alarms" three
/// runs of three, labs/reply_bench p06): what follows "for" is read as `when_first` reads it.
/// A way of repeating the app does not do counts as a time here, so the task goes on the
/// list with its words and the reply says what can be repeated (`no_repeat_note`).
/// "I need to walk the dog every weekday at 7:30, can you remind me" is read the same way
/// when what is left says how often (2026-12-09, labs/reply_bench p05: the phone's model
/// answered "Added walk the dog every weekday at 7:30 to your to-do list." with no line, so
/// nothing was added, or made up a line of its own, or said it cannot set reminders). One
/// time asked for that way is left to the model, which wrote its line three runs of three.
pub fn alarm_task(message: &str) -> Option<String> {
    static ALARM: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(
        r"(?i)(?:,?\s*(?:and\s+)?(?:can|could|will|would)\s+you\s+|,?\s*(?:and\s+)?please\s+|,?\s*(?:and\s+)?)set\s+(?:up\s+)?(?:me\s+)?(?:up\s+)?(?:an?\s+|the\s+)?(?:alarm|timer|reminder)(?:\s+or\s+(?:an?\s+)?(?:alarm|timer|reminder))?(?:\s+for\s+(?:that|it|me|this))?(?:\s+please)?\s*\??"
    ).unwrap());
    // "..., can you remind me?", ". Remind me.", " can you remind me" closing the message.
    static REMIND: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(
        r"(?i)(?:\s*[,;.]\s*(?:(?:and|so)\s+)?(?:(?:can|could|will|would)\s+you\s+)?(?:please\s+)?|\s+(?:(?:and|so)\s+)?(?:can|could|will|would)\s+you\s+(?:please\s+)?)remind\s+me(?:\s+(?:of|about)\s+(?:that|it|this))?(?:\s+please)?[\s.!?]*$"
    ).unwrap());
    let m = message.trim().replace(['\u{2019}', '\u{2018}'], "'");
    let (found, often_only) = match ALARM.find(&m) { Some(f) => (f, false), None => (REMIND.find(&m)?, true) };
    let mut rest = format!("{} {}", &m[..found.start()], &m[found.end()..]).split_whitespace().collect::<Vec<_>>().join(" ");
    rest = rest.trim().trim_matches(|c: char| c == ',' || c == '.' || c == '!' || c == '?' || c.is_whitespace()).to_string();
    let low = rest.to_lowercase();
    let mut at = 0;
    for lead in ["hey zynk, ", "hey zynk ", "please ", "i'd like you to ", "i would like you to ", "i want you to ", "i need you to ", "i need to ", "i have to ", "i've got to ", "i got to ", "i gotta ", "i should ", "i must ", "remind me to ", "to "] { if low[at..].starts_with(lead) { at += lead.len(); } }
    let task = rest[at..].trim().trim_end_matches(" please").trim();
    if let Some(first) = low[at..].starts_with("for ").then(|| when_first(&rest[at + 4..])).flatten() { return Some(first); }
    let now = chrono::Local::now().naive_local();
    // "Every weekday at 7:30 I need to walk the dog": the when said first, then what is to
    // be done. Turned round, the way a task's own words carry it.
    let low_task = task.to_lowercase();
    let turned = ["i need to ", "i have to ", "i've got to ", "i got to ", "i gotta ", "i should ", "i must "].iter().find_map(|lead| {
        let i = low_task.find(&format!(" {lead}")).filter(|_| low_task.len() == task.len())?;
        let (when, what) = (task[..i].trim().trim_end_matches(','), task[i + lead.len() + 1..].trim());
        (what.chars().filter(|c| c.is_alphabetic()).count() >= 3 && crate::todo::only_a_time(when, now)).then(|| format!("{what} {when}"))
    });
    let task = turned.as_deref().unwrap_or(task);
    let often = !matches!(crate::todo::task_repeat(task), crate::todo::Repeats::No);
    let timed = often || (!often_only && crate::todo::task_time(task, now).is_some());
    if task.chars().filter(|c| c.is_alphabetic()).count() < 3 || !timed { return None; }
    Some(task.to_string())
}

/// The list name for "the kitchen" with no shelf said: kitchen_add files each thing by kitchen_place.
pub const KITCHEN: &str = "kitchen";

/// A name as the kitchen's lists can hold it: they are kept as one line with commas between
/// the entries, so a comma inside a name ("Planters, deluxe mixed nuts", as a barcode
/// lookup gives it) becomes a space.
pub fn kitchen_name(name: &str) -> String {
    name.replace(',', " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where a thing added "to the kitchen" is kept: the list of the Kitchen kit that already
/// offers it by name (potatoes and onions are in its cupboard list), else by the Grocery
/// kit's section for it: meat, fish, dairy and produce in the fridge, frozen things in the
/// freezer; anything else in the cupboard.
pub fn kitchen_place(thing: &str) -> &'static str {
    let low = thing.trim().to_lowercase();
    if low.starts_with("frozen ") { return crate::freezer::LIST; }
    if low.ends_with(" seasoning") || low.ends_with(" spice") || low.ends_with(" spices") { return "spices"; }
    if let Some(k) = get("kitchen") {
        for (id, list) in [("spices", "spices"), ("fridge", "fridge"), ("cupboard", "cupboard")] {
            if k.questions.iter().filter(|q| q.id == id).flat_map(|q| q.options.iter()).any(|o| o.eq_ignore_ascii_case(&low) || singular(&o.to_lowercase()) == singular(&low)) { return list; }
        }
    }
    match get("grocery").and_then(|g| filed_section(g, &low)).as_deref() {
        Some("meat and fish") | Some("dairy") | Some("produce") => "fridge",
        Some("frozen") => crate::freezer::LIST,
        _ => "cupboard",
    }
}

fn shelf_said(list: &str) -> &'static str { match list { "fridge" => "fridge", "spices" => "spice rack", "freezer" => "freezer", _ => "cupboard" } }

/// Puts things on one of the Kitchen kit's lists (the tick lists the window shows), as the
/// window's own add box does; a thing already there is not doubled. Returns what was added.
/// The freezer counts instead: "3 chilis" raises the chili count, and the entries touched
/// come back with their counts ("chili ×3").
/// The things said that are already where they would go, in the words of the reply: "eggs"
/// for a list that was named, "eggs in your fridge" for "to the kitchen". Read before the
/// add, so the reply can say them: "add rice and eggs to the kitchen" answered "Noted: rice
/// in your cupboard" and left the person wondering what became of the eggs (Matt,
/// 2026-12-09, KI-154). The freezer is left out: it counts, so a second one is one more.
pub async fn kitchen_already(pool: &SqlitePool, list: &str, things: &[String]) -> Vec<String> {
    if list == crate::freezer::LIST { return Vec::new(); }
    let answers = answers(pool, "kitchen").await;
    let on = |shelf: &str, t: &str| answers.get(shelf).and_then(|v| v.as_str()).unwrap_or("").split(',').any(|h| h.trim().eq_ignore_ascii_case(t));
    things.iter().filter_map(|t| {
        let shelf = if list == KITCHEN { kitchen_place(t) } else { list };
        if shelf == crate::freezer::LIST || !on(shelf, t) { return None; }
        Some(if list == KITCHEN { format!("{} in your {}", t, shelf_said(shelf)) } else { t.clone() })
    }).collect()
}

pub async fn kitchen_add(pool: &SqlitePool, list: &str, things: &[String]) -> Result<Vec<String>, String> {
    if list == crate::freezer::LIST {
        let said: Vec<(String, u32)> = things.iter().map(|t| crate::freezer::said(t)).collect();
        return Ok(crate::freezer::add(pool, &said).await?.iter().map(|(n, c)| crate::freezer::entry(n, *c)).collect());
    }
    // "To the kitchen": each thing on the list where it is kept; what comes back says where,
    // "chicken thighs in your fridge". A thing that sits on another shelf's list from before
    // moves, so it is not in the kitchen twice.
    if list == KITCHEN {
        let mut out = Vec::new();
        for shelf in ["fridge", crate::freezer::LIST, "spices", "cupboard"] {
            let here: Vec<String> = things.iter().filter(|t| kitchen_place(t) == shelf).cloned().collect();
            if here.is_empty() { continue; }
            if shelf != crate::freezer::LIST {
                let mut answers = answers(pool, "kitchen").await;
                let mut moved = false;
                for other in ["fridge", "spices", "cupboard"].into_iter().filter(|o| *o != shelf) {
                    let was: Vec<String> = answers.get(other).and_then(|v| v.as_str()).unwrap_or("").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                    let kept: Vec<String> = was.iter().filter(|h| !here.iter().any(|t| t.eq_ignore_ascii_case(h))).cloned().collect();
                    if kept.len() != was.len() { answers.insert(other.to_string(), serde_json::Value::String(kept.join(", "))); moved = true; }
                }
                if moved { set_answers(pool, "kitchen", &answers).await?; }
            }
            let added = Box::pin(kitchen_add(pool, shelf, &here)).await?;
            if !added.is_empty() { out.push(format!("{} in your {}", added.join(" and "), shelf_said(shelf))); }
        }
        return Ok(out);
    }
    let mut answers = answers(pool, "kitchen").await;
    let mut have: Vec<String> = answers.get(list).and_then(|v| v.as_str()).unwrap_or("").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let mut added = Vec::new();
    for t in things {
        if have.iter().any(|h| h.eq_ignore_ascii_case(t)) { continue; }
        have.push(t.clone()); added.push(t.clone());
    }
    if added.is_empty() { return Ok(added); }
    answers.insert(list.to_string(), serde_json::Value::String(have.join(", ")));
    set_answers(pool, "kitchen", &answers).await?;
    Ok(added)
}

/// "Buy bread", "pick up milk": a task that is really a thing to buy. With the Grocery kit
/// on, such a request is left to the model, which puts it on the Grocery list (bench case
/// x01, 2026-12-07: "remind me to buy bread" went on the To-do list as "buy bread").
pub fn shopping_task(task: &str) -> bool { shopping_item(task).is_some() }

/// The thing to buy in a task that is really shopping: "buy bread" is bread, "pick up some
/// milk" is milk. None for a task that is not shopping. "Get milk" is shopping; "get up early"
/// and "get the car inspected" are not: "get" counts when what follows is a thing the Grocery
/// kit knows where to file. Since 2026-12-07 (KI-129, Matt's test: "remind me to get bread"
/// went on the To-do list) the app itself puts the thing on the Grocery list when that kit is
/// on, instead of leaving the choice to the model.
pub fn shopping_item(task: &str) -> Option<String> {
    let t = task.trim().to_lowercase();
    let t = t.strip_suffix(" please").unwrap_or(&t).trim_end_matches(['.', '!']).to_string();
    let rest = if let Some(r) = ["buy ", "pick up ", "grab ", "purchase ", "order "].iter().find_map(|p| t.strip_prefix(p)) {
        r.to_string()
    } else if let Some(r) = t.strip_prefix("get ") {
        let r = r.trim_start_matches("some ").trim_start_matches("more ");
        if !get("grocery").map_or(false, |g| filed_section(g, r).is_some()) { return None; }
        r.to_string()
    } else { return None };
    let rest = rest.trim_start_matches("some ").trim_start_matches("more ").trim_start_matches("the ").trim();
    // "Buy bread at the store", "pick up milk on the way home": the thing stops at the place.
    let rest = [" at the ", " at ", " from the ", " from ", " on the way", " on my way", " when ", " before ", " after "].iter()
        .filter_map(|m| rest.find(m)).min().map(|i| &rest[..i]).unwrap_or(rest).trim();
    if rest.chars().filter(|c| c.is_alphabetic()).count() < 2 { return None; }
    Some(rest.to_string())
}

/// What is said when a reply was the kit's example and nothing could be made of the message.
pub const LOST_THREAD: &str = "Sorry, I lost my thread there. Could you say that again?";

/// The app's check of a reply against copying, before anything is applied (see above).
/// `todo_sent`: the To-do kit's instructions went with the message. The reply's text is
/// emptied when it is the example or the instructions read back, so that what the app did
/// is what is said. Returns a line for the log for each thing it changed.
pub fn mend_copied_reply(message: &str, todo_sent: bool, text: &mut String, actions: &mut Vec<KitAction>) -> Vec<String> {
    let mut log: Vec<String> = drop_copied_examples(message, actions).into_iter().map(|d| format!("not applied, the reply copied the kit's example: {d}")).collect();
    let t = text.trim();
    let recited = (t.contains("User:") && t.contains("Reply:")) || t.contains(" kit is on.") || t.contains(" is on. The user keeps") || t.contains("The user keeps a ");
    if recited {
        log.push("the reply read the kit's instructions or example back; not shown".into());
        text.clear();
        // Such a reply often writes its line twice, once inside what it read back.
        let mut seen: Vec<(String, String, Vec<String>)> = Vec::new();
        actions.retain(|a| { let k = (a.kit.clone(), a.verb.clone(), a.fields.iter().map(|f| f.trim().to_lowercase()).collect::<Vec<_>>()); if seen.contains(&k) { false } else { seen.push(k); true } });
    }
    let has_add = actions.iter().any(|a| matches!(a.verb.as_str(), "add" | "need" | "needed" | "log"));
    if todo_sent && !has_add {
        if let Some(task) = todo_asked(message) {
            // The reply's own sentence, if any, was about something else.
            if !log.is_empty() || actions.is_empty() { text.clear(); }
            log.push(format!("todo: the message asks for a task in plain words and the reply added none; added by the app: {task}"));
            actions.push(KitAction { kit: "todo".into(), verb: "add".into(), fields: vec![task] });
        }
    }
    if !log.is_empty() && actions.is_empty() && text.trim().is_empty() { text.push_str(LOST_THREAD); }
    log
}

/// A task as it is read out: its words, and its time when it has one ("Walk, at 1:00 PM
/// today", "Write the blog post, every Friday at 9:00 AM").
fn task_words_with_time(i: &KitItem) -> String {
    if let Some(every) = &i.repeat { return format!("{}, {}", i.name, every); }
    match i.due.and_then(crate::todo::local) {
        Some(at) => format!("{}, at {}", i.name, crate::todo::when_words(at, chrono::Local::now().naive_local())),
        None => i.name.clone(),
    }
}

/// A task as it was added: its row, the name kept, the time said for it when one was (for a
/// task that repeats, its next ring), how often when it repeats, and whether its words asked
/// for a way of repeating the app does not do (it then has no time at all).
#[derive(Debug, Clone, PartialEq)]
pub struct AddedTask { pub id: i32, pub name: String, pub due: Option<i64>, pub every: Option<crate::todo::Repeat>, pub not_repeated: bool }

impl AddedTask {
    /// What the app says it will do about it, when it will ring.
    pub fn reminder(&self) -> Option<Reminder> {
        self.due.map(|at| Reminder { name: self.name.clone(), at, every: self.every.map(|r| crate::todo::rule_words(&r, Some(at))) })
    }
}

/// A reminder that was set: the task, its next ring, and how often when it repeats
/// ("every Friday at 9:00 AM", "every other Friday at 9:00 AM, next on December 11").
#[derive(Debug, Clone, PartialEq)]
pub struct Reminder { pub name: String, pub at: i64, pub every: Option<String> }

/// What was said about a task's time when it was added.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum When { Nothing, Once(i64), Every(crate::todo::Repeat) }

/// A task as its line and the message give it, before anything is written: the name to
/// keep, its time, and whether a repeat was asked for in a way the app does not do.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskRead { pub name: String, pub when: When, pub not_repeated: bool }

/// Read a to-do task's name and time (todo.rs). How often comes first ("write the blog post
/// every Friday at nine" is the task "write the blog post", every Friday at 9), then one
/// time ("walk at 1 pm today" is the task "walk"). Each is looked for in the task's own
/// words, then in whatever else the line carried (`extra`), then in `said`, the message that
/// asked for it, when the caller knows the message is about this one task.
pub fn read_task(text: &str, extra: &[String], said: Option<&str>, now: chrono::NaiveDateTime) -> TaskRead {
    use crate::todo::Repeats;
    use chrono::Timelike;
    let elsewhere = [extra.join(" "), said.unwrap_or("").to_string()];
    let plain = |not_repeated: bool| TaskRead { name: text.to_string(), when: When::Nothing, not_repeated };
    match crate::todo::task_repeat(text) {
        Repeats::Every(name, rule) => {
            // The phone's model sometimes adds "PM" to an hour the person said bare: "every
            // weekday at 7:30" came back as "every weekday at 7:30 PM" in one run of three
            // (labs/reply_bench p05, 2026-12-09). When the message itself says how often, on
            // the same days at the same reading of the clock, its half of the day is the
            // person's own and stands.
            let rule = match said.and_then(crate::todo::repeat_in) {
                Some(Ok(theirs)) if theirs.days == rule.days && theirs.period == rule.period && theirs.minute == rule.minute && theirs.hour % 12 == rule.hour % 12 => theirs,
                _ => rule,
            };
            TaskRead { name, when: When::Every(rule), not_repeated: false }
        }
        // A way of repeating the app does not do: the words stay, and no time is read from them.
        Repeats::NotDone => plain(true),
        Repeats::No => {
            // The task's words may name one time ("call Bob at 3 pm") while the rest of the
            // line or the message says how often. That is this task's when the clock times
            // agree (the model wrote "at 9 AM on Friday" for "every Friday at nine") or the
            // task names none; a different hour is about something else, and the task's own
            // time stands. An hour with no morning or afternoon to it is read one way for one
            // time (the 7:30 that comes next) and another for a repeat (7:30 in the morning),
            // so "walk the dog at 7:30" under "every weekday at 7:30 I need to walk the dog"
            // is the same clock (labs/reply_bench p05, a cloud model, one run of three). Two
            // clocks that each say their half of the day must say the same one.
            let own = crate::todo::task_time(text, now);
            let own_half = crate::todo::half_of_day_said(text);
            let agrees = |h: u32, m: u32, half: bool| own.as_ref().map_or(true, |t| t.at.minute() == m && (t.at.hour() == h || (t.at.hour() % 12 == h % 12 && !(own_half && half))));
            let once = |at: Option<chrono::NaiveDateTime>| at.and_then(crate::todo::epoch).map_or(When::Nothing, When::Once);
            match elsewhere.iter().find_map(|s| crate::todo::repeat_in(s).map(|r| (r, crate::todo::half_of_day_said(s)))) {
                Some((Ok(rule), half)) if agrees(rule.hour, rule.minute, half) => TaskRead { name: crate::todo::name_without_time(text, now), when: When::Every(rule), not_repeated: false },
                Some((Err((h, m)), half)) if agrees(h, m, half) => plain(true),
                _ => match own {
                    Some(t) => TaskRead { name: t.name, when: once(Some(t.at)), not_repeated: false },
                    None => TaskRead { name: text.to_string(), when: once(elsewhere.iter().find_map(|s| crate::todo::time_in(s, now))), not_repeated: false },
                },
            }
        }
    }
}

/// Add a to-do task, reading its name and its time from its line and the message (`read_task`).
pub async fn add_task(pool: &SqlitePool, user_id: &str, kit: &Kit, text: &str, extra: &[String], said: Option<&str>) -> Result<AddedTask, String> {
    add_task_at(pool, user_id, kit, text, extra, said, chrono::Local::now().naive_local()).await
}

/// The same, with `now` the moment to count "in 2 minutes" from.
pub async fn add_task_at(pool: &SqlitePool, user_id: &str, kit: &Kit, text: &str, extra: &[String], said: Option<&str>, now: chrono::NaiveDateTime) -> Result<AddedTask, String> {
    let TaskRead { name, when, not_repeated } = read_task(text, extra, said, now);
    let id = add_item(pool, user_id, kit, &name, None, None, None).await?;
    let (due, every) = set_when(pool, id, &when, crate::todo::epoch(now).unwrap_or_else(|| chrono::Utc::now().timestamp())).await?;
    // A time that was only kept, not said, is not said back.
    let due = if matches!(when, When::Nothing) && every.is_none() { None } else { due };
    Ok(AddedTask { id, name: clean_name(&name), due, every, not_repeated })
}

/// Write a task's time after it was added or named again. A time said now takes the place
/// of the old one and of a repeat; a repeat said now takes the place of both. With nothing
/// said, a task that repeats keeps its rule and rings at the next time that comes round,
/// and any other task keeps a time still ahead and loses one that has gone by. Returns the
/// time the row now holds and its rule.
async fn set_when(pool: &SqlitePool, memory_id: i32, when: &When, now: i64) -> Result<(Option<i64>, Option<crate::todo::Repeat>), String> {
    let raw: Option<String> = sqlx::query_scalar("SELECT tags FROM memories WHERE id = ?").bind(memory_id).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    let Some(raw) = raw else { return Err("no such item".into()) };
    let mut tags = parse_tags(&raw);
    let had: Option<i64> = tag_value(&tags, "due:").and_then(|v| v.parse().ok());
    let (due, every) = match when {
        When::Every(rule) => {
            // Every other week said again of a task that already comes back that way keeps
            // its weeks; said for the first time, it starts with the first ring still ahead.
            let rule = match crate::todo::repeat_of(&tags) {
                Some(kept) if kept.same_but_for_weeks(rule) => kept,
                _ => crate::todo::starting(rule, now),
            };
            (crate::todo::ring_after(&rule, now), Some(rule))
        }
        When::Once(at) => (Some(*at), None),
        When::Nothing => match crate::todo::repeat_of(&tags) {
            Some(rule) => (crate::todo::ring_after(&rule, now), Some(rule)),
            None => (had.filter(|h| *h > now), None),
        },
    };
    let before = tags.clone();
    replace_tag(&mut tags, "due:", due.map(|d| d.to_string()).as_deref());
    replace_tag(&mut tags, "repeat:", every.map(|r| r.tag()).as_deref());
    if tags != before { write_tags(pool, memory_id, &tags).await?; }
    Ok((due, every))
}

/// Give a task a time, or take its time away (`at` None). `only_if_past`: with no new time,
/// leave a time that is still ahead where it is. A time given or taken away by hand ends a
/// repeat: "Stop repeating" in the list window leaves a plain task.
pub async fn set_due(pool: &SqlitePool, memory_id: i32, at: Option<i64>, only_if_past: bool) -> Result<(), String> {
    let raw: Option<String> = sqlx::query_scalar("SELECT tags FROM memories WHERE id = ?").bind(memory_id).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    let Some(raw) = raw else { return Err("no such item".into()) };
    let mut tags = parse_tags(&raw);
    let had: Option<i64> = tag_value(&tags, "due:").and_then(|v| v.parse().ok());
    let repeats = tags.iter().any(|t| t.starts_with("repeat:"));
    if at.is_none() && !repeats && (had.is_none() || (only_if_past && had.map_or(false, |h| h > chrono::Utc::now().timestamp()))) { return Ok(()); }
    if at == had && !repeats { return Ok(()); }
    replace_tag(&mut tags, "due:", at.map(|a| a.to_string()).as_deref());
    replace_tag(&mut tags, "repeat:", None);
    // Ticked and waiting to come back, it was on its way to the list: it is on it now.
    if repeats && tags.iter().any(|t| t == "bought") { set_state_tags(&mut tags, "needed"); }
    write_tags(pool, memory_id, &tags).await
}

/// What the reminder form in the To-do window hands over (Matt, 2026-12-10: "You should be
/// able to go in and create a reminder and select, like you do in a scheduling app, how often
/// you want it to repeat, some notes to go along with it, what you want the reminder to say
/// when it's spoken"). `at`: the day and time chosen, seconds since 1970; for a task that
/// repeats, the first day it may ring. `repeat`: a rule as its tag keeps it, or nothing.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct ReminderForm {
    pub name: String,
    #[serde(default)] pub at: Option<i64>,
    #[serde(default)] pub repeat: Option<String>,
    #[serde(default)] pub note: Option<String>,
    #[serde(default)] pub say: Option<String>,
}

/// The longest note and the longest spoken line kept: a note is read, a line is listened to.
pub const NOTE_MAX: usize = 500;
pub const SAY_MAX: usize = 200;

fn one_line(text: Option<&str>, max: usize) -> Option<String> {
    let t: String = text.unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() { None } else { Some(t.chars().take(max).collect()) }
}

/// Save what the reminder form holds: a new task (`memory_id` None) or a change to one.
/// The name is kept as typed, never read for a time: the form's own fields say when. A rule
/// starts with its first ring at or after the chosen day and time, or after now when that
/// has gone by. With neither a time nor a rule the task is a plain one, which may still
/// carry notes. Returns the task's row.
pub async fn save_reminder(pool: &SqlitePool, user_id: &str, kit: &Kit, memory_id: Option<i32>, form: &ReminderForm, now: i64) -> Result<i32, String> {
    let name = clean_name(&form.name);
    if name.is_empty() { return Err("Give the reminder a name.".into()); }
    let rule = match form.repeat.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
        Some(tag) => Some(crate::todo::Repeat::from_tag(tag).ok_or_else(|| format!("unknown way of repeating: {tag}"))?),
        None => None,
    };
    let id = match memory_id {
        None => add_item(pool, user_id, kit, &name, None, None, None).await?,
        Some(id) => {
            let row: Option<(Option<String>, String)> = sqlx::query_as("SELECT title, tags FROM memories WHERE id = ?").bind(id).fetch_optional(pool).await.map_err(|e| e.to_string())?;
            let Some((title, raw)) = row else { return Err("no such item".into()) };
            let tags = parse_tags(&raw);
            if !tags.iter().any(|t| *t == kit_tag(kit)) { return Err("not a task of this list".into()); }
            if title.as_deref().map(str::trim) != Some(name.as_str()) {
                let section = tag_value(&tags, "section:").unwrap_or("other").to_string();
                sqlx::query("UPDATE memories SET title = ?, content = ? WHERE id = ?").bind(&name).bind(format!("{} — {}", name, section)).bind(id)
                    .execute(pool).await.map_err(|e| e.to_string())?;
            }
            id
        }
    };
    let raw: Option<String> = sqlx::query_scalar("SELECT tags FROM memories WHERE id = ?").bind(id).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    let mut tags = parse_tags(&raw.ok_or("no such item")?);
    let (due, rule) = match rule {
        Some(rule) => {
            let from = form.at.filter(|a| *a > now).map_or(now, |a| a - 1);
            let rule = crate::todo::starting(&rule, from);
            (crate::todo::ring_after(&rule, from), Some(rule))
        }
        None => (form.at, None),
    };
    replace_tag(&mut tags, "due:", due.map(|d| d.to_string()).as_deref());
    replace_tag(&mut tags, "repeat:", rule.map(|r| r.tag()).as_deref());
    replace_tag(&mut tags, "note:", one_line(form.note.as_deref(), NOTE_MAX).as_deref());
    replace_tag(&mut tags, "say:", one_line(form.say.as_deref(), SAY_MAX).as_deref());
    // A new time or rule for a task that was ticked and waiting to come back: it waits for
    // the new ring. Any other ticked or removed task that is given a time is to do again.
    if due.map_or(false, |d| d > now) && rule.is_none() && !tags.iter().any(|t| t == "needed") { set_state_tags(&mut tags, "needed"); }
    write_tags(pool, id, &tags).await?;
    Ok(id)
}

/// What the app says after a reply that set reminders: "I'll remind you at 1:00 PM today.",
/// "I'll remind you every Friday at 9:00 AM."
pub fn reminder_note(set: &[Reminder]) -> Option<String> {
    let now = chrono::Local::now().naive_local();
    let words = |r: &Reminder| match &r.every {
        Some(every) => Some(every.clone()),
        None => crate::todo::local(r.at).map(|l| format!("at {}", crate::todo::when_words(l, now))),
    };
    match set {
        [] => None,
        [one] => words(one).map(|w| format!("I'll remind you {w}.")),
        many => Some(format!("I'll remind you: {}.", many.iter().filter_map(|r| words(r).map(|w| format!("{} {w}", r.name))).collect::<Vec<_>>().join("; "))),
    }
}

/// What the app says when a task's words asked for a way of repeating it does not do
/// ("every three months on the 1st at 9", "every month at 9" with no day): the task is on
/// the list with its words and no reminder.
pub fn no_repeat_note(tasks: &[String]) -> Option<String> {
    match tasks.len() {
        0 => None,
        1 => Some("I can repeat a reminder every day, on days of the week, every other week, on a day of every month or on a date every year, at one time of day. This one is on the list with no reminder.".to_string()),
        _ => Some("I can repeat a reminder every day, on days of the week, every other week, on a day of every month or on a date every year, at one time of day. These are on the list with no reminder.".to_string()),
    }
}

/// "Added milk and eggs to your grocery list.", "Added call the dentist to your to-do list."
pub fn added_to(what: &str, list: &str) -> String {
    let what = what.trim().trim_end_matches('.');
    // A task is said as it is done, not as a title: "Added call the dentist to ...".
    let mut c = what.chars();
    let said = match c.next() { Some(f) if list.starts_with("to-do") && !what.split_whitespace().next().map_or(false, |w| w.len() > 1 && w.chars().all(|ch| ch.is_uppercase())) => f.to_lowercase().collect::<String>() + c.as_str(), _ => what.to_string() };
    format!("Added {} to your {}.", said, list)
}

pub fn describe(actions: &[KitAction]) -> String {
    // The food log's lines are said back by the app with their numbers (diet::logged_note).
    let names = |kits: &dyn Fn(&str) -> bool, verbs: &[&str]| -> Vec<String> {
        actions.iter().filter(|a| a.kit != "diet" && kits(&a.kit) && verbs.contains(&a.verb.as_str())).filter_map(|a| a.fields.first().map(|s| (a, s.trim()))).map(|(a, s)| {
            // A task's time is said by the reminder note, not here ("Added stretch to your to-do list.", then "I'll remind you at ...").
            if a.kit == "todo" { crate::todo::name_without_time(s, chrono::Local::now().naive_local()) } else { s.to_string() }
        }).filter(|s| !s.is_empty()).collect()
    };
    let join = |v: Vec<String>| -> String {
        match v.len() { 0 => String::new(), 1 => v[0].clone(), n => format!("{} and {}", v[..n - 1].join(", "), v[n - 1]) }
    };
    let mut parts = Vec::new();
    // Which list a thing went on is said (Matt, 2026-12-08: "it said added or something like
    // that. It should say added to the to-do list or added to your grocery list").
    const ADD: &[&str] = &["add", "need", "needed"];
    for (kit, list) in [("grocery", "grocery list"), ("todo", "to-do list")] {
        let a = join(names(&|k| k == kit, ADD)); if !a.is_empty() { parts.push(added_to(&a, list)); }
    }
    let a = join(names(&|k| k != "grocery" && k != "todo", ADD)); if !a.is_empty() { parts.push(format!("Added {}.", a)); }
    let b = join(names(&|_| true, &["bought", "got", "done"])); if !b.is_empty() { parts.push(format!("Checked off {}.", b)); }
    let planned = actions.iter().filter(|a| a.kit == "kitchen" && a.verb == "plan").count();
    if planned == 1 { parts.push("Planned one dinner. It is in the Kitchen window.".into()); }
    // Several at once is a week that was asked for: they are suggestions (meals::plan_suggest), named here
    // because this sentence is all the reply there is.
    else if planned > 1 {
        let dishes = join(actions.iter().filter(|a| a.kit == "kitchen" && a.verb == "plan").filter_map(|a| a.fields.get(1).map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect());
        parts.push(format!("Here are {} dinners for the week: {}.", planned, dishes));
    }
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
    pub refused: usize,
    /// To-do tasks added with a time: the task, its time, and how often when it repeats (todo.rs).
    pub reminders: Vec<Reminder>,
    /// To-do tasks whose words asked for a way of repeating the app does not do.
    pub not_repeated: Vec<String>,
    /// Dinners written as suggestions for a week that was asked for (meals::plan_suggest).
    pub suggested: usize }

/// Apply the actions to the memory rows.
/// `message`: what the user wrote this turn, when there is one; the food log checks its
/// lines against it (diet::said_they_ate).
pub async fn apply_actions(pool: &SqlitePool, user_id: &str, actions: &[KitAction], message: Option<&str>) -> Applied {
    apply_actions_at(pool, user_id, actions, message, chrono::Local::now().naive_local()).await
}

/// The same, with `now` the moment the message arrived: "remind me in 2 minutes" counts from
/// then, not from when the reply ended (a slow model made the reminder late by the length
/// of its reply, 2026-12-07).
pub async fn apply_actions_at(pool: &SqlitePool, user_id: &str, actions: &[KitAction], message: Option<&str>, now: chrono::NaiveDateTime) -> Applied {
    let mut done = Vec::new();
    let mut removed = Vec::new();
    let mut logged = Vec::new();
    let mut unlogged = Vec::new();
    let mut changed = Vec::new();
    let mut not_in_log = Vec::new();
    let mut refused = 0;
    let mut reminders = Vec::new();
    let mut not_repeated = Vec::new();
    let mut suggested = 0usize;
    // The message's own time belongs to a task only when the reply added one task and no more.
    let lone_task = actions.iter().filter(|a| a.kit == "todo" && matches!(a.verb.as_str(), "add" | "need" | "needed")).count() == 1;
    // One thing put on a list by the whole reply: what the message says is left is about it.
    let lone_grocery = actions.iter().filter(|a| matches!(a.verb.as_str(), "add" | "need" | "needed" | "out")).count() == 1;
    for a in actions {
        let Some(kit) = get(&a.kit) else { done.push(format!("unknown kit {}", a.kit)); continue };
        let item = a.fields.first().map(|s| s.trim()).unwrap_or("");
        if item.is_empty() { done.push(format!("{} {}: no item named", kit.id, a.verb)); continue; }
        // A kit without action lines has nothing to change (the model wrote "[kit:kitchen add | eggs | out]"
        // beside the Grocery line in the bench, 2026-12-06; it would have made a stray row).
        // With one exception: "[kit:kitchen add | eggs | out]" for "we're out of eggs" means what the
        // Kitchen kit says it means, eggs go on the Grocery list, when that kit is on.
        // "[kit:kitchen plan | Monday | chili]": a dinner planned for a day (meals.rs, 2026-12-07).
        if kit.id == "kitchen" && a.verb == "plan" {
            // The week of dinners is set aside (meals::WEEK_PLAN_IN_APP): the line is not applied.
            if !crate::meals::week_plan_on() { done.push("kitchen plan: the week of dinners is set aside; the line was not applied".into()); continue; }
            let dish = a.fields.get(1).map(|s| s.trim()).unwrap_or("");
            // A whole week asked for ("plan my week") is written as suggestions, for the person
            // to keep or drop in the Kitchen window; one dinner named for one day ("plan chili
            // for Monday") is a plan at once (Matt, 2026-12-18).
            let whole_week = message.map_or(false, crate::meals::plan_asked);
            match crate::meals::day_from(item, now.date()) {
                Some(day) if !dish.is_empty() && whole_week => match crate::meals::plan_suggest(pool, user_id, day, dish).await {
                    Ok(Some(p)) => { suggested += 1; done.push(format!("kitchen: suggested {} for {}", p.dish, p.day)) }
                    Ok(None) => done.push(format!("kitchen: {} has a dinner chosen already; the suggestion is dropped", day)),
                    Err(e) => done.push(format!("plan failed: {}", e)),
                },
                Some(day) if !dish.is_empty() => match crate::meals::plan_set(pool, user_id, day, dish).await {
                    Ok(p) => done.push(format!("kitchen: planned {} for {}", p.dish, p.day)),
                    Err(e) => done.push(format!("plan failed: {}", e)),
                },
                _ => done.push(format!("kitchen plan: no day or no dish in '{}' | '{}'", item, dish)),
            }
            continue;
        }
        if kit.actions.is_none() {
            let grocery = get("grocery").filter(|_| kit.id == "kitchen" && matches!(a.verb.as_str(), "add" | "need" | "needed" | "out"));
            match grocery {
                Some(g) if is_enabled(pool, "grocery").await => match add_grocery(pool, user_id, g, item, None, None, None, message, lone_grocery).await {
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
                    // Calories stated for a food already in the log, where the message does not say
                    // more of that food was eaten, put that entry right (KI-143): "No, the chili is
                    // only 600", and "The bowl of chili is about 600 calories and I'm also having a
                    // cup of yogurt", whose chili is a correction and whose yogurt is logged. The
                    // number is the message's own when a part of it states one, else the line's.
                    if let Some(m) = message {
                        let yesterday = p.day == (crate::diet::today() - chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
                        let fix = crate::diet::clause_fix(m, &p.food).filter(|_| !crate::diet::says_more_eaten_of(m, &p.food)).or_else(|| p.stated.as_ref().filter(|n| n.kcal > 0.0 && !crate::diet::says_more_eaten_of(m, &p.food))
                            .map(|n| crate::diet::KcalFix { kcal: n.kcal, not: None, food: p.food.clone(), yesterday, outright: false }));
                        if let Some(fix) = fix {
                            match crate::diet::apply_stated_fix(pool, user_id, &fix, p.stated.as_ref().filter(|n| (n.kcal - fix.kcal).abs() < 0.5)).await {
                                Ok(Some((e, was))) if (was - e.numbers.kcal).abs() >= 0.5 => { done.push(format!("diet: {} put right, {} kcal (was {})", e.food, e.numbers.kcal.round(), was.round())); changed.push(e); continue; }
                                Ok(Some((e, _))) if crate::diet::clause_fix(m, &p.food).is_some() => { done.push(format!("diet: {} already says {} kcal; nothing logged", e.food, e.numbers.kcal.round())); continue; }
                                _ => {}
                            }
                        }
                    }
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
                    let mut p = crate::diet::read_fields(item, &rest);
                    if let (Some(m), Some(n)) = (message, &p.stated) { if !crate::diet::stated_by_user(m, n) { p.stated = None; } }
                    // "Change the chili to 600 calories", in a message that says more besides: the
                    // calories are what changes (until 2026-12-08 a change knew only amounts, the
                    // line did nothing, and the reply still said the chili was corrected).
                    let yesterday = p.day == (crate::diet::today() - chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
                    let fix = message.and_then(|m| crate::diet::clause_fix(m, &p.food)).or_else(|| p.stated.as_ref().filter(|n| n.kcal > 0.0)
                        .map(|n| crate::diet::KcalFix { kcal: n.kcal, not: None, food: p.food.clone(), yesterday, outright: true }));
                    if let Some(fix) = fix {
                        match crate::diet::apply_stated_fix(pool, user_id, &fix, p.stated.as_ref().filter(|n| (n.kcal - fix.kcal).abs() < 0.5)).await {
                            Ok(Some((e, was))) => { done.push(format!("diet: {} put right, {} kcal (was {})", e.food, e.numbers.kcal.round(), was.round())); changed.push(e); }
                            Ok(None) => { done.push(format!("diet: {} was not in the log for today or yesterday", p.food)); not_in_log.push(p.food.clone()); }
                            Err(e) => done.push(format!("diet change failed: {}", e)),
                        }
                        continue;
                    }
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
            // "[kit:todo add | get bread]" with the Grocery kit on: bread goes on the Grocery list (KI-129).
            "add" | "need" | "needed" if kit.id == "todo" && shopping_item(item).is_some() && is_enabled(pool, "grocery").await => {
                let thing = shopping_item(item).unwrap_or_default();
                match get("grocery") {
                    Some(g) => add_grocery(pool, user_id, g, &thing, None, None, None, message, lone_grocery).await.map(|_| format!("grocery: added {} (asked for as a task)", thing)),
                    None => Err("the Grocery kit is not shipped".to_string()),
                }
            }
            "add" | "need" | "needed" if kit.id == "todo" => add_task_at(pool, user_id, kit, item, &a.fields[1..], message.filter(|_| lone_task), now).await.map(|t| {
                if let Some(r) = t.reminder() { reminders.push(r); }
                if t.not_repeated { not_repeated.push(t.name.clone()); }
                format!("todo: added {}{}", t.name, if t.every.is_some() { ", repeating" } else if t.due.is_some() { " with a time" } else if t.not_repeated { ", a repeat that is not done: no time" } else { "" })
            }),
            "add" | "need" | "needed" if kit.id == "grocery" => add_grocery(pool, user_id, kit, item, a.fields.get(1).map(|s| s.as_str()), a.fields.get(2).map(|s| s.as_str()), a.fields.get(3).map(|s| s.as_str()), message, lone_grocery).await.map(|_| format!("{}: added {}", kit.id, item)),
            "add" | "need" | "needed" => add_item(pool, user_id, kit, item, a.fields.get(1).map(|s| s.as_str()), a.fields.get(2).map(|s| s.as_str()), a.fields.get(3).map(|s| s.as_str())).await.map(|_| format!("{}: added {}", kit.id, item)),
            "bought" | "got" | "done" => set_state_by_name(pool, user_id, kit, item, "bought").await.map(|n| format!("{}: {} bought ({} row)", kit.id, item, n)),
            "remove" | "delete" | "drop" => remove_by_name(pool, user_id, kit, item).await.map(|n| { if n > 0 { removed.push(item.to_string()); } format!("{}: removed {} ({} row)", kit.id, item, n) }),
            other => Err(format!("{}: unknown action '{}'", kit.id, other)),
        };
        match r { Ok(s) => done.push(s), Err(e) => done.push(format!("{} failed: {}", a.verb, e)) }
    }
    Applied { log: done, removed, logged, unlogged, changed, not_in_log, refused, reminders, not_repeated, suggested }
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
    /// A grocery item that is on the list and not yet gone from the kitchen (the `low` tag,
    /// 2026-12-09): running low, still some. Only a needed item can be low.
    #[serde(default)] pub low: bool,
    /// A to-do task's time, in seconds since 1970 (the `due:` tag; todo.rs, 2026-12-07). For
    /// a task that repeats: its next ring.
    #[serde(default)] pub due: Option<i64>,
    /// How often a to-do task comes back, as the list says it ("every Friday at 9:00 AM";
    /// the `repeat:` tag, todo.rs, 2026-12-09). Such a task that was ticked has the state
    /// `bought` while it waits and `needed` again from its next ring on, with nothing written.
    #[serde(default)] pub repeat: Option<String>,
    /// The rule itself, as its tag keeps it ("fri@09:00", "monthly-15@09:00"): what the
    /// reminder form in the To-do window shows again when a task is changed (2026-12-10).
    #[serde(default)] pub repeat_rule: Option<String>,
    /// Notes kept with a to-do task (the `note:` tag): shown under it and on its alarm.
    #[serde(default)] pub note: Option<String>,
    /// What is said aloud when the task's reminder rings, in place of "Reminder:" and the
    /// task's words (the `say:` tag).
    #[serde(default)] pub say: Option<String>,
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
    // A task that repeats (todo.rs): ticked, it is back on the list from the moment of its
    // next ring, on every device, with no write; its time is the next ring.
    let rule = crate::todo::repeat_of(tags);
    let kept: Option<i64> = tag_value(tags, "due:").and_then(|v| v.parse().ok());
    let now = chrono::Utc::now().timestamp();
    let state = if state == "bought" && rule.is_some() && kept.map_or(true, |d| d <= now) { "needed" } else { state };
    let due = match &rule { Some(r) if state != "removed" => crate::todo::next_ring(r, kept, now), _ => kept };
    KitItem {
        id,
        name: title.unwrap_or_default(),
        section: tag_value(tags, "section:").unwrap_or("other").to_string(),
        quantity: tag_value(tags, "qty:").map(str::to_string),
        price: tag_value(tags, "price:").map(str::to_string),
        state: state.into(),
        cart_since: if state == "needed" { tag_value(tags, "cart:").map(str::to_string) } else { None },
        low: state == "needed" && tags.iter().any(|t| t == "low"),
        last_bought: tag_value(tags, "last_bought:").map(str::to_string),
        bought_count: tag_value(tags, "bought_count:").and_then(|v| v.parse().ok()).unwrap_or(0),
        due,
        repeat: rule.map(|r| crate::todo::rule_words(&r, due)),
        repeat_rule: rule.map(|r| r.tag()),
        note: tag_value(tags, "note:").map(str::to_string),
        say: tag_value(tags, "say:").map(str::to_string),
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
    rows.into_iter().map(|(id, title, tags, c, u)| item_from_row(id, title, &parse_tags(&tags), c, u)).map(|mut i| {
        // An item filed under "other" before the kit had its table is shown where the table puts it.
        if i.section == "other" { if let Some(s) = filed_section(kit, &i.name) { i.section = s; } }
        i
    }).collect()
}

/// The section as the kit names it, or "other".
fn normalise_section(kit: &Kit, section: Option<&str>) -> String {
    let s = section.unwrap_or("").trim().to_ascii_lowercase();
    if kit.sections.is_empty() { return if s.is_empty() { "other".into() } else { s }; }
    kit.sections.iter().find(|k| **k == s)
        .or_else(|| kit.sections.iter().find(|k| !s.is_empty() && (k.contains(&s) || s.contains(k.as_str()))))
        .cloned().unwrap_or_else(|| "other".to_string())
}

// ── where an item is filed ───────────────────────────────────────────────────
// Matt, 2026-12-07, with his list on the screen: "a lot of things that are going into other
// should probably go into pantry". Of sixteen items on it eight were under "other": nuts,
// beef stock, black pepper, sliced cheddar, keto mayo, Powerade zero. Three ways led there.
// An item typed into the list window was added with no section at all; so was one the
// Kitchen window or the app's own "we're out of" check added; and the phone's model, asked
// for the section in its change line, wrote "other" for what it did not place (Powerade
// went to drinks, Powerade zero to other). So the kit's file now carries a table of common
// things and where each belongs, and the app files by it on every one of those ways. The
// model's section counts only for a name the table does not know.

fn singular(w: &str) -> String {
    for (suf, with) in [("ies", "y"), ("oes", "o"), ("ches", "ch"), ("shes", "sh"), ("sses", "ss"), ("xes", "x")] {
        if w.len() > suf.len() + 1 && w.ends_with(suf) { return format!("{}{}", &w[..w.len() - suf.len()], with); }
    }
    if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") { return w[..w.len() - 1].to_string(); }
    w.to_string()
}

/// The section the kit's own table files this name under; None when the table does not
/// know it. The longest phrase of the table found in the name decides ("peanut butter" is
/// pantry, not dairy); of two as long, the one written exactly as in the table ("peppers"
/// are produce, "pepper" is pantry); then the one later in the name, where English puts
/// the thing itself ("beef stock" is stock, "orange juice" is juice). A word marked `^` in
/// the table settles it wherever it stands ("frozen vegetables", "canned tomatoes").
pub fn filed_section(kit: &Kit, name: &str) -> Option<String> {
    if kit.filing.is_empty() { return None; }
    let low = name.to_lowercase();
    let raw: Vec<&str> = low.split(|c: char| !(c.is_alphanumeric() || c == '-')).filter(|w| !w.is_empty()).collect();
    if raw.is_empty() { return None; }
    let sing: Vec<String> = raw.iter().map(|w| singular(w)).collect();
    for (section, words) in &kit.filing {
        if words.iter().filter_map(|w| w.strip_prefix('^')).any(|first| raw.contains(&first)) { return Some(section.clone()); }
    }
    let mut best: Option<((usize, bool, usize), &String)> = None;   // (words in the phrase, written exactly, where it ends)
    for (section, words) in &kit.filing {
        for w in words.iter().filter(|w| !w.starts_with('^')) {
            let w = w.to_lowercase();
            let phrase: Vec<&str> = w.split_whitespace().collect();
            if phrase.is_empty() || phrase.len() > raw.len() { continue; }
            let phrase_sing: Vec<String> = phrase.iter().map(|x| singular(x)).collect();
            for start in 0..=raw.len() - phrase.len() {
                let exact = (0..phrase.len()).all(|i| raw[start + i] == phrase[i]);
                if !exact && !(0..phrase.len()).all(|i| sing[start + i] == phrase_sing[i]) { continue; }
                let key = (phrase.len(), exact, start + phrase.len());
                if best.as_ref().map_or(true, |(b, _)| key > *b) { best = Some((key, section)); }
            }
        }
    }
    best.map(|(_, s)| s.clone())
}

// ── how many ─────────────────────────────────────────────────────────────────
// Matt, 2026-12-07: "we need some way to add a count. So if I want to add Powerade 0, I want
// to make it 2 counts. Right now you can only add it once." An item already had an amount
// (the `qty:` tag), but only the model could set it, from how a thing was said. Now the app
// reads a number off the name itself, wherever the name comes from, and the list window has
// a plus and a minus on each item.

/// "2 powerade zero", "two powerade zero", "powerade zero x2", "2 pounds of chicken", "a
/// dozen eggs": the thing, and how much of it. None when the name says no amount, and for
/// names that only begin with a number ("7 up", "2% milk", "5-hour energy").
pub fn split_count(name: &str) -> (String, Option<String>) {
    let name = name.trim();
    let words: Vec<&str> = name.split_whitespace().collect();
    if words.len() < 2 { return (name.to_string(), None); }
    let number = |w: &str| -> Option<String> {
        let l = w.to_lowercase();
        if !l.is_empty() && l.len() <= 3 && l.chars().all(|c| c.is_ascii_digit()) && l != "0" { return Some(l); }
        ["two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"].iter().position(|n| *n == l).map(|i| (i + 2).to_string())
    };
    const UNITS: [&str; 44] = ["pound", "pounds", "lb", "lbs", "ounce", "ounces", "oz", "gallon", "gallons", "quart", "quarts", "pint", "pints", "liter", "liters", "litre", "litres",
        "can", "cans", "bag", "bags", "box", "boxes", "bottle", "bottles", "pack", "packs", "package", "packages", "case", "cases", "jar", "jars", "dozen", "bunch", "bunches",
        "loaf", "loaves", "carton", "cartons", "roll", "rolls", "stick", "sticks"];
    let thing_ok = |rest: &[&str]| !rest.is_empty() && rest.join(" ").chars().filter(|c| c.is_alphabetic()).count() >= 3 && !matches!(rest[0].to_lowercase().as_str(), "up" | "hour" | "in" | "a" | "percent" | "grain" | "layer" | "musketeers" | "cheese" | "bean" | "alarm");
    // At the end: "powerade zero x2", "powerade zero x 2", "powerade zero ×2".
    let last = words[words.len() - 1].to_lowercase();
    if let Some(n) = last.strip_prefix('x').or_else(|| last.strip_prefix('×')).and_then(|n| number(n)) {
        if thing_ok(&words[..words.len() - 1]) { return (words[..words.len() - 1].join(" "), Some(n)); }
    }
    if words.len() >= 3 && matches!(words[words.len() - 2].to_lowercase().as_str(), "x" | "×") {
        if let Some(n) = number(&last) { if thing_ok(&words[..words.len() - 2]) { return (words[..words.len() - 2].join(" "), Some(n)); } }
    }
    // At the start: "a dozen eggs", "2 pounds of chicken", "2 powerade zero".
    let first = words[0].to_lowercase();
    if (first == "a" || first == "one") && words[1].eq_ignore_ascii_case("dozen") && thing_ok(&words[2..]) { return (words[2..].join(" "), Some("a dozen".into())); }
    // "one pound of rice", "a bag of ice" (2026-12-24, KI-257): one of a unit, and only with
    // "of" after it. Without the "of" the unit may be part of the name ("a can opener", "a
    // pound cake"), and "one" alone is no number ("one a day vitamins").
    if matches!(first.as_str(), "one" | "a" | "an") && words.len() >= 4 && UNITS.contains(&words[1].to_lowercase().as_str()) && words[2].eq_ignore_ascii_case("of") && thing_ok(&words[3..]) {
        return (words[3..].join(" "), Some(format!("{} {}", first, words[1].to_lowercase())));
    }
    let Some(n) = number(&first) else { return (name.to_string(), None) };
    if UNITS.contains(&words[1].to_lowercase().as_str()) && words.len() >= 3 {
        let rest = if words[2].eq_ignore_ascii_case("of") { &words[3..] } else { &words[2..] };
        if thing_ok(rest) { return (rest.join(" "), Some(format!("{} {}", words[0].to_lowercase(), words[1].to_lowercase()))); }
    }
    if thing_ok(&words[1..]) { return (words[1..].join(" "), Some(n)); }
    (name.to_string(), None)
}

/// Set or clear how many of an item to get (the list window's plus and minus).
pub async fn set_quantity(pool: &SqlitePool, memory_id: i32, quantity: Option<&str>) -> Result<(), String> {
    let raw: Option<String> = sqlx::query_scalar("SELECT tags FROM memories WHERE id = ?").bind(memory_id).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    let Some(raw) = raw else { return Err("no such item".into()) };
    let mut tags = parse_tags(&raw);
    replace_tag(&mut tags, "qty:", quantity.map(str::trim).filter(|q| !q.is_empty()));
    write_tags(pool, memory_id, &tags).await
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
    // Running low is said of a thing on the list: bought or taken off, it is no longer that.
    if state != "needed" && state != "cart" { tags.retain(|t| t != "low"); }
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
    // "2 powerade zero" is the item "Powerade zero", two of them, unless an amount came with it.
    let (item, counted) = if kit.counts && quantity.map_or(true, |q| q.trim().is_empty()) { split_count(item) } else { (item.to_string(), None) };
    let quantity = counted.as_deref().or(quantity);
    let name = clean_name(&item);
    if name.is_empty() { return Err("no item named".into()); }
    // The kit's own table first; the section the caller gave (the model's, usually) for a name it does not know.
    let section = filed_section(kit, &name).unwrap_or_else(|| normalise_section(kit, section));
    if let Some((id, mut tags)) = find_item(pool, user_id, kit, &name).await {
        let on_the_list = tags.iter().any(|t| t == "needed");
        set_state_tags(&mut tags, "needed");
        if section != "other" || tag_value(&tags, "section:").is_none() { replace_tag(&mut tags, "section:", Some(&section)); }
        // An amount says how much to get this time (2026-12-24, KI-257). Matt added an item he
        // had bought before and it came back with the "two pounds" of an earlier trip; in the
        // window an amount in words has no plus or minus, "I can only remove it", and taken
        // off and added again it still said two pounds. So an item that comes back on the
        // list starts without an amount unless one is given; said again while it is on the
        // list, it keeps the amount it has.
        if quantity.is_some() { replace_tag(&mut tags, "qty:", quantity); } else if kit.counts && !on_the_list { replace_tag(&mut tags, "qty:", None); }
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
    let was = tags.clone();
    set_state_tags(&mut tags, state);
    roll_repeat(&mut tags, state, &was);
    // Put back on the list from "Bought before": without the amount of the earlier trip
    // (KI-257, see add_item). "Put back" after taking it off, and unticking it in the store,
    // keep the amount: those undo a tap.
    if state == "needed" && was.iter().any(|t| t == "bought") && was.iter().find_map(|t| t.strip_prefix("kit:")).and_then(get).map_or(false, |k| k.counts) {
        replace_tag(&mut tags, "qty:", None);
    }
    write_tags(pool, memory_id, &tags).await
}

/// A task that repeats (todo.rs), ticked or put back. Ticked, it waits as done for the ring
/// after the one it was ticked for: the one still ahead when it is ticked early, the one
/// gone by when it is ticked after it rang. Ticked again while it waits, nothing moves (the
/// model writes "done" for a task said twice). Put back, it rings at the next time that
/// comes round. `was`: the row's tags before the change.
fn roll_repeat(tags: &mut Vec<String>, state: &str, was: &[String]) {
    let Some(rule) = crate::todo::repeat_of(tags) else { return };
    let now = chrono::Utc::now().timestamp();
    let ahead: Option<i64> = tag_value(was, "due:").and_then(|v| v.parse().ok()).filter(|d| *d > now);
    let next = match state {
        "bought" if ahead.is_some() && was.iter().any(|t| t == "bought") => ahead,
        "bought" => crate::todo::ring_after(&rule, ahead.unwrap_or(now)),
        "needed" => crate::todo::ring_after(&rule, now),
        _ => return,
    };
    if let Some(n) = next { replace_tag(tags, "due:", Some(&n.to_string())); }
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
// A kit's rows live in the `memories` table beside real memories. A kit's rows are not
// memories: the food log's rows (several a day, and the corrections and weights kept with
// them), the scanner's kept names, the Kitchen's dishes, and since 2026-12-07 the Grocery
// list's items and the To-do list's tasks too (Matt, finding "Cheese" and "Cheddar sliced"
// in the Memory Manager: a list item, and one taken off the list, read as memories about
// cheese; the Grocery items had been shown there by a decision of 2026-11). Each belongs to
// its own window, and the kit's instructions carry the list to the model. Until 2026-12-06
// each screen carried its own copy of that test; this is the one place for it, in both
// forms a caller needs. A new kit whose rows should stay out is added here and nowhere
// else. A test holds the two forms to the same answer.

/// The SQL form: `... WHERE user_id = ? AND {SHOWN_AS_MEMORY}`.
/// (COALESCE: a row with no source type is a memory; without it SQL's NOT of an unknown
/// left such a row in the diet namespace out, which the test below caught.)
pub const SHOWN_AS_MEMORY: &str = "NOT (namespace IN ('diet', 'scanner', 'kitchen', 'grocery', 'todo') AND COALESCE(source_type, '') = 'kit')";

/// The same test on a row already read.
pub fn shown_as_memory(namespace: &str, source_type: Option<&str>) -> bool {
    !(matches!(namespace, "diet" | "scanner" | "kitchen" | "grocery" | "todo") && source_type == Some("kit"))
}

pub(crate) async fn delete_rows(pool: &SqlitePool, ids: &[i32]) -> Result<usize, String> {
    // A kit's row is deleted by its sync_id alone, and the deletion leaves its own record
    // under that id (migration 0032's trigger), with or without sync running. No record is
    // kept by the row's words: another entry may read the same, and until 2026-12-10
    // deleting one "1 cup coffee" deleted the other on the next device and refused it
    // from then on.
    // A row given here that is not a kit's own keeps the ordinary record, by its text.
    let mut hashes = Vec::new();
    let mut n = 0usize;
    for id in ids {
        let row: Option<(String, Option<String>)> = sqlx::query_as("SELECT content, source_type FROM memories WHERE id = ?").bind(id)
            .fetch_optional(pool).await.map_err(|e| e.to_string())?;
        let Some((content, source_type)) = row else { continue };
        if source_type.as_deref() != Some("kit") { hashes.push(crate::sync_outbox::content_hash(&content)); }
        n += sqlx::query("DELETE FROM memories WHERE id = ?").bind(id).execute(pool).await.map_err(|e| e.to_string())?.rows_affected() as usize;
    }
    if !hashes.is_empty() { let _ = crate::sync_outbox::record_memory_tombstones(pool, &hashes).await; }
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
    // With the Kitchen kit's lists empty, the days of what was on them go too.
    if kit_id == "kitchen" { crate::kitchen_since::stamp(pool).await; }
    println!("[Kits] {}: forgot {} memories", kit.id, n);
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The phone's model, asked what is on the grocery list, wrote the kit's example lines or
    /// read the example's items out (reply bench, 2026-12-09). With a model on the device the
    /// app reads the list; only a question for the whole list, with nothing else named.
    #[test]
    fn a_question_for_the_whole_grocery_list_is_read_by_the_app() {
        for yes in ["what's on my grocery list", "What is on my grocery list?", "What\u{2019}s on the shopping list?", "read me my grocery list",
            "Read the shopping list back to me.", "show me the grocery list", "Hey Zynk, what's on my grocery list right now?",
            "can you tell me what's on the grocery list please", "what do I have on my grocery list", "is there anything on my grocery list",
            "anything on the shopping list?", "how many things are on my grocery list", "what's left on my grocery list", "what's still on our grocery list today",
            "what do I need to buy", "What do we need from the store?", "what do I need at the grocery store", "what's left to buy", "what groceries do I need",
            "do I need to buy anything", "what does my grocery list say", "whats on my grocery list"] {
            assert!(asks_about_grocery(yes), "the app reads the list for: {yes}");
        }
        for no in ["is there milk on my grocery list", "what's on my grocery list for the party", "what's on my grocery list besides milk",
            "add milk to my grocery list", "put eggs on the shopping list", "take the bananas off my grocery list", "what's on my list",
            "what's on my to-do list", "read me the list", "how do I read the grocery list", "show me how to read the grocery list",
            "what do I need to buy for the lasagna", "what do I need to do", "what should I buy", "I need to buy milk", "we need to buy it",
            "what is a grocery list", "do I have a grocery list", "what time is it", "", "the grocery list", "my grocery list is long",
            "I read the grocery list", "you are on my grocery list", "what do I need to get a passport"] {
            assert!(!asks_about_grocery(no), "left to the model: {no}");
        }
    }

    #[test]
    fn a_question_about_the_grocery_list_changes_nothing() {
        let line = |verb: &str, item: &str| KitAction { kit: "grocery".into(), verb: verb.into(), fields: vec![item.into()] };
        for q in ["did I put bread on my shopping list", "Is there milk on my grocery list?", "is coffee already on the grocery list or not",
            "do we have eggs on the shopping list", "what's on my grocery list besides milk", "have I added rice to my grocery list", "what's on my grocery list"] {
            let mut wrote = vec![line("add", "bread"), line("bought", "milk"), KitAction { kit: "todo".into(), verb: "add".into(), fields: vec!["call the vet".into()] }];
            assert!(drop_grocery_lines_on_a_question(q, &mut wrote), "{q}");
            assert_eq!(wrote.len(), 1, "another kit's line stays: {q}");
            assert_eq!(wrote[0].kit, "todo");
            assert!(!drop_grocery_lines_on_a_question(q, &mut wrote), "nothing left to drop: {q}");
        }
        // A change asked for, in whatever form, is the model's to make.
        for change in ["put bread on my shopping list", "add milk to the grocery list", "is milk on my grocery list? if not, add it", "we're out of milk",
            "what's on my grocery list, and put eggs on it", "did I put bread on my shopping list? we're out", "got the eggs", "take bread off the shopping list",
            "can you add eggs to my grocery list", "I need milk on the grocery list", "is there milk in the fridge"] {
            let mut wrote = vec![line("add", "bread")];
            assert!(!drop_grocery_lines_on_a_question(change, &mut wrote) && wrote.len() == 1, "{change}");
        }
    }

    #[test]
    fn the_grocery_list_is_read_in_the_stores_order_with_amounts_and_the_cart_apart() {
        let item = |id: i32, name: &str, section: &str, quantity: Option<&str>, state: &str, cart: bool| KitItem { id, name: name.into(), section: section.into(),
            quantity: quantity.map(String::from), price: None, state: state.into(), last_bought: None, bought_count: 0,
            cart_since: if cart { Some("2026-12-09".into()) } else { None }, low: false, due: None, repeat: None, repeat_rule: None, note: None, say: None, created_at: String::new(), updated_at: None };
        assert_eq!(grocery_reading(&[]), "Your grocery list is empty.");
        assert_eq!(grocery_reading(&[item(1, "Rice", "pantry", None, "bought", false)]), "Your grocery list is empty.", "what was bought is not on the list");
        assert_eq!(grocery_reading(&[item(1, "Coffee", "drinks", None, "needed", false)]), "One thing on your grocery list: Coffee.");
        // list_items gives the newest first; the reading goes by the store's sections, oldest first within one.
        let list = [item(4, "Apples", "produce", None, "needed", false), item(3, "Coffee", "drinks", None, "needed", false),
            item(2, "Milk", "dairy", Some("1 gallon"), "needed", false), item(1, "Carrots", "produce", Some(" "), "needed", false)];
        assert_eq!(grocery_reading(&list), "4 things on your grocery list: Carrots; Apples; Milk, 1 gallon; Coffee.");
        let shopping = [item(3, "Eggs", "dairy", None, "needed", true), item(2, "Milk", "dairy", None, "needed", false), item(1, "Bread", "bakery", None, "needed", true)];
        assert_eq!(grocery_reading(&shopping), "One thing on your grocery list: Milk. Already in the cart: Eggs; Bread.");
        assert_eq!(grocery_reading(&shopping[..1]), "Nothing is left to buy on your grocery list. Already in the cart: Eggs.");
        // Never an item of the kit's own example that is not on the list.
        assert!(!grocery_reading(&list[1..2]).to_lowercase().contains("banana"));
    }

    #[test]
    fn every_snap_in_belongs_to_a_family_and_no_kit_does() {
        for kit in all() {
            if kit.kind == "snapin" { assert!(kit.family == "personal" || kit.family == "professional", "{}", kit.id); }
            else { assert!(kit.family.is_empty(), "{}", kit.id); }
        }
    }

    // "Add chicken thighs to the kitchen" (KI-153): each thing lands on the list where it is
    // kept, and one that sat on another shelf's list from before moves there.
    #[tokio::test]
    async fn things_added_to_the_kitchen_go_where_they_are_kept() {
        let pool = pool().await;
        let listed = |a: &serde_json::Map<String, serde_json::Value>, l: &str| a.get(l).and_then(|v| v.as_str()).unwrap_or("").to_string();
        assert_eq!(kitchen_add(&pool, "cupboard", &["chicken thighs".to_string(), "rice".to_string()]).await.unwrap().len(), 2);
        let said = kitchen_add(&pool, KITCHEN, &["chicken thighs".to_string(), "eggs".to_string(), "marinara".to_string(), "cumin".to_string()]).await.unwrap();
        assert_eq!(said, vec!["chicken thighs and eggs in your fridge", "cumin in your spice rack", "marinara in your cupboard"]);
        let a = answers(&pool, "kitchen").await;
        assert_eq!(listed(&a, "fridge"), "chicken thighs, eggs");
        assert_eq!(listed(&a, "cupboard"), "rice, marinara", "the thighs left the cupboard");
        assert_eq!(listed(&a, "spices"), "cumin");
        assert!(kitchen_add(&pool, KITCHEN, &["Chicken Thighs".to_string()]).await.unwrap().is_empty(), "already there: nothing to say");
        // KI-154: what is already in its place can be said, so "add rice and eggs to the
        // kitchen" with eggs in the fridge does not leave the eggs unmentioned.
        let said = ["butter".to_string(), "Eggs".to_string(), "rice".to_string()];
        assert_eq!(kitchen_already(&pool, KITCHEN, &said).await, vec!["Eggs in your fridge", "rice in your cupboard"]);
        assert_eq!(kitchen_already(&pool, "cupboard", &said).await, vec!["rice"], "eggs are not in the cupboard, so they would be added there");
        assert!(kitchen_already(&pool, crate::freezer::LIST, &said).await.is_empty(), "the freezer counts: a second one is one more");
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
    async fn the_kitchen_comes_with_one_recipe_added_once() {
        let pool = pool().await;
        // Kit off: nothing is added.
        assert!(!example_recipe_once(&pool, "u").await);
        set_enabled(&pool, "kitchen", true).await.unwrap();
        assert!(example_recipe_once(&pool, "u").await);
        let have = crate::recipes::list(&pool, "u").await;
        assert_eq!(have.len(), 1);
        assert_eq!(have[0].name, crate::recipes::EXAMPLE_NAME);
        assert!(have[0].text.contains("boneless, skinless chicken thighs"));
        // Not a second time, and not again after the person removed it.
        assert!(!example_recipe_once(&pool, "u").await);
        crate::recipes::forget(&pool, have[0].id).await.unwrap();
        assert!(!example_recipe_once(&pool, "u").await);
        assert!(crate::recipes::list(&pool, "u").await.is_empty());
        assert!(is_kit_setting("kit_kitchen_example"));
    }

    #[tokio::test]
    async fn switching_diet_on_brings_the_scanner_kit() {
        let pool = pool().await;
        assert!(!switched_on(&pool, "scanner").await);
        set_enabled(&pool, "diet", true).await.unwrap();
        assert_eq!(bring_along(&pool, get("diet").unwrap()).await.unwrap(), vec!["scanner"]);
        assert!(is_enabled(&pool, "scanner").await);
        // On already: nothing more to bring. Diet off leaves the Scanner kit on.
        assert!(bring_along(&pool, get("diet").unwrap()).await.unwrap().is_empty());
        set_enabled(&pool, "diet", false).await.unwrap();
        assert!(is_enabled(&pool, "scanner").await);
        // A kit that brings nothing brings nothing.
        assert!(bring_along(&pool, get("grocery").unwrap()).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_scanned_package_goes_in_the_kitchen_where_it_is_kept() {
        let pool = pool().await;
        set_enabled(&pool, "kitchen", true).await.unwrap();
        // A name from the lookup can hold a comma, which would split it into two entries.
        assert_eq!(kitchen_name("Planters, deluxe mixed nuts "), "Planters deluxe mixed nuts");
        let thing = vec![kitchen_name("whole almonds")];
        assert_eq!(kitchen_add(&pool, KITCHEN, &thing).await.unwrap(), vec!["whole almonds in your cupboard"]);
        assert_eq!(kitchen_already(&pool, KITCHEN, &thing).await, vec!["whole almonds in your cupboard"]);
        assert!(kitchen_add(&pool, KITCHEN, &thing).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_to_do_list_is_on_from_the_start_and_tasks_are_found_by_their_words() {
        let _by_sentence = by_sentence_in_this_test(true);   // a test of kits by plain sentences, set aside in the app
        let pool = pool().await;
        // Nobody has touched a switch: To-do is on, nothing else is; off stays off.
        assert_eq!(enabled_kits(&pool).await.iter().map(|k| k.id.as_str()).collect::<Vec<_>>(), vec!["todo"]);
        let act = |verb: &str, item: &str| KitAction { kit: "todo".into(), verb: verb.into(), fields: vec![item.into()] };
        apply_actions(&pool, "u", &[act("add", "call the dentist"), act("add", "renew my passport"), act("add", "call the plumber")], None).await;
        let needed = |items: Vec<KitItem>| -> Vec<String> { let mut v: Vec<String> = items.into_iter().filter(|i| i.state == "needed").map(|i| i.name).collect(); v.sort(); v };
        assert_eq!(needed(list_items(&pool, "u", "todo").await), vec!["Call the dentist", "Call the plumber", "Renew my passport"]);
        let block = prompt_block(&pool, "u", "what do I have to do?", &[]).await.unwrap();
        assert!(block.starts_with("To-do kit is on.") && block.contains("On the list now: Call the dentist; Renew my passport; Call the plumber."), "{}", block);
        // The instructions go only with a message that could be about a task.
        for yes in ["add book a haircut to my to-do list", "remind me to pay the rent", "I called the dentist", "the passport is done", "what do I have to do today", "don't let me forget to water the plants", "put that on my list"] {
            assert!(prompt_block(&pool, "u", yes, &[]).await.is_some(), "{yes}");
        }
        for no in ["what time is it", "I had milk with breakfast", "we're out of coffee", "tell me about the Roman empire", "how was your day"] {
            // By the words and the list alone here: the sentence model is not run in a unit test (route_bench runs it).
            let names: HashMap<String, Vec<String>> = [("todo".to_string(), list_items(&pool, "u", "todo").await.into_iter().map(|i| i.name).collect())].into();
            assert!(route_kits(&[get("todo").unwrap()], no, &[], &names, &|_, _| Some(-1.0)).is_empty(), "{no}");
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
        assert!(!prompt_block(&pool, "u", "add fix the gate to my to-do list", &[]).await.unwrap().contains("To-do kit"));
    }

    #[tokio::test]
    async fn the_two_forms_of_the_kit_rows_rule_agree() {
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::query("CREATE TABLE memories (namespace TEXT, source_type TEXT)").execute(&pool).await.unwrap();
        let rows = [("diet", Some("kit")), ("scanner", Some("kit")), ("kitchen", Some("kit")), ("kitchen", Some("conversation")), ("diet", Some("manual")), ("diet", None), ("grocery", Some("kit")), ("todo", Some("kit")), ("grocery", Some("conversation")), ("personal", Some("conversation")), ("personal", None)];
        for (n, s) in rows { sqlx::query("INSERT INTO memories VALUES (?, ?)").bind(n).bind(s).execute(&pool).await.unwrap(); }
        let shown: Vec<(String, Option<String>)> = sqlx::query_as(&format!("SELECT namespace, source_type FROM memories WHERE {}", SHOWN_AS_MEMORY)).fetch_all(&pool).await.unwrap();
        let by_fn: Vec<(String, Option<String>)> = rows.iter().filter(|(n, s)| shown_as_memory(n, *s)).map(|(n, s)| (n.to_string(), s.map(str::to_string))).collect();
        assert_eq!(shown, by_fn);
        assert_eq!(shown.len(), 6, "the food log's rows, the scanner's remembered names, the Kitchen kit's dishes, Grocery items and To-do tasks stay out; a memory about the kitchen or about groceries is shown");
    }

    /// Running low is not out (KI-165, Matt, 2026-12-09).
    #[test]
    fn what_a_message_says_is_running_low() {
        assert_eq!(low_on("we're running low on milk"), vec!["milk"]);
        assert_eq!(low_on("I'm running low on peanut butter, add it to the list"), vec!["peanut butter"]);
        assert_eq!(low_on("We’re almost out of butter and eggs."), vec!["butter", "eggs"]);
        assert_eq!(low_on("we are nearly out of coffee so add it"), vec!["coffee"]);
        assert_eq!(low_on("I'm about to run out of rice"), vec!["rice"]);
        assert_eq!(low_on("we're running out of olive oil"), vec!["olive oil"]);
        assert_eq!(low_on("getting low on dish soap, and we're out of eggs"), vec!["dish soap"]);
        assert_eq!(low_on("we're out of eggs and running low on milk"), vec!["milk"]);
        assert_eq!(low_on("a bit short on flour"), vec!["flour"]);
        for no in ["are we running low on milk?", "we're not low on milk", "we're out of eggs", "I'm running low on time", "we're running out of patience", "add milk to the list",
            "I'm low on energy today", "we were talking about out of season fruit", "the car is low on gas"] {
            assert!(low_on(no).is_empty(), "{no}: {:?}", low_on(no));
        }
    }

    #[test]
    fn what_a_message_says_is_left_of_a_thing_it_adds() {
        // His own sentence, with the one line the reply wrote for it.
        assert_eq!(says_left("I have peanut butter, but add it to the grocery list anyway because I'm running low.", "Peanut butter", true), Some(true));
        for (said, item) in [
            ("we're running low on milk", "milk"), ("We're almost out of butter", "Butter"), ("I'm about to run out of rice, put it on the list", "rice"),
            ("we're running out of olive oil", "olive oil"), ("add coffee to the list, I'm running low", "coffee"), ("I still have some eggs but add them to the list", "eggs"),
            ("we have ketchup but put it on the grocery list", "ketchup"), ("add garlic powder anyway", "garlic powder"), ("there's only a little milk left, add it", "milk"),
            ("we don't have much flour, add it to the list", "flour"), ("we don't have enough eggs for the weekend, add eggs", "eggs"), ("the dish soap is almost gone, add it", "dish soap"),
            ("add toothpaste before we run out", "toothpaste"), ("I'm down to my last can of tomatoes, add tomatoes", "tomatoes"),
        ] { assert_eq!(says_left(said, item, true), Some(true), "{said}"); }
        for (said, item) in [
            ("we're out of eggs", "eggs"), ("We’re out of milk and eggs", "Milk"), ("the chicken went bad", "chicken"), ("we don't have any rice, add it", "rice"),
            ("I used the last of the butter", "butter"), ("there's no coffee, put it on the list", "coffee"), ("we ran out of flour", "flour"), ("we have no eggs", "eggs"),
            ("the milk is all gone, add it", "milk"), ("we finished the ketchup, add more", "ketchup"), ("we're out of eggs, add them anyway", "eggs"), ("we don't have peanut butter, add it", "peanut butter"),
        ] { assert_eq!(says_left(said, item, true), Some(false), "{said}"); }
        for (said, item) in [("add milk to the grocery list", "milk"), ("we need eggs", "eggs"), ("pick up some bread", "bread"), ("put garlic powder on the list", "garlic powder")] {
            assert_eq!(says_left(said, item, true), None, "{said}");
        }
        // Several things in one message: each by the words that name it.
        let both = "we're out of eggs and running low on milk";
        assert_eq!((says_left(both, "eggs", false), says_left(both, "milk", false)), (Some(false), Some(true)));
        let two = "add milk and bread, we still have a little milk";
        assert_eq!((says_left(two, "milk", false), says_left(two, "bread", false)), (Some(true), None));
        // Words that name nothing are about the one thing added, and about nothing when there are two.
        assert_eq!(says_left("add it anyway, I'm running low", "bread", false), None);
        let mixed = "we don't have any rice, and we're low on beans";
        assert_eq!((says_left(mixed, "rice", false), says_left(mixed, "beans", false)), (Some(false), Some(true)));
    }

    /// The `low` tag from the list's side: what puts it on a grocery item, what takes it
    /// away, and what the kitchen is told (KI-165).
    #[tokio::test]
    async fn a_thing_running_low_is_on_the_list_and_still_in_the_kitchen() {
        let pool = pool().await;
        set_enabled(&pool, "grocery", true).await.unwrap();
        set_enabled(&pool, "kitchen", true).await.unwrap();
        let g = get("grocery").unwrap();
        let k = get("kitchen").unwrap();
        kitchen_add(&pool, "spices", &["garlic powder".to_string()]).await.unwrap();
        kitchen_add(&pool, "fridge", &["eggs".to_string()]).await.unwrap();
        let add = |name: &str| KitAction { kit: "grocery".into(), verb: "add".into(), fields: vec![name.to_string()] };
        let low_of = |name: &str| { let pool = pool.clone(); let name = name.to_string(); async move {
            let items = list_items(&pool, "u", "grocery").await;
            let it = items.iter().find(|i| i.name.eq_ignore_ascii_case(&name)).unwrap_or_else(|| panic!("{name} is not on the list"));
            (it.state.clone(), it.low)
        } };
        let block = || { let pool = pool.clone(); async move { kit_block_with(k, &answers(&pool, "kitchen").await, &list_items(&pool, "u", "grocery").await, None) } };

        // His sentence, and the line the reply wrote for it.
        apply_actions(&pool, "u", &[add("peanut butter")], Some("I have peanut butter, but add it to the grocery list anyway because I'm running low.")).await;
        assert_eq!(low_of("peanut butter").await, ("needed".to_string(), true));
        // Put on the list with nothing said of it: the spice rack holds it, so there is still some.
        apply_actions(&pool, "u", &[add("garlic powder")], Some("add garlic powder to the grocery list")).await;
        assert_eq!(low_of("garlic powder").await, ("needed".to_string(), true));
        // Out is out, whatever the fridge list still says.
        apply_actions(&pool, "u", &[add("eggs")], Some("we're out of eggs")).await;
        assert_eq!(low_of("eggs").await, ("needed".to_string(), false));
        // A thing the kitchen does not hold, with nothing said: it is not there.
        apply_actions(&pool, "u", &[add("saffron")], Some("add saffron to the grocery list")).await;
        assert_eq!(low_of("saffron").await, ("needed".to_string(), false));
        // The kitchen is told which is which.
        let b = block().await;
        assert!(b.contains("\nIn the kitchen now: Garlic powder (running low), Peanut butter (running low)."), "{b}");
        assert!(b.contains("\nOut of, not in the kitchen (on the grocery list now): Saffron, Eggs."), "{b}");

        // Named again with nothing said, a thing on the list stays as it is, low or out.
        apply_actions(&pool, "u", &[add("eggs")], Some("add eggs to the list")).await;
        apply_actions(&pool, "u", &[add("peanut butter")], Some("put peanut butter on the list")).await;
        assert_eq!((low_of("eggs").await.1, low_of("peanut butter").await.1), (false, true));
        // Said to be gone after all, the mark goes; said to be low after all, it comes.
        apply_actions(&pool, "u", &[add("peanut butter")], Some("we're out of peanut butter")).await;
        apply_actions(&pool, "u", &[add("eggs")], Some("actually we still have a few eggs, but keep eggs on the list")).await;
        assert_eq!((low_of("peanut butter").await.1, low_of("eggs").await.1), (false, true));
        // Two things in one message, each by its own words.
        apply_actions(&pool, "u", &[add("butter"), add("milk")], Some("we're out of butter and running low on milk")).await;
        assert_eq!((low_of("butter").await.1, low_of("milk").await.1), (false, true));

        // Ticked in the store it is still low; bought, the mark is gone with the need.
        let id = |name: &str| { let pool = pool.clone(); let name = name.to_string(); async move { list_items(&pool, "u", "grocery").await.into_iter().find(|i| i.name.eq_ignore_ascii_case(&name)).unwrap().id } };
        let tags_of = |id: i32| { let pool = pool.clone(); async move { parse_tags(&sqlx::query_scalar::<_, String>("SELECT tags FROM memories WHERE id = ?").bind(id).fetch_one(&pool).await.unwrap()) } };
        let milk = id("milk").await;
        set_state(&pool, milk, "cart").await.unwrap();
        assert_eq!(low_of("milk").await, ("needed".to_string(), true));
        set_state(&pool, milk, "bought").await.unwrap();
        assert!(!tags_of(milk).await.contains(&"low".to_string()));
        assert_eq!(low_of("milk").await, ("bought".to_string(), false));
        // Bought this week and put back on the list with nothing said: there is still some.
        apply_actions(&pool, "u", &[add("milk")], Some("add milk to the list")).await;
        assert_eq!(low_of("milk").await, ("needed".to_string(), true));
        // Taken off the list, and added again later as a thing the kitchen does not hold.
        let pb = id("peanut butter").await;
        set_low(&pool, pb, true).await.unwrap();
        set_state(&pool, pb, "removed").await.unwrap();
        assert!(!tags_of(pb).await.contains(&"low".to_string()));
        apply_actions(&pool, "u", &[add("peanut butter")], None).await;
        assert_eq!(low_of("peanut butter").await, ("needed".to_string(), false));

        // The list window's add box says nothing of what is left: the kitchen's lists decide.
        add_grocery(&pool, "u", g, "cumin", None, None, None, None, true).await.unwrap();
        kitchen_add(&pool, "spices", &["paprika".to_string()]).await.unwrap();
        add_grocery(&pool, "u", g, "paprika", None, None, None, None, true).await.unwrap();
        assert_eq!((low_of("cumin").await.1, low_of("paprika").await.1), (false, true));
        // A count in the freezer is the kitchen's too.
        crate::freezer::add(&pool, &[("hamburger (1 lb)".to_string(), 2)]).await.unwrap();
        add_grocery(&pool, "u", g, "hamburger", None, None, None, None, true).await.unwrap();
        assert!(low_of("hamburger").await.1);
        // With the Kitchen kit off its lists are not consulted.
        set_enabled(&pool, "kitchen", false).await.unwrap();
        kitchen_add(&pool, "spices", &["oregano".to_string()]).await.unwrap();
        add_grocery(&pool, "u", g, "oregano", None, None, None, None, true).await.unwrap();
        assert!(!low_of("oregano").await.1);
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
        // A vague word is not a thing to buy (Matt, 2026-12-19: Something was put on the list).
        for no in ["the car could run out of gas or something", "I'm out of anything to say", "we're running out of something"] {
            assert!(o(no).is_empty(), "{}", no);
        }
        assert_eq!(o("we're out of milk or something"), vec!["milk"]);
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
        assert_eq!(describe(&none), "Added chicken to your grocery list.");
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

    #[tokio::test]
    async fn a_task_with_a_time_keeps_it_apart_from_its_words_and_reminds() {
        let _by_sentence = by_sentence_in_this_test(true);   // a test of kits by plain sentences, set aside in the app
        let pool = pool().await;
        let kit = get("todo").unwrap();
        let soon = |secs: i64| { let now = chrono::Utc::now().timestamp(); move |at: i64| (at - now - secs).abs() <= 2 };
        // The time said in the task's own words.
        let AddedTask { id: walk, name, due, .. } = add_task(&pool, "u", kit, "walk in 2 hours", &[], None).await.unwrap();
        assert_eq!(name, "Walk");
        assert!(soon(7200)(due.unwrap()));
        let item = |id: i32, items: Vec<KitItem>| items.into_iter().find(|i| i.id == id).unwrap();
        assert_eq!(item(walk, list_items(&pool, "u", "todo").await).due, due);
        // The time said in the message, for a reply that adds one task; not for one that adds two.
        let add = |item: &str| KitAction { kit: "todo".into(), verb: "add".into(), fields: vec![item.into()] };
        let one = apply_actions(&pool, "u", &[add("stretch")], Some("remind me to stretch in 3 hours")).await;
        assert_eq!(one.reminders.len(), 1);
        assert_eq!(one.reminders[0].name, "Stretch");
        assert!(soon(10800)(one.reminders[0].at) && one.reminders[0].every.is_none());
        assert!(reminder_note(&one.reminders).unwrap().starts_with("I'll remind you at "));
        let two = apply_actions(&pool, "u", &[add("call Ana"), add("call Bob")], Some("remind me to call Ana and Bob in 3 hours")).await;
        assert!(two.reminders.is_empty());
        // A time the model put in a field of its own.
        let own = apply_actions(&pool, "u", &[KitAction { kit: "todo".into(), verb: "add".into(), fields: vec!["feed the cat".into(), "in 4 hours".into()] }], None).await;
        assert_eq!(own.reminders[0].name, "Feed the cat");
        // What this device should ring for: soonest first, tasks still to do only.
        let names = |d: Vec<crate::todo::DueTask>| d.into_iter().map(|t| t.name).collect::<Vec<_>>();
        assert_eq!(names(crate::todo::due_tasks(&pool).await), vec!["Walk", "Stretch", "Feed the cat"]);
        assert!(todo_reading(&list_items(&pool, "u", "todo").await).contains("Walk, at "));
        assert!(prompt_block(&pool, "u", "what do I have to do today?", &[]).await.unwrap().contains("Walk, at "));
        // Ticked: no reminder. Put back: it is there again. Its time cleared: the task stays, the reminder goes.
        set_state(&pool, walk, "bought").await.unwrap();
        assert_eq!(names(crate::todo::due_tasks(&pool).await), vec!["Stretch", "Feed the cat"]);
        set_state(&pool, walk, "needed").await.unwrap();
        assert_eq!(names(crate::todo::due_tasks(&pool).await).len(), 3);
        set_due(&pool, walk, None, false).await.unwrap();
        assert_eq!(names(crate::todo::due_tasks(&pool).await), vec!["Stretch", "Feed the cat"]);
        assert_eq!(item(walk, list_items(&pool, "u", "todo").await).state, "needed");
        // A task added again with no time keeps a time still ahead, and loses one that has gone by.
        let AddedTask { id: stretch, due: none, .. } = add_task(&pool, "u", kit, "stretch", &[], None).await.unwrap();
        assert!(none.is_none() && item(stretch, list_items(&pool, "u", "todo").await).due.is_some());
        set_due(&pool, stretch, Some(chrono::Utc::now().timestamp() - 3600), false).await.unwrap();
        add_task(&pool, "u", kit, "stretch", &[], None).await.unwrap();
        assert!(item(stretch, list_items(&pool, "u", "todo").await).due.is_none());
        // A grocery item is never read for a time.
        let g = get("grocery").unwrap();
        apply_actions(&pool, "u", &[KitAction { kit: "grocery".into(), verb: "add".into(), fields: vec!["milk at 5 pm".into()] }], None).await;
        assert!(list_items(&pool, "u", g.id.as_str()).await.iter().all(|i| i.due.is_none()));
    }

    /// A task that comes back (todo.rs, 2026-12-09): made by words, ticked, put back, stopped.
    #[tokio::test]
    async fn the_reminder_form_saves_a_time_a_rule_notes_and_a_spoken_line() {
        let pool = pool().await;
        let kit = get("todo").unwrap();
        let now = chrono::Utc::now().timestamp();
        let tags_of = |id: i32| { let pool = pool.clone(); async move { parse_tags(&sqlx::query_scalar::<_, String>("SELECT tags FROM memories WHERE id = ?").bind(id).fetch_one(&pool).await.unwrap()) } };
        let item = |id: i32| { let pool = pool.clone(); async move { list_items(&pool, "u", "todo").await.into_iter().find(|i| i.id == id).unwrap() } };

        // Once, at a chosen moment, with notes and its own spoken line. The name is kept as
        // typed: "at 5" in it is part of the name, since the form's fields say when.
        let form = ReminderForm { name: "meet Ana at 5".into(), at: Some(now + 7200), repeat: None, note: Some("  Bring the\nblue folder ".into()), say: Some("Time to leave for Ana".into()) };
        let id = save_reminder(&pool, "u", kit, None, &form, now).await.unwrap();
        let i = item(id).await;
        assert_eq!((i.name.as_str(), i.due, i.repeat.as_deref(), i.state.as_str()), ("Meet Ana at 5", Some(now + 7200), None, "needed"));
        assert_eq!((i.note.as_deref(), i.say.as_deref()), (Some("Bring the blue folder"), Some("Time to leave for Ana")));
        let due = crate::todo::due_tasks(&pool).await;
        assert_eq!((due[0].name.as_str(), due[0].at, due[0].note.as_deref(), due[0].say.as_deref()), ("Meet Ana at 5", now + 7200, Some("Bring the blue folder"), Some("Time to leave for Ana")));

        // Changed: another name, every day from now on, the notes gone. The row is the same.
        let form = ReminderForm { name: "Meet Ana".into(), at: Some(now + 7200), repeat: Some("daily@09:00".into()), note: Some(" ".into()), say: Some("Time to leave for Ana".into()) };
        assert_eq!(save_reminder(&pool, "u", kit, Some(id), &form, now).await.unwrap(), id);
        let i = item(id).await;
        assert_eq!((i.name.as_str(), i.repeat_rule.as_deref(), i.note.as_deref(), i.say.as_deref()), ("Meet Ana", Some("daily@09:00"), None, Some("Time to leave for Ana")));
        assert_eq!(i.repeat.as_deref(), Some("every day at 9:00 AM"));
        // The first ring is the first nine o'clock after the chosen moment, not one before it.
        let first = i.due.unwrap();
        assert!(first >= now + 7200 && first < now + 7200 + 86400 + 3700, "{first}");
        let content: String = sqlx::query_scalar("SELECT content FROM memories WHERE id = ?").bind(id).fetch_one(&pool).await.unwrap();
        assert!(content.starts_with("Meet Ana — "), "{content}");

        // A start day a month ahead: nothing rings before it.
        let form = ReminderForm { name: "Meet Ana".into(), at: Some(now + 30 * 86400), repeat: Some("daily@09:00".into()), ..Default::default() };
        save_reminder(&pool, "u", kit, Some(id), &form, now).await.unwrap();
        assert!(item(id).await.due.unwrap() >= now + 30 * 86400 - 1);

        // Does not repeat, no time: a plain task that keeps a note.
        let form = ReminderForm { name: "Meet Ana".into(), note: Some("Ask about the lease".into()), ..Default::default() };
        save_reminder(&pool, "u", kit, Some(id), &form, now).await.unwrap();
        let t = tags_of(id).await;
        assert!(!t.iter().any(|x| x.starts_with("due:") || x.starts_with("repeat:") || x.starts_with("say:")) && t.contains(&"note:Ask about the lease".to_string()), "{t:?}");
        assert!(crate::todo::due_tasks(&pool).await.is_empty());

        // Said afterwards with a time, the task keeps its note: the voice way and the form agree.
        add_task(&pool, "u", kit, "meet Ana in 3 hours", &[], None).await.unwrap();
        let i = item(id).await;
        assert!(i.due.is_some() && i.note.as_deref() == Some("Ask about the lease"));

        // Refused: no name, a rule that is none, a row of another list.
        assert!(save_reminder(&pool, "u", kit, None, &ReminderForm { name: " ".into(), ..Default::default() }, now).await.is_err());
        assert!(save_reminder(&pool, "u", kit, None, &ReminderForm { name: "x".into(), repeat: Some("hourly".into()), ..Default::default() }, now).await.is_err());
        let milk = add_item(&pool, "u", get("grocery").unwrap(), "milk", None, None, None).await.unwrap();
        assert!(save_reminder(&pool, "u", kit, Some(milk), &ReminderForm { name: "milk".into(), ..Default::default() }, now).await.is_err());
        // Long text is cut, not refused.
        let long = save_reminder(&pool, "u", kit, None, &ReminderForm { name: "long".into(), note: Some("n".repeat(900)), say: Some("s".repeat(900)), ..Default::default() }, now).await.unwrap();
        let i = item(long).await;
        assert_eq!((i.note.unwrap().len(), i.say.unwrap().len()), (NOTE_MAX, SAY_MAX));
    }

    #[tokio::test]
    async fn a_task_that_repeats_comes_back_after_it_is_ticked() {
        use chrono::Timelike;
        let pool = pool().await;
        let kit = get("todo").unwrap();
        async fn raw(pool: &SqlitePool, id: i32) -> Vec<String> { parse_tags(&sqlx::query_scalar::<_, String>("SELECT tags FROM memories WHERE id = ?").bind(id).fetch_one(pool).await.unwrap()) }
        let item = |id: i32, items: Vec<KitItem>| items.into_iter().find(|i| i.id == id).unwrap();
        let due_of = |tags: &[String]| tag_value(tags, "due:").and_then(|v| v.parse::<i64>().ok());
        let when = |s: &str| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap();

        // Said on Monday 7 December 2026 at half past nine: the first ring is that Friday's.
        let blog = add_task_at(&pool, "u", kit, "write the blog post every Friday at nine", &[], None, when("2026-12-07 09:30")).await.unwrap();
        let friday = crate::todo::epoch(when("2026-12-11 09:00"));
        assert_eq!((blog.name.as_str(), blog.every.map(|r| r.tag()), blog.due, blog.not_repeated), ("Write the blog post", Some("fri@09:00".to_string()), friday, false));
        let tags = raw(&pool, blog.id).await;
        assert!(tags.contains(&"repeat:fri@09:00".to_string()) && tags.contains(&"needed".to_string()) && due_of(&tags) == friday, "{:?}", tags);
        assert_eq!(reminder_note(&[blog.reminder().unwrap()]).unwrap(), "I'll remind you every Friday at 9:00 AM.");
        let it = item(blog.id, list_items(&pool, "u", "todo").await);
        assert_eq!((it.state.as_str(), it.repeat.as_deref()), ("needed", Some("every Friday at 9:00 AM")));
        assert!(todo_reading(&list_items(&pool, "u", "todo").await).contains("Write the blog post, every Friday at 9:00 AM"));

        // The rest runs on this machine's clock: a daily task whose next ring is three hours from now.
        let ahead = chrono::Local::now().naive_local() + chrono::Duration::hours(3);
        let rule = crate::todo::Repeat::weekly(0b111_1111, ahead.hour(), ahead.minute());
        let now = chrono::Utc::now().timestamp();
        let first = crate::todo::ring_after(&rule, now).unwrap();
        let second = crate::todo::ring_after(&rule, first).unwrap();
        let s = add_task(&pool, "u", kit, &format!("stretch every day at {}", ahead.format("%-I:%M %p")), &[], None).await.unwrap();
        assert_eq!((s.name.as_str(), s.every, s.due), ("Stretch", Some(rule), Some(first)));
        let it = item(s.id, list_items(&pool, "u", "todo").await);
        assert_eq!((it.state.as_str(), it.due, it.repeat.clone()), ("needed", Some(first), Some(rule.words())));
        let ring = |d: Vec<crate::todo::DueTask>| d.into_iter().find(|d| d.id == s.id);
        let r = ring(crate::todo::due_tasks(&pool).await).unwrap();
        assert_eq!((r.at, r.then.first().copied()), (first, Some(second)));

        // Ticked before it rang: that ring is not wanted. It waits, done for now, and rings at the one after.
        set_state(&pool, s.id, "bought").await.unwrap();
        let it = item(s.id, list_items(&pool, "u", "todo").await);
        assert_eq!((it.state.as_str(), it.due, it.repeat.is_some(), it.bought_count), ("bought", Some(second), true, 1));
        assert_eq!(ring(crate::todo::due_tasks(&pool).await).map(|d| d.at), Some(second));
        // Ticked again while it waits ("done" said twice): nothing moves.
        set_state(&pool, s.id, "bought").await.unwrap();
        assert_eq!(due_of(&raw(&pool, s.id).await), Some(second));
        // Put back: on the list, ringing at the next time that comes round.
        set_state(&pool, s.id, "needed").await.unwrap();
        let it = item(s.id, list_items(&pool, "u", "todo").await);
        assert_eq!((it.state.as_str(), it.due), ("needed", Some(first)));

        // Its ring went by while it waited: it is on the list again, with nothing written.
        let mut tags = raw(&pool, s.id).await;
        set_state_tags(&mut tags, "bought");
        replace_tag(&mut tags, "due:", Some(&(now - 60).to_string()));
        write_tags(&pool, s.id, &tags).await.unwrap();
        let it = item(s.id, list_items(&pool, "u", "todo").await);
        assert_eq!((it.state.as_str(), it.due), ("needed", Some(first)));
        assert_eq!(raw(&pool, s.id).await, tags, "showing it writes nothing");
        // Ticked after it rang: it waits for the next ring, which is the coming one.
        set_state(&pool, s.id, "bought").await.unwrap();
        let it = item(s.id, list_items(&pool, "u", "todo").await);
        assert_eq!((it.state.as_str(), it.due), ("bought", Some(first)));

        // Nobody answered for two weeks: one task, one ring, the coming one.
        let mut tags = raw(&pool, s.id).await;
        set_state_tags(&mut tags, "needed");
        replace_tag(&mut tags, "due:", Some(&(now - 14 * 86400).to_string()));
        write_tags(&pool, s.id, &tags).await.unwrap();
        let all = list_items(&pool, "u", "todo").await;
        assert_eq!(all.iter().filter(|i| i.name == "Stretch").count(), 1);
        assert_eq!(item(s.id, all).due, Some(first));
        assert_eq!(crate::todo::due_tasks(&pool).await.iter().filter(|d| d.id == s.id).map(|d| d.at).collect::<Vec<_>>(), vec![first]);

        // Taken off the list: no ring. Put back from there: it rings again.
        remove_item(&pool, s.id).await.unwrap();
        assert!(ring(crate::todo::due_tasks(&pool).await).is_none());
        assert_eq!(item(s.id, list_items(&pool, "u", "todo").await).state, "removed");
        set_state(&pool, s.id, "needed").await.unwrap();
        assert_eq!(ring(crate::todo::due_tasks(&pool).await).map(|d| d.at), Some(first));

        // Named again with no time: the same task, its repeat kept, and the app says when.
        let again = add_task(&pool, "u", kit, "stretch", &[], None).await.unwrap();
        assert_eq!((again.id, again.every, again.due), (s.id, Some(rule), Some(first)));
        // Named again with one time: that time, and no repeat. With another repeat: that one.
        let once = add_task(&pool, "u", kit, "stretch in 2 hours", &[], None).await.unwrap();
        assert!(once.id == s.id && once.every.is_none() && once.due.is_some());
        let it = item(s.id, list_items(&pool, "u", "todo").await);
        assert_eq!((it.repeat, it.due), (None, once.due));
        let weekly = add_task(&pool, "u", kit, "stretch every Monday at 7 am", &[], None).await.unwrap();
        assert_eq!((weekly.id, weekly.every.map(|r| r.tag())), (s.id, Some("mon@07:00".to_string())));
        assert!(raw(&pool, s.id).await.contains(&"repeat:mon@07:00".to_string()));

        // "Stop repeating" in the window, on a task that was waiting to come back: a plain task on the list.
        set_state(&pool, s.id, "bought").await.unwrap();
        set_due(&pool, s.id, None, false).await.unwrap();
        let it = item(s.id, list_items(&pool, "u", "todo").await);
        assert_eq!((it.state.as_str(), it.due, it.repeat), ("needed", None, None));
        assert!(ring(crate::todo::due_tasks(&pool).await).is_none());
        // Other kits' items are never read for a repeat.
        apply_actions(&pool, "u", &[KitAction { kit: "grocery".into(), verb: "add".into(), fields: vec!["milk every Friday at 9".into()] }], None).await;
        assert!(list_items(&pool, "u", "grocery").await.iter().all(|i| i.due.is_none() && i.repeat.is_none()));
    }

    /// The model's line may leave out how often, or say the time its own way: the message decides.
    #[tokio::test]
    async fn how_often_is_read_from_the_message_when_the_line_leaves_it_out() {
        let pool = pool().await;
        let add = |item: &str| KitAction { kit: "todo".into(), verb: "add".into(), fields: vec![item.into()] };
        let when = |s: &str| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap();
        let monday = when("2026-12-07 09:30");
        let friday = crate::todo::epoch(when("2026-12-11 09:00")).unwrap();
        // The line keeps only the task.
        let a = apply_actions_at(&pool, "u", &[add("write the blog post")], Some("Remind me every Friday at nine to write the blog post."), monday).await;
        assert_eq!(a.reminders, vec![Reminder { name: "Write the blog post".into(), at: friday, every: Some("every Friday at 9:00 AM".into()) }]);
        assert_eq!(reminder_note(&a.reminders).unwrap(), "I'll remind you every Friday at 9:00 AM.");
        assert!(a.log.iter().any(|l| l == "todo: added Write the blog post, repeating"), "{:?}", a.log);
        // The line says the time its own way, without "every": the same clock time, so the message's repeat is this task's.
        let b = apply_actions_at(&pool, "u", &[add("write the newsletter at 9 AM on Friday")], Some("remind me every Friday at nine to write the newsletter"), monday).await;
        assert_eq!((b.reminders[0].name.as_str(), b.reminders[0].every.as_deref(), b.reminders[0].at), ("Write the newsletter", Some("every Friday at 9:00 AM"), friday));
        // The line carries it whole, or in a field of its own.
        let c = apply_actions_at(&pool, "u", &[add("take my pills every day at 8 am"), KitAction { kit: "todo".into(), verb: "add".into(), fields: vec!["take the bins out".into(), "every Thursday at 8 pm".into()] }], None, monday).await;
        assert_eq!(c.reminders.iter().map(|r| (r.name.as_str(), r.every.as_deref())).collect::<Vec<_>>(), vec![("Take my pills", Some("every day at 8:00 AM")), ("Take the bins out", Some("every Thursday at 8:00 PM"))]);
        assert_eq!(reminder_note(&c.reminders).unwrap(), "I'll remind you: Take my pills every day at 8:00 AM; Take the bins out every Thursday at 8:00 PM.");
        // The line adds "PM" to an hour the message said bare, or drops the one it said: the message's half of the day stands.
        let pm = apply_actions_at(&pool, "u", &[add("walk the dog every weekday at 7:30 PM")], Some("every weekday at 7:30 I need to walk the dog, can you remind me"), monday).await;
        assert_eq!(pm.reminders[0].every.as_deref(), Some("every weekday at 7:30 AM"));
        let am = apply_actions_at(&pool, "u", &[add("lock the shed every day at 8")], Some("remind me every day at 8 pm to lock the shed"), monday).await;
        assert_eq!(am.reminders[0].every.as_deref(), Some("every day at 8:00 PM"));
        // The line keeps the hour and drops "every weekday". Read for one time, a bare 7:30 is
        // the one that comes next (7:30 this evening); for a repeat it is the morning's. The
        // same clock, so the message's repeat is this task's.
        let bare = apply_actions_at(&pool, "u", &[add("feed the cat at 7:30")], Some("every weekday at 7:30 I need to feed the cat, can you remind me"), monday).await;
        assert_eq!((bare.reminders[0].name.as_str(), bare.reminders[0].every.as_deref()), ("Feed the cat", Some("every weekday at 7:30 AM")));
        // Each says its half of the day and they differ: the repeat is about something else.
        let halves = apply_actions_at(&pool, "u", &[add("call Eve at 9 pm")], Some("Every Friday at 9 am I have a meeting. Remind me to call Eve at 9 pm."), monday).await;
        assert_eq!(halves.reminders, vec![Reminder { name: "Call Eve".into(), at: crate::todo::epoch(when("2026-12-07 21:00")).unwrap(), every: None }]);
        // A repeat in the message on other days is about something else: the line's own stands.
        let own = apply_actions_at(&pool, "u", &[add("call Dana every Monday at 3 pm")], Some("Every Friday at 3 I have a meeting. Remind me to call Dana every Monday at 3 pm."), monday).await;
        assert_eq!(own.reminders[0].every.as_deref(), Some("every Monday at 3:00 PM"));
        // How often said of something else, at another hour: the task's own time stands.
        let d = apply_actions_at(&pool, "u", &[add("call Bob at 3 pm")], Some("Every Friday at nine I have a meeting. Remind me to call Bob at 3 pm."), monday).await;
        assert_eq!(d.reminders, vec![Reminder { name: "Call Bob".into(), at: crate::todo::epoch(when("2026-12-07 15:00")).unwrap(), every: None }]);
        // Two tasks in one reply: the message's repeat belongs to neither.
        let e = apply_actions_at(&pool, "u", &[add("call Ana"), add("call Cy")], Some("remind me every Friday at nine to call Ana and Cy"), monday).await;
        assert!(e.reminders.is_empty() && e.not_repeated.is_empty());

        // Every month on a day, every other week and every year on a date (Matt, 2026-12-09).
        let tags_of = |id: i32| { let pool = pool.clone(); async move { parse_tags(&sqlx::query_scalar::<_, String>("SELECT tags FROM memories WHERE id = ?").bind(id).fetch_one(&pool).await.unwrap()) } };
        let id_of = |name: &str| { let pool = pool.clone(); let name = name.to_string(); async move { sqlx::query_scalar::<_, i32>("SELECT id FROM memories WHERE namespace = 'todo' AND title = ?").bind(name).fetch_one(&pool).await.unwrap() } };
        let f = apply_actions_at(&pool, "u", &[add("pay the rent every month on the 1st at 9")], None, monday).await;
        assert_eq!(f.reminders, vec![Reminder { name: "Pay the rent".into(), at: crate::todo::epoch(when("2027-01-01 09:00")).unwrap(), every: Some("every month on the 1st at 9:00 AM".into()) }]);
        assert_eq!(reminder_note(&f.reminders).unwrap(), "I'll remind you every month on the 1st at 9:00 AM.");
        assert!(f.not_repeated.is_empty() && tags_of(id_of("Pay the rent").await).await.contains(&"repeat:monthly-1@09:00".to_string()));
        // Only the message says it. Every other Friday, said on Monday the 7th: this Friday
        // the 11th, then the 25th.
        let g = apply_actions_at(&pool, "u", &[add("back up the laptop")], Some("remind me every other Friday at 5 pm to back up the laptop"), monday).await;
        let (fri11, fri25) = (crate::todo::epoch(when("2026-12-11 17:00")).unwrap(), crate::todo::epoch(when("2026-12-25 17:00")).unwrap());
        assert_eq!(g.reminders, vec![Reminder { name: "Back up the laptop".into(), at: fri11, every: Some("every other Friday at 5:00 PM, next on December 11".into()) }], "{:?}", g.log);
        assert_eq!(reminder_note(&g.reminders).unwrap(), "I'll remind you every other Friday at 5:00 PM, next on December 11.");
        let laptop = id_of("Back up the laptop").await;
        let weeks = tags_of(laptop).await.into_iter().find(|t| t.starts_with("repeat:")).unwrap();
        assert!(weeks.starts_with("repeat:other") && weeks.ends_with(":fri@17:00"), "{weeks}");
        // Said again in the week between, it keeps its weeks: the 25th, not the 18th.
        let next_monday = when("2026-12-14 09:30");
        let again = apply_actions_at(&pool, "u", &[add("back up the laptop")], Some("remind me every other Friday at 5 pm to back up the laptop"), next_monday).await;
        assert_eq!(again.reminders, vec![Reminder { name: "Back up the laptop".into(), at: fri25, every: Some("every other Friday at 5:00 PM, next on December 25".into()) }], "{:?}", again.log);
        assert_eq!(tags_of(laptop).await.into_iter().find(|t| t.starts_with("repeat:")).unwrap(), weeks);
        // Said for another day, it starts again from the first of those still ahead.
        let moved = apply_actions_at(&pool, "u", &[add("back up the laptop")], Some("remind me every other Thursday at 5 pm to back up the laptop"), next_monday).await;
        assert_eq!((moved.reminders[0].at, moved.reminders[0].every.as_deref()), (crate::todo::epoch(when("2026-12-17 17:00")).unwrap(), Some("every other Thursday at 5:00 PM, next on December 17")));
        // The line turned it into one time; the message says every year at the same hour.
        let h = apply_actions_at(&pool, "u", &[add("file the taxes at 10 am")], Some("remind me every year on April 1 at 10 am to file the taxes"), monday).await;
        assert_eq!(h.reminders, vec![Reminder { name: "File the taxes".into(), at: crate::todo::epoch(when("2027-04-01 10:00")).unwrap(), every: Some("every year on April 1 at 10:00 AM".into()) }], "{:?}", h.log);

        // A way of repeating that is not done: the task with its words, no time, and it is said.
        let q = apply_actions_at(&pool, "u", &[add("do the books every three months on the 1st at 9")], None, monday).await;
        assert!(q.reminders.is_empty());
        assert_eq!(q.not_repeated, vec!["Do the books every three months on the 1st at 9"]);
        assert_eq!(no_repeat_note(&q.not_repeated).unwrap(), "I can repeat a reminder every day, on days of the week, every other week, on a day of every month or on a date every year, at one time of day. This one is on the list with no reminder.");
        // The same when only the message says it, and when the line turned it into one time.
        let r = apply_actions_at(&pool, "u", &[add("water the ferns")], Some("remind me every two weeks at 5 pm to water the ferns"), monday).await;
        assert!(r.reminders.is_empty() && r.not_repeated == vec!["Water the ferns"], "{:?}", r.log);
        let t = apply_actions_at(&pool, "u", &[add("check the filters at 10 am")], Some("remind me every month at 10 am to check the filters"), monday).await;
        assert!(t.reminders.is_empty() && t.not_repeated.len() == 1, "{:?}", t.log);
        // How often with no clock time: a plain task with its words, like a day with no time.
        let i = apply_actions_at(&pool, "u", &[add("call mom every Sunday")], None, monday).await;
        assert!(i.reminders.is_empty() && i.not_repeated.is_empty());
        let items = list_items(&pool, "u", "todo").await;
        for name in ["Do the books every three months on the 1st at 9", "Water the ferns", "Check the filters at 10 am", "Call mom every Sunday", "Call Ana"] {
            let it = items.iter().find(|i| i.name == name).unwrap_or_else(|| panic!("{name}: {:?}", items.iter().map(|i| &i.name).collect::<Vec<_>>()));
            assert!(it.due.is_none() && it.repeat.is_none() && it.state == "needed", "{name}");
        }
        for (name, says) in [("Pay the rent", "every month on the 1st at 9:00 AM"), ("File the taxes", "every year on April 1 at 10:00 AM"), ("Back up the laptop", "every other Thursday at 5:00 PM, next on ")] {
            let it = items.iter().find(|i| i.name == name).unwrap_or_else(|| panic!("{name}"));
            assert!(it.repeat.as_deref().map_or(false, |r| r.starts_with(says)) && it.due.is_some() && it.state == "needed", "{name}: {:?}", it.repeat);
        }
        assert!(no_repeat_note(&[]).is_none() && no_repeat_note(&["a".into(), "b".into()]).unwrap().contains("These are on the list"));
    }

    /// A task put on a real list from outside the app's window, by the code the chat ends in
    /// (`add_task`). The write is an ordinary one: the database's own triggers queue the row
    /// for the paired devices, and a running app sends it at its next look at the queue.
    /// Nothing is done unless both names are set, and a repeat the app does not do is refused:
    ///   ZYNK_TASK_DB=~/.local/share/zynkbot/zynkbot.db ZYNK_TASK="write the blog post every Friday at nine" \
    ///     LD_LIBRARY_PATH=lib/vosk cargo test --features cuda --lib add_a_task_from_outside -- --ignored --nocapture
    /// ZYNK_TASK_USER names the list's owner; left out, it is the owner of the newest task there.
    #[tokio::test]
    #[ignore]
    async fn add_a_task_from_outside_the_window() {
        let (Ok(db), Ok(task)) = (std::env::var("ZYNK_TASK_DB"), std::env::var("ZYNK_TASK")) else { println!("ZYNK_TASK_DB and ZYNK_TASK are not both set: nothing done"); return };
        let path = db.replace('~', &std::env::var("HOME").unwrap_or_default());
        let opts = sqlx::sqlite::SqliteConnectOptions::new().filename(&path).create_if_missing(false).foreign_keys(true).busy_timeout(std::time::Duration::from_secs(15));
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect_with(opts).await.expect("the database opens");
        let user = match std::env::var("ZYNK_TASK_USER") {
            Ok(u) => u,
            Err(_) => sqlx::query_scalar::<_, String>("SELECT user_id FROM memories WHERE namespace = 'todo' AND user_id IS NOT NULL ORDER BY id DESC LIMIT 1")
                .fetch_one(&pool).await.expect("a task on the list to take the owner from, or ZYNK_TASK_USER"),
        };
        let read = read_task(&task, &[], None, chrono::Local::now().naive_local());
        assert!(!read.not_repeated, "a way of repeating the app does not do: nothing added");
        let added = add_task(&pool, &user, get("todo").unwrap(), &task, &[], None).await.expect("the task is added");
        let note = added.reminder().and_then(|r| reminder_note(&[r])).unwrap_or_else(|| "no reminder".into());
        println!("added to the to-do list: {} (row {}). {}", added.name, added.id, note);
        pool.close().await;
    }

    #[test]
    fn a_reminder_asked_for_with_the_time_first_is_read_by_the_app() {
        for (said, task) in [
            ("remind me every Friday at nine to write the blog post", "write the blog post every Friday at nine"),
            ("Hey Zynk, remind me every Friday at nine to write the blog post.", "write the blog post every Friday at nine"),
            ("Remind me on Fridays at 9 am to write the newsletter", "write the newsletter on Fridays at 9 am"),
            ("remind me every day to take my pills at 8 am", "take my pills at 8 am every day"),
            ("remind me every Monday to Friday at 8 to take my pills", "take my pills every Monday to Friday at 8"),
            ("remind me every Monday to Friday to take my pills at 8", "take my pills at 8 every Monday to Friday"),
            ("remind me daily at 7 to stretch", "stretch daily at 7"),
            ("remind me every Friday at 9, to write the blog post", "write the blog post every Friday at 9"),
            // One time, said first.
            ("remind me at 3 pm to call the vet", "call the vet at 3 pm"),
            ("please remind me tomorrow at 9 to call the dentist", "call the dentist tomorrow at 9"),
            ("remind me in 20 minutes to check the oven", "check the oven in 20 minutes"),
            // A way of repeating that is not done keeps its words: add_task adds it with no time, and the reply says so.
            ("remind me every other Friday at nine to write the blog post", "write the blog post every other Friday at nine"),
            ("remind me every month on the 1st at 9 to pay the rent", "pay the rent every month on the 1st at 9"),
            // As before.
            ("remind me to write the blog post every Friday at nine", "write the blog post every Friday at nine"),
            ("add write the blog post every Friday at nine to my to-do list", "write the blog post every Friday at nine"),
        ] { assert_eq!(todo_asked(said).as_deref(), Some(task), "{said}"); }
        for said in ["remind me about the meeting to discuss budgets", "remind me on Friday to call Bob", "remind me later to do that", "remind me every Friday at nine to do that",
            "remind me every Friday at nine", "remind me every time to lock the door", "remind me every day at 9 that I need to call mom"] {
            assert_eq!(todo_asked(said), None, "{said}");
        }
        // What the app then makes of each.
        use crate::todo::{task_repeat, Repeats};
        let rule = |said: &str| match task_repeat(&todo_asked(said).unwrap()) { Repeats::Every(name, r) => format!("{name} | {}", r.tag()), other => format!("{other:?}") };
        assert_eq!(rule("remind me every Friday at nine to write the blog post"), "write the blog post | fri@09:00");
        assert_eq!(rule("Remind me on Fridays at 9 am to write the newsletter"), "write the newsletter | fri@09:00");
        assert_eq!(rule("remind me every day to take my pills at 8 am"), "take my pills | daily@08:00");
        assert_eq!(rule("remind me every Monday to Friday at 8 to take my pills"), "take my pills | mon+tue+wed+thu+fri@08:00");
        assert_eq!(rule("remind me every Monday to Friday to take my pills at 8"), "take my pills | mon+tue+wed+thu+fri@08:00");
        // Every other week, every month on a day and every year on a date (2026-12-09).
        assert_eq!(rule("remind me every other Friday at nine to write the blog post"), "write the blog post | other0:fri@09:00");
        assert_eq!(rule("remind me every month on the 1st at 9 to pay the rent"), "pay the rent | monthly-1@09:00");
        assert_eq!(rule("remind me on the 1st of every month at 9 to pay the rent"), "pay the rent | monthly-1@09:00");
        assert_eq!(rule("remind me to pay the rent on the first of every month at 9 am"), "pay the rent | monthly-1@09:00");
        assert_eq!(rule("remind me every year on March 3 at 9 to renew the domain"), "renew the domain | yearly-03-03@09:00");
        assert_eq!(rule("remind me to call grandma every year on December 25th at 8 am"), "call grandma | yearly-12-25@08:00");
        assert_eq!(rule("remind me every two weeks on Friday at 5 pm to back up the laptop"), "back up the laptop | other0:fri@17:00");
        assert_eq!(rule("remind me every three months on the 1st at 9 to do the books"), "NotDone");
        assert_eq!(rule("remind me every month at 9 to check the filters"), "NotDone");
        // An alarm asked for with a repeat is a task that repeats.
        assert_eq!(todo_asked("I need to take my pills every day at 8 am, can you set an alarm?").as_deref(), Some("take my pills every day at 8 am"));
        // A reminder asked for with other words in front (KI-161): read as "remind me" is.
        for (said, made) in [
            ("I'd like a weekly reminder to write the newsletter on Mondays at 2 pm", "write the newsletter | mon@14:00"),
            ("I would like a weekly reminder to water the plants on Mondays at 2 pm", "water the plants | mon@14:00"),
            ("I want to be reminded every day at 8 am to take my vitamins", "take my vitamins | daily@08:00"),
            ("I need a recurring reminder to pay the cleaner every Friday at noon", "pay the cleaner | fri@12:00"),
            ("Hey Zynk, I\u{2019}d like you to remind me to stretch every weekday at 7:30 am.", "stretch | mon+tue+wed+thu+fri@07:30"),
            ("I'd like a daily reminder to take my pills at 8 am", "take my pills | daily@08:00"),
            ("Can I get a daily reminder at 8 am to take my pills?", "take my pills | daily@08:00"),
            ("set a nightly reminder to lock the doors at 10", "lock the doors | daily@22:00"),
            ("I need a weekly reminder to call mom on Sunday at 5 pm", "call mom | sun@17:00"),
            ("Could you set up a recurring reminder for every Tuesday at 7 pm to take out the recycling?", "take out the recycling | tue@19:00"),
            ("I'd like you to set a weekly reminder to back up the laptop on Saturdays at 10 am", "back up the laptop | sat@10:00"),
            ("please add a reminder to feed the cat every morning at 7 to my to-do list", "feed the cat | daily@07:00"),
            ("I'd like a monthly reminder to pay the rent on the 1st at 9", "pay the rent | monthly-1@09:00"),
            ("I need a yearly reminder to renew the domain on March 3 at 9 am", "renew the domain | yearly-03-03@09:00"),
            ("I'd like a monthly reminder to check the filters at 9", "NotDone"),
            ("I need a weekly reminder to call mom at 5 pm", "NotDone"),
        ] { assert_eq!(rule(said), made, "{said}"); }
        // One time, and no time: the task as "remind me to" gives it.
        for (said, task) in [
            ("I'd like a reminder to call the vet at 4 pm", "call the vet at 4 pm"),
            ("I want to be reminded at 3 pm to call the vet", "call the vet at 3 pm"),
            ("I need you to remind me to call the plumber", "call the plumber"),
            ("Can you give me a reminder to book the flights tomorrow at noon?", "book the flights tomorrow at noon"),
            ("I'd like you to set a reminder to call mom at 5", "call mom at 5"),
        ] { assert_eq!(todo_asked(said).as_deref(), Some(task), "{said}"); }
        // Not a task: nothing named, something else asked, a second sentence, or "recurring" with no how often.
        for said in ["I'd like a reminder", "I want to be reminded", "I need a reminder about the meeting", "I'd like to be reminded of that", "I want to be reminded to do that",
            "Did you set a reminder for Friday?", "do I have a reminder to call mom?", "cancel my reminder to call mom", "I set a weekly reminder to call mom on Sundays at 5",
            "I need a recurring reminder to pay the cleaner at noon", "I'd like a weekly reminder to write the newsletter on Mondays at 2 pm. Also, what is the weather?",
            "I'd like a reminder for 4 pm", "set a daily reminder"] {
            assert_eq!(todo_asked(said), None, "{said}");
        }
        // A reminder "set up", with the time or how often after "for".
        for (said, task) in [
            ("Can you set up a reminder for every Sunday at 6 pm to call my mom?", "call my mom every Sunday at 6 pm"),
            ("Hey Zynk, set a reminder for every weekday at 7:30 am to walk the dog", "walk the dog every weekday at 7:30 am"),
            ("Can you set up a reminder for tomorrow at 6 pm to call my mom?", "call my mom tomorrow at 6 pm"),
            ("set me up a reminder for 6 pm to call my mom", "call my mom 6 pm"),
            ("Set up a reminder to call my mom every Sunday at 6 pm", "call my mom every Sunday at 6 pm"),
            // Every month on a day, and a way of repeating that is not done: the words are kept
            // either way, and what the app makes of them is below.
            ("set a reminder for every month on the 1st at 9 to pay the rent", "pay the rent every month on the 1st at 9"),
            ("I need to pay the rent every month on the 1st at 9, can you set a reminder?", "pay the rent every month on the 1st at 9"),
            ("set a reminder for every three months on the 1st at 9 to do the books", "do the books every three months on the 1st at 9"),
        ] { assert_eq!(todo_asked(said).as_deref(), Some(task), "{said}"); }
        assert_eq!(rule("Can you set up a reminder for every Sunday at 6 pm to call my mom?"), "call my mom | sun@18:00");
        assert_eq!(rule("set a reminder for every month on the 1st at 9 to pay the rent"), "pay the rent | monthly-1@09:00");
        assert_eq!(rule("set a reminder for every three months on the 1st at 9 to do the books"), "NotDone");
        // "..., can you remind me" closing a message that says how often.
        for (said, task) in [
            ("every weekday at 7:30 I need to walk the dog, can you remind me", "walk the dog every weekday at 7:30"),
            ("Every weekday at 7:30, I need to walk the dog. Can you remind me?", "walk the dog Every weekday at 7:30"),
            ("I need to walk the dog every weekday at 7:30, can you remind me?", "walk the dog every weekday at 7:30"),
            ("Hey Zynk, I have to take my pills every day at 8 am. Remind me.", "take my pills every day at 8 am"),
            ("Take the bins out every Thursday at 8 pm, please remind me", "Take the bins out every Thursday at 8 pm"),
            ("I should back up the laptop every other Saturday at 10 am can you remind me", "back up the laptop every other Saturday at 10 am"),
            // The when said first under an alarm asked for: the task is what follows "I need to".
            ("At 4 pm I need to call the vet, can you set an alarm?", "call the vet At 4 pm"),
        ] { assert_eq!(todo_asked(said).as_deref(), Some(task), "{said}"); }
        assert_eq!(rule("every weekday at 7:30 I need to walk the dog, can you remind me"), "walk the dog | mon+tue+wed+thu+fri@07:30");
        assert_eq!(rule("Every weekday at 7:30, I need to walk the dog. Can you remind me?"), "walk the dog | mon+tue+wed+thu+fri@07:30");
        assert_eq!(rule("I should back up the laptop every other Saturday at 10 am can you remind me"), "back up the laptop | other0:sat@10:00");
        // One time asked for that way is the model's, which reads it; so is how often with no
        // clock time, and a "remind me" that does not close the message as an ask.
        for said in ["I need to call the vet at 4 pm, can you remind me", "at 4 pm I need to call the vet, can you remind me", "I need to call mom every Sunday, can you remind me",
            "I walk the dog every weekday at 7:30. Can you remind me to buy treats?", "every weekday at 7:30 I walk the dog, don't remind me", "every weekday at 7:30 I walk the dog, what did I ask you to remind me"] {
            assert_eq!(todo_asked(said), None, "{said}");
        }
        // An alarm or a timer by itself is the clock's, not a task.
        for said in ["set an alarm for 7 am", "set up an alarm for 7 am", "set up a timer for 5 minutes", "can you set up a reminder?", "set a reminder for every Friday at nine", "set up a reminder for every time I leave to lock the door"] {
            assert_eq!(todo_asked(said), None, "{said}");
        }
    }

    #[test]
    fn a_reply_that_copies_the_kits_example_changes_nothing() {
        let line = |kit: &str, verb: &str, item: &str| KitAction { kit: kit.into(), verb: verb.into(), fields: vec![item.into()] };
        // The To-do example's passport under a message about chicken: not applied, and the task the message asks for is added by the app.
        let mut text = "User: add renew my passport to my to-do list\nReply:\nAdded renew my passport.".to_string();
        let mut actions = vec![line("todo", "add", "renew my passport")];
        let log = mend_copied_reply("remind me to take the chicken out of the freezer at 4", true, &mut text, &mut actions);
        assert_eq!(log.len(), 3, "{log:?}");
        assert_eq!(actions.len(), 1);
        assert_eq!((actions[0].kit.as_str(), actions[0].verb.as_str(), actions[0].fields[0].as_str()), ("todo", "add", "take the chicken out of the freezer at 4"));
        assert!(text.is_empty());
        // Instructions read back with the right line written twice: one line is kept.
        let mut text = "To-do list is on. The user keeps a to-do list with Zynkbot.\nAdded.".to_string();
        let mut actions = vec![line("todo", "add", "take chicken out of freezer at 4"), line("todo", "add", "Take chicken out of freezer at 4")];
        mend_copied_reply("remind me to take the chicken out of the freezer at 4", true, &mut text, &mut actions);
        assert_eq!((actions.len(), text.as_str()), (1, ""));
        assert_eq!(describe(&[line("todo", "add", "stretch in 2 minutes")]), "Added stretch to your to-do list.");
        assert_eq!((added_to("Call the dentist.", "to-do list"), added_to("NASA form", "to-do list")), ("Added call the dentist to your to-do list.".to_string(), "Added NASA form to your to-do list.".to_string()));
        assert_eq!(describe(&[line("grocery", "add", "milk at 5")]), "Added milk at 5 to your grocery list.");
        // The same line under a message that does ask for it stays.
        let mut text = "Added renew my passport.".to_string();
        let mut actions = vec![line("todo", "add", "renew my passport")];
        assert!(mend_copied_reply("add renew my passport to my to-do list", true, &mut text, &mut actions).is_empty());
        assert_eq!((actions.len(), text.as_str()), (1, "Added renew my passport."));
        // The Grocery example's milk under "I had toast and coffee": dropped, and the person is asked again.
        let mut text = "User: add milk to my grocery list Reply: Added milk.".to_string();
        let mut actions = vec![line("grocery", "add", "milk")];
        mend_copied_reply("I had toast and coffee this morning", true, &mut text, &mut actions);
        assert!(actions.is_empty());
        assert_eq!(text, LOST_THREAD);
        // "We're out of milk" is the example's own first half and a real request: milk stays,
        // and the example's bananas, which the message does not name, do not come along.
        let mut actions = vec![line("grocery", "add", "milk"), line("grocery", "add", "bananas")];
        let mut text = "Added milk.".to_string();
        assert_eq!(mend_copied_reply("we're out of milk", false, &mut text, &mut actions).len(), 1);
        assert_eq!((actions.len(), actions[0].fields[0].as_str(), text.as_str()), (1, "milk", "Added milk."));
        // The plain forms of asking, read by the app when the reply added nothing.
        for (m, task) in [("remind me to call the plumber", "call the plumber"), ("Remind me to walk at 1 p.m. today.", "walk at 1 p.m. today"), ("please add book a haircut to my to-do list", "book a haircut"),
            ("put take the car in for an oil change on my list of things to do", "take the car in for an oil change"), ("don't let me forget to water the plants", "water the plants")] {
            assert_eq!(todo_asked(m).as_deref(), Some(task), "{m}");
            let (mut text, mut actions) = ("Sure.".to_string(), Vec::new());
            mend_copied_reply(m, true, &mut text, &mut actions);
            assert_eq!(actions.len(), 1, "{m}");
        }
        for m in ["remind me to do that", "add milk and eggs", "I should call the plumber", "what do I have to do today", "remind me what Dana's bird is"] { assert_eq!(todo_asked(m), None, "{m}"); }
        // Where a thing put in the kitchen is kept (kitchen_place, KI-153): the Scanner's "I have this".
        for (thing, shelf) in [("chicken thighs", "fridge"), ("boneless chicken thighs", "fridge"), ("eggs", "fridge"), ("spinach", "fridge"), ("marinara", "cupboard"), ("rice", "cupboard"),
            ("potatoes", "cupboard"), ("onions", "cupboard"), ("cumin", "spices"), ("taco seasoning", "spices"), ("frozen peas", "freezer"), ("ice cream", "freezer"), ("paper towels", "cupboard")] {
            assert_eq!(kitchen_place(thing), shelf, "{}", thing);
        }
        assert_eq!(crate::freezer::said("6 pounds of chicken"), ("chicken (1 lb)".to_string(), 6));
        // A task asked for as an alarm or timer, with a time: the app adds it and reminds (KI-127).
        assert_eq!(todo_asked("call my mechanic at 3 o'clock, can you set a timer or alarm?").as_deref(), Some("call my mechanic at 3 o'clock"));
        assert_eq!(todo_asked("I need to call the vet at 4 pm, set me an alarm").as_deref(), Some("call the vet at 4 pm"));
        assert_eq!(todo_asked("set an alarm for 4 pm"), None, "an alarm alone is the app's alarm, not a task");
        assert_eq!(todo_asked("set a timer for 10 minutes"), None);
        assert_eq!(todo_asked("call the vet, set me an alarm"), None, "no time, no reminder: the model is asked");
        // A thing to buy is the Grocery list's when that kit is on; the app's plain path steps aside for it.
        assert!(shopping_task("buy bread") && shopping_task("Pick up the dry cleaning") && !shopping_task("call the plumber") && !shopping_task("get up early at six") && shopping_task("get milk") && shopping_task("get some eggs") && !shopping_task("get the car inspected"));
        assert_eq!(shopping_item("get bread").as_deref(), Some("bread"));
        assert_eq!(shopping_item("buy some milk at the store").as_deref(), Some("milk"));
        assert_eq!(shopping_item("pick up the eggs on the way home").as_deref(), Some("eggs"));
        assert_eq!(shopping_item("Order a dozen eggs please").as_deref(), Some("a dozen eggs"));
        assert_eq!(shopping_item("call the vet"), None);
        // "Remind me to buy bread" with the Grocery line the model wrote: nothing more is added.
        let (mut text, mut actions) = ("Added bread.".to_string(), vec![line("grocery", "add", "bread")]);
        assert!(mend_copied_reply("remind me to buy bread", true, &mut text, &mut actions).is_empty());
        assert_eq!(actions.len(), 1);
        // With the To-do kit not sent, the app adds nothing.
        let (mut text, mut actions) = ("Sure.".to_string(), Vec::new());
        assert!(mend_copied_reply("remind me to call the plumber", false, &mut text, &mut actions).is_empty());
    }

    #[test]
    fn a_vector_handed_over_is_used_and_an_unknown_earlier_message_computes_nothing() {
        let diet = get("diet").unwrap();
        // No vector held for this text: "not like", without the sentence model being asked.
        assert_eq!(like_score_if_held(diet, "a sentence nobody has sent in this run 7f3a"), Some(-1.0));
        // A kit with no example sentences never asks.
        assert_eq!(like_score(get("todo").unwrap(), "anything"), Some(-1.0));
        remember_vector("  a sentence handed over 7f3a ", &[0.0; 384]);
        assert!(LIKE_VECTORS.lock().unwrap().contains_key("a sentence handed over 7f3a"));
    }

    #[test]
    fn a_kit_is_sent_when_the_message_could_be_for_it() {
        let on: Vec<&Kit> = ["todo", "grocery", "kitchen", "diet"].iter().map(|id| get(id).unwrap()).collect();
        let no_names: HashMap<String, Vec<String>> = HashMap::new();
        let far = |_: &Kit, _: &str| Some(-1.0f32);
        let ids = |m: &str, earlier: &[&str], names: &HashMap<String, Vec<String>>, like: &dyn Fn(&Kit, &str) -> Option<f32>| -> Vec<String> {
            let e: Vec<String> = earlier.iter().map(|s| s.to_string()).collect();
            route_kits(&on, m, &e, names, like).into_iter().map(|(id, _)| id).collect()
        };
        // Every shipped kit that speaks to the model says when it is sent.
        for k in all() { assert!(k.instructions.trim().is_empty() || k.route.is_some(), "{} has instructions and no route", k.id); }
        // Nothing of any kit's: nothing is sent.
        for m in ["what time is it", "tell me about the Roman empire", "who wrote Moby Dick?", "thanks, that's all"] { assert!(ids(m, &[], &no_names, &far).is_empty(), "{m}"); }
        // A kit's own words.
        assert_eq!(ids("we're out of coffee", &[], &no_names, &far), vec!["grocery"]);
        assert_eq!(ids("remind me to call the plumber", &[], &no_names, &far), vec!["todo"]);
        assert_eq!(ids("how many calories so far", &[], &no_names, &far), vec!["diet"]);
        // The Kitchen brings the Grocery kit, whose change lines its instructions use.
        assert_eq!(ids("any good recipe ideas?", &[], &no_names, &far), vec!["grocery", "kitchen"]);
        // The start of a word counts ("calorie" in "calories"), the middle of one does not ("ate" in "late", "eat" in "weather").
        assert!(ids("I was late and the weather was great", &[], &no_names, &far).is_empty());
        // The name of something the kit holds.
        let names: HashMap<String, Vec<String>> = [("todo".to_string(), vec!["Call the dentist".to_string()]), ("kitchen".to_string(), vec!["Chili".to_string()]), ("diet".to_string(), vec!["hash browns".to_string()])].into();
        assert_eq!(ids("the dentist called back", &[], &names, &far), vec!["todo"]);
        assert_eq!(ids("the chili again?", &[], &names, &far), vec!["grocery", "kitchen"]);
        assert_eq!(ids("it was only half the hash browns", &[], &names, &far), vec!["diet"]);
        // Close in meaning to one of its examples, by the sentence model (a stand-in here).
        let near_grocery = |k: &Kit, _: &str| Some(if k.id == "grocery" { LIKE_AT } else { LIKE_AT - 0.01 });
        assert_eq!(ids("paper towels and dish soap", &[], &no_names, &near_grocery), vec!["grocery"]);
        // The conversation is in a kit: the two messages before count, the third back does not.
        assert_eq!(ids("and a dozen of those", &["we're out of coffee"], &no_names, &far), vec!["grocery"]);
        assert_eq!(ids("thanks", &["we're out of coffee", "what time is it"], &no_names, &far), vec!["grocery"]);
        assert!(ids("thanks", &["we're out of coffee", "what time is it", "who wrote Moby Dick?"], &no_names, &far).is_empty());
        // If the sentence model cannot be run, every kit is sent, as before there was routing.
        assert_eq!(ids("what time is it", &[], &no_names, &|_, _| None).len(), 4);
        // A kit that says nothing about when (a kit written before 2026-12-07, or one that wants every message) is always sent.
        let mut plain = get("grocery").unwrap().clone();
        plain.route = None;
        assert_eq!(route_kits(&[&plain], "what time is it", &[], &no_names, &far), vec![("grocery".to_string(), "always".to_string())]);
    }

    /// The routing measured, with the real sentence model: labs/reply_bench/route_cases.json
    /// (wordings written to be outside the kits' word lists, and messages for no kit) and
    /// every kit case of the reply bench, with all four kits on. Fails if a kit a message
    /// needs is not sent. Run: cargo test --features cuda --lib route_bench -- --ignored --nocapture
    #[test]
    #[ignore]
    fn route_bench() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../labs/reply_bench");
        let on: Vec<&Kit> = ["todo", "grocery", "kitchen", "diet"].iter().map(|id| get(id).unwrap()).collect();
        let (mut needed, mut missed, mut by_like, mut none_total, mut none_quiet, mut sent_total, mut seen) = (0, Vec::new(), 0, 0, 0, 0usize, 0usize);
        let (mut one_total, mut one_right) = (0, 0);
        let mut check = |label: &str, message: &str, earlier: &[String], names: &HashMap<String, Vec<String>>, need: &[String], none: bool| {
            let sent = route_kits(&on, message, earlier, names, &like_score);
            seen += 1; sent_total += sent.len();
            // What choosing one kit by the kits' words alone would give (pick_one); the app asks
            // the model instead (which_kit_bench has that count).
            if !none && need.len() == 1 {
                one_total += 1;
                if pick_one(&on, &sent, message, earlier, names, &like_score).map(|(id, _)| id).as_ref() == Some(&need[0]) { one_right += 1; }
            }
            if none { none_total += 1; if sent.is_empty() { none_quiet += 1; } else { println!("  for no kit, sent {:?}: {label} {message}", sent); } }
            for n in need {
                // A task asked for in the plainest words is added by the app before any model
                // is asked (chat.rs, todo_asked): whether the To-do kit's text would have gone
                // with it does not matter ("I need to call the vet at 4 pm, set me an alarm").
                if n == "todo" && todo_asked(message).is_some() { continue; }
                needed += 1;
                match sent.iter().find(|(id, _)| id == n) {
                    Some((_, why)) => { if why.starts_with("like") { by_like += 1; println!("  by the sentence model ({why}): {n}: {message}"); } }
                    None => { let score = like_score(get(n).unwrap(), message).unwrap_or(-9.0); missed.push(format!("{label} needs {n} (like its examples by {score:.2}): {message}")); }
                }
            }
        };
        let own: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("route_cases.json")).unwrap()).unwrap();
        for (i, c) in own["cases"].as_array().unwrap().iter().enumerate() {
            let strs = |v: &serde_json::Value| -> Vec<String> { v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() };
            let names: HashMap<String, Vec<String>> = c["names"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), strs(v))).collect()).unwrap_or_default();
            let need = strs(&c["kits"]);
            check(&format!("route {}", i + 1), c["message"].as_str().unwrap(), &strs(&c["earlier"]), &names, &need, need.is_empty());
        }
        for file in ["cases_todo.json", "cases_grocery.json", "cases_kitchen.json", "cases_diet.json"] {
            let set: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join(file)).unwrap()).unwrap();
            for c in set["cases"].as_array().unwrap() {
                let strs = |v: &serde_json::Value| -> Vec<String> { v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() };
                let kits: Vec<String> = c["kit"].as_str().unwrap_or("").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                // The kits a case needs: those its expected lines name; its one kit when it must say something from it; the Kitchen in the Kitchen's own set.
                let mut need: Vec<String> = strs(&c["actions"]).iter().map(|a| a.split_once(':').filter(|(k, _)| kits.iter().any(|x| x == k)).map(|(k, _)| k.to_string()).unwrap_or_else(|| kits[0].clone())).collect();
                if need.is_empty() && kits.len() == 1 && !strs(&c["must"]).is_empty() { need.push(kits[0].clone()); }
                if file == "cases_kitchen.json" && need.is_empty() { need.push("kitchen".into()); }
                need.sort(); need.dedup();
                let list = strs(&c["list"]);
                let mut names: HashMap<String, Vec<String>> = HashMap::new();
                for k in &kits {
                    names.insert(k.clone(), match k.as_str() {
                        "kitchen" => strs(&c["meals"]).iter().map(|m| m.split('|').next().unwrap_or("").trim().to_string()).collect(),
                        "diet" => list.iter().map(|n| crate::diet::split_amount(n).1).collect(),
                        _ => list.iter().cloned().chain(strs(&c["pantry"])).collect(),
                    });
                }
                let earlier: Vec<String> = c["history"].as_array().map(|h| h.iter().filter(|t| t["role"] == "user").filter_map(|t| t["content"].as_str().map(String::from)).collect()).unwrap_or_default();
                // A case that wants no line from any kit: what it is sent all the same is worth seeing.
                if need.is_empty() {
                    let its: Vec<&Kit> = kits.iter().filter_map(|k| get(k)).collect();
                    let sent = route_kits(&its, c["message"].as_str().unwrap(), &earlier, &names, &like_score);
                    if !sent.is_empty() { println!("  needs no kit, sent {}: {file} {} {}", sent.iter().map(|(id, why)| format!("{id} ({why})")).collect::<Vec<_>>().join(", "), c["id"].as_str().unwrap_or(""), c["message"].as_str().unwrap()); }
                }
                check(&format!("{file} {}", c["id"].as_str().unwrap_or("")), c["message"].as_str().unwrap(), &earlier, &names, &need, false);
            }
        }
        // The general sets: messages for no kit, as most messages are.
        for file in ["cases.json", "cases_2.json"] {
            let set: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join(file)).unwrap()).unwrap();
            let (mut quiet, mut total) = (0, 0);
            for c in set["cases"].as_array().unwrap() {
                let sent = route_kits(&on, c["message"].as_str().unwrap(), &[], &HashMap::new(), &like_score);
                total += 1; if sent.is_empty() { quiet += 1; } else { println!("  general, sent {:?}: {}", sent.iter().map(|(id, why)| format!("{id} ({why})")).collect::<Vec<_>>(), c["message"].as_str().unwrap()); }
            }
            println!("{file}: {quiet} of {total} general messages get no kit");
        }
        println!("\n--- routing: {} of {} needed kits sent ({} of them by the sentence model alone); {} of {} messages for no kit get none; {:.1} kits a message on the kit cases, 4 before",
            needed - missed.len(), needed, by_like, none_quiet, none_total, sent_total as f32 / seen as f32);
        println!("--- one kit by the kits' words alone (pick_one): the kit a case needs is the one picked in {} of {}", one_right, one_total);
        for m in &missed { println!("MISSED {m}"); }
        assert!(missed.is_empty(), "{} needed kits were not sent", missed.len());
    }

    /// Every message of the routing check with the kits it needs: (label, message, earlier, names, need, for no kit).
    fn routing_cases() -> Vec<(String, String, Vec<String>, HashMap<String, Vec<String>>, Vec<String>, bool, HashMap<String, &'static str>)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../labs/reply_bench");
        let strs = |v: &serde_json::Value| -> Vec<String> { v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() };
        let mut out = Vec::new();
        let own: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("route_cases.json")).unwrap()).unwrap();
        for (i, c) in own["cases"].as_array().unwrap().iter().enumerate() {
            let names: HashMap<String, Vec<String>> = c["names"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), strs(v))).collect()).unwrap_or_default();
            let need = strs(&c["kits"]);
            let none = need.is_empty();
            // What the Grocery kit holds in these cases is on its list, to be bought.
            let standing: HashMap<String, &'static str> = names.get("grocery").map(|g| g.iter().map(|n| (n.to_lowercase(), ON_THE_LIST)).collect()).unwrap_or_default();
            out.push((format!("route {}", i + 1), c["message"].as_str().unwrap().to_string(), strs(&c["earlier"]), names, need, none, standing));
        }
        for file in ["cases_todo.json", "cases_grocery.json", "cases_kitchen.json", "cases_diet.json"] {
            let set: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join(file)).unwrap()).unwrap();
            for c in set["cases"].as_array().unwrap() {
                let kits: Vec<String> = c["kit"].as_str().unwrap_or("").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                let mut need: Vec<String> = strs(&c["actions"]).iter().map(|a| a.split_once(':').filter(|(k, _)| kits.iter().any(|x| x == k)).map(|(k, _)| k.to_string()).unwrap_or_else(|| kits[0].clone())).collect();
                if need.is_empty() && kits.len() == 1 && !strs(&c["must"]).is_empty() { need.push(kits[0].clone()); }
                if file == "cases_kitchen.json" && need.is_empty() { need.push("kitchen".into()); }
                need.sort(); need.dedup();
                let list = strs(&c["list"]);
                let mut names: HashMap<String, Vec<String>> = HashMap::new();
                for k in &kits {
                    names.insert(k.clone(), match k.as_str() {
                        "kitchen" => strs(&c["meals"]).iter().map(|m| m.split('|').next().unwrap_or("").trim().to_string()).collect(),
                        "diet" => list.iter().map(|n| crate::diet::split_amount(n).1).collect(),
                        _ => list.iter().cloned().chain(strs(&c["pantry"])).chain(strs(&c["low"])).collect(),
                    });
                }
                let earlier: Vec<String> = c["history"].as_array().map(|h| h.iter().filter(|t| t["role"] == "user").filter_map(|t| t["content"].as_str().map(String::from)).collect()).unwrap_or_default();
                let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
                let mut standing: HashMap<String, &'static str> = HashMap::new();
                if kits.iter().any(|k| k == "grocery") {
                    for n in &list { standing.insert(n.to_lowercase(), grocery_standing("needed", false, None).unwrap()); }
                    for n in strs(&c["pantry"]) { standing.insert(n.to_lowercase(), grocery_standing("bought", false, Some(&today)).unwrap()); }
                    for n in strs(&c["low"]) { standing.insert(n.to_lowercase(), grocery_standing("needed", true, None).unwrap()); }
                }
                out.push((format!("{file} {}", c["id"].as_str().unwrap_or("")), c["message"].as_str().unwrap().to_string(), earlier, names, need, false, standing));
            }
        }
        out
    }

    /// One kit for a model on the device, measured: with all four kits on, every message of
    /// the routing check goes through one_kit_start, the model is asked where that says
    /// to, and the kit kept is compared with the kit the case needs.
    /// Needs REPLY_BENCH_MODEL=<path to a .gguf>.
    /// Run: cargo test --features cuda --lib which_kit_bench -- --ignored --nocapture
    #[test]
    #[ignore]
    fn which_kit_bench() {
        let path = std::env::var("REPLY_BENCH_MODEL").expect("REPLY_BENCH_MODEL");
        let on: Vec<&Kit> = ["todo", "grocery", "kitchen", "diet"].iter().map(|id| get(id).unwrap()).collect();
        let cases = routing_cases();
        let forms: Vec<u8> = vec![0];
        let mut said: HashMap<(String, u8), String> = HashMap::new();
        for form in forms {
            for pre in [false, true] {
                PRE_RULE.store(pre, std::sync::atomic::Ordering::Relaxed);
                let (mut one_total, mut one_right, mut asked, mut settled, mut said_none_wrongly, mut none_total, mut none_quiet, mut chars) = (0, 0, 0, 0, 0, 0, 0, 0usize);
                for (label, message, earlier, names, need, none, standing) in &cases {
                    if need.len() > 1 || (!*none && need.is_empty()) { continue; }
                    let sent = route_kits(&on, message, earlier, names, &like_score);
                    let kept = match one_kit_start(&on, &sent, message, earlier, names, standing) {
                        OneKit::Settled(k, how) => { if how.is_some() { settled += 1; } k }
                        OneKit::Ask(q) => {
                            chars += q.chars().count(); asked += 1;
                            let reply = said.entry((label.clone(), form)).or_insert_with(|| crate::llm::local_models::with_cached_session(&path, |s| crate::llm::local_models::aside(||
                                s.generate(vec![crate::llm::Message { role: "user".to_string(), content: q.clone() }], Some(12), Some(0.0), None))).map(|r| r.content).unwrap_or_default());
                            let (kept, how) = one_kit_answered(&on, &sent, message, earlier, names, &like_score, Some(reply.as_str()));
                            if how.contains("named none of the choices") { println!("  UNREAD {:?}: {label} {message}", reply.trim()); }
                            kept
                        }
                    };
                    let picked = kept.first().map(|(id, _)| id.clone());
                    if *none { none_total += 1; if picked.is_none() { none_quiet += 1; } else if pre { println!("  for no kit, kept {:?}: {label} {message}", picked); } continue; }
                    one_total += 1;
                    if picked.as_deref() == Some(need[0].as_str()) { one_right += 1; }
                    else { if picked.is_none() { said_none_wrongly += 1; } if pre { println!("  WRONG: needs {}, kept {:?} of {:?}: {label} {message}", need[0], picked, sent.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>()); } }
                }
                println!("--- the app's own reading of 'out of' {}: the kit needed is the one kept in {} of {}; the model asked {} times, {} settled by the app; {} left with no kit where one was needed; {} of {} messages for no kit get none; question about {} characters",
                    if pre { "used" } else { "not used" }, one_right, one_total, asked, settled, said_none_wrongly, none_quiet, none_total, if asked > 0 { chars / asked } else { 0 });
            }
        }
        PRE_RULE.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// One kit at most for a model on the device: nothing is asked when one kit fits or the
    /// app's own reading settles it; otherwise the model's answer is the kit kept, "none"
    /// sends no kit, and with no usable answer the message's own words decide.
    #[test]
    fn a_model_on_the_device_gets_one_kit_at_most() {
        let on: Vec<&Kit> = ["todo", "grocery", "kitchen", "diet"].iter().map(|id| get(id).unwrap()).collect();
        let mut names: HashMap<String, Vec<String>> = HashMap::new();
        let no_like = |_: &Kit, _: &str| -> Option<f32> { None };
        let fits = |id: &str| (id.to_string(), "said \"a word\"".to_string());
        // One kit fits, or none: nothing to choose and nothing asked.
        let mut standing: HashMap<String, &'static str> = HashMap::new();
        assert!(matches!(one_kit_start(&on, &[fits("kitchen")], "what can I make tonight?", &[], &names, &standing), OneKit::Settled(k, None) if k.len() == 1));
        assert!(matches!(one_kit_start(&on, &[], "who wrote Moby Dick?", &[], &names, &standing), OneKit::Settled(k, None) if k.is_empty()));
        // Several fit: the model is asked, with the kits that fit as its choices and no others.
        let dinner = "What should I eat for dinner?";
        let sent = vec![fits("kitchen"), fits("diet")];
        let OneKit::Ask(q) = one_kit_start(&on, &sent, dinner, &[], &names, &standing) else { panic!("the model is asked") };
        assert!(q.contains("- kitchen: ") && q.contains("- diet: ") && q.contains("- none: ") && !q.contains("- grocery") && !q.contains("- todo"), "{q}");
        assert!(q.contains("The message: \"What should I eat for dinner?\"") && !q.contains("The message before"), "{q}");
        assert!(q.chars().count() < 420, "a short question, {} characters: {q}", q.chars().count());
        // Its answer is the kit kept, with the reason it fitted.
        let (kept, how) = one_kit_answered(&on, &sent, dinner, &[], &names, &no_like, Some("{\"for\": \"kitchen\"}"));
        assert_eq!(kept, vec![fits("kitchen")]);
        assert!(how.contains("said kitchen"), "{how}");
        // "none" sends no kit.
        let (kept, how) = one_kit_answered(&on, &sent, dinner, &[], &names, &no_like, Some("{\"for\": \"none\"}"));
        assert!(kept.is_empty() && how.contains("none of them"), "{how}");
        // A kit that was not among the choices, or no answer at all (Stop, or the model could
        // not be asked): the kit whose own words the message says most.
        for reply in [Some("{\"for\": \"grocery\"}"), Some("I am not sure."), None] {
            let (kept, how) = one_kit_answered(&on, &sent, dinner, &[], &names, &no_like, reply);
            assert_eq!(kept.first().map(|(id, _)| id.as_str()), Some("kitchen"), "{reply:?}: {how}");
            assert!(how.contains(if reply.is_some() { "named none of the choices" } else { "no answer came" }), "{how}");
        }
        // "We're out of eggs" is the Grocery kit's by the app's own reading: no question.
        let three = vec![fits("grocery"), fits("kitchen"), fits("diet")];
        assert!(matches!(one_kit_start(&on, &three, "we're out of eggs", &[], &names, &standing), OneKit::Settled(k, Some(_)) if k == vec![fits("grocery")]));
        // What the Kitchen window's own buttons send is the Kitchen kit's by the app's own reading
        // too: what to make tonight, "Something else" after it, meal prep and the choice after it.
        let said = |m: &str| vec![m.to_string()];
        for (m, earlier) in [(crate::dinner_ideas::ASK_MESSAGE, vec![]), ("Something else for tonight, please.", said("What can I make tonight from what I have?")),
            (crate::prep::ASK, vec![]), ("The chili.", said(crate::prep::ASK))] {
            assert!(matches!(one_kit_start(&on, &three, m, &earlier, &names, &standing), OneKit::Settled(k, Some(_)) if k == vec![fits("kitchen")]), "{m}");
        }
        // "Something else" with no dinner question before it is about something else, the question
        // in the person's own words is a message like any other, and with the Kitchen kit not among
        // those that fit the model is asked as for any message.
        assert!(matches!(one_kit_start(&on, &three, "Something else for tonight, please.", &[], &names, &standing), OneKit::Ask(_)));
        assert!(matches!(one_kit_start(&on, &three, "What can I make for dinner tonight?", &[], &names, &standing), OneKit::Ask(_)));
        assert!(matches!(one_kit_start(&on, &[fits("grocery"), fits("diet")], crate::dinner_ideas::ASK_MESSAGE, &[], &names, &standing), OneKit::Ask(_)));
        // A thing a kit holds that the message names is told to the model, and so is the message before.
        names.insert("todo".to_string(), vec!["fix the gate".to_string(), "call the dentist".to_string()]);
        let OneKit::Ask(q) = one_kit_start(&on, &[fits("todo"), fits("grocery")], "the gate is fixed", &["what is on my list?".to_string()], &names, &standing) else { panic!("asked") };
        assert!(q.contains("\"fix the gate\"") && !q.contains("dentist") && q.contains("The message before this one was: \"what is on my list?\""), "{q}");
        // A thing on the grocery list is told as what it is there: to be bought, or at home.
        names.insert("grocery".to_string(), vec!["Peanut butter".to_string(), "Old thing".to_string()]);
        let asked = |standing: &HashMap<String, &'static str>, message: &str| match one_kit_start(&on, &[fits("grocery"), fits("kitchen")], message, &[], &names, standing) { OneKit::Ask(q) => q, _ => panic!("asked") };
        standing.insert("peanut butter".to_string(), grocery_standing("needed", false, None).unwrap());
        assert!(asked(&standing, "I found some peanut butter").contains("On the shopping list now: \"Peanut butter\""));
        standing.insert("peanut butter".to_string(), grocery_standing("needed", true, None).unwrap());
        assert!(asked(&standing, "I found some peanut butter").contains("At home, running low: \"Peanut butter\""));
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        standing.insert("peanut butter".to_string(), grocery_standing("bought", false, Some(&today)).unwrap());
        assert!(asked(&standing, "I found some peanut butter").contains("At home now: \"Peanut butter\""));
        // Bought long ago, it is neither: nothing is said of it.
        assert_eq!(grocery_standing("bought", false, Some("2020-01-01")), None);
        assert!(!asked(&standing, "what about the old thing?").contains("Old thing"));
        // Where Grocery and Kitchen both fit, a question that asks for no change is not offered
        // the Grocery kit; an order is, and so is a question about the list itself.
        let both = [fits("grocery"), fits("kitchen")];
        for question in ["Do I have any peanut butter?", "Is there any garlic powder left?", "What am I out of?", "What do we have in the fridge?", "Can I make a peanut butter sandwich?"] {
            let OneKit::Ask(q) = one_kit_start(&on, &both, question, &[], &names, &standing) else { panic!("asked: {question}") };
            assert!(q.contains("- kitchen: ") && !q.contains("- grocery: ") && q.contains("- none: "), "{question}: {q}");
            // "grocery" is then no answer the app takes: by the words, among what was offered.
            let (kept, _) = one_kit_answered(&on, &both, question, &[], &names, &no_like, Some("{\"for\": \"grocery\"}"));
            assert!(kept.iter().all(|(id, _)| id == "kitchen"), "{question}: {kept:?}");
        }
        for other in ["add dish soap", "we need salmon for Friday", "I already have eggs", "is there milk on my grocery list?", "can you add milk?", "what is on the list for the party?"] {
            let OneKit::Ask(q) = one_kit_start(&on, &both, other, &[], &names, &standing) else { panic!("asked: {other}") };
            assert!(q.contains("- grocery: ") && q.contains("- kitchen: "), "{other}: {q}");
        }
        // With the Kitchen kit not among those that fit, the Grocery kit is offered as ever.
        let OneKit::Ask(q) = one_kit_start(&on, &[fits("grocery"), fits("diet")], "Do I have any peanut butter?", &[], &names, &standing) else { panic!("asked") };
        assert!(q.contains("- grocery: "), "{q}");
        // A long message is cut: the question stays one the model reads in seconds.
        let long = "and then there was more to say ".repeat(100);
        let OneKit::Ask(q) = one_kit_start(&on, &three, &long, &[long.clone()], &names, &standing) else { panic!("asked") };
        assert!(q.chars().count() < 1100, "{}", q.chars().count());
    }

    #[test]
    fn the_models_answer_to_which_kit_is_read() {
        let c: Vec<&Kit> = ["todo", "grocery"].iter().map(|id| get(id).unwrap()).collect();
        assert_eq!(which_kit_answer("{\"for\": \"todo\"}", &c), Some(Some("todo".to_string())));
        assert_eq!(which_kit_answer("{\"for\": \"to-do\"}", &c), Some(Some("todo".to_string())));
        assert_eq!(which_kit_answer("Grocery.", &c), Some(Some("grocery".to_string())));
        assert_eq!(which_kit_answer("{\"for\": \"grocery\"} and not none", &c), Some(Some("grocery".to_string())), "the first one named");
        assert_eq!(which_kit_answer("{\"for\": \"none\"}", &c), Some(None));
        assert_eq!(which_kit_answer("{\"for\": \"kitchen\"}", &c), None, "a kit that was not among the choices");
        assert_eq!(which_kit_answer("I am not sure.", &c), None);
        assert_eq!(which_kit_answer("", &c), None);
    }

    /// The same through the database: with a model on the device the block holds the one kit
    /// the model named, and the kits that fitted are still known for the app's own checks.
    #[tokio::test]
    async fn the_block_for_a_model_on_the_device_holds_the_one_kit_named() {
        let _by_sentence = by_sentence_in_this_test(true);   // a test of kits by plain sentences, set aside in the app
        let pool = pool().await;
        for id in ["grocery", "kitchen", "diet"] { set_enabled(&pool, id, true).await.unwrap(); }
        let dinner = "What should I eat for dinner?";
        let all = prompt_block_for(&pool, "u", dinner, &[], false).await.unwrap();
        assert!(all.contains("Kitchen kit is on.") && all.contains("Diet kit is on."), "a cloud model gets every kit that fits");
        let mut routed = route_for(&pool, "u", dinner, &[]).await.unwrap();
        let fitted = routed.ids();
        assert!(fitted.len() >= 2 && fitted.contains(&"kitchen".to_string()), "{fitted:?}");
        let question = routed.one_kit(dinner, &[]).expect("more than one kit fits: the model is asked");
        assert!(question.contains("- kitchen: "));
        routed.answered(dinner, &[], Some("{\"for\": \"kitchen\"}"), 3.2);
        assert_eq!(routed.ids(), vec!["kitchen".to_string()]);
        let one = block_of(&pool, "u", dinner, &[], false, &routed).await.unwrap();
        assert!(one.starts_with("Kitchen kit is on.") && !one.contains("Diet kit is on.") && !one.contains("Grocery kit is on."), "{one}");
        assert!(one.chars().count() * 2 < all.chars().count() + one.chars().count(), "shorter than all that fitted");
        // "none": nothing is sent.
        let mut routed = route_for(&pool, "u", dinner, &[]).await.unwrap();
        routed.one_kit(dinner, &[]).unwrap();
        routed.answered(dinner, &[], Some("{\"for\": \"none\"}"), 3.2);
        assert!(block_of(&pool, "u", dinner, &[], false, &routed).await.is_none());
        // One kit on: nothing to ask, the block as it always was.
        for id in ["grocery", "diet", "todo"] { set_enabled(&pool, id, false).await.unwrap(); }
        let mut routed = route_for(&pool, "u", dinner, &[]).await.unwrap();
        assert!(routed.one_kit(dinner, &[]).is_none());
        assert_eq!(block_of(&pool, "u", dinner, &[], false, &routed).await, prompt_block_for(&pool, "u", dinner, &[], false).await);
    }


    /// Meal prep (prep.rs): the model is told what to do with the ask and with the choice
    /// after it, in the Kitchen kit's block and nowhere else; what the kit says with every
    /// other message is unchanged. A model on the device gets the Kitchen kit alone for both,
    /// with no question asked.
    #[tokio::test]
    async fn meal_prep_is_told_with_the_ask_and_the_choice_and_with_nothing_else() {
        let _by_sentence = by_sentence_in_this_test(true);   // a test of kits by plain sentences, set aside in the app
        let pool = pool().await;
        for id in ["grocery", "kitchen", "diet"] { set_enabled(&pool, id, true).await.unwrap(); }
        let plain = prompt_block_for(&pool, "u", "what can I make tonight?", &[], true).await.unwrap();
        assert!(!plain.contains("large batch"), "nothing about meal prep with an ordinary message");
        let ask = prompt_block_for(&pool, "u", crate::prep::ASK, &[], true).await.unwrap();
        assert!(ask.contains("Kitchen kit is on.") && ask.ends_with(crate::prep::SUGGEST_NOTE), "{ask}");
        let earlier = vec![crate::prep::ASK.to_string()];
        let pick = prompt_block_for(&pool, "u", "The chili.", &earlier, true).await.unwrap();
        assert!(pick.contains("Kitchen kit is on.") && pick.ends_with(crate::prep::PICK_NOTE), "{pick}");
        // One message on, it is an ordinary message again.
        let later = vec![crate::prep::ASK.to_string(), "The chili.".to_string()];
        assert!(!prompt_block_for(&pool, "u", "how long does it keep?", &later, true).await.unwrap_or_default().contains("large batch"));
        // A model on the device: the Kitchen kit alone, settled by the app.
        for (m, earlier) in [(crate::prep::ASK, vec![]), ("The chili.", earlier.clone())] {
            let mut routed = route_for(&pool, "u", m, &earlier).await.unwrap();
            assert!(routed.one_kit(m, &earlier).is_none(), "{m}: no question for the model");
            assert_eq!(routed.ids(), vec!["kitchen".to_string()], "{m}");
            let one = block_of(&pool, "u", m, &earlier, false, &routed).await.unwrap();
            assert!(one.starts_with("Kitchen kit is on.") && !one.contains("Grocery kit is on.") && one.contains("large batch"), "{one}");
        }
    }

    /// The week of dinners is set aside for 1.0 (meals::WEEK_PLAN_IN_APP): the model is told
    /// of no plan and asked for none, and a plan line in a reply saves nothing. The tests
    /// around this one run with it on, so that the code that is kept stays working.
    #[tokio::test]
    async fn with_the_week_of_dinners_set_aside_no_plan_is_told_asked_for_or_saved() {
        let _by_sentence = by_sentence_in_this_test(true);   // a test of kits by plain sentences, set aside in the app
        assert!(!crate::meals::WEEK_PLAN_IN_APP, "the app ships with the week of dinners set aside");
        let pool = pool().await;
        set_enabled(&pool, "kitchen", true).await.unwrap();
        let tomorrow = chrono::Local::now().date_naive() + chrono::Duration::days(1);
        crate::meals::plan_set(&pool, "u", tomorrow, "tacos").await.unwrap();
        let ask = "Plan my dinners for the next seven days from what I have and the meals I have made.";
        let on = prompt_block_for(&pool, "u", ask, &[], true).await.unwrap();
        assert!(on.contains("Dinners planned: tomorrow tacos.") && on.contains(&crate::meals::plan_instructions()), "{on}");
        crate::meals::week_plan_off_in_this_test(true);
        let off = prompt_block_for(&pool, "u", ask, &[], true).await.unwrap();
        assert!(off.contains("Kitchen kit is on.") && !off.contains("Dinners planned") && !off.contains(&crate::meals::plan_instructions()), "{off}");
        // A plan line the model wrote all the same is not applied...
        let line = KitAction { kit: "kitchen".into(), verb: "plan".into(), fields: vec!["Friday".into(), "chili".into()] };
        let applied = apply_actions(&pool, "u", &[line.clone()], Some(ask)).await;
        assert_eq!(applied.suggested, 0);
        assert!(applied.log.iter().any(|l| l.contains("set aside")), "{:?}", applied.log);
        let week = crate::meals::week(&pool, "u").await;
        assert_eq!(week.iter().map(|p| p.dish.as_str()).collect::<Vec<_>>(), vec!["tacos"], "nothing was added to the week");
        // ...and chat.rs takes it out before anything is said of it.
        let mut acts = vec![line.clone(), KitAction { kit: "grocery".into(), verb: "add".into(), fields: vec!["eggs".into()] }];
        assert_eq!(crate::meals::drop_plan_lines_when_off(&mut acts), 1);
        assert_eq!(acts.len(), 1);
        crate::meals::week_plan_off_in_this_test(false);
        let mut acts = vec![line];
        assert_eq!(crate::meals::drop_plan_lines_when_off(&mut acts), 0, "with the week on, the line stays");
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
        // The label a cloud model and the phone's own model get (KI-256).
        assert_eq!(place_block("System text.\n\nUSER'S MESSAGE: Yes\n\nYOUR RESPONSE:", "KIT"), "System text.\n\nKIT\n\nUSER'S MESSAGE: Yes\n\nYOUR RESPONSE:");
    }

    #[test]
    fn a_reply_of_only_lines_gets_a_sentence() {
        let mut reply = "[kit:grocery add | bread | bakery]\n[kit:grocery add | chicken thighs | meat and fish]\n[kit:grocery bought | milk]".to_string();
        let acts = take_actions(&mut reply);
        assert_eq!(reply, "");
        assert_eq!(describe(&acts), "Added bread and chicken thighs to your grocery list. Checked off milk.");
    }

    #[test]
    fn a_reply_without_actions_is_untouched() {
        let mut reply = "Nothing on the list yet. [kit] is not an action, nor is [kit:].".to_string();
        let before = reply.clone();
        assert!(take_actions(&mut reply).is_empty());
        assert_eq!(reply, before);
    }

    #[tokio::test]
    async fn an_item_carries_how_many_to_get() {
        let c = |n: &str| { let (name, q) = split_count(n); (name, q.unwrap_or_else(|| "-".into())) };
        for (said, name, q) in [("2 powerade zero", "powerade zero", "2"), ("two Powerade zero", "Powerade zero", "2"), ("powerade zero x2", "powerade zero", "2"), ("Powerade zero x 3", "Powerade zero", "3"),
            ("2 pounds of chicken", "chicken", "2 pounds"), ("3 cans black beans", "black beans", "3 cans"), ("a dozen eggs", "eggs", "a dozen"), ("12 eggs", "eggs", "12"), ("six bagels", "bagels", "6")] {
            assert_eq!(c(said), (name.to_string(), q.to_string()), "{said}");
        }
        for same in ["milk", "7 up", "2% milk", "5-hour energy", "3 musketeers", "half and half", "one a day vitamins", "powerade zero", "2", "9 grain bread", "3 cheese blend", "0 sugar soda"] {
            assert_eq!(c(same), (same.to_string(), "-".to_string()), "{same}");
        }
        let pool = pool().await;
        let g = get("grocery").unwrap();
        let item = |name: &str, items: Vec<KitItem>| items.into_iter().find(|i| i.name.eq_ignore_ascii_case(name)).unwrap();
        // Typed into the window with a number, or written so by the model in its line.
        let id = add_item(&pool, "u", g, "2 powerade zero", None, None, None).await.unwrap();
        let p = item("powerade zero", list_items(&pool, "u", "grocery").await);
        assert_eq!((p.quantity.as_deref(), p.section.as_str()), (Some("2"), "drinks"));
        // Said again with another number: the same item, the new amount.
        assert_eq!(add_item(&pool, "u", g, "powerade zero x4", None, None, None).await.unwrap(), id);
        assert_eq!(item("powerade zero", list_items(&pool, "u", "grocery").await).quantity.as_deref(), Some("4"));
        // An amount the model gave in its own field is kept as given.
        add_item(&pool, "u", g, "chicken", None, Some("2 pounds"), None).await.unwrap();
        assert_eq!(item("chicken", list_items(&pool, "u", "grocery").await).quantity.as_deref(), Some("2 pounds"));
        // The window's plus and minus.
        set_quantity(&pool, id, Some("5")).await.unwrap();
        assert_eq!(item("powerade zero", list_items(&pool, "u", "grocery").await).quantity.as_deref(), Some("5"));
        set_quantity(&pool, id, None).await.unwrap();
        assert_eq!(item("powerade zero", list_items(&pool, "u", "grocery").await).quantity, None);
        // A to-do task is not counted: "2 loads of laundry" stays as said.
        let t = get("todo").unwrap();
        add_item(&pool, "u", t, "2 loads of laundry", None, None, None).await.unwrap();
        assert!(list_items(&pool, "u", "todo").await.iter().any(|i| i.name == "2 loads of laundry" && i.quantity.is_none()));
    }

    /// KI-257 (2026-12-24): an amount says how much to get this time. An item bought with
    /// "two pounds" came back on the list a week later still saying two pounds, and an amount
    /// in words has no plus or minus in the window, so it could only be taken off.
    #[tokio::test]
    async fn an_amount_ends_when_the_item_is_bought() {
        let pool = pool().await;
        let g = get("grocery").unwrap();
        let amount = |items: Vec<KitItem>| items.into_iter().find(|i| i.name.eq_ignore_ascii_case("rice")).unwrap().quantity;
        let id = add_item(&pool, "u", g, "rice", None, Some("two pounds"), None).await.unwrap();
        // Said again while it is on the list, with no amount: the amount stays.
        assert_eq!(add_item(&pool, "u", g, "rice", None, None, None).await.unwrap(), id);
        assert_eq!(amount(list_items(&pool, "u", "grocery").await).as_deref(), Some("two pounds"));
        // Ticked in the store and unticked, taken off and put back: each undoes a tap, the amount stays.
        for other in ["cart", "removed"] {
            set_state(&pool, id, other).await.unwrap();
            set_state(&pool, id, "needed").await.unwrap();
            assert_eq!(amount(list_items(&pool, "u", "grocery").await).as_deref(), Some("two pounds"), "after {other}");
        }
        // Bought: what was bought keeps its amount, and the plus beside it under "Bought
        // before" puts the item back without it.
        set_state(&pool, id, "bought").await.unwrap();
        assert_eq!(amount(list_items(&pool, "u", "grocery").await).as_deref(), Some("two pounds"));
        set_state(&pool, id, "needed").await.unwrap();
        assert_eq!(amount(list_items(&pool, "u", "grocery").await), None);
        // The same when it is typed or said again after it was bought, also for a plain count ...
        set_quantity(&pool, id, Some("3")).await.unwrap();
        set_state(&pool, id, "bought").await.unwrap();
        assert_eq!(add_item(&pool, "u", g, "rice", None, None, None).await.unwrap(), id);
        assert_eq!(amount(list_items(&pool, "u", "grocery").await), None);
        // ... unless an amount comes with it, in its own field or in the name.
        set_state(&pool, id, "bought").await.unwrap();
        add_item(&pool, "u", g, "1 lb rice", None, None, None).await.unwrap();
        assert_eq!(amount(list_items(&pool, "u", "grocery").await).as_deref(), Some("1 lb"));
        // Typed with another amount while it is on the list: the new amount, the same entry.
        assert_eq!(add_item(&pool, "u", g, "one pound of rice", None, None, None).await.unwrap(), id);
        assert_eq!(amount(list_items(&pool, "u", "grocery").await).as_deref(), Some("one pound"));
        // Taken off and typed again: it starts without an amount.
        set_state(&pool, id, "removed").await.unwrap();
        add_item(&pool, "u", g, "rice", None, None, None).await.unwrap();
        assert_eq!(amount(list_items(&pool, "u", "grocery").await), None);
        // One of a unit is read with "of" after it, and only then.
        let c = |n: &str| { let (name, q) = split_count(n); (name, q.unwrap_or_else(|| "-".into())) };
        for (said, name, q) in [("one pound of rice", "rice", "one pound"), ("a bag of ice", "ice", "a bag"), ("An ounce of saffron", "saffron", "an ounce"), ("One can of black beans", "black beans", "one can")] {
            assert_eq!(c(said), (name.to_string(), q.to_string()), "{said}");
        }
        for same in ["a can opener", "a pound cake", "one pound cake", "one bar", "a roll", "an apple", "one a day vitamins", "a bag of"] {
            assert_eq!(c(same), (same.to_string(), "-".to_string()), "{same}");
        }
        // A to-do task is not counted: what it carries in that place is left alone.
        let t = get("todo").unwrap();
        let task = add_item(&pool, "u", t, "call the lumber yard", None, Some("x"), None).await.unwrap();
        set_state(&pool, task, "bought").await.unwrap();
        set_state(&pool, task, "needed").await.unwrap();
        assert!(list_items(&pool, "u", "todo").await.iter().any(|i| i.id == task && i.quantity.as_deref() == Some("x")));
    }

    #[test]
    fn an_item_is_filed_by_the_kits_own_table() {
        let g = get("grocery").unwrap();
        // Every section of the table is one of the kit's, and no word is in two places.
        let mut seen: HashMap<String, String> = HashMap::new();
        for (section, words) in &g.filing {
            assert!(g.sections.contains(section), "{section}");
            for w in words { if let Some(other) = seen.insert(w.to_lowercase(), section.clone()) { panic!("\"{w}\" is under {other} and {section}"); } }
        }
        let f = |name: &str| filed_section(g, name).unwrap_or_else(|| "-".into());
        // Matt's list of 2026-12-07: what was under "other".
        for (name, section) in [("Nuts", "pantry"), ("Beef stock", "pantry"), ("Black pepper", "pantry"), ("Cheddar sliced", "dairy"), ("Keto mayo", "pantry"), ("Powerade zero", "drinks"), ("Cheese", "dairy"), ("Soap dish", "household")] {
            assert_eq!(f(name), section, "{name}");
        }
        // And what was filed rightly stays where it was.
        for (name, section) in [("Milk", "dairy"), ("Ground beef", "meat and fish"), ("Bread", "bakery"), ("Salt", "pantry"), ("Peanut butter", "pantry"), ("Powerade", "drinks"), ("Chicken", "meat and fish"), ("Lettuce", "produce"), ("Frozen vegetables", "frozen")] {
            assert_eq!(f(name), section, "{name}");
        }
        // The longest phrase, then the exact word, then the later word.
        for (name, section) in [("almond milk", "dairy"), ("coconut milk", "pantry"), ("ice cream", "frozen"), ("sour cream", "dairy"), ("mac and cheese", "pantry"), ("peppers", "produce"), ("pepper", "pantry"),
            ("bell peppers", "produce"), ("orange juice", "drinks"), ("oranges", "produce"), ("chicken noodle soup", "pantry"), ("hot dog buns", "bakery"), ("hot dogs", "meat and fish"), ("garlic powder", "pantry"),
            ("garlic", "produce"), ("canned tomatoes", "pantry"), ("tomatoes", "produce"), ("dish soap", "household"), ("hand soap", "personal care"), ("tuna", "pantry"), ("tuna steak", "meat and fish"),
            ("a dozen eggs", "dairy"), ("Strawberries", "produce"), ("paper towels", "household"), ("olive oil", "pantry"), ("coffee creamer", "dairy"), ("coffee", "drinks"), ("frozen pizza", "frozen"), ("lemon juice", "pantry")] {
            assert_eq!(f(name), section, "{name}");
        }
        // A name the table does not know is left to the caller.
        for name in ["birthday card", "phone charger", "sliced"] { assert_eq!(f(name), "-", "{name}"); }
        // A kit with no table files nothing.
        assert_eq!(filed_section(get("todo").unwrap(), "milk"), None);
    }

    #[tokio::test]
    async fn an_item_goes_to_its_section_however_it_was_added() {
        let pool = pool().await;
        let g = get("grocery").unwrap();
        let section = |name: &str, items: &[KitItem]| items.iter().find(|i| i.name.eq_ignore_ascii_case(name)).map(|i| i.section.clone()).unwrap_or_default();
        // Typed into the list window: no section given.
        add_item(&pool, "u", g, "keto mayo", None, None, None).await.unwrap();
        // The model wrote "other", or a wrong section, for a thing the table knows.
        add_item(&pool, "u", g, "black pepper", Some("other"), None, None).await.unwrap();
        add_item(&pool, "u", g, "beef stock", Some("meat and fish"), None, None).await.unwrap();
        // A thing the table does not know keeps the model's section.
        add_item(&pool, "u", g, "birthday candles for Ana", Some("household"), None, None).await.unwrap();
        add_item(&pool, "u", g, "phone charger", None, None, None).await.unwrap();
        let items = list_items(&pool, "u", "grocery").await;
        assert_eq!(section("keto mayo", &items), "pantry");
        assert_eq!(section("black pepper", &items), "pantry");
        assert_eq!(section("beef stock", &items), "pantry");
        assert_eq!(section("birthday candles for Ana", &items), "household");
        assert_eq!(section("phone charger", &items), "other");
        // A row stored under "other" before the table existed is shown in its place.
        let id = add_item(&pool, "u", g, "walnuts", None, None, None).await.unwrap();
        let mut tags = vec!["kit:grocery".to_string(), "needed".to_string(), "section:other".to_string()];
        write_tags(&pool, id, &tags).await.unwrap(); tags.clear();
        assert_eq!(section("walnuts", &list_items(&pool, "u", "grocery").await), "pantry");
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

    /// Saved recipes (recipes.rs, 2026-12-09): the Kitchen kit's lines name them, a message
    /// that says a recipe's name gets its text last, and the kit is brought into a message
    /// by a recipe's name as it is said, not by one word of it. A cloud model gets a long
    /// recipe whole and, when asked to save, the block form; the phone's own model gets
    /// neither. With no recipe saved the kit's lines are what they were.
    #[tokio::test]
    async fn saved_recipes_reach_the_model_by_name_and_the_named_one_by_its_text() {
        let _by_sentence = by_sentence_in_this_test(true);   // a test of kits by plain sentences, set aside in the app
        let pool = pool().await;
        set_enabled(&pool, "kitchen", true).await.unwrap();
        let before = prompt_block(&pool, "u", "what can I make tonight?", &[]).await.unwrap();
        assert!(!before.contains("saved recipe"), "{before}");
        assert_eq!(prompt_block_for(&pool, "u", "what can I make tonight?", &[], true).await.unwrap(), before, "no recipe saved: one prompt for every model");

        let long: String = (1..=60).map(|i| format!("Step {}: stir the pot and wait five minutes.", i)).collect::<Vec<_>>().join("\n");
        crate::recipes::add(&pool, "u", "Quick lemon salmon", "Roast 2 salmon fillets at 400 degrees for 12 minutes.").await.unwrap();
        crate::recipes::add(&pool, "u", "Long stew", &long).await.unwrap();
        crate::meals::add(&pool, "u", "Chili").await.unwrap();

        // The names the kit is routed by.
        let kitchen = get("kitchen").unwrap();
        let names = |m: &'static str, earlier: Vec<String>| { let pool = pool.clone(); async move { route_names(&pool, "u", kitchen, m, &earlier).await } };
        assert_eq!(names("what's a quick way to fix a leak?", vec![]).await, vec!["Chili"], "one word of a recipe's name is not the recipe");
        assert_eq!(names("how long for the lemon salmon?", vec![]).await, vec!["Chili", "Quick lemon salmon"]);
        assert_eq!(names("and how hot?", vec!["how long for the lemon salmon?".to_string()]).await, vec!["Chili", "Quick lemon salmon"]);
        assert_eq!(names("add lemon and salmon to my list", vec![]).await, vec!["Chili"]);

        // A cloud model: the names in every Kitchen prompt once there are some; no text unless one is named.
        let plain = prompt_block_for(&pool, "u", "what can I make tonight?", &[], true).await.unwrap();
        let line = "\nThe user's saved recipes: Long stew; Quick lemon salmon. When they ask what to make, suggest one of these first if the kitchen has what it needs.";
        assert!(plain.contains(line) && !plain.contains("is below.") && !plain.contains("[kit:kitchen recipe"), "{plain}");
        // The phone's own model: the names alone, and only when the message speaks of recipes.
        assert_eq!(prompt_block(&pool, "u", "what can I make tonight?", &[]).await.unwrap(), plain.replace(line, ""), "as it was before recipes");
        assert!(prompt_block(&pool, "u", "which of my recipes is a fish dish?", &[]).await.unwrap().ends_with("\nThe user's saved recipes: Long stew; Quick lemon salmon."));
        // Named: its text comes last of all.
        let named = prompt_block(&pool, "u", "how long for the lemon salmon?", &[]).await.unwrap();
        assert!(named.ends_with("The user's saved recipe \"Quick lemon salmon\" is below. When they ask about it, go by it and keep its amounts.\nRoast 2 salmon fillets at 400 degrees for 12 minutes."), "{named}");
        // A long one: cut for the phone's own model, whole for a cloud model.
        let phone = prompt_block_for(&pool, "u", "what comes after step 3 of the long stew?", &[], false).await.unwrap();
        let cloud = prompt_block_for(&pool, "u", "what comes after step 3 of the long stew?", &[], true).await.unwrap();
        assert!(phone.contains("Step 10:") && !phone.contains("Step 60:") && phone.ends_with("(The rest is in the Kitchen window, under Recipes. Say so rather than guess it.)"), "{phone}");
        assert!(cloud.ends_with("Step 60: stir the pot and wait five minutes."), "{cloud}");
        // No model is given a way to save a recipe (2026-12-20): that is the Save recipe button.
        for cloud in [false, true] {
            assert!(!prompt_block_for(&pool, "u", "save both recipes", &[], cloud).await.unwrap().contains("[kit:kitchen recipe"));
        }
    }

    // ── kits by plain sentences, set aside (2026-12-25) ─────────────────────────

    #[test]
    fn the_app_ships_with_kits_by_plain_sentences_set_aside() {
        assert!(!BY_SENTENCE_IN_APP, "the app ships with kits by plain sentences set aside");
        assert!(!by_sentence_on());
        {
            let _on = by_sentence_in_this_test(true);
            assert!(by_sentence_on());
            { let _off = by_sentence_in_this_test(false); assert!(!by_sentence_on()); }
            assert!(by_sentence_on());
        }
        assert!(!by_sentence_on(), "a test's choice ends with its hold on it");
    }

    #[test]
    fn a_plain_request_for_the_grocery_list_is_read_by_the_app() {
        let things = |m: &str| grocery_asked(m).unwrap_or_default();
        assert_eq!(things("Add ketchup to the grocery list."), vec!["ketchup"]);
        assert_eq!(things("add milk and eggs to my grocery list"), vec!["milk", "eggs"]);
        assert_eq!(things("Put milk, eggs and bread on the shopping list"), vec!["milk", "eggs", "bread"]);
        assert_eq!(things("put milk, eggs, and bread on our shopping list!"), vec!["milk", "eggs", "bread"]);
        assert_eq!(things("Hey Zynk, add coffee filters to the grocery list"), vec!["coffee filters"]);
        assert_eq!(things("Please add 2 Powerade and a dozen eggs to our grocery list, please"), vec!["2 Powerade", "a dozen eggs"]);
        assert_eq!(things("can you put some oat milk on my groceries list?"), vec!["oat milk"]);
        assert_eq!(things("Could you add the dish soap to the list of groceries for me?"), vec!["dish soap"]);
        assert_eq!(things("add bananas to grocery list"), vec!["bananas"]);
        assert_eq!(things("Add an onion and a bag of ice to my groceries"), vec!["onion", "a bag of ice"]);
        assert_eq!(things("Add one pound of rice to the grocery list"), vec!["one pound of rice"]);
        // One food with "and" in its name is one thing to buy.
        assert_eq!(things("add macaroni and cheese to the grocery list"), vec!["macaroni and cheese"]);
        assert_eq!(things("add half and half and bananas to the grocery list"), vec!["half and half", "bananas"]);
        // Not this request: a statement, a question, another list, no list, or nothing the
        // app could write down. A model answers these, and is told it cannot change the list.
        for no in ["We're out of coffee.", "add ketchup", "what's on my grocery list?", "add that to the grocery list", "Put it on my shopping list.",
            "add everything we talked about to the grocery list", "Add the ingredients to the grocery list", "add the ingredients for the chili to the grocery list",
            "add those things to my grocery list", "add some to the grocery list", "add call the dentist to my to-do list", "should I add ketchup to the grocery list?",
            "I need to add ketchup to the grocery list", "add to the grocery list", "remind me to add ketchup to the grocery list", "add 2 to the grocery list", "add ketchup to the list"] {
            assert_eq!(grocery_asked(no), None, "{no}");
        }
    }

    #[tokio::test]
    async fn the_things_of_a_plain_grocery_request_go_on_the_list_as_typed_in_its_window() {
        let pool = pool().await;
        let g = get("grocery").unwrap();
        set_enabled(&pool, "grocery", true).await.unwrap();
        for thing in grocery_asked("Add 2 Powerade, a dozen eggs, one pound of rice and ketchup to the grocery list.").unwrap() {
            add_grocery(&pool, "u", g, &thing, None, None, None, None, true).await.unwrap();
        }
        let mut on_list: Vec<(String, Option<String>)> = list_items(&pool, "u", "grocery").await.into_iter().filter(|i| i.state == "needed").map(|i| (i.name, i.quantity)).collect();
        on_list.sort();
        assert_eq!(on_list, vec![("Eggs".to_string(), Some("a dozen".to_string())), ("Ketchup".to_string(), None), ("Powerade".to_string(), Some("2".to_string())), ("Rice".to_string(), Some("one pound".to_string()))]);
        assert_eq!(added_to(&things_in_words(&["milk".to_string(), "eggs".to_string(), "bread".to_string()]), "grocery list"), "Added milk, eggs and bread to your grocery list.");
        assert_eq!(added_to(&things_in_words(&["ketchup".to_string()]), "grocery list"), "Added ketchup to your grocery list.");
    }

    #[test]
    fn a_model_is_told_what_the_kits_keep_in_the_words_that_were_measured() {
        let kit = |id: &str| get(id).unwrap();
        // All four on: the wording that was measured, to the letter (labs/reply_bench/swaps_guard.json).
        let swaps: serde_json::Value = serde_json::from_str(include_str!("../../../labs/reply_bench/swaps_guard.json")).unwrap();
        let (before, after) = (swaps["guard"][0].as_str().unwrap(), swaps["guard"][1].as_str().unwrap());
        let measured = after.strip_prefix(before).expect("the swap adds to the text it replaces").trim();
        assert!(measured.starts_with("The user's grocery list, to-do list, kitchen and food log are kept by the app."), "{measured}");
        // In whatever order the kits come; a kit that keeps nothing (Scanner) changes nothing.
        assert_eq!(guard(&[kit("todo"), kit("grocery"), kit("kitchen"), kit("diet"), kit("scanner")]).unwrap(), measured);
        assert_eq!(guard(&[kit("diet"), kit("kitchen"), kit("grocery"), kit("todo")]).unwrap(), measured);
        // Fewer kits on: the same sentences, naming what is on and nothing else.
        let todo = guard(&[kit("todo")]).unwrap();
        assert_eq!(todo, "The user's to-do list is kept by the app. You cannot see or change it in this conversation, so never say that you added, removed, checked off or logged something, whatever earlier replies in the conversation look like. When a message asks for such a change, or tells you something that belongs on it, say in one short sentence that you cannot do that from here and how it is done: \"remind me to ...\" works as a typed or spoken request, and everything else is done in that list's own window under Kits & snap-ins.");
        let two = guard(&[kit("diet"), kit("grocery")]).unwrap();
        assert!(two.starts_with("The user's grocery list and food log are kept by the app. You cannot see or change them in this conversation,"), "{two}");
        assert!(two.contains("belongs on one of them,") && two.contains("how it is done: \"add ... to the grocery list\" works as a typed or spoken request, and") && !two.contains("remind me") && !two.contains("kitchen"), "{two}");
        let diet = guard(&[kit("diet")]).unwrap();
        assert!(diet.starts_with("The user's food log is kept by the app.") && diet.ends_with("and how it is done: in its own window under Kits & snap-ins."), "{diet}");
        // Nothing on that keeps anything: nothing is said.
        assert_eq!(guard(&[kit("scanner")]), None);
        assert_eq!(guard(&[]), None);
        // Each kit that takes a request in the conversation or keeps a list says so in its file.
        for id in ["todo", "grocery", "kitchen", "diet"] { assert!(!kit(id).commands.as_ref().unwrap().keeps.is_empty(), "{id}"); }
        assert!(kit("scanner").commands.is_none());
    }

    #[tokio::test]
    async fn with_plain_sentences_set_aside_a_kit_goes_only_with_a_sentence_of_its_own_window() {
        let pool = pool().await;
        for id in ["grocery", "kitchen", "diet"] { set_enabled(&pool, id, true).await.unwrap(); }
        // Things on the lists, which the way by plain sentences would have found in a message.
        add_item(&pool, "u", get("grocery").unwrap(), "coffee", None, None, None).await.unwrap();
        add_task(&pool, "u", get("todo").unwrap(), "call the dentist", &[], None).await.unwrap();
        for m in ["We're out of coffee.", "I called the dentist.", "add ketchup to the grocery list", "what is in my freezer?", "I had two eggs for breakfast",
            "what can I make tonight?", "help me meal prep this weekend", "save that as a recipe", "How long should the glue cure before I sand?"] {
            let routed = route_for(&pool, "u", m, &["Add coffee to the grocery list.".to_string()]).await.unwrap();
            assert!(routed.sent.is_empty(), "{m}: {:?}", routed.sent);
            assert_eq!(prompt_block_for(&pool, "u", m, &[], true).await, None, "{m}");
            assert_eq!(prompt_block_for(&pool, "u", m, &[], false).await, None, "{m}");
        }
        // The sentences the Kitchen window's buttons send: the Kitchen kit, and the Grocery kit with it.
        let (dinner, other, prep) = (crate::dinner_ideas::ASK_MESSAGE.to_string(), crate::dinner_ideas::ELSE_MESSAGE.to_string(), crate::prep::ASK.to_string());
        for (m, earlier) in [(dinner.as_str(), vec![]), (other.as_str(), vec![dinner.clone()]), (prep.as_str(), vec![]), ("The chili.", vec![prep.clone()])] {
            let routed = route_for(&pool, "u", m, &earlier).await.unwrap();
            assert_eq!(routed.sent, vec![("grocery".to_string(), "with kitchen".to_string()), ("kitchen".to_string(), OWN_WINDOW.to_string())], "{m}");
        }
        let block = prompt_block_for(&pool, "u", &prep, &[], true).await.unwrap();
        assert!(block.contains("Kitchen kit is on.") && block.contains("Grocery kit is on.") && block.ends_with(crate::prep::SUGGEST_NOTE) && !block.contains("To-do kit is on.") && !block.contains("Diet"), "{block}");
        // "Something else" with no question before it is an ordinary message.
        assert!(route_for(&pool, "u", &other, &[]).await.unwrap().sent.is_empty());
        // With the Kitchen kit off, its sentences are ordinary messages too.
        set_enabled(&pool, "kitchen", false).await.unwrap();
        assert!(route_for(&pool, "u", &prep, &[]).await.unwrap().sent.is_empty());
        // Switched on, the way by plain sentences picks as it did.
        let _on = by_sentence_in_this_test(true);
        assert!(route_for(&pool, "u", "We're out of coffee.", &[]).await.unwrap().ids().contains(&"grocery".to_string()));
    }
}
