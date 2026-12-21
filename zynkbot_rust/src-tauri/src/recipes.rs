//! The Kitchen kit's recipes (Matt, 2026-12-09: "we need a recipe section for the kitchen. I
//! just made a meal ... out of what's available in the kitchen, and if it's good, I'd like to
//! be able to save it as a recipe."). The same day, far down a long thread, he asked for two
//! recipes to be saved; the model said they were, and nothing was kept (KI-170).
//!
//! A recipe is a name and a text, kept whole. The ways in:
//! - the Save recipe button under a reply that reads like a recipe, and "I made it" beside
//!   it (`reply_recipe`, `save_reply`): that reply is kept word for word, by the app.
//! - the Recipes section of the Kitchen window: add one by pasting or typing, change it,
//!   remove it. A note for the next time becomes its last line (`with_note`).
//!
//! Until 2026-12-20 a recipe was also kept, read back, listed and renamed by sentence ("save
//! that as a recipe", "show me the lentil soup recipe", "what recipes do I have", "save both
//! recipes"), read by the app itself. Matt that day: "not everything in a snap-in or kit
//! needs to have a voice command ... It's not wrong to expect users, if they want to use the
//! kitchen app or the snap-in, to open the snap-in." That code is gone. A sentence that asks
//! for a recipe to be saved still gets the app's own line under the reply, naming the button
//! (`save_meant`, `NOT_KEPT`): no model can save one, and one that says it did is KI-170.
//!
//! The ways out: the model is told the names with the kit's other lines (`line`) and the
//! text of the one a message names (`note_for`), so "show me the lentil soup recipe" and
//! "what recipes do I have" are ordinary questions it can answer from what it is given.
//!
//! The rows are memory rows like the kit's dishes (meals.rs): tagged `kit:kitchen` and
//! `recipe`, the name as the title and the recipe as the content, so they sync, go into a
//! backup, and stay out of the memory screens and out of recall (kits::SHOWN_AS_MEMORY).

use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;
use sqlx::SqlitePool;

/// The recipe the Kitchen kit comes with (Matt, 2026-12-06: "maybe we ship with ... even one
/// like that as an example"; chosen 2026-12-12, boneless at his word). Every ingredient is
/// on the kit's own starting lists, so "what can I make?" can find it in a new kitchen.
pub const EXAMPLE_NAME: &str = "One-pan chicken and potatoes";
pub const EXAMPLE_TEXT: &str = "This recipe comes with the Kitchen kit, as an example. Remove it if you do not want it.

Serves 2, with leftovers.

Ingredients
- 1 1/2 pounds boneless, skinless chicken thighs (about 6)
- 4 medium potatoes, cut in chunks the size of a walnut
- 1 onion, cut in wedges
- 2 tablespoons olive oil
- 1 teaspoon salt
- 1 teaspoon paprika
- 1 teaspoon garlic powder
- 1/2 teaspoon black pepper

Steps
1. Heat the oven to 425°F (220°C).
2. On a baking pan, toss the potatoes and onion with half the oil and half the seasoning. Roast for 20 minutes.
3. Rub the chicken with the rest of the oil and seasoning.
4. Take the pan out, stir the potatoes, and lay the chicken on top. Roast 20 to 25 minutes more.
5. It is done when the chicken is 165°F (74°C) inside, or no longer pink in the middle, and the potatoes are brown at the edges.";

pub const NAMESPACE: &str = "kitchen";
const KIT_TAG: &str = "kit:kitchen";
const RECIPE_TAG: &str = "recipe";
/// How many names the model is told, the newest first: every word of the kit's lines is in
/// the phone's prompt whenever a message is about the kitchen.
pub const TOLD: usize = 12;
const NAME_MAX: usize = 80;
/// The longest text kept as one recipe, about three printed pages.
pub const TEXT_MAX: usize = 12_000;
/// How much of a recipe the phone's own model is handed when a message names it: its window
/// is 4,096 tokens, and the kit's lines, the memories and the thread are in it too.
pub const NOTE_CHARS: usize = 1_500;
/// How a line of the person's own begins at the foot of a recipe: "Note: less paprika."
const NOTE_LEAD: &str = "Note: ";
/// The longest note kept, as a dish's own note was.
const NOTE_MAX: usize = 200;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Recipe {
    pub id: i32,
    pub name: String,
    /// The recipe, word for word as it was given.
    pub text: String,
    /// The day it was saved, YYYY-MM-DD.
    pub saved: String,
}

fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() }
}

/// A name as it is kept: one line, no quotes or closing punctuation around it, a capital first.
fn clean_name(text: &str) -> String {
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = t.trim_matches(|c: char| matches!(c, '"' | '\'' | '“' | '”' | '‘' | '’' | '.' | '!' | '?' | ',' | ':' | ';' | '*' | '_' | '`' | '#' | ' '));
    capitalized(t.chars().take(NAME_MAX).collect::<String>().trim())
}

fn named_enough(name: &str) -> bool { name.chars().filter(|c| c.is_alphanumeric()).count() >= 2 }

/// The text as it is kept: the reply as the person saw it, without the lines the app itself
/// put under it ("Saved as a document: ...", "Saved as a recipe: ...").
fn tidy_text(text: &str) -> String {
    let t = text.replace("\r\n", "\n");
    let t = crate::documents::without_saved_notes(&t);
    let mut lines: Vec<&str> = t.trim_end().lines().collect();
    while let Some(last) = lines.last() {
        if last.trim().is_empty() || own_sentence(last) { lines.pop(); } else { break; }
    }
    lines.join("\n").trim().to_string()
}

fn tags_of(r: &Recipe) -> Vec<String> { vec![KIT_TAG.to_string(), RECIPE_TAG.to_string(), format!("saved:{}", r.saved)] }

fn from_row(id: i32, title: Option<String>, content: String, raw_tags: &str) -> Option<Recipe> {
    let tags = crate::kits::parse_tags(raw_tags);
    if !tags.iter().any(|t| t == RECIPE_TAG) { return None; }
    Some(Recipe { id, name: title.unwrap_or_default(), text: content, saved: crate::kits::tag_value(&tags, "saved:").unwrap_or("").to_string() })
}

/// The recipes, by name.
pub async fn list(pool: &SqlitePool, user_id: &str) -> Vec<Recipe> {
    let rows: Vec<(i32, Option<String>, String, Option<String>)> = sqlx::query_as(
        "SELECT id, title, content, tags FROM memories WHERE user_id = ? AND namespace = ? AND tags LIKE ? ORDER BY id DESC")
        .bind(user_id).bind(NAMESPACE).bind(format!("%\"{}\"%", RECIPE_TAG)).fetch_all(pool).await.unwrap_or_default();
    let mut all: Vec<Recipe> = rows.into_iter().filter_map(|(id, t, c, tags)| from_row(id, t, c, tags.as_deref().unwrap_or("[]"))).filter(|r| !r.name.is_empty()).collect();
    all.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    all
}

async fn one(pool: &SqlitePool, id: i32) -> Result<(Recipe, String), String> {
    let r: Option<(i32, Option<String>, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, title, content, tags, user_id FROM memories WHERE id = ? AND namespace = ?")
        .bind(id).bind(NAMESPACE).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    r.and_then(|(id, t, c, tags, user)| from_row(id, t, c, tags.as_deref().unwrap_or("[]")).map(|r| (r, user.unwrap_or_default())))
        .ok_or_else(|| "That recipe is not there any more.".to_string())
}

/// What `add` did.
#[derive(Debug, Clone, PartialEq)]
pub enum How {
    New,
    /// The same text is already kept: nothing was written, and this is the one that holds it.
    Already,
    /// Another recipe has the name asked for (given here), so this one got a number after it.
    NameTaken(String),
}

/// The words and numbers of a recipe, for telling whether two texts are the same one: lower
/// case, with no markup and no spacing, and without its own name standing above it. A cloud
/// model that writes a kept recipe out again leaves off the heading or the bold marks (seen
/// in a test copy, 2026-12-09: the soup kept by "save that as a recipe" came back from "save
/// both recipes" without its "## " line and was kept a second time, as "... 2").
fn kernel(name: &str, text: &str) -> String {
    let squash = |t: &str| t.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let (n, t) = (squash(name), squash(text));
    if !n.is_empty() && t.len() > n.len() && t.starts_with(&n) { t[n.len()..].to_string() } else { t }
}

fn checked_text(text: &str) -> Result<String, String> {
    let text = tidy_text(text);
    if text.is_empty() { return Err("There is no recipe text to save.".into()); }
    let n = text.chars().count();
    if n > TEXT_MAX { return Err(format!("That is too long to keep as one recipe ({} characters; the most is {}).", n, TEXT_MAX)); }
    Ok(text)
}

/// Keeps a recipe. The same text twice is one recipe; a name already taken by another text
/// is never overwritten: the new one is "<name> 2".
pub async fn add(pool: &SqlitePool, user_id: &str, name: &str, text: &str) -> Result<(Recipe, How), String> {
    let text = checked_text(text)?;
    let wanted = clean_name(name);
    if !named_enough(&wanted) { return Err("Give the recipe a name first.".into()); }
    let have = list(pool, user_id).await;
    // The same text is the same recipe, and so is one the app read back with its name above
    // it, or one written out again with the same words and other markup (`kernel`).
    let core = kernel(&wanted, &text);
    if let Some(same) = have.iter().find(|r| r.text == text || shown(r) == text || kernel(&r.name, &r.text) == core) { return Ok((same.clone(), How::Already)); }
    let taken = |n: &str| have.iter().any(|r| r.name.to_lowercase() == n.to_lowercase());
    let (mut name, mut i) = (wanted.clone(), 2);
    while taken(&name) { name = format!("{} {}", wanted, i); i += 1; }
    let how = if name == wanted { How::New } else { How::NameTaken(wanted) };
    let mut r = Recipe { id: 0, name, text, saved: chrono::Local::now().format("%Y-%m-%d").to_string() };
    r.id = crate::memory::insert_memory(pool, Some(&r.name), &r.text, Some("kit"), None, None, None, None,
        Some(user_id), NAMESPACE, true, false, Some(serde_json::json!([])), None, None, None).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, r.id, &tags_of(&r)).await?;
    Ok((r, how))
}

/// A new name, a new text, or both. A value left out stays as it is.
pub async fn set(pool: &SqlitePool, id: i32, name: Option<&str>, text: Option<&str>) -> Result<Recipe, String> {
    let (mut r, user_id) = one(pool, id).await?;
    if let Some(n) = name {
        let n = clean_name(n);
        if !named_enough(&n) { return Err("Give the recipe a name first.".into()); }
        if list(pool, &user_id).await.iter().any(|o| o.id != id && o.name.to_lowercase() == n.to_lowercase()) {
            return Err(format!("You already have a recipe called {}.", n));
        }
        r.name = n;
    }
    if let Some(t) = text { r.text = checked_text(t)?; }
    sqlx::query("UPDATE memories SET title = ?, content = ? WHERE id = ?").bind(&r.name).bind(&r.text).bind(r.id)
        .execute(pool).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, r.id, &tags_of(&r)).await?;
    Ok(r)
}

/// A recipe's text, and the person's own note lines at its foot in order (`with_note`).
fn split_notes(text: &str) -> (&str, Vec<&str>) {
    let mut body = text.trim_end();
    let mut notes = Vec::new();
    loop {
        let start = body.rfind('\n').map_or(0, |i| i + 1);
        let last = body[start..].trim();
        if start == 0 || !last.starts_with(NOTE_LEAD) { break; }
        notes.push(last);
        body = body[..start].trim_end();
    }
    notes.reverse();
    (body, notes)
}

/// A recipe's text with the person's note as its last line: "Note: less paprika." (Matt,
/// 2026-12-20: a recipe is saved "either as you liked it the way it was or with a note on
/// what to do differently"; until then the note was kept with the dish, meals.rs.) A first
/// note stands apart by an empty line and another follows on the next line. The same note
/// twice is one line, and an empty note changes nothing.
pub fn with_note(text: &str, note: &str) -> String {
    let said = note.split_whitespace().collect::<Vec<_>>().join(" ");
    let said = said.chars().take(NOTE_MAX).collect::<String>().trim().to_string();
    if said.is_empty() { return text.to_string(); }
    let line = format!("{}{}{}", NOTE_LEAD, said, if said.ends_with(['.', '!', '?']) { "" } else { "." });
    let (_, notes) = split_notes(text);
    if notes.contains(&line.as_str()) { return text.to_string(); }
    format!("{}{}{}", text.trim_end(), if notes.is_empty() { "\n\n" } else { "\n" }, line)
}

/// "Save with a note" at the top of the Kitchen window, and a dish's note from before
/// 2026-12-20 moved to its recipe: the note becomes the recipe's last line.
pub async fn add_note(pool: &SqlitePool, id: i32, note: &str) -> Result<Recipe, String> {
    let (r, _) = one(pool, id).await?;
    let text = with_note(&r.text, note);
    if text == r.text { return Ok(r); }
    set(pool, id, None, Some(&text)).await
}

/// Remove in the Kitchen window: the recipe goes for good, on every device.
pub async fn forget(pool: &SqlitePool, id: i32) -> Result<(), String> {
    one(pool, id).await?;
    crate::kits::delete_rows(pool, &[id]).await.map(|_| ())
}

// ---- Which recipe a set of words names ----

const NOT_NAMES: &[&str] = &["the", "and", "with", "for", "from", "recipe", "recipes", "our", "your", "that", "this", "style", "again", "one", "saved"];

/// A word as it is compared: lower case, and "cookies" is "cookie", "tomatoes" is "tomato"
/// (the last s goes, then a last e).
fn stem(w: &str) -> String {
    let w = w.to_lowercase();
    let w = if w.ends_with("ss") { w.as_str() } else { w.strip_suffix('s').filter(|s| s.chars().count() >= 3).unwrap_or(&w) };
    w.strip_suffix('e').filter(|s| s.chars().count() >= 3).unwrap_or(w).to_string()
}

fn carries(w: &str) -> bool { w.chars().count() >= 3 && !NOT_NAMES.contains(&w.to_lowercase().as_str()) }

/// The words that carry a name: three letters or more, without the small words every name
/// shares, each once.
fn name_words(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in s.split(|c: char| !c.is_alphanumeric()).filter(|w| carries(w)) {
        let w = stem(w);
        if !out.contains(&w) { out.push(w); }
    }
    out
}

/// Every word, in order.
fn all_words(s: &str) -> Vec<String> { s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(stem).collect() }

/// What was said, in the stretches a name can be said in: a comma, "and", "or" or "with"
/// ends one. "Add lemon and salmon to my list" does not say "lemon salmon".
fn stretches(said: &str) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = vec![Vec::new()];
    for piece in said.split(|c: char| matches!(c, ',' | ';' | ':' | '.' | '?' | '!' | '(' | ')' | '\n')) {
        for w in piece.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
            if matches!(w.to_lowercase().as_str(), "and" | "or" | "with" | "plus" | "but" | "then") { out.push(Vec::new()); continue; }
            if carries(w) { out.last_mut().unwrap().push(stem(w)); }
        }
        out.push(Vec::new());
    }
    out.retain(|s| !s.is_empty());
    out
}

/// The one recipe the words name: its whole name as a phrase, or every word that carries
/// its name side by side, or at least two of them side by side ("the lemon salmon" is
/// "Lemon herb salmon"). Two recipes that fit equally well are no answer ("the soup" with a
/// lentil soup and a bean soup saved): the model is left to ask which.
pub fn find<'a>(recipes: &'a [Recipe], said: &str) -> Option<&'a Recipe> {
    let plain = |s: &str| all_words(s).join(" ");
    let said_plain = plain(said);
    if let Some(r) = recipes.iter().find(|r| plain(&r.name) == said_plain) { return Some(r); }
    // What was said, piece by piece between its commas and stops: a name is not said across one.
    let phrases: Vec<String> = said.split(|c: char| matches!(c, ',' | ';' | ':' | '.' | '?' | '!' | '(' | ')' | '\n')).map(|p| format!(" {} ", plain(p))).collect();
    let parts = stretches(said);
    // (the name as a phrase, every carrying word, how many words) for each recipe that fits.
    let mut fits: Vec<(&Recipe, (bool, bool, usize))> = recipes.iter().filter_map(|r| {
        let full = all_words(&r.name);
        if full.is_empty() { return None; }
        let name = format!(" {} ", full.join(" "));
        if phrases.iter().any(|p| p.contains(&name)) { return Some((r, (true, true, full.len()))); }
        let words = name_words(&r.name);
        if words.is_empty() { return None; }
        // The longest run of the name's words, each once, side by side in one stretch.
        let mut best = 0;
        for part in &parts {
            let mut run: Vec<&String> = Vec::new();
            for w in part {
                if words.contains(w) && !run.contains(&w) { run.push(w); best = best.max(run.len()); } else { run.clear(); if words.contains(w) { run.push(w); best = best.max(1); } }
            }
        }
        let whole = best == words.len();
        (whole || best >= 2).then_some((r, (false, whole, best)))
    }).collect();
    fits.sort_by(|a, b| b.1.cmp(&a.1));
    match fits.as_slice() {
        [] => None,
        [only] => Some(only.0),
        [first, second, ..] => if first.1 == second.1 { None } else { Some(first.0) },
    }
}

// ---- What the model is told ----

/// The newest saved recipes, by name.
fn names(recipes: &[Recipe]) -> String {
    let mut newest: Vec<&Recipe> = recipes.iter().collect();
    newest.sort_by(|a, b| b.id.cmp(&a.id));
    newest.iter().take(TOLD).map(|r| r.name.as_str()).collect::<Vec<_>>().join("; ")
}

/// A cloud model's line, with the kit's other lines; nothing when none is saved. The line
/// carries its own instruction, so a kitchen with no recipes costs the prompt no word.
pub fn line(recipes: &[Recipe]) -> Option<String> {
    if recipes.is_empty() { return None; }
    Some(format!("The user's saved recipes: {}. When they ask what to make, suggest one of these first if the kitchen has what it needs.", names(recipes)))
}

/// The line for the model that will read it. A cloud model: `line`, in every Kitchen
/// prompt. The phone's own model: the names and no more, and only when the message says
/// "recipe" or "recipes"; every other Kitchen prompt is what it was before recipes. Told
/// the names when asked what to make, with or without "suggest one first if the kitchen
/// has what it needs", that model said the kitchen held a saved recipe's ingredients when
/// it held none of them, and with the names in every prompt it read them out as the
/// kitchen's contents (reply bench, 2026-12-09: k01 6 of 9 replies, k02 9 of 9, r02 7 of 9,
/// then 5 of 9 with the names alone).
pub fn line_for(recipes: &[Recipe], message: &str, cloud: bool) -> Option<String> {
    if cloud { return line(recipes); }
    if recipes.is_empty() { return None; }
    let low = plain(message).to_lowercase();
    low.split(|c: char| !c.is_alphanumeric()).any(|w| w == "recipe" || w == "recipes").then(|| format!("The user's saved recipes: {}.", names(recipes)))
}

/// The text of the recipe a message names; it goes last of everything the kits say, just
/// before the question. `whole`: a cloud model gets all of it; the phone's own model gets
/// the first `NOTE_CHARS`, cut at a line, and is told where the rest is rather than left to
/// make it up. The person's own notes at the foot (`with_note`) go along past the cut, and
/// the model is told to say them, as it was told a dish's note until 2026-12-20
/// (meals::note_for): "I'm making chili again" gets "less paprika".
pub fn note_for(recipes: &[Recipe], message: &str, whole: bool) -> Option<String> {
    let r = find(recipes, message)?;
    let (body, notes) = split_notes(&r.text);
    let text = if whole || r.text.chars().count() <= NOTE_CHARS { r.text.clone() } else {
        let mut t = if body.chars().count() <= NOTE_CHARS { body.to_string() } else {
            let head: String = body.chars().take(NOTE_CHARS).collect();
            let cut = head.rfind('\n').filter(|i| *i > NOTE_CHARS / 2).unwrap_or(head.len());
            format!("{}\n(The rest is in the Kitchen window, under Recipes. Say so rather than guess it.)", head[..cut].trim_end())
        };
        for n in &notes { t.push('\n'); t.push_str(n); }
        t
    };
    let told = if notes.is_empty() { "" } else { " The lines at its end that start with \"Note:\" are what the user wrote down for the next time they make it: tell them." };
    Some(format!("The user's saved recipe \"{}\" is below. When they ask about it, go by it and keep its amounts.{}\n{}", r.name, told, text))
}

// ---- What the person says ----

fn plain(message: &str) -> String { message.trim().replace(['\u{2019}', '\u{2018}'], "'").replace(['\u{201c}', '\u{201d}'], "\"") }

const LEAD: &str = r"^\s*(?:hey,?\s+zynk[,.!]?\s+)?(?:ok(?:ay)?[,.]?\s+)?(?:and\s+|so\s+|now\s+)?(?:please\s+)?(?:(?:can|could|would|will)\s+you\s+(?:please\s+)?)?";
const VERB: &str = r"(?:save|keep|store|remember|add|put)";

/// Does the message name another place the app keeps things? Then it is not about recipes.
fn elsewhere(low: &str, with_kitchen: bool) -> bool {
    let word = |w: &str| low.split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
    ["document", "documents", "doc", "pdf", "file", "files", "folder", "memory", "memories", "todo", "grocery", "groceries", "shopping", "calendar", "reminder", "remind"].iter().any(|p| word(p)) || low.contains("to-do")
        || (with_kitchen && (["list", "freezer", "fridge", "cupboard", "kitchen", "mind", "log", "notes"].iter().any(|p| word(p)) || low.contains("spice rack")))
}

/// An order to keep a recipe, said or typed: "save that as a recipe", "save both recipes",
/// "keep the first recipe too". The app carries none of them out since 2026-12-20: a recipe
/// is kept with the Save recipe button under its reply, or typed in under Recipes. So the
/// app says so under the reply to such an order (NOT_KEPT), whatever the model wrote: a
/// model that answered "Saved" is how Matt's two recipes went missing (KI-170).
/// The verb's own object is the recipes, and nothing after them makes it another matter:
/// "add more garlic to the soup recipe" changes one, "keep the recipe simple" asks for a
/// plain one, "remember the soup recipe you gave me?" asks whether it is known.
pub fn save_meant(message: &str) -> bool {
    static RE: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(r"(?i){LEAD}(?P<verb>{VERB})\s+(?P<obj>[^.?!;:]*?)\brecipes?\b(?P<rest>[^.?!]*)")).unwrap());
    // "Add this to my recipes", "put that one in my recipe book": the thing, then the place.
    static INTO: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"(?i){LEAD}{VERB}\s+(?:that\s+one|this\s+one|that|this|it|them|both|those)\s+(?:to|in|into|under|among|with)\s+(?:my|the|our)\s+(?:saved\s+)?recipes?(?:\s+(?:book|list|section|box|collection|folder|file))?\s*[.!]*\s*$")).unwrap());
    let m = plain(message);
    if m.chars().count() > 160 || elsewhere(&m.to_lowercase(), false) { return false; }
    if INTO.is_match(&m) { return true; }
    let Some(c) = RE.captures(&m) else { return false };
    let words = |t: &str| t.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>();
    let (verb, obj, rest) = (c["verb"].to_lowercase(), words(&c["obj"]), words(&c["rest"]));
    if obj.len() > 8 || c["rest"].starts_with('\'') || rest.iter().any(|w| w == "list")
        || obj.iter().any(|w| matches!(w.as_str(), "to" | "in" | "into" | "on" | "onto" | "from" | "for" | "with" | "about" | "like" | "than" | "if" | "when" | "how" | "what" | "why" | "i" | "we" | "you" | "is" | "are" | "was" | "were" | "be"
            | "ingredient" | "ingredients" | "step" | "steps" | "amount" | "amounts")) { return false; }
    if matches!(verb.as_str(), "keep" | "remember") {
        if verb == "remember" && m.trim_end().ends_with('?') { return false; }
        let (next, second) = (rest.first().map_or("", String::as_str), rest.get(1).map_or("", String::as_str));
        return matches!(next, "" | "too" | "also" | "please" | "thanks" | "for" | "to" | "with" | "among" | "under" | "and" | "both" | "all" | "you" | "we" | "i" | "from")
            || (next == "in" && second != "mind") || (next == "as" && second == "well");
    }
    true
}

/// What the app adds under the reply to such an order. `already_said`: the reply names the
/// button itself, so the app adds nothing.
pub const NOT_KEPT: &str = "Nothing was saved just now. To keep a recipe, tap Save recipe under it.";
pub fn already_said(reply: &str) -> bool { reply.to_lowercase().contains("save recipe") }

// ---- Reading a reply ----

/// Does a reply read like a recipe? Amounts with their measures, cooking words, a time or
/// a heat, the headings recipes carry. Generous on purpose: it only chooses among the
/// replies the person may be pointing at, and what was saved is always named back.
pub fn looks_like_recipe(text: &str) -> bool {
    static AMOUNT: Lazy<Regex> = Lazy::new(|| Regex::new(
        r"(?:\d+(?:[.,/]\d+)?(?:\s+\d/\d)?|[½⅓⅔¼¾⅛⅜⅝⅞]|\b(?:half\s+a|a\s+half|a\s+few|a\s+couple\s+of|an|a|one|two|three|four|five|six|half))\s*-?\s*(?:cups?|tbsps?|tablespoons?|tsps?|teaspoons?|oz|ounces?|lbs?|pounds?|grams?|g|kg|kilograms?|ml|millilit(?:er|re)s?|lit(?:er|re)s?|cloves?|pinch(?:es)?|dash(?:es)?|cans?|sticks?|slices?|pieces?|handfuls?|bunch(?:es)?|sprigs?|inch(?:es)?|quarts?|pints?|packets?|packages?|fillets?|stalks?|knobs?|splash(?:es)?)\b").unwrap());
    // A line of a list that opens with a count: "2 eggs", "- 1 onion, diced". Not a numbered step ("1. Heat the oven").
    static COUNTED: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?m)^\s*(?:[-*•]\s*)?(?:\d+(?:[/]\d+)?|[½⅓⅔¼¾⅛])\s+[a-z]").unwrap());
    static TIMING: Lazy<Regex> = Lazy::new(|| Regex::new(
        r"\b\d+\s*(?:(?:-|–|to)\s*\d+\s*)?(?:minutes?|mins?|hours?|hrs?|seconds?)\b|\b\d{3}\s*(?:°|º|degrees)\s*[fc]?\b|\b\d{3}\s*[fc]\b").unwrap());
    const STRONG: &[&[&str]] = &[&["preheat", "preheated"], &["bake", "baked", "baking"], &["roast", "roasted", "roasting"], &["broil", "broiled"], &["grill", "grilled", "grilling"],
        &["fry", "fried", "frying"], &["saute", "sauté", "sauteed", "sautéed", "sauteing", "sautéing"], &["sear", "seared", "searing"], &["simmer", "simmered", "simmering"],
        &["boil", "boiled", "boiling"], &["steam", "steamed", "steaming"], &["whisk", "whisked", "whisking"], &["marinate", "marinated", "marinade"], &["chop", "chopped"],
        &["dice", "diced"], &["mince", "minced"], &["knead", "kneaded"], &["garnish", "garnished"], &["sprinkle", "sprinkled"], &["season", "seasoned", "seasoning"],
        &["stir", "stirred", "stirring"], &["melt", "melted"], &["drain", "drained"], &["brown", "browned"], &["drizzle", "drizzled"], &["braise", "braised"], &["toast", "toasted"], &["poach", "poached"]];
    const WEAK: &[&str] = &["add", "mix", "combine", "pour", "serve", "cover", "heat", "cook", "place", "toss", "slice", "blend", "flip", "coat", "rub", "chill", "spread", "rinse", "oven", "skillet", "saucepan", "pan", "pot", "bowl"];
    let t = text.trim();
    if t.chars().count() < 80 { return false; }
    let low = t.to_lowercase();
    let amounts = AMOUNT.find_iter(&low).count() + COUNTED.find_iter(&low).count();
    let timing = TIMING.is_match(&low);
    let heading = low.lines().any(|l| {
        let l = l.trim().trim_start_matches(|c: char| matches!(c, '#' | '*' | '_' | '-' | '•') || c.is_whitespace());
        ["ingredients", "instructions", "directions", "method", "steps", "preparation", "what you need", "you will need", "you'll need"].iter().any(|h| l.starts_with(h))
    });
    let words: std::collections::HashSet<&str> = low.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).collect();
    let strong = STRONG.iter().filter(|forms| forms.iter().any(|f| words.contains(f))).count();
    let weak = WEAK.iter().filter(|w| words.contains(*w)).count();
    let score = strong * 2 + weak;
    // Laid out as one: a list of what goes in, and numbered steps (Matt, 2026-12-20: a short
    // recipe named four things with one amount among them and gave no times, and the buttons
    // did not show under it). The cooking words still have to be there: a packing list with
    // numbered steps is not a recipe.
    static STEP: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?m)^\s*\d{1,2}[.)]\s+\S").unwrap());
    let listed = low.lines().filter(|l| { let l = l.trim_start(); l.starts_with("- ") || l.starts_with("* ") || l.starts_with("• ") }).count();
    let steps = STEP.find_iter(&low).count();
    (heading && (amounts >= 1 || score >= 3))
        || (amounts >= 2 && score >= 3)
        || (amounts >= 1 && timing && score >= 3)
        || (timing && strong >= 2 && score >= 4)
        || (listed >= 2 && steps >= 2 && score >= 3)
}

const SECTION_WORDS: &[&str] = &["ingredients", "instructions", "directions", "method", "steps", "notes", "tips", "preparation", "recipe", "serving", "to serve", "optional", "equipment", "what you need", "you will need", "you'll need", "nutrition"];

/// A candidate name made presentable: no markdown, no "Recipe:" in front, no bracket behind.
fn tidy_name(raw: &str) -> String {
    static LEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(?:recipe\s*(?::|-|–|for)\s*|here(?:'s| is)\s+)").unwrap());
    static BRACKET: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s*\([^)]*\)\s*$").unwrap());
    let t: String = raw.replace("**", "").replace("__", "").replace('`', "");
    let t = t.trim().trim_start_matches(|c: char| !c.is_alphanumeric()).trim_end_matches(|c: char| matches!(c, ':' | '.' | ',' | ';' | '*' | '_' | '#' | ' '));
    let t = LEADING.replace(t, "");
    let t = BRACKET.replace(&t, "");
    clean_name(&t)
}

fn good_name(name: &str) -> bool {
    let low = name.to_lowercase();
    let letters = name.chars().filter(|c| c.is_alphabetic()).count();
    (3..=NAME_MAX).contains(&name.chars().count()) && letters >= 3 && name.split_whitespace().count() <= 9
        && !SECTION_WORDS.iter().any(|s| low == *s || low.starts_with(&format!("{} ", s)) && low.split_whitespace().count() <= 2)
        && !low.ends_with('?')
}

/// Where a name caught from a sentence stops: "lentil soup that uses what you have".
fn cut_name(n: &str) -> &str {
    let low = n.to_lowercase();
    let stops = [" that ", " using ", " from what", " with what", " you ", " which ", " i ", " we ", " tonight", " today", " for dinner", " for lunch", " for breakfast", " for supper", " if ", " so ", " because ", ","];
    let cut = stops.iter().filter_map(|s| low.find(s)).min().unwrap_or(n.len());
    &n[..cut]
}

/// The name a reply gives its own recipe: its heading, or a line that is all bold, or
/// "recipe for X" in its opening words.
pub fn name_in_reply(text: &str) -> Option<String> {
    static FOR: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\brecipe\s+for\s+(?:an?\s+|the\s+|my\s+|some\s+|your\s+)?(?P<n>[^.:;!?\n]{3,70})").unwrap());
    static KIND: Lazy<Regex> = Lazy::new(|| Regex::new(
        r"(?i)\b(?:an?|my|the|this)\s+(?:(?:very\s+)?(?:simple|quick|easy|great|classic|basic|delicious|tasty|good|nice|hearty|light|healthy|favorite|favourite|solid|reliable)\s*,?\s+(?:and\s+)?)*(?P<n>[a-z][a-z' -]{2,48}?)\s+recipe\b").unwrap());
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).take(8).collect();
    for l in &lines {
        if l.starts_with('#') { let n = tidy_name(l.trim_start_matches('#')); if good_name(&n) { return Some(n); } }
    }
    for l in &lines {
        let bold = (l.starts_with("**") && l.trim_end_matches(':').ends_with("**") && l.matches("**").count() == 2)
            || (l.starts_with("__") && l.trim_end_matches(':').ends_with("__") && l.matches("__").count() == 2);
        if bold { let n = tidy_name(l); if good_name(&n) { return Some(n); } }
    }
    for l in lines.iter().take(2) {
        if let Some(c) = FOR.captures(l) { let n = tidy_name(cut_name(&c["n"])); if good_name(&n) { return Some(n); } }
        if let Some(c) = KIND.captures(l) { let n = tidy_name(&c["n"]); if good_name(&n) { return Some(n); } }
    }
    None
}

/// The name in a reply's first line when that line is a title and not a sentence: "Big-batch
/// ground beef chili — keto version, no beans:" is "Ground beef chili". It ends at the first
/// colon, bracket or dash, and a word that only says the batch is large is left off. The
/// last thing tried before a recipe is named for the day, and the dish for "I made it".
pub fn opening_name(text: &str) -> Option<String> {
    static BATCH: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(?:(?:big|large|double|triple)[- ]batch|batch)\s+").unwrap());
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    let line = line.trim_start_matches(|c: char| matches!(c, '#' | '*' | '_' | '`') || c.is_whitespace());
    if line.starts_with(['-', '•', '–']) || line.chars().next().map_or(true, |c| c.is_ascii_digit()) { return None; }
    let end = line.char_indices().find(|(i, c)| *i >= 3 && matches!(c, ':' | '(' | '—' | '–')).map(|(i, _)| i)
        .or_else(|| line.find(" - ")).unwrap_or(line.len());
    let head = &line[..end];
    // A title has no full stop inside it and is said in a few words; a sentence speaks to someone.
    if head.trim_end().ends_with(['.', '!', '?']) || head.contains(". ") { return None; }
    let low = format!(" {} ", head.to_lowercase());
    if [" here", " sure", " okay", " ok ", " you ", " your ", " i ", " i'", " we ", " let's ", " this ", " that ", " is ", " are ", " can ", " will ", " great ", " absolutely", " certainly", " of course"].iter().any(|w| low.contains(w)) { return None; }
    let n = tidy_name(head);
    let n = clean_name(&BATCH.replace(&n, ""));
    (good_name(&n) && n.split_whitespace().count() <= 7).then_some(n)
}

/// A reply that reads like a recipe, for the two buttons under it (Matt, 2026-12-19: after
/// a recipe "I should be able to click Save Recipe or something"; the Kitchen's questions
/// about a cooked dish were out of reach from the conversation).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ReplyRecipe {
    /// The dish, when the reply or the question before it names one: what "I made it" enters
    /// under Meals you made. None: the person types it there.
    pub dish: Option<String>,
}

/// Is this reply a recipe to offer the buttons under? `asked`: the person's message before
/// it. Not the app's own sentences, and not the answer to the Meal prep button, which is
/// two or three dishes to choose from.
pub fn reply_recipe(text: &str, asked: Option<&str>) -> Option<ReplyRecipe> {
    let body = tidy_text(text);
    if own_sentence(&body) || crate::documents::is_saved_note(&body) || asked.map_or(false, crate::prep::asked) || !looks_like_recipe(&body) { return None; }
    Some(ReplyRecipe { dish: dish_of(&body, asked) })
}

fn dish_of(body: &str, asked: Option<&str>) -> Option<String> {
    name_in_reply(body).or_else(|| asked.and_then(dish_asked_for)).or_else(|| opening_name(body))
}

/// The Save recipe button: this reply kept word for word. Returns the app's sentence about it.
pub async fn save_reply(pool: &SqlitePool, user_id: &str, text: &str, asked: Option<&str>) -> String {
    let body = tidy_text(text);
    if body.is_empty() { return NOTHING_TO_SAVE.to_string(); }
    let name = dish_of(&body, asked).unwrap_or_else(|| format!("Recipe of {}", chrono::Local::now().format("%B %-d")));
    let result = add(pool, user_id, &name, &body).await;
    match &result {
        Ok((_, How::Already)) => println!("[Kits] kitchen: Save recipe pressed; that recipe was saved already"),
        Ok((r, _)) => println!("[Kits] kitchen: Save recipe pressed; a reply kept as a recipe by the app ({} characters)", r.text.chars().count()),
        Err(e) => eprintln!("[Kits] kitchen: Save recipe pressed; could not keep the recipe ({})", e),
    }
    sentence_for(result)
}

/// The dish a message asked a recipe for: "what's a good recipe for lentil soup?", "how do
/// I make lentil soup", "give me a lentil soup recipe".
pub fn dish_asked_for(message: &str) -> Option<String> {
    static FOR: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\brecipe\s+for\s+(?:an?\s+|the\s+|my\s+|some\s+)?(?P<n>[^.:;!?\n]{3,70})").unwrap());
    static HOW: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\bhow\s+(?:do|can|should|would)\s+(?:i|we|you)\s+(?:make|cook|prepare|bake|roast|grill)\s+(?:an?\s+|the\s+|my\s+|some\s+)?(?P<n>[^.:;!?\n]{3,70})").unwrap());
    static KIND: Lazy<Regex> = Lazy::new(|| Regex::new(
        r"(?i)\b(?:an?|the|your|some|any)\s+(?:(?:good|simple|easy|quick|great|nice|favorite|favourite|best|decent)\s+)*(?P<n>[a-z][a-z' -]{2,48}?)\s+recipe\b").unwrap());
    let m = plain(message);
    for re in [&*FOR, &*HOW, &*KIND] {
        if let Some(c) = re.captures(&m) {
            // "the first one, beef and bean chili": the words that point are passed over for
            // the name after them.
            let whole = &c["n"];
            let named = match whole.split_once(',') { Some((head, tail)) if only_points(head) => without_article(tail), _ => whole };
            let n = tidy_name(cut_name(named));
            if good_name(&n) && !only_points(&n) { return Some(n); }
        }
    }
    None
}

fn without_article(s: &str) -> &str {
    let t = s.trim_start();
    for a in ["the ", "a ", "an ", "my ", "your "] {
        if t.len() > a.len() && t.is_char_boundary(a.len()) && t[..a.len()].eq_ignore_ascii_case(a) { return &t[a.len()..]; }
    }
    t
}

/// Words that point at a dish and do not name it: "the first one", "that one", "it" (Matt,
/// 2026-12-20: after the Kitchen's three meals he asked for "the recipe for the first one",
/// and the dish would have been entered as "First one").
fn only_points(name: &str) -> bool {
    static POINTS: Lazy<Regex> = Lazy::new(|| Regex::new(
        r"(?i)^(?:the\s+)?(?:(?:first|second|third|fourth|fifth|last|next|other|middle|same|former|latter|top|bottom|that|this|these|those|it|them|both|one)\b\s*)+(?:of\s+(?:them|those|these)\s*)?(?:ones?|dish(?:es)?|meals?|recipes?|options?|ideas?|suggestions?)?(?:[\s,]+(?:please|thanks|thank\s+you|then|now|instead|too))*$").unwrap());
    POINTS.is_match(name.trim().trim_end_matches(['.', '!', '?', ',']).trim())
}

// ---- The thread ----

/// One of this module's own sentences, as it writes them now or wrote them when it still
/// answered "save that as a recipe" and "what recipes do I have" itself (older threads hold those).
pub fn own_sentence(text: &str) -> bool {
    let t = text.trim();
    ["Saved as a recipe: ", "Saved as recipes: ", "That recipe is already saved", "That recipe was already saved", "Already saved: ", "Not saved: ", "Renamed: the recipe", "Your saved recipes: ", "You have one saved recipe: ", "You have no saved recipes", "I don't see a ", "I don't see an ", "No recipe was saved just now", "Nothing was saved just now"].iter().any(|s| t.starts_with(s))
}

// ---- The app's own answers ----

pub const WHERE: &str = "in your Kitchen, under Recipes";
/// No reply to keep: nothing is saved, and the app says so.
pub const NOTHING_TO_SAVE: &str = "I don't see a recipe in that reply, so nothing was saved.";

pub fn saved_sentence(name: &str) -> String { format!("Saved as a recipe: {}. It is {}.", name, WHERE) }

fn sentence_for(result: Result<(Recipe, How), String>) -> String {
    match result {
        Ok((r, How::New)) => saved_sentence(&r.name),
        Ok((r, How::Already)) => format!("That recipe is already saved, as {}. It is {}.", r.name, WHERE),
        Ok((r, How::NameTaken(wanted))) => format!("Saved as a recipe: {}. You already had one called {}, so this one has its own name. Both are {}.", r.name, wanted, WHERE),
        Err(e) => format!("Not saved: {}", e),
    }
}

/// Does the text open with its own name: a short first line that holds every word of it?
fn opens_with_name(text: &str, name: &str) -> bool {
    let head = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let (said, words) = (name_words(head), name_words(name));
    head.chars().count() <= 80 && !words.is_empty() && words.iter().all(|w| said.contains(w))
}

/// The saved text, read back as it is. The name goes above it unless the text opens with it.
pub fn shown(r: &Recipe) -> String {
    if opens_with_name(&r.text, &r.name) { r.text.clone() } else { format!("{}\n\n{}", r.name, r.text) }
}

// ---- Recipes the model writes out to be kept (a cloud model only) ----

#[cfg(test)]
mod tests {
    use super::*;

    const SOUP: &str = "## Hearty Lentil Soup\n\n**Ingredients**\n- 1 cup red lentils\n- 2 carrots, diced\n- 1 onion, chopped\n- 4 cups vegetable broth\n- 1 tsp cumin\n\n**Instructions**\n1. Heat a pot and cook the onion and carrots for 5 minutes.\n2. Add the lentils, broth and cumin. Simmer for 25 minutes.\n3. Season with salt and serve.";
    const SPOKEN: &str = "Rub the salmon with olive oil, salt and pepper. Roast it at 400 degrees for 12 to 15 minutes, then squeeze half a lemon over it and sprinkle with chopped dill.";
    const CHAT: &str = "You have eggs, cheddar and rice. An omelette or fried rice would both work tonight. Which sounds better?";

    #[test]
    fn a_reply_reads_like_a_recipe_or_does_not() {
        assert!(looks_like_recipe(SOUP));
        assert!(looks_like_recipe(SPOKEN), "a recipe said aloud has no list and no headings");
        assert!(looks_like_recipe("Mix 2 cups of flour with 1 tsp of salt and a cup of water. Knead for ten minutes, cover, and bake at 450 F until brown, about 30 minutes."));
        // Laid out as a recipe, with hardly an amount and no time (2026-12-20).
        assert!(looks_like_recipe("Cheese omelet\n\n- eggs\n- butter\n- cheddar\n- 2 tbsp milk\n\n1. Beat the eggs with the milk.\n2. Melt the butter in a pan.\n3. Pour in the eggs and cook until set.\n4. Fold in the cheddar.\n5. Serve warm."));
        assert!(looks_like_recipe("Bean chili\n\n* ground beef\n* canned beans\n* onion\n\n1) Brown the beef with the onion.\n2) Add the beans and simmer.\n3) Season and serve."));
        assert!(!looks_like_recipe("For the trip:\n\n- passport\n- tickets\n- charger\n\n1. Check in online the day before.\n2. Print the boarding pass.\n3. Leave for the airport by nine."), "a list and numbered steps with no cooking in them");
        assert!(!looks_like_recipe("Chicken and rice skillet: Brown the chicken thighs, then simmer them with rice, onions and stock.\n\nSpaghetti with meat sauce: Brown the ground beef with onions and garlic, add the canned tomatoes and serve over pasta.\n\nCheese omelet: Beat the eggs, cook them in butter and fold in the cheddar."), "three meals to choose from are not a recipe");
        assert!(!looks_like_recipe(CHAT));
        assert!(!looks_like_recipe("Added milk and eggs to your grocery list."));
        assert!(!looks_like_recipe("Logged: 2 eggs, 155 calories. Today so far: 1,240 of 2,000 calories, 80 g protein. You have 760 calories left for the day, and dinner is still to come."));
        assert!(!looks_like_recipe("Salmon is rich in omega-3 fats and protein. A 6 ounce fillet has about 350 calories, and two servings of fish a week is what most guidelines suggest for the heart."));
        assert!(!looks_like_recipe("Sure. What kind of soup do you feel like, and how much time do you have tonight? I can suggest something quick."));
    }

    /// The phone's own model is told the names only when the message speaks of recipes
    /// (2026-12-09: told them when asked what to make, it said the kitchen held a recipe's
    /// ingredients when it held none).
    #[test]
    fn the_phones_model_gets_the_names_only_when_the_message_speaks_of_recipes() {
        let all = vec![recipe(1, "Hearty Lentil Soup", SOUP), recipe(2, "Lemon herb salmon", SPOKEN), recipe(3, "Tomato basil pasta", "Boil 200 g of pasta.")];
        let names = "The user's saved recipes: Tomato basil pasta; Lemon herb salmon; Hearty Lentil Soup.";
        for m in ["which of my saved recipes is a fish dish?", "Which of my recipes can I make tonight?", "do I have a recipe with lentils?"] {
            assert_eq!(line_for(&all, m, false).as_deref(), Some(names), "{m}");
        }
        for m in ["What can I make tonight from what I have?", "what do I have in the kitchen right now?", "What's for dinner tonight?", "we're out of eggs", "how long does the lentil soup simmer?"] {
            assert_eq!(line_for(&all, m, false), None, "the prompt is as it was: {m}");
        }
        assert_eq!(line_for(&[], "which of my recipes is a fish dish?", false), None);
        // A cloud model gets the names every time, with the instruction.
        assert_eq!(line_for(&all, "we're out of eggs", true), line(&all));
        assert!(line(&all).unwrap().ends_with("suggest one of these first if the kitchen has what it needs."));
    }

    /// A sentence that asks for a recipe to be saved: the app carries none out (2026-12-20)
    /// and adds its own line under the reply, naming the button.
    #[test]
    fn an_order_to_save_a_recipe_is_known_so_the_app_can_name_the_button() {
        for m in ["save that as a recipe", "Save that as a recipe called Sunday chili.", "save the lentil soup recipe", "can you save this recipe for me?", "save both recipes", "Save the first recipe too.",
            "can you keep those two recipes for me?", "please save the soup and the bread recipes", "store all three recipes in my kitchen",
            "add both recipes to my kitchen", "remember both recipes", "keep the first recipe too", "save the recipes you gave me", "keep both recipes in my kitchen", "save the other recipe as well",
            "add this to my recipes", "put that one in my recipe book.", "Hey Zynk, save it to my recipes"] {
            assert!(save_meant(m), "{m}");
        }
        for m in ["how do I save a recipe?", "what's a good recipe for soup?", "write me a bread recipe and save it as a document", "save the recipe as a document",
            "add the recipe's ingredients to my grocery list", "I love that recipe", "save both of those", "show me the chili recipe", "what recipes do I have?",
            // The recipes are not what the verb acts on, or it is not an order to keep them.
            "add more garlic to the soup recipe", "put the salt in my bread recipe", "keep the recipe simple", "keep the recipe as it is", "keep that recipe in mind",
            "remember the lentil soup recipe you gave me?", "add the ingredients of both recipes to my list", "save the recipe's ingredients", "add this to my grocery list"] {
            assert!(!save_meant(m), "{m}");
        }
        // The app's line is left off when the reply names the button itself.
        assert!(already_said("I can't save recipes myself. Tap Save recipe under the reply.") && !already_said("Saved!"));
        assert!(NOT_KEPT.contains("Save recipe"));
    }

    /// What the app makes of a reply kept in a file, in yes and no only: RECIPE_FILE=<path>
    /// [RECIPE_ASKED=<the message before it>] cargo test what_the_app_makes_of_a_file -- --ignored --nocapture
    #[test]
    #[ignore]
    fn what_the_app_makes_of_a_file() {
        let Ok(path) = std::env::var("RECIPE_FILE") else { return };
        let text = std::fs::read_to_string(&path).unwrap();
        let asked = std::env::var("RECIPE_ASKED").ok();
        let r = reply_recipe(&text, asked.as_deref());
        println!("reads like a recipe: {} | buttons shown: {} | dish named: {} ({} words)", looks_like_recipe(&tidy_text(&text)), r.is_some(),
            r.as_ref().map_or(false, |r| r.dish.is_some()), r.as_ref().and_then(|r| r.dish.as_ref()).map_or(0, |d| d.split_whitespace().count()));
    }

    #[test]
    fn a_recipe_is_named_from_its_heading_or_from_what_was_asked() {
        assert_eq!(name_in_reply(SOUP).as_deref(), Some("Hearty Lentil Soup"));
        assert_eq!(name_in_reply("**Weeknight Lemon Salmon**\n\nIngredients:\n- 2 salmon fillets").as_deref(), Some("Weeknight Lemon Salmon"));
        assert_eq!(name_in_reply("### Recipe: Tomato Basil Pasta (serves 2)\n\n- 200 g pasta").as_deref(), Some("Tomato Basil Pasta"));
        assert_eq!(name_in_reply("Here's a simple recipe for mushroom barley stew that uses what you have:\n\n- 1 cup barley").as_deref(), Some("Mushroom barley stew"));
        assert_eq!(name_in_reply("Here is an easy garlic green bean recipe:\n- 1 lb green beans").as_deref(), Some("Garlic green bean"));
        assert_eq!(name_in_reply("**Ingredients**\n- 1 cup rice\n\n**Instructions**\n1. Boil the rice."), None, "a section heading is not a name");
        assert_eq!(name_in_reply(SPOKEN), None);
        assert_eq!(dish_asked_for("What's a good recipe for lentil soup?").as_deref(), Some("Lentil soup"));
        assert_eq!(dish_asked_for("Give me a recipe for chili.").as_deref(), Some("Chili"));
        assert_eq!(dish_asked_for("how do I make mushroom barley stew tonight").as_deref(), Some("Mushroom barley stew"));
        assert_eq!(dish_asked_for("give me an easy lemon salmon recipe").as_deref(), Some("Lemon salmon"));
        assert_eq!(dish_asked_for("what can I make tonight from what I have?"), None);
        // Words that point at a dish are not its name (2026-12-20); a name after them is.
        for m in ["Give me the recipe for the first one.", "give me the recipe for that one", "How do I make the second one?", "what's the recipe for the last one", "Give me the recipe for it", "how do I make that?", "the recipe for the other one please"] {
            assert_eq!(dish_asked_for(m), None, "{m}");
        }
        assert_eq!(dish_asked_for("Give me the recipe for the first one, beef and bean chili.").as_deref(), Some("Beef and bean chili"));
        assert_eq!(dish_asked_for("Give me the recipe for the second one, the cheese omelet").as_deref(), Some("Cheese omelet"));
        assert_eq!(dish_asked_for("give me a recipe for one-pan chicken").as_deref(), Some("One-pan chicken"));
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
    async fn a_recipe_is_kept_whole_changed_and_removed() {
        let pool = pool().await;
        assert!(list(&pool, "u").await.is_empty());
        assert!(add(&pool, "u", "Soup", "   ").await.is_err());
        assert!(add(&pool, "u", " ", SOUP).await.is_err());
        assert!(add(&pool, "u", "Soup", &"x".repeat(TEXT_MAX + 1)).await.is_err());
        let (soup, how) = add(&pool, "u", "  lentil   soup. ", &format!("{}\n\nSaved as a document: /home/someone/Documents/Zynkbot/Soup.md", SOUP)).await.unwrap();
        assert_eq!((soup.name.as_str(), how, soup.text.as_str()), ("Lentil soup", How::New, SOUP), "the text is the reply, without the app's own line under it");
        // The same text again is the same recipe; the same name on another text gets a number.
        let (again, how) = add(&pool, "u", "Another name", SOUP).await.unwrap();
        assert_eq!((again.id, how), (soup.id, How::Already));
        let (second, how) = add(&pool, "u", "LENTIL SOUP", SPOKEN).await.unwrap();
        assert_eq!((second.name.as_str(), how), ("LENTIL SOUP 2", How::NameTaken("LENTIL SOUP".into())));
        assert_eq!(list(&pool, "u").await.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), vec!["Lentil soup", "LENTIL SOUP 2"]);
        assert!(list(&pool, "someone else").await.is_empty());

        // Read back from the database: the title is the name, the content the recipe, and it is no memory.
        let row: (String, String, String, String) = sqlx::query_as("SELECT title, content, namespace, source_type FROM memories WHERE id = ?").bind(soup.id).fetch_one(&pool).await.unwrap();
        assert_eq!(row, ("Lentil soup".to_string(), SOUP.to_string(), "kitchen".to_string(), "kit".to_string()));
        assert!(!crate::kits::shown_as_memory(&row.2, Some(&row.3)));
        // A recipe is not a dish made, and a dish made is not a recipe.
        crate::meals::add(&pool, "u", "Lentil soup").await.unwrap();
        assert_eq!(crate::meals::list(&pool, "u").await.len(), 1);
        assert_eq!(list(&pool, "u").await.len(), 2);

        let renamed = set(&pool, second.id, Some("weeknight salmon"), None).await.unwrap();
        assert_eq!((renamed.name.as_str(), renamed.text.as_str()), ("Weeknight salmon", SPOKEN));
        assert!(set(&pool, second.id, Some("lentil soup"), None).await.is_err(), "another recipe has that name");
        assert!(set(&pool, second.id, None, Some("  ")).await.is_err());
        let changed = set(&pool, second.id, None, Some("Roast the salmon at 400 degrees for 12 minutes.")).await.unwrap();
        assert_eq!(list(&pool, "u").await.into_iter().find(|r| r.id == second.id).unwrap(), changed);

        forget(&pool, soup.id).await.unwrap();
        assert!(forget(&pool, soup.id).await.is_err());
        assert_eq!(list(&pool, "u").await.len(), 1);
        // "Forget everything from this kit" takes the recipes too.
        assert_eq!(crate::kits::forget(&pool, "u", "kitchen").await.unwrap(), 2);
        assert!(list(&pool, "u").await.is_empty());
    }

    fn recipe(id: i32, name: &str, text: &str) -> Recipe { Recipe { id, name: name.into(), text: text.into(), saved: "2026-12-09".into() } }

    /// Matt, 2026-12-20: a recipe is saved "either as you liked it the way it was or with a
    /// note on what to do differently". The note is the recipe's last line.
    #[tokio::test]
    async fn a_note_becomes_the_last_line_of_the_recipe_and_is_told_with_it() {
        assert_eq!(with_note("Chili\n\n1. Brown the beef.\n", "  less   paprika "), "Chili\n\n1. Brown the beef.\n\nNote: less paprika.");
        let once = with_note("Chili\n1. Brown the beef.", "Less paprika!");
        assert_eq!(once, "Chili\n1. Brown the beef.\n\nNote: Less paprika!");
        assert_eq!(with_note(&once, "Less paprika!"), once, "the same note twice is one line");
        assert_eq!(with_note(&once, "more beans"), "Chili\n1. Brown the beef.\n\nNote: Less paprika!\nNote: more beans.");
        assert_eq!(with_note(&once, "   "), once);
        assert_eq!(split_notes("Note: only this"), ("Note: only this", vec![]), "a text of one line is all recipe");
        let pool = pool().await;
        let (r, _) = add(&pool, "u", "Chili", "Ingredients\n- 1 lb ground beef\n\nSteps\n1. Brown the beef.").await.unwrap();
        let noted = add_note(&pool, r.id, "less paprika").await.unwrap();
        assert!(noted.text.ends_with("1. Brown the beef.\n\nNote: less paprika."), "{}", noted.text);
        assert_eq!(list(&pool, "u").await[0].text, noted.text, "read back from the database");
        assert_eq!(add_note(&pool, r.id, "less paprika").await.unwrap().text, noted.text);
        assert!(add_note(&pool, 999_999, "x").await.is_err());
        // The model is given the recipe when the dish is named, and told to say the note.
        let told = note_for(&[noted.clone()], "I'm making chili again tonight", true).unwrap();
        assert!(told.contains("tell them") && told.ends_with("Note: less paprika."), "{told}");
        assert!(!note_for(&[r.clone()], "I'm making chili again tonight", true).unwrap().contains("tell them"));
        // A long recipe is cut for the phone's own model, and the note still goes along, once.
        let long = Recipe { text: format!("{}\n\nNote: less paprika.\nNote: more beans.", "1. Stir and wait a while longer.\n".repeat(80).trim_end()), ..noted.clone() };
        let cut = note_for(&[long.clone()], "the chili recipe", false).unwrap();
        assert!(cut.contains("(The rest is in the Kitchen window") && cut.ends_with("Note: less paprika.\nNote: more beans."), "{cut}");
        assert_eq!(cut.matches("Note: less paprika.").count(), 1);
        assert!(cut.chars().count() < NOTE_CHARS + 500, "{}", cut.chars().count());
        // A recipe that is short without its notes is not cut, and says nothing of a rest.
        let edge = Recipe { text: format!("{}\n\nNote: {}.", "x".repeat(NOTE_CHARS - 20), "y".repeat(60)), ..noted };
        let whole = note_for(&[edge.clone()], "the chili recipe", false).unwrap();
        assert!(!whole.contains("The rest is") && whole.ends_with(&format!("Note: {}.", "y".repeat(60))));
    }

    #[test]
    fn the_model_is_told_the_names_and_the_text_of_the_one_named() {
        assert_eq!(line(&[]), None);
        let all = [recipe(1, "Lentil soup", SOUP), recipe(2, "Lemon herb salmon", SPOKEN), recipe(3, "Bean soup", "Soak 1 cup of beans, then simmer for 2 hours.")];
        assert_eq!(line(&all).unwrap(), "The user's saved recipes: Bean soup; Lemon herb salmon; Lentil soup. When they ask what to make, suggest one of these first if the kitchen has what it needs.");
        let many: Vec<Recipe> = (1..=20).map(|i| recipe(i, &format!("dish {}", i), "x")).collect();
        let told = line(&many).unwrap();
        assert!(told.contains("dish 20;") && told.contains("dish 9.") && !told.contains("dish 8"), "{told}");

        assert_eq!(find(&all, "lentil soup").map(|r| r.id), Some(1));
        assert_eq!(find(&all, "the lentil soup").map(|r| r.id), Some(1));
        assert_eq!(find(&all, "I'm making the lemon salmon again tonight").map(|r| r.id), Some(2), "two of its three words, side by side");
        assert_eq!(find(&all, "add lemon and salmon to my grocery list"), None, "two things, not the dish");
        assert_eq!(find(&all, "add lentils, soup stock and bread to my list"), None);
        assert_eq!(find(&all, "I had the lentil soup for lunch").map(|r| r.id), Some(1));
        let named = [recipe(1, "Lentil soup", "x"), recipe(2, "Hearty lentil soup", "x"), recipe(3, "Chicken and rice soup", "x"), recipe(4, "Rice soup", "x"), recipe(5, "Sunday soup", "x"), recipe(6, "Sunday soup 2", "x")];
        assert_eq!(find(&named, "the lentil soup").map(|r| r.id), Some(1));
        assert_eq!(find(&named, "the hearty lentil soup").map(|r| r.id), Some(2));
        assert_eq!(find(&named, "show me the chicken and rice soup").map(|r| r.id), Some(3), "its whole name as a phrase comes before a shorter name inside it");
        assert_eq!(find(&named, "rice soup tonight").map(|r| r.id), Some(4));
        assert_eq!(find(&named, "sunday soup").map(|r| r.id), Some(5));
        assert_eq!(find(&named, "sunday soup 2").map(|r| r.id), Some(6));
        assert_eq!(find(&all, "soup"), None, "two soups: no telling which");
        assert_eq!(find(&all, "what goes well with salmon?"), None, "one word of three is not the recipe");
        assert_eq!(find(&all, "beef stew"), None);
        assert_eq!(find(&[recipe(1, "Chili", "x")], "making chili tonight").map(|r| r.id), Some(1));
        let baked = [recipe(1, "Oatmeal cookies", "x"), recipe(2, "Stuffed tomatoes", "x")];
        assert_eq!(find(&baked, "the oatmeal cookie recipe").map(|r| r.id), Some(1));
        assert_eq!(find(&baked, "stuffed tomato").map(|r| r.id), Some(2));

        assert_eq!(note_for(&all, "what can I make tonight?", true), None);
        let note = note_for(&all, "how long does the lentil soup simmer?", true).unwrap();
        assert!(note.starts_with("The user's saved recipe \"Lentil soup\" is below. When they ask about it, go by it and keep its amounts.\n## Hearty Lentil Soup") && note.ends_with("Season with salt and serve."));
        // The phone's own model gets the start of a long one, and is told there is more.
        let long = recipe(4, "Long stew", &(0..80).map(|i| format!("Step {}: stir the pot and wait five minutes.", i)).collect::<Vec<_>>().join("\n"));
        let cut = note_for(&[long.clone()], "the long stew", false).unwrap();
        assert!(cut.chars().count() < NOTE_CHARS + 260 && cut.ends_with("(The rest is in the Kitchen window, under Recipes. Say so rather than guess it.)") && cut.contains("Step 10:") && !cut.contains("Step 79:"), "{}", cut.chars().count());
        assert!(note_for(&[long], "the long stew", true).unwrap().contains("Step 79:"));
        assert_eq!(note_for(&all, "the lentil soup", false), note_for(&all, "the lentil soup", true), "a short recipe goes whole to either");

        assert_eq!(shown(&all[0]), SOUP, "the text opens with its name");
        assert_eq!(shown(&all[1]), format!("Lemon herb salmon\n\n{}", SPOKEN));
    }

    /// The reply Matt got from Meal prep on 2026-12-19 opened with a title line that is no
    /// heading; "I made it" needs the dish, and a saved recipe a better name than the day.
    const BATCH: &str = "Big-batch ground beef chili — keto version, no beans:\n\n**Ingredients (makes ~8 portions):**\n- 3 lb ground beef\n- 2 onions, diced\n- 2 cans (28 oz) crushed tomatoes\n\n**Steps:**\n1. Brown the beef in a large pot.\n2. Add the onion and cook until soft.\n3. Simmer 45 minutes, stirring now and then.\n\nAdded onion to your grocery list.";

    #[test]
    fn a_title_in_the_first_line_is_a_name_and_a_sentence_is_not() {
        assert_eq!(opening_name(BATCH).as_deref(), Some("Ground beef chili"));
        assert_eq!(opening_name("Chili recipe (large batch, 10 portions):\n- 3 lb beef").as_deref(), Some("Chili recipe"));
        assert_eq!(opening_name("Sheet-pan sausage and peppers\n\nIngredients\n- 6 sausages").as_deref(), Some("Sheet-pan sausage and peppers"));
        assert_eq!(opening_name("Lemon chicken - serves four\n- 4 thighs").as_deref(), Some("Lemon chicken"));
        for no in [SPOKEN, CHAT, "Here's a simple one for tonight:\n- 2 eggs", "Sure, this is easy:\n- 2 eggs", "- 2 eggs\n- 1 cup milk", "1. Heat the oven", "Ingredients:\n- 2 eggs", "",
            "You can make a stir-fry with the beef and the frozen vegetables:\n- 1 lb beef"] {
            assert_eq!(opening_name(no), None, "{no}");
        }
        // The heading and the question still come first; the title is the last thing before the day.
        assert_eq!(dish_of(SOUP, None).as_deref(), Some("Hearty Lentil Soup"));
        assert_eq!(dish_of(SPOKEN, Some("how do I make lemon salmon")).as_deref(), Some("Lemon salmon"));
        assert_eq!(dish_of(SPOKEN, Some("what can I make tonight?")), None);
        assert_eq!(dish_of(BATCH, Some("The chili.")).as_deref(), Some("Ground beef chili"));
    }

    #[test]
    fn the_buttons_are_offered_under_a_recipe_and_under_nothing_else() {
        assert_eq!(reply_recipe(BATCH, Some("The chili.")), Some(ReplyRecipe { dish: Some("Ground beef chili".into()) }));
        assert_eq!(reply_recipe(SOUP, Some("What's a good recipe for lentil soup?")), Some(ReplyRecipe { dish: Some("Hearty Lentil Soup".into()) }));
        // A recipe with no name anywhere: offered, and the dish is typed by the person.
        assert_eq!(reply_recipe(SPOKEN, Some("what can I make tonight?")), Some(ReplyRecipe { dish: None }));
        assert_eq!(reply_recipe(CHAT, Some("what can I make tonight?")), None);
        assert_eq!(reply_recipe(&saved_sentence("Hearty Lentil Soup"), Some("save that as a recipe")), None);
        // The answer to the Meal prep button is dishes to choose from, however it reads.
        assert_eq!(reply_recipe(SOUP, Some(crate::prep::ASK)), None);
        assert_eq!(reply_recipe("", None), None);
    }

    #[tokio::test]
    async fn save_recipe_keeps_the_reply_word_for_word_under_its_dish_and_once() {
        let pool = pool().await;
        assert_eq!(save_reply(&pool, "u", BATCH, Some("The chili.")).await, "Saved as a recipe: Ground beef chili. It is in your Kitchen, under Recipes.");
        let all = list(&pool, "u").await;
        assert_eq!(all.len(), 1);
        assert!(all[0].text.starts_with("Big-batch ground beef chili") && all[0].text.contains("- 2 cans (28 oz) crushed tomatoes"), "{}", all[0].text);
        assert_eq!(save_reply(&pool, "u", BATCH, Some("The chili.")).await, "That recipe is already saved, as Ground beef chili. It is in your Kitchen, under Recipes.");
        assert_eq!(list(&pool, "u").await.len(), 1);
        // No name anywhere: the day, as "save that as a recipe" does.
        assert_eq!(save_reply(&pool, "u", SPOKEN, None).await, format!("Saved as a recipe: Recipe of {}. It is in your Kitchen, under Recipes.", chrono::Local::now().format("%B %-d")));
        assert_eq!(save_reply(&pool, "u", "  ", None).await, NOTHING_TO_SAVE);
    }

    /// Seen in a test copy on 2026-12-09: a recipe kept by "save that as a recipe" was written
    /// out again by a cloud model for "save both recipes", without its heading line, and was
    /// kept twice. The same words and amounts are the same recipe, whatever the markup.
    #[tokio::test]
    async fn a_recipe_written_out_again_without_its_heading_is_the_one_already_kept() {
        let pool = pool().await;
        let kept = "## Hearty Lentil Soup\n\nServes 4.\n\n**Ingredients**\n- 1 cup red lentils\n- 4 cups vegetable broth\n\n**Steps**\n1. Simmer for 25 minutes.";
        let (first, how) = add(&pool, "u", "Hearty Lentil Soup", kept).await.unwrap();
        assert_eq!(how, How::New);
        let again = "Serves 4.\n\nIngredients\n- 1 cup red lentils\n- 4 cups vegetable broth\n\nSteps\n1. Simmer for 25 minutes.";
        let (same, how) = add(&pool, "u", "Hearty Lentil Soup", again).await.unwrap();
        assert_eq!((how, same.id), (How::Already, first.id));
        assert_eq!(list(&pool, "u").await.len(), 1);
        // Another amount is another recipe: it is kept beside the first, never over it.
        let (other, how) = add(&pool, "u", "Hearty Lentil Soup", &again.replace("1 cup", "2 cups")).await.unwrap();
        assert_eq!(how, How::NameTaken("Hearty Lentil Soup".into()));
        assert_eq!(other.name, "Hearty Lentil Soup 2");
        assert_eq!(kernel("Soup", "Soup"), "soup", "a text that is only its name is not emptied");
    }

}
