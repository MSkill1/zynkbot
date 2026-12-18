//! "Something else" after a dinner suggestion (the Kitchen kit, 2026-12-17).
//!
//! Tester Mike on beta 2: "What can I make tonight?" "suggested the same thing each time". The
//! model on the device answers the same question with the same words (it draws with a fixed
//! seed, local_models.rs): 26 times of 27 when it was counted. Matt: "make it a button that
//! says something else", in the conversation and in the Kitchen window alike. A hidden sentence
//! asking for a different dish changed the dinner on the first press and not on the second (the
//! model copied its last suggestion word for word in half of the test kitchens, whatever the
//! sentence, the request or the seed). Matt then: "ask it to generate 3 recipes as
//! possibilities, and if the same one pops up, block that one and select another".
//!
//! So, with a model on the device:
//!   1. The button sends ELSE_MESSAGE; the words can be typed or said as well.
//!   2. The model is asked for three other dinners in one answer (LIST_NOTE, placed last with
//!      the kit's block). Its answer is not shown while it is written.
//!   3. The app reads the lines (read_ideas), drops every dinner that names a food the kitchen
//!      does not hold (makeable: asked for three, the model reached for shrimp and broccoli in
//!      a kitchen with neither), every dinner already suggested in this conversation and
//!      every double (same_dinner), shows the first that is left and keeps the others for
//!      this conversation (keep).
//!   4. The next "something else" is answered from the kept ones with no model call
//!      (next_kept). When none is left the model is asked again; when nothing new comes back
//!      the app says so (NO_MORE).
//! A cloud model is told in one sentence to suggest a different dish (ELSE_NOTE) and answers
//! in its own words. So is the device's model when the request says more than "something
//! else" ("something else with the ground beef").
//!
//! The page shows the button by the same word lists (src/utils/dinnerAsk.js); the two test
//! files try the same sentences.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What the "Something else" button sends. "tonight" is one of the Kitchen kit's route
/// words, so the message is the kit's by itself, however often the button is pressed.
pub const ELSE_MESSAGE: &str = "Something else for tonight, please.";

/// What a cloud model is told with it, and the device's model when the request names a wish.
pub const ELSE_NOTE: &str = "The user did not want the dinner you just suggested and is asking for another one: a dish you have not named in this conversation, made from what they have.";

/// What the device's model is told with a bare request. The app reads the three lines.
pub const LIST_NOTE: &str = "The user wants other ideas for dinner. Reply with a list of three different dishes they can make from what they have, none of them a dish you already named in this conversation. One dish per line, in this form:\nName of the dish: one sentence on how to make it.\nWrite only the three lines.";

/// What the app says when the model's list holds nothing new. The page shows no button under it.
pub const NO_MORE: &str = "I have no other dinner ideas from what is in your kitchen right now. Tell me what you feel like eating and I will work from that.";

fn plain(message: &str) -> String { message.trim().to_lowercase().replace(['\u{2019}', '\u{2018}'], "'") }

const ASKS: [&str; 18] = [
    "what can i make", "what could i make", "what should i make", "what can we make", "what could we make", "what should we make",
    "what can i cook", "what could i cook", "what should i cook", "what can we cook", "what could we cook", "what should we cook",
    "what to make", "what to cook", "what's for dinner", "what is for dinner", "what's for supper", "what is for supper",
];
const ELSE_STARTS: [&str; 7] = ["something else", "something different", "another idea", "another dinner", "another dish", "a different dinner", "a different dish"];
const ELSE_HOLDS: [&str; 6] = ["what else can i make", "what else could i make", "what else can we make", "what else can i cook", "what else could i cook", "what else can we cook"];

/// Does the message ask what to make? "What can I make tonight?", "what should I cook",
/// "what's for dinner". Not "can I make pancakes?" and not "what do I have?".
pub fn asks_what_to_make(message: &str) -> bool {
    let m = plain(message);
    ASKS.iter().any(|p| m.contains(p))
}

/// Does the message ask for a different suggestion? The button's own words, and the ways of
/// saying it: "something else", "something different", "what else can I make", "another idea".
pub fn wants_something_else(message: &str) -> bool {
    let m = plain(message);
    ELSE_STARTS.iter().any(|p| m.starts_with(p)) || ELSE_HOLDS.iter().any(|p| m.contains(p))
}

/// Words that add no wish to "something else": "Something else for tonight, please."
const NO_WISH: [&str; 34] = ["please", "for", "tonight", "dinner", "supper", "then", "again", "instead", "maybe", "now", "today", "this", "evening",
    "from", "with", "what", "i", "we", "have", "got", "you", "give", "me", "can", "could", "a", "an", "the", "ok", "okay", "thanks", "zynk", "zynkbot", "hey"];

/// Is the request nothing but "something else"? Then the app may answer it from the dinners it
/// keeps. "Something else with the ground beef" names a wish and goes to the model as it is.
pub fn bare_request(message: &str) -> bool {
    if !wants_something_else(message) { return false; }
    let mut m = plain(message);
    for p in ELSE_HOLDS.iter().chain(ELSE_STARTS.iter()) { m = m.replace(p, " "); }
    m.split(|c: char| !c.is_alphabetic() && c != '\'').filter(|w| !w.is_empty()).all(|w| NO_WISH.contains(&w))
}

/// Does a request for something else follow a dinner question? `earlier`: the person's
/// messages before this one, oldest first. The requests may stand in a row (the button
/// pressed again and again); before them there must be a question what to make. Without
/// that, "something else" is about something other than dinner.
pub fn follows_a_dinner_question(message: &str, earlier: &[String]) -> bool {
    if !wants_something_else(message) { return false; }
    let mut i = earlier.len();
    while i > 0 && wants_something_else(&earlier[i - 1]) && !asks_what_to_make(&earlier[i - 1]) { i -= 1; }
    i > 0 && asks_what_to_make(&earlier[i - 1])
}

/// The note for the model, placed last with the Kitchen kit's block. `cloud`: a cloud model
/// reads it; false for the model on the device.
pub fn note(message: &str, earlier: &[String], cloud: bool) -> Option<&'static str> {
    if !follows_a_dinner_question(message, earlier) { return None; }
    Some(if !cloud && bare_request(message) { LIST_NOTE } else { ELSE_NOTE })
}

/// The dinners suggested so far in the run of messages this one continues: every reply since
/// the question what to make, oldest first. `turns`: the conversation before this message,
/// each (role, text). None when the message is no request for another dinner after such a
/// question.
pub fn suggested_so_far(message: &str, turns: &[(String, String)]) -> Option<Vec<String>> {
    if !wants_something_else(message) { return None; }
    let mut out = Vec::new();
    for (role, text) in turns.iter().rev() {
        if role.eq_ignore_ascii_case("user") {
            if asks_what_to_make(text) { out.reverse(); return Some(out); }
            if !wants_something_else(text) { return None; }
        } else if role.eq_ignore_ascii_case("assistant") {
            let t = text.trim();
            if !t.is_empty() && t != NO_MORE && !t.starts_with("Error:") { out.push(t.to_string()); }
        }
    }
    None
}

fn re(cell: &'static std::sync::OnceLock<regex::Regex>, pattern: &str) -> &'static regex::Regex {
    cell.get_or_init(|| regex::Regex::new(pattern).expect("a fixed pattern"))
}

/// A line of the model's list without what stands before the dish: a bullet or number, the
/// model's own name, a label ("Dish 1:"), a lead-in ("Or try a").
fn tidy(line: &str) -> (String, bool) {
    static BULLET: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static SPEAKER: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static LABEL: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static LEAD: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let mut l = line.replace("**", "").replace("__", "").trim().to_string();
    l = re(&BULLET, r"^(?:[-*•–—]+|\d{1,2}[.)])\s*").replace(&l, "").to_string();
    l = re(&SPEAKER, r"(?i)^(?:zynkbot|assistant)\s*:\s*").replace(&l, "").to_string();
    let before = l.clone();
    l = re(&LABEL, r"(?i)^(?:dish|dinner|option|idea|name(?: of the dish)?)\s*\d{0,2}\s*[:.)]\s*").replace(&l, "").to_string();
    let lead = re(&LEAD, r"(?i)^(?:or|and|also|you (?:can|could)(?: also)? (?:make|try)|make|try(?: making)?|how about)\s+(?:(?:an?|the|some)\s+)?");
    for _ in 0..3 {
        let next = lead.replace(&l, "").to_string();
        if next == l || next.trim().is_empty() { break; }
        l = next;
    }
    // Whether a label or a lead-in stood before the dish: such a line is a dinner even with no colon.
    (l.trim().to_string(), l != before)
}

/// A line that is no dish: what the kitchen holds, a heading, one of the app's own markers.
fn no_dish(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    n.starts_with('[') || n.contains('_')
        || ["you have", "can make", "you can make", "in the kitchen", "in your kitchen", "note", "here are", "here is", "options", "ingredients", "memory", "user", "the user"]
            .iter().any(|p| n == *p || n.starts_with(&format!("{p} ")))
}

/// The dinners in the model's answer, each as it is shown: "Name: one sentence". A line needs
/// a name and, after a colon, the sentence; everything else in the answer is passed over.
pub fn read_ideas(reply: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in reply.lines() {
        let (l, dressed) = tidy(line);
        // "Name: sentence". Or, after a label or a lead-in ("Dish: Baked chicken thighs.",
        // "You can make an egg scramble. Use the eggs."): the first sentence is the name.
        let (name, how) = match l.split_once(':') {
            Some((n, h)) => (n.trim().to_string(), h.trim().to_string()),
            None if dressed => match l.find(|c| c == '.' || c == '?' || c == '!').filter(|at| l[*at + 1..].starts_with(' ')) {
                Some(at) => (l[..at].trim().to_string(), l[at + 1..].trim().to_string()),
                None => (l.trim_end_matches('.').trim().to_string(), String::new()),
            },
            None => continue,
        };
        let named_only = how.is_empty() && dressed;
        if name.chars().count() < 3 || name.chars().count() > 80 || name.split_whitespace().count() > 12 || (how.chars().count() < 8 && !named_only) || no_dish(&name) { continue; }
        let mut c = name.chars();
        let name = match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => continue };
        out.push(if named_only { format!("{name}.") } else { format!("{name}: {how}") });
        if out.len() == 6 { break; }
    }
    out
}

/// Words in a dish's name that do not tell one dish from another.
const PLAIN_WORDS: [&str; 52] = ["a", "an", "the", "and", "with", "of", "on", "in", "or", "simple", "quick", "easy", "tasty", "hearty", "classic", "style", "homemade",
    "fresh", "side", "over", "your", "some", "for", "to", "leftover", "creamy", "cheesy", "one", "pan", "pot", "dish", "dinner", "bowl", "plate",
    "spicy", "crispy", "crunchy", "garlicky", "buttery", "savory", "zesty", "tangy", "loaded", "rustic", "light", "healthy", "warm", "comforting", "delicious", "basic", "plain", "weeknight"];

/// A word as it is compared: without its plural, a pasta by any shape as pasta, a way of
/// cooking in one form ("scrambled eggs" and "egg scramble").
fn stem(word: &str) -> String {
    let w = match word {
        "spaghetti" | "penne" | "macaroni" | "linguine" | "fettuccine" | "rigatoni" | "fusilli" | "noodles" | "noodle" => "pasta",
        "scrambled" => "scramble", "baked" => "bake", "roasted" => "roast", "fried" => "fry", "mashed" => "mash", "grilled" => "grill",
        "sautéed" | "sauteed" => "saute", "toasted" => "toast", "omelette" => "omelet", "cheese" => "cheese", other => other,
    };
    for (end, put) in [("ies", "y"), ("oes", "o"), ("es", ""), ("s", "")] {
        if let Some(root) = w.strip_suffix(end) { if root.chars().count() >= 3 { return format!("{root}{put}"); } }
    }
    w.to_string()
}

fn words_of(text: &str) -> HashSet<String> {
    text.to_lowercase().split(|c: char| !c.is_alphabetic()).filter(|w| w.len() > 1 && !PLAIN_WORDS.contains(w)).map(stem).collect()
}

/// The name of a suggestion that has the list's form ("Name: one sentence"); nothing for a
/// reply in the model's own words.
fn name_of(suggestion: &str) -> Option<String> {
    let mut lines = suggestion.trim().lines();
    let (first, more) = (lines.next()?, lines.next());
    if more.is_some() || !first.contains(':') { return None; }
    read_ideas(first).into_iter().next().and_then(|i| i.split_once(':').map(|(n, _)| n.to_string()))
}

/// Of a reply in the model's own words, the sentences that suggest: the first, and any that
/// offers a second choice ("Or try the tacos.", "If you prefer, a quick salmon."). A later
/// sentence that only says what to serve with it makes no dish a repeat.
fn suggesting_part(reply: &str) -> String {
    let t = without_the_kitchen_line(reply);
    let mut out = String::new();
    for (i, s) in t.split_inclusive(|c| c == '.' || c == '\n' || c == '?' || c == '!').enumerate() {
        let l = s.trim().to_lowercase();
        if i == 0 || l.starts_with("or ") || l.contains(" or ") || l.contains("prefer") || l.contains("you can also") || l.contains("you could also") || l.starts_with("another") || l.contains("alternatively") || l.starts_with("- ") {
            out.push_str(s); out.push(' ');
        }
    }
    out
}

/// A reply in the model's own words, without a first line that only lists the kitchen
/// ("You have: eggs, bread, bacon."): every dish would be found in it.
fn without_the_kitchen_line(reply: &str) -> String {
    let t = reply.trim();
    match t.split_once('\n') {
        Some((first, rest)) if first.trim().to_lowercase().starts_with("you have") && !rest.trim().is_empty() => rest.trim().to_string(),
        _ => t.to_string(),
    }
}

/// Is `idea` a dinner already suggested by `earlier`? Two lines of a list are the same dinner
/// when the telling words of one name are all in the other ("Pasta with ground beef" and
/// "Pasta with ground beef and onions"). Against a reply in the model's own words, when all
/// the telling words of the idea's name are somewhere in it: a dish that reply only mentioned
/// as a second choice counts as suggested too. And any two that begin with the same words.
pub fn same_dinner(idea: &str, earlier: &str) -> bool {
    let start = |s: &str| -> String { s.trim().to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ').take(40).collect() };
    if start(idea).chars().count() >= 20 && start(idea) == start(earlier) { return true; }
    let name = name_of(idea).unwrap_or_else(|| idea.to_string());
    let w = words_of(&name);
    if w.is_empty() { return false; }
    match name_of(earlier) {
        Some(n) => {
            // Two lines of a list made the same way are one dinner under two names.
            let how = |s: &str| -> String { s.split_once(':').map_or("", |(_, h)| h).to_lowercase().chars().filter(|c| c.is_alphanumeric()).take(30).collect() };
            if how(idea).chars().count() == 30 && how(idea) == how(earlier) { return true; }
            let e = words_of(&n); !e.is_empty() && (w.is_subset(&e) || e.is_subset(&w))
        }
        None => w.is_subset(&words_of(&suggesting_part(earlier))),
    }
}

/// Foods a dinner may always name: every kitchen has them, or they are not what a dish is made of.
const ALWAYS: [&str; 14] = ["peppers", "stock", "stock cubes", "ice", "tea", "coffee", "sugar", "flour", "olive oil", "vegetable oil", "vinegar", "honey", "baking powder", "baking soda"];
/// Common foods the Kitchen kit's tick lists do not name.
const MORE_FOODS: [&str; 22] = ["salmon", "turkey", "ham", "lamb", "mushrooms", "corn", "zucchini", "cauliflower", "cabbage", "avocado", "tortillas", "sweet potatoes",
    "kale", "asparagus", "green beans", "peas", "celery", "eggplant", "cod", "tilapia", "ground turkey", "quinoa"];

/// The foods the app knows by name: the Kitchen kit's cupboard, fridge and freezer lists
/// (not the spice rack: a spice is not what a dinner is made of) and a few more.
pub fn known_foods() -> Vec<String> {
    let kit = crate::kits::get("kitchen");
    kit.iter().flat_map(|k| k.questions.iter()).filter(|q| ["cupboard", "fridge", "freezer"].contains(&q.id.as_str())).flat_map(|q| q.options.iter().cloned())
        .chain(MORE_FOODS.iter().map(|s| s.to_string())).filter(|f| !ALWAYS.contains(&f.to_lowercase().as_str())).collect()
}

/// What the kitchen holds, as the kit's block tells the model: the tick lists and what was
/// bought in the last two weeks or is running low, without what is out (on the grocery list).
pub fn held_from(answers: &serde_json::Map<String, serde_json::Value>, grocery: &[crate::kits::KitItem]) -> Vec<String> {
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(crate::kits::PANTRY_DAYS)).format("%Y-%m-%d").to_string();
    let out: Vec<String> = grocery.iter().filter(|i| i.state == "needed" && !i.low).map(|i| i.name.to_lowercase()).collect();
    ["cupboard", "fridge", crate::freezer::LIST, "spices"].iter()
        .flat_map(|shelf| answers.get(*shelf).and_then(|v| v.as_str()).unwrap_or("").split(',').map(|s| s.split('×').next().unwrap_or("").trim().to_string()).collect::<Vec<_>>())
        .chain(grocery.iter().filter(|i| (i.state == "bought" && i.last_bought.as_deref().map_or(false, |d| d >= cutoff.as_str())) || (i.state == "needed" && i.low)).map(|i| i.name.clone()))
        .filter(|n| !n.is_empty() && !out.contains(&n.to_lowercase())).collect()
}

fn all_words(text: &str) -> HashSet<String> {
    text.to_lowercase().split(|c: char| !c.is_alphabetic()).filter(|w| w.len() > 1).map(stem).collect()
}

/// The known foods `text` names that the kitchen does not hold. A food is held when its
/// words are among the words of what the kitchen holds ("chicken" with chicken thighs there).
fn missing(text: &str, foods: &[String], held: &HashSet<String>) -> Vec<String> {
    let said = all_words(text);
    let mut out: Vec<String> = Vec::new();
    for f in foods {
        let w = all_words(f);
        if !w.is_empty() && w.is_subset(&said) && !w.is_subset(held) && !out.contains(f) { out.push(f.clone()); }
    }
    out
}

/// Can the dinner be made from the kitchen? Not when its name has a known food the kitchen
/// does not hold, nor when its sentence needs two or more of them (one may be a pat of
/// butter). An empty `held` (a kitchen never filled in) lets everything through.
pub fn makeable(idea: &str, foods: &[String], held: &[String]) -> bool {
    if held.is_empty() { return true; }
    let mut held: HashSet<String> = held.iter().flat_map(|h| all_words(h)).collect();
    // A kind stands for its family: salmon in the kitchen is fish, cheddar is cheese.
    for (family, kinds) in [("fish", &["salmon", "cod", "tilapia", "tuna", "trout", "halibut", "haddock"][..]), ("cheese", &["cheddar", "parmesan", "mozzarella", "feta", "swiss", "gouda", "provolone"][..])] {
        if kinds.iter().any(|k| held.contains(*k)) { held.insert(family.to_string()); }
    }
    let (name, how) = idea.split_once(':').unwrap_or((idea, ""));
    missing(name, foods, &held).is_empty() && missing(how, foods, &held).len() < 2
}

/// From the model's list: the dinner to show now, and the others to keep. Dropped first:
/// every dinner the kitchen cannot make (`foods`, `held`: known_foods and held_from), every
/// dinner in `suggested` (the replies since the dinner question) and every double.
/// When no line has the list's form, the answer stands as the model wrote it, unless it
/// repeats an earlier suggestion or declines; then, and when every line was dropped, NO_MORE.
pub fn shown_and_kept(reply: &str, suggested: &[String], foods: &[String], held: &[String]) -> (String, Vec<String>) {
    let read = read_ideas(reply);
    let mut fresh: Vec<String> = Vec::new();
    for idea in &read {
        if !makeable(idea, foods, held) || suggested.iter().any(|s| same_dinner(idea, s)) || fresh.iter().any(|f| same_dinner(idea, f)) { continue; }
        fresh.push(idea.clone());
    }
    if !fresh.is_empty() { let first = fresh.remove(0); return (first, fresh); }
    let own = reply.trim();
    let declines = { let l = plain(own); ["i have nothing", "i don't have", "i do not have", "i can't", "i cannot", "nothing ", "sorry", "there is nothing", "there's nothing"].iter().any(|p| l.starts_with(p)) };
    if read.is_empty() && !own.is_empty() && !declines && !suggested.iter().any(|s| same_dinner(own, s)) { return (own.to_string(), Vec::new()); }
    (NO_MORE.to_string(), Vec::new())
}

// ---- The dinners kept for a conversation ----

struct Kept { ideas: Vec<String>, at: Instant }

/// A kept dinner is offered for this long: the kitchen changes, and so does the evening.
const KEPT_FOR: Duration = Duration::from_secs(3 * 60 * 60);

static KEPT: Mutex<Option<HashMap<String, Kept>>> = Mutex::new(None);

fn with_kept<R>(f: impl FnOnce(&mut HashMap<String, Kept>) -> R) -> R {
    let mut guard = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    map.retain(|_, k| k.at.elapsed() < KEPT_FOR && !k.ideas.is_empty());
    f(map)
}

/// Keep these dinners for the conversation, in place of any kept before.
pub fn keep(conversation: &str, ideas: Vec<String>) {
    with_kept(|map| {
        if ideas.is_empty() { map.remove(conversation); } else { map.insert(conversation.to_string(), Kept { ideas, at: Instant::now() }); }
    });
}

/// The next kept dinner for the conversation that is none of `suggested`, taken off the kept
/// ones. Nothing when none is kept.
pub fn next_kept(conversation: &str, suggested: &[String]) -> Option<String> {
    with_kept(|map| {
        let kept = map.get_mut(conversation)?;
        while !kept.ideas.is_empty() {
            let idea = kept.ideas.remove(0);
            if !suggested.iter().any(|s| same_dinner(&idea, s)) { return Some(idea); }
        }
        None
    })
}

/// How many dinners are kept for the conversation.
pub fn kept_count(conversation: &str) -> usize {
    with_kept(|map| map.get(conversation).map_or(0, |k| k.ideas.len()))
}

/// A new dinner question starts over: the dinners kept for the conversation are dropped.
pub fn forget(conversation: &str) {
    with_kept(|map| { map.remove(conversation); });
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASKED: &str = "What can I make tonight from what I have?";
    fn said(list: &[&str]) -> Vec<String> { list.iter().map(|s| s.to_string()).collect() }
    fn turns(list: &[(&str, &str)]) -> Vec<(String, String)> { list.iter().map(|(r, t)| (r.to_string(), t.to_string())).collect() }

    // The same sentences as src/utils/dinnerAsk.test.js.
    #[test]
    fn asking_what_to_make_is_told_from_other_kitchen_talk() {
        for m in [ASKED, "what should I cook?", "What\u{2019}s for dinner tonight?", "what can we make with this", "any idea what to make"] { assert!(asks_what_to_make(m), "{m}"); }
        for m in ["what do I have in the kitchen right now?", "can I make pancakes?", "I'm making chili tonight", "we're out of eggs", ELSE_MESSAGE] { assert!(!asks_what_to_make(m), "{m}"); }
    }

    #[test]
    fn the_words_that_ask_for_a_different_dinner() {
        for m in [ELSE_MESSAGE, "Something else", "something different, please", "What else can I make tonight?", "Another idea?", "A different dinner"] { assert!(wants_something_else(m), "{m}"); }
        for m in ["Anything else I need for it?", "How long does it take?", "that was too salty", "I want something else to drink", ""] { assert!(!wants_something_else(m), "{m}"); }
    }

    #[test]
    fn a_request_follows_a_dinner_question_however_often_it_is_made() {
        assert!(follows_a_dinner_question(ELSE_MESSAGE, &said(&[ASKED])));
        assert!(follows_a_dinner_question(ELSE_MESSAGE, &said(&["hello", ASKED])));
        assert!(follows_a_dinner_question("something different", &said(&[ASKED, ELSE_MESSAGE, ELSE_MESSAGE, ELSE_MESSAGE])));
        // Not when something else was talked about since, and not with no dinner asked for.
        assert!(!follows_a_dinner_question(ELSE_MESSAGE, &said(&[ASKED, "what's the weather"])));
        assert!(!follows_a_dinner_question(ELSE_MESSAGE, &said(&[])));
        assert!(!follows_a_dinner_question("Something else", &said(&["add marinara to my kitchen"])));
        assert!(!follows_a_dinner_question("How long does it take?", &said(&[ASKED])));
    }

    #[test]
    fn the_devices_model_is_asked_for_a_list_and_a_cloud_model_for_one_dish() {
        let asked = said(&[ASKED]);
        assert_eq!(note(ELSE_MESSAGE, &asked, false), Some(LIST_NOTE));
        assert_eq!(note("something else", &asked, false), Some(LIST_NOTE));
        assert_eq!(note("What else can I make tonight?", &asked, false), Some(LIST_NOTE));
        assert_eq!(note(ELSE_MESSAGE, &asked, true), Some(ELSE_NOTE));
        // A wish in the request: the model answers it in its own words, on the device too.
        assert_eq!(note("Something else with the ground beef", &asked, false), Some(ELSE_NOTE));
        assert_eq!(note("something else, vegetarian this time", &asked, false), Some(ELSE_NOTE));
        assert_eq!(note(ELSE_MESSAGE, &said(&["what's the weather"]), false), None);
        assert_eq!(note("thanks", &asked, false), None);
        // The button's message is the Kitchen kit's by its own words, with nothing said before it.
        let kitchen = crate::kits::get("kitchen").unwrap();
        let sent = crate::kits::route_kits(&[kitchen], ELSE_MESSAGE, &[], &HashMap::new(), &|_, _| Some(0.0));
        assert_eq!(sent.len(), 1, "the button's message must reach the Kitchen kit: {sent:?}");
    }

    #[test]
    fn the_dinners_suggested_so_far_are_the_replies_since_the_dinner_question() {
        let t = turns(&[("user", "hello"), ("assistant", "Hi."), ("user", ASKED), ("assistant", "You can make chili."), ("user", ELSE_MESSAGE), ("assistant", "Tacos: warm the tortillas.")]);
        assert_eq!(suggested_so_far(ELSE_MESSAGE, &t), Some(said(&["You can make chili.", "Tacos: warm the tortillas."])));
        assert_eq!(suggested_so_far(ELSE_MESSAGE, &t[..4]), Some(said(&["You can make chili."])));
        // The app's own "no other ideas" and a failed reply are no suggestions.
        let more = turns(&[("user", ASKED), ("assistant", "You can make chili."), ("user", ELSE_MESSAGE), ("assistant", NO_MORE), ("user", ELSE_MESSAGE), ("assistant", "Error: the model stopped.")]);
        assert_eq!(suggested_so_far(ELSE_MESSAGE, &more), Some(said(&["You can make chili."])));
        // No dinner question behind it, or another subject since.
        assert_eq!(suggested_so_far(ELSE_MESSAGE, &turns(&[("user", "what's the weather"), ("assistant", "Sunny.")])), None);
        assert_eq!(suggested_so_far(ELSE_MESSAGE, &turns(&[("user", ASKED), ("assistant", "Chili."), ("user", "how long does it take?"), ("assistant", "An hour.")])), None);
        assert_eq!(suggested_so_far("thanks", &t), None);
    }

    #[test]
    fn the_lines_of_a_list_are_read_however_the_model_dresses_them() {
        let plain = "Taco salad: Cook the ground beef with onions and mix with rice.\nPasta with sauce: Cook pasta with canned tomatoes and garlic.\nScrambled eggs with potatoes: Beat the eggs and scramble them with diced potatoes.";
        assert_eq!(read_ideas(plain).len(), 3);
        assert_eq!(read_ideas(plain)[0], "Taco salad: Cook the ground beef with onions and mix with rice.");
        // Numbers, bullets, bold, a label, the model's own name, a lead-in.
        let dressed = "1. **Taco salad**: Cook the ground beef with onions.\n- Dish 2: Pasta with sauce: cook pasta with canned tomatoes.\nZynkbot: You can make a simple omelet: whisk the eggs and fry them in butter.\nOr try a black bean taco: warm the beans and fill the tortillas.";
        assert_eq!(read_ideas(dressed), said(&["Taco salad: Cook the ground beef with onions.", "Pasta with sauce: cook pasta with canned tomatoes.", "Simple omelet: whisk the eggs and fry them in butter.", "Black bean taco: warm the beans and fill the tortillas."]));
        // What is no dish is passed over: the kitchen's contents, a heading, a marker, a line with no sentence.
        let other = "You have: eggs, bread, bacon, potatoes.\nCan make:\nMEMORY: no\n[kit:grocery add | milk]\nWEB_SEARCH_NEEDED: dinner ideas for tonight\nOmelet: yes\nBacon hash: fry the potatoes and bacon with the onions.";
        assert_eq!(read_ideas(other), said(&["Bacon hash: fry the potatoes and bacon with the onions."]));
        // A line with no colon is a dinner after a label or a lead-in; its first sentence is the name.
        assert_eq!(read_ideas("Dish: Baked chicken thighs with garlic butter and broccoli.\nDish: Scrambled eggs with potatoes and onions."), said(&["Baked chicken thighs with garlic butter and broccoli.", "Scrambled eggs with potatoes and onions."]));
        assert_eq!(read_ideas("You can make a simple egg and broccoli scramble. Use the eggs, broccoli and a bit of butter."), said(&["Simple egg and broccoli scramble: Use the eggs, broccoli and a bit of butter."]));
        assert!(read_ideas("It is quick and uses what you have.").is_empty());
        assert!(read_ideas("").is_empty());
    }

    #[test]
    fn a_dinner_already_suggested_is_known_by_its_name() {
        let first = "You can make a simple chicken and broccoli stir-fry with a bit of butter and garlic. It's quick, or try the tacos.";
        assert!(same_dinner("Chicken and broccoli stir-fry: Cook the chicken, add the broccoli.", first));
        assert!(same_dinner("Tacos: warm the tortillas and fill them.", first), "a second choice the reply mentioned");
        assert!(!same_dinner("Beef and tomato pasta: Brown the beef, add the tomatoes.", first));
        // Two lines of a list: near twins by their names, whichever is the longer.
        assert!(same_dinner("Pasta with ground beef: brown the beef.", "Pasta with ground beef and onions: brown the beef with the onions."));
        assert!(same_dinner("Pasta with ground beef and onions: brown the beef with the onions.", "Pasta with ground beef: brown the beef."));
        assert!(same_dinner("Scrambled egg with potato: cook them together.", "Scrambled eggs with potatoes: beat the eggs."));
        assert!(!same_dinner("Pasta with sauce: cook the pasta.", "Pasta with ground beef: brown the beef, serve over pasta with sauce."), "the how-to of a list line does not count, its name does");
        // What a reply only serves on the side makes no dish a repeat.
        assert!(!same_dinner("Chicken and rice bowl: heat the chicken.", "You can make a simple chicken and broccoli stir-fry with butter and garlic. Use the chicken thighs and the broccoli. Serve with rice on top."));
        assert!(same_dinner("Salmon with lemon sauce: sear the salmon.", "You can make a simple pasta with mushrooms. If you prefer, try a quick salmon with lemon-olive oil sauce and greens."));
        // A reply that begins by listing the kitchen does not make every dish a repeat.
        assert!(!same_dinner("Bacon and potato hash: fry them together.", "You have: eggs, bread, bacon, potatoes, cheddar, onions.\nMake: Bacon and egg on toast with cheddar. Easy."));
        assert!(same_dinner("Bacon and egg on toast: fry the bacon.", "You have: eggs, bread, bacon, potatoes, cheddar, onions.\nMake: Bacon and egg on toast with cheddar. Easy."));
        // Word for word the same beginning.
        assert!(same_dinner("You can make a quick black bean and bell pepper stew with tortillas. Use the beans.", "You can make a quick black bean and bell pepper stew with tortillas. Use the beans, peppers and onions."));
    }

    #[test]
    fn the_first_new_dinner_is_shown_and_the_others_kept() {
        let suggested = said(&["You can make a simple chicken and broccoli stir-fry with a bit of butter and garlic."]);
        let list = "Chicken and broccoli stir-fry: Cook the chicken, add the broccoli.\nTaco salad: Cook the ground beef with onions and mix with rice.\nTaco salad: Brown the beef and toss with rice.\nPasta with sauce: Cook pasta with canned tomatoes and garlic.";
        let (shown, kept) = shown_and_kept(list, &suggested, &[], &[]);
        assert_eq!(shown, "Taco salad: Cook the ground beef with onions and mix with rice.");
        assert_eq!(kept, said(&["Pasta with sauce: Cook pasta with canned tomatoes and garlic."]));
        // Every line a repeat: the app says it has no other ideas.
        assert_eq!(shown_and_kept("Chicken and broccoli stir-fry: Cook the chicken, add the broccoli.", &suggested, &[], &[]), (NO_MORE.to_string(), vec![]));
        // No list at all: the model's own words stand, unless they repeat a suggestion, decline, or are empty.
        assert_eq!(shown_and_kept("How about a cheddar omelet with rice on the side? It takes ten minutes.", &suggested, &[], &[]).0, "Cheddar omelet with rice on the side: It takes ten minutes.");
        assert_eq!(shown_and_kept("A cheddar omelet would be good tonight, with rice on the side.", &suggested, &[], &[]).0, "A cheddar omelet would be good tonight, with rice on the side.");
        assert_eq!(shown_and_kept("You can make a simple chicken and broccoli stir-fry with a bit of butter and garlic. Enjoy.", &suggested, &[], &[]).0, NO_MORE);
        assert_eq!(shown_and_kept("I have nothing else to suggest. You already have what you have.", &suggested, &[], &[]).0, NO_MORE);
        assert_eq!(shown_and_kept("  ", &suggested, &[], &[]).0, NO_MORE);
    }

    #[test]
    fn a_dinner_the_kitchen_cannot_make_is_dropped() {
        let foods = known_foods();
        assert!(foods.iter().any(|f| f == "shrimp") && foods.iter().any(|f| f == "broccoli") && !foods.iter().any(|f| f == "cumin" || f == "olive oil"), "{foods:?}");
        let held = said(&["salmon", "spinach", "lemons", "olive oil", "pasta", "cream", "parmesan", "mushrooms", "tortillas", "black beans", "bell peppers", "sour cream"]);
        // Counted on 2026-12-17: asked for three, the model began with this one.
        assert!(!makeable("Garlic butter shrimp with steamed broccoli: Sauté garlic and butter in a pan, add shrimp and cook until pink.", &foods, &held));
        assert!(makeable("Creamy mushroom and spinach pasta: Cook pasta until al dente, then add mushrooms, spinach, garlic, and cream.", &foods, &held), "one small thing missing in the sentence is let through");
        assert!(makeable("Black bean tortilla bowl: Warm the beans with cumin and chili powder, fill the tortillas, top with cheese and salt and pepper.", &foods, &held), "spices, cheese and pepper are never missing");
        let small = said(&["chicken thighs", "broccoli", "butter", "garlic", "rice", "eggs", "cheddar"]);
        assert!(!makeable("Milk toast: Toast bread and pour milk over it.", &foods, &small));
        assert!(!makeable("Spaghetti with meat sauce: Cook the chicken thighs with garlic, onions, and tomatoes until tender.", &foods, &small), "two things missing in the sentence");
        assert!(makeable("Chicken fried rice: Fry the rice with the chicken, eggs and broccoli.", &foods, &small));
        assert!(!makeable("Cheesy baked fish: Bake cod fillets with butter, garlic, and cheddar cheese.", &foods, &small), "no fish of any kind in this kitchen");
        assert!(makeable("Fish tacos with cheese: Flake the fish into the tortillas.", &foods, &held), "salmon is fish and parmesan is cheese");
        assert!(makeable("Anything at all: with shrimp and steak.", &foods, &[]), "a kitchen never filled in drops nothing");
        // The list: the first that can be made and was not suggested is shown.
        let (shown, kept) = shown_and_kept("Garlic butter shrimp: Cook the shrimp in butter.\nMushroom pasta: Cook the pasta with the mushrooms and cream.\nSalmon tacos: Flake the salmon into the tortillas.", &[], &foods, &held);
        assert_eq!((shown.as_str(), kept.len()), ("Mushroom pasta: Cook the pasta with the mushrooms and cream.", 1));
        // What the kitchen holds: the tick lists, what was bought lately, without what is out.
        let mut answers = serde_json::Map::new();
        answers.insert("cupboard".into(), "rice, pasta".into()); answers.insert("fridge".into(), "eggs, milk".into()); answers.insert(crate::freezer::LIST.into(), "chili ×3".into());
        let item = |name: &str, state: &str, low: bool| crate::kits::KitItem { id: 1, name: name.into(), section: "other".into(), quantity: None, price: None, state: state.into(),
            last_bought: Some(chrono::Utc::now().format("%Y-%m-%d").to_string()), bought_count: 1, cart_since: None, low, due: None, repeat: None, repeat_rule: None, note: None, say: None, created_at: String::new(), updated_at: None };
        let now = held_from(&answers, &[item("bacon", "bought", false), item("milk", "needed", false), item("peanut butter", "needed", true)]);
        assert_eq!(now, said(&["rice", "pasta", "eggs", "chili", "bacon", "peanut butter"]));
    }

    #[test]
    fn near_twins_are_one_dinner() {
        // Counted on 2026-12-17: pasta under another name, a second choice with a word added, one hash under two names.
        assert!(same_dinner("Spaghetti with mushrooms and black beans: Cook the pasta.", "You can make a simple pasta with mushrooms and black beans. If you prefer, try a quick salmon."));
        assert!(same_dinner("Spicy black bean and bell pepper tortilla bowl: Heat the tortillas.", "Can make a salmon and spinach pasta with cream and parmesan, or a black bean and bell pepper tortilla bowl."));
        assert!(same_dinner("Simple cheddar and bacon hash: Cook bacon, add diced potatoes and onions, cook until tender, serve with bread.", "Bacon and potato hash: Cook bacon, add diced potatoes and onions, cook until tender, serve with toast."));
        assert!(same_dinner("Egg scramble with potatoes: Cook them.", "Scrambled eggs with potatoes: Beat the eggs."));
        assert!(!same_dinner("Beef and broccoli stir-fry: Brown the beef.", "Chicken and broccoli stir-fry: Cook the chicken."));
    }

    #[test]
    fn kept_dinners_are_handed_out_once_each_and_never_one_already_suggested() {
        let c = "test-conversation-kept";
        keep(c, said(&["Taco salad: Cook the beef.", "Pasta with sauce: Cook the pasta.", "Baked potatoes with cheddar: Bake them."]));
        assert_eq!(kept_count(c), 3);
        assert_eq!(next_kept(c, &[]).as_deref(), Some("Taco salad: Cook the beef."));
        // One that was suggested in the meantime is passed over.
        assert_eq!(next_kept(c, &said(&["Pasta with sauce: Cook the pasta."])).as_deref(), Some("Baked potatoes with cheddar: Bake them."));
        assert_eq!(next_kept(c, &[]), None);
        assert_eq!(kept_count(c), 0);
        // Another conversation has its own; a new dinner question drops them.
        keep(c, said(&["Omelet: Whisk the eggs."]));
        assert_eq!(next_kept("test-conversation-other", &[]), None);
        forget(c);
        assert_eq!(next_kept(c, &[]), None);
    }

    #[test]
    fn a_request_with_a_wish_is_not_bare() {
        for m in [ELSE_MESSAGE, "Something else", "something else please", "What else can I make tonight?", "Another idea?", "something different for dinner", "Something else from what I have"] { assert!(bare_request(m), "{m}"); }
        for m in ["Something else with the ground beef", "something else, vegetarian this time", "another idea without eggs", "Something else to drink", "thanks"] { assert!(!bare_request(m), "{m}"); }
    }
}
