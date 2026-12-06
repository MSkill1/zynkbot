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
}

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
    Some(Meal { id, name: title.unwrap_or_default(), made: v("made:"), verdict: v("verdict:"), note: v("note:"), times: v("times:").parse().unwrap_or(1) })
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
    if let Some(mut m) = list(pool, user_id).await.into_iter().find(|m| m.name.to_lowercase() == name.to_lowercase()) {
        if m.made != today { m.times += 1; m.made = today; }
        save(pool, &m).await?;
        return Ok(m);
    }
    let mut m = Meal { id: 0, name, made: today, verdict: String::new(), note: String::new(), times: 1 };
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

#[cfg(test)]
mod tests {
    use super::*;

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
        let m = |name: &str, verdict: &str, note: &str| Meal { id: 1, name: name.into(), made: "2026-12-06".into(), verdict: verdict.into(), note: note.into(), times: 1 };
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
