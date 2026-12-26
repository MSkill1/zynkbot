//! "What can I make?" with the Kitchen kit on: a request of its own (Matt, 2026-12-20).
//!
//! Until that day the question went the way of every message: the Kitchen kit's lines were
//! put in front of the normal prompt, with the person's memories and the conversation, and
//! the model suggested one or two dishes. Matt: "when you are specifically asking for what
//! meal you can make from the kitchen, you just send a special prompt that contains these
//! things, not the standard prompt altered", and: the request "sends what you've got in your
//! kitchen, leftovers, frozen, etc., what's in your cupboard, all that stuff, and then just
//! asks, what can we make with this? Or maybe if I just need 1 or 2 ingredients, it says this
//! is what you would need. Maybe proposes 3 meals."
//!
//! So:
//!   1. The question is the one sentence the Kitchen window's "What can I make tonight?"
//!      button sends (ASK_MESSAGE), and nothing else (Matt, later the same day: "when someone
//!      wants to have the model suggest what it can make, you have to open the app and tap
//!      the button"). In any other words, typed or spoken, it is an ordinary message. The
//!      button's sentence gets one prompt of its own (prompt): what the kitchen holds now
//!      (kitchen_now), what the person told the kit about how they eat (cook_lines), with the
//!      Diet snap-in on what is left of the day and its way of eating, for a cloud model the
//!      names of the saved recipes, and the request for three meals. Nothing else goes along:
//!      no memories, no earlier turns, no other kit's lines, no dishes made before.
//!   2. A cloud model writes the three lines and is shown as it writes. It may propose a meal
//!      that needs one or two things the kitchen does not hold, and says which ("you can make
//!      chicken parmesan if you get breadcrumbs").
//!   3. The model on the device names food the kitchen does not hold (asked for three, it
//!      reached for shrimp and broccoli in a kitchen with neither, 2026-12-17). Its answer is
//!      read by the app before any of it is shown (shown): a meal whose name has a food the
//!      kitchen does not hold is dropped, and one whose making needs one or two such foods
//!      gets the app's own sentence, "You would need ...".
//!   4. The "Something else" button under the reply sends its own sentence (ELSE_MESSAGE) and
//!      brings three others: the meals proposed since the question are named in the prompt as
//!      not to be repeated, and the app drops any that comes back from the device's model
//!      (same_dinner). That model answers the same prompt with the same words (it draws with a
//!      fixed seed; tester Mike on beta 2 got the same dinner each time), so the names in the
//!      prompt are what makes the next answer another one. When nothing new comes back the
//!      app says so (NO_MORE).
//! Nothing proposed is put on the Grocery list, by any model: "These are just proposals."
//!
//! The page shows the "Something else" button by the same two sentences (src/utils/dinnerAsk.js).

use std::collections::HashSet;

/// What the Kitchen window's "What can I make tonight?" button sends: the sentence of the
/// kit's own prompt (kits/kitchen.json, read by KitchenModal.jsx; a test keeps them the same).
pub const ASK_MESSAGE: &str = "What can I make tonight from what I have?";

/// What the "Something else" button under the reply sends.
pub const ELSE_MESSAGE: &str = "Something else for tonight, please.";

/// What the app says when nothing new came back. The page shows no button under it.
pub const NO_MORE: &str = "I have no other dinner ideas from what is in your kitchen right now. Tell me what you feel like eating and I will work from that.";

fn plain(message: &str) -> String { message.trim().to_lowercase().replace(['\u{2019}', '\u{2018}'], "'") }

/// Is this the sentence the Kitchen's button sends? Only that sentence is the request. The
/// question in any other words ("what should I cook", "what's for dinner") is an ordinary
/// message, answered the usual way.
pub fn asks_what_to_make(message: &str) -> bool { message.trim() == ASK_MESSAGE }

/// Is this the sentence the "Something else" button sends?
pub fn wants_something_else(message: &str) -> bool { message.trim() == ELSE_MESSAGE }

/// Does "Something else" follow the button's question? `earlier`: the person's messages
/// before this one, oldest first. The button may be pressed again and again; before the
/// presses there must be the question. Without it the sentence is an ordinary message.
pub fn follows_a_dinner_question(message: &str, earlier: &[String]) -> bool {
    if !wants_something_else(message) { return false; }
    let mut i = earlier.len();
    while i > 0 && wants_something_else(&earlier[i - 1]) { i -= 1; }
    i > 0 && asks_what_to_make(&earlier[i - 1])
}

/// The question this message belongs to: itself when it is the button's question, or the
/// question that "Something else" follows. None for any other message.
pub fn question_of<'a>(message: &'a str, earlier: &'a [String]) -> Option<&'a str> {
    if asks_what_to_make(message) { return Some(message); }
    if !follows_a_dinner_question(message, earlier) { return None; }
    earlier.iter().rev().find(|m| asks_what_to_make(m)).map(|m| m.as_str())
}

/// The meals proposed so far in the run of messages this one continues, oldest first: each
/// line of every reply since the question what to make, or the reply whole when it holds no
/// such line. `turns`: the conversation before this message, each (role, text). Empty for the
/// question itself, and for a message that is no request for something else after one.
pub fn proposed_so_far(message: &str, turns: &[(String, String)]) -> Vec<String> {
    if asks_what_to_make(message) || !wants_something_else(message) { return Vec::new(); }
    let mut replies: Vec<&str> = Vec::new();
    let mut asked = false;
    for (role, text) in turns.iter().rev() {
        if role.eq_ignore_ascii_case("user") {
            if asks_what_to_make(text) { asked = true; break; }
            if !wants_something_else(text) { return Vec::new(); }
        } else if role.eq_ignore_ascii_case("assistant") {
            let t = text.trim();
            if !t.is_empty() && t != NO_MORE && !t.starts_with("Error:") { replies.push(t); }
        }
    }
    if !asked { return Vec::new(); }
    replies.reverse();
    replies.into_iter().flat_map(|r| { let lines = read_ideas(r); if lines.is_empty() { vec![r.to_string()] } else { lines } }).collect()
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
                // No sentence ends in it: the name stops where the making begins ("One-pan
                // chicken parmesan, using the chicken breasts ...; toss the pasta ...").
                None => match [(", using ", 2), ("; ", 2), (" \u{2013} ", 5), (" \u{2014} ", 5), (" - ", 3)].iter().filter_map(|(sep, skip)| l.find(sep).map(|at| (at, *skip))).min() {
                    Some((at, skip)) => {
                        let how = l[at + skip..].trim();
                        let mut c = how.chars();
                        (l[..at].trim().to_string(), c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default())
                    }
                    None => (l.trim_end_matches('.').trim().to_string(), String::new()),
                },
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
            // Two lines of a list made the same way are one dinner under two names. The same
            // way: letter for letter over four fifths of the shorter making. By the first 30
            // letters alone an omelet was the twin of a curry and a pasta of a fried rice, two
            // pairs of the three found in 50 lists of the device's model (2026-12-20): many
            // dishes begin "Sauté onions and garlic in".
            let how = |s: &str| -> Vec<char> { s.split_once(':').map_or("", |(_, h)| h).to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect() };
            let (a, b) = (how(idea), how(earlier));
            let alike = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
            let shorter = a.len().min(b.len());
            if shorter >= 30 && alike * 5 >= shorter * 4 { return true; }
            let e = words_of(&n); !e.is_empty() && (w.is_subset(&e) || e.is_subset(&w))
        }
        None => w.is_subset(&words_of(&suggesting_part(earlier))),
    }
}

/// Foods a dinner may always name: every kitchen has them, or they are not what a dish is made of.
const ALWAYS: [&str; 14] = ["peppers", "stock", "stock cubes", "ice", "tea", "coffee", "sugar", "flour", "olive oil", "vegetable oil", "vinegar", "honey", "baking powder", "baking soda"];
/// Common foods the Kitchen kit's tick lists do not name.
const MORE_FOODS: [&str; 24] = ["salmon", "turkey", "ham", "lamb", "mushrooms", "corn", "zucchini", "cauliflower", "cabbage", "avocado", "tortillas", "sweet potatoes",
    "kale", "asparagus", "green beans", "peas", "celery", "eggplant", "cod", "tilapia", "ground turkey", "quinoa", "breadcrumbs", "bread crumbs"];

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

/// What a meal needs that the kitchen does not hold, of the foods the app knows by name
/// (`foods`, `held`: known_foods and held_from). None when the meal is not one to propose:
/// its name has such a food (a shrimp dish in a kitchen with no shrimp), or its making needs
/// more than two. What it is only served with does not count. An empty `held` (a kitchen
/// never filled in) lets everything through.
pub fn lacking(idea: &str, foods: &[String], held: &[String]) -> Option<Vec<String>> {
    if held.is_empty() { return Some(Vec::new()); }
    let mut held: HashSet<String> = held.iter().flat_map(|h| all_words(h)).collect();
    // A kind stands for its family: salmon in the kitchen is fish, cheddar is cheese.
    for (family, kinds) in [("fish", &["salmon", "cod", "tilapia", "tuna", "trout", "halibut", "haddock"][..]), ("cheese", &["cheddar", "parmesan", "mozzarella", "feta", "swiss", "gouda", "provolone"][..])] {
        if kinds.iter().any(|k| held.contains(*k)) { held.insert(family.to_string()); }
    }
    let (name, how) = idea.split_once(':').unwrap_or((idea, ""));
    if !missing(name, foods, &held).is_empty() { return None; }
    // What a meal is only served with, or may have on top, is not what it needs: "Serve with
    // tortillas or bread on the side." in a kitchen with tortillas asks for no bread.
    let made: String = how.split_inclusive(|c| c == '.' || c == ';').map(|part| {
        let low = part.to_lowercase();
        let cut = ["serve with", "served with", "serve alongside", "with a side of", "on the side", "garnish", "optional", "if desired", "if you like", "if you have"].iter().filter_map(|w| low.find(w)).min();
        cut.and_then(|at| part.get(..at)).unwrap_or(part)
    }).collect();
    let all = missing(&made, foods, &held);
    // One thing under two names is one thing: "ground beef" and "beef".
    let need: Vec<String> = all.iter().filter(|f| { let w = all_words(f); !all.iter().any(|o| o != *f && { let ow = all_words(o); w.is_subset(&ow) && w.len() < ow.len() }) }).cloned().collect();
    if need.len() > 2 { None } else { Some(need) }
}

/// A meal as it is shown, with the app's sentence on what would have to be bought.
fn with_need(idea: &str, need: &[String]) -> String {
    let things = match need { [] => return idea.to_string(), [one] => one.to_lowercase(), many => many.iter().map(|n| n.to_lowercase()).collect::<Vec<_>>().join(" and ") };
    let base = idea.trim_end();
    format!("{base}{} You would need {things}.", if base.ends_with(['.', '!', '?']) { "" } else { "." })
}

/// What the app shows of the answer the model on the device wrote: up to three meals, each a
/// paragraph of its own. Dropped first: every meal the kitchen cannot make (lacking), every
/// meal in `proposed` (proposed_so_far) and every double. A meal that lacks one or two things
/// says so in the app's words. When no line has the list's form, the answer stands as the
/// model wrote it, unless it repeats an earlier proposal or declines; then, and when every
/// line was dropped, NO_MORE.
pub fn shown(reply: &str, proposed: &[String], foods: &[String], held: &[String]) -> String {
    let read = read_ideas(reply);
    let mut fresh: Vec<&String> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for idea in &read {
        if proposed.iter().any(|s| same_dinner(idea, s)) || fresh.iter().any(|f| same_dinner(idea, f)) { continue; }
        let Some(need) = lacking(idea, foods, held) else { continue };
        fresh.push(idea);
        out.push(with_need(idea, &need));
        if out.len() == 3 { break; }
    }
    if !out.is_empty() { return out.join("\n\n"); }
    let own = reply.trim();
    let declines = { let l = plain(own); ["i have nothing", "i don't have", "i do not have", "i can't", "i cannot", "nothing ", "sorry", "there is nothing", "there's nothing"].iter().any(|p| l.starts_with(p)) };
    if read.is_empty() && !own.is_empty() && !declines && !proposed.iter().any(|s| same_dinner(own, s)) { return own.to_string(); }
    NO_MORE.to_string()
}

// ---- The request's own prompt ----

/// An answer the person gave that says nothing: "none", "no", an empty box.
fn says_nothing(answer: &str) -> bool {
    ["", "none", "no", "nope", "nothing", "n/a", "na", "-"].contains(&answer.trim().trim_end_matches('.').to_lowercase().as_str())
}

/// A shelf's entry by its name alone, as the Grocery list has it: "hamburger (1 lb) ×6" is hamburger.
fn entry_name(entry: &str) -> String {
    let n = entry.split('×').next().unwrap_or("").trim();
    match n.rfind('(') { Some(at) if n.ends_with(')') => n[..at].trim().to_lowercase(), _ => n.to_lowercase() }
}

/// What the kitchen holds now, as the request's prompt lists it: the four shelves without
/// what is out (on the Grocery list and not marked as still there), what was bought in the
/// last two weeks and is on no shelf, what is running low, and the leftovers. The app does
/// the subtracting: the model is given no "out of" line to reckon with. Empty when the
/// kitchen was never filled in.
pub fn kitchen_now(answers: &serde_json::Map<String, serde_json::Value>, grocery: &[crate::kits::KitItem], meals: &[crate::meals::Meal]) -> String {
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(crate::kits::PANTRY_DAYS)).format("%Y-%m-%d").to_string();
    let out: Vec<String> = grocery.iter().filter(|i| i.state == "needed" && !i.low).map(|i| i.name.to_lowercase()).collect();
    let mut lines: Vec<String> = Vec::new();
    let mut shelved: Vec<String> = Vec::new();
    for (shelf, label) in [("cupboard", "Cupboard"), ("fridge", "Fridge"), (crate::freezer::LIST, "Freezer (×N after a thing is how many of it)"), ("spices", "Spice rack")] {
        let have: Vec<&str> = answers.get(shelf).and_then(|v| v.as_str()).unwrap_or("").split(',').map(str::trim)
            .filter(|e| !e.is_empty() && !out.contains(&entry_name(e))).collect();
        shelved.extend(have.iter().map(|e| entry_name(e)));
        if !have.is_empty() { lines.push(format!("{label}: {}.", have.join(", "))); }
    }
    let bought: Vec<&str> = grocery.iter().filter(|i| i.state == "bought" && i.last_bought.as_deref().map_or(false, |d| d >= cutoff.as_str()) && !shelved.contains(&i.name.to_lowercase())).map(|i| i.name.as_str()).collect();
    if !bought.is_empty() { lines.push(format!("Bought in the last two weeks: {}.", bought.join(", "))); }
    let low: Vec<&str> = grocery.iter().filter(|i| i.state == "needed" && i.low && !shelved.contains(&i.name.to_lowercase())).map(|i| i.name.as_str()).collect();
    if !low.is_empty() { lines.push(format!("Running low, still some: {}.", low.join(", "))); }
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let left: Vec<String> = meals.iter().filter(|m| crate::meals::has_leftovers(m, &today)).map(|m| {
        match chrono::NaiveDate::parse_from_str(&m.made, "%Y-%m-%d") { Ok(d) => format!("{} (made {})", m.name, d.format("%A")), Err(_) => m.name.clone() }
    }).collect();
    if !left.is_empty() { lines.push(format!("Leftovers in the fridge, cooked and ready: {}.", left.join(", "))); }
    lines.join("\n")
}

/// What the person told the Kitchen kit about how they eat and whom they cook for; an answer
/// that says nothing is left out. `limits`: whether a way of eating, an allergy or a refusal
/// is among them.
pub fn cook_lines(answers: &serde_json::Map<String, serde_json::Value>) -> (String, bool) {
    let said = |id: &str| answers.get(id).and_then(|v| v.as_str()).map(|a| a.trim().trim_end_matches('.').to_string()).filter(|a| !says_nothing(a));
    let mut lines: Vec<String> = Vec::new();
    if let Some(a) = said("diet") { lines.push(format!("Way of eating: {a}.")); }
    if let Some(a) = said("allergies") { lines.push(format!("Allergic or intolerant to: {a}.")); }
    if let Some(a) = said("refuse") { lines.push(format!("Will not eat: {a}.")); }
    let limits = !lines.is_empty();
    if let Some(a) = said("household") { lines.push(format!("Cooking for: {a}.")); }
    (lines.join("\n"), limits)
}

/// The label the question stands under: a model on the device is given the prompt in two
/// halves, split there (local_models::split_engine_prompt), as the engine's own prompts are.
fn question_label(on_device: bool) -> &'static str { if on_device { "USER'S MESSAGE:" } else { "USER'S QUESTION:" } }

/// What is asked of a cloud model. It may propose a meal that lacks one or two things, and
/// says which: "you can make chicken parmesan if you get breadcrumbs" (Matt, 2026-12-20).
const ASK_CLOUD: &str = "Propose three different meals they can make from what the kitchen holds. Leftovers and frozen dishes count as food: use them where they fit. Most meals should need nothing more. Where a meal cannot be made without one or two foods the kitchen does not hold, end its line with them, as in \"You would need breadcrumbs.\" Say that only of food, never of equipment, a side or a garnish, and never propose a meal that lacks more than two. These are proposals only: put nothing on any list. Write one line per meal with an empty line between, and nothing else, in this form:\nName of the meal: how it is made, in one or two sentences.";

/// What is asked of the model on the device: the list's form the app reads (read_ideas).
const ASK_DEVICE: &str = "Reply with a list of three different dishes they can make from what the kitchen holds. One dish per line, in this form:\nName of the dish: one sentence on how to make it.\nWrite only the three lines.";

/// A meal by its name, for the line that says what was proposed already.
fn named(proposal: &str) -> String {
    name_of(proposal).unwrap_or_else(|| proposal.split(|c| c == '.' || c == '\n').next().unwrap_or("").chars().take(80).collect::<String>().trim().to_string())
}

/// The request as the chat code carries it from the question to the reply.
pub struct Request {
    /// What goes to the model in place of the usual prompt.
    pub prompt: String,
    /// The meals proposed since the question (proposed_so_far).
    pub proposed: Vec<String>,
    /// What the kitchen holds, for the app's reading of the device model's answer (lacking).
    pub held: Vec<String>,
    /// Whether what is left of the day in the food log went along.
    pub with_day: bool,
}

/// The request for this message, when it is one: the Kitchen kit is on, the message is the
/// button's question or "Something else" after it, and the kitchen holds something. `turns`:
/// the conversation before the message, each (role, text). `on_device`: the model on the
/// device answers, false for a cloud model.
pub async fn request(pool: &sqlx::SqlitePool, user_id: &str, message: &str, turns: &[(String, String)], on_device: bool) -> Option<Request> {
    let earlier: Vec<String> = turns.iter().filter(|(role, _)| role.eq_ignore_ascii_case("user")).map(|(_, text)| text.clone()).collect();
    question_of(message, &earlier)?;
    if !crate::kits::is_enabled(pool, "kitchen").await { return None; }
    let answers = crate::kits::answers(pool, "kitchen").await;
    let grocery = crate::kits::list_items(pool, user_id, "grocery").await;
    // A thing in the fridge or the freezer that waits for "Still there?" is not proposed from
    // until the person has answered (kitchen_since.rs): it is not among what the kitchen holds here.
    let (answers, grocery, waiting) = crate::kitchen_since::for_suggesting(pool, &answers, &grocery).await;
    if waiting > 0 { println!("[Kits] kitchen: {} thing(s) wait for \"Still there?\" and are left out of this request", waiting); }
    let meals = crate::meals::list(pool, user_id).await;
    // A dish left over is in the kitchen like anything else: "leftover chicken soup" is not a
    // meal that lacks chicken.
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut held = held_from(&answers, &grocery);
    held.extend(meals.iter().filter(|m| crate::meals::has_leftovers(m, &today)).map(|m| m.name.clone()));
    let mut cook = cook_lines(&answers);
    // With the Diet snap-in on: what is left of the day (Matt, 2026-12-20), and the way of
    // eating told to it when the Kitchen kit was told none.
    let mut day_left: Option<String> = None;
    if crate::kits::is_enabled(pool, "diet").await {
        day_left = crate::diet::left_today(pool, user_id).await;
        let way = crate::diet::goals_from(&crate::kits::answers(pool, "diet").await).way;
        if !cook.0.contains("Way of eating:") && !says_nothing(&way) {
            cook = (format!("Way of eating: {}.{}{}", way.trim().trim_end_matches('.'), if cook.0.is_empty() { "" } else { "\n" }, cook.0), true);
        }
    }
    // A kitchen with nothing entered has nothing to propose from: the message goes the usual way.
    let kitchen = kitchen_now(&answers, &grocery, &meals);
    if kitchen.is_empty() { return None; }
    let proposed = proposed_so_far(message, turns);
    // The saved recipes' names, for a cloud model (Matt, 2026-12-20: "add the saved recipes
    // names if that's just one sentence"). The device's model took the names for the kitchen's
    // contents (recipes::line_for, measured 2026-12-09), so it is not told them.
    let recipes = if on_device { None } else { crate::recipes::line(&crate::recipes::list(pool, user_id).await) };
    let prompt = prompt(&kitchen, &cook, day_left.as_deref(), recipes.as_deref(), message, &proposed, on_device);
    Some(Request { prompt, proposed, held, with_day: day_left.is_some() })
}

/// How many meals the app's answer shows (shown): none for NO_MORE.
pub fn count_shown(text: &str) -> usize { if text == NO_MORE { 0 } else { read_ideas(text).len().max(1) } }

/// The request's prompt. `kitchen`, `cook`: kitchen_now and cook_lines; `day_left`: with the
/// Diet snap-in on, what is left of the day (diet::left_line); `proposed`: the meals proposed
/// since the question (proposed_so_far), none for the question itself; `recipes`: the line
/// with the saved recipes' names (recipes::line); `on_device`: the model on the device reads
/// it, false for a cloud model.
pub fn prompt(kitchen: &str, cook: &(String, bool), day_left: Option<&str>, recipes: Option<&str>, message: &str, proposed: &[String], on_device: bool) -> String {
    let mut p = String::from("You are Zynkbot, a kitchen assistant. The user is asking what to cook. This is what their kitchen holds right now:\n\n");
    p.push_str(if kitchen.trim().is_empty() { "Nothing has been entered in the kitchen's lists yet." } else { kitchen });
    let mut about: Vec<String> = Vec::new();
    if !cook.0.is_empty() { about.push(cook.0.clone()); }
    if let Some(d) = day_left.map(str::trim).filter(|d| !d.is_empty()) { about.push(format!("From their food log today: {d} Keep each meal within what is left.")); }
    if let Some(r) = recipes.map(str::trim).filter(|r| !r.is_empty()) { about.push(r.to_string()); }
    if !about.is_empty() { p.push_str("\n\n"); p.push_str(&about.join("\n")); }
    p.push_str("\n\n");
    p.push_str(if on_device { ASK_DEVICE } else { ASK_CLOUD });
    if cook.1 { p.push_str(" Keep to their way of eating, and use nothing they are allergic to or will not eat."); }
    let names: Vec<String> = proposed.iter().map(|m| named(m)).filter(|n| !n.is_empty()).collect();
    if !names.is_empty() { p.push_str(&format!("\nThey were already offered these and want others, so propose none of them again: {}.", names.join("; "))); }
    format!("{p}\n\n{} {}\n\nYOUR RESPONSE:", question_label(on_device), message.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASKED: &str = "What can I make tonight from what I have?";
    fn said(list: &[&str]) -> Vec<String> { list.iter().map(|s| s.to_string()).collect() }
    fn turns(list: &[(&str, &str)]) -> Vec<(String, String)> { list.iter().map(|(r, t)| (r.to_string(), t.to_string())).collect() }
    fn item(name: &str, state: &str, low: bool) -> crate::kits::KitItem {
        crate::kits::KitItem { id: 1, name: name.into(), section: "other".into(), quantity: None, price: None, state: state.into(),
            last_bought: Some(chrono::Utc::now().format("%Y-%m-%d").to_string()), bought_count: 1, cart_since: None, low, due: None, repeat: None, repeat_rule: None, note: None, say: None, created_at: String::new(), updated_at: None }
    }
    fn answers(pairs: &[(&str, &str)]) -> serde_json::Map<String, serde_json::Value> {
        pairs.iter().map(|(k, v)| (k.to_string(), serde_json::Value::String(v.to_string()))).collect()
    }

    // The same sentences as src/utils/dinnerAsk.test.js.
    #[test]
    fn only_the_buttons_sentences_are_the_request() {
        assert_eq!(ASKED, ASK_MESSAGE);
        // The Kitchen window reads its button's sentence from the kit's own file.
        let kit = crate::kits::get("kitchen").unwrap();
        assert!(kit.prompts.iter().any(|p| p.text.as_deref() == Some(ASK_MESSAGE)), "the Kitchen kit's prompt is no longer the button's sentence");
        assert!(asks_what_to_make(ASK_MESSAGE) && asks_what_to_make(" What can I make tonight from what I have? "));
        // The question in other words is an ordinary message.
        for m in ["What can I make tonight?", "what should I cook?", "What\u{2019}s for dinner tonight?", "what can we make with this", "what can I make tonight from what I have",
            "can I make pancakes?", "what do I have in the kitchen right now?", "What can I make of this letter from the bank?", ELSE_MESSAGE, ""] {
            assert!(!asks_what_to_make(m), "{m}");
        }
        assert!(wants_something_else(ELSE_MESSAGE));
        for m in ["Something else", "something different, please", "What else can I make tonight?", "Another idea?", "I want something else to drink", ASK_MESSAGE, ""] { assert!(!wants_something_else(m), "{m}"); }
    }

    #[test]
    fn something_else_follows_the_question_however_often_it_is_pressed() {
        assert!(follows_a_dinner_question(ELSE_MESSAGE, &said(&[ASKED])));
        assert!(follows_a_dinner_question(ELSE_MESSAGE, &said(&["hello", ASKED])));
        assert!(follows_a_dinner_question(ELSE_MESSAGE, &said(&[ASKED, ELSE_MESSAGE, ELSE_MESSAGE, ELSE_MESSAGE])));
        // Not when something else was talked about since, and not with no question before it.
        assert!(!follows_a_dinner_question(ELSE_MESSAGE, &said(&[ASKED, "what's the weather"])));
        assert!(!follows_a_dinner_question(ELSE_MESSAGE, &said(&[])));
        assert!(!follows_a_dinner_question(ELSE_MESSAGE, &said(&["what should I cook?"])));
        assert!(!follows_a_dinner_question("How long does it take?", &said(&[ASKED])));
    }

    #[test]
    fn the_question_a_message_belongs_to() {
        assert_eq!(question_of(ASKED, &[]), Some(ASKED));
        assert_eq!(question_of(ELSE_MESSAGE, &said(&["hello", ASKED, ELSE_MESSAGE])), Some(ASKED));
        assert_eq!(question_of(ELSE_MESSAGE, &said(&[ASKED, "what's the weather"])), None);
        assert_eq!(question_of("can I make pancakes?", &said(&[ASKED])), None);
        assert_eq!(question_of("what should I cook with the ground beef?", &[]), None);
    }

    #[test]
    fn the_meals_proposed_so_far_are_the_lines_of_the_replies_since_the_question() {
        let three = "Taco salad: Cook the ground beef.\n\nPasta with sauce: Cook the pasta.\n\nCheese omelet: Beat the eggs. You would need butter.";
        let t = turns(&[("user", "hello"), ("assistant", "Hi."), ("user", ASKED), ("assistant", three), ("user", ELSE_MESSAGE), ("assistant", "Chili: Brown the beef with the beans.")]);
        assert_eq!(proposed_so_far(ELSE_MESSAGE, &t), said(&["Taco salad: Cook the ground beef.", "Pasta with sauce: Cook the pasta.", "Cheese omelet: Beat the eggs. You would need butter.", "Chili: Brown the beef with the beans."]));
        assert_eq!(proposed_so_far(ELSE_MESSAGE, &t[..4]).len(), 3);
        // A reply in the model's own words counts whole; the app's "no other ideas" and a failed reply do not count.
        let more = turns(&[("user", ASKED), ("assistant", "You could reheat the chili tonight."), ("user", ELSE_MESSAGE), ("assistant", NO_MORE), ("user", ELSE_MESSAGE), ("assistant", "Error: the model stopped.")]);
        assert_eq!(proposed_so_far(ELSE_MESSAGE, &more), said(&["You could reheat the chili tonight."]));
        // The question itself starts over; no dinner question behind it, or another subject since.
        assert!(proposed_so_far(ASKED, &t).is_empty());
        assert!(proposed_so_far(ELSE_MESSAGE, &turns(&[("user", "what's the weather"), ("assistant", "Sunny.")])).is_empty());
        assert!(proposed_so_far(ELSE_MESSAGE, &turns(&[("user", ASKED), ("assistant", "Chili."), ("user", "how long does it take?"), ("assistant", "An hour.")])).is_empty());
        assert!(proposed_so_far("thanks", &t).is_empty());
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
        // The form's own label copied in front, and no colon after the name (the device's model, 2026-12-20).
        assert_eq!(read_ideas("Zynkbot: Name of the dish: One-pan chicken parmesan with pasta, using chicken breasts, eggs and marinara sauce; toss the pasta with olive oil, then bake."),
            said(&["One-pan chicken parmesan with pasta: Using chicken breasts, eggs and marinara sauce; toss the pasta with olive oil, then bake."]));
        assert_eq!(read_ideas("Or try a black bean taco - warm the beans and fill the tortillas"), said(&["Black bean taco: Warm the beans and fill the tortillas"]));
        // What the app shows is read back the same: three paragraphs, the app's sentence with its meal.
        let shown = "Taco salad: Cook the ground beef.\n\nChicken parmesan: Bread the chicken and bake it with the sauce. You would need breadcrumbs.\n\nOmelet: Beat the eggs and fry them.";
        assert_eq!(read_ideas(shown).len(), 3);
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
    fn near_twins_are_one_dinner() {
        // Counted on 2026-12-17: pasta under another name, a second choice with a word added, one hash under two names.
        assert!(same_dinner("Spaghetti with mushrooms and black beans: Cook the pasta.", "You can make a simple pasta with mushrooms and black beans. If you prefer, try a quick salmon."));
        assert!(same_dinner("Spicy black bean and bell pepper tortilla bowl: Heat the tortillas.", "Can make a salmon and spinach pasta with cream and parmesan, or a black bean and bell pepper tortilla bowl."));
        assert!(same_dinner("Simple cheddar and bacon hash: Cook bacon, add diced potatoes and onions, cook until tender, serve with bread.", "Bacon and potato hash: Cook bacon, add diced potatoes and onions, cook until tender, serve with toast."));
        assert!(same_dinner("Egg scramble with potatoes: Cook them.", "Scrambled eggs with potatoes: Beat the eggs."));
        assert!(!same_dinner("Beef and broccoli stir-fry: Brown the beef.", "Chicken and broccoli stir-fry: Cook the chicken."));
        // Two dishes that only begin alike are two dishes (measured 2026-12-20).
        assert!(!same_dinner("Egg and cheese omelet with spinach and peppers: Sauté onions, garlic, and bell peppers in butter until soft, then add chopped spinach and cook until wilted. Add beaten eggs.",
            "Vegan lentil and vegetable curry: Sauté onions, garlic, and bell peppers in olive oil, then add canned tomatoes, lentils, and a pinch of paprika and cumin."));
        assert!(!same_dinner("Pasta with spinach and bacon: Sauté onions and garlic in butter until soft, add chopped bacon and cook until crispy.",
            "Fried rice with scrambled eggs: Sauté onions and garlic in butter until soft, add rice, stir in canned tomatoes."));
    }

    #[test]
    fn what_a_meal_lacks_is_named_and_a_meal_the_kitchen_cannot_make_is_dropped() {
        let foods = known_foods();
        assert!(foods.iter().any(|f| f == "shrimp") && foods.iter().any(|f| f == "broccoli") && foods.iter().any(|f| f == "breadcrumbs") && !foods.iter().any(|f| f == "cumin" || f == "olive oil"), "{foods:?}");
        let held = said(&["salmon", "spinach", "lemons", "olive oil", "pasta", "cream", "parmesan", "mushrooms", "tortillas", "black beans", "bell peppers", "sour cream"]);
        // Counted on 2026-12-17: asked for three, the model began with this one. Its name has what the kitchen lacks.
        assert_eq!(lacking("Garlic butter shrimp with steamed broccoli: Sauté garlic and butter in a pan, add shrimp and cook until pink.", &foods, &held), None);
        assert_eq!(lacking("Creamy mushroom and spinach pasta: Cook pasta until al dente, then add mushrooms, spinach, garlic, and cream.", &foods, &held), Some(said(&["garlic"])));
        assert_eq!(lacking("Black bean tortilla bowl: Warm the beans with cumin and chili powder, fill the tortillas, top with cheese and salt and pepper.", &foods, &held), Some(vec![]), "spices, cheese and pepper are never missing");
        let small = said(&["chicken thighs", "broccoli", "butter", "garlic", "rice", "eggs", "cheddar"]);
        assert_eq!(lacking("Milk toast: Toast bread and pour milk over it.", &foods, &small), None);
        assert_eq!(lacking("Chicken fried rice: Fry the rice with the chicken, eggs and broccoli.", &foods, &small), Some(vec![]));
        assert_eq!(lacking("Cheesy baked fish: Bake cod fillets with butter, garlic, and cheddar cheese.", &foods, &small), None, "no fish of any kind in this kitchen");
        assert_eq!(lacking("Fish tacos with cheese: Flake the fish into the tortillas.", &foods, &held), Some(vec![]), "salmon is fish and parmesan is cheese");
        assert_eq!(lacking("Anything at all: with shrimp and steak.", &foods, &[]), Some(vec![]), "a kitchen never filled in drops nothing");
        // Matt's example: everything for chicken parmesan but the breadcrumbs.
        let parm = said(&["chicken breasts", "eggs", "flour", "parmesan", "mozzarella", "marinara sauce", "pasta"]);
        assert_eq!(lacking("Chicken parmesan: Coat the chicken in flour, egg and breadcrumbs, fry it and bake it under the marinara and mozzarella.", &foods, &parm), Some(said(&["breadcrumbs"])));
        // What a meal is only served with is not needed for it; what it is served over is.
        assert_eq!(lacking("Chili: Warm the leftover chili with the beans. Serve with tortillas or bread on the side.", &foods, &said(&["chili", "canned beans", "tortillas"])), Some(vec![]));
        assert_eq!(lacking("Beef chili: Brown the ground beef with the beans; serve over rice or with a side of flour tortillas.", &foods, &said(&["ground beef", "canned beans", "rice"])), Some(vec![]));
        assert_eq!(lacking("Chicken curry: Simmer the chicken thighs in the stock and serve over rice.", &foods, &said(&["chicken thighs", "chicken stock"])), Some(said(&["rice"])));
        // One thing under two names is one thing; three things missing is no proposal.
        assert_eq!(lacking("Chicken rice skillet: Brown the ground beef with the rice and the chicken.", &foods, &small), Some(said(&["ground beef"])));
        assert_eq!(lacking("Chicken stew: Simmer the chicken with potatoes, carrots and onions.", &foods, &small), None);
        // What the kitchen holds: the tick lists, what was bought lately, without what is out.
        let mut a = answers(&[("cupboard", "rice, pasta"), ("fridge", "eggs, milk")]);
        a.insert(crate::freezer::LIST.into(), "chili ×3".into());
        let now = held_from(&a, &[item("bacon", "bought", false), item("milk", "needed", false), item("peanut butter", "needed", true)]);
        assert_eq!(now, said(&["rice", "pasta", "eggs", "chili", "bacon", "peanut butter"]));
    }

    #[test]
    fn up_to_three_new_meals_are_shown_each_with_what_it_lacks() {
        let foods = known_foods();
        let held = said(&["chicken breasts", "eggs", "flour", "parmesan", "mozzarella", "marinara sauce", "pasta", "butter", "garlic"]);
        let list = "Chicken parmesan: Coat the chicken in flour, egg and breadcrumbs, then bake it under the marinara and mozzarella.\nGarlic butter shrimp: Cook the shrimp in butter.\nPasta marinara: Boil the pasta and toss it with the marinara and parmesan\nPasta marinara: Cook the pasta in the sauce.\nCheese omelet: Beat the eggs and fold in the mozzarella.\nButtered pasta: Toss the pasta with butter and garlic.";
        assert_eq!(shown(list, &[], &foods, &held),
            "Chicken parmesan: Coat the chicken in flour, egg and breadcrumbs, then bake it under the marinara and mozzarella. You would need breadcrumbs.\n\nPasta marinara: Boil the pasta and toss it with the marinara and parmesan\n\nCheese omelet: Beat the eggs and fold in the mozzarella.");
        // A meal proposed before is passed over, so "something else" brings others.
        let before = said(&["Chicken parmesan: Coat the chicken.", "Pasta marinara: Boil the pasta.", "Cheese omelet: Beat the eggs."]);
        assert_eq!(shown(list, &before, &foods, &held), "Buttered pasta: Toss the pasta with butter and garlic.");
        // Every line a repeat or not to be made: the app says it has no other ideas.
        assert_eq!(shown("Chicken parmesan: Coat the chicken.\nGarlic butter shrimp: Cook the shrimp in butter.", &before, &foods, &held), NO_MORE);
        // No list at all: the model's own words stand, unless they repeat a proposal, decline, or are empty.
        assert_eq!(shown("A mozzarella omelet would be good tonight, with pasta on the side.", &before, &foods, &held), "A mozzarella omelet would be good tonight, with pasta on the side.");
        assert_eq!(shown("I have nothing else to suggest. You already have what you have.", &before, &foods, &held), NO_MORE);
        assert_eq!(shown("  ", &[], &foods, &held), NO_MORE);
        // Two things lacking are joined, and a line with no full stop gets one.
        assert_eq!(with_need("Fried rice: Fry the rice with the eggs", &said(&["Rice", "eggs"])), "Fried rice: Fry the rice with the eggs. You would need rice and eggs.");
    }

    #[test]
    fn the_kitchen_is_listed_as_it_stands_now() {
        let mut a = answers(&[("cupboard", "rice, pasta, peanut butter"), ("fridge", "eggs, milk, butter"), ("spices", "salt, paprika"), ("diet", "keto"), ("allergies", "None."), ("refuse", "mushrooms"), ("household", "2")]);
        a.insert(crate::freezer::LIST.into(), "chili ×3, hamburger (1 lb) ×6".into());
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let meal = |name: &str, until: &str| crate::meals::Meal { id: 1, name: name.into(), made: today.clone(), verdict: String::new(), note: String::new(), times: 1, until: until.into(), frozen: false };
        let grocery = [item("bacon", "bought", false), item("eggs", "bought", false), item("milk", "needed", false), item("hamburger", "needed", false), item("peanut butter", "needed", true), item("olives", "needed", true)];
        let k = kitchen_now(&a, &grocery, &[meal("Brisket", "keep"), meal("Tacos", "")]);
        let day = chrono::Local::now().format("%A").to_string();
        assert_eq!(k, format!("Cupboard: rice, pasta, peanut butter.\nFridge: eggs, butter.\nFreezer (×N after a thing is how many of it): chili ×3.\nSpice rack: salt, paprika.\nBought in the last two weeks: bacon.\nRunning low, still some: olives.\nLeftovers in the fridge, cooked and ready: Brisket (made {day})."));
        assert_eq!(cook_lines(&a), ("Way of eating: keto.\nWill not eat: mushrooms.\nCooking for: 2.".to_string(), true));
        assert_eq!(cook_lines(&answers(&[("household", "4"), ("diet", "none")])), ("Cooking for: 4.".to_string(), false));
        assert_eq!(kitchen_now(&serde_json::Map::new(), &[], &[]), "");
    }

    #[test]
    fn the_request_has_a_prompt_of_its_own() {
        let cook = ("Way of eating: keto.\nCooking for: 2.".to_string(), true);
        let cloud = prompt("Fridge: eggs, butter.", &cook, Some("Left for today: 600 kcal, 12 g net carbs."), None, ASKED, &[], false);
        assert!(cloud.starts_with("You are Zynkbot, a kitchen assistant."));
        assert!(cloud.contains("Fridge: eggs, butter.\n\nWay of eating: keto.\nCooking for: 2.\nFrom their food log today: Left for today: 600 kcal, 12 g net carbs. Keep each meal within what is left."));
        assert!(cloud.contains("You would need breadcrumbs.") && cloud.contains("put nothing on any list") && cloud.contains("Keep to their way of eating"));
        assert!(cloud.ends_with(&format!("USER'S QUESTION: {ASKED}\n\nYOUR RESPONSE:")));
        assert!(!cloud.contains("already offered"));
        // Nothing of the engine's prompt or of a kit's own lines is in it.
        for other in ["MEMORY", "WEB_SEARCH", "[kit:", "kit is on", "What the user told the kit"] { assert!(!cloud.contains(other), "{other}"); }
        // The model on the device is asked for the list the app reads, and is split at the label like any prompt.
        let device = prompt("Fridge: eggs, butter.", &(String::new(), false), None, None, ELSE_MESSAGE, &said(&["Cheese omelet: Beat the eggs.", "You could reheat the chili tonight. It is quick."]), true);
        assert!(device.contains("One dish per line") && !device.contains("breadcrumbs") && !device.contains("Keep to their way of eating") && !device.contains("food log"));
        assert!(device.contains("propose none of them again: Cheese omelet; You could reheat the chili tonight."));
        let (system, words) = crate::llm::local_models::split_engine_prompt(&device).unwrap();
        assert!(system.starts_with("You are Zynkbot") && words == ELSE_MESSAGE);
        // A kitchen never filled in says so.
        assert!(prompt("", &(String::new(), false), None, None, ASKED, &[], false).contains("Nothing has been entered in the kitchen's lists yet."));
        // The saved recipes' names are one more line about the person, last before the request.
        let line = "The user's saved recipes: Bean soup; Lentil soup. When they ask what to make, suggest one of these first if the kitchen has what it needs.";
        let with = prompt("Fridge: eggs, butter.", &cook, None, Some(line), ASKED, &[], false);
        assert!(with.contains(&format!("Cooking for: 2.\n{line}\n\nPropose three different meals")), "{with}");
        assert!(prompt("Fridge: eggs, butter.", &(String::new(), false), None, Some(line), ASKED, &[], false).contains(&format!("Fridge: eggs, butter.\n\n{line}\n\nPropose")));
    }
}
