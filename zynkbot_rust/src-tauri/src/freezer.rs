//! The Kitchen kit's freezer (Matt, 2026-12-07: "several pre-made chilies, six individually
//! wrapped pounds of hamburger"). Unlike the cupboard, fridge and spice lists, each thing in
//! the freezer carries a count. The list is the kit's `freezer` answer, one string of
//! entries "chili ×3, hamburger (1 lb) ×6", so the Kitchen window, the line the model is
//! given ("freezer: chili ×3, ...") and ZynkSync all see the same thing as the other lists.

use sqlx::SqlitePool;

pub const LIST: &str = "freezer";

/// "chili ×3" is ("chili", 3); "chili x 3" the same; "chili" alone is one.
pub fn parse_entry(s: &str) -> (String, u32) {
    static RE: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"(?i)^(?P<n>.+?)\s*[×x]\s*(?P<c>\d+)\s*$").unwrap());
    match RE.captures(s.trim()) {
        Some(c) => (c["n"].trim().to_string(), c["c"].parse().unwrap_or(1).max(1)),
        None => (s.trim().to_string(), 1),
    }
}

pub fn entry(name: &str, count: u32) -> String { format!("{} ×{}", name.trim(), count.max(1)) }

/// The freezer's entries from the kit's answers.
pub fn entries(answers: &serde_json::Map<String, serde_json::Value>) -> Vec<(String, u32)> {
    answers.get(LIST).and_then(|v| v.as_str()).unwrap_or("").split(',').map(str::trim).filter(|s| !s.is_empty()).map(parse_entry).collect()
}

fn join(items: &[(String, u32)]) -> String { items.iter().map(|(n, c)| entry(n, *c)).collect::<Vec<_>>().join(", ") }

/// One of a thing: "chilis" and "chilies" are "chili", "steaks" "steak", "tomatoes" "tomato",
/// "berries" "berry". Short words and words ending in a double s are left alone.
pub fn singular(word: &str) -> String {
    let w = word.to_lowercase();
    if w.len() <= 3 || w.ends_with("ss") || !w.ends_with('s') { return w; }
    if w == "chilis" || w == "chilies" || w == "chillies" || w == "chillis" { return "chili".into(); }
    if let Some(s) = w.strip_suffix("ies") { if s.len() >= 2 { return format!("{}y", s); } }
    for e in ["ches", "shes", "sses", "xes", "zes", "oes"] { if let Some(s) = w.strip_suffix("es").filter(|_| w.ends_with(e)) { return s.to_string(); } }
    w.strip_suffix('s').unwrap_or(&w).to_string()
}

/// The same thing by name: "Chili", "chilis" and "chili ×3" are one; "hamburger" is the
/// "hamburger (1 lb)" already in the freezer.
pub fn same(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        let (n, _) = parse_entry(s);
        let n = n.split(" (").next().unwrap_or("").trim().to_lowercase();
        let mut words: Vec<String> = n.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string()).filter(|w| !w.is_empty()).collect();
        if let Some(last) = words.last_mut() { *last = singular(last); }
        words.join(" ")
    };
    let (x, y) = (norm(a), norm(b));
    !x.is_empty() && x == y
}

fn number(w: &str) -> Option<u32> {
    match w.trim() {
        "a" | "an" | "one" => Some(1), "two" | "a couple of" | "a couple" => Some(2), "three" | "a few" => Some(3), "four" => Some(4), "five" => Some(5), "six" | "half a dozen" => Some(6),
        "seven" => Some(7), "eight" => Some(8), "nine" => Some(9), "ten" => Some(10), "eleven" => Some(11), "twelve" | "a dozen" => Some(12),
        n => n.parse().ok(),
    }
}

/// What a thing said for the freezer is, with how many: "six pounds of hamburger" is
/// ("hamburger (1 lb)", 6), "3 chilis" ("chili", 3), "a chili" ("chili", 1), "two bags of
/// peas" ("peas", 2), "the rest of the chili" ("chili", 1), "chili ×3" ("chili", 3).
pub fn said(thing: &str) -> (String, u32) {
    static RE: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(
        r"(?i)^\s*(?:(?P<n>\d+|a dozen|half a dozen|a couple of|a couple|a few|a|an|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)\s+)?(?P<m>(?:(?:individually\s+)?wrapped\s+|frozen\s+|more\s+|(?:pounds?|lbs?\.?|lb\.?|ounces?|oz\.?|kilos?|kilograms?|kg)\s+(?:of\s+)?|(?:bags?|boxes?|packs?|packages?|containers?|tubs?|portions?|servings?|pieces?|cartons?|loaves|loaf|cans?|jars?|quarts?|pints?|gallons?|packets?|trays?)\s+(?:of\s+)?)*)(?P<name>.+?)\s*$"
    ).unwrap());
    let (t, from_entry) = parse_entry(thing);
    let t = t.replace(['\u{2019}', '\u{2018}'], "'");
    let Some(c) = RE.captures(&t) else { return (t, from_entry) };
    let count = match c.name("n") { Some(n) => number(n.as_str()).unwrap_or(1), None => from_entry };
    let middle = c.name("m").map_or("", |m| m.as_str()).to_lowercase();
    let unit = middle.split_whitespace().map(|t| t.trim_end_matches('.')).find_map(|t| match t {
        "kilo" | "kilos" | "kilogram" | "kilograms" | "kg" => Some("1 kg"), "ounce" | "ounces" | "oz" => Some("1 oz"), "pound" | "pounds" | "lb" | "lbs" => Some("1 lb"), _ => None });
    let container = unit.is_none() && !middle.trim().is_empty() && !middle.contains("wrapped") && !middle.contains("frozen") && !middle.contains("more");
    let mut name = c["name"].trim().to_lowercase();
    for lead in ["the rest of the ", "the rest of ", "the last of the ", "the last of ", "what was left of the ", "what was left of ", "the leftover ", "leftover ", "the remaining ", "the ", "some ", "my ", "our "] {
        if let Some(r) = name.strip_prefix(lead) { name = r.to_string(); }
    }
    let name = name.trim_end_matches(['.', '!']).trim().to_string();
    let frozen = middle.contains("frozen");
    let mut name = if count > 1 && unit.is_none() && !container {
        let mut words: Vec<String> = name.split_whitespace().map(|w| w.to_string()).collect();
        if let Some(last) = words.last_mut() { *last = singular(last); }
        words.join(" ")
    } else { name };
    if frozen { name = format!("frozen {}", name); }
    match unit { Some(u) => (format!("{} ({})", name, u), count), None => (name, count) }
}

async fn write(pool: &SqlitePool, answers: &mut serde_json::Map<String, serde_json::Value>, items: &[(String, u32)]) -> Result<(), String> {
    answers.insert(LIST.to_string(), serde_json::Value::String(join(items)));
    crate::kits::set_answers(pool, "kitchen", answers).await
}

/// Puts things in the freezer: one already there has its count raised. Returns the entries
/// touched, with their counts now.
pub async fn add(pool: &SqlitePool, things: &[(String, u32)]) -> Result<Vec<(String, u32)>, String> {
    let mut answers = crate::kits::answers(pool, "kitchen").await;
    let mut items = entries(&answers);
    let mut touched = Vec::new();
    for (name, n) in things {
        let n = (*n).max(1);
        match items.iter_mut().find(|(have, _)| same(have, name)) {
            Some(it) => { it.1 += n; touched.push(it.clone()); }
            None => { items.push((name.clone(), n)); touched.push((name.clone(), n)); }
        }
    }
    write(pool, &mut answers, &items).await?;
    Ok(touched)
}

/// Takes `n` of a thing out (None: all of it). Ok(None) when the freezer does not hold it;
/// otherwise the name as the freezer has it and how many are left (0: gone from the list).
pub async fn take(pool: &SqlitePool, name: &str, n: Option<u32>) -> Result<Option<(String, u32)>, String> {
    let mut answers = crate::kits::answers(pool, "kitchen").await;
    let mut items = entries(&answers);
    let Some(i) = items.iter().position(|(have, _)| same(have, name)) else { return Ok(None) };
    let left = match n { Some(n) => items[i].1.saturating_sub(n.max(1)), None => 0 };
    let had = items[i].0.clone();
    if left == 0 { items.remove(i); } else { items[i].1 = left; }
    write(pool, &mut answers, &items).await?;
    Ok(Some((had, left)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_parse_and_print() {
        assert_eq!(parse_entry("chili ×3"), ("chili".to_string(), 3));
        assert_eq!(parse_entry("hamburger (1 lb) x 6"), ("hamburger (1 lb)".to_string(), 6));
        assert_eq!(parse_entry("ice cream"), ("ice cream".to_string(), 1));
        assert_eq!(entry("chili", 3), "chili ×3");
        let mut a = serde_json::Map::new();
        a.insert("freezer".into(), serde_json::Value::String("chili ×3, hamburger (1 lb) ×6".into()));
        assert_eq!(entries(&a), vec![("chili".to_string(), 3), ("hamburger (1 lb)".to_string(), 6)]);
    }

    #[test]
    fn things_said_carry_their_counts() {
        assert_eq!(said("six pounds of hamburger"), ("hamburger (1 lb)".to_string(), 6));
        assert_eq!(said("six individually wrapped pounds of hamburger"), ("hamburger (1 lb)".to_string(), 6));
        assert_eq!(said("3 chilis"), ("chili".to_string(), 3));
        assert_eq!(said("three chilies"), ("chili".to_string(), 3));
        assert_eq!(said("a chili"), ("chili".to_string(), 1));
        assert_eq!(said("chili"), ("chili".to_string(), 1));
        assert_eq!(said("two bags of peas"), ("peas".to_string(), 2));
        assert_eq!(said("the rest of the chili"), ("chili".to_string(), 1));
        assert_eq!(said("chili ×3"), ("chili".to_string(), 3));
        assert_eq!(said("2 lbs of shrimp"), ("shrimp (1 lb)".to_string(), 2));
        assert_eq!(said("two frozen pizzas"), ("frozen pizza".to_string(), 2));
        assert_eq!(said("a dozen steaks"), ("steak".to_string(), 12));
        assert_eq!(said("ice cream"), ("ice cream".to_string(), 1));
    }

    #[test]
    fn the_same_thing_by_name() {
        assert!(same("chili ×3", "chilis"));
        assert!(same("Chili", "chilies"));
        assert!(same("hamburger (1 lb) ×6", "hamburger"));
        assert!(same("hamburger (1 lb)", "a pound of hamburger".split(" of ").last().unwrap()));
        assert!(!same("chili", "chicken"));
        assert!(same("frozen peas", "frozen peas ×2"));
    }

}
