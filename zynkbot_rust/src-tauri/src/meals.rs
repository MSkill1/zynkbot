//! The Kitchen kit's meals (Matt, 2026-12-06: "for the kitchen kit asking how a meal went, the
//! proposed line in the kitchen window, yes, go ahead and implement it, along with a section
//! that can ask for any changes"). He had asked on 2026-12-04 whether Zynkbot should ask the
//! next day "how did you like that meal, any notes, less paprika?"; a message a day later was
//! advised against, and the question sits at the top of the Kitchen window instead.
//!
//! One row per dish, in the kit's namespace: the day it was last made, how it went (good,
//! ok, bad, or not said yet) and what to change next time. The window asks about the newest
//! dish that has no answer. The model is told the last few with the kit's block, so "what
//! can I make tonight?" leans on what was liked and "I'm making chili again" gets the note.
//!
//! The rows are memory rows (so they sync, and "Forget everything from this kit" removes
//! them), tagged `kit:kitchen` and `meal`. They stay out of the memory screens and out of
//! recall (kits::SHOWN_AS_MEMORY): they are edited in the Kitchen window.

use serde::Serialize;
use sqlx::SqlitePool;

pub const NAMESPACE: &str = "kitchen";
const KIT_TAG: &str = "kit:kitchen";
const MEAL_TAG: &str = "meal";
/// How many dishes the model is told about, newest first: every word of the block is in the
/// phone's prompt on every message while the kit is on.
pub const TOLD: usize = 8;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Meal {
    pub id: i32,
    pub name: String,
    /// The day it was last made, YYYY-MM-DD.
    pub made: String,
    /// "good", "ok", "bad", or empty while the question has not been answered.
    pub verdict: String,
    /// What to change next time, in the person's words.
    pub note: String,
    pub times: u32,
    /// Leftovers: the last day they count as in the fridge (YYYY-MM-DD), "keep" for until
    /// told, or "" for none (finished, or a dish made before this existed). A dish made
    /// today gets four days (Matt, 2026-12-07: "a dish made in the last four days counts as
    /// leftovers ... wherever you say clears in 4 days, I can tap it and say keep, or keep
    /// 10 days").
    #[serde(default)]
    pub until: String,
}

/// How long leftovers count, unless told otherwise.
pub const LEFTOVER_DAYS: i64 = 4;

fn clean(text: &str, max: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect::<String>().trim().to_string()
}

fn verdict_of(v: &str) -> Result<&'static str, String> {
    match v.trim().to_lowercase().as_str() {
        "good" => Ok("good"), "ok" => Ok("ok"), "bad" => Ok("bad"), "" => Ok(""),
        other => Err(format!("unknown answer '{}'", other)),
    }
}

fn words(verdict: &str) -> &'static str {
    match verdict { "good" => "liked it", "ok" => "it was OK", "bad" => "would not make it again", _ => "" }
}

fn tags_of(m: &Meal) -> Vec<String> {
    let mut t = vec![KIT_TAG.to_string(), MEAL_TAG.to_string(), format!("made:{}", m.made), format!("times:{}", m.times)];
    if !m.until.is_empty() { t.push(format!("until:{}", m.until)); }
    if !m.verdict.is_empty() { t.push(format!("verdict:{}", m.verdict)); }
    if !m.note.is_empty() { t.push(format!("note:{}", m.note)); }
    t
}

/// The row's text, for a backup read by a person.
fn text_of(m: &Meal) -> String {
    let mut s = format!("Kitchen: made {} on {}.", m.name, m.made);
    if !m.verdict.is_empty() { s.push_str(&format!(" How it went: {}.", words(&m.verdict))); }
    if !m.note.is_empty() { s.push_str(&format!(" Next time: {}.", m.note.trim_end_matches('.'))); }
    s
}

fn from_row(id: i32, title: Option<String>, raw_tags: &str) -> Option<Meal> {
    let tags = crate::kits::parse_tags(raw_tags);
    if !tags.iter().any(|t| t == MEAL_TAG) { return None; }
    let v = |p: &str| crate::kits::tag_value(&tags, p).unwrap_or("").to_string();
    Some(Meal { id, name: title.unwrap_or_default(), made: v("made:"), verdict: v("verdict:"), note: v("note:"), times: v("times:").parse().unwrap_or(1), until: v("until:") })
}

/// The dishes, newest first.
pub async fn list(pool: &SqlitePool, user_id: &str) -> Vec<Meal> {
    let rows: Vec<(i32, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, title, tags FROM memories WHERE user_id = ? AND namespace = ? AND tags LIKE ? ORDER BY id DESC")
        .bind(user_id).bind(NAMESPACE).bind(format!("%\"{}\"%", MEAL_TAG)).fetch_all(pool).await.unwrap_or_default();
    let mut meals: Vec<Meal> = rows.into_iter().filter_map(|(id, t, tags)| from_row(id, t, tags.as_deref().unwrap_or("[]"))).filter(|m| !m.name.is_empty()).collect();
    meals.sort_by(|a, b| b.made.cmp(&a.made).then(b.id.cmp(&a.id)));
    meals
}

async fn one(pool: &SqlitePool, id: i32) -> Result<Meal, String> {
    let r: Option<(i32, Option<String>, Option<String>)> = sqlx::query_as("SELECT id, title, tags FROM memories WHERE id = ? AND namespace = ?")
        .bind(id).bind(NAMESPACE).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    r.and_then(|(id, t, tags)| from_row(id, t, tags.as_deref().unwrap_or("[]"))).ok_or_else(|| "That dish is not in the list any more.".to_string())
}

async fn save(pool: &SqlitePool, m: &Meal) -> Result<(), String> {
    sqlx::query("UPDATE memories SET title = ?, content = ? WHERE id = ?").bind(&m.name).bind(text_of(m)).bind(m.id)
        .execute(pool).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, m.id, &tags_of(m)).await
}

/// "I made this": a new dish, or a dish made before made again today. Made again, it keeps
/// what was said about it.
pub async fn add(pool: &SqlitePool, user_id: &str, name: &str) -> Result<Meal, String> {
    let name = clean(name, 80);
    if name.is_empty() { return Err("Type what you made first.".into()); }
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let until = (chrono::Local::now() + chrono::Duration::days(LEFTOVER_DAYS)).format("%Y-%m-%d").to_string();
    if let Some(mut m) = list(pool, user_id).await.into_iter().find(|m| m.name.to_lowercase() == name.to_lowercase()) {
        if m.made != today { m.times += 1; m.made = today; }
        if m.until != "keep" { m.until = until; }
        save(pool, &m).await?;
        return Ok(m);
    }
    let mut m = Meal { id: 0, name, made: today, verdict: String::new(), note: String::new(), times: 1, until };
    m.id = crate::memory::insert_memory(pool, Some(&m.name), &text_of(&m), Some("kit"), None, None, None, None,
        Some(user_id), NAMESPACE, true, false, Some(serde_json::json!([])), None, None, None).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, m.id, &tags_of(&m)).await?;
    Ok(m)
}

/// How it went, and what to change next time. A value left out is not changed; an empty
/// one is cleared.
pub async fn set(pool: &SqlitePool, id: i32, verdict: Option<&str>, note: Option<&str>) -> Result<Meal, String> {
    let mut m = one(pool, id).await?;
    if let Some(v) = verdict { m.verdict = verdict_of(v)?.to_string(); }
    if let Some(n) = note { m.note = clean(n, 200); }
    save(pool, &m).await?;
    Ok(m)
}

/// Leftovers of a dish: `None` is finished, `Some("keep")` is until told, `Some(days)` counts
/// from today. The Kitchen window's control, and "we finished the X" by voice.
pub async fn set_until(pool: &SqlitePool, id: i32, until: Option<&str>) -> Result<Meal, String> {
    let mut m = one(pool, id).await?;
    m.until = match until {
        None | Some("") | Some("finished") => String::new(),
        Some("keep") => "keep".to_string(),
        Some(d) => {
            let days: i64 = d.trim().parse().map_err(|_| format!("'{}' is not a number of days", d))?;
            (chrono::Local::now() + chrono::Duration::days(days.clamp(0, 365))).format("%Y-%m-%d").to_string()
        }
    };
    save(pool, &m).await?;
    Ok(m)
}

/// Whether a dish still counts as leftovers on `today` (YYYY-MM-DD).
pub fn has_leftovers(m: &Meal, today: &str) -> bool {
    m.until == "keep" || (!m.until.is_empty() && m.until.as_str() >= today)
}

/// "We finished the brisket", "the chili is all gone", "no more brisket": the dish whose
/// leftovers are finished, by the words after the verb; None for anything else.
pub fn finished_dish(message: &str) -> Option<String> {
    static RE: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(
        r"(?i)^\s*(?:hey zynk,?\s+)?(?:(?:we|i)\s+(?:finished|ate|polished off|used up)\s+(?:the\s+|all\s+(?:of\s+)?the\s+)?(?P<a>.+?)|(?:the\s+)?(?P<b>.+?)\s+(?:is|are)\s+(?:all\s+)?(?:gone|finished|used up|eaten)|no more\s+(?P<c>.+?))\s*(?:now|leftovers)?\s*[.!]*\s*$"
    ).unwrap());
    let m = message.trim().replace(['\u{2019}', '\u{2018}'], "'");
    let c = RE.captures(&m)?;
    let dish = c.name("a").or(c.name("b")).or(c.name("c"))?.as_str().trim().trim_start_matches("leftover ").trim_start_matches("the ").trim();
    if dish.chars().filter(|ch| ch.is_alphabetic()).count() < 3 || dish.split_whitespace().count() > 5 { return None; }
    Some(dish.to_string())
}

/// The dish in the list that a message names, if any (meals::named_in).
pub fn find_named<'a>(meals: &'a [Meal], words: &str) -> Option<&'a Meal> {
    meals.iter().find(|m| named_in(words, &m.name) || named_in(&m.name, words))
}

/// The ✕ on a dish: it goes for good, on every device.
pub async fn forget(pool: &SqlitePool, id: i32) -> Result<(), String> {
    one(pool, id).await?;
    crate::kits::delete_rows(pool, &[id]).await.map(|_| ())
}

/// Does the message name this dish? "I'm making chili again" names "Chili con carne";
/// "tacos" and "taco" are one word. Short words ("with", "and") name nothing.
fn named_in(message: &str, dish: &str) -> bool {
    let stem = |w: &str| { let w = w.to_lowercase(); w.strip_suffix("es").filter(|s| s.len() >= 4).or(w.strip_suffix('s')).unwrap_or(&w).to_string() };
    let split = |t: &str| t.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 4).map(stem).collect::<Vec<_>>();
    let said = split(message);
    split(dish).iter().any(|w| said.contains(w))
}

/// What the model is told with the Kitchen kit's own lines: the last few dishes and how
/// each went. Nothing when no dish has been entered. The notes are not here: see `note_for`.
pub fn line(meals: &[Meal]) -> Option<String> {
    if meals.is_empty() { return None; }
    let told = &meals[..meals.len().min(TOLD)];
    // A dish not wanted again is named apart, as a thing not to suggest: listed among the
    // others as "would not make it again", the phone's model suggested it (bench, three
    // kits on, 2026-12-06).
    let parts: Vec<String> = told.iter().filter(|m| m.verdict != "bad").map(|m| {
        if m.verdict.is_empty() { format!("{}.", m.name) } else { format!("{}: {}.", m.name, words(&m.verdict)) }
    }).collect();
    let no: Vec<&str> = told.iter().filter(|m| m.verdict == "bad").map(|m| m.name.as_str()).collect();
    let mut s = String::new();
    if !parts.is_empty() { s.push_str(&format!("Dishes made in this kitchen, newest first. {}", parts.join(" "))); }
    if !no.is_empty() { s.push_str(&format!("{}Never suggest {}: the user would not make it again.", if s.is_empty() { "" } else { " " }, no.join(" or "))); }
    // Leftovers are food in the fridge (2026-12-07): the plan and "what can I make" count them.
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let left: Vec<String> = meals.iter().filter(|m| has_leftovers(m, &today)).map(|m| {
        let day = chrono::NaiveDate::parse_from_str(&m.made, "%Y-%m-%d").map(|d| d.format("%A").to_string()).unwrap_or_default();
        if day.is_empty() { m.name.clone() } else { format!("{} (made {})", m.name, day) }
    }).collect();
    if !left.is_empty() { s.push_str(&format!("{}Leftovers in the fridge, to eat or to use: {}.", if s.is_empty() { "" } else { " " }, left.join(", "))); }
    Some(s)
}

/// The note for next time, for a dish the message names; it goes last of everything the
/// kits say, just before the question.
///
/// Two things measured on 2026-12-06 put it there. Given every dish's note at once, the
/// phone's model carried one dish's note into its talk of another ("warm the tortillas" in
/// an answer about chili, "less paprika" on tacos), so the app picks the dish. And inside
/// the Kitchen kit's lines, with a full kitchen ticked and Diet on after it, the desktop's
/// model answered "anything I should change?" twice from the Diet lines and never gave
/// the note.
pub fn note_for(meals: &[Meal], message: &str) -> Option<String> {
    let notes: Vec<String> = meals.iter().filter(|m| !m.note.is_empty() && named_in(message, &m.name))
        .map(|m| format!("The last time the user made {}, they wrote this down for next time: \"{}\". Tell them.", m.name, m.note.trim_end_matches('.'))).collect();
    if notes.is_empty() { None } else { Some(notes.join(" ")) }
}


// ---- The week's dinners ("Plan my week", promised for beta 3; Matt, 2026-12-07: "Go ahead
// and build it, because we'll figure all that out during testing") ----
//
// One row per day, tagged `kit:kitchen`, `plan` and `day:YYYY-MM-DD`, the dish as the title.
// The model writes the plan as change lines, one per day ("[kit:kitchen plan | Monday | chili]"),
// when the message asks for a week of dinners; the person can also type a dish on a day in
// the Kitchen window. Days gone by are dropped when the week is read. "Made it" on a day
// moves the dish into Meals you made, where the next visit asks how it went.

const PLAN_TAG: &str = "plan";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PlanDay {
    pub id: i32,
    /// YYYY-MM-DD.
    pub day: String,
    pub dish: String,
}

fn plan_from_row(id: i32, title: Option<String>, raw_tags: &str) -> Option<PlanDay> {
    let tags = crate::kits::parse_tags(raw_tags);
    if !tags.iter().any(|t| t == PLAN_TAG) { return None; }
    let day = crate::kits::tag_value(&tags, "day:")?.to_string();
    Some(PlanDay { id, day, dish: title.unwrap_or_default() })
}

fn plan_text(p: &PlanDay) -> String { format!("Kitchen: {} planned for {}.", p.dish, p.day) }

/// The dinners planned from today on, by day. Rows for days gone by are deleted here.
pub async fn week(pool: &SqlitePool, user_id: &str) -> Vec<PlanDay> {
    let rows: Vec<(i32, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, title, tags FROM memories WHERE user_id = ? AND namespace = ? AND tags LIKE ? ORDER BY id DESC")
        .bind(user_id).bind(NAMESPACE).bind(format!("%\"{}\"%", PLAN_TAG)).fetch_all(pool).await.unwrap_or_default();
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let (mut keep, gone): (Vec<PlanDay>, Vec<PlanDay>) = rows.into_iter()
        .filter_map(|(id, t, tags)| plan_from_row(id, t, tags.as_deref().unwrap_or("[]")))
        .filter(|p| !p.dish.is_empty()).partition(|p| p.day >= today);
    if !gone.is_empty() { let _ = crate::kits::delete_rows(pool, &gone.iter().map(|p| p.id).collect::<Vec<_>>()).await; }
    keep.sort_by(|a, b| a.day.cmp(&b.day).then(b.id.cmp(&a.id)));
    keep.dedup_by(|a, b| a.day == b.day);
    keep
}

/// The day a word names: "today" or "tonight", "tomorrow", a weekday (the next one after
/// today), or YYYY-MM-DD. Anything else is no day.
pub fn day_from(word: &str, today: chrono::NaiveDate) -> Option<chrono::NaiveDate> {
    let w = word.trim().trim_end_matches(['.', ',', ':']).to_lowercase();
    if let Ok(d) = chrono::NaiveDate::parse_from_str(&w, "%Y-%m-%d") { return Some(d); }
    match w.as_str() {
        "today" | "tonight" => return Some(today),
        "tomorrow" => return Some(today + chrono::Duration::days(1)),
        _ => {}
    }
    let names = [("mon", 0u32), ("tue", 1), ("wed", 2), ("thu", 3), ("fri", 4), ("sat", 5), ("sun", 6)];
    let first = w.split_whitespace().last().unwrap_or("");
    let wanted = names.iter().find(|(n, _)| first.starts_with(n)).map(|(_, i)| *i)?;
    let have = chrono::Datelike::weekday(&today).num_days_from_monday();
    let ahead = (wanted + 7 - have) % 7;
    Some(today + chrono::Duration::days(if ahead == 0 { 7 } else { ahead as i64 }))
}

/// A dinner for a day: the day's earlier plan, if any, is replaced.
pub async fn plan_set(pool: &SqlitePool, user_id: &str, day: chrono::NaiveDate, dish: &str) -> Result<PlanDay, String> {
    let dish = clean(dish, 80);
    if dish.is_empty() { return Err("Type a dish first.".into()); }
    let day = day.format("%Y-%m-%d").to_string();
    let old: Vec<i32> = week(pool, user_id).await.into_iter().filter(|p| p.day == day).map(|p| p.id).collect();
    if !old.is_empty() { crate::kits::delete_rows(pool, &old).await?; }
    let mut p = PlanDay { id: 0, day, dish };
    p.id = crate::memory::insert_memory(pool, Some(&p.dish), &plan_text(&p), Some("kit"), None, None, None, None,
        Some(user_id), NAMESPACE, true, false, Some(serde_json::json!([])), None, None, None).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, p.id, &[KIT_TAG.to_string(), PLAN_TAG.to_string(), format!("day:{}", p.day)]).await?;
    Ok(p)
}

/// The ✕ on a planned day.
pub async fn plan_clear(pool: &SqlitePool, id: i32) -> Result<(), String> {
    crate::kits::delete_rows(pool, &[id]).await.map(|_| ())
}

/// "Made it" on a planned day: the dish goes into Meals you made (made today) and the day is cleared.
pub async fn plan_made(pool: &SqlitePool, user_id: &str, id: i32) -> Result<Meal, String> {
    let r: Option<(i32, Option<String>, Option<String>)> = sqlx::query_as("SELECT id, title, tags FROM memories WHERE id = ? AND namespace = ?")
        .bind(id).bind(NAMESPACE).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    let p = r.and_then(|(id, t, tags)| plan_from_row(id, t, tags.as_deref().unwrap_or("[]"))).ok_or_else(|| "That day is not planned any more.".to_string())?;
    let m = add(pool, user_id, &p.dish).await?;
    plan_clear(pool, id).await?;
    Ok(m)
}

/// Does the message ask for a week of dinners? "Plan my week", "plan my dinners", "meal plan
/// for the week", "what should we eat this week".
pub fn plan_asked(message: &str) -> bool {
    let m = message.to_lowercase();
    let week = m.contains("week") || m.contains("seven days") || m.contains("7 days");
    (m.contains("plan") && (week || m.contains("dinners") || m.contains("meals"))) || (week && (m.contains("eat") || m.contains("cook") || m.contains("dinner")))
}

/// The plan as the model is told it, when there is one.
pub fn plan_line(week: &[PlanDay]) -> Option<String> {
    plan_line_on(week, chrono::Local::now().date_naive())
}

/// Today's and tomorrow's dinners are named so: the model is not told the date, and "what's
/// for dinner tonight?" must find tonight's (bench k14, 2026-12-07).
pub fn plan_line_on(week: &[PlanDay], today: chrono::NaiveDate) -> Option<String> {
    if week.is_empty() { return None; }
    let parts: Vec<String> = week.iter().map(|p| {
        let day = chrono::NaiveDate::parse_from_str(&p.day, "%Y-%m-%d").map(|d| {
            if d == today { "today".to_string() } else if d == today + chrono::Duration::days(1) { "tomorrow".to_string() } else { d.format("%A").to_string() }
        }).unwrap_or_else(|_| p.day.clone());
        format!("{} {}", day, p.dish)
    }).collect();
    Some(format!("Dinners planned: {}.", parts.join("; ")))
}

/// What the model is told when the message asks for the week's dinners. Sent only then: on
/// a phone every word of the block is in the prompt on every message while the kit is on.
pub fn plan_instructions() -> String {
    "The user asks for a week of dinners. Give one dinner for each of the next seven days, starting tomorrow: first the dishes made in this kitchen that they liked, then one or two new ones from what is in the kitchen, within how they eat, never a dish they would not make again. Write the plan as one line per day, exactly in this form, with the weekday name, seven lines, and no other change lines:\n[kit:kitchen plan | Monday | chili]\nAbove the lines, one short sentence; the app shows the plan in the Kitchen window.".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leftovers_count_for_four_days_and_are_told_and_can_be_kept_or_finished() {
        let today = "2026-12-07";
        let m = |until: &str| Meal { id: 1, name: "brisket".into(), made: "2026-12-06".into(), verdict: String::new(), note: String::new(), times: 1, until: until.into() };
        assert!(has_leftovers(&m("2026-12-10"), today) && has_leftovers(&m("keep"), today) && !has_leftovers(&m("2026-12-06"), today) && !has_leftovers(&m(""), today));
        assert_eq!(finished_dish("we finished the brisket").as_deref(), Some("brisket"));
        assert_eq!(finished_dish("The chili is all gone.").as_deref(), Some("chili"));
        assert_eq!(finished_dish("no more leftover brisket").as_deref(), Some("brisket"));
        assert_eq!(finished_dish("I finished the report for work and sent it"), None);
        assert_eq!(finished_dish("we're out of milk"), None);
    }

    #[tokio::test]
    async fn a_dish_made_today_has_leftovers_until_kept_or_finished() {
        let pool = pool().await;
        let m = add(&pool, "u", "brisket").await.unwrap();
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        assert!(has_leftovers(&m, &today));
        assert!(line(&[m.clone()]).unwrap().contains("Leftovers in the fridge, to eat or to use: brisket (made"));
        let kept = set_until(&pool, m.id, Some("keep")).await.unwrap();
        assert_eq!(kept.until, "keep");
        let ten = set_until(&pool, m.id, Some("10")).await.unwrap();
        assert!(ten.until > today);
        let done = set_until(&pool, m.id, None).await.unwrap();
        assert!(!has_leftovers(&done, &today));
        assert!(!line(&[done]).unwrap().contains("Leftovers"));
    }

    #[test]
    fn a_day_is_read_from_its_name() {
        let sunday = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        let d = |m, d| chrono::NaiveDate::from_ymd_opt(2026, m, d).unwrap();
        assert_eq!(day_from("Monday", sunday), Some(d(12, 7)));
        assert_eq!(day_from("sunday", sunday), Some(d(12, 13)), "the same weekday means next week");
        assert_eq!(day_from("Sat.", sunday), Some(d(12, 12)));
        assert_eq!(day_from("today", sunday), Some(sunday));
        assert_eq!(day_from("tomorrow", sunday), Some(d(12, 7)));
        assert_eq!(day_from("2026-12-20", sunday), Some(d(12, 20)));
        assert_eq!(day_from("chili", sunday), None);
    }

    #[test]
    fn a_week_of_dinners_is_asked_for_in_several_ways() {
        for m in ["Plan my week", "plan my dinners for the next seven days", "Can you make a meal plan for the week?", "what should we eat this week"] { assert!(plan_asked(m), "{m}"); }
        for m in ["What can I make tonight?", "I made chili", "plan a trip", "we're out of eggs"] { assert!(!plan_asked(m), "{m}"); }
    }

    #[tokio::test]
    async fn a_planned_day_is_replaced_and_made_it_moves_the_dish_to_meals() {
        let pool = pool().await;
        let d = |m, d| chrono::NaiveDate::from_ymd_opt(2027, m, d).unwrap();
        plan_set(&pool, "u", d(6, 1), "chili").await.unwrap();
        let p = plan_set(&pool, "u", d(6, 1), "tacos").await.unwrap();
        plan_set(&pool, "u", d(6, 2), "stir fry").await.unwrap();
        let w = week(&pool, "u").await;
        assert_eq!(w.iter().map(|p| (p.day.as_str(), p.dish.as_str())).collect::<Vec<_>>(), vec![("2027-06-01", "tacos"), ("2027-06-02", "stir fry")], "one dish a day, the later one");
        assert_eq!(plan_line(&w).unwrap(), "Dinners planned: Tuesday tacos; Wednesday stir fry.");
        assert_eq!(plan_line_on(&w, d(6, 1)).unwrap(), "Dinners planned: today tacos; tomorrow stir fry.");
        assert!(list(&pool, "u").await.is_empty(), "a planned dinner is not a meal made");
        let m = plan_made(&pool, "u", p.id).await.unwrap();
        assert_eq!(m.name, "tacos");
        assert_eq!(week(&pool, "u").await.len(), 1);
        assert_eq!(list(&pool, "u").await.len(), 1);
        // A day gone by is dropped when the week is read.
        plan_set(&pool, "u", chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(), "old").await.unwrap();
        assert!(week(&pool, "u").await.iter().all(|p| p.dish != "old"));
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
    async fn a_dish_is_kept_answered_changed_and_forgotten() {
        let pool = pool().await;
        assert!(list(&pool, "u").await.is_empty());
        assert!(add(&pool, "u", "   ").await.is_err());
        let chili = add(&pool, "u", "  Chili   con carne ").await.unwrap();
        assert_eq!((chili.name.as_str(), chili.verdict.as_str(), chili.times), ("Chili con carne", "", 1));
        // Entered twice on one day it is one dish, made once.
        let again = add(&pool, "u", "chili con carne").await.unwrap();
        assert_eq!((again.id, again.times), (chili.id, 1));
        add(&pool, "u", "Meatloaf").await.unwrap();
        assert_eq!(list(&pool, "u").await.len(), 2);
        assert!(list(&pool, "someone else").await.is_empty());

        let m = set(&pool, chili.id, Some("good"), None).await.unwrap();
        assert_eq!((m.verdict.as_str(), m.note.as_str()), ("good", ""));
        let m = set(&pool, chili.id, None, Some("  less paprika,\n more beans. ")).await.unwrap();
        assert_eq!((m.verdict.as_str(), m.note.as_str()), ("good", "less paprika, more beans."));
        assert!(set(&pool, chili.id, Some("wonderful"), None).await.is_err());
        // Read back from the database, not from what was returned.
        let kept = list(&pool, "u").await.into_iter().find(|m| m.id == chili.id).unwrap();
        assert_eq!(kept, m);
        let text: String = sqlx::query_scalar("SELECT content FROM memories WHERE id = ?").bind(chili.id).fetch_one(&pool).await.unwrap();
        assert_eq!(text, format!("Kitchen: made Chili con carne on {}. How it went: liked it. Next time: less paprika, more beans.", m.made));
        // An answer taken back.
        assert_eq!(set(&pool, chili.id, Some(""), Some("")).await.unwrap().verdict, "");

        let rows: Vec<(String, Option<String>)> = sqlx::query_as("SELECT namespace, source_type FROM memories").fetch_all(&pool).await.unwrap();
        assert!(rows.iter().all(|(n, s)| !crate::kits::shown_as_memory(n, s.as_deref())), "a dish is not shown as a memory");
        forget(&pool, chili.id).await.unwrap();
        assert!(forget(&pool, chili.id).await.is_err());
        assert_eq!(list(&pool, "u").await.len(), 1);
        assert_eq!(crate::kits::forget(&pool, "u", "kitchen").await.unwrap(), 1);
        assert!(list(&pool, "u").await.is_empty());
    }

    #[tokio::test]
    async fn a_dish_made_again_on_a_later_day_keeps_what_was_said() {
        let pool = pool().await;
        let chili = add(&pool, "u", "Chili").await.unwrap();
        set(&pool, chili.id, Some("ok"), Some("less paprika")).await.unwrap();
        let mut old = one(&pool, chili.id).await.unwrap();
        old.made = "2026-11-20".into();
        save(&pool, &old).await.unwrap();
        add(&pool, "u", "Tacos").await.unwrap();
        let again = add(&pool, "u", "chili").await.unwrap();
        assert_eq!((again.id, again.times, again.verdict.as_str(), again.note.as_str()), (chili.id, 2, "ok", "less paprika"));
        assert_ne!(again.made, "2026-11-20");
        assert_eq!(list(&pool, "u").await.len(), 2);
    }

    #[test]
    fn the_model_is_told_the_last_few_dishes_and_the_note_of_the_one_named() {
        assert_eq!(line(&[]), None);
        let m = |name: &str, verdict: &str, note: &str| Meal { id: 1, name: name.into(), made: "2026-12-06".into(), verdict: verdict.into(), note: note.into(), times: 1, until: String::new() };
        let meals = [m("Chili con carne", "good", "less paprika."), m("meatloaf", "bad", ""), m("Tacos", "ok", "warm the tortillas first"), m("soup", "", "")];
        assert_eq!(line(&meals).unwrap(), "Dishes made in this kitchen, newest first. Chili con carne: liked it. Tacos: it was OK. soup. Never suggest meatloaf: the user would not make it again.");
        assert_eq!(line(&meals[1..2]).unwrap(), "Never suggest meatloaf: the user would not make it again.");
        assert_eq!(note_for(&meals, "What can I make tonight from what I have?"), None);
        assert_eq!(note_for(&meals, "I'm making chili again tonight. Anything I should do differently?").unwrap(),
            "The last time the user made Chili con carne, they wrote this down for next time: \"less paprika\". Tell them.");
        assert!(note_for(&meals, "how do I make a taco?").unwrap().contains("warm the tortillas first"));
        // A dish with no note, and short words ("con", "with"), give nothing.
        assert_eq!(note_for(&meals, "meatloaf again?"), None);
        assert_eq!(note_for(&meals, "a con artist came with me"), None);
        let many: Vec<Meal> = (0..20).map(|i| m(&format!("dish {}", i), "", "")).collect();
        let told = line(&many).unwrap();
        assert!(told.contains("dish 7") && !told.contains("dish 8"));
    }
}
