//! The Kitchen kit's recipes (Matt, 2026-12-09: "we need a recipe section for the kitchen. I
//! just made a meal ... out of what's available in the kitchen, and if it's good, I'd like to
//! be able to save it as a recipe."). The same day, far down a long thread, he asked for two
//! recipes to be saved; the model said they were, and nothing was kept (KI-170).
//!
//! A recipe is a name and a text, kept whole. The ways in:
//! - "save that as a recipe", typed or spoken: the app takes the newest reply in the thread
//!   that reads like a recipe, as the database holds it, keeps it word for word and answers
//!   itself, with no model call (`save_asked`, `answer`). It says saved only after the row
//!   is written, and says so plainly when it finds no recipe to save.
//! - looser asking ("save both recipes") goes to the model. A cloud model is given a block
//!   form (`BLOCK_FORM`); the app keeps what stands between the two marker lines
//!   (`take_blocks`) and says what was kept. The model is never the one to say it.
//! - the Recipes section of the Kitchen window: add one by pasting or typing, change it,
//!   remove it.
//!
//! And the ways out: the model is told the names with the kit's other lines (`line`) and the
//! text of the one a message names (`note_for`); "show me the lentil soup recipe" is answered
//! by the app with the saved text itself, so no amount is ever reworded (`show_asked`).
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
/// How many replies back "that" may point when no dish is named.
const RECENT: usize = 10;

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
/// before the question, where the dish's note goes (meals::note_for). `whole`: a cloud
/// model gets all of it; the phone's own model gets the first `NOTE_CHARS`, cut at a line,
/// and is told where the rest is rather than left to make it up.
pub fn note_for(recipes: &[Recipe], message: &str, whole: bool) -> Option<String> {
    let r = find(recipes, message)?;
    let text = if whole || r.text.chars().count() <= NOTE_CHARS { r.text.clone() } else {
        let head: String = r.text.chars().take(NOTE_CHARS).collect();
        let cut = head.rfind('\n').filter(|i| *i > NOTE_CHARS / 2).unwrap_or(head.len());
        format!("{}\n(The rest is in the Kitchen window, under Recipes. Say so rather than guess it.)", head[..cut].trim_end())
    };
    Some(format!("The user's saved recipe \"{}\" is below. When they ask about it, go by it and keep its amounts.\n{}", r.name, text))
}

// ---- What the person says ----

fn plain(message: &str) -> String { message.trim().replace(['\u{2019}', '\u{2018}'], "'").replace(['\u{201c}', '\u{201d}'], "\"") }

const LEAD: &str = r"^\s*(?:hey,?\s+zynk[,.!]?\s+)?(?:ok(?:ay)?[,.]?\s+)?(?:and\s+|so\s+|now\s+)?(?:please\s+)?(?:(?:can|could|would|will)\s+you\s+(?:please\s+)?)?";
const VERB: &str = r"(?:save|keep|store|remember|add|put)";
const TAIL: &str = r"(?:\s+for\s+(?:me|us|later|next\s+time))?(?:,?\s*(?:please|thanks|thank\s+you))?\s*[.!?]*\s*$";
const BOOK: &str = r"(?:recipes?(?:\s+(?:book|list|section|box|collection|folder|file))?)";
const INTO: &str = r"(?:as|to|in|into|with|among|under|on)";
const NAMED: &str = r"(?:called|named|titled|and\s+call\s+it|call\s+it|and\s+name\s+it|name\s+it)";
const THAT: &str = r"(?:that\s+one|this\s+one|that|this|it|the\s+(?:last|previous)\s+(?:one|reply|answer)|your\s+(?:last\s+|previous\s+)?(?:reply|answer))";

/// What "save that as a recipe" asks for.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SaveAsk {
    /// The name the person gave it ("... called Sunday soup").
    pub name: Option<String>,
    /// The dish they pointed at ("save the lentil soup recipe"): which reply, and its name
    /// when the reply has no heading of its own.
    pub dish: Option<String>,
}

/// "Sunday", "Sunday dinner", "the weekend": a day, not a dish.
fn a_day(low: &str) -> bool {
    let d = low.trim_end_matches(" night").trim_end_matches(" dinner").trim_end_matches(" lunch").trim_end_matches(" supper").trim_end_matches(" brunch");
    matches!(d, "sunday" | "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "the weekend" | "weekend")
}

/// A word after "as"/"for" that is no name: "save that as a recipe for me".
fn no_name(n: &str) -> bool {
    matches!(n.to_lowercase().as_str(), "me" | "us" | "later" | "next time" | "now" | "well" | "too" | "please" | "a recipe" | "recipe" | "it")
}

/// Is the whole message the request to keep one recipe that is already in the thread?
/// "Save that as a recipe", "keep this recipe", "add that to my recipes", "save that recipe
/// as Sunday soup", "save that as a recipe called Sunday soup", "save the lentil soup
/// recipe", "save the recipe for lentil soup". None for anything else, and for more than
/// one ("save both recipes", "save the first recipe"): which ones is the model's to read.
pub fn save_asked(message: &str) -> Option<SaveAsk> {
    static POINTED: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"(?i){LEAD}{VERB}\s+{THAT}\s+{INTO}\s+(?:a\s+|an\s+|the\s+|my\s+|our\s+)?(?:new\s+|saved\s+|kitchen\s+)?{BOOK}(?:\s+(?:in|to)\s+(?:the|my|our)\s+kitchen)?(?:,?\s+(?P<how>{NAMED}|as|for)\s+(?P<name>.+?))?{TAIL}")).unwrap());
    static AS_MY: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"(?i){LEAD}{VERB}\s+{THAT}\s+as\s+(?:my|our|the|a|an)\s+(?P<name>.+?)\s+recipe{TAIL}")).unwrap());
    static THAT_RECIPE: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"(?i){LEAD}{VERB}\s+(?:that\s+last|the\s+last|the\s+previous|that|this|the|your)\s+recipe(?:\s+(?:too|as\s+well))?(?:\s+{INTO}\s+(?:the\s+|my\s+|our\s+)?(?:{BOOK}|kitchen))?(?:,?\s+(?:{NAMED}|as)\s+(?P<name>.+?))?{TAIL}")).unwrap());
    static RECIPE_FOR: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"(?i){LEAD}{VERB}\s+(?:that|this|the|your|my|our)\s+recipe\s+for\s+(?:the\s+|that\s+|your\s+|my\s+|our\s+)?(?P<dish>.+?)(?:\s+{INTO}\s+(?:the\s+|my\s+|our\s+)?(?:{BOOK}|kitchen))?(?:,?\s+(?:{NAMED}|as)\s+(?P<name>.+?))?{TAIL}")).unwrap());
    static DISH_RECIPE: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"(?i){LEAD}{VERB}\s+(?:that|this|the|your|my|our)\s+(?P<dish>.+?)\s+recipe(?:\s+(?:too|as\s+well))?(?:\s+{INTO}\s+(?:the\s+|my\s+|our\s+)?(?:{BOOK}|kitchen))?(?:,?\s+(?:{NAMED}|as)\s+(?P<name>.+?))?{TAIL}")).unwrap());
    static REMEMBER: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(r"(?i){LEAD}remember\b")).unwrap());
    let m = plain(message);
    // "Save the recipe as a document", "add the recipe to my grocery list": another place's.
    if m.chars().count() > 160 || elsewhere(&m.to_lowercase(), false) { return None; }
    let name_of = |c: &regex::Captures| c.name("name").map(|n| clean_name(n.as_str())).filter(|n| named_enough(n) && !no_name(n))
        // "... as a recipe for the weekend", "for when the kids visit": whom or when it is for, not its name.
        .filter(|n| {
            if c.name("how").map_or(true, |h| !h.as_str().eq_ignore_ascii_case("for")) { return true; }
            let low = n.to_lowercase();
            let first = low.split_whitespace().next().unwrap_or("");
            !matches!(first, "the" | "when" | "my" | "our" | "a" | "an" | "tonight" | "tomorrow" | "this" | "next" | "dinner" | "lunch" | "breakfast" | "supper" | "some" | "any" | "another") && !a_day(&low)
        });
    for re in [&*POINTED, &*AS_MY, &*THAT_RECIPE] {
        if let Some(c) = re.captures(&m) { return Some(SaveAsk { name: name_of(&c), dish: None }); }
    }
    for re in [&*RECIPE_FOR, &*DISH_RECIPE] {
        let Some(c) = re.captures(&m) else { continue };
        let dish = c.name("dish").map(|d| d.as_str().split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()).unwrap_or_default();
        let dish = dish.trim_matches(|ch: char| !ch.is_alphanumeric()).to_string();
        // "The whole recipe", "the last recipe": the one just given.
        if matches!(dish.as_str(), "last" | "previous" | "whole" | "entire" | "full" | "complete" | "above" | "same" | "exact") { return Some(SaveAsk { name: name_of(&c), dish: None }); }
        let first = dish.split_whitespace().next().unwrap_or("");
        // "Save the recipe for tomorrow", "... for us to try on Sunday": whom or when it is
        // for, not a dish. The one just given.
        if std::ptr::eq(re, &*RECIPE_FOR) && (a_day(&dish) || matches!(first, "me" | "us" | "later" | "tomorrow" | "tonight" | "when" | "next" | "another" | "this")) {
            return Some(SaveAsk { name: None, dish: None });
        }
        // One of several, counted or compared: the app cannot tell which.
        if matches!(first, "first" | "second" | "third" | "other" | "both" | "two" | "three" | "all" | "earlier" | "original" | "older" | "old" | "new" | "newer" | "next" | "those" | "these" | "last" | "previous") { return None; }
        if dish.chars().filter(|ch| ch.is_alphabetic()).count() < 3 || dish.split_whitespace().count() > 6 { return None; }
        // "Add the eggs to the pancake recipe" changes a recipe; it does not ask to keep one.
        if dish.split_whitespace().any(|w| matches!(w, "to" | "into" | "in" | "on" | "from" | "onto")) { return None; }
        // "Remember the lentil soup recipe?" asks whether it is known: the model's, which is handed a saved one.
        if REMEMBER.is_match(&m) && m.trim_end().ends_with('?') { return None; }
        return Some(SaveAsk { name: name_of(&c), dish: Some(dish) });
    }
    None
}

/// "Call it Sunday soup", "rename it to Sunday soup": a new name for the recipe the app has
/// just said it saved. The caller checks that it has.
pub fn rename_asked(message: &str) -> Option<String> {
    static RE: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"(?i){LEAD}(?:call|name|rename)\s+(?:that\s+one|that\s+recipe|the\s+recipe|it|that|this)\s+(?:to\s+|as\s+)?(?P<name>.+?){TAIL}")).unwrap());
    let m = plain(message);
    if m.chars().count() > 120 { return None; }
    let name = clean_name(RE.captures(&m)?.name("name")?.as_str());
    let low = name.to_lowercase();
    if !named_enough(&name) || no_name(&name) || matches!(low.as_str(), "a day" | "a night" | "quits" | "even" | "off" | "whatever" | "anything" | "whatever you want" | "what you want" | "something else") { return None; }
    Some(name)
}

/// "Show me the lentil soup recipe", "read me my recipe for lentil soup", "what's the recipe
/// for lentil soup again": the words that name it. None when a new one is asked for ("give
/// me a lentil soup recipe"); whether such a recipe is saved is the caller's to check.
pub fn show_asked(message: &str) -> Option<String> {
    const SHOW: &str = r"(?:show|read|open|display|pull\s+up|bring\s+up|give|get|find|print|tell)\s+(?:me\s+|us\s+)?(?:up\s+)?";
    const WHAT: &str = r"^\s*(?:hey,?\s+zynk[,.!]?\s+)?what(?:'s|\s+is|\s+was)\s+";
    static FOR_SHOW: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"(?i){LEAD}{SHOW}(?:(?P<art>the|my|our|that|your|an|a|another|some)\s+)?(?:saved\s+)?recipe\s+for\s+(?:the\s+|my\s+|our\s+|that\s+)?(?P<n>.+?)(?:\s+again)?{TAIL}")).unwrap());
    static NAMED_SHOW: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"(?i){LEAD}{SHOW}(?:(?P<art>the|my|our|that|your|an|a|another|some)\s+)?(?:saved\s+)?(?P<n>.+?)\s+recipe(?:\s+again)?{TAIL}")).unwrap());
    static FOR_WHAT: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"(?i){WHAT}(?P<art>the|my|our|that)\s+(?:saved\s+)?recipe\s+for\s+(?:the\s+|my\s+|our\s+|that\s+)?(?P<n>.+?)(?:\s+again)?{TAIL}")).unwrap());
    static NAMED_WHAT: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"(?i){WHAT}(?P<art>the|my|our|that)\s+(?:saved\s+)?(?P<n>.+?)\s+recipe(?:\s+again)?{TAIL}")).unwrap());
    let m = plain(message);
    if m.chars().count() > 160 { return None; }
    for re in [&*FOR_SHOW, &*NAMED_SHOW, &*FOR_WHAT, &*NAMED_WHAT] {
        let Some(c) = re.captures(&m) else { continue };
        if matches!(c.name("art").map(|a| a.as_str().to_lowercase()).as_deref(), Some("a" | "an" | "another" | "some")) { return None; }
        let n = c.name("n")?.as_str().trim().to_string();
        let first = n.split_whitespace().next().unwrap_or("").to_lowercase();
        if matches!(first.as_str(), "a" | "an" | "new" | "different" | "another" | "good" | "better" | "quick" | "easy" | "simple" | "healthy" | "great" | "some") { return None; }
        return Some(n);
    }
    None
}

/// "Show me my recipes", "what recipes do I have", "list my saved recipes".
pub fn list_asked(message: &str) -> bool {
    const HEY: &str = r"^\s*(?:hey,?\s+zynk[,.!]?\s+)?";
    static FORMS: Lazy<Vec<Regex>> = Lazy::new(|| vec![
        Regex::new(&format!(r"(?i){LEAD}(?:show|list|read|tell|give|display)\s+(?:me\s+|us\s+)?(?:all\s+(?:of\s+)?)?(?:(?:my|our)\s+(?:saved\s+|kitchen\s+)?|(?:the\s+)?saved\s+)recipes{TAIL}")).unwrap(),
        Regex::new(&format!(r"(?i){HEY}(?:what|which)\s+(?:saved\s+)?recipes\s+(?:do|have)\s+(?:i|we)\s+(?:have\s+saved|have|got|saved|kept)(?:\s+saved)?{TAIL}")).unwrap(),
        Regex::new(&format!(r"(?i){HEY}what(?:'s|\s+is|\s+are)\s+(?:in\s+)?(?:my|our)\s+(?:saved\s+)?recipes?(?:\s+(?:book|list|section|box|collection))?{TAIL}")).unwrap(),
        Regex::new(&format!(r"(?i){HEY}(?:do|have)\s+(?:i|we)\s+(?:have|got)\s+any\s+(?:saved\s+)?recipes(?:\s+saved)?{TAIL}")).unwrap(),
    ]);
    let m = plain(message);
    m.chars().count() <= 120 && FORMS.iter().any(|re| re.is_match(&m))
}

/// Does the message name another place the app keeps things? Then it is not about recipes.
fn elsewhere(low: &str, with_kitchen: bool) -> bool {
    let word = |w: &str| low.split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
    ["document", "documents", "doc", "pdf", "file", "files", "folder", "memory", "memories", "todo", "grocery", "groceries", "shopping", "calendar", "reminder", "remind"].iter().any(|p| word(p)) || low.contains("to-do")
        || (with_kitchen && (["list", "freezer", "fridge", "cupboard", "kitchen", "mind", "log", "notes"].iter().any(|p| word(p)) || low.contains("spice rack")))
}

/// Could the message be asking for recipes to be kept in a way the app does not read
/// itself ("save both recipes", "save the soup and the bread", "keep those two")? Then a
/// cloud model is given the block form. Sent only then: it is some ninety words. Loose on
/// purpose: the form itself says it is only for recipes the user asks to save.
pub fn several_asked(message: &str) -> bool {
    let m = plain(message).to_lowercase();
    let word = |w: &str| m.split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
    let verb = ["save", "keep", "store", "remember", "add", "put"].iter().any(|v| word(v));
    if !verb { return false; }
    if word("recipe") || word("recipes") { return !elsewhere(&m, false); }
    // "Save the soup and the bread", "keep both", "store those two": short, and not about
    // another place the app keeps things.
    ["save", "keep", "store"].iter().any(|v| word(v)) && !elsewhere(&m, true) && m.chars().count() <= 80
}

/// An order to keep recipes that the app does not carry out itself: "save both recipes",
/// "keep the first recipe too". When the reply to one keeps none, the app says so
/// (NOT_KEPT), whatever the model wrote: it is how Matt's two recipes went missing.
/// The verb's own object is the recipes, and nothing after them makes it another matter:
/// "add more garlic to the soup recipe" changes one, "keep the recipe simple" asks for a
/// plain one, "remember the soup recipe you gave me?" asks whether it is known.
pub fn save_meant(message: &str) -> bool {
    static RE: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(r"(?i){LEAD}(?P<verb>{VERB})\s+(?P<obj>[^.?!;:]*?)\brecipes?\b(?P<rest>[^.?!]*)")).unwrap());
    let m = plain(message);
    if m.chars().count() > 160 || save_asked(&m).is_some() || elsewhere(&m.to_lowercase(), false) { return false; }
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

/// What the app adds under a reply to such an order when no recipe was kept.
pub const NOT_KEPT: &str = "No recipe was saved just now. To save one, say \"save that as a recipe\" right after I give it, or name the dish, as in \"save the chili recipe\".";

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
    (heading && (amounts >= 1 || score >= 3))
        || (amounts >= 2 && score >= 3)
        || (amounts >= 1 && timing && score >= 3)
        || (timing && strong >= 2 && score >= 4)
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

/// The Save recipe button: this reply kept word for word, as "save that as a recipe" keeps
/// the newest one. Returns the app's sentence about it.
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
        if let Some(c) = re.captures(&m) { let n = tidy_name(cut_name(&c["n"])); if good_name(&n) { return Some(n); } }
    }
    None
}

// ---- The thread ----

/// A turn of the thread as the app keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub role: String,
    pub text: String,
    /// The app wrote it itself ("Noted: ...", a recipe it read back): never a reply to keep.
    pub by_app: bool,
}

/// The model's name the app gives an exchange it answered itself (conversation_history).
fn app_backend(backend: Option<&str>) -> bool {
    matches!(backend.unwrap_or(""), "kitchen" | "grocery" | "todo" | "diet" | "document" | "clock" | "weather")
}

/// One of this module's own sentences.
pub fn own_sentence(text: &str) -> bool {
    let t = text.trim();
    ["Saved as a recipe: ", "Saved as recipes: ", "That recipe is already saved", "That recipe was already saved", "Already saved: ", "Not saved: ", "Renamed: the recipe", "Your saved recipes: ", "You have one saved recipe: ", "You have no saved recipes", "I don't see a ", "I don't see an ", "No recipe was saved just now"].iter().any(|s| t.starts_with(s))
}

/// The start of a turn, for telling the same reply in two copies (the page's may be cut
/// short or carry a kit's line the history does not).
fn opening(text: &str) -> String { text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(48).collect::<String>().to_lowercase() }

/// The thread up to now, oldest first: from the database, where every reply is whole and
/// the app's own answers are marked, followed by whatever the page shows after the last
/// reply the database has (an exchange is written a moment after its reply ends).
/// `session_id` None: the database is not keeping this thread (HIPAA mode keeps no
/// history), so the turns the page holds are all there is.
pub async fn thread(pool: &SqlitePool, session_id: Option<&str>, turns: &[(String, String)]) -> Vec<Said> {
    let from_page = |ts: &[(String, String)]| ts.iter()
        .map(|(role, text)| Said { role: role.clone(), text: text.clone(), by_app: own_sentence(text) || crate::documents::is_saved_note(text) }).collect::<Vec<_>>();
    let kept = match session_id { Some(id) => crate::conversation_history::get_messages(pool, id).await.unwrap_or_default(), None => Vec::new() };
    if kept.is_empty() { return from_page(turns); }
    let mut thread: Vec<Said> = kept.into_iter().map(|m| Said { by_app: app_backend(m.model_backend.as_deref()) || own_sentence(&m.content), role: m.role, text: m.content }).collect();
    let more = {
        let known = |t: &str| { let o = opening(t); o.is_empty() || thread.iter().any(|s| s.role == "assistant" && opening(&s.text) == o) };
        match turns.iter().rposition(|(r, _)| r == "assistant") {
            Some(last) if !known(&turns[last].1) => {
                let from = turns[..last].iter().rposition(|(r, t)| r == "assistant" && known(t)).map_or(0, |i| i + 1);
                from_page(&turns[from..])
            }
            _ => Vec::new(),
        }
    };
    thread.extend(more);
    thread
}

/// The reply chosen to be kept, with the person's messages before it, nearest first.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked { pub text: String, pub asked: Vec<String> }

/// Which reply "save that as a recipe" means. With no dish named: the newest of the last
/// few replies that reads like a recipe. With one ("save the lentil soup recipe"): the
/// newest recipe anywhere in the thread whose name, or the question it answered, or its own
/// text says that dish.
pub fn pick(thread: &[Said], ask: &SaveAsk) -> Option<Picked> {
    let replies: Vec<(usize, &Said)> = thread.iter().enumerate().rev()
        .filter(|(_, s)| s.role == "assistant" && !s.by_app && !s.text.trim().is_empty()).collect();
    let asked = |i: usize| -> Vec<String> { thread[..i].iter().rev().filter(|s| s.role == "user").take(3).map(|s| s.text.clone()).collect() };
    let picked = |i: usize, s: &Said| Picked { text: tidy_text(&s.text), asked: asked(i) };
    match &ask.dish {
        // The answer to a question that asked for a recipe is one, however it reads: a
        // recipe spoken in a few plain sentences did not read like one, and "save that as a
        // recipe" kept a reply about a logged meal from an hour before (Matt, 2026-12-18).
        None => replies.iter().take(RECENT)
            .find(|(i, s)| looks_like_recipe(&s.text) || asked(*i).first().map_or(false, |q| dish_asked_for(q).is_some()))
            .map(|(i, s)| picked(*i, s)),
        Some(dish) => {
            let want = name_words(dish);
            if want.is_empty() { return None; }
            let says = |t: &str| { let w = name_words(t); want.iter().all(|x| w.contains(x)) };
            let recipes: Vec<&(usize, &Said)> = replies.iter().filter(|(_, s)| looks_like_recipe(&s.text)).collect();
            recipes.iter().find(|(i, s)| name_in_reply(&s.text).map_or(false, |n| says(&n)) || asked(*i).first().map_or(false, |q| says(q)))
                .or_else(|| recipes.iter().find(|(_, s)| says(&s.text)))
                .map(|(i, s)| picked(*i, s))
        }
    }
}

/// The name a kept reply gets: the person's own, else the reply's heading, else the dish
/// they pointed at, else the dish they had asked a recipe for, else a title the reply
/// opens with, else the day.
pub fn name_for(ask: &SaveAsk, picked: &Picked) -> String {
    if let Some(n) = &ask.name { return clean_name(n); }
    if let Some(n) = name_in_reply(&picked.text) { return n; }
    if let Some(d) = &ask.dish { return clean_name(d); }
    if let Some(n) = picked.asked.iter().find_map(|q| dish_asked_for(q)) { return n; }
    if let Some(n) = opening_name(&picked.text) { return n; }
    format!("Recipe of {}", chrono::Local::now().format("%B %-d"))
}

// ---- The app's own answers ----

pub const WHERE: &str = "in your Kitchen, under Recipes";
/// No reply to keep: nothing is saved, and the app says so.
pub const NOTHING_TO_SAVE: &str = "I don't see a recipe in the last few replies, so nothing was saved. Ask me for the recipe again, or name the dish, as in \"save the chili recipe\".";

pub fn saved_sentence(name: &str) -> String { format!("Saved as a recipe: {}. It is {}.", name, WHERE) }

fn and_list(names: &[String]) -> String {
    match names { [] => String::new(), [one] => one.clone(), [most @ .., last] => format!("{} and {}", most.join(", "), last) }
}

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

/// The messages this module answers itself. None for everything else, and for a recipe
/// asked for by a name none of the saved ones has: that goes to the model.
pub async fn answer(pool: &SqlitePool, user_id: &str, session_id: Option<&str>, turns: &[(String, String)], message: &str) -> Option<String> {
    if let Some(ask) = save_asked(message) {
        let thread = thread(pool, session_id, turns).await;
        let Some(p) = pick(&thread, &ask) else {
            println!("[Kits] kitchen: asked to save a recipe and found none in the thread; nothing saved");
            return Some(match &ask.dish {
                Some(d) => {
                    let none = format!("I don't see {} {} recipe in this conversation, so nothing was saved.", if d.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }, d);
                    // One of that name may be saved from before: said, so "nothing was saved" is not read as "you have none".
                    match find(&list(pool, user_id).await, d) {
                        Some(r) => format!("{} You already have one saved, called {}. It is {}.", none, r.name, WHERE),
                        None => none,
                    }
                }
                None => NOTHING_TO_SAVE.to_string(),
            });
        };
        let result = add(pool, user_id, &name_for(&ask, &p), &p.text).await;
        match &result {
            Ok((_, How::Already)) => println!("[Kits] kitchen: that recipe was saved already"),
            Ok((r, _)) => println!("[Kits] kitchen: a reply kept as a recipe by the app ({} characters)", r.text.chars().count()),
            Err(e) => eprintln!("[Kits] kitchen: could not keep the recipe ({})", e),
        }
        // Saved before under another name, and a name is given now: that is a rename.
        if let (Ok((r, How::Already)), Some(n)) = (&result, &ask.name) {
            if r.name.to_lowercase() != clean_name(n).to_lowercase() {
                if let Ok(now) = set(pool, r.id, Some(n), None).await {
                    return Some(format!("That recipe was already saved, as {}. It is now called {}.", r.name, now.name));
                }
            }
        }
        return Some(sentence_for(result));
    }
    if list_asked(message) {
        let names: Vec<String> = list(pool, user_id).await.into_iter().map(|r| r.name).collect();
        return Some(match names.as_slice() {
            [] => "You have no saved recipes yet. After I give you one, say \"save that as a recipe\".".to_string(),
            [one] => format!("You have one saved recipe: {}.", one),
            _ => format!("Your saved recipes: {}.", and_list(&names)),
        });
    }
    if let Some(words) = show_asked(message) {
        let recipes = list(pool, user_id).await;
        // Only when what was said is the recipe's name and nothing more: "show me how to change
        // the lentil soup recipe" is a question for the model.
        return find(&recipes, &words).filter(|r| { let name = name_words(&r.name); name_words(&words).iter().all(|w| name.contains(w)) }).map(shown);
    }
    if let Some(name) = rename_asked(message) {
        // Only right after the app said it saved one: "call it a keeper" means nothing else then.
        let thread = thread(pool, session_id, turns).await;
        let last = thread.iter().rev().find(|s| s.role == "assistant")?;
        let recipes = list(pool, user_id).await;
        let said = last.text.trim();
        let r = recipes.iter().filter(|r| said.starts_with(&format!("Saved as a recipe: {}.", r.name)) || said.starts_with(&format!("That recipe is already saved, as {}.", r.name)))
            .max_by_key(|r| r.name.len())?;
        return Some(match set(pool, r.id, Some(&name), None).await {
            Ok(r) => { println!("[Kits] kitchen: a recipe renamed by the app"); format!("Renamed: the recipe is now {}.", r.name) }
            Err(e) => format!("Not renamed: {}", e),
        });
    }
    None
}

/// Could `answer` have something to say? A cheap test before the database is opened.
pub fn may_answer(message: &str) -> bool {
    save_asked(message).is_some() || list_asked(message) || show_asked(message).is_some() || rename_asked(message).is_some()
}

// ---- Recipes the model writes out to be kept (a cloud model only) ----

/// How a cloud model hands over recipes to keep. The phone's own model is not given this.
pub const BLOCK_FORM: &str = "To keep a recipe when the user asks for one or more to be saved: write the line [kit:kitchen recipe | name of the dish], then the whole recipe on the lines after it, with every amount, then the line [kit:kitchen recipe-end]. Writing these lines is what saves the recipe; without them nothing is saved. One such block for each recipe; a recipe given earlier in this conversation is written out again in full, as it was given. Only for recipes, and only when the user asks to save them. Do not say they are saved: the app keeps them and says so itself.";

/// A recipe a reply wrote between the marker lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub name: String,
    pub text: String,
    /// False when the reply ended before the closing line: it may have been cut short, and
    /// half a recipe is not kept.
    pub whole: bool,
}

fn marker(line: &str) -> Option<Option<String>> {
    let t = line.trim().trim_matches(|c: char| matches!(c, '*' | '_' | '`' | ' '));
    let inner = t.strip_prefix("[kit:")?.strip_suffix(']')?;
    let mut parts = inner.split('|').map(str::trim);
    let head: Vec<String> = parts.next()?.split_whitespace().map(|w| w.to_lowercase()).collect();
    if head.first().map(String::as_str) != Some("kitchen") { return None; }
    match head.get(1).map(String::as_str) {
        Some("recipe-end" | "recipe_end" | "end-recipe" | "recipeend" | "end") => Some(None),
        Some("recipe") if head.get(2).map(String::as_str) == Some("end") => Some(None),
        Some("recipe") => Some(Some(parts.next().unwrap_or("").to_string())),
        _ => None,
    }
}

/// Takes the marker lines out of the reply and returns what stood between them. The
/// recipes themselves stay in the reply, where the person reads them, each under its name
/// (the marker carried it) unless the recipe opens with it.
pub fn take_blocks(reply: &mut String) -> Vec<Block> {
    let mut seen_lines: Vec<String> = Vec::new();   // the reply as the person reads it
    let mut blocks: Vec<Block> = Vec::new();
    let mut open: Option<(String, Vec<&str>, usize)> = None;   // the name, the lines so far, where the name's line would go
    let mut any = false;
    fn close(name: String, lines: Vec<&str>, at: usize, whole: bool, seen_lines: &mut Vec<String>, blocks: &mut Vec<Block>) {
        let b = Block { name: clean_name(&name), text: lines.join("\n").trim().to_string(), whole };
        if b.text.is_empty() { return; }
        if named_enough(&b.name) && !opens_with_name(&b.text, &b.name) { seen_lines.insert(at, b.name.clone()); }
        blocks.push(b);
    }
    for l in reply.lines() {
        match marker(l) {
            Some(start) => {
                any = true;
                if let Some((n, ls, at)) = open.take() { close(n, ls, at, true, &mut seen_lines, &mut blocks); }
                seen_lines.push(String::new());
                if let Some(name) = start { open = Some((name, Vec::new(), seen_lines.len())); }
            }
            None => { if let Some((_, ls, _)) = open.as_mut() { ls.push(l); } seen_lines.push(l.to_string()); }
        }
    }
    if let Some((n, ls, at)) = open.take() { close(n, ls, at, false, &mut seen_lines, &mut blocks); }
    if any {
        static GAPS: Lazy<Regex> = Lazy::new(|| Regex::new(r"\n{3,}").unwrap());
        let joined = seen_lines.join("\n");
        *reply = GAPS.replace_all(joined.trim(), "\n\n").to_string();
    }
    blocks
}

/// Keeps the blocks a reply carried and returns the app's sentence about them, or None when
/// there was nothing to say. A block the reply did not close is not kept.
pub async fn keep_blocks(pool: &SqlitePool, user_id: &str, blocks: &[Block]) -> Option<String> {
    if blocks.is_empty() { return None; }
    let (mut saved, mut already, mut failed): (Vec<String>, Vec<String>, Vec<String>) = (Vec::new(), Vec::new(), Vec::new());
    for b in blocks {
        let name = if named_enough(&b.name) { b.name.clone() } else { name_in_reply(&b.text).unwrap_or_else(|| format!("Recipe of {}", chrono::Local::now().format("%B %-d"))) };
        if !b.whole { failed.push(format!("{}, because the reply ended before the recipe did", name)); continue; }
        match add(pool, user_id, &name, &b.text).await {
            Ok((r, How::Already)) => already.push(r.name),
            Ok((r, _)) => saved.push(r.name),
            Err(e) => failed.push(format!("{} ({})", name, e.trim_end_matches('.'))),
        }
    }
    println!("[Kits] kitchen: {} recipe(s) kept from the reply's blocks, {} already kept, {} not kept", saved.len(), already.len(), failed.len());
    let mut parts: Vec<String> = Vec::new();
    match saved.as_slice() {
        [] => {}
        [one] => parts.push(saved_sentence(one)),
        _ => parts.push(format!("Saved as recipes: {}. They are {}.", and_list(&saved), WHERE)),
    }
    if !already.is_empty() { parts.push(format!("Already saved: {}.", and_list(&already))); }
    if !failed.is_empty() { parts.push(format!("Not saved: {}.", failed.join("; "))); }
    Some(parts.join(" "))
}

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
        assert!(!looks_like_recipe(CHAT));
        assert!(!looks_like_recipe("Added milk and eggs to your grocery list."));
        assert!(!looks_like_recipe("Logged: 2 eggs, 155 calories. Today so far: 1,240 of 2,000 calories, 80 g protein. You have 760 calories left for the day, and dinner is still to come."));
        assert!(!looks_like_recipe("Salmon is rich in omega-3 fats and protein. A 6 ounce fillet has about 350 calories, and two servings of fish a week is what most guidelines suggest for the heart."));
        assert!(!looks_like_recipe("Sure. What kind of soup do you feel like, and how much time do you have tonight? I can suggest something quick."));
    }

    #[test]
    fn the_phrases_that_keep_the_recipe_just_given() {
        let plain = Some(SaveAsk::default());
        for m in ["save that as a recipe", "Save this as a recipe.", "save it as a recipe please", "Hey Zynk, save that as a recipe", "keep that as a recipe", "can you save that as a recipe?",
            "add that to my recipes", "put that in my recipe book", "store this in the recipes", "save that to my recipes for later", "save that as a recipe for me",
            "save that recipe", "keep this recipe", "Save the recipe.", "remember that recipe", "save that recipe for me", "save this recipe to my kitchen", "could you please save that recipe",
            "save the last recipe", "save the whole recipe", "okay, save that one as a recipe"] {
            assert_eq!(save_asked(m), plain, "{m}");
        }
        let named = |n: &str| Some(SaveAsk { name: Some(n.to_string()), dish: None });
        assert_eq!(save_asked("save that as a recipe called sunday soup"), named("Sunday soup"));
        assert_eq!(save_asked("save that recipe as Sunday soup"), named("Sunday soup"));
        assert_eq!(save_asked("Save this as a recipe, call it \"Sunday soup\"."), named("Sunday soup"));
        assert_eq!(save_asked("save that as my sunday soup recipe"), named("Sunday soup"));
        assert_eq!(save_asked("add that to my recipes as sunday soup"), named("Sunday soup"));
        assert_eq!(save_asked("save that as a recipe for sunday soup"), named("Sunday soup"));
        let dish = |d: &str| Some(SaveAsk { name: None, dish: Some(d.to_string()) });
        assert_eq!(save_asked("save the lentil soup recipe"), dish("lentil soup"));
        assert_eq!(save_asked("Save that lentil soup recipe, please."), dish("lentil soup"));
        assert_eq!(save_asked("save the recipe for lentil soup"), dish("lentil soup"));
        assert_eq!(save_asked("save the recipe for the lentil soup to my recipes"), dish("lentil soup"));
        assert_eq!(save_asked("save the lentil soup recipe as Sunday soup"), Some(SaveAsk { name: Some("Sunday soup".into()), dish: Some("lentil soup".into()) }));
        for m in ["save the recipe for tomorrow", "save the recipe for us to try on Sunday", "keep that recipe for when the kids visit", "save the recipe for Sunday dinner"] {
            assert_eq!(save_asked(m), plain, "{m}");
        }
        assert_eq!(save_asked("save the recipe for Sunday roast"), dish("sunday roast"));
        // More than one, or one of several: the model's to read. And nothing that is not a save.
        for m in ["save both recipes", "save those two recipes", "save the first recipe", "save the other recipe", "save all the recipes", "save the soup and the bread recipes please, both of them, and the dessert too",
            "what's a good recipe for lentil soup?", "save that as a document", "save that", "add milk to my grocery list", "remember that I like soup", "I should save that recipe some day maybe",
            "give me a recipe", "put the soup in the freezer", "save the recipe book for my sister's birthday in the calendar",
            "save the recipe as a document", "save that recipe to a file", "add the eggs to the pancake recipe", "put the salt in my bread recipe", "add the recipe's ingredients to my grocery list",
            "keep the recipe simple", "save the pancake recipe to my documents folder"] {
            assert_eq!(save_asked(m), None, "{m}");
        }
        // A question of whether it is known, not an order.
        assert_eq!(save_asked("remember the lentil soup recipe?"), None);
        assert!(save_asked("remember the lentil soup recipe").is_some() && save_asked("can you save the lentil soup recipe?").is_some());
        // Whom or when it is for is not its name.
        for m in ["save that as a recipe for the weekend", "save that as a recipe for when the kids visit", "save this as a recipe for dinner parties", "save that as a recipe for Sunday dinner"] {
            assert_eq!(save_asked(m), plain, "{m}");
        }
    }

    #[test]
    fn the_phrases_that_read_a_saved_recipe_back_or_list_them() {
        assert_eq!(show_asked("show me the lentil soup recipe").as_deref(), Some("lentil soup"));
        assert_eq!(show_asked("Hey Zynk, read me my lentil soup recipe").as_deref(), Some("lentil soup"));
        assert_eq!(show_asked("open the recipe for lentil soup").as_deref(), Some("lentil soup"));
        assert_eq!(show_asked("what's the recipe for lentil soup again?").as_deref(), Some("lentil soup"));
        assert_eq!(show_asked("What was my lentil soup recipe?").as_deref(), Some("lentil soup"));
        assert_eq!(show_asked("pull up the Sunday soup recipe please").as_deref(), Some("Sunday soup"));
        // A new one is the model's to write.
        for m in ["give me a lentil soup recipe", "show me a recipe for lentil soup", "find me another soup recipe", "give me a good recipe for soup", "show me a new lentil soup recipe", "what can I make tonight?", "show me my grocery list"] {
            assert_eq!(show_asked(m), None, "{m}");
        }
        for m in ["show me my recipes", "list my saved recipes", "what recipes do I have?", "What recipes have I saved", "which recipes do I have saved?", "do I have any recipes saved?", "read me my recipes", "what's in my recipe book"] {
            assert!(list_asked(m), "{m}");
        }
        for m in ["show me my lentil soup recipe", "what recipes are good for a cold day?", "do you have any recipes for soup?", "list my groceries", "show me the recipes", "list the recipes again"] {
            assert!(!list_asked(m), "{m}");
        }
        assert!(list_asked("show me the saved recipes") && list_asked("list all my saved recipes"));
        assert_eq!(rename_asked("call it Sunday soup").as_deref(), Some("Sunday soup"));
        assert_eq!(rename_asked("rename it to \"weeknight salmon\"").as_deref(), Some("Weeknight salmon"));
        assert_eq!(rename_asked("call it a day"), None);
        assert_eq!(rename_asked("call the plumber"), None);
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
        assert!(BLOCK_FORM.contains("Writing these lines is what saves the recipe; without them nothing is saved."));
    }

    #[test]
    fn more_than_one_is_for_a_cloud_model_and_the_block_form_goes_only_then() {
        for m in ["save both recipes", "can you save those two recipes for me", "keep them both", "save that", "save both of those", "make me a lentil soup recipe and save it",
            "save the soup and the bread", "add both to my recipes"] {
            assert!(several_asked(m), "{m}");
        }
        for m in ["what can I make tonight?", "add those to my grocery list", "keep that in mind", "put it in the freezer", "save that as a document", "remind me to save money", "add it to my to-do list",
            "save the bread recipe as a document", "add the recipe's ingredients to my grocery list",
            "I want to keep this conversation going because there is a lot more I would like to say about how the week went at work"] {
            assert!(!several_asked(m), "{m}");
        }
        // An order the app does not carry out itself: when the reply keeps nothing, the app says so.
        for m in ["save both recipes", "Save the first recipe too.", "can you keep those two recipes for me?", "please save the soup and the bread recipes", "store all three recipes in my kitchen",
            "add both recipes to my kitchen", "remember both recipes", "keep the first recipe too", "save the recipes you gave me", "keep both recipes in my kitchen", "save the other recipe as well"] {
            assert!(save_meant(m), "{m}");
        }
        for m in ["save that as a recipe", "save the lentil soup recipe", "how do I save a recipe?", "what's a good recipe for soup?", "write me a bread recipe and save it as a document", "save the recipe as a document",
            "add the recipe's ingredients to my grocery list", "I love that recipe", "save both of those",
            // The recipes are not what the verb acts on, or it is not an order to keep them.
            "add more garlic to the soup recipe", "put the salt in my bread recipe", "keep the recipe simple", "keep the recipe as it is", "keep that recipe in mind",
            "remember the lentil soup recipe you gave me?", "add the ingredients of both recipes to my list", "save the recipe's ingredients"] {
            assert!(!save_meant(m), "{m}");
        }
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
        assert_eq!(dish_asked_for("how do I make mushroom barley stew tonight").as_deref(), Some("Mushroom barley stew"));
        assert_eq!(dish_asked_for("give me an easy lemon salmon recipe").as_deref(), Some("Lemon salmon"));
        assert_eq!(dish_asked_for("what can I make tonight from what I have?"), None);
    }

    fn said(role: &str, text: &str) -> Said { Said { role: role.into(), text: text.into(), by_app: false } }

    /// Matt, 2026-12-18: "Give me a recipe for chili", a spoken reply with no heading, "Save
    /// that as a recipe": it was saved as "Recipe of December 18".
    #[test]
    fn a_spoken_recipe_is_named_for_the_dish_asked_for() {
        assert_eq!(dish_asked_for("Give me a recipe for chili.").as_deref(), Some("Chili"));
        // An earlier reply about a logged meal reads like a recipe; the chili, spoken plainly, does not.
        let meal = "Logged your meal. Worth knowing: the fried onion alone is over 100 grams of carbs, the 8 oz steak has 60 grams of protein, and a cup of mashed potatoes adds 35 grams more. Grill or bake next time and add a salad.";
        let chili = "Here's a simple keto chili, no beans. Start with ground beef and onion in a big pot, then tomatoes, chili powder and cumin. Let it go low and slow until it is thick, and top it with cheese.";
        assert!(looks_like_recipe(meal) && !looks_like_recipe(chili), "the shapes this test is about");
        let thread = vec![said("user", "I had a fried onion, a steak and mashed potatoes."), said("assistant", meal),
            said("user", "Give me a recipe for chili."), said("assistant", chili)];
        let ask = save_asked("Save that as a recipe.").expect("a save was asked");
        let p = pick(&thread, &ask).expect("the reply to a recipe question is a recipe");
        assert!(p.text.starts_with("Here's a simple keto chili"));
        assert_eq!(name_for(&ask, &p), "Chili");
        // With no recipe asked for, "that" still goes back to the reply that reads like one.
        let other = vec![said("user", "What is good with fish?"), said("assistant", meal), said("user", "Thanks."), said("assistant", "You're welcome.")];
        assert!(pick(&other, &ask).unwrap().text.starts_with("Logged your meal"));
    }

    #[test]
    fn the_reply_that_is_meant_is_found_and_named() {
        let thread = vec![
            said("user", "What's a good recipe for lentil soup?"), said("assistant", SOUP),
            said("user", "what should I do about the leak under the sink"), said("assistant", "Turn off the valve under the sink first, then put a bucket under the trap."),
            said("user", "how should I cook the salmon tonight"), said("assistant", SPOKEN),
            said("user", "thanks"), said("assistant", "You're welcome. Enjoy it."),
            Said { role: "assistant".into(), text: "Noted: the chili is finished.".into(), by_app: true },
        ];
        // "That" is the newest reply that reads like a recipe, not the newest reply.
        let p = pick(&thread, &SaveAsk::default()).unwrap();
        assert_eq!(p.text, SPOKEN);
        assert_eq!(name_for(&SaveAsk::default(), &p), "Salmon", "no heading: the dish the question was about");
        assert_eq!(name_for(&SaveAsk { name: Some("weeknight salmon".into()), dish: None }, &p), "Weeknight salmon");
        // A dish named reaches back through the whole thread.
        let ask = SaveAsk { name: None, dish: Some("lentil soup".into()) };
        let p = pick(&thread, &ask).unwrap();
        assert_eq!(p.text, SOUP);
        assert_eq!(name_for(&ask, &p), "Hearty Lentil Soup");
        assert_eq!(pick(&thread, &SaveAsk { name: None, dish: Some("beef stew".into()) }), None);
        // The dish is found by the question it answered, too.
        let ask = SaveAsk { name: None, dish: Some("salmon".into()) };
        assert_eq!(pick(&thread, &ask).unwrap().text, SPOKEN);
        assert_eq!(name_for(&ask, &pick(&thread, &ask).unwrap()), "Salmon");
        // Nothing that reads like a recipe: nothing is picked.
        assert_eq!(pick(&thread[2..4], &SaveAsk::default()), None);
        // A recipe further back than the last few replies is not what "that" means.
        let mut long = vec![said("user", "soup?"), said("assistant", SOUP)];
        for i in 0..RECENT { long.push(said("user", &format!("question {i}"))); long.push(said("assistant", "A short answer about something else entirely.")); }
        assert_eq!(pick(&long, &SaveAsk::default()), None);
        assert!(pick(&long, &SaveAsk { name: None, dish: Some("lentil soup".into()) }).is_some());
        // No heading, no dish pointed at, none asked for: the day.
        let plain = vec![said("user", "what can I make tonight?"), said("assistant", SPOKEN)];
        assert_eq!(name_for(&SaveAsk::default(), &pick(&plain, &SaveAsk::default()).unwrap()), format!("Recipe of {}", chrono::Local::now().format("%B %-d")));
        // The name falls back on the dish that was asked for.
        let asked = vec![said("user", "how do I make mushroom barley stew"), said("assistant", "Simmer 1 cup of barley with 2 cups of sliced mushrooms and 4 cups of broth for 40 minutes, then season and stir in a knob of butter.")];
        assert_eq!(name_for(&SaveAsk::default(), &pick(&asked, &SaveAsk::default()).unwrap()), "Mushroom barley stew");
    }

    #[test]
    fn the_blocks_of_a_reply_are_taken_and_the_recipes_stay_to_be_read() {
        let mut reply = "Here are both.\n\n[kit:kitchen recipe | Lentil soup]\n1 cup lentils\nSimmer 25 minutes.\n[kit:kitchen recipe-end]\n\n**[kit:kitchen recipe | lemon salmon]**\n2 fillets\nRoast at 400.\n[kit:kitchen recipe-end]\n\nEnjoy.".to_string();
        let blocks = take_blocks(&mut reply);
        assert_eq!(blocks, vec![
            Block { name: "Lentil soup".into(), text: "1 cup lentils\nSimmer 25 minutes.".into(), whole: true },
            Block { name: "Lemon salmon".into(), text: "2 fillets\nRoast at 400.".into(), whole: true },
        ]);
        assert_eq!(reply, "Here are both.\n\nLentil soup\n1 cup lentils\nSimmer 25 minutes.\n\nLemon salmon\n2 fillets\nRoast at 400.\n\nEnjoy.", "each under the name its marker carried");
        // A recipe that opens with its own name gets no second one.
        let mut titled = "[kit:kitchen recipe | Hearty lentil soup]\n## Hearty Lentil Soup\n- 1 cup lentils\n[kit:kitchen recipe-end]".to_string();
        assert_eq!(take_blocks(&mut titled).len(), 1);
        assert_eq!(titled, "## Hearty Lentil Soup\n- 1 cup lentils");
        // A second opening line closes the first; the last one left open may have been cut short.
        let mut reply = "[kit:kitchen recipe | A]\none\n[kit:kitchen recipe | B]\ntwo".to_string();
        let blocks = take_blocks(&mut reply);
        assert_eq!((blocks[0].whole, blocks[1].whole, blocks[1].text.as_str()), (true, false, "two"));
        assert_eq!(reply, "one\n\ntwo");
        // No marker: the reply is left exactly as it was.
        let mut plain = "Just a reply.\n\n\n\nWith gaps.".to_string();
        assert!(take_blocks(&mut plain).is_empty());
        assert_eq!(plain, "Just a reply.\n\n\n\nWith gaps.");
        // Another kit's line is not a marker, and an empty block is nothing.
        let mut other = "Added.\n[kit:grocery add | milk | dairy]\n[kit:kitchen recipe | Nothing]\n[kit:kitchen recipe-end]".to_string();
        assert!(take_blocks(&mut other).is_empty());
        assert_eq!(other, "Added.\n[kit:grocery add | milk | dairy]");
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
        let said = |role: &str, text: &str| Said { role: role.into(), text: text.into(), by_app: false };
        let thread = vec![said("user", "The chili."), said("assistant", BATCH)];
        assert_eq!(name_for(&SaveAsk::default(), &pick(&thread, &SaveAsk::default()).unwrap()), "Ground beef chili");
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

    #[tokio::test]
    async fn the_app_keeps_reads_back_lists_and_renames_and_never_says_saved_when_nothing_was() {
        let pool = pool().await;
        let turns = |v: &[(&str, &str)]| v.iter().map(|(r, t)| (r.to_string(), t.to_string())).collect::<Vec<_>>();
        // Nothing in the thread: nothing saved, and it says so.
        assert_eq!(answer(&pool, "u", Some("s"), &turns(&[("user", "hello"), ("assistant", CHAT)]), "save that as a recipe").await.as_deref(), Some(NOTHING_TO_SAVE));
        assert!(list(&pool, "u").await.is_empty());
        assert_eq!(answer(&pool, "u", Some("s"), &[], "save the lentil soup recipe").await.as_deref(), Some("I don't see a lentil soup recipe in this conversation, so nothing was saved."));
        assert_eq!(answer(&pool, "u", Some("s"), &[], "show me my recipes").await.as_deref(), Some("You have no saved recipes yet. After I give you one, say \"save that as a recipe\"."));

        let t = turns(&[("user", "What's a good recipe for lentil soup?"), ("assistant", SOUP)]);
        assert_eq!(answer(&pool, "u", Some("s"), &t, "Save that as a recipe.").await.as_deref(), Some("Saved as a recipe: Hearty Lentil Soup. It is in your Kitchen, under Recipes."));
        assert_eq!(list(&pool, "u").await[0].text, SOUP);
        assert_eq!(answer(&pool, "u", Some("s"), &t, "save that recipe").await.as_deref(), Some("That recipe is already saved, as Hearty Lentil Soup. It is in your Kitchen, under Recipes."));
        assert_eq!(list(&pool, "u").await.len(), 1);

        // "Call it ..." right after the app said it saved one, and only then.
        let after = turns(&[("user", "What's a good recipe for lentil soup?"), ("assistant", SOUP), ("user", "save that as a recipe"), ("assistant", "Saved as a recipe: Hearty Lentil Soup. It is in your Kitchen, under Recipes.")]);
        assert_eq!(answer(&pool, "u", Some("s"), &after, "call it Sunday soup").await.as_deref(), Some("Renamed: the recipe is now Sunday soup."));
        assert_eq!(answer(&pool, "u", Some("s"), &t, "call it Monday soup").await, None, "the last reply was not the app's saved sentence");
        assert_eq!(list(&pool, "u").await[0].name, "Sunday soup");

        let t2 = turns(&[("user", "how should I cook the salmon"), ("assistant", SPOKEN)]);
        assert_eq!(answer(&pool, "u", Some("s"), &t2, "save that as a recipe called Sunday soup").await.as_deref(),
            Some("Saved as a recipe: Sunday soup 2. You already had one called Sunday soup, so this one has its own name. Both are in your Kitchen, under Recipes."));
        assert_eq!(answer(&pool, "u", Some("s"), &[], "what recipes do I have?").await.as_deref(), Some("Your saved recipes: Sunday soup and Sunday soup 2."));

        // Read back word for word; a recipe that is not saved is left to the model.
        assert_eq!(answer(&pool, "u", Some("s"), &[], "show me the Sunday soup 2 recipe").await.unwrap(), format!("Sunday soup 2\n\n{}", SPOKEN));
        assert_eq!(answer(&pool, "u", Some("s"), &[], "show me the beef stew recipe").await, None);
        // Asked to save a dish this thread holds no recipe of, when one of that name is saved from before: both are said.
        assert_eq!(answer(&pool, "u", None, &[], "save the Sunday soup 2 recipe").await.as_deref(),
            Some("I don't see a sunday soup 2 recipe in this conversation, so nothing was saved. You already have one saved, called Sunday soup 2. It is in your Kitchen, under Recipes."));
        assert_eq!(answer(&pool, "u", None, &[], "save the beef stew recipe").await.as_deref(), Some("I don't see a beef stew recipe in this conversation, so nothing was saved."));
        assert_eq!(answer(&pool, "u", Some("s"), &[], "show me how to change the Sunday soup 2 recipe").await, None, "more than its name: the model's to answer");
        assert_eq!(answer(&pool, "u", Some("s"), &[], "what's the best Sunday soup recipe?").await, None);
        assert_eq!(answer(&pool, "u", Some("s"), &[], "what can I make tonight?").await, None);
        assert!(may_answer("save that as a recipe") && may_answer("show me my recipes") && !may_answer("what can I make tonight?"));

        // A recipe the app read back is not kept a second time, even where no history marks the app's own answers.
        let read_back = turns(&[("user", "show me the Sunday soup 2 recipe"), ("assistant", &format!("Sunday soup 2\n\n{}", SPOKEN))]);
        assert_eq!(answer(&pool, "u", None, &read_back, "save that as a recipe").await.as_deref(), Some("That recipe is already saved, as Sunday soup 2. It is in your Kitchen, under Recipes."));
        assert_eq!(list(&pool, "u").await.len(), 2);
        // A name given for one that is already saved renames it; "call it" works after that sentence too.
        assert_eq!(answer(&pool, "u", None, &t2, "save that as a recipe called weeknight salmon").await.as_deref(), Some("That recipe was already saved, as Sunday soup 2. It is now called Weeknight salmon."));
        let told = turns(&[("user", "save that recipe"), ("assistant", "That recipe is already saved, as Weeknight salmon. It is in your Kitchen, under Recipes.")]);
        assert_eq!(answer(&pool, "u", None, &told, "name it lemon salmon").await.as_deref(), Some("Renamed: the recipe is now Lemon salmon."));
        let told = turns(&[("user", "save that recipe"), ("assistant", "That recipe is already saved, as Lemon salmon. It is in your Kitchen, under Recipes.")]);
        assert_eq!(answer(&pool, "u", None, &told, "call it Sunday soup").await.as_deref(), Some("Not renamed: You already have a recipe called Sunday soup."));
        assert_eq!(list(&pool, "u").await.iter().map(|r| r.name.clone()).collect::<Vec<_>>(), vec!["Lemon salmon", "Sunday soup"]);
    }

    #[tokio::test]
    async fn the_thread_comes_from_the_database_whole_and_the_apps_own_answers_are_left_out() {
        let pool = pool().await;
        crate::conversation_history::ensure_tables(&pool).await.unwrap();
        crate::conversation_history::open_session(&pool, "s", "u", "soup?", "custom", "sovereign").await.unwrap();
        crate::conversation_history::log_exchange(&pool, "s", "u", "What's a good recipe for lentil soup?", SOUP, "custom", "sovereign", true, "typed").await.unwrap();
        crate::conversation_history::log_exchange(&pool, "s", "u", "we finished the chili", "Noted: the chili is finished.", "kitchen", "sovereign", true, "typed").await.unwrap();
        // The page holds a cut copy of the reply; the database has all of it.
        let cut = vec![("user".to_string(), "What's a good recipe for lentil soup?".to_string()), ("assistant".to_string(), SOUP.chars().take(60).collect::<String>())];
        let th = thread(&pool, Some("s"), &cut).await;
        assert_eq!(th.len(), 4);
        assert!(th[3].by_app && !th[1].by_app);
        assert_eq!(answer(&pool, "u", Some("s"), &cut, "save that as a recipe").await.as_deref(), Some("Saved as a recipe: Hearty Lentil Soup. It is in your Kitchen, under Recipes."));
        assert_eq!(list(&pool, "u").await[0].text, SOUP);
        // A reply the page shows and the history does not hold yet: it is the newest, and it is the one meant.
        let ahead = vec![cut[0].clone(), cut[1].clone(), ("user".to_string(), "how should I cook the salmon".to_string()), ("assistant".to_string(), SPOKEN.to_string())];
        let th = thread(&pool, Some("s"), &ahead).await;
        assert_eq!((th.len(), th[th.len() - 1].text.as_str()), (6, SPOKEN), "{:?}", th.iter().map(|s| s.text.chars().take(20).collect::<String>()).collect::<Vec<_>>());
        assert_eq!(answer(&pool, "u", Some("s"), &ahead, "save that as a recipe").await.as_deref(), Some("Saved as a recipe: Salmon. It is in your Kitchen, under Recipes."));
        // What the app read back is its own answer: "save that" after it finds the same recipe, already kept.
        crate::conversation_history::log_exchange(&pool, "s", "u", "show me the hearty lentil soup recipe", SOUP, "kitchen", "sovereign", true, "typed").await.unwrap();
        assert_eq!(answer(&pool, "u", Some("s"), &[], "save that as a recipe").await.as_deref(), Some("That recipe is already saved, as Hearty Lentil Soup. It is in your Kitchen, under Recipes."));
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
        assert_eq!(keep_blocks(&pool, "u", &[Block { name: "Hearty lentil soup".into(), text: again.into(), whole: true }]).await.as_deref(),
            Some("Already saved: Hearty Lentil Soup."));
        // Another amount is another recipe: it is kept beside the first, never over it.
        let (other, how) = add(&pool, "u", "Hearty Lentil Soup", &again.replace("1 cup", "2 cups")).await.unwrap();
        assert_eq!(how, How::NameTaken("Hearty Lentil Soup".into()));
        assert_eq!(other.name, "Hearty Lentil Soup 2");
        assert_eq!(kernel("Soup", "Soup"), "soup", "a text that is only its name is not emptied");
    }

    #[tokio::test]
    async fn blocks_are_kept_and_the_app_says_what_was_kept() {
        let pool = pool().await;
        assert_eq!(keep_blocks(&pool, "u", &[]).await, None);
        let b = |name: &str, text: &str, whole: bool| Block { name: name.into(), text: text.into(), whole };
        assert_eq!(keep_blocks(&pool, "u", &[b("Lentil soup", SOUP, true)]).await.as_deref(), Some("Saved as a recipe: Lentil soup. It is in your Kitchen, under Recipes."));
        assert_eq!(keep_blocks(&pool, "u", &[b("Lentil soup", SOUP, true), b("Lemon salmon", SPOKEN, true), b("Bean soup", "Soak 1 cup of beans, then simmer for 2 hours.", true), b("Half a stew", "Brown the", false)]).await.as_deref(),
            Some("Saved as recipes: Lemon salmon and Bean soup. They are in your Kitchen, under Recipes. Already saved: Lentil soup. Not saved: Half a stew, because the reply ended before the recipe did."));
        assert_eq!(list(&pool, "u").await.len(), 3);
        // A block with no name takes the recipe's own heading.
        assert_eq!(keep_blocks(&pool, "u", &[b("", "## Tomato Basil Pasta\n- 200 g pasta\nBoil for 10 minutes.", true)]).await.as_deref(), Some("Saved as a recipe: Tomato Basil Pasta. It is in your Kitchen, under Recipes."));
    }
}
