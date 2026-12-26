//! The Kitchen kit's dates on perishables, and "Still there?" (Matt, 2026-12-18: "We're going
//! to add a date for perishables. That's a good idea. And then we can ask still there. It will
//! also be a reminder to help people throw old stuff out of their fridge". And: "We should be
//! able to turn it off though." His go-ahead: 2026-12-23).
//!
//! Until then the fridge's and the freezer's lists were names, the freezer's with counts, and
//! no day: a thing ticked when the kit went on stayed in the kitchen until the person said it
//! was gone, and a dinner could be proposed from it months later. Only a purchase on the
//! Grocery list and a dish's leftovers carried a day.
//!
//! So:
//!   1. Every thing on the fridge's and the freezer's list carries the day it came in. The
//!      days are kept beside the lists, not in them (SETTING, a kit setting that travels to
//!      the person's other devices as the lists do), so a build from before this one reads the
//!      lists as it always did and takes no notice of the days. Whatever writes the lists
//!      (the window, a scan, "Froze it", a paired device) need not know of the days either:
//!      `stamp` runs after each write on this device and when the Kitchen window opens, gives
//!      a thing it has not seen today's date and drops the day of a thing that is gone. A
//!      thing that was on a list before this build gets the day the build first saw it.
//!   2. A thing bought again through the Grocery list came in on the day it was bought.
//!   3. A thing that has been there FRIDGE_DAYS (the fridge) or FREEZER_DAYS (the freezer) is
//!      asked about once, at the top of the Kitchen window: "Still there?", Yes or Gone
//!      (`old`). Yes is kept with the thing, and it is not asked about again until it comes in
//!      anew. Gone takes it off its list; the window does that as it does for any change.
//!   4. Until it is answered, the two requests that propose dishes from the kitchen's contents
//!      are not told of it (`for_suggesting`): the "What can I make tonight?" button
//!      (dinner_ideas.rs) and the Meal prep button's first message (prep.rs). An ordinary
//!      message for the Kitchen kit is told the lists as they stand.
//!   5. One switch turns the asking off. It is part of the same setting, so it is the same on
//!      every paired device. The days are kept either way.
//! The cupboard and the spice rack carry no days.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::collections::BTreeMap;

use crate::kits::KitItem;

/// The kit setting that holds the days and the switch (kits::is_kit_setting knows its ending).
pub const SETTING: &str = "kit_kitchen_since";
/// After so many days in the fridge a thing is asked about.
pub const FRIDGE_DAYS: i64 = 7;
/// After so many days in the freezer a thing is asked about: three months.
pub const FREEZER_DAYS: i64 = 90;
/// The lists whose things carry a day.
const SHELVES: [&str; 2] = ["fridge", crate::freezer::LIST];

type Answers = serde_json::Map<String, serde_json::Value>;

fn is_false(b: &bool) -> bool { !*b }

/// One thing's stay on its shelf.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Stay {
    /// The day it came in, YYYY-MM-DD.
    #[serde(rename = "in")]
    pub came: String,
    /// The day "Still there?" was answered Yes, when it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<String>,
}

/// The setting as it is stored: the switch, and each shelf's things by name in lower case.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Since {
    #[serde(default, skip_serializing_if = "is_false")]
    pub off: bool,
    #[serde(default)]
    pub fridge: BTreeMap<String, Stay>,
    #[serde(default)]
    pub freezer: BTreeMap<String, Stay>,
}

impl Since {
    fn shelf(&self, list: &str) -> &BTreeMap<String, Stay> { if list == crate::freezer::LIST { &self.freezer } else { &self.fridge } }
    fn shelf_mut(&mut self, list: &str) -> &mut BTreeMap<String, Stay> { if list == crate::freezer::LIST { &mut self.freezer } else { &mut self.fridge } }
}

/// A thing to ask about, as the Kitchen window shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Old {
    /// "fridge" or "freezer".
    pub list: String,
    /// Its name as it stands on the shelf; the freezer's without its count.
    pub name: String,
    /// As the shelf shows it: "chili ×3".
    pub entry: String,
    /// The day it came in, YYYY-MM-DD.
    pub since: String,
    /// How many days ago that was.
    pub days: i64,
}

/// Today on the person's clock.
pub fn today() -> NaiveDate { chrono::Local::now().date_naive() }

fn day(s: &str) -> Option<NaiveDate> { NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok() }
fn words(d: NaiveDate) -> String { d.format("%Y-%m-%d").to_string() }
fn key(name: &str) -> String { name.trim().to_lowercase() }

/// How long a thing may be on a list before it is asked about.
pub fn limit(list: &str) -> i64 { if list == crate::freezer::LIST { FREEZER_DAYS } else { FRIDGE_DAYS } }

/// A shelf's things: each by its name and as the shelf shows it. The freezer's entries carry a
/// count ("chili ×3"), which is no part of the name.
fn things_on(answers: &Answers, list: &str) -> Vec<(String, String)> {
    answers.get(list).and_then(|v| v.as_str()).unwrap_or("").split(',').map(str::trim).filter(|e| !e.is_empty())
        .map(|e| (if list == crate::freezer::LIST { crate::freezer::parse_entry(e).0 } else { e.to_string() }, e.to_string()))
        .collect()
}

/// The name the Grocery list has for a shelf's thing: lower case, and "hamburger (1 lb)" is hamburger.
fn grocery_name(name: &str) -> String {
    let n = name.trim();
    match n.rfind('(') { Some(at) if n.ends_with(')') => n[..at].trim().to_lowercase(), _ => n.to_lowercase() }
}

/// Brings the days in step with the lists: a thing on a list with no day gets `today`, and the
/// day of a thing no longer on its list goes. True when anything changed.
pub fn reconcile(since: &mut Since, answers: &Answers, today: NaiveDate) -> bool {
    let mut changed = false;
    for list in SHELVES {
        let on: Vec<String> = things_on(answers, list).into_iter().map(|(name, _)| key(&name)).collect();
        let shelf = since.shelf_mut(list);
        let before = shelf.len();
        shelf.retain(|k, _| on.contains(k));
        changed |= shelf.len() != before;
        for k in on {
            if !shelf.contains_key(&k) { shelf.insert(k, Stay { came: words(today), kept: None }); changed = true; }
        }
    }
    changed
}

/// The setting as stored; nothing stored, or something unreadable, is the empty setting.
pub async fn load(pool: &SqlitePool) -> Since {
    let raw: Option<String> = sqlx::query_scalar("SELECT value FROM app_settings WHERE key = ?").bind(SETTING)
        .fetch_optional(pool).await.ok().flatten();
    raw.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

async fn store(pool: &SqlitePool, since: &Since) -> Result<(), String> {
    let value = serde_json::to_string(since).map_err(|e| format!("Could not save the kitchen's days: {}", e))?;
    crate::kits::put_shared_setting(pool, SETTING, &value).await
}

/// After the kitchen's lists were written, and when the Kitchen window opens: the days in step
/// with the lists (`reconcile`), saved when that changed anything. Returns the setting as it
/// is now. A failure to save is logged and not passed on: the list that was just written stands.
pub async fn stamp(pool: &SqlitePool) -> Since { stamp_on(pool, today()).await }

pub async fn stamp_on(pool: &SqlitePool, today: NaiveDate) -> Since {
    let mut since = load(pool).await;
    let answers = crate::kits::answers(pool, "kitchen").await;
    if reconcile(&mut since, &answers, today) {
        if let Err(e) = store(pool, &since).await { eprintln!("[Kits] kitchen: the days were not saved: {}", e); }
    }
    since
}

/// The things to ask "Still there?" about, in the lists' own order, the fridge first. None
/// while the asking is switched off. Not asked about: a thing that is on the Grocery list as
/// out (it is not in the kitchen), and a thing answered Yes since it came in.
pub fn old(since: &Since, answers: &Answers, grocery: &[KitItem], today: NaiveDate) -> Vec<Old> {
    if since.off { return Vec::new(); }
    let mut out = Vec::new();
    for list in SHELVES {
        for (name, entry) in things_on(answers, list) {
            let Some(stay) = since.shelf(list).get(&key(&name)) else { continue };
            let Some(mut came) = day(&stay.came) else { continue };
            let wanted = grocery_name(&name);
            if let Some(row) = grocery.iter().find(|i| i.state != "removed" && i.name.trim().to_lowercase() == wanted) {
                if row.state == "needed" && !row.low { continue; }
                // Bought again through the Grocery list: it came in that day.
                if row.state == "bought" {
                    if let Some(bought) = row.last_bought.as_deref().and_then(day) { if bought > came { came = bought; } }
                }
            }
            if stay.kept.as_deref().and_then(day).map_or(false, |k| k >= came) { continue; }
            let days = (today - came).num_days();
            if days >= limit(list) { out.push(Old { list: list.to_string(), name, entry, since: words(came), days }); }
        }
    }
    out
}

/// "Yes" to "Still there?": each thing, given as (list, name), keeps today as the day it was
/// answered for, and is not asked about again during this stay.
pub async fn keep(pool: &SqlitePool, things: &[(String, String)]) -> Result<(), String> { keep_on(pool, things, today()).await }

pub async fn keep_on(pool: &SqlitePool, things: &[(String, String)], today: NaiveDate) -> Result<(), String> {
    let mut since = stamp_on(pool, today).await;
    let mut changed = false;
    for (list, name) in things {
        if !SHELVES.contains(&list.as_str()) { continue; }
        if let Some(stay) = since.shelf_mut(list).get_mut(&key(name)) {
            if stay.kept.as_deref() != Some(words(today).as_str()) { stay.kept = Some(words(today)); changed = true; }
        }
    }
    if changed { store(pool, &since).await } else { Ok(()) }
}

/// The switch: `off` true stops the asking, on every paired device. The days are kept.
pub async fn set_off(pool: &SqlitePool, off: bool) -> Result<(), String> {
    let mut since = load(pool).await;
    if since.off == off { return Ok(()); }
    since.off = off;
    store(pool, &since).await
}

/// The kitchen's lists and the Grocery list's rows without the things in `old`: what a request
/// that proposes dishes is given while those things wait for an answer. The Grocery list's row
/// of the same name goes too, or the thing would come back as "bought in the last two weeks".
pub fn without(answers: &Answers, grocery: &[KitItem], old: &[Old]) -> (Answers, Vec<KitItem>) {
    if old.is_empty() { return (answers.clone(), grocery.to_vec()); }
    let mut left = answers.clone();
    for list in SHELVES {
        let waiting: Vec<String> = old.iter().filter(|o| o.list == list).map(|o| key(&o.name)).collect();
        if waiting.is_empty() { continue; }
        let stay: Vec<String> = things_on(answers, list).into_iter().filter(|(name, _)| !waiting.contains(&key(name))).map(|(_, entry)| entry).collect();
        left.insert(list.to_string(), serde_json::Value::String(stay.join(", ")));
    }
    let names: Vec<String> = old.iter().map(|o| grocery_name(&o.name)).collect();
    (left, grocery.iter().filter(|i| !names.contains(&i.name.trim().to_lowercase())).cloned().collect())
}

/// For a request that proposes dishes from what the kitchen holds: the lists and the Grocery
/// list's rows without the things that wait for "Still there?", and how many those are.
/// Reading for a prompt writes nothing: the days are taken as they are stored.
pub async fn for_suggesting(pool: &SqlitePool, answers: &Answers, grocery: &[KitItem]) -> (Answers, Vec<KitItem>, usize) {
    let waiting = old(&load(pool).await, answers, grocery, today());
    let (a, g) = without(answers, grocery, &waiting);
    (a, g, waiting.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate { NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap() }

    fn answers(fridge: &str, freezer: &str) -> Answers {
        let mut a = serde_json::Map::new();
        a.insert("cupboard".into(), serde_json::Value::String("rice, pasta".into()));
        a.insert("fridge".into(), serde_json::Value::String(fridge.into()));
        a.insert("freezer".into(), serde_json::Value::String(freezer.into()));
        a.insert("spices".into(), serde_json::Value::String("salt".into()));
        a
    }

    fn row(name: &str, state: &str, last_bought: Option<&str>, low: bool) -> KitItem {
        KitItem { id: 1, name: name.into(), section: "other".into(), quantity: None, price: None, state: state.into(),
            last_bought: last_bought.map(str::to_string), bought_count: u32::from(last_bought.is_some()), cart_since: None, low,
            due: None, repeat: None, repeat_rule: None, note: None, say: None, created_at: String::new(), updated_at: None }
    }

    fn names(old: &[Old]) -> Vec<String> { old.iter().map(|o| format!("{}:{}", o.list, o.name)).collect() }

    #[test]
    fn a_thing_gets_the_day_it_is_first_seen_and_loses_it_when_it_goes() {
        let mut s = Since::default();
        assert!(reconcile(&mut s, &answers("milk, Eggs", "chili ×3"), d("2026-12-01")));
        assert_eq!(s.fridge.keys().cloned().collect::<Vec<_>>(), vec!["eggs", "milk"]);
        assert_eq!(s.fridge["milk"].came, "2026-12-01");
        assert_eq!(s.freezer["chili"].came, "2026-12-01", "the freezer's count is no part of the name");
        // Nothing new, nothing gone: nothing to save.
        assert!(!reconcile(&mut s, &answers("milk, Eggs", "chili ×2"), d("2026-12-05")));
        assert_eq!(s.freezer["chili"].came, "2026-12-01", "a changed count is the same stay");
        // Chicken comes in four days later; the eggs are gone.
        assert!(reconcile(&mut s, &answers("milk, chicken", "chili ×2"), d("2026-12-05")));
        assert_eq!(s.fridge["chicken"].came, "2026-12-05");
        assert!(!s.fridge.contains_key("eggs"));
        // Eggs come back: a new stay with a new day.
        assert!(reconcile(&mut s, &answers("milk, chicken, eggs", ""), d("2026-12-20")));
        assert_eq!(s.fridge["eggs"].came, "2026-12-20");
        assert!(s.freezer.is_empty());
        // The cupboard and the spice rack carry no days.
        let stored = serde_json::to_string(&s).unwrap();
        assert!(!stored.contains("rice") && !stored.contains("salt"), "{stored}");
    }

    #[test]
    fn asked_after_a_week_in_the_fridge_and_three_months_in_the_freezer() {
        let a = answers("milk, chicken", "chili ×3, peas");
        let mut s = Since::default();
        reconcile(&mut s, &a, d("2026-09-01"));
        assert!(old(&s, &a, &[], d("2026-09-07")).is_empty(), "six days: not yet");
        assert_eq!(names(&old(&s, &a, &[], d("2026-09-08"))), vec!["fridge:milk", "fridge:chicken"]);
        assert_eq!(names(&old(&s, &a, &[], d("2026-11-29"))), vec!["fridge:milk", "fridge:chicken"], "89 days: the freezer not yet");
        let all = old(&s, &a, &[], d("2026-11-30"));
        assert_eq!(names(&all), vec!["fridge:milk", "fridge:chicken", "freezer:chili", "freezer:peas"]);
        assert_eq!(all[2].entry, "chili ×3");
        assert_eq!((all[2].since.as_str(), all[2].days), ("2026-09-01", 90));
    }

    #[test]
    fn yes_is_kept_until_the_thing_comes_in_anew() {
        let a = answers("milk, chicken", "");
        let mut s = Since::default();
        reconcile(&mut s, &a, d("2026-12-01"));
        s.fridge.get_mut("milk").unwrap().kept = Some("2026-12-09".into());
        assert_eq!(names(&old(&s, &a, &[], d("2026-12-09"))), vec!["fridge:chicken"]);
        assert_eq!(names(&old(&s, &a, &[], d("2027-03-01"))), vec!["fridge:chicken"], "nothing is asked twice");
        // Bought again through the Grocery list after the answer: a new stay, asked about a week later.
        let bought = [row("Milk", "bought", Some("2026-12-20"), false)];
        assert_eq!(names(&old(&s, &a, &bought, d("2026-12-26"))), vec!["fridge:chicken"]);
        assert_eq!(names(&old(&s, &a, &bought, d("2026-12-27"))), vec!["fridge:milk", "fridge:chicken"]);
        assert_eq!(old(&s, &a, &bought, d("2026-12-27"))[0].since, "2026-12-20");
    }

    #[test]
    fn a_purchase_on_the_grocery_list_is_the_day_it_came_in() {
        let a = answers("milk, hamburger (1 lb)", "");
        let mut s = Since::default();
        reconcile(&mut s, &a, d("2026-12-01"));
        // Milk bought every week is never old; the Grocery list calls the hamburger "hamburger".
        let g = [row("milk", "bought", Some("2026-12-18"), false), row("Hamburger", "bought", Some("2026-12-10"), false)];
        assert_eq!(names(&old(&s, &a, &g, d("2026-12-20"))), vec!["fridge:hamburger (1 lb)"]);
        // A purchase older than the day on the shelf does not move the day back.
        let g = [row("milk", "bought", Some("2026-11-01"), false)];
        assert_eq!(old(&s, &a, &g, d("2026-12-20"))[0].since, "2026-12-01");
    }

    #[test]
    fn a_thing_that_is_out_is_not_asked_about_and_one_running_low_is() {
        let a = answers("milk, butter", "");
        let mut s = Since::default();
        reconcile(&mut s, &a, d("2026-12-01"));
        let g = [row("milk", "needed", None, false), row("butter", "needed", None, true)];
        assert_eq!(names(&old(&s, &a, &g, d("2026-12-20"))), vec!["fridge:butter"]);
        // A row taken off the Grocery list says nothing about the kitchen.
        let g = [row("milk", "removed", None, false)];
        assert_eq!(names(&old(&s, &a, &g, d("2026-12-20"))), vec!["fridge:milk", "fridge:butter"]);
    }

    #[test]
    fn the_switch_stops_the_asking_and_keeps_the_days() {
        let a = answers("milk", "");
        let mut s = Since::default();
        reconcile(&mut s, &a, d("2026-12-01"));
        s.off = true;
        assert!(old(&s, &a, &[], d("2026-12-20")).is_empty());
        let stored = serde_json::to_string(&s).unwrap();
        assert!(stored.contains("\"off\":true") && stored.contains("2026-12-01"), "{stored}");
        s.off = false;
        assert_eq!(names(&old(&s, &a, &[], d("2026-12-20"))), vec!["fridge:milk"]);
        // Switched on is not written, and what an older setting lacks reads as on and empty.
        assert!(!serde_json::to_string(&s).unwrap().contains("off"));
        assert_eq!(serde_json::from_str::<Since>("{}").unwrap(), Since::default());
    }

    #[test]
    fn a_request_that_proposes_dishes_is_not_told_of_a_thing_that_waits() {
        let a = answers("milk, chicken, eggs", "chili ×3, peas");
        let g = vec![row("Chicken", "bought", Some("2026-12-02"), false), row("bread", "bought", Some("2026-12-19"), false)];
        let waiting = vec![
            Old { list: "fridge".into(), name: "chicken".into(), entry: "chicken".into(), since: "2026-12-02".into(), days: 18 },
            Old { list: "freezer".into(), name: "chili".into(), entry: "chili ×3".into(), since: "2026-09-01".into(), days: 110 },
        ];
        let (left, rows) = without(&a, &g, &waiting);
        assert_eq!(left["fridge"], "milk, eggs");
        assert_eq!(left["freezer"], "peas");
        assert_eq!(left["cupboard"], "rice, pasta");
        assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), vec!["bread"], "or the chicken would come back as bought lately");
        // The kitchen as the dinner request lists it says nothing of either.
        let told = crate::dinner_ideas::kitchen_now(&left, &rows, &[]);
        assert!(!told.to_lowercase().contains("chicken") && !told.contains("chili"), "{told}");
        assert!(told.contains("milk, eggs") && told.contains("peas") && told.contains("bread"), "{told}");
        // Nothing waits: the lists and the rows as they are.
        let (same, all) = without(&a, &g, &[]);
        assert_eq!(same, a);
        assert_eq!(all.len(), 2);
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
    async fn every_write_of_the_lists_dates_what_is_new() {
        let pool = pool().await;
        // The kit goes on with its lists: each thing in the fridge and the freezer gets today.
        crate::kits::set_answers(&pool, "kitchen", &answers("milk, eggs", "peas")).await.unwrap();
        let s = load(&pool).await;
        assert_eq!(s.fridge["milk"].came, words(today()));
        assert_eq!(s.freezer["peas"].came, words(today()));
        // "Froze it" and a scan write the lists by their own ways: the new thing is dated too.
        crate::freezer::add(&pool, &[("chili".to_string(), 3)]).await.unwrap();
        crate::kits::kitchen_add(&pool, "fridge", &["salmon".to_string()]).await.unwrap();
        let s = load(&pool).await;
        assert!(s.freezer.contains_key("chili") && s.fridge.contains_key("salmon"));
        // The setting travels to the paired devices as the lists do.
        let shared: Option<String> = sqlx::query_scalar("SELECT value FROM sync_secrets WHERE name = ?").bind(SETTING).fetch_optional(&pool).await.unwrap();
        assert_eq!(shared.as_deref(), Some(serde_json::to_string(&s).unwrap().as_str()));
        assert!(crate::kits::is_kit_setting(SETTING));
        // "Forget everything from this kit" empties the lists, and the days go with them.
        crate::kits::forget(&pool, "u", "kitchen").await.unwrap();
        let s = load(&pool).await;
        assert!(s.fridge.is_empty() && s.freezer.is_empty());
    }

    #[tokio::test]
    async fn yes_and_the_switch_are_saved_and_a_thing_is_asked_about_once() {
        let pool = pool().await;
        let a = answers("milk, chicken", "peas");
        crate::kits::set_answers(&pool, "kitchen", &a).await.unwrap();
        // As if the things had come in on 1 December.
        let mut s = load(&pool).await;
        for stay in s.fridge.values_mut().chain(s.freezer.values_mut()) { stay.came = "2026-12-01".into(); }
        store(&pool, &s).await.unwrap();
        let on = d("2026-12-20");
        assert_eq!(names(&old(&load(&pool).await, &a, &[], on)), vec!["fridge:milk", "fridge:chicken"]);
        // Yes for the milk, by the name as the list has it or in other capitals; a list that carries no days is passed over.
        keep_on(&pool, &[("fridge".into(), "Milk".into()), ("cupboard".into(), "rice".into())], on).await.unwrap();
        assert_eq!(names(&old(&load(&pool).await, &a, &[], on)), vec!["fridge:chicken"]);
        assert_eq!(load(&pool).await.fridge["milk"].kept.as_deref(), Some("2026-12-20"));
        // The switch: off asks nothing, on asks again about what was not answered.
        set_off(&pool, true).await.unwrap();
        assert!(old(&load(&pool).await, &a, &[], on).is_empty());
        set_off(&pool, false).await.unwrap();
        assert_eq!(names(&old(&load(&pool).await, &a, &[], on)), vec!["fridge:chicken"]);
        // Gone: the window takes the thing off its list, and its day goes with the next write.
        crate::kits::set_answers(&pool, "kitchen", &answers("milk", "peas")).await.unwrap();
        assert!(!load(&pool).await.fridge.contains_key("chicken"));
        assert!(old(&load(&pool).await, &answers("milk", "peas"), &[], on).is_empty());
    }
}
