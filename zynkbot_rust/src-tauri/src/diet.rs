//! The Diet snap-in's engine (first cut, 2026-12-06): a dated food log whose numbers come
//! from a food table inside the app, never from the model.
//!
//! - **The table** (`kits/foods_usda.tsv`): 7,793 foods from USDA FoodData Central's SR Legacy
//!   release (public domain), per 100 g: energy, protein, fat, carbohydrate, fibre, and the
//!   household portions USDA measured ("1 large" egg = 50 g). Built by
//!   `labs/diet/build_food_table.py`. Nothing is looked up on the network.
//! - **Common names** (`kits/food_aliases.tsv`): USDA writes "Pork, cured, bacon, cooked,
//!   pan-fried"; people say "bacon". Word overlap alone took "bacon" to Canadian bacon,
//!   "butter" to apple butter and "milk" to sheep milk (about half of eighty everyday foods
//!   wrong, 2026-12-06), so the common foods are mapped by hand, each with what one of it
//!   weighs. A food found any other way is logged as *unsure* and the log says so (`How`).
//! - **Amounts**: "2", "3 slices", "6 oz", "1 cup", "half an avocado" become grams from the
//!   food's own portions, with plain fallbacks (a cup is 240 g, a tablespoon 15 g).
//! - **The log**: one memory row per thing eaten, in the `diet` namespace, with the day it
//!   was eaten (not the day it was typed), the meal and the numbers in tags, so it syncs,
//!   backs up and shows in the Memory Manager like any other memory. A stated number
//!   ("a protein bar, 200 calories") wins over the table.

use once_cell::sync::Lazy;
use serde::Serialize;
use sqlx::SqlitePool;
use std::collections::HashMap;

// ── the food table ───────────────────────────────────────────────────────────

pub struct Food {
    pub id: u32,
    cat: u16,
    pub desc: &'static str,
    pub kcal: f32, pub protein: f32, pub fat: f32, pub carbs: f32, pub fiber: f32,
    portions: Vec<(f32, &'static str, f32)>,   // amount, what, grams
    toks: Vec<String>, first: Vec<String>, second: Vec<String>,
    brand: bool,
}

static FOODS: Lazy<Vec<Food>> = Lazy::new(|| {
    include_str!("../kits/foods_usda.tsv").lines().filter_map(|line| {
        let p: Vec<&'static str> = line.split('\t').collect();
        if p.len() < 9 { return None; }
        let num = |s: &str| s.parse::<f32>().unwrap_or(0.0);
        let segs: Vec<&str> = p[2].split(',').map(|s| s.trim()).collect();
        Some(Food {
            id: p[0].parse().ok()?, cat: p[1].parse().unwrap_or(0), desc: p[2],
            kcal: num(p[3]), protein: num(p[4]), fat: num(p[5]), carbs: num(p[6]), fiber: num(p[7]),
            portions: p[8].split(';').filter_map(|x| { let mut q = x.split('|'); Some((q.next()?.parse().ok()?, q.next()?, q.next()?.parse().ok()?)) }).collect(),
            toks: toks(p[2]), first: toks(segs[0]), second: segs.get(1).map(|s| toks(s)).unwrap_or_default(),
            brand: is_branded(p[2]),
        })
    }).collect()
});

/// alias (normalised words) -> index into FOODS, grams of one, what one is ("1 large").
static ALIASES: Lazy<HashMap<String, (usize, f32, &'static str)>> = Lazy::new(|| {
    let by_id: HashMap<u32, usize> = FOODS.iter().enumerate().map(|(i, f)| (f.id, i)).collect();
    include_str!("../kits/food_aliases.tsv").lines().filter_map(|line| {
        let p: Vec<&'static str> = line.split('\t').collect();
        if p.len() < 3 { return None; }
        let idx = *by_id.get(&p[1].trim().parse::<u32>().ok()?)?;
        let (g, label) = p[2].split_once(" g,")?;
        Some((toks(p[0]).join(" "), (idx, g.trim().parse().ok()?, label.trim())))
    }).collect()
});

/// USDA writes brand names in capitals ("McDONALD'S", "KRAFT"); a few capitalised words are not brands.
fn is_branded(desc: &str) -> bool {
    desc.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '&')).any(|w| {
        if matches!(w.trim_end_matches("'s"), "USDA" | "DHA" | "ARA" | "BBQ" | "USA" | "PBM") { return false; }
        let mut run = 0;
        w.chars().any(|c| { if c.is_ascii_uppercase() { run += 1 } else { run = 0 }; run >= 3 })
    })
}

const STOP: &[&str] = &["of", "a", "an", "the", "with", "and", "some", "my", "in", "on", "for", "piece", "pieces", "serving", "servings"];
/// Words that say how a food was made or how big it was: they do not change which food it is
/// when a common name has already been found ("large grilled ribeye" is a ribeye).
const NEUTRAL: &[&str] = &["large", "small", "medium", "big", "little", "fresh", "organic", "homemade", "plain", "regular", "grilled", "fried", "baked", "roasted",
    "boiled", "steamed", "sauteed", "cooked", "broiled", "toasted", "hot", "cold", "whole", "sliced", "chopped", "diced", "leftover",
    "fillet", "filet", "slice", "strip", "bowl", "cup", "glass", "handful", "bit", "more", "another", "extra"];

fn singular(w: &str) -> String {
    let n = w.len();
    if n > 3 && w.ends_with("ies") { return format!("{}y", &w[..n - 3]); }
    if n > 3 && w.ends_with("oes") { return w[..n - 2].to_string(); }
    if n > 3 && (w.ends_with("ses") || w.ends_with("xes") || w.ends_with("ches") || w.ends_with("shes")) { return w[..n - 2].to_string(); }
    if n > 2 && w.ends_with('s') && !w.ends_with("ss") && !w.ends_with("us") { return w[..n - 1].to_string(); }
    w.to_string()
}

/// A food's words as the lookups compare them (plurals and filler words aside).
pub fn food_tokens(s: &str) -> Vec<String> { toks(s) }

/// The grams an amount says outright ("6 oz", "200 g"); None for a count or a cup.
pub fn weight_of(a: &Amount) -> Option<f32> { weight_unit(&a.unit).map(|g| a.qty * g) }

fn toks(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !(c.is_alphanumeric() || c == '%')).filter(|w| !w.is_empty() && !STOP.contains(w)).map(singular).collect()
}

const COOK_WORDS: &[&str] = &["cooked", "fried", "boiled", "roasted", "grilled", "baked", "raw", "scrambled", "poached", "steamed", "broiled", "braised", "stewed", "sauteed", "toasted"];
/// Words in a USDA description that make it an unusual form of the food unless the person said so.
const ODD: &[&str] = &["dehydrated", "dried", "powder", "canned", "frozen", "babyfood", "imitation", "substitute", "low", "reduced", "free", "unprepared", "dry", "mix",
    "concentrate", "glucose", "sweetened", "pickled", "smoked", "nonfat", "lowfat", "lite", "light", "unenriched", "unsalted", "without", "added", "restaurant", "condensed",
    "evaporated", "instant", "flour", "oil", "juice", "sauce", "soup", "spread", "seed", "chip", "snack", "cracker", "bread", "cake", "pie", "cereal", "candy", "dessert",
    "yogurt", "cheese", "milk", "drink", "beverage", "nectar", "infant", "formula", "stuffed", "breaded", "coated", "game", "wild", "alaska", "native", "dressing"];

/// Word overlap with what USDA's wording implies, for a food no common name covers. The best
/// row is an informed guess: the caller marks the entry unsure.
fn overlap_score(q: &[String], f: &Food) -> Option<f32> {
    let hit: Vec<&String> = q.iter().filter(|t| f.toks.contains(t)).collect();
    if hit.is_empty() { return None; }
    let cov = hit.len() as f32 / q.len() as f32;
    let mut s = 0.0f32;
    for t in &hit { s += 1.0 + if f.first.contains(t) { 0.8 } else if f.second.contains(t) { 0.3 } else { 0.0 }; }
    if !f.first.iter().any(|t| q.contains(t)) { s -= 0.7; }
    let extra: Vec<&String> = f.toks.iter().filter(|t| !q.contains(t)).collect();
    s -= 0.06 * extra.len() as f32;
    let mut seen: Vec<&String> = Vec::new();
    for t in &extra { if !seen.contains(t) { seen.push(t); if ODD.contains(&t.as_str()) { s -= 0.45; } } }
    if f.brand { s -= 1.0; }
    s -= match f.cat { 3 | 35 => 1.5, 21 | 36 => 0.8, 22 => 0.6, 25 => 0.3, _ => 0.0 };
    if !q.iter().any(|t| COOK_WORDS.contains(&t.as_str())) {
        let has = |w: &str| f.toks.iter().any(|t| t == w);
        if matches!(f.cat, 5 | 7 | 10 | 13 | 15 | 16 | 17 | 20) { s += if has("cooked") || has("roasted") { 0.5 } else if has("raw") { -0.4 } else { 0.0 }; }
        if matches!(f.cat, 9 | 11 | 12) && has("raw") { s += 0.5; }
        if f.cat == 1 && has("egg") { s += if has("cooked") { 0.5 } else { -0.3 }; }
    }
    Some(s * cov * cov)
}

/// The best rows by word overlap, best first.
fn overlap(q: &[String], n: usize) -> Vec<(f32, usize)> {
    let mut out: Vec<(f32, usize)> = FOODS.iter().enumerate().filter_map(|(i, f)| overlap_score(q, f).map(|s| (s, i))).collect();
    out.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(FOODS[a.1].desc.len().cmp(&FOODS[b.1].desc.len())));
    out.truncate(n);
    out
}

/// Words that name a made dish. "Turkey sandwich" is not turkey and "chicken noodle soup" is
/// not chicken (Matt, 2026-12-08: a turkey sandwich came out as 4 oz of roast turkey, 180
/// kcal and no carbs): a food that says one of these is that dish or is not found.
const DISH: &[&str] = &["sandwich", "sub", "soup", "stew", "chowder", "salad", "casserole", "wrap", "curry", "pie", "chili", "burger", "pizza", "omelet", "omelette", "stroganoff", "lasagna", "roll", "stuffed"];
/// Dish words whose plain form says nothing of one with more words: a "chicken salad" or a
/// "caesar salad" is not the side salad of lettuce that "salad" alone is. A "cabbage roll" is
/// not the bread roll, and anything "stuffed" is not the thing it is stuffed into (Matt,
/// 2026-12-08: two stuffed cabbage rolls came out as raw cabbage, 45 kcal).
const DISH_NOT_GENERIC: &[&str] = &["salad", "pie", "wrap", "curry", "casserole", "omelet", "omelette", "roll", "stuffed"];

/// A common name inside what was said: the longest run of words that is one, whether the
/// words left over only say how it was made or how big it was, and where the run is.
fn alias_run(q: &[String]) -> Option<(usize, f32, &'static str, bool, std::ops::Range<usize>)> {
    for len in (1..=q.len()).rev() {
        // Of the runs this long, one that leaves only such words is the food: "grilled chicken
        // breast" is "chicken breast" grilled, not "grilled chicken" with a breast. Failing
        // that, the run that names the dish: "grilled cheese sandwich" is a sandwich.
        let mut first: Option<(usize, f32, &'static str, bool, std::ops::Range<usize>)> = None;
        for start in 0..=(q.len() - len) {
            if let Some(&(idx, grams, label)) = ALIASES.get(&q[start..start + len].join(" ")) {
                let rest_neutral = q.iter().enumerate().all(|(i, t)| (i >= start && i < start + len) || NEUTRAL.contains(&t.as_str()));
                if rest_neutral { return Some((idx, grams, label, true, start..start + len)); }
                // 2: names a dish that stands for its kind (a sandwich); 1: one that does not (a salad); 0: no dish.
                let rank = |r: &[String]| r.iter().map(|t| if !DISH.contains(&t.as_str()) { 0 } else if DISH_NOT_GENERIC.contains(&t.as_str()) { 1 } else { 2 }).max().unwrap_or(0);
                if first.as_ref().map_or(true, |f| rank(&q[start..start + len]) > rank(&q[f.4.clone()])) { first = Some((idx, grams, label, false, start..start + len)); }
            }
        }
        if first.is_some() { return first; }
    }
    None
}

fn alias_in(q: &[String]) -> Option<(usize, f32, &'static str, bool)> { alias_run(q).map(|(i, g, l, n, _)| (i, g, l, n)) }

/// What one piece weighs when a common name's portion is a measure that says how many pieces
/// it holds: "28 g, 1 oz (about 23 almonds)" makes an almond 1.2 g, so "10 almonds" is 12 g
/// and not ten ounces.
fn piece_weight(grams: f32, label: &str) -> Option<f32> {
    let after = label.split("about ").nth(1)?;
    let n: f32 = after.split_whitespace().next()?.parse().ok()?;
    if n >= 1.0 { Some(grams / n) } else { None }
}

// ── amounts ──────────────────────────────────────────────────────────────────

fn number_word(w: &str) -> Option<f32> {
    Some(match w {
        "a" | "an" | "one" => 1.0, "two" | "couple" => 2.0, "three" | "few" => 3.0, "four" => 4.0, "five" => 5.0, "six" => 6.0,
        "seven" => 7.0, "eight" => 8.0, "nine" => 9.0, "ten" => 10.0, "eleven" => 11.0, "twelve" | "dozen" => 12.0,
        "half" => 0.5, "quarter" => 0.25,
        _ => return None,
    })
}

fn number(w: &str) -> Option<f32> {
    if let Some((a, b)) = w.split_once('/') { let (a, b) = (a.parse::<f32>().ok()?, b.parse::<f32>().ok()?); return if b > 0.0 { Some(a / b) } else { None }; }
    w.parse::<f32>().ok().filter(|v| *v > 0.0 && *v < 100_000.0).or_else(|| number_word(w))
}

/// Grams per unit for a unit of weight; None for anything else.
fn weight_unit(u: &str) -> Option<f32> {
    Some(match u { "g" | "gram" | "grams" | "gm" => 1.0, "kg" | "kilo" | "kilos" | "kilogram" | "kilograms" => 1000.0,
        "oz" | "ounce" | "ounces" => 28.35, "lb" | "lbs" | "pound" | "pounds" => 453.6, _ => return None })
}

const UNIT_WORDS: &[&str] = &["cup", "cups", "tbsp", "tablespoon", "tablespoons", "tsp", "teaspoon", "teaspoons", "slice", "slices", "strip", "strips", "link", "links",
    "patty", "patties", "can", "cans", "bottle", "bottles", "glass", "glasses", "scoop", "scoops", "stick", "sticks", "clove", "cloves", "handful", "handfuls", "bowl", "bowls",
    "piece", "pieces", "serving", "servings", "pint", "pints", "shot", "shots", "fillet", "fillets", "filet", "ml", "l", "liter", "liters"];

/// What an amount says: how many, and of what unit ("" when it is a plain count).
#[derive(Debug, PartialEq, Clone)]
pub struct Amount { pub qty: f32, pub unit: String,
    /// "A large bowl", "a small glass": 1.5 or 0.7 of the usual one; 1 when no size was said.
    pub size: f32 }

/// What "large" or "small" before a bowl, a glass, a slice or a serving does to it. A guess,
/// and marked as one nowhere: the entry is already a guess when the portion is by the bowl.
fn size_word(w: &str) -> Option<f32> {
    Some(match w { "large" | "big" | "generous" | "heaping" => 1.5, "huge" | "giant" | "massive" => 2.0, "small" | "little" => 0.7, "tiny" => 0.5, _ => return None })
}

/// "2", "3 slices", "6 oz", "200g", "1/2 cup", "a cup", "two", "half". Empty or unreadable is one.
pub fn parse_amount(text: &str) -> Amount {
    let mut qty: Option<f32> = None;
    let mut unit = String::new();
    let (mut article, mut saw_and) = (false, false);
    let mut size = 1.0f32;
    for raw in text.to_lowercase().split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()) {
        let w = raw.trim_matches(|c: char| c == '.' || c == '(' || c == ')');
        if w == "and" { saw_and = true; continue; }
        if let Some(k) = size_word(w) { size = k; continue; }
        if w == "a" || w == "an" { if qty.is_none() { qty = Some(1.0); article = true; } continue; }
        // "200g", "6oz"
        let split = w.find(|c: char| c.is_alphabetic()).filter(|i| *i > 0 && w[..*i].chars().all(|c| c.is_ascii_digit() || c == '.' || c == '/'));
        if let Some(i) = split {
            if let Some(n) = number(&w[..i]) { qty = Some(qty.unwrap_or(1.0) * n); unit = w[i..].to_string(); article = false; continue; }
        }
        if let Some(n) = number(w) {
            qty = Some(match qty {
                Some(_) if article && !saw_and => n,              // "a half", "a dozen", "a couple"
                Some(q) if q >= 1.0 && n < 1.0 => q + n,          // "2 1/2", "one and a half", "a cup and a half"
                Some(q) if q < 1.0 => q * n.max(1.0),             // "half a dozen"
                _ => n,
            });
            article = false;
            continue;
        }
        if unit.is_empty() && (weight_unit(w).is_some() || UNIT_WORDS.contains(&w)) { unit = w.to_string(); }
    }
    Amount { qty: qty.unwrap_or(1.0), unit: singular(&unit), size }
}

/// "2 eggs" -> ("2", "eggs"); "a cup of white rice" -> ("a cup", "white rice"); "bacon" -> ("", "bacon").
/// For a line typed into the food log; a reply's action line carries the two apart already.
pub fn split_amount(text: &str) -> (String, String) {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut i = 0;
    let is_amount = |w: &str| -> bool {
        let l = w.to_lowercase(); let l = l.trim_matches(|c: char| c == ',' || c == '.');
        number(l).is_some() || weight_unit(l).is_some() || UNIT_WORDS.contains(&l)
            || l.find(|c: char| c.is_alphabetic()).map_or(false, |k| k > 0 && number(&l[..k]).is_some() && (weight_unit(&l[k..]).is_some() || UNIT_WORDS.contains(&&l[k..])))
    };
    // "A large bowl of chili": a size word is part of the amount when a measure follows it
    // ("a large egg" is an egg, and stays with the food).
    let is_unit = |w: &str| { let l = w.to_lowercase(); UNIT_WORDS.contains(&l.trim_matches(|c: char| c == ',' || c == '.')) };
    while i < words.len() && (is_amount(words[i]) || (i > 0 && size_word(&words[i].to_lowercase()).is_some() && words.get(i + 1).map_or(false, |n| is_unit(n)))) { i += 1; }
    // "a" alone before a food is an article, and the amount ("a banana" is one banana).
    let mut j = i;
    if j < words.len() && words[j].eq_ignore_ascii_case("of") { j += 1; }
    if j >= words.len() { return (String::new(), text.trim().to_string()); }   // all amount words: it is the food
    let food = words[j..].join(" ");
    // A food whose name starts with an amount word ("half and half"): the whole text is a common name and what is left is not.
    if i > 0 && ALIASES.contains_key(&toks(text).join(" ")) && alias_in(&toks(&food)).is_none() { return (String::new(), text.trim().to_string()); }
    (words[..i].join(" "), food)
}

/// What a measure weighs when nothing better is known (a slice of bread, a spoonful).
pub fn unit_grams(unit: &str) -> Option<f32> {
    match unit { "slice" => Some(30.0), "strip" => Some(10.0), "link" => Some(45.0), "patty" => Some(85.0), "stick" => Some(113.0), "clove" => Some(3.0), _ => fallback_unit_grams(unit) }
}

fn fallback_unit_grams(unit: &str) -> Option<f32> {
    Some(match unit { "cup" | "bowl" | "glass" => 240.0, "tbsp" | "tablespoon" => 15.0, "tsp" | "teaspoon" => 5.0, "can" | "bottle" => 355.0, "pint" => 473.0,
        "shot" => 44.0, "handful" => 30.0, "scoop" => 30.0, "ml" => 1.0, "l" | "liter" => 1000.0, _ => return None })
}

fn unit_names(unit: &str) -> &'static [&'static str] {
    match unit { "tbsp" | "tablespoon" => &["tbsp", "tablespoon"], "tsp" | "teaspoon" => &["tsp", "teaspoon"], "cup" => &["cup"], "slice" => &["slice"],
        "strip" => &["strip", "slice"], "link" => &["link"], "patty" => &["patty"], "can" => &["can"], "bottle" => &["bottle"], "stick" => &["stick"],
        "clove" => &["clove"], "fillet" | "filet" => &["fillet", "filet"], "piece" => &["piece"], "scoop" => &["scoop"], "glass" => &["glass", "cup"], "bowl" => &["bowl", "cup"], _ => &[] }
}

/// Grams of `amount` of `food`. `one` is what a plain count means for this food (a common
/// name's own weight); without it the food's first household portion, else 100 g.
fn grams_of(food: &Food, amount: &Amount, one: Option<f32>) -> f32 {
    if let Some(per) = weight_unit(&amount.unit) { return amount.qty * per; }
    // "A large bowl", "a small glass", "a big slice", "a large serving": more or less of it.
    // A measured cup or spoon is not made larger by the word, and "1 large egg" has no unit.
    if amount.size != 1.0 && matches!(amount.unit.as_str(), "bowl" | "glass" | "slice" | "piece" | "serving" | "scoop" | "handful") {
        let usual = Amount { qty: amount.qty, unit: amount.unit.clone(), size: 1.0 };
        return grams_of(food, &usual, one) * amount.size;
    }
    if !amount.unit.is_empty() && !matches!(amount.unit.as_str(), "piece" | "serving") {
        // "A glass", "a bowl", "a can", "a scoop" of a food with a common name is that name's
        // own portion (a glass of wine is 5 oz, not a cup), unless USDA measured that very unit.
        let vague = matches!(amount.unit.as_str(), "glass" | "bowl" | "can" | "scoop" | "bottle");
        let own = |names: &[&str]| food.portions.iter().find(|(_, what, _)| what.to_lowercase().split(|c: char| !c.is_alphabetic()).any(|w| names.contains(&singular(w).as_str())));
        if vague {
            if let Some((a, _, g)) = own(&[amount.unit.as_str()]) { return amount.qty * g / a.max(0.0001); }
            if let Some(g) = one { return amount.qty * g; }
        }
        if let Some((a, _, g)) = own(unit_names(&amount.unit)) { return amount.qty * g / a.max(0.0001); }
        if let Some(g) = fallback_unit_grams(&amount.unit) { return amount.qty * g; }
    }
    let unit_weight = one.or_else(|| food.portions.first().map(|(a, _, g)| g / a.max(0.0001))).unwrap_or(100.0);
    amount.qty * unit_weight
}

// ── lookup ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
pub struct Numbers { pub kcal: f32, pub protein: f32, pub fat: f32, pub carbs: f32, pub fiber: f32 }

impl Numbers {
    pub fn zero() -> Self { Numbers { kcal: 0.0, protein: 0.0, fat: 0.0, carbs: 0.0, fiber: 0.0 } }
    fn of(food: &Food, grams: f32) -> Self {
        let k = grams / 100.0;
        Numbers { kcal: food.kcal * k, protein: food.protein * k, fat: food.fat * k, carbs: food.carbs * k, fiber: food.fiber * k }
    }
    /// As they are shown and stored: whole calories, grams to one decimal. An entry is rounded
    /// once, so the reply, the window and the totals all add up to the same numbers.
    pub fn rounded(&self) -> Self {
        let r1 = |v: f32| (v * 10.0).round() / 10.0;
        Numbers { kcal: self.kcal.round(), protein: r1(self.protein), fat: r1(self.fat), carbs: r1(self.carbs), fiber: r1(self.fiber) }
    }
    /// Carbohydrate less fiber, never below zero: what a keto or low-carb count means by "carbs".
    pub fn net_carbs(&self) -> f32 { (self.carbs - self.fiber).max(0.0) }
    pub fn times(&self, k: f32) -> Self { Numbers { kcal: self.kcal * k, protein: self.protein * k, fat: self.fat * k, carbs: self.carbs * k, fiber: self.fiber * k } }
    pub fn add(&mut self, o: &Numbers) { self.kcal += o.kcal; self.protein += o.protein; self.fat += o.fat; self.carbs += o.carbs; self.fiber += o.fiber; }
}

#[derive(Debug, Clone, Serialize)]
pub struct Found {
    pub fdc_id: u32,
    /// USDA's own name for the row, so the log can show what the numbers are of.
    pub matched: String,
    pub grams: f32,
    pub numbers: Numbers,
    /// True when a common name decided it with nothing beside it that changes the food;
    /// false for every kind of guess (`how` says which).
    pub sure: bool,
    /// How the row was come by, which says how far it can be trusted when it is not sure.
    pub how: How,
}

/// How the table came by a row for what was said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum How {
    /// A common name, with only words about how it was made or how big it was beside it.
    Name,
    /// A made dish by its common name: a typical recipe's numbers ("a bowl of chili").
    Typical,
    /// A row that has every word said ("chicken salad", "edamame").
    Row,
    /// A dish was said with other words: the dish itself or a typical one of its kind
    /// ("turkey chili" as chili, "peanut butter and jelly sandwich" as a sandwich).
    Kind,
    /// A common name that is only part of what was said ("grilled salmon rice bowl" as
    /// plain salmon).
    Part,
    /// No common name at all, and no row with every word said: the row that shares the most
    /// words ("Deluxe McCrispy" as a deluxe breakfast).
    Words,
}

impl How {
    /// True when the row stands for the whole of what was said, so its numbers are of that
    /// food or of a typical one of its kind. False when it answers for a part only: another
    /// food more often than not. Measured 2026-12-09 on 55 restaurant dishes with published
    /// calories (docs/BENCHMARKS.md 5c): `Part` and `Words` rows were within 20% on 3 of 40
    /// and too low on 36.
    pub fn whole(self) -> bool { !matches!(self, How::Part | How::Words) }
}

/// True when the food says a made dish ("stuffed cabbage rolls", "turkey sandwich").
pub fn names_dish(food: &str) -> bool { toks(food).iter().any(|t| DISH.contains(&t.as_str())) }

/// Look a food up. None when nothing in the table shares a word with it.
pub fn lookup(food: &str, amount: &str) -> Option<Found> {
    let q = toks(food);
    if q.is_empty() { return None; }
    let amt = parse_amount(amount);
    // The dish words said. With one, a common name that leaves words over counts only when
    // it names the dish itself ("turkey chili" is chili; "chicken noodle soup" is not chicken).
    let dishes: Vec<&String> = q.iter().filter(|t| DISH.contains(&t.as_str())).collect();
    let all_words_row = |q: &[String]| -> Option<usize> {
        let &(score, o) = overlap(q, 1).first()?;
        (score >= 1.5 && !FOODS[o].brand && q.iter().all(|t| FOODS[o].toks.contains(t)) && !FOODS[o].toks.iter().any(|t| !q.contains(t) && ODD.contains(&t.as_str()))).then_some(o)
    };
    if let Some((mut idx, mut one, mut label, rest_neutral, run)) = alias_run(&q) {
        // "chicken salad" holds the common name "chicken" and a word that changes what it is:
        // a row that has every word said is the better guess; either way it is marked unsure.
        if !rest_neutral {
            if let Some(o) = all_words_row(&q) {
                let f = &FOODS[o];
                let grams = grams_of(f, &amt, None);
                return Some(Found { fdc_id: f.id, matched: f.desc.to_string(), grams, numbers: Numbers::of(f, grams), sure: false, how: How::Row });
            }
            if !dishes.is_empty() && !q[run].iter().any(|t| DISH.contains(&t.as_str()) && !DISH_NOT_GENERIC.contains(&t.as_str())) {
                // "Peanut butter and jelly sandwich" holds the common name "peanut butter": it is
                // a sandwich, a typical one, when the dish said stands for its kind; else not found.
                let kind = dishes.iter().rev().filter(|d| !DISH_NOT_GENERIC.contains(&d.as_str())).find_map(|d| ALIASES.get(d.as_str()));
                match kind { Some(&(i, g, l)) => { idx = i; one = g; label = l; } None => return None }
            }
        }
        let f = &FOODS[idx];
        // A count of two or more of a food measured by the ounce or cup counts pieces; one,
        // or no amount, is the portion itself (a model writes "1" for "some almonds").
        let counted = amt.unit.is_empty() && amt.qty >= 2.0;
        let grams = match piece_weight(one, label) { Some(piece) if counted => amt.qty * piece, _ => grams_of(f, &amt, Some(one)) };
        // A made dish's numbers are a typical recipe's: worth a look, so it is marked unsure.
        let how = match (rest_neutral, label.contains("typical"), dishes.is_empty()) { (true, false, _) => How::Name, (true, true, _) => How::Typical, (false, _, false) => How::Kind, (false, _, true) => How::Part };
        return Some(Found { fdc_id: f.id, matched: f.desc.to_string(), grams, numbers: Numbers::of(f, grams), sure: how == How::Name, how });
    }
    let (score, idx) = *overlap(&q, 1).first()?;
    if score < 0.9 { return None; }
    let f = &FOODS[idx];
    // A dish no common name covers is the row that says the dish, or is not found.
    if !dishes.is_empty() && !dishes.iter().any(|t| f.toks.contains(t)) { return None; }
    let grams = grams_of(f, &amt, None);
    let how = if q.iter().all(|t| f.toks.contains(t)) { How::Row } else { How::Words };
    Some(Found { fdc_id: f.id, matched: f.desc.to_string(), grams, numbers: Numbers::of(f, grams), sure: false, how })
}

/// Other rows the food could be, for "not right? pick another" in the log.
pub fn alternatives(food: &str, n: usize) -> Vec<(u32, String)> {
    overlap(&toks(food), n).into_iter().map(|(_, i)| (FOODS[i].id, FOODS[i].desc.to_string())).collect()
}

/// The numbers for a chosen row and an amount.
pub fn numbers_for(fdc_id: u32, food: &str, amount: &str) -> Option<Found> {
    let f = FOODS.iter().find(|f| f.id == fdc_id)?;
    let q = toks(food);
    let one = alias_in(&q).filter(|(idx, ..)| FOODS[*idx].id == fdc_id).map(|(_, g, ..)| g);
    let grams = grams_of(f, &parse_amount(amount), one);
    Some(Found { fdc_id, matched: f.desc.to_string(), grams, numbers: Numbers::of(f, grams), sure: true, how: How::Name })
}

// ── days and meals ───────────────────────────────────────────────────────────

pub fn today() -> chrono::NaiveDate { chrono::Local::now().date_naive() }

/// "today", "yesterday", "2026-12-05", "", a weekday name (the most recent one, today included).
pub fn resolve_day(text: &str, today: chrono::NaiveDate) -> chrono::NaiveDate {
    use chrono::Datelike;
    let t = text.trim().to_lowercase();
    if let Ok(d) = chrono::NaiveDate::parse_from_str(&t, "%Y-%m-%d") { return d; }
    if t.contains("day before yesterday") { return today - chrono::Duration::days(2); }
    if t.contains("yesterday") || t == "last night" { return today - chrono::Duration::days(1); }
    const DAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
    if let Some(i) = DAYS.iter().position(|d| t.contains(d)) {
        let back = (today.weekday().num_days_from_monday() as i64 - i as i64).rem_euclid(7);
        return today - chrono::Duration::days(back);
    }
    today
}

/// breakfast, lunch, dinner or snack; anything else by the hour it is now.
pub fn resolve_meal(text: &str, hour: u32) -> &'static str {
    let t = text.trim().to_lowercase();
    if t.contains("breakfast") || t.contains("morning") { "breakfast" }
    else if t.contains("lunch") || t.contains("noon") { "lunch" }
    else if t.contains("dinner") || t.contains("supper") || t.contains("evening") { "dinner" }
    else if t.contains("snack") { "snack" }
    else if hour < 11 { "breakfast" } else if hour < 15 { "lunch" } else if hour < 21 { "dinner" } else { "snack" }
}

/// Numbers the person stated themselves, in an action line's last field or a typed line:
/// "200 kcal, 20 p, 5 c, 9 f", "200 calories 20g protein". None unless calories are among them:
/// "2 c rice" is two cups, and a food with protein but no calories stated is not a food's numbers.
pub fn stated_numbers(text: &str) -> Option<Numbers> {
    let words: Vec<String> = text.to_lowercase().replace(',', " ").split_whitespace().map(|w| w.trim_matches(|c: char| c == '.' || c == ';').to_string()).collect();
    let mut n = Numbers::zero();
    let mut any = false;
    let mut i = 0;
    let mut cal = false;
    while i < words.len() {
        let w = &words[i];
        let (val, mut label) = match w.find(|c: char| c.is_alphabetic()) {
            Some(k) if k > 0 => (w[..k].parse::<f32>().ok(), w[k..].to_string()),
            None => (w.parse::<f32>().ok(), String::new()),
            _ => (None, String::new()),
        };
        if let Some(v) = val {
            if label.is_empty() || label == "g" || label == "grams" { if let Some(next) = words.get(i + 1) { label = next.clone(); i += 1; } }
            if label == "g" || label == "grams" { if let Some(next) = words.get(i + 1) { label = next.clone(); i += 1; } }
            match label.as_str() {
                "kcal" | "cal" | "cals" | "calorie" | "calories" => { n.kcal = v; any = true; cal = true; }
                "p" | "protein" => { n.protein = v; any = true; }
                "f" | "fat" => { n.fat = v; any = true; }
                "c" | "carb" | "carbs" | "carbohydrate" | "carbohydrates" => { n.carbs = v; any = true; }
                "fiber" | "fibre" => { n.fiber = v; any = true; }
                _ => {}
            }
        }
        i += 1;
    }
    if any && cal { Some(n) } else { None }
}

/// The parts of a log line after the food, whatever order the model put them in: a small
/// model writes `eggs | breakfast` or `2 eggs | today` as readily as the form it was shown.
pub struct LogFields { pub food: String, pub amount: String, pub meal: String, pub day: String, pub stated: Option<Numbers> }

pub fn read_fields(food: &str, rest: &[&str]) -> LogFields {
    let mut f = LogFields { food: food.trim().to_string(), amount: String::new(), meal: String::new(), day: String::new(), stated: None };
    for raw in rest {
        let t = raw.trim().to_lowercase();
        if t.is_empty() { continue; }
        let is_meal = ["breakfast", "lunch", "dinner", "supper", "snack", "brunch"].iter().any(|m| t == *m || t == format!("{}s", m));
        let is_day = t == "today" || t == "tonight" || t == "this morning" || t.contains("yesterday") || t == "last night" || chrono::NaiveDate::parse_from_str(&t, "%Y-%m-%d").is_ok()
            || ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"].iter().any(|d| t == *d || t == format!("last {}", d) || t == format!("on {}", d));
        if is_meal && f.meal.is_empty() { f.meal = if t.starts_with("brunch") { "lunch".into() } else { t }; }
        else if is_day && f.day.is_empty() { f.day = t; }
        else if let Some(n) = stated_numbers(&t) { f.stated = Some(n); }
        else if f.amount.is_empty() { f.amount = raw.trim().to_string(); }
    }
    // An amount in the food's place ("two eggs | 2", "8 oz ribeye | 1", "bowl of chili | 1"): it
    // is taken off the food, and it is the amount unless the amount field says more.
    let (a, name) = split_amount(&f.food);
    if !a.is_empty() && !toks(&name).is_empty() {
        let (in_food, field) = (parse_amount(&a), parse_amount(&f.amount));
        let has_number = a.split_whitespace().any(|w| number(w).is_some() || w.chars().next().map_or(false, |c| c.is_ascii_digit()));
        f.amount = if f.amount.trim().is_empty() { a }
            else if !has_number && field.unit.is_empty() { format!("{} {}", f.amount.trim(), a) }             // "1" + "bowl"
            else if field.unit.is_empty() && (field.qty == 1.0 || field.qty == in_food.qty) { a }                // the model's habitual "1", or the same count twice
            else { f.amount.clone() };
        f.food = name;
    }
    f
}

/// The app's own check on a log line (2026-12-06): a 4B model writes one for "how am I doing
/// today?" (copying the example or the log itself, which would enter the day twice) and for
/// food nobody named. A line is kept only when the message is not a question and names the
/// food: at least one word of it, plurals aside.
pub fn said_they_ate(message: &str, food: &str) -> bool {
    let m = message.trim().to_lowercase();
    if m.ends_with('?') { return false; }
    let first = m.split(|c: char| !c.is_alphanumeric()).find(|w| !w.is_empty()).unwrap_or("");
    if matches!(first, "what" | "how" | "should" | "can" | "could" | "would" | "is" | "are" | "do" | "does" | "did" | "why" | "when" | "where" | "which" | "who") { return false; }
    if about_someone_else(&m) { return false; }
    let said = toks(&m);
    let (_, name) = split_amount(food);
    toks(&name).iter().any(|t| !NEUTRAL.contains(&t.as_str()) && said.contains(t))
}

/// What the reply says when the only food in a message was someone else's.
pub const NOT_YOURS_NOTE: &str = "Not logged: the food log counts only what you eat yourself.";

/// Someone else's food is not the user's ("my son ate three hot dogs", "she had a salad");
/// "my wife and I had pizza" is, and so is anything said of "we".
pub fn about_someone_else(message: &str) -> bool {
    let m = message.to_lowercase();
    let words: Vec<&str> = m.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let me = words.iter().any(|w| matches!(*w, "i" | "we" | "me" | "myself" | "ive" | "im"));
    const ATE: &[&str] = &["ate", "had", "has", "eats", "drank", "drinks", "got", "ordered", "finished"];
    let other = words.windows(3).any(|w| matches!(w[0], "my" | "our" | "his" | "her" | "their" | "the") && ATE.contains(&w[2]) && !matches!(w[1], "breakfast" | "lunch" | "dinner" | "snack" | "meal"))
        || words.windows(2).any(|w| matches!(w[0], "he" | "she" | "they") && ATE.contains(&w[1]));
    other && !me
}

/// "My son ate three hot dogs": someone else, an eating word, and after it a food the table
/// is sure of. The food is asked for because this is also run on words heard hands-free,
/// where "she had a great time" on the television must stay unanswered.
pub fn someone_elses_food(message: &str) -> bool {
    if !about_someone_else(message) { return false; }
    let m = message.to_lowercase();
    let words: Vec<&str> = m.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let Some(at) = words.iter().position(|w| matches!(*w, "ate" | "had" | "has" | "eats" | "drank" | "drinks" | "ordered" | "finished")) else { return false };
    let after = &words[at + 1..];
    (1..=2).any(|n| after.windows(n).any(|w| { let item = w.join(" "); !NEUTRAL.contains(&item.as_str()) && number(&item).is_none() && lookup(&item, "").map_or(false, |f| f.sure) }))
}

/// "I had two eggs and a slice of toast", "we made chili last night", "I bought eggs": said
/// of oneself, one of `verbs`, and after it a food the table is sure of or a made dish. Run
/// on words heard hands-free before any model is asked (kits::heard_statement, KI-166),
/// where "I had a great time" and "I made a mistake" must stay unanswered.
pub fn own_food_after(message: &str, verbs: &[&str]) -> bool {
    if about_someone_else(message) { return false; }
    let m = message.to_lowercase();
    let words: Vec<&str> = m.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let Some(at) = words.iter().position(|w| verbs.contains(w)) else { return false };
    if !words[..at].iter().any(|w| matches!(*w, "i" | "we" | "ive" | "weve")) { return false; }
    let after = &words[at + 1..];
    (1..=2).any(|n| after.windows(n).any(|w| {
        let item = w.join(" ");
        !NEUTRAL.contains(&item.as_str()) && number(&item).is_none()
            && (lookup(&item, "").map_or(false, |f| f.sure) || (n == 1 && DISH.contains(&singular(&item).as_str())))
    }))
}

/// Numbers on a log line count only when the user gave them: the calories must be a number in
/// the message. The model fills that field from its own head otherwise (bench, 2026-12-06).
pub fn stated_by_user(message: &str, n: &Numbers) -> bool {
    let want = n.kcal.round() as i64;
    message.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|w| w.parse::<f32>().ok()).any(|v| v.round() as i64 == want)
}

/// A reply whose food log lines were all refused must not keep saying "Logged your lunch":
/// that sentence goes, and what is left may be nothing.
pub fn without_logged_claim(reply: &str) -> String {
    reply.split_inclusive(|c| c == '.' || c == '!' || c == '\n').filter(|s| !s.trim_start().to_lowercase().starts_with("logged")).collect::<String>().trim().to_string()
}

/// Is this one food with a common name of its own, though it is said in several words with
/// "and" among them ("half and half", "macaroni and cheese")? The Grocery list asks, so that
/// "add macaroni and cheese" is one thing to buy and "add milk and eggs" is two.
pub fn one_food(text: &str) -> bool {
    let t = toks(text);
    t.len() > 1 && ALIASES.contains_key(&t.join(" "))
}

/// "oatmeal with blueberries", "spaghetti and meatballs", "eggs, bacon and toast" are several
/// foods; "half and half" and "macaroni and cheese" are one when they have a common name.
pub fn split_foods(food: &str) -> Vec<String> {
    let whole = food.trim();
    if ALIASES.contains_key(&toks(whole).join(" ")) { return vec![whole.to_string()]; }
    let mut parts: Vec<String> = vec![String::new()];
    for w in whole.split_whitespace() {
        let l = w.to_lowercase();
        let comma = w.ends_with(',');
        if matches!(l.as_str(), "and" | "with" | "plus" | "&") { parts.push(String::new()); continue; }
        let last = parts.last_mut().unwrap();
        if !last.is_empty() { last.push(' '); }
        last.push_str(w.trim_end_matches(','));
        if comma { parts.push(String::new()); }
    }
    let parts: Vec<String> = parts.into_iter().map(|p| p.trim().to_string()).filter(|p| !toks(p).is_empty()).collect();
    // Only when every part is a food on its own: "peanut butter and jelly sandwich" stays whole.
    if parts.len() > 1 && parts.iter().all(|p| { let (_, f) = split_amount(p); alias_in(&toks(&f)).map_or(false, |a| a.3) }) { parts } else { vec![whole.to_string()] }
}

// ── a sentence said in the food log ──────────────────────────────────────────
// Matt, 2026-12-24, when kits by plain sentences in the conversation were set aside
// (kits::by_sentence_on): "maybe we need to just have them open the diet app when they want
// to add what they just ate and then dictate, I had this, that, and the other for lunch or
// dinner, with a prompt that understands it's within the diet app." The food log's own
// reader reads a list ("2 eggs and toast"). A sentence it took for one food: "I had two
// eggs and toast for lunch" became one entry named after the whole sentence, counted as an
// egg, with the toast lost (tried 2026-12-24). So a line that is said as a sentence goes to
// the model the person has chosen, alone: no conversation, no memories, nothing of any other
// kit. The model is asked for one thing, the foods as a plain list (sentence_prompt), and
// the app keeps the list only when every word of it was said and no food the table knows by
// name was left out (listed_foods). Each line then goes through the reader as if it had
// been typed, so the numbers come from the food table as they always do. A list typed as a
// list never goes to a model, and neither does a sentence when the model is on the device:
// tried 2026-12-25 on the phone's model with the fourteen made-up sentences of
// labs/reply_bench/cases_diet_sentences.json, it left out a food that was said in two of
// them, which nothing on the page would have shown.

fn said_words(text: &str) -> Vec<String> {
    text.to_lowercase().replace(['\u{2019}', '\u{2018}'], "'").split(|c: char| c.is_whitespace() || c == ',' || c == ';' || c == ':' || c == '(' || c == ')')
        .map(|w| w.trim_matches(|c: char| !(c.is_alphanumeric() || c == '%')).to_string()).filter(|w| !w.is_empty()).collect()
}

/// Is the line said as a sentence, and not typed as a list? "I had two eggs and toast",
/// "just ate a banana", "chicken salad for lunch". A list is read by the app with no model.
pub fn said_as_sentence(text: &str) -> bool {
    let words = said_words(text);
    let low = format!(" {} ", words.join(" "));
    const SAYS: &[&str] = &["i", "i've", "i'd", "we", "we've", "had", "ate", "eaten", "drank", "having", "have"];
    const WHEN: &[&str] = &[" for breakfast ", " for lunch ", " for dinner ", " for supper ", " for a snack ", " for my snack ", " as a snack ",
        " this morning ", " this afternoon ", " this evening ", " tonight ", " last night "];
    words.iter().any(|w| SAYS.contains(&w.as_str())) || WHEN.iter().any(|w| low.contains(w))
}

/// The meal a sentence names, when it names one: "for lunch", "as a snack", "lunch was a
/// turkey sandwich", "this morning". None for "a breakfast burrito": that is a food.
pub fn meal_said(text: &str) -> Option<&'static str> {
    let words = said_words(text);
    let meal = |w: &str| match w { "breakfast" => Some("breakfast"), "lunch" => Some("lunch"), "dinner" | "supper" => Some("dinner"), "snack" => Some("snack"), _ => None };
    let leads = |w: Option<&String>| w.map_or(false, |w| matches!(w.as_str(), "for" | "at" | "as"));
    for (i, w) in words.iter().enumerate() {
        let Some(m) = meal(w) else { continue };
        let own = i >= 2 && matches!(words[i - 1].as_str(), "my" | "a" | "the") && leads(words.get(i - 2));
        if (i >= 1 && leads(words.get(i - 1))) || own { return Some(m); }
        // The line opens with the meal: "lunch was ...", "my breakfast: ...".
        let opens = i == 0 || (i == 1 && words[0] == "my");
        if opens && (words.get(i + 1).map_or(true, |n| matches!(n.as_str(), "was" | "is" | "today" | "i" | "we")) || text.to_lowercase().contains(&format!("{}:", w))) { return Some(m); }
    }
    if words.iter().any(|w| w == "morning") { return Some("breakfast"); }
    if words.iter().any(|w| w == "noon") { return Some("lunch"); }
    if words.iter().any(|w| w == "evening" || w == "tonight") { return Some("dinner"); }
    None
}

/// What the chosen model is asked when a sentence is said in the food log: the foods as a
/// plain list, and nothing else. It is given the sentence alone.
pub fn sentence_prompt(said: &str) -> String {
    format!("A person told their food log what they ate or drank. Write it as a plain list and nothing else.\n\
        One line for each food or drink: the amount first, as they said it, then the food in their own words (\"2 eggs\", \"a cup of white rice\", \"toast\"). With no amount said, write the food alone.\n\
        Use only words they said. Do not add, drop or change a food, do not guess an amount, and write no calories and no comments. Leave out which meal it was and when they ate.\n\
        If nothing they said is a food or a drink, reply with the one word NONE.\n\n\
        They said: \"{}\"", said.trim().replace('"', "'"))
}

/// What a model's reply to `sentence_prompt` comes to.
#[derive(Debug, PartialEq)]
pub enum Listed {
    /// The foods, one line each, as the app will read them.
    Foods(Vec<String>),
    /// The model found no food or drink in what was said, and the table knows none in it.
    Nothing,
    /// A list the app does not keep (see `listed_foods`). The line is read as it stands.
    Untrusted,
}

/// The foods the table knows by a common name in what was said, each as the table spells
/// it: "oatmeal", "blueberry", "macaroni cheese". The longest name wins where two overlap.
fn foods_named(text: &str) -> Vec<String> {
    let q = toks(text);
    let (mut out, mut i) = (Vec::new(), 0);
    'next: while i < q.len() {
        for len in (1..=4usize.min(q.len() - i)).rev() {
            let name = q[i..i + len].join(" ");
            if ALIASES.contains_key(&name) { out.push(name); i += len; continue 'next; }
        }
        i += 1;
    }
    out
}

/// The foods in a model's reply to `sentence_prompt`. The list is not kept when a line
/// holds a word, a measure or a number that the person did not say, when a food the table
/// knows by name was said and is in no line, or when there are more than twelve lines. A
/// count of one is allowed ("a banana" may come back as "1 banana"), and so is another
/// spelling of the same measure ("six ounces" as "6 oz").
pub fn listed_foods(reply: &str, said: &str) -> Listed {
    let heard = said_words(said);
    let named = foods_named(said);
    let heard_numbers: Vec<f32> = heard.iter().filter_map(|w| number(w)).collect();
    let number_said = |v: f32| (v - 1.0).abs() < 0.001 || heard_numbers.iter().any(|h| (h - v).abs() < 0.001);
    let same_unit = |a: &str, b: &str| match (weight_unit(a), weight_unit(b)) { (Some(x), Some(y)) => x == y, _ => singular(a) == singular(b) };
    let same_word = |a: &str, b: &str| { let (a, b) = (singular(a), singular(b)); a == b || (a.len() >= 4 && b.len() >= 4 && (a.starts_with(&b) || b.starts_with(&a))) };
    let is_unit = |w: &str| weight_unit(w).is_some() || UNIT_WORDS.contains(&w);
    // "6oz": the number and the measure in one word.
    let joined = |w: &str| -> Option<(f32, String)> { let k = w.find(|c: char| c.is_alphabetic())?; if k == 0 { return None; } Some((number(&w[..k])?, w[k..].to_string())) };
    let unit_said = |u: &str| heard.iter().any(|h| same_unit(h, u) || joined(h).map_or(false, |(_, hu)| same_unit(&hu, u)));
    let mut foods: Vec<String> = Vec::new();
    for line in reply.lines() {
        let mut line = line.trim().trim_start_matches(|c: char| c == '-' || c == '*' || c == '\u{2022}').trim();
        // A numbered list: "1. 2 eggs". ("1.5 cups of rice" has no space after the point.)
        if let Some((n, rest)) = line.split_once(|c: char| c == '.' || c == ')') {
            if !n.is_empty() && n.len() <= 2 && n.chars().all(|c| c.is_ascii_digit()) && rest.starts_with(' ') { line = rest.trim(); }
        }
        let line = line.trim_matches(|c: char| c == '"' || c == '\'' || c == '`').trim_end_matches(|c: char| c == '.' || c == ',' || c == ';').trim();
        if line.is_empty() { continue; }
        if line.eq_ignore_ascii_case("none") { return if foods.is_empty() && named.is_empty() { Listed::Nothing } else { Listed::Untrusted }; }
        if line.chars().count() > 80 { return Listed::Untrusted; }
        for w in said_words(line) {
            if matches!(w.as_str(), "of" | "a" | "an" | "the") { continue; }
            let from_what_was_said = if let Some(v) = number(&w) { number_said(v) }
                else if let Some((v, unit)) = joined(&w).filter(|(_, u)| is_unit(u)) { number_said(v) && unit_said(&unit) }
                else if is_unit(&w) { unit_said(&w) }
                else { heard.iter().any(|h| same_word(h, &w)) };
            if !from_what_was_said { return Listed::Untrusted; }
        }
        foods.push(line.to_string());
    }
    if foods.is_empty() || foods.len() > 12 { return Listed::Untrusted; }
    // A food the table knows by name was said and is in no line: the model left it out.
    let listed: Vec<String> = foods.iter().flat_map(|l| toks(l)).collect();
    if named.iter().any(|name| !name.split(' ').all(|w| listed.iter().any(|l| l == w))) { return Listed::Untrusted; }
    Listed::Foods(foods)
}

/// What a reply ends with when it took entries out of the food log.
pub fn unlogged_note(names: &[String]) -> Option<String> {
    let names: Vec<String> = names.iter().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
    match names.len() { 0 => None, 1 => Some(format!("Taken out of the food log: {}.", names[0])), n => Some(format!("Taken out of the food log: {} and {}.", names[..n - 1].join(", "), names[n - 1])) }
}

/// The part of a typed line before the numbers the person stated: "protein bar 200 kcal 20 g
/// protein" is "protein bar".
pub fn before_numbers(text: &str) -> String {
    const CAL: &[&str] = &["kcal", "cal", "cals", "calorie", "calories"];
    let clean = |w: &str| w.trim_matches(|c: char| matches!(c, ',' | '.' | ':' | '(' | ')')).to_lowercase();
    let words: Vec<&str> = text.split_whitespace().collect();
    for i in 1..words.len() {
        let w = clean(words[i]);
        if !w.starts_with(|c: char| c.is_ascii_digit()) { continue; }
        let glued = w.find(|c: char| c.is_alphabetic()).map_or(false, |k| CAL.contains(&&w[k..]));
        let next = words.get(i + 1).map_or(false, |n| CAL.contains(&clean(n).as_str()));
        if glued || next { return words[..i].join(" ").trim_end_matches(|c: char| matches!(c, ',' | ':' | '-' | '(')).trim().to_string(); }
    }
    text.trim().to_string()
}

// ── the log ──────────────────────────────────────────────────────────────────

pub const NAMESPACE: &str = "diet";
const TAG: &str = "kit:diet";

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub id: i32,
    /// The food as the person said it.
    pub food: String,
    pub amount: String,
    pub meal: String,
    pub day: String,
    pub grams: f32,
    pub numbers: Numbers,
    /// What the numbers are of: USDA's row name, "your numbers", or "" when none were found.
    pub matched: String,
    pub fdc_id: Option<u32>,
    /// "online": a product from Open Food Facts, worth a look against the package;
    /// "table": a common name; "guess": anything less sure, worth a look; "stated": the person's
    /// own numbers; "none": nothing found, numbers wanted.
    pub source: String,
    /// How many products online could be this food, when the lookup is on, no brand was
    /// named and so none was taken by itself: the person picks. 0 otherwise.
    pub choices: u32,
}

fn round1(v: f32) -> String { let r = (v * 10.0).round() / 10.0; if r.fract() == 0.0 { format!("{:.0}", r) } else { format!("{:.1}", r) } }

fn entry_tags(e: &Entry) -> Vec<String> {
    let mut t = vec![TAG.to_string(), format!("day:{}", e.day), format!("meal:{}", e.meal), format!("src:{}", e.source),
        format!("kcal:{}", round1(e.numbers.kcal)), format!("p:{}", round1(e.numbers.protein)), format!("f:{}", round1(e.numbers.fat)),
        format!("c:{}", round1(e.numbers.carbs)), format!("fb:{}", round1(e.numbers.fiber)), format!("g:{}", round1(e.grams))];
    if !e.amount.trim().is_empty() { t.push(format!("amt:{}", e.amount.trim())); }
    if let Some(id) = e.fdc_id { t.push(format!("fdc:{}", id)); }
    if !e.matched.is_empty() { t.push(format!("as:{}", e.matched)); }
    // Products to pick from stay on offer while the numbers are nobody's or a model's estimate (KI-162).
    if e.choices > 0 && (matches!(e.source.as_str(), "none" | "guess") || is_estimate(e)) { t.push(format!("pick:{}", e.choices)); }
    t
}

fn entry_from_row(id: i32, title: Option<String>, tags: &[String]) -> Entry {
    let v = |p: &str| crate::kits::tag_value(tags, p).unwrap_or("");
    let n = |p: &str| v(p).parse::<f32>().unwrap_or(0.0);
    Entry {
        id, food: title.unwrap_or_default(), amount: v("amt:").to_string(), meal: v("meal:").to_string(), day: v("day:").to_string(), grams: n("g:"),
        numbers: Numbers { kcal: n("kcal:"), protein: n("p:"), fat: n("f:"), carbs: n("c:"), fiber: n("fb:") },
        matched: v("as:").to_string(), fdc_id: v("fdc:").parse().ok(), source: v("src:").to_string(), choices: v("pick:").parse().unwrap_or(0),
    }
}

/// What the memory row says in words, so the log reads sensibly in the Memory Manager and search.
fn entry_text(e: &Entry) -> String {
    let what = if e.amount.trim().is_empty() { e.food.clone() } else { format!("{} {}", e.amount.trim(), e.food) };
    if e.source == "none" { return format!("Ate {} ({}, {}). No numbers yet.", what, e.meal, e.day); }
    format!("Ate {} ({}, {}): {} kcal, {} g carbs, {} g protein, {} g fat.", what, e.meal, e.day,
        round1(e.numbers.kcal), round1(e.numbers.carbs), round1(e.numbers.protein), round1(e.numbers.fat))
}

/// Work out an entry from what was said. `stated` wins over the table.
pub fn build_entry(food: &str, amount: &str, meal: &str, day: &str, stated: Option<Numbers>, now: chrono::NaiveDateTime) -> Entry {
    build_entry_with(food, amount, meal, day, stated, now, &[])
}

/// The same, with the person's own foods (corrections they made before): one of those wins
/// over the table, and numbers stated this time win over both.
pub fn build_entry_with(food: &str, amount: &str, meal: &str, day: &str, stated: Option<Numbers>, now: chrono::NaiveDateTime, own: &[OwnFood]) -> Entry {
    use chrono::Timelike;
    let food = food.trim().trim_matches(|c: char| c == '"' || c == '.').to_string();
    let mut e = Entry { id: 0, food: food.clone(), amount: amount.trim().to_string(), meal: resolve_meal(meal, now.hour()).to_string(),
        day: resolve_day(day, now.date()).format("%Y-%m-%d").to_string(), grams: 0.0, numbers: Numbers::zero(), matched: String::new(), fdc_id: None, source: "none".into(), choices: 0 };
    let found = lookup(&food, amount);
    if let Some(f) = &found { e.grams = f.grams; e.matched = f.matched.clone(); e.fdc_id = Some(f.fdc_id); e.numbers = f.numbers.clone(); e.source = if f.sure { "table".into() } else { "guess".into() }; }
    if let Some(o) = own.iter().find(|o| o.key == food_key(&food)) { o.apply(&mut e, found.as_ref()); }
    if let Some(s) = stated { e.numbers = s; e.source = "stated".into(); e.matched = "your numbers".into(); e.fdc_id = None; }
    e.numbers = e.numbers.rounded();
    e
}

/// Log what was said as one food or, when it names several ("coffee with heavy cream"), as
/// one entry each: the amount given belongs to the first, the others carry their own or none.
pub async fn log(pool: &SqlitePool, user_id: &str, food: &str, amount: &str, meal: &str, day: &str, stated: Option<Numbers>) -> Result<Vec<Entry>, String> {
    if toks(food).is_empty() { return Err("no food named".into()); }
    let parts = if stated.is_some() { vec![food.trim().to_string()] } else { split_foods(food) };
    if parts.len() == 1 { return Ok(vec![log_one(pool, user_id, food, amount, meal, day, stated).await?]); }
    let mut out = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let (a, f) = split_amount(part);
        let a = if a.is_empty() && i == 0 { amount.to_string() } else { a };
        out.push(log_one(pool, user_id, &f, &a, meal, day, None).await?);
    }
    Ok(out)
}

async fn log_one(pool: &SqlitePool, user_id: &str, food: &str, amount: &str, meal: &str, day: &str, stated: Option<Numbers>) -> Result<Entry, String> {
    let own = own_foods(pool, user_id).await;
    let mut e = build_entry_with(food, amount, meal, day, stated.clone(), chrono::Local::now().naive_local(), &own);
    // A food the table has no sure answer for, with the tick box on: ask Open Food Facts once.
    // A product whose brand was named is taken and kept; with no brand named the entry only
    // carries how many products match, and the person picks (Matt, 2026-12-06: "bone broth"
    // had been counted as a powder). Off, unreachable or nothing fitting: the entry stays as it is.
    let kept = own.iter().any(|o| o.key == food_key(&e.food));
    if stated.is_none() && !kept && crate::diet_online::wanted_for(&e) && online_allowed(&crate::kits::answers(pool, "diet").await) {
        if let Ok(found) = crate::diet_online::search(&e.food, 12).await {
            if let Some(p) = crate::diet_online::best_branded(&e.food, &found) {
                crate::diet_online::put_on(&mut e, p);
                let _ = remember_product(pool, user_id, &e.food, p).await;
            } else {
                e.choices = crate::diet_online::matching(&e.food, &found) as u32;
            }
        }
    }
    let id = crate::memory::insert_memory(pool, Some(&e.food), &entry_text(&e), Some("kit"), None, None, None, None,
        Some(user_id), NAMESPACE, true, false, Some(serde_json::json!([])), None, None, None).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, id, &entry_tags(&e)).await?;
    e.id = id;
    Ok(e)
}

/// The entries of the days from `from` to `to` (YYYY-MM-DD, both included), oldest first.
pub async fn entries(pool: &SqlitePool, user_id: &str, from: &str, to: &str) -> Vec<Entry> {
    let rows: Vec<(i32, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, title, tags FROM memories WHERE user_id = ? AND namespace = ? AND tags LIKE ? ORDER BY id")
        .bind(user_id).bind(NAMESPACE).bind(format!("%\"{}\"%", TAG)).fetch_all(pool).await.unwrap_or_default();
    rows.into_iter().map(|(id, title, tags)| (id, title, crate::kits::parse_tags(tags.as_deref().unwrap_or("[]"))))
        .filter(|(_, _, tags)| !tags.iter().any(|t| t == OWN_TAG || t == WEIGHT_TAG || t == FAV_TAG))
        .map(|(id, title, tags)| entry_from_row(id, title, &tags))
        .filter(|e| e.day.as_str() >= from && e.day.as_str() <= to).collect()
}

pub async fn entry(pool: &SqlitePool, id: i32) -> Result<Entry, String> {
    let row: Option<(Option<String>, Option<String>)> = sqlx::query_as("SELECT title, tags FROM memories WHERE id = ? AND namespace = ?")
        .bind(id).bind(NAMESPACE).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    let (title, tags) = row.ok_or("no such entry")?;
    let tags = crate::kits::parse_tags(tags.as_deref().unwrap_or("[]"));
    if !tags.iter().any(|t| t == TAG) || tags.iter().any(|t| t == OWN_TAG || t == WEIGHT_TAG || t == FAV_TAG) { return Err("not a food log entry".into()); }
    Ok(entry_from_row(id, title, &tags))
}

// ── favorites ────────────────────────────────────────────────────────────────
// A food kept to log again with one tap (Matt, 2026-12-06: he looked a restaurant dish up,
// took it out of the log because he had not ordered it, and wanted it kept: "I don't want
// to necessarily delete it. Should we have some kind of favorites list"). One memory row
// per food in the diet namespace, tagged `fav`: a copy of the entry as it stood, numbers
// and all, with no day and no meal. Logging it again copies it into the day, so it counts
// exactly what the person saw, whatever the table or a lookup would say now. It is not in
// the log, so taking the entry out of the log leaves it; it syncs and goes with "Forget
// everything" like the rest.
const FAV_TAG: &str = "fav";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Favorite { pub id: i32, pub food: String, pub amount: String, pub numbers: Numbers }

async fn favorite_rows(pool: &SqlitePool, user_id: &str) -> Vec<Entry> {
    let rows: Vec<(i32, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, title, tags FROM memories WHERE user_id = ? AND namespace = ? AND tags LIKE ? ORDER BY id")
        .bind(user_id).bind(NAMESPACE).bind(format!("%\"{}\"%", FAV_TAG)).fetch_all(pool).await.unwrap_or_default();
    rows.into_iter().map(|(id, title, tags)| entry_from_row(id, title, &crate::kits::parse_tags(tags.as_deref().unwrap_or("[]")))).collect()
}

/// The favorites, by name. ("My foods" in the window is the older list of corrections, `own`.)
pub async fn favorites(pool: &SqlitePool, user_id: &str) -> Vec<Favorite> {
    let mut all: Vec<Favorite> = favorite_rows(pool, user_id).await.into_iter()
        .map(|e| Favorite { id: e.id, food: e.food, amount: e.amount, numbers: e.numbers }).collect();
    all.sort_by(|a, b| a.food.to_lowercase().cmp(&b.food.to_lowercase()));
    all
}

/// Keep a log entry as a favorite, in place of the same food and amount kept before.
pub async fn keep_favorite(pool: &SqlitePool, user_id: &str, entry_id: i32) -> Result<Favorite, String> {
    let e = entry(pool, entry_id).await?;
    let same: Vec<i32> = favorite_rows(pool, user_id).await.into_iter()
        .filter(|f| food_key(&f.food) == food_key(&e.food) && f.amount.trim().eq_ignore_ascii_case(e.amount.trim())).map(|f| f.id).collect();
    if !same.is_empty() { crate::kits::delete_rows(pool, &same).await?; }
    let what = if e.amount.trim().is_empty() { e.food.clone() } else { format!("{} {}", e.amount.trim(), e.food) };
    let text = format!("Food log, a favorite: {}: {} kcal, {} g carbs, {} g protein, {} g fat.", what,
        round1(e.numbers.kcal), round1(e.numbers.carbs), round1(e.numbers.protein), round1(e.numbers.fat));
    let id = crate::memory::insert_memory(pool, Some(&e.food), &text, Some("kit"), None, None, None, None,
        Some(user_id), NAMESPACE, true, false, Some(serde_json::json!([])), None, None, None).await.map_err(|e| e.to_string())?;
    let mut tags: Vec<String> = entry_tags(&e).into_iter().filter(|t| !t.starts_with("day:") && !t.starts_with("meal:") && !t.starts_with("pick:")).collect();
    tags.push(FAV_TAG.to_string());
    crate::kits::write_tags(pool, id, &tags).await?;
    Ok(Favorite { id, food: e.food, amount: e.amount, numbers: e.numbers })
}

pub async fn forget_favorite(pool: &SqlitePool, user_id: &str, id: i32) -> Result<(), String> {
    if !favorite_rows(pool, user_id).await.iter().any(|f| f.id == id) { return Err("not a favorite".into()); }
    crate::kits::delete_rows(pool, &[id]).await.map(|_| ())
}

/// Log a favorite on a day, under a meal ("" is the meal of the hour): a copy of what was kept.
pub async fn log_favorite(pool: &SqlitePool, user_id: &str, id: i32, meal: &str, day: &str) -> Result<Entry, String> {
    let mut e = favorite_rows(pool, user_id).await.into_iter().find(|f| f.id == id).ok_or("not a favorite")?;
    use chrono::Timelike;
    e.meal = resolve_meal(meal, chrono::Local::now().hour()).to_string();
    e.day = resolve_day(day, today()).format("%Y-%m-%d").to_string();
    e.choices = 0;
    let new = crate::memory::insert_memory(pool, Some(&e.food), &entry_text(&e), Some("kit"), None, None, None, None,
        Some(user_id), NAMESPACE, true, false, Some(serde_json::json!([])), None, None, None).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, new, &entry_tags(&e)).await?;
    e.id = new;
    Ok(e)
}

// ── the person's own foods ───────────────────────────────────────────────────
// A correction made in the log window is kept for the next time the same food is logged
// (Matt, 2026-12-06: "if the broccoli example is wrong and you need to change a cup of
// broccoli to be 3 carbs, is that saved somewhere?"). One memory row per food in the diet
// namespace, tagged `own`, so it syncs and backs up with the log and goes with "Forget
// everything". Either a row of the table picked by hand (`fdc:`), or numbers for a stated
// amount (`amt:`, and `g:` when the table knew its weight).

const OWN_TAG: &str = "own";

/// The name a correction is kept under: the food's words, plurals and order aside.
pub fn food_key(food: &str) -> String { let mut t = toks(food); t.sort(); t.dedup(); t.join(" ") }

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OwnFood {
    pub id: i32,
    pub key: String,
    /// The food as it was said when the correction was made.
    pub food: String,
    pub fdc_id: Option<u32>,
    /// What the numbers are for: "1 cup", "2", "" (one serving).
    pub amount: String,
    /// The weight of that amount, when the table knew it; 0 otherwise.
    pub grams: f32,
    pub numbers: Numbers,
    /// For a product looked up online: what it is ("Open Food Facts: Hormel Chili with
    /// Beans"); the numbers are then per 100 g. Empty for the person's own numbers.
    pub label: String,
    /// What one serving of that product weighs; 0 when not known.
    pub serving_g: f32,
}

impl OwnFood {
    /// Put the correction on a new entry. `found` is what the table made of the food and amount.
    fn apply(&self, e: &mut Entry, found: Option<&Found>) {
        if !self.label.is_empty() && self.grams > 0.0 {
            let g = crate::diet_online::grams_of_product(self.serving_g, "", &e.food, &e.amount);
            e.grams = g; e.numbers = self.numbers.times(g / self.grams); e.fdc_id = None; e.matched = self.label.clone(); e.source = "online".into();
            return;
        }
        if let Some(fdc) = self.fdc_id {
            if let Some(f) = numbers_for(fdc, &e.food, &e.amount) { e.fdc_id = Some(fdc); e.matched = f.matched; e.grams = f.grams; e.numbers = f.numbers; e.source = "table".into(); }
            return;
        }
        let (was, now) = (parse_amount(&self.amount), parse_amount(&e.amount));
        // By weight when both weights are known; else by count when the unit is the same
        // ("1 cup" kept, "2 cups" now); else the numbers as kept, marked for a look.
        let (k, sure) = match found {
            Some(f) if self.grams > 0.0 && f.grams > 0.0 => (f.grams / self.grams, true),
            _ if was.unit == now.unit && was.qty > 0.0 => (now.qty / was.qty, true),
            _ => (1.0, false),
        };
        e.numbers = self.numbers.times(k);
        e.fdc_id = None;
        e.matched = if sure { "your numbers".into() } else { format!("your numbers for {}", if self.amount.is_empty() { "one serving" } else { &self.amount }) };
        e.source = if sure { "stated".into() } else { "guess".into() };
    }
}

pub async fn own_foods(pool: &SqlitePool, user_id: &str) -> Vec<OwnFood> {
    let rows: Vec<(i32, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, title, tags FROM memories WHERE user_id = ? AND namespace = ? AND tags LIKE ? ORDER BY id")
        .bind(user_id).bind(NAMESPACE).bind(format!("%\"{}\"%", OWN_TAG)).fetch_all(pool).await.unwrap_or_default();
    rows.into_iter().map(|(id, title, tags)| {
        let tags = crate::kits::parse_tags(tags.as_deref().unwrap_or("[]"));
        let v = |p: &str| crate::kits::tag_value(&tags, p).unwrap_or("");
        let n = |p: &str| v(p).parse::<f32>().unwrap_or(0.0);
        let food = title.unwrap_or_default();
        OwnFood { id, key: food_key(&food), food, fdc_id: v("fdc:").parse().ok(), amount: v("amt:").to_string(), grams: n("g:"),
            numbers: Numbers { kcal: n("kcal:"), protein: n("p:"), fat: n("f:"), carbs: n("c:"), fiber: n("fb:") },
            label: v("as:").to_string(), serving_g: n("srv:") }
    }).collect()
}

/// Keep a product looked up online as this food, in place of anything kept for it before:
/// the next time the food is logged nobody is asked.
pub async fn remember_product(pool: &SqlitePool, user_id: &str, food: &str, p: &crate::diet_online::Product) -> Result<(), String> {
    if food_key(food).is_empty() { return Ok(()); }
    forget_own(pool, user_id, food).await?;
    let n = &p.per100;
    let mut tags = vec![TAG.to_string(), OWN_TAG.to_string(), format!("as:{}", p.label()), "g:100".to_string(), format!("srv:{}", round1(p.serving_g)),
        format!("kcal:{}", round1(n.kcal)), format!("p:{}", round1(n.protein)), format!("f:{}", round1(n.fat)), format!("c:{}", round1(n.carbs)), format!("fb:{}", round1(n.fiber))];
    if !p.code.is_empty() { tags.push(format!("off:{}", p.code)); }
    let text = format!("Food log: \"{}\" is counted as {}{}.", food.trim(), p.label(), if p.serving.is_empty() { String::new() } else { format!(", serving {}", p.serving) });
    let id = crate::memory::insert_memory(pool, Some(food.trim()), &text, Some("kit"), None, None, None, None,
        Some(user_id), NAMESPACE, true, false, Some(serde_json::json!([])), None, None, None).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, id, &tags).await
}

/// Log a product found by its barcode: the entry is named as the package is, counted for
/// the amount in servings (or a weight), and the product is kept for that name.
pub async fn log_product(pool: &SqlitePool, user_id: &str, p: &crate::diet_online::Product, amount: &str, meal: &str, day: &str) -> Result<Entry, String> {
    let label = p.label();
    let name = label.trim_start_matches(crate::diet_online::SOURCE).trim_start_matches(':').trim().to_string();
    if toks(&name).is_empty() { return Err("the product has no name".into()); }
    use chrono::Timelike;
    let now = chrono::Local::now().naive_local();
    let mut e = Entry { id: 0, food: name.clone(), amount: amount.trim().to_string(), meal: resolve_meal(meal, now.hour()).to_string(),
        day: resolve_day(day, now.date()).format("%Y-%m-%d").to_string(), grams: 0.0, numbers: Numbers::zero(), matched: String::new(), fdc_id: None, source: "none".into(), choices: 0 };
    crate::diet_online::put_on(&mut e, p);
    let id = crate::memory::insert_memory(pool, Some(&e.food), &entry_text(&e), Some("kit"), None, None, None, None,
        Some(user_id), NAMESPACE, true, false, Some(serde_json::json!([])), None, None, None).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, id, &entry_tags(&e)).await?;
    e.id = id;
    remember_product(pool, user_id, &name, p).await?;
    Ok(e)
}

/// Whether the person ticked "Look up packaged foods online" in the snap-in.
pub fn online_allowed(answers: &serde_json::Map<String, serde_json::Value>) -> bool {
    matches!(answers.get("online").and_then(|v| v.as_str()).map(|s| s.trim().to_lowercase()).as_deref(), Some("yes" | "on" | "true" | "1"))
}

/// Give an entry in the log the numbers of a product picked by hand, and keep the product for the food.
pub async fn apply_product(pool: &SqlitePool, id: i32, p: &crate::diet_online::Product) -> Result<Entry, String> {
    let mut e = entry(pool, id).await?;
    crate::diet_online::put_on(&mut e, p);
    save(pool, &e).await?;
    let user: Option<String> = sqlx::query_scalar("SELECT user_id FROM memories WHERE id = ?").bind(id).fetch_optional(pool).await.ok().flatten();
    if let Some(u) = user { remember_product(pool, &u, &e.food, p).await?; }
    Ok(e)
}

/// Keep a correction, in place of any kept before for the same food.
async fn remember_own(pool: &SqlitePool, user_id: &str, e: &Entry, picked: bool) -> Result<(), String> {
    let key = food_key(&e.food);
    if key.is_empty() { return Ok(()); }
    forget_own(pool, user_id, &e.food).await?;
    let mut tags = vec![TAG.to_string(), OWN_TAG.to_string()];
    let text = if picked {
        if let Some(id) = e.fdc_id { tags.push(format!("fdc:{}", id)); }
        format!("Food log: \"{}\" is counted as {}.", e.food, e.matched)
    } else {
        if !e.amount.trim().is_empty() { tags.push(format!("amt:{}", e.amount.trim())); }
        if e.grams > 0.0 { tags.push(format!("g:{}", round1(e.grams))); }
        tags.extend([format!("kcal:{}", round1(e.numbers.kcal)), format!("p:{}", round1(e.numbers.protein)), format!("f:{}", round1(e.numbers.fat)), format!("c:{}", round1(e.numbers.carbs)), format!("fb:{}", round1(e.numbers.fiber))]);
        format!("Food log: your numbers for {} {}: {} kcal, {} g carbs, {} g fiber, {} g protein, {} g fat.", if e.amount.trim().is_empty() { "one serving of" } else { e.amount.trim() }, e.food,
            round1(e.numbers.kcal), round1(e.numbers.carbs), round1(e.numbers.fiber), round1(e.numbers.protein), round1(e.numbers.fat))
    };
    let id = crate::memory::insert_memory(pool, Some(&e.food), &text, Some("kit"), None, None, None, None,
        Some(user_id), NAMESPACE, true, false, Some(serde_json::json!([])), None, None, None).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, id, &tags).await
}

/// Go back to the food table for a food. Returns whether a correction was kept for it.
pub async fn forget_own(pool: &SqlitePool, user_id: &str, food: &str) -> Result<bool, String> {
    let key = food_key(food);
    let ids: Vec<i32> = own_foods(pool, user_id).await.into_iter().filter(|o| o.key == key).map(|o| o.id).collect();
    if ids.is_empty() { return Ok(false); }
    crate::kits::delete_rows(pool, &ids).await.map(|_| true)
}

/// "Forget my numbers for this food" pressed on an entry: the correction goes, and that
/// entry is worked out from the food table again (Matt, 2026-12-06: "Forget my numbers did
/// not undo it"; until then only the next log of the food went back to the table).
pub async fn forget_own_on_entry(pool: &SqlitePool, user_id: &str, id: i32) -> Result<Entry, String> {
    let e = entry(pool, id).await?;
    forget_own(pool, user_id, &e.food).await?;
    let mut n = build_entry_with(&e.food, &e.amount, &e.meal, &e.day, None, chrono::Local::now().naive_local(), &[]);
    n.id = e.id; n.meal = e.meal.clone(); n.day = e.day.clone();
    save(pool, &n).await?;
    Ok(n)
}

async fn save(pool: &SqlitePool, e: &Entry) -> Result<(), String> {
    sqlx::query("UPDATE memories SET content = ? WHERE id = ?").bind(entry_text(e)).bind(e.id).execute(pool).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, e.id, &entry_tags(e)).await
}

/// What an entry with a cloud model's estimate is counted as: "estimate by Claude: battered
/// cod and fries, a restaurant portion".
pub const ESTIMATE_LABEL: &str = "estimate by ";
pub fn is_estimate(e: &Entry) -> bool { e.source == "stated" && e.matched.starts_with(ESTIMATE_LABEL) }
/// "Claude", from an estimated entry.
pub fn estimate_by(e: &Entry) -> &str { e.matched.trim_start_matches(ESTIMATE_LABEL).split(':').next().unwrap_or("").trim() }

/// True for an entry a model is asked about: the table found nothing for it, or only guessed.
/// Products online that share its name do not take it out of the asking (KI-162): until one
/// is picked the number that stood was the table's guess, a salmon rice bowl counted as plain
/// salmon with no carbs.
pub fn wants_estimate(e: &Entry) -> bool { matches!(e.source.as_str(), "none" | "guess") && !own_numbers(e) }

/// True for an entry counted by numbers the person gave for that food before, sure of the
/// amount or not ("your numbers", "your numbers for 1 cup"). Those are theirs: no estimate
/// replaces them and nothing takes them off.
pub fn own_numbers(e: &Entry) -> bool { e.matched.starts_with("your numbers") }

/// Whether a guess stays on an entry when nobody can be asked for an estimate: the person's
/// own numbers, or a row that stands for the whole of what was said (`How::whole`: a made
/// dish by its name, such as a bowl of chili, counted as a typical recipe). A row that
/// answers for a part only does not: "fish and chips" as potato chips.
pub fn guess_stands(e: &Entry) -> bool { own_numbers(e) || lookup(&e.food, &e.amount).map_or(false, |f| f.how.whole()) }

/// A cloud model's estimate becomes the entry's numbers (KI-156, Matt, 2026-12-09: "First the
/// table and then a call for anything that it doesn't immediately have information for").
/// Kept the way numbers of the person's own are, so they follow a new amount and no table row
/// stands behind them, but named for what they are, and not kept for the next time the food
/// is logged: nobody has looked at them yet.
pub async fn apply_estimate(pool: &SqlitePool, id: i32, numbers: &Numbers, basis: &str, model: &str) -> Result<Entry, String> {
    let mut e = entry(pool, id).await?;
    e.numbers = numbers.rounded();
    e.source = "stated".into();
    e.matched = if basis.trim().is_empty() { format!("{}{}", ESTIMATE_LABEL, model) } else { format!("{}{}: {}", ESTIMATE_LABEL, model, basis.trim()) };
    e.fdc_id = None;
    // Products online that share the food's name stay on offer (`choices`): a label picked in
    // the food log replaces the estimate (KI-162, Matt, 2026-12-09: "get the cloud estimate
    // even when a packaged product shares its name").
    save(pool, &e).await?;
    Ok(e)
}

/// The table's guess is taken off an entry that nobody can be asked about, when the row it
/// took answers for only part of what was said (`guess_stands`): the phone's own model is
/// chosen, so nothing is sent anywhere, and such a row is another food more often than not.
/// Measured 2026-12-09 on 55 restaurant dishes with published numbers: the table was sure of
/// none and guessed at 48; 40 of the guesses were such rows, 3 of them within 20% of the
/// published calories and 36 too low. Of 20 plain foods it was sure of all 20, so those keep
/// their numbers, and so does a made dish the table has by its name. An empty box gets
/// filled in; a number that looks exact is believed (Matt, 2026-12-09: "go ahead and build
/// the fix so the phone's own model logs empty numbers"). Products to pick from, when there
/// are any, stay on offer.
pub async fn clear_guess(pool: &SqlitePool, id: i32) -> Result<Entry, String> {
    let mut e = entry(pool, id).await?;
    if e.source != "guess" || guess_stands(&e) { return Ok(e); }
    e.numbers = Numbers::zero();
    e.grams = 0.0;
    e.source = "none".into();
    e.matched = String::new();
    e.fdc_id = None;
    save(pool, &e).await?;
    Ok(e)
}

/// A change made in the log window: the amount (the numbers follow from the table), the
/// meal, the day, the row the food is, or the numbers themselves (then they are "your numbers").
#[derive(Debug, Default, serde::Deserialize)]
pub struct Change { pub amount: Option<String>, pub meal: Option<String>, pub day: Option<String>, pub fdc_id: Option<u32>,
    pub kcal: Option<f32>, pub protein: Option<f32>, pub fat: Option<f32>, pub carbs: Option<f32>, pub fiber: Option<f32> }

pub async fn update(pool: &SqlitePool, id: i32, ch: Change) -> Result<Entry, String> {
    let mut e = entry(pool, id).await?;
    if let Some(m) = ch.meal { e.meal = resolve_meal(&m, 12).to_string(); }
    if let Some(d) = ch.day { e.day = resolve_day(&d, today()).format("%Y-%m-%d").to_string(); }
    let amount_changed = ch.amount.is_some();
    let amount_was = e.amount.clone();
    if let Some(a) = ch.amount { e.amount = a.trim().to_string(); }
    // A food picked by hand is settled; a new amount on an unsure entry leaves it unsure.
    let picked = ch.fdc_id.is_some();
    if let Some(fdc) = ch.fdc_id.or(if amount_changed && e.source != "stated" { e.fdc_id } else { None }) {
        if let Some(f) = numbers_for(fdc, &e.food, &e.amount) {
            e.fdc_id = Some(fdc); e.matched = f.matched; e.grams = f.grams; e.numbers = f.numbers;
            if picked || e.source != "guess" { e.source = "table".into(); }
        }
    } else if amount_changed && e.source == "online" {
        // A product looked up online: the new amount in servings or by weight, from what was kept of it.
        let user: Option<String> = sqlx::query_scalar("SELECT user_id FROM memories WHERE id = ?").bind(id).fetch_optional(pool).await.ok().flatten();
        let own = match &user { Some(u) => own_foods(pool, u).await, None => vec![] };
        if let Some(o) = own.iter().find(|o| o.key == food_key(&e.food) && !o.label.is_empty()) { o.apply(&mut e, None); }
    } else if amount_changed {
        // Numbers of the person's own have no table row to work a new amount out from. They
        // follow the count when the unit is the same ("2 slices" made "1 slice" is half: Matt,
        // 2026-12-08, "it didn't divide it in half"), else the weight when the table knows
        // both, and are left alone otherwise. Numbers typed in the same change win, below.
        let grams_now = lookup(&e.food, &e.amount).map_or(0.0, |f| f.grams);
        let (was, now) = (parse_amount(&amount_was), parse_amount(&e.amount));
        let k = if was.unit == now.unit && was.qty > 0.0 && now.qty > 0.0 { now.qty * now.size / (was.qty * was.size) }
            else if e.grams > 0.0 && grams_now > 0.0 { grams_now / e.grams } else { 1.0 };
        e.numbers = e.numbers.times(k);
        e.grams = if grams_now > 0.0 { grams_now } else { e.grams * k };
    }
    let typed = ch.kcal.is_some() || ch.protein.is_some() || ch.fat.is_some() || ch.carbs.is_some() || ch.fiber.is_some();
    if typed {
        if let Some(v) = ch.kcal { e.numbers.kcal = v.max(0.0); }
        if let Some(v) = ch.protein { e.numbers.protein = v.max(0.0); }
        if let Some(v) = ch.fat { e.numbers.fat = v.max(0.0); }
        if let Some(v) = ch.carbs { e.numbers.carbs = v.max(0.0); }
        if let Some(v) = ch.fiber { e.numbers.fiber = v.max(0.0); }
        e.source = "stated".into(); e.matched = "your numbers".into(); e.fdc_id = None;
    }
    e.numbers = e.numbers.rounded();
    save(pool, &e).await?;
    // A food picked by hand or numbers typed by hand are kept for the next time this food is logged.
    if picked || typed {
        let user: Option<String> = sqlx::query_scalar("SELECT user_id FROM memories WHERE id = ?").bind(id).fetch_optional(pool).await.ok().flatten();
        if let Some(u) = user { remember_own(pool, &u, &e, picked && !typed).await?; }
    }
    Ok(e)
}

/// "Actually it was half a cup of hash browns": the newest entry of that food on that day
/// gets the new amount. None when no such entry is in the log.
pub async fn change_by_name(pool: &SqlitePool, user_id: &str, food: &str, amount: &str, day: &str) -> Result<Option<Entry>, String> {
    let d = resolve_day(day, today()).format("%Y-%m-%d").to_string();
    let q = toks(food);
    let hit = entries(pool, user_id, &d, &d).await.into_iter().rev().find(|e| { let t = toks(&e.food); !q.is_empty() && q.iter().all(|w| t.contains(w)) });
    let Some(e) = hit else { return Ok(None) };
    let own = own_foods(pool, user_id).await;
    let mut n = build_entry_with(&e.food, amount, &e.meal, &e.day, None, chrono::Local::now().naive_local(), &own);
    // Numbers the person typed for this entry have no table row to work a new amount out
    // from: they follow the count when the unit is the same, and are left alone otherwise.
    if e.source == "stated" && n.source != "stated" {
        let (was, now) = (parse_amount(&e.amount), parse_amount(amount));
        n.numbers = if was.unit == now.unit && was.qty > 0.0 { e.numbers.times(now.qty / was.qty).rounded() } else { e.numbers.clone() };
        n.source = "stated".into(); n.matched = e.matched.clone(); n.fdc_id = None;
    }
    n.id = e.id; n.meal = e.meal.clone(); n.day = e.day.clone();
    save(pool, &n).await?;
    Ok(Some(n))
}

/// A calorie count put right in words (KI-143, Matt, 2026-12-08: "I said it was 600, not 1200,
/// and instead it added another 600"; the model wrote a second `log` line, and `change` only
/// knew amounts). Read by the app before the model sees the message.
#[derive(Debug, PartialEq, Clone)]
pub struct KcalFix {
    /// What it should be.
    pub kcal: f32,
    /// What it wrongly says, when that was said ("not 1200").
    pub not: Option<f32>,
    /// The food named, or "" for "it".
    pub food: String,
    /// "yesterday" or "last night" was said.
    pub yesterday: bool,
    /// Said as a correction outright ("N, not M", "change X to N calories"), so a food that is
    /// not in the log is answered by the app; false for "the chili was 600 calories", which is
    /// a correction only if chili is in the log, and is the model's to log otherwise.
    pub outright: bool,
}

pub fn kcal_fix(message: &str) -> Option<KcalFix> {
    use once_cell::sync::Lazy; use regex::Regex;
    const CAL: &str = r"(?:calories|calorie|kcals|kcal|cals|cal)";
    const BE: &str = r"(?:was|is|were|are|has|had|should be|should have been|should only be|comes to|came to)";
    const SOFT: &str = r"(?:(?:only|just|about|actually|really|more like|around)\s+)*";
    // "It was 600, not 1200"; with a food named, a verb is needed ("the chili was 600, not 1200"),
    // so that "remind me at 600, not 1200" is not read as a food.
    static IT_NOT: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"^(?:it|that|this|it's|that's)\s*(?:{BE}\s+)?{SOFT}(?P<n>\d+)\s*{CAL}?\s*,?\s*(?:and |but )?not\s+(?P<m>\d+)\s*{CAL}?$")).unwrap());
    static FOOD_NOT: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"^(?:the |my )?(?P<food>.+?)\s+{BE}\s+{SOFT}(?P<n>\d+)\s*{CAL}?\s*,?\s*(?:and |but )?not\s+(?P<m>\d+)\s*{CAL}?$")).unwrap());
    static NOT_FIRST: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"^(?:(?:it|that|this)\s+{BE}\s+|(?:the |my )?(?P<food>.+?)\s+{BE}\s+)?not\s+(?P<m>\d+)\s*{CAL}?\s*[,;.]?\s*(?:it was|it's|it is|but|it should be)?\s*{SOFT}(?P<n>\d+)\s*{CAL}?$")).unwrap());
    static CHANGE: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"^(?:please\s+)?(?:can you\s+|could you\s+)?(?:change|correct|fix|make|set|update)\s+(?:the |my )?(?:{CAL}\s+(?:for|of|on|in)\s+)?(?:the |my )?(?P<food>.+?)\s+(?:to\s+|at\s+|to be\s+)?{SOFT}(?P<n>\d+)\s*{CAL}?$")).unwrap());
    static STATED: Lazy<Regex> = Lazy::new(|| Regex::new(&format!(
        r"^(?:the |my )?(?P<food>.+?)\s+{BE}\s+{SOFT}(?P<n>\d+)\s*{CAL}$")).unwrap());
    let raw = message.trim();
    if raw.contains('?') || raw.split_whitespace().count() > 24 { return None; }
    // "1,200" is one number; a lead-in and the closing full stop say nothing.
    static THOUSANDS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(\d),(\d{3})").unwrap());
    let mut m = THOUSANDS.replace_all(&raw.to_lowercase().replace('’', "'"), "$1$2").to_string();
    m = m.trim_end_matches(|c: char| c == '.' || c == '!').trim().to_string();
    for lead in ["hey zynk, ", "hey zynk ", "zynk, ", "no, ", "no ", "sorry, ", "actually, ", "actually ", "correction: ", "correction, ", "i said ", "i meant "] {
        if let Some(rest) = m.strip_prefix(lead) { m = rest.trim().to_string(); }
    }
    let yesterday = m.contains("yesterday") || m.contains("last night");
    // A change without the word calories is about an amount ("change the eggs to 3"): not this.
    let names_calories = Regex::new(&format!(r"\b{CAL}\b")).map_or(false, |r| r.is_match(&m));
    let (c, outright) = if let Some(c) = IT_NOT.captures(&m) { (c, true) }
        else if let Some(c) = FOOD_NOT.captures(&m) { (c, true) }
        else if let Some(c) = NOT_FIRST.captures(&m) { (c, true) }
        else if let Some(c) = CHANGE.captures(&m).filter(|_| names_calories) { (c, true) }
        else if let Some(c) = STATED.captures(&m) { (c, false) }
        else { return None };
    let kcal: f32 = c.name("n")?.as_str().parse().ok()?;
    let not: Option<f32> = c.name("m").and_then(|v| v.as_str().parse().ok());
    if kcal <= 0.0 || kcal > 20000.0 || not == Some(kcal) { return None; }
    // The food, without the words that say when it was eaten.
    static WHEN: Lazy<Regex> = Lazy::new(|| Regex::new(
        r"\b(?:(?:that |which )?i (?:had|ate|logged|entered)|we had|from|for|at|yesterday|today|tonight|last night|this morning|breakfast|lunch|dinner|supper|snack|entry|in the food log|in my food log|in the log)\b").unwrap());
    let said = c.name("food").map_or("", |f| f.as_str()).trim();
    let food = WHEN.replace_all(said, " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let food = food.trim_matches(|ch: char| !ch.is_alphanumeric()).to_string();
    // "The bowl of chili is about 600 calories": the food is the chili.
    let food = { let (a, name) = split_amount(&food); if !a.is_empty() && !toks(&name).is_empty() { name } else { food } };
    // "Today was 1800 calories, not 2000" is about a day, not an entry: the model's.
    if !said.is_empty() && food.is_empty() { return None; }
    if matches!(food.as_str(), "it" | "that" | "this" | "one" | "calories" | "total" | "count") { return if not.is_some() { Some(KcalFix { kcal, not, food: String::new(), yesterday, outright }) } else { None }; }
    if food.is_empty() && not.is_none() { return None; }
    // A day's count is not an entry: "today was 1800 calories, not 2000" is the model's.
    if ["day", "goal", "limit", "target", "budget"].iter().any(|w| toks(&food).iter().any(|t| t == w)) { return None; }
    Some(KcalFix { kcal, not, food, yesterday, outright })
}

/// Put the correction on the entry it is about: the newest entry of the named food, or, for
/// "it was 600, not 1200", the newest entry that says 1,200. Today is looked at first, then
/// yesterday (a dinner is often put right the next morning). The other numbers follow the
/// calories in proportion, and the numbers are kept as the person's own for the next time
/// that food is logged, as numbers typed in the window are. Returns the entry as it is now
/// and the calories it had, or None when no entry fits.
pub async fn apply_kcal_fix(pool: &SqlitePool, user_id: &str, fix: &KcalFix) -> Result<Option<(Entry, f32)>, String> {
    let t = today();
    let fmt = |d: chrono::NaiveDate| d.format("%Y-%m-%d").to_string();
    let days = if fix.yesterday { vec![fmt(t - chrono::Duration::days(1))] } else { vec![fmt(t), fmt(t - chrono::Duration::days(1))] };
    let q = toks(&fix.food);
    for d in days {
        let es = entries(pool, user_id, &d, &d).await;
        let hit = if !q.is_empty() {
            es.iter().rev().find(|e| { let have = toks(&e.food); q.iter().all(|w| have.contains(w)) })
        } else if let Some(m) = fix.not {
            es.iter().rev().find(|e| (e.numbers.kcal - m).abs() < 0.5)
        } else { None };
        let Some(e) = hit else { continue };
        let was = e.numbers.kcal;
        if (was - fix.kcal).abs() < 0.5 { return Ok(Some((e.clone(), was))); }
        let k = if was > 0.0 { fix.kcal / was } else { 0.0 };
        let ch = if was > 0.0 {
            Change { kcal: Some(fix.kcal), protein: Some(e.numbers.protein * k), fat: Some(e.numbers.fat * k), carbs: Some(e.numbers.carbs * k), fiber: Some(e.numbers.fiber * k), ..Default::default() }
        } else { Change { kcal: Some(fix.kcal), ..Default::default() } };
        return Ok(Some((update(pool, e.id, ch).await?, was)));
    }
    Ok(None)
}

/// What is said after the correction, for the page or for the ear.
pub fn kcal_fix_text(e: &Entry, was: f32, day_total: &Numbers, goals: &Goals, today: &str, spoken: bool) -> String {
    let unit = if spoken { "calories" } else { "kcal" };
    let head = if (was - e.numbers.kcal).abs() < 0.5 { format!("{} already says {} {}.", cap(&e.food), whole(e.numbers.kcal), unit) }
        else if was > 0.0 { format!("Changed in the food log: {} is {} {}, not {}. Nothing was added.", e.food, whole(e.numbers.kcal), unit, whole(was)) }
        else { format!("Changed in the food log: {} is {} {}.", e.food, whole(e.numbers.kcal), unit) };
    let day = if e.day == today { "Today so far" } else { "That day now" };
    format!("{} {}: {}. Your number is kept for the next time you log {}.", head, day, if spoken { spoken_day(day_total, goals) } else { against_goals(day_total, goals) }, e.food)
}

fn cap(s: &str) -> String { let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }

/// Whether a message says more was eaten: a verb of eating, or "another", "again", "also".
/// Without one, calories stated for a food already in the log are a correction (kits.rs).
pub fn says_more_eaten(message: &str) -> bool {
    let m = message.to_lowercase();
    m.split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "had" | "ate" | "eaten" | "eat" | "eating" | "having" | "have" | "drank" | "drink" | "drinking" | "snacked" | "another" | "again" | "more" | "second" | "seconds" | "also" | "plus"))
}

/// The parts of a message that each say one thing: sentences, and the halves of "the chili
/// is about 600 calories and I'm also having a cup of yogurt". "Mac and cheese" stays whole:
/// an "and" divides only before a word that starts a new statement.
pub fn clauses(message: &str) -> Vec<String> {
    use once_cell::sync::Lazy; use regex::Regex;
    static THOUSANDS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(\d),(\d{3})").unwrap());
    static AND: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\s+(?:and|but|plus)\s+(i|i'm|i’m|i've|i’ve|im|we|we're|also|then|the|my|a|an|it|that|this|for|today|yesterday|\d)").unwrap());
    static END: Lazy<Regex> = Lazy::new(|| Regex::new(r"[.;!?]+(?:\s+|$)|,\s+|\x01").unwrap());
    let m = THOUSANDS.replace_all(message.trim(), "$1$2").to_string();
    let m = AND.replace_all(&m, "\x01$1").to_string();
    END.split(&m).map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect()
}

/// Whether the message says more of this food was eaten: looked for in the part of the
/// message that names the food ("the chili is about 600 calories and I'm also having a cup of
/// yogurt" says more yogurt, not more chili: Matt's dinner of 2026-12-07). When no part names
/// it, the whole message is read.
pub fn says_more_eaten_of(message: &str, food: &str) -> bool {
    let q = toks(&split_amount(food).1);
    let parts: Vec<String> = clauses(message).into_iter().filter(|c| { let t = toks(c); q.iter().any(|w| !NEUTRAL.contains(&w.as_str()) && t.contains(w)) }).collect();
    if parts.is_empty() { says_more_eaten(message) } else { parts.iter().any(|c| says_more_eaten(c)) }
}

/// The calories a message states for a food already in the log, in a part of the message
/// that does not say more of it was eaten: "The bowl of chili is about 600 calories and I'm
/// also having a cup of yogurt" is a correction of the chili and a cup of yogurt. `food` is
/// the food of a line the model wrote or of a log entry.
pub fn clause_fix(message: &str, food: &str) -> Option<KcalFix> {
    let q = toks(&split_amount(food).1);
    if q.is_empty() { return None; }
    let yesterday = { let m = message.to_lowercase(); m.contains("yesterday") || m.contains("last night") };
    for c in clauses(message) {
        if says_more_eaten(&c) { continue; }
        let Some(mut fix) = kcal_fix(&c) else { continue };
        let said = toks(&fix.food);
        // The same food: every word said of it is in the name ("chili" for "chili, no beans"; "mac and
        // cheese" is not the cheese).
        if said.is_empty() || !said.iter().all(|w| q.contains(w)) { continue; }
        fix.yesterday = fix.yesterday || yesterday;
        return Some(fix);
    }
    None
}

/// Foods in the log whose calories the message puts right in one of its parts, when the
/// reply has no line about them: the app writes the change itself (as `missed_removals` does
/// for a food taken back). Each is the food as the log has it and the calories said.
pub fn missed_kcal_fixes(message: &str, logged_foods: &[String], actions: &[crate::kits::KitAction]) -> Vec<(String, f32)> {
    if clauses(message).len() < 2 { return vec![]; }      // a correction alone is read before the model (kcal_fix in chat.rs)
    let about: Vec<Vec<String>> = actions.iter().filter(|a| a.kit == "diet").filter_map(|a| a.fields.first()).map(|f| toks(&split_amount(f).1)).collect();
    let mut out: Vec<(String, f32)> = Vec::new();
    for food in logged_foods {
        let t = toks(food);
        if t.is_empty() || out.iter().any(|(o, _)| food_key(o) == food_key(food)) { continue; }
        if about.iter().any(|a| !a.is_empty() && (a.iter().all(|w| t.contains(w)) || t.iter().all(|w| a.contains(w)))) { continue; }
        if let Some(fix) = clause_fix(message, food) { out.push((food.clone(), fix.kcal)); }
    }
    out
}

/// Numbers the person stated for a food already in the log, put on its entry: the calories
/// as `apply_kcal_fix` does, then any other number they gave as they gave it.
pub async fn apply_stated_fix(pool: &SqlitePool, user_id: &str, fix: &KcalFix, stated: Option<&Numbers>) -> Result<Option<(Entry, f32)>, String> {
    let Some((e, was)) = apply_kcal_fix(pool, user_id, fix).await? else { return Ok(None) };
    let Some(n) = stated else { return Ok(Some((e, was))) };
    let given = |v: f32| if v > 0.0 { Some(v) } else { None };
    if n.protein <= 0.0 && n.fat <= 0.0 && n.carbs <= 0.0 && n.fiber <= 0.0 { return Ok(Some((e, was))); }
    let ch = Change { kcal: Some(fix.kcal), protein: given(n.protein), fat: given(n.fat), carbs: given(n.carbs), fiber: given(n.fiber), ..Default::default() };
    Ok(Some((update(pool, e.id, ch).await?, was)))
}

/// When a correction said outright names nothing that is in the log.
pub fn kcal_fix_missed(fix: &KcalFix) -> String {
    if fix.food.is_empty() {
        match fix.not { Some(m) => format!("Nothing in your food log for today or yesterday says {} calories, so nothing was changed. Say the food, for example: the chili was {} calories, not {}.", whole(m), whole(fix.kcal), whole(m)),
            None => "I could not tell which entry you mean. Say the food and its calories.".to_string() }
    } else { format!("There is no {} in your food log for {}, so nothing was changed.", fix.food, if fix.yesterday { "yesterday" } else { "today or yesterday" }) }
}

/// The app's own check on a line that changes or removes a food log entry (2026-12-06): the
/// message must name the food and must not be about a list. With Grocery and Kitchen on, a 4B
/// model wrote `[kit:diet remove | eggs]` for "we're out of eggs", and "take bread off the
/// list" belongs to the Grocery kit.
pub fn said_to_change(message: &str, food: &str) -> bool {
    let m = message.trim().to_lowercase();
    let words: Vec<&str> = m.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if ["list", "grocery", "groceries", "shopping", "cart", "buy", "bought", "need", "store"].iter().any(|w| words.contains(w)) { return false; }
    // "we're out of eggs", "I ran out of milk"; not "take the toast out of my food log".
    if ["re out of ", "are out of ", "am out of ", "m out of ", "all out of ", "is out of ", "ran out", "run out", "running out"].iter().any(|p| m.contains(p)) { return false; }
    let said = toks(&m);
    let (_, name) = split_amount(food);
    toks(&name).iter().any(|t| !NEUTRAL.contains(&t.as_str()) && said.contains(t))
}

/// What a message means for a food already in the log, whatever verb the model put on its
/// line (bench, 2026-12-06: for "I didn't actually have the hash browns" and "actually it
/// was only half a cup of hash browns" the 4B model wrote a second `log` line, which would
/// have put the food in the day twice).
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Intent { Log, Remove, Change }

pub fn intent_of(message: &str) -> Intent {
    let m = format!(" {} ", message.trim().to_lowercase().replace('’', "'"));
    let has = |ps: &[&str]| ps.iter().any(|p| m.contains(p));
    if has(&[" didn't ", " didnt ", " did not ", " never ", " wasn't ", " haven't ", " not have ", " not eat ", " take ", " remove ", " delete ", " scratch ", " undo "])
        && !has(&[" didn't finish ", " did not finish "]) {
        // "I didn't have lunch but I had a protein bar" also says what was eaten: a verb of
        // eating with no "didn't" or "never" just before it leaves the message a log.
        let w: Vec<&str> = m.split(|c: char| !(c.is_alphanumeric() || c == '\'')).filter(|x| !x.is_empty()).collect();
        let no = |x: &str| matches!(x, "didn't" | "didnt" | "not" | "never" | "wasn't" | "haven't" | "hadn't");
        let also_ate = w.iter().enumerate().any(|(i, x)| matches!(*x, "had" | "ate" | "drank" | "eaten") && !w[i.saturating_sub(3)..i].iter().any(|y| no(y)));
        return if also_ate { Intent::Log } else { Intent::Remove };
    }
    if has(&[" actually ", " make that ", " make it ", " i meant ", " correction", " it was only ", " it was just ", " that was only ", " not two", " not three", " not one"]) { return Intent::Change; }
    Intent::Log
}

/// The app's own catch for "I didn't actually have the hash browns" (2026-12-06): the 4B
/// model sometimes answers it with its example's lines and no removal. Of the foods in
/// today's log, the ones the message takes back by name and no line of the reply is about.
pub fn missed_removals(message: &str, logged_foods: &[String], actions: &[crate::kits::KitAction]) -> Vec<String> {
    if intent_of(message) != Intent::Remove { return vec![]; }
    let said = toks(message);
    let about: Vec<String> = actions.iter().filter(|a| a.kit == "diet").filter_map(|a| a.fields.first()).map(|f| food_key(&split_amount(f).1)).collect();
    let mut out: Vec<String> = Vec::new();
    for food in logged_foods {
        let t = toks(food);
        if t.is_empty() || !t.iter().all(|w| said.contains(w)) || !said_to_change(message, food) { continue; }
        if about.contains(&food_key(food)) || out.iter().any(|o| food_key(o) == food_key(food)) { continue; }
        out.push(food.clone());
    }
    out
}

/// Whether a food of that name is in the log for the day.
pub async fn in_log(pool: &SqlitePool, user_id: &str, food: &str, day: &str) -> bool {
    let d = resolve_day(day, today()).format("%Y-%m-%d").to_string();
    let q = toks(&split_amount(food).1);
    !q.is_empty() && entries(pool, user_id, &d, &d).await.iter().any(|e| { let t = toks(&e.food); q.iter().all(|w| t.contains(w)) })
}

/// What a reply ends with when it changed an entry's amount: the entry's new numbers.
pub fn changed_note(changed: &[Entry], goals: &Goals) -> Option<String> {
    if changed.is_empty() { return None; }
    let one = |e: &Entry| format!("{} is now {} ({} kcal, {})", e.food, if e.amount.is_empty() { "one serving" } else { &e.amount }, whole(e.numbers.kcal), carbs_text(&e.numbers, goals));
    Some(format!("Changed in the food log: {}.", changed.iter().map(one).collect::<Vec<_>>().join("; ")))
}

pub async fn delete(pool: &SqlitePool, id: i32) -> Result<(), String> {
    entry(pool, id).await?;
    crate::kits::delete_rows(pool, &[id]).await.map(|_| ())
}

/// "I did not have the toast": the newest entry of that food on that day goes. Returns whether one did.
pub async fn remove_by_name(pool: &SqlitePool, user_id: &str, food: &str, day: &str) -> Result<bool, String> {
    let d = resolve_day(day, today()).format("%Y-%m-%d").to_string();
    let q = toks(food);
    let hit = entries(pool, user_id, &d, &d).await.into_iter().rev().find(|e| { let t = toks(&e.food); !q.is_empty() && q.iter().all(|w| t.contains(w)) });
    match hit { Some(e) => { delete(pool, e.id).await?; Ok(true) } None => Ok(false) }
}

// ── goals and totals ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct Goals { pub kcal: Option<f32>, pub carbs: Option<f32>, pub protein: Option<f32>, pub fat: Option<f32>, pub way: String,
    /// Carbs are counted net of fiber (Matt, 2026-12-06): on by itself for a keto or low-carb
    /// way of eating, and whatever the person ticked in the goals otherwise.
    pub net: bool,
    /// "Look up packaged foods online" is ticked (diet_online.rs). Off unless the person turned it on.
    pub online: bool }

/// A way of eating that counts net carbs unless the person says otherwise.
fn counts_net(way: &str) -> bool {
    let w = way.to_lowercase().replace('-', " ");
    ["keto", "low carb", "lowcarb", "atkins", "carnivore"].iter().any(|k| w.contains(k))
}

/// "6.1 g net carbs" or "11.2 g carbs", by the person's way of counting.
fn carbs_text(n: &Numbers, g: &Goals) -> String {
    if g.net { format!("{} g net carbs", round1(n.net_carbs())) } else { format!("{} g carbs", round1(n.carbs)) }
}

/// The first number in an answer ("25 g", "about 2,500", "2500 a day").
fn first_number(s: &str) -> Option<f32> {
    let cleaned: String = s.chars().filter(|c| *c != ',').collect();
    cleaned.split(|c: char| !(c.is_ascii_digit() || c == '.')).find(|w| !w.is_empty() && w.chars().any(|c| c.is_ascii_digit()))?.parse().ok().filter(|v: &f32| *v > 0.0)
}

pub fn goals_from(answers: &serde_json::Map<String, serde_json::Value>) -> Goals {
    let n = |k: &str| answers.get(k).and_then(|v| v.as_str()).and_then(first_number);
    let way = answers.get("diet").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let net = match answers.get("net").and_then(|v| v.as_str()).map(|s| s.trim().to_lowercase()).as_deref() {
        Some("yes") | Some("on") | Some("true") | Some("1") => true,
        Some("no") | Some("off") | Some("false") | Some("0") => false,
        _ => counts_net(&way),
    };
    Goals { kcal: n("kcal"), carbs: n("carbs"), protein: n("protein"), fat: n("fat"), way, net, online: online_allowed(answers) }
}

pub fn total(entries: &[Entry]) -> Numbers { let mut t = Numbers::zero(); for e in entries { t.add(&e.numbers); } t }

fn whole(v: f32) -> String {
    let n = v.round() as i64;
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { out.push(','); } out.push(c); }
    if n < 0 { format!("-{}", out) } else { out }
}

/// "342 of 2,500 kcal, 1.3 of 25 g carbs" (goals the person set), or the plain totals without goals.
pub fn against_goals(t: &Numbers, g: &Goals) -> String {
    let mut parts = vec![match g.kcal { Some(k) => format!("{} of {} kcal", whole(t.kcal), whole(k)), None => format!("{} kcal", whole(t.kcal)) }];
    // Net carbs say what they are made of, so the fiber for the day is seen balancing the carbs.
    parts.push(if g.net {
        let of = g.carbs.map(|c| format!(" of {}", round1(c))).unwrap_or_default();
        format!("{}{} g net carbs ({} g carbs less {} g fiber)", round1(t.net_carbs()), of, round1(t.carbs), round1(t.fiber))
    } else { match g.carbs { Some(c) => format!("{} of {} g carbs", round1(t.carbs), round1(c)), None => format!("{} g carbs", round1(t.carbs)) } });
    parts.push(match g.protein { Some(p) => format!("{} of {} g protein", round1(t.protein), round1(p)), None => format!("{} g protein", round1(t.protein)) });
    parts.push(match g.fat { Some(f) => format!("{} of {} g fat", round1(t.fat), round1(f)), None => format!("{} g fat", round1(t.fat)) });
    parts.join(", ")
}

/// "Logged 1 plate chicken alfredo with no numbers. Tap it in the food log to fill them in."
/// Said and written alike when nothing that was logged has numbers.
fn no_numbers_line(logged: &[Entry]) -> String {
    let what: Vec<String> = logged.iter().map(|e| if e.amount.is_empty() { e.food.clone() } else { format!("{} {}", e.amount, e.food) }).collect();
    format!("Logged {} with no numbers. Tap {} in the food log to fill them in.", listed(&what), if logged.len() == 1 { "it" } else { "them" })
}

/// What the app adds after a reply that logged food: each thing with its numbers from the
/// table, what needs a look, and the day so far against the goals. The model is told not to
/// state numbers; these are the only ones the person sees.
pub fn logged_note(logged: &[Entry], day_total: &Numbers, goals: &Goals, today: &str) -> Option<String> {
    if logged.is_empty() { return None; }
    let one = |e: &Entry| -> String {
        let what = if e.amount.is_empty() { e.food.clone() } else { format!("{} {}", e.amount, e.food) };
        match e.source.as_str() {
            "none" => format!("{} (no numbers)", what),
            _ => format!("{} ({} kcal, {})", what, whole(e.numbers.kcal), carbs_text(&e.numbers, goals)),
        }
    };
    let unsure: Vec<&str> = logged.iter().filter(|e| e.source == "guess" && e.choices == 0).map(|e| e.food.as_str()).collect();
    // A made dish is nobody's packaged product: its numbers are "not known", whatever products
    // online share its words (Matt, 2026-12-09, stuffed cabbage rolls).
    let unknown = |e: &Entry| e.source == "none" && (e.choices == 0 || names_dish(&e.food));
    let none: Vec<&str> = logged.iter().filter(|e| unknown(e)).map(|e| e.food.as_str()).collect();
    // Nothing logged has numbers: one plain sentence, the same one the voice says (Matt,
    // 2026-12-09, asked that it be said when a meal is logged with empty numbers).
    let all_empty = none.len() == logged.len();
    let mut s = if all_empty { no_numbers_line(logged) } else { format!("Logged: {}.", logged.iter().map(one).collect::<Vec<_>>().join("; ")) };
    for e in logged.iter().filter(|e| e.choices > 0 && matches!(e.source.as_str(), "none" | "guess") && !unknown(e)) {
        s.push_str(&format!(" {} for \"{}\": tap it in the food log to choose.", if e.choices == 1 { "One product online matches".to_string() } else { "Several products online match".to_string() }, e.food));
    }
    if !unsure.is_empty() { s.push_str(&format!(" I was not sure which food \"{}\" is in the table; check it in the food log.", unsure.join("\", \""))); }
    for e in logged.iter().filter(|e| e.source == "online") {
        s.push_str(&format!(" \"{}\" was looked up online and counted as {}. If that is not what you ate, pick another in the food log.", e.food, e.matched.trim_start_matches(crate::diet_online::SOURCE).trim_start_matches(':').trim()));
    }
    let est: Vec<&Entry> = logged.iter().filter(|e| is_estimate(e)).collect();
    for e in &est { s.push_str(&format!(" \"{}\" is an {}.", e.food, e.matched)); }
    match est.len() { 0 => {}, 1 => s.push_str(" Change it in the food log if it is off."), _ => s.push_str(" Change them in the food log if they are off.") }
    for e in est.iter().filter(|e| e.choices > 0) {
        s.push_str(&format!(" {} \"{}\": tap it in the food log to use a label's numbers instead.", if e.choices == 1 { "One product online also matches" } else { "Several products online also match" }, e.food));
    }
    if !none.is_empty() && !all_empty {
        s.push_str(&format!(" Tap \"{}\" in the food log to fill {} numbers in.", none.join("\", \""), if none.len() == 1 { "its" } else { "their" }));
    }
    let day = &logged[0].day;
    if logged.iter().all(|e| &e.day == day) {
        let label = if day == today { "Today so far".to_string() } else { format!("{} so far", day) };
        s.push_str(&format!(" {}: {}.", label, against_goals(day_total, goals)));
    }
    Some(s)
}

/// Where today stands, in the app's words, for a turn the model answered with nothing usable.
pub fn day_note(todays: &[Entry], goals: &Goals) -> String {
    if todays.is_empty() { return "Nothing is in your food log for today yet. Tell me what you ate, for example \"I had two eggs for breakfast\".".into(); }
    let what: Vec<String> = todays.iter().map(|e| if e.amount.is_empty() { e.food.clone() } else { format!("{} {}", e.amount, e.food) }).collect();
    format!("Today so far: {}. In the log: {}.", against_goals(&total(todays), goals), what.join(", "))
}

/// The lines the Diet block of the prompt carries: goals, today so far with what was eaten,
/// what is left, and the last week by day, so "how am I doing this week" is answered from
/// the log and a dinner suggestion can stay within what is left.
pub fn status_lines(all: &[Entry], goals: &Goals, today: chrono::NaiveDate) -> String {
    let day = today.format("%Y-%m-%d").to_string();
    let todays: Vec<Entry> = all.iter().filter(|e| e.day == day).cloned().collect();
    let t = total(&todays);
    let mut s = String::new();
    if !goals.way.is_empty() { s.push_str(&format!("Way of eating: {}. ", goals.way)); }
    let mut g = Vec::new();
    if let Some(v) = goals.kcal { g.push(format!("{} kcal", whole(v))); }
    if let Some(v) = goals.carbs { g.push(if goals.net { format!("at most {} g net carbs (carbs less fiber)", round1(v)) } else { format!("at most {} g carbs", round1(v)) }); }
    if let Some(v) = goals.protein { g.push(format!("{} g protein", round1(v))); }
    if let Some(v) = goals.fat { g.push(format!("{} g fat", round1(v))); }
    if !g.is_empty() { s.push_str(&format!("Daily goals: {}.", g.join(", "))); }
    if todays.is_empty() { s.push_str(&format!("\nThe user's food log today ({}): nothing logged yet.", day)); }
    else {
        s.push_str(&format!("\nThe user's food log today ({}): {}. Total so far: {}.", day,
            todays.iter().map(|e| if e.amount.is_empty() { e.food.clone() } else { format!("{} {}", e.amount, e.food) }).collect::<Vec<_>>().join(", "), against_goals(&t, goals)));
    }
    if let Some(l) = left_text(&t, goals) { s.push(' '); s.push_str(&l); }
    let mut week = Vec::new();
    for back in (1..7).rev() {
        let d = (today - chrono::Duration::days(back)).format("%Y-%m-%d").to_string();
        let es: Vec<Entry> = all.iter().filter(|e| e.day == d).cloned().collect();
        if es.is_empty() { continue; }
        let n = total(&es);
        week.push(format!("{} {} kcal, {}", (today - chrono::Duration::days(back)).format("%a %d"), whole(n.kcal), carbs_text(&n, goals)));
    }
    if !week.is_empty() { s.push_str(&format!("\nEarlier days: {}.", week.join("; "))); }
    s
}

/// What is left of the day against the goals of calories and carbs: "Left for today: 600
/// kcal, 12 g net carbs." None when neither goal is set. `t`: the day's total so far.
pub fn left_text(t: &Numbers, goals: &Goals) -> Option<String> {
    let mut left = Vec::new();
    if let Some(v) = goals.kcal { left.push(format!("{} kcal", whole(v - t.kcal))); }
    if let Some(v) = goals.carbs { left.push(if goals.net { format!("{} g net carbs", round1(v - t.net_carbs())) } else { format!("{} g carbs", round1(v - t.carbs)) }); }
    if left.is_empty() { None } else { Some(format!("Left for today: {}.", left.join(", "))) }
}

/// The same for today from the database: the one line of the food log that goes with the
/// Kitchen's "What can I make?" request (dinner_ideas.rs, 2026-12-20).
pub async fn left_today(pool: &SqlitePool, user_id: &str) -> Option<String> {
    let day = today().format("%Y-%m-%d").to_string();
    let todays = entries(pool, user_id, &day, &day).await;
    left_text(&total(&todays), &goals_from(&crate::kits::answers(pool, "diet").await))
}

/// The Diet block's status lines from the database.
pub async fn status(pool: &SqlitePool, user_id: &str) -> String {
    let t = today();
    let from = (t - chrono::Duration::days(6)).format("%Y-%m-%d").to_string();
    let all = entries(pool, user_id, &from, &t.format("%Y-%m-%d").to_string()).await;
    status_lines(&all, &goals_from(&crate::kits::answers(pool, "diet").await), t)
}

// ── said aloud ───────────────────────────────────────────────────────────────
// The phone's voice stops reading a reply at the first kit line, so what the app adds after
// it was shown and never said (Matt, 2026-12-06, heard only the model's "Logged your
// lunch"). These are the same news for the ear: short, no brackets, "calories" and "grams".
// chat.rs sends them as a `reply-note` event; NativeVoiceAnswerer says them.

fn for_ear(v: f32) -> String { if v >= 10.0 { whole(v) } else { round1(v) } }
fn listed(items: &[String]) -> String {
    match items.len() { 0 => String::new(), 1 => items[0].clone(), n => format!("{} and {}", items[..n - 1].join(", "), items[n - 1]) }
}

/// "1,600 of 2,500 calories and 91 of 35 grams of net carbs".
pub fn spoken_day(t: &Numbers, g: &Goals) -> String {
    let kcal = match g.kcal { Some(k) => format!("{} of {} calories", whole(t.kcal), whole(k)), None => format!("{} calories", whole(t.kcal)) };
    let (c, word) = if g.net { (t.net_carbs(), "net carbs") } else { (t.carbs, "carbs") };
    let carbs = match g.carbs { Some(goal) => format!("{} of {} grams of {}", for_ear(c), for_ear(goal), word), None => format!("{} grams of {}", for_ear(c), word) };
    format!("{} and {}", kcal, carbs)
}

pub fn logged_spoken(logged: &[Entry], day_total: &Numbers, goals: &Goals, today: &str) -> Option<String> {
    if logged.is_empty() { return None; }
    let what: Vec<String> = logged.iter().map(|e| if e.amount.is_empty() { e.food.clone() } else { format!("{} {}", e.amount, e.food) }).collect();
    let counted = total(&logged.iter().filter(|e| e.source != "none").cloned().collect::<Vec<_>>());
    let unknown = |e: &Entry| e.source == "none" && (e.choices == 0 || names_dish(&e.food));
    let all_empty = logged.iter().all(|e| unknown(e));
    let mut s = if all_empty { no_numbers_line(logged) } else { format!("Logged {}, {} calories.", listed(&what), whole(counted.kcal)) };
    for e in logged {
        match (e.source.as_str(), e.choices) {
            _ if is_estimate(e) => {}   // said together, below
            ("online", _) => s.push_str(&format!(" {} was looked up online as {}.", e.food, e.matched.trim_start_matches(crate::diet_online::SOURCE).trim_start_matches(':').trim())),
            // A made dish is nobody's packaged product: say the numbers are not known and where
            // they go, not "I did not pick a product" (Matt, 2026-12-09, stuffed cabbage rolls).
            ("none", c) if c == 0 || names_dish(&e.food) => { if !all_empty { s.push_str(&format!(" {} has no numbers. Tap it in the food log to fill them in.", e.food)); } }
            ("none", _) | ("guess", 1..) => s.push_str(&format!(" I did not pick a product for {}. Choose one in the food log.", e.food)),
            ("guess", _) => s.push_str(&format!(" I was not sure about {}.", e.food)),
            _ => {}
        }
    }
    let est: Vec<&Entry> = logged.iter().filter(|e| is_estimate(e)).collect();
    if let Some(first) = est.first() {
        let names: Vec<String> = est.iter().map(|e| e.food.clone()).collect();
        s.push_str(&format!(" {} {} by {}.", listed(&names), if est.len() == 1 { "is an estimate" } else { "are estimates" }, estimate_by(first)));
    }
    let day = &logged[0].day;
    if day == today && logged.iter().all(|e| &e.day == day) { s.push_str(&format!(" Today so far: {}.", spoken_day(day_total, goals))); }
    Some(s)
}

pub fn changed_spoken(changed: &[Entry]) -> Option<String> {
    if changed.is_empty() { return None; }
    Some(changed.iter().map(|e| format!("{} is now {}, {} calories.", e.food, if e.amount.is_empty() { "one serving" } else { &e.amount }, whole(e.numbers.kcal))).collect::<Vec<_>>().join(" "))
}

// ── weight, optional ─────────────────────────────────────────────────────────
// Matt, 2026-12-06: "I would definitely want it optional ... You may want to be on a diet
// without strictly checking your weight all the time." One row a day at most, in the diet
// namespace beside the log (so it syncs, backs up and is forgotten with it), tagged `weight`.
// Nothing asks for it and nothing in the prompt mentions it.
const WEIGHT_TAG: &str = "weight";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Weight { pub id: i32, pub day: String, pub value: f32, pub unit: String }

/// Every weight written down, oldest first.
pub async fn weights(pool: &SqlitePool, user_id: &str) -> Vec<Weight> {
    let rows: Vec<(i32, Option<String>)> = sqlx::query_as("SELECT id, tags FROM memories WHERE user_id = ? AND namespace = ? AND tags LIKE ? ORDER BY id")
        .bind(user_id).bind(NAMESPACE).bind(format!("%\"{}\"%", WEIGHT_TAG)).fetch_all(pool).await.unwrap_or_default();
    let mut out: Vec<Weight> = rows.into_iter().filter_map(|(id, tags)| {
        let tags = crate::kits::parse_tags(tags.as_deref().unwrap_or("[]"));
        let v = |p: &str| crate::kits::tag_value(&tags, p).unwrap_or("").to_string();
        let value: f32 = v("w:").parse().ok()?;
        Some(Weight { id, day: v("day:"), value, unit: if v("unit:") == "kg" { "kg".into() } else { "lb".into() } })
    }).collect();
    out.sort_by(|a, b| a.day.cmp(&b.day).then(a.id.cmp(&b.id)));
    out
}

/// Write the weight for a day, in place of any written for that day before.
pub async fn set_weight(pool: &SqlitePool, user_id: &str, day: &str, value: f32, unit: &str) -> Result<Weight, String> {
    if !(20.0..=1500.0).contains(&value) { return Err("That does not look like a weight.".into()); }
    let day = resolve_day(day, today()).format("%Y-%m-%d").to_string();
    let unit = if unit.trim().eq_ignore_ascii_case("kg") { "kg" } else { "lb" };
    let old: Vec<i32> = weights(pool, user_id).await.into_iter().filter(|w| w.day == day).map(|w| w.id).collect();
    if !old.is_empty() { crate::kits::delete_rows(pool, &old).await?; }
    let value = (value * 10.0).round() / 10.0;
    let id = crate::memory::insert_memory(pool, Some("Weight"), &format!("Weight on {}: {} {}.", day, round1(value), unit), Some("kit"), None, None, None, None,
        Some(user_id), NAMESPACE, true, false, Some(serde_json::json!([])), None, None, None).await.map_err(|e| e.to_string())?;
    crate::kits::write_tags(pool, id, &[TAG.to_string(), WEIGHT_TAG.to_string(), format!("day:{}", day), format!("w:{}", round1(value)), format!("unit:{}", unit)]).await?;
    Ok(Weight { id, day, value, unit: unit.into() })
}

pub async fn delete_weight(pool: &SqlitePool, user_id: &str, id: i32) -> Result<(), String> {
    if !weights(pool, user_id).await.iter().any(|w| w.id == id) { return Err("no such weight".into()); }
    crate::kits::delete_rows(pool, &[id]).await.map(|_| ())
}

/// "Delete food log history" (Matt, 2026-12-17: "you're deleting a history ... a significant
/// data deletion"): every entry and every weight goes, here and, through sync, on the person's
/// other devices. Favorites, the person's own foods and the goals are not history and stay.
/// Returns how many entries and how many weights went.
pub async fn delete_history(pool: &SqlitePool, user_id: &str) -> Result<(usize, usize), String> {
    let food: Vec<i32> = entries(pool, user_id, "0000-00-00", "9999-99-99").await.iter().map(|e| e.id).collect();
    let weight: Vec<i32> = weights(pool, user_id).await.iter().map(|w| w.id).collect();
    Ok((crate::kits::delete_rows(pool, &food).await?, crate::kits::delete_rows(pool, &weight).await?))
}

// ── the log as a file ────────────────────────────────────────────────────────

/// One field of a spreadsheet row. Text that a spreadsheet would run as a formula (a food
/// named "=SUM(...)" by a product database, say) is made plain text with a leading quote.
fn csv_field(s: &str) -> String {
    let s = s.trim();
    let s = if s.starts_with(['=', '+', '-', '@']) { format!("'{}", s) } else { s.to_string() };
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}

/// The food log as a spreadsheet file's text: a row for each entry, oldest first, then the
/// weights when any were written down. For a doctor or a dietitian (Matt, 2026-12-06).
pub fn csv(entries: &[Entry], weights: &[Weight]) -> String {
    let mut out = String::from("Date,Meal,Food,Amount,Grams,Calories,Carbs (g),Fiber (g),Net carbs (g),Protein (g),Fat (g),Numbers from\n");
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.day.cmp(&b.day).then(a.id.cmp(&b.id)));
    for e in sorted {
        let from = match e.source.as_str() { "table" => "USDA food table".to_string(), "guess" => format!("USDA food table, unsure: {}", e.matched), "stated" if is_estimate(e) => e.matched.clone(), "stated" => "typed by hand".to_string(),
            "online" => e.matched.clone(), _ => "no numbers".to_string() };
        let n = &e.numbers;
        let cells = [e.day.clone(), e.meal.clone(), e.food.clone(), e.amount.clone(), if e.grams > 0.0 { round1(e.grams) } else { String::new() },
            round1(n.kcal), round1(n.carbs), round1(n.fiber), round1(n.net_carbs()), round1(n.protein), round1(n.fat), from];
        out.push_str(&cells.iter().map(|c| csv_field(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    if !weights.is_empty() {
        out.push_str("\nDate,Weight,Unit\n");
        for w in weights { out.push_str(&format!("{},{},{}\n", w.day, round1(w.value), w.unit)); }
    }
    out
}

// ── An estimate from a cloud model, for a dish no table has (Matt, 2026-12-08) ──
//
// "Meat loaf", "my mother's goulash": a made dish with no row in USDA's table and no package
// to look up is logged with no numbers. A cloud model can say roughly what a portion holds.
// What it says is never counted by itself: the page shows it and the person takes it or
// leaves it (DietEstimate.jsx). Taken, the numbers are theirs, kept like numbers they typed.

/// What a cloud model made of one entry, shown for approval. Nothing here is saved.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Estimate {
    pub id: i32,
    pub food: String,
    pub amount: String,
    pub numbers: Numbers,
    /// What the model assumed ("one thick slice, beef with a glaze"), in its words.
    pub basis: String,
    /// Who was asked, as a name to show: "Claude", "GPT", "Grok", "Mistral".
    pub model: String,
    /// What the entry is counted as now, when the table made a guess at it ("guess" entries):
    /// the row's name and its calories, so the two can be seen side by side. Empty and 0 for
    /// an entry with no numbers.
    pub counted_as: String,
    pub counted_kcal: f32,
}

/// The question put to the model: one food, one amount, one line of JSON back.
pub fn estimate_prompt(food: &str, amount: &str) -> String {
    let amount = if amount.trim().is_empty() { "one typical serving" } else { amount.trim() };
    format!("Estimate the nutrition of this food as eaten.\nFood: \"{}\"\nAmount: \"{}\"\n\n\
        Reply with one line of JSON and nothing else:\n\
        {{\"kcal\": number, \"protein_g\": number, \"fat_g\": number, \"carbs_g\": number, \"fiber_g\": number, \"basis\": \"what you assumed about the dish and the size of the portion, under 12 words\"}}\n\
        carbs_g is total carbohydrate, fiber included. Use a typical home recipe unless the name says otherwise. \
        If this is not a food, or you cannot estimate it, reply {{\"unknown\": true}}.", food.trim(), amount)
}

/// The numbers in a model's reply, or None when it gave none, said it did not know, or gave
/// numbers that cannot be right: calories out of range, calories with nothing they could
/// come from, or fewer than its own protein, fat and carbohydrate add up to (more is
/// allowed: alcohol has calories and is none of the three).
pub fn read_estimate(reply: &str) -> Option<(Numbers, String)> {
    let (a, b) = (reply.find('{')?, reply.rfind('}')?);
    if b <= a { return None; }
    let v: serde_json::Value = serde_json::from_str(&reply[a..=b]).ok()?;
    if v.get("unknown").and_then(|u| u.as_bool()).unwrap_or(false) { return None; }
    let num = |k: &str| v.get(k).and_then(|x| x.as_f64().or_else(|| x.as_str().and_then(|t| t.trim().parse().ok()))).map(|x| x as f32);
    let n = Numbers { kcal: num("kcal")?, protein: num("protein_g").unwrap_or(0.0), fat: num("fat_g").unwrap_or(0.0),
        carbs: num("carbs_g").unwrap_or(0.0), fiber: num("fiber_g").unwrap_or(0.0) };
    if [n.kcal, n.protein, n.fat, n.carbs, n.fiber].iter().any(|x| !x.is_finite() || *x < 0.0) || n.kcal > 6000.0 { return None; }
    if n.fiber > n.carbs + 0.5 { return None; }
    let from_parts = 4.0 * n.protein + 4.0 * n.carbs + 9.0 * n.fat;
    if from_parts > n.kcal * 1.3 + 40.0 { return None; }
    if n.kcal > 60.0 && from_parts == 0.0 { return None; }
    let basis: String = v.get("basis").and_then(|x| x.as_str()).unwrap_or("").trim().trim_end_matches('.').chars().take(120).collect();
    Some((n.rounded(), basis))
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── a sentence said in the food log (2026-12-25) ────────────────────────────

    #[test]
    fn a_line_said_as_a_sentence_is_told_from_a_list() {
        for sentence in ["I had two eggs and toast for lunch", "just ate a banana", "Had a turkey sandwich and an apple", "We had pizza", "chicken salad for lunch",
            "For dinner: salmon and rice", "I've had two coffees", "a bowl of oatmeal this morning", "Tonight we're having chili"] {
            assert!(said_as_sentence(sentence), "{sentence}");
        }
        for list in ["2 eggs", "two eggs and toast", "6 oz ribeye", "protein bar 200 kcal 20 g protein", "ham and cheese sandwich", "half and half", "a cup of white rice",
            "breakfast burrito", "eggs, bacon and toast", "1 cup hash browns"] {
            assert!(!said_as_sentence(list), "{list}");
        }
    }

    #[test]
    fn the_meal_a_sentence_names_is_read_and_a_food_named_for_a_meal_is_not() {
        assert_eq!(meal_said("I had two eggs and toast for lunch"), Some("lunch"));
        assert_eq!(meal_said("For dinner I had a bowl of chili"), Some("dinner"));
        assert_eq!(meal_said("for my breakfast I had oatmeal"), Some("breakfast"));
        assert_eq!(meal_said("I had almonds as a snack"), Some("snack"));
        assert_eq!(meal_said("Lunch was a turkey sandwich"), Some("lunch"));
        assert_eq!(meal_said("my breakfast: two eggs"), Some("breakfast"));
        assert_eq!(meal_said("we had fish for supper"), Some("dinner"));
        assert_eq!(meal_said("This morning I had oatmeal"), Some("breakfast"));
        assert_eq!(meal_said("we're having chili tonight"), Some("dinner"));
        // The meal that is said, not the food that is named after one.
        assert_eq!(meal_said("I had a breakfast burrito for dinner"), Some("dinner"));
        assert_eq!(meal_said("I had a breakfast burrito"), None);
        assert_eq!(meal_said("just ate a banana"), None);
    }

    #[test]
    fn a_models_list_is_kept_only_when_every_word_of_it_was_said_and_no_food_is_left_out() {
        let said = "I had two eggs, three slices of bacon and a cup of hash browns for breakfast";
        let list = |reply: &str| listed_foods(reply, said);
        let foods = |lines: &[&str]| Listed::Foods(lines.iter().map(|l| l.to_string()).collect());
        assert_eq!(list("2 eggs\n3 slices of bacon\n1 cup of hash browns"), foods(&["2 eggs", "3 slices of bacon", "1 cup of hash browns"]));
        // The shapes a model gives a list: bullets, numbers, quotes, a blank line, a full stop.
        assert_eq!(list("- two eggs\n- three slices of bacon\n\n- a cup of hash browns."), foods(&["two eggs", "three slices of bacon", "a cup of hash browns"]));
        assert_eq!(list("1. 2 eggs\n2. 3 slices bacon\n3. \"1 cup hash browns\""), foods(&["2 eggs", "3 slices bacon", "1 cup hash browns"]));
        // A food, a measure or a number that was not said: the whole list is not kept.
        assert_eq!(list("2 eggs\n3 slices of bacon\n1 cup of hash browns\n1 glass of orange juice"), Listed::Untrusted, "a food was added");
        assert_eq!(list("4 eggs\n3 slices of bacon\n1 cup of hash browns"), Listed::Untrusted, "a number that was not said");
        assert_eq!(list("2 eggs\n3 strips of bacon\n1 cup of hash browns"), Listed::Untrusted, "a measure that was not said");
        assert_eq!(list("2 eggs (about 140 kcal)\n3 slices of bacon\n1 cup of hash browns"), Listed::Untrusted, "calories were added");
        assert_eq!(list("Here is the list:\n2 eggs\n3 slices of bacon\n1 cup of hash browns"), Listed::Untrusted, "a comment");
        assert_eq!(list(""), Listed::Untrusted);
        // A limit: a number that was said of another food passes, since the app cannot tell whose it is.
        assert_eq!(list("2 eggs\n3 slices of bacon\n2 cups of hash browns"), foods(&["2 eggs", "3 slices of bacon", "2 cups of hash browns"]));
        // A food the table knows by name was said and is in no line: the model left it out.
        assert_eq!(list("2 eggs\n1 cup of hash browns"), Listed::Untrusted, "the bacon was left out");
        assert_eq!(listed_foods("a cup of coffee", "This morning I had oatmeal with blueberries and a cup of coffee"), Listed::Untrusted);
        assert_eq!(listed_foods("a side salad", "We had macaroni and cheese and a side salad for dinner"), Listed::Untrusted);
        assert_eq!(listed_foods("macaroni and cheese\na side salad", "We had macaroni and cheese and a side salad for dinner"), foods(&["macaroni and cheese", "a side salad"]));
        // "NONE": believed when the table knows no food in what was said either.
        assert_eq!(listed_foods("NONE", "I had a long day at the shop"), Listed::Nothing);
        assert_eq!(listed_foods("None.", "I have not eaten anything this morning"), Listed::Nothing);
        assert_eq!(list("NONE"), Listed::Untrusted, "eggs were said");
        // Another spelling of the same measure, a count of one, and a word in its other number.
        assert_eq!(listed_foods("6 oz grilled chicken\n1 salad", "I ate six ounces of grilled chicken and a salad for lunch"), foods(&["6 oz grilled chicken", "1 salad"]));
        assert_eq!(listed_foods("6oz grilled chicken", "I ate 6 ounces of grilled chicken"), foods(&["6oz grilled chicken"]));
        assert_eq!(listed_foods("1 banana", "just ate a banana"), foods(&["1 banana"]));
        assert_eq!(listed_foods("1 egg\ntoast", "I had eggs and toast"), foods(&["1 egg", "toast"]));
        assert_eq!(listed_foods("2 eggs\ntoast", "I had eggs and toast"), Listed::Untrusted, "an amount was guessed");
        assert_eq!(listed_foods("1 slice of toast", "I had toast"), Listed::Untrusted, "a measure was guessed");
        // More than a dozen lines is not a meal anybody said in one breath.
        let many = (0..13).map(|_| "eggs").collect::<Vec<_>>().join("\n");
        assert_eq!(listed_foods(&many, "I had eggs"), Listed::Untrusted);
        // The model is given the sentence and nothing else of the person's.
        let prompt = sentence_prompt("I had two \"eggs\" for lunch");
        assert!(prompt.ends_with("They said: \"I had two 'eggs' for lunch\"") && prompt.contains("reply with the one word NONE"), "{prompt}");
    }

    /// What a list comes to once the app has read it: each food with its amount, in a form
    /// that sets "two eggs" beside "2 eggs" and "6 oz" beside "six ounces".
    fn read_as_typed(lines: &[String]) -> Vec<(i64, String, Vec<String>)> {
        let mut out: Vec<(i64, String, Vec<String>)> = lines.iter().flat_map(|l| split_foods(l)).map(|part| {
            let (amount, food) = split_amount(&part);
            let a = parse_amount(&amount);
            let unit = weight_unit(&a.unit).map(|g| format!("{g} g")).unwrap_or(a.unit.clone());
            let mut words = toks(&food); words.sort();
            ((a.qty * a.size * 100.0).round() as i64, unit, words)
        }).collect();
        out.sort();
        out
    }

    /// The sentences of labs/reply_bench/cases_diet_sentences.json, each sent alone to one
    /// model with `sentence_prompt`; the reply goes through `listed_foods` and is compared
    /// with the entries wanted. DIET_SENTENCE_MODEL: anthropic, openai, xai, mistral or the
    /// path of a .gguf; DIET_SENTENCE_RUNS: replies a sentence (default 1). A cloud model
    /// costs money: say the count first. Not run by `cargo test`.
    #[tokio::test]
    #[ignore]
    async fn sentence_bench() {
        crate::memory_bench::load_desktop_env();
        let model = std::env::var("DIET_SENTENCE_MODEL").expect("DIET_SENTENCE_MODEL: anthropic, openai, xai, mistral or the path of a .gguf");
        let runs: usize = std::env::var("DIET_SENTENCE_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let cases: serde_json::Value = serde_json::from_str(include_str!("../../../labs/reply_bench/cases_diet_sentences.json")).unwrap();
        let (mut right, mut not_kept, mut all) = (0, 0, 0);
        for c in cases["cases"].as_array().unwrap() {
            let (id, said) = (c["id"].as_str().unwrap(), c["said"].as_str().unwrap());
            let wanted: Vec<String> = c["foods"].as_array().unwrap().iter().map(|f| f.as_str().unwrap().to_string()).collect();
            for run in 1..=runs {
                let started = std::time::Instant::now();
                let reply = crate::call_backend_with_prompt(&sentence_prompt(said), &model).await.unwrap_or_else(|e| format!("ERROR: {e}"));
                let outcome = listed_foods(&reply, said);
                // Right: the entries wanted; for a sentence with no food, "nothing found".
                // A list the app did not keep is no wrong entry, and is counted apart.
                let ok = match &outcome { Listed::Foods(f) => !wanted.is_empty() && read_as_typed(f) == read_as_typed(&wanted), Listed::Nothing => wanted.is_empty(), Listed::Untrusted => false };
                all += 1; if ok { right += 1; } else if outcome == Listed::Untrusted { not_kept += 1; }
                println!("[sentence] {} {id} #{run} ({:.1} s) reply: {:?} | {:?}", if ok { "ok  " } else if outcome == Listed::Untrusted { "not kept" } else { "WRONG" }, started.elapsed().as_secs_f32(), reply.trim().chars().take(160).collect::<String>(), outcome);
            }
        }
        println!("[sentence] {model}: {right} of {all} right; {not_kept} not kept by the app (read as they stand); {} wrong entries", all - right - not_kept);
    }

    #[test]
    fn the_tables_load_and_every_common_name_points_at_a_food() {
        assert!(FOODS.len() > 7000);
        assert!(is_branded("McDONALD'S, french fries") && is_branded("Formulated Bar, SOUTH BEACH protein bar"));
        assert!(!is_branded("Cheese, cheddar (Includes foods for USDA's Food Distribution Program)") && !is_branded("Egg, whole, cooked, fried"));
        let lines = include_str!("../kits/food_aliases.tsv").lines().filter(|l| !l.trim().is_empty()).count();
        assert!(lines >= 200, "only {} common names", lines);
        assert_eq!(ALIASES.len(), lines, "a common name is repeated, names a food that is not in the table, or has no weight");
    }

    #[test]
    fn amounts_are_read() {
        let a = |s: &str| { let x = parse_amount(s); (x.qty, x.unit) };
        assert_eq!(a("2"), (2.0, "".into()));
        assert_eq!(a(""), (1.0, "".into()));
        assert_eq!(a("3 slices"), (3.0, "slice".into()));
        assert_eq!(a("6 oz"), (6.0, "oz".into()));
        assert_eq!(a("200g"), (200.0, "g".into()));
        assert_eq!(a("1/2 cup"), (0.5, "cup".into()));
        assert_eq!(a("a cup"), (1.0, "cup".into()));
        assert_eq!(a("two"), (2.0, "".into()));
        assert_eq!(a("half"), (0.5, "".into()));
        assert_eq!(a("2 tablespoons"), (2.0, "tablespoon".into()));
        assert_eq!(a("1.5 lbs"), (1.5, "lb".into()));
        assert_eq!(a("a half"), (0.5, "".into()));
        assert_eq!(a("one and a half"), (1.5, "".into()));
        assert_eq!(a("a cup and a half"), (1.5, "cup".into()));
        assert_eq!(a("2 1/2 cups"), (2.5, "cup".into()));
        assert_eq!(a("half a dozen"), (6.0, "".into()));
        assert_eq!(a("a couple"), (2.0, "".into()));
        assert_eq!(a("two 6oz"), (12.0, "oz".into()));
    }

    #[test]
    fn a_typed_line_is_split_into_amount_and_food() {
        let s = |t: &str| { let (a, f) = split_amount(t); (a, f) };
        assert_eq!(s("2 eggs"), ("2".into(), "eggs".into()));
        assert_eq!(s("a cup of white rice"), ("a cup".into(), "white rice".into()));
        assert_eq!(s("6 oz ribeye"), ("6 oz".into(), "ribeye".into()));
        assert_eq!(s("bacon"), ("".into(), "bacon".into()));
        assert_eq!(s("200g chicken breast"), ("200g".into(), "chicken breast".into()));
        assert_eq!(s("3 slices of bacon"), ("3 slices".into(), "bacon".into()));
        assert_eq!(s("half and half"), ("".into(), "half and half".into()));
        assert_eq!(s("a banana"), ("a".into(), "banana".into()));
    }

    #[test]
    fn everyday_foods_find_the_right_row() {
        let is = |food: &str, amount: &str, has: &[&str]| -> Found {
            let f = lookup(food, amount).unwrap_or_else(|| panic!("{} not found", food));
            let d = f.matched.to_lowercase();
            assert!(has.iter().all(|w| d.contains(w)), "{} -> {}", food, f.matched);
            assert!(f.sure, "{} -> {} should be sure", food, f.matched);
            f
        };
        let eggs = is("eggs", "2", &["egg", "whole", "cooked"]);
        assert!((eggs.grams - 100.0).abs() < 25.0, "two eggs weigh {}", eggs.grams);
        assert!(eggs.numbers.kcal > 120.0 && eggs.numbers.kcal < 220.0 && eggs.numbers.carbs < 3.0);
        let bacon = is("bacon", "3 slices", &["pork", "bacon"]);
        assert!(!bacon.matched.to_lowercase().contains("canadian"));
        assert!(bacon.numbers.kcal > 80.0 && bacon.numbers.kcal < 220.0, "three slices of bacon: {} kcal", bacon.numbers.kcal);
        is("butter", "1 tbsp", &["butter", "salt"]);
        assert!(!lookup("milk", "1 cup").unwrap().matched.to_lowercase().contains("sheep"));
        let coffee = is("black coffee", "1 cup", &["coffee", "brewed"]);
        assert!(coffee.numbers.kcal < 10.0);
        let steak = is("ribeye", "8 oz", &["beef", "rib"]);
        assert!((steak.grams - 226.8).abs() < 1.0);
        is("grilled chicken breast", "", &["chicken", "breast"]);
        let rice = is("white rice", "1 cup", &["rice", "white", "cooked"]);
        assert!(rice.numbers.carbs > 35.0 && rice.numbers.carbs < 60.0, "a cup of rice: {} g carbs", rice.numbers.carbs);
        is("apple", "", &["apples", "raw"]);
        let almonds = is("almonds", "10", &["almond"]);
        assert!(almonds.grams > 8.0 && almonds.grams < 16.0, "ten almonds weigh {}", almonds.grams);
        assert!((is("almonds", "", &["almond"]).grams - 28.0).abs() < 1.0, "almonds with no amount are an ounce");
        assert!((is("almonds", "a handful", &["almond"]).grams - 30.0).abs() < 1.0);
        assert!((is("steak", "", &["beef"]).grams - 227.0).abs() < 1.0);
        assert!((is("salmon", "6 oz", &["salmon"]).grams - 170.1).abs() < 1.0);
        assert!((is("red wine", "a glass", &["wine"]).grams - 147.0).abs() < 2.0, "a glass of wine is five ounces");
        assert!((is("milk", "a glass", &["milk"]).grams - 244.0).abs() < 2.0);
        assert!(!lookup("salad", "").map_or(false, |f| f.matched.to_lowercase().contains("dressing")), "a salad is not its dressing");
        let beers = is("beer", "2", &["beer"]);
        assert!(beers.grams > 650.0 && beers.numbers.kcal > 200.0 && beers.numbers.kcal < 400.0, "two beers: {} g, {} kcal", beers.grams, beers.numbers.kcal);
        is("avocado", "half", &["avocado"]);
    }

    #[test]
    fn a_food_with_no_common_name_is_a_guess_and_nonsense_is_not_found() {
        let f = lookup("morel mushrooms", "100 g").expect("found by its words");
        assert!(f.matched.to_lowercase().contains("morel") && !f.sure);
        assert!(lookup("xyzzy", "1").is_none());
    }

    #[test]
    fn stated_numbers_win_and_days_and_meals_resolve() {
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap().and_hms_opt(8, 30, 0).unwrap();   // a Sunday morning
        let e = build_entry("protein bar", "1", "", "", stated_numbers("200 kcal, 20 p, 5 c, 9 f"), now);
        assert_eq!((e.source.as_str(), e.numbers.kcal, e.numbers.protein, e.numbers.carbs, e.numbers.fat), ("stated", 200.0, 20.0, 5.0, 9.0));
        assert_eq!((e.meal.as_str(), e.day.as_str()), ("breakfast", "2026-12-06"));
        assert_eq!(stated_numbers("200 calories 20g protein").map(|n| (n.kcal, n.protein)), Some((200.0, 20.0)));
        assert_eq!(stated_numbers("breakfast"), None);
        assert_eq!(stated_numbers("2 c rice"), None);
        assert_eq!(before_numbers("protein bar 200 kcal 20 g protein"), "protein bar");
        assert_eq!(before_numbers("1 protein bar, 200 calories"), "1 protein bar");
        assert_eq!(before_numbers("200 g chicken breast"), "200 g chicken breast");
        let d = now.date();
        assert_eq!(resolve_day("yesterday", d).to_string(), "2026-12-05");
        assert_eq!(resolve_day("2026-11-30", d).to_string(), "2026-11-30");
        assert_eq!(resolve_day("friday", d).to_string(), "2026-12-04");
        assert_eq!(resolve_day("sunday", d).to_string(), "2026-12-06");
        assert_eq!(resolve_meal("dinner", 8), "dinner");
        assert_eq!(resolve_meal("", 13), "lunch");
        let e = build_entry("eggs", "2", "breakfast", "yesterday", None, now);
        assert_eq!((e.source.as_str(), e.day.as_str()), ("table", "2026-12-05"));
        let back = entry_from_row(7, Some(e.food.clone()), &entry_tags(&e));
        assert_eq!((back.day, back.meal, back.amount, back.fdc_id, back.source), (e.day.clone(), e.meal.clone(), e.amount.clone(), e.fdc_id, e.source.clone()));
        assert!((back.numbers.kcal - e.numbers.kcal).abs() < 0.06);
    }

    #[test]
    fn a_log_line_is_read_whatever_order_its_parts_are_in() {
        let r = |food: &str, rest: &[&str]| { let f = read_fields(food, rest); (f.food, f.amount, f.meal, f.day, f.stated.map(|n| n.kcal)) };
        assert_eq!(r("eggs", &["2", "breakfast", "today"]), ("eggs".into(), "2".into(), "breakfast".into(), "today".into(), None));
        assert_eq!(r("eggs", &["breakfast"]), ("eggs".into(), "".into(), "breakfast".into(), "".into(), None));
        assert_eq!(r("2 eggs", &["today", "breakfast"]), ("eggs".into(), "2".into(), "breakfast".into(), "today".into(), None));
        assert_eq!(r("ribeye steak", &["8 oz", "dinner", "yesterday"]), ("ribeye steak".into(), "8 oz".into(), "dinner".into(), "yesterday".into(), None));
        assert_eq!(r("protein bar", &["1", "snack", "today", "200 kcal, 20 g protein"]), ("protein bar".into(), "1".into(), "snack".into(), "today".into(), Some(200.0)));
        assert_eq!(r("half and half", &["2 tbsp"]).0, "half and half");
        assert_eq!(r("two eggs", &["2", "breakfast"]), ("eggs".into(), "two".into(), "breakfast".into(), "".into(), None));
        assert_eq!(r("8 oz ribeye", &["1", "dinner"]), ("ribeye".into(), "8 oz".into(), "dinner".into(), "".into(), None));
        assert_eq!(r("bowl of chili", &["1", "lunch"]), ("chili".into(), "1 bowl".into(), "lunch".into(), "".into(), None));
        assert_eq!(r("3 eggs", &["2 large"]).1, "2 large", "an amount field that says more is kept");
        assert_eq!(unlogged_note(&["Toast".into()]).as_deref(), Some("Taken out of the food log: toast."));
        assert_eq!(split_foods("coffee with heavy cream"), vec!["coffee", "heavy cream"]);
        assert_eq!(split_foods("eggs, bacon and 2 slices of toast"), vec!["eggs", "bacon", "2 slices of toast"]);
        assert_eq!(split_foods("half and half"), vec!["half and half"]);
        assert_eq!(split_foods("peanut butter and jelly sandwich"), vec!["peanut butter and jelly sandwich"]);
        assert_eq!(split_foods("ribeye"), vec!["ribeye"]);
        assert!(said_they_ate("I had two eggs and bacon for breakfast", "eggs") && said_they_ate("just ate a banana", "bananas"));
        assert!(said_they_ate("dinner was an 8 oz ribeye and broccoli", "ribeye steak"));
        assert!(!said_they_ate("how am I doing today?", "2 eggs, 3 slices bacon"), "a question logs nothing");
        assert!(!said_they_ate("what have I eaten today", "eggs"));
        assert!(!said_they_ate("I love pizza", "turkey sandwich"), "the example's food is not the user's");
        assert!(!said_they_ate("my son ate three hot dogs at the game", "hot dogs") && !said_they_ate("my wife had a salad for lunch", "salad") && !said_they_ate("she had the soup", "soup"));
        assert!(said_they_ate("my wife and I had pizza", "pizza") && said_they_ate("my breakfast was two eggs", "eggs") && said_they_ate("we had tacos", "tacos") && said_they_ate("the kids were out so I had cereal", "cereal"));
        assert_eq!((intent_of("I didn't actually have the hash browns"), intent_of("actually it was only half a cup of hash browns"), intent_of("I had two eggs for breakfast")), (Intent::Remove, Intent::Change, Intent::Log));
        assert_eq!((intent_of("I didn't have lunch but I had a protein bar"), intent_of("delete the toast from today, I never ate it"), intent_of("I never had the toast"), intent_of("I had eggs for lunch instead of a sandwich")), (Intent::Log, Intent::Remove, Intent::Remove, Intent::Log));
        // A removal the reply has no line for is the app's to make; one it has a line for is not, nor is list talk.
        let line = |verb: &str, food: &str| crate::kits::KitAction { kit: "diet".into(), verb: verb.into(), fields: vec![food.into()] };
        let log = vec!["hash browns".to_string(), "eggs".to_string(), "bread".to_string()];
        assert_eq!(missed_removals("I didn't actually have the hash browns", &log, &[line("log", "turkey sandwich")]), vec!["hash browns"]);
        assert!(missed_removals("I didn't actually have the hash browns", &log, &[line("log", "1 cup hash browns")]).is_empty());
        assert!(missed_removals("take the bread off the grocery list", &log, &[]).is_empty() && missed_removals("I had two eggs", &log, &[]).is_empty());
        assert!(!said_they_ate("I had a large coffee", "large fries"), "a size word is not a food");
        let n = stated_numbers("200 kcal, 20 g protein").unwrap();
        assert!(stated_by_user("I ate a protein bar, 200 calories and 20 grams of protein", &n) && !stated_by_user("I had two eggs for breakfast", &n));
        assert_eq!(without_logged_claim("Logged your lunch."), "");
        assert_eq!(without_logged_claim("Pizza is great. Logged your lunch."), "Pizza is great.");
    }

    #[test]
    fn goals_totals_and_the_note_after_a_reply() {
        let mut answers = serde_json::Map::new();
        for (k, v) in [("diet", "keto"), ("kcal", "about 2,500 a day"), ("carbs", "25 g"), ("protein", ""), ("fat", "")] { answers.insert(k.into(), serde_json::json!(v)); }
        let g = goals_from(&answers);
        // Keto counts net carbs by itself; the tick box in the goals says otherwise either way.
        assert_eq!(g, Goals { kcal: Some(2500.0), carbs: Some(25.0), protein: None, fat: None, way: "keto".into(), net: true, online: false });
        let with = |way: &str, net: Option<&str>| { let mut a = serde_json::Map::new(); a.insert("diet".into(), serde_json::json!(way)); if let Some(n) = net { a.insert("net".into(), serde_json::json!(n)); } goals_from(&a).net };
        assert!(with("Low-carb", None) && !with("high-protein", None) && !with("", None) && !with("keto", Some("no")) && with("none", Some("yes")));
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap().and_hms_opt(8, 30, 0).unwrap();
        let eggs = build_entry("eggs", "2", "breakfast", "today", None, now);
        let odd = build_entry("xyzzy", "1", "breakfast", "today", None, now);
        let t = total(&[eggs.clone(), odd.clone()]);
        let note = logged_note(&[eggs.clone(), odd], &t, &g, "2026-12-06").unwrap();
        assert!(note.starts_with("Logged: 2 eggs ("), "{}", note);
        assert!(note.contains("; 1 xyzzy (no numbers).") && note.contains(" Tap \"xyzzy\" in the food log to fill its numbers in."), "{}", note);
        assert!(note.contains("Today so far: ") && note.contains(" of 2,500 kcal") && note.contains(" of 25 g net carbs ("), "{}", note);
        // A cup of cooked broccoli: 11.2 g carbs of which 5.1 g is fiber, so 6.1 net (Matt expected "maybe 3").
        let broccoli = build_entry("steamed broccoli", "1 cup", "dinner", "today", None, now);
        assert_eq!((broccoli.numbers.carbs, broccoli.numbers.fiber), (11.2, 5.1));
        assert!((broccoli.numbers.net_carbs() - 6.1).abs() < 0.01);
        let day = total(&[broccoli.clone()]);
        assert!(against_goals(&day, &g).contains("6.1 of 25 g net carbs (11.2 g carbs less 5.1 g fiber)"), "{}", against_goals(&day, &g));
        let plain = Goals { net: false, ..g.clone() };
        assert!(against_goals(&day, &plain).contains("11.2 of 25 g carbs") && !against_goals(&day, &plain).contains("net"));
        assert!(logged_note(&[broccoli.clone()], &day, &g, "2026-12-06").unwrap().contains("(55 kcal, 6.1 g net carbs)"));
        assert!(status_lines(&[broccoli], &g, now.date()).contains("at most 25 g net carbs (carbs less fiber)"));
        assert_eq!(logged_note(&[], &t, &g, "2026-12-06"), None);
        let s = status_lines(&[eggs], &g, now.date());
        assert!(s.contains("Way of eating: keto.") && s.contains("Daily goals: 2,500 kcal, at most 25 g net carbs (carbs less fiber).") && s.contains("The user's food log today (2026-12-06): 2 eggs. Total so far: ") && s.contains("Left for today: "), "{}", s);
        assert_eq!(whole(2500.4), "2,500");
        assert_eq!(whole(999.0), "999");
    }

    async fn pool() -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        for m in sqlx::migrate!("./migrations").iter() {
            if m.migration_type.is_down_migration() { continue; }
            sqlx::raw_sql(&m.sql).execute(&pool).await.unwrap_or_else(|e| panic!("migration {} failed: {}", m.version, e));
        }
        pool
    }

    /// Matt, 2026-12-17: the whole history can be deleted. Entries of every day and the weights
    /// go; a favorite, a food with the person's own numbers and another person's log stay.
    #[tokio::test]
    async fn deleting_the_history_takes_every_entry_and_weight_and_nothing_else() {
        let pool = pool().await;
        let e = log(&pool, "u", "eggs", "2", "breakfast", "today", None).await.unwrap().remove(0);
        log(&pool, "u", "bacon", "3 slices", "breakfast", "yesterday", None).await.unwrap();
        log(&pool, "other", "eggs", "2", "breakfast", "today", None).await.unwrap();
        keep_favorite(&pool, "u", e.id).await.unwrap();
        update(&pool, e.id, Change { kcal: Some(150.0), ..Default::default() }).await.unwrap();
        set_weight(&pool, "u", "today", 182.0, "lb").await.unwrap();
        let own_before = own_foods(&pool, "u").await.len();
        assert_eq!(delete_history(&pool, "u").await.unwrap(), (2, 1));
        assert!(entries(&pool, "u", "0000-00-00", "9999-99-99").await.is_empty());
        assert!(weights(&pool, "u").await.is_empty());
        assert_eq!(favorites(&pool, "u").await.len(), 1, "a favorite is not history");
        assert_eq!(own_foods(&pool, "u").await.len(), own_before, "nor a food with the person's own numbers");
        assert_eq!(entries(&pool, "other", "0000-00-00", "9999-99-99").await.len(), 1, "another person's log is untouched");
        assert_eq!(delete_history(&pool, "u").await.unwrap(), (0, 0));
    }

    /// Matt, 2026-12-09: "if the user goes in and looks at it, they should be able to save
    /// it if it's correct." The window's "Keep these numbers" sends the estimate's own
    /// numbers back the way typed numbers go: the entry becomes the person's own, and the
    /// next time the food is logged those numbers are used and nobody is asked.
    #[tokio::test]
    async fn an_estimate_the_person_keeps_is_used_the_next_time() {
        let pool = pool().await;
        let first = log(&pool, "u", "Applebee's fish and chips", "1", "dinner", "today", None).await.unwrap().remove(0);
        let est = Numbers { kcal: 1180.0, protein: 44.0, fat: 66.0, carbs: 101.0, fiber: 8.0 };
        let e = apply_estimate(&pool, first.id, &est, "battered cod and fries, a restaurant portion", "Claude").await.unwrap();
        // Not kept yet: logged again, the estimate is not used.
        let again = log(&pool, "u", "Applebee's fish and chips", "1", "dinner", "today", None).await.unwrap().remove(0);
        assert!(again.numbers.kcal < 200.0 && !is_estimate(&again), "{:?}", again);
        delete(&pool, again.id).await.unwrap();
        // Kept: the same numbers, now the person's own.
        let n = e.numbers.clone();
        let kept = update(&pool, e.id, Change { kcal: Some(n.kcal), protein: Some(n.protein), fat: Some(n.fat), carbs: Some(n.carbs), fiber: Some(n.fiber), ..Default::default() }).await.unwrap();
        assert!(!is_estimate(&kept) && kept.matched == "your numbers" && kept.source == "stated", "{:?}", kept);
        assert_eq!((kept.numbers.kcal, kept.numbers.carbs, kept.numbers.protein, kept.numbers.fat, kept.numbers.fiber), (1180.0, 101.0, 44.0, 66.0, 8.0));
        let next = log(&pool, "u", "Applebee's fish and chips", "1", "lunch", "today", None).await.unwrap().remove(0);
        assert_eq!((next.numbers.kcal, next.numbers.carbs, next.numbers.fiber), (1180.0, 101.0, 8.0), "{:?}", next);
        assert!(next.matched.starts_with("your numbers") && !is_estimate(&next), "{:?}", next);
    }

    #[tokio::test]
    async fn a_cloud_estimate_becomes_the_entrys_numbers_and_is_said_as_one() {
        // KI-156 (Matt, 2026-12-09): an Applebee's fish and chips was counted as an ounce of
        // potato chips. The table's guess is still that; the estimate replaces it.
        let pool = pool().await;
        let g = Goals { kcal: Some(2500.0), carbs: Some(35.0), protein: None, fat: None, way: "keto".into(), net: true, online: false };
        let day = today().format("%Y-%m-%d").to_string();
        let first = log(&pool, "u", "Applebee's fish and chips", "1", "dinner", "today", None).await.unwrap().remove(0);
        assert!(first.source == "guess" && first.matched.contains("potato chips") && first.numbers.kcal < 200.0, "{:?}", first);
        let est = Numbers { kcal: 1180.0, protein: 44.0, fat: 66.0, carbs: 101.0, fiber: 8.0 };
        let e = apply_estimate(&pool, first.id, &est, "battered cod and fries, a restaurant portion", "Claude").await.unwrap();
        assert!(is_estimate(&e) && estimate_by(&e) == "Claude" && e.fdc_id.is_none() && e.numbers.kcal == 1180.0, "{:?}", e);
        assert_eq!(e.matched, "estimate by Claude: battered cod and fries, a restaurant portion");
        // It is what the log holds, and what the day adds up.
        let kept = entry(&pool, first.id).await.unwrap();
        assert!(is_estimate(&kept) && kept.numbers.kcal == 1180.0 && kept.numbers.carbs == 101.0, "{:?}", kept);
        let t = total(&entries(&pool, "u", &day, &day).await);
        assert_eq!(t.kcal, 1180.0);
        // Written and said as an estimate, with who made it.
        let note = logged_note(&[e.clone()], &t, &g, &day).unwrap();
        assert!(note.contains("\"Applebee's fish and chips\" is an estimate by Claude: battered cod and fries, a restaurant portion. Change it in the food log if it is off.") && !note.contains("not sure"), "{}", note);
        let said = logged_spoken(&[e.clone()], &t, &g, &day).unwrap();
        assert!(said.starts_with("Logged 1 Applebee's fish and chips, 1,180 calories. Applebee's fish and chips is an estimate by Claude.") && !said.contains("not sure"), "{}", said);
        // Two of them are said in one sentence.
        let other = log(&pool, "u", "chicken alfredo", "1 plate", "dinner", "today", None).await.unwrap().remove(0);
        let other = apply_estimate(&pool, other.id, &Numbers { kcal: 850.0, protein: 45.0, fat: 40.0, carbs: 62.0, fiber: 3.0 }, "", "Claude").await.unwrap();
        assert_eq!(other.matched, "estimate by Claude");
        let both = [e.clone(), other.clone()];
        let said = logged_spoken(&both, &t, &g, &day).unwrap();
        assert!(said.contains(" Applebee's fish and chips and chicken alfredo are estimates by Claude."), "{}", said);
        let note = logged_note(&both, &t, &g, &day).unwrap();
        assert!(note.contains("\"chicken alfredo\" is an estimate by Claude. Change them in the food log if they are off."), "{}", note);
        delete(&pool, other.id).await.unwrap();
        // The numbers follow a new amount, as numbers of the person's own do.
        let two = update(&pool, first.id, Change { amount: Some("2".into()), ..Default::default() }).await.unwrap();
        assert!(is_estimate(&two) && two.numbers.kcal == 2360.0, "{:?}", two);
        // Nobody confirmed it, so it is not kept for the food: the next one starts at the table again.
        let again = log(&pool, "u", "Applebee's fish and chips", "1", "dinner", "today", None).await.unwrap().remove(0);
        assert!(again.source == "guess" && !is_estimate(&again), "{:?}", again);
    }

    /// With the phone's own model nobody is asked, and a row that answers for only part of
    /// what was said does not stand in for an estimate: the dish is logged with no numbers and
    /// the reply says so (Matt, 2026-12-09). What the table is sure of keeps its numbers, and
    /// so do a made dish it has by its name and the person's own numbers.
    #[tokio::test]
    async fn with_a_local_model_nothing_is_asked_and_a_guess_is_logged_with_no_numbers() {
        let pool = pool().await;
        let g = Goals { kcal: Some(2500.0), carbs: Some(35.0), protein: None, fat: None, way: "keto".into(), net: true, online: false };
        let day = today().format("%Y-%m-%d").to_string();
        // A local model's name is its file path, and a path can hold a provider's name (2026-11-10).
        for (i, local) in ["local", "/home/u/models/anthropic/sophro.gguf"].into_iter().enumerate() {
            let mut logged = log(&pool, "u", "Applebee's fish and chips", "1", "dinner", "today", None).await.unwrap();
            logged.extend(log(&pool, "u", "eggs", "2", "dinner", "today", None).await.unwrap());
            assert!(logged[0].source == "guess" && logged[0].numbers.kcal > 0.0 && logged[1].source == "table", "{:?}", logged);
            let eggs = logged[1].numbers.kcal;
            assert_eq!(crate::commands::kits::estimate_unsure(&pool, local, &mut logged).await, 0, "{local}");
            let dish = &logged[0];
            assert!(dish.source == "none" && dish.numbers.kcal == 0.0 && dish.numbers.carbs == 0.0 && dish.matched.is_empty() && dish.fdc_id.is_none() && !is_estimate(dish), "{local}: {:?}", dish);
            assert!(logged[1].source == "table" && logged[1].numbers.kcal == eggs, "{:?}", logged[1]);
            // It is what the log holds, and the day counts the eggs alone.
            let kept = entry(&pool, dish.id).await.unwrap();
            assert!(kept.source == "none" && kept.numbers.kcal == 0.0, "{:?}", kept);
            let t = total(&entries(&pool, "u", &day, &day).await);
            assert_eq!(t.kcal, eggs * (i as f32 + 1.0));
            // Said and written: which one has no numbers, and where they go.
            let note = logged_note(&logged, &t, &g, &day).unwrap();
            assert!(note.starts_with("Logged: 1 Applebee's fish and chips (no numbers); 2 eggs (") && note.contains(" Tap \"Applebee's fish and chips\" in the food log to fill its numbers in.") && !note.contains("not sure"), "{}", note);
            let said = logged_spoken(&logged, &t, &g, &day).unwrap();
            assert!(said.contains(" Applebee's fish and chips has no numbers. Tap it in the food log to fill them in.") && !said.contains("not sure"), "{}", said);
            // The dish by itself: one plain sentence, the same written and said.
            let alone = [logged[0].clone()];
            let line = "Logged 1 Applebee's fish and chips with no numbers. Tap it in the food log to fill them in.";
            assert!(logged_note(&alone, &t, &g, &day).unwrap().starts_with(line), "{}", logged_note(&alone, &t, &g, &day).unwrap());
            assert!(logged_spoken(&alone, &t, &g, &day).unwrap().starts_with(line), "{}", logged_spoken(&alone, &t, &g, &day).unwrap());
        }
        // Products online to pick from stay on offer after the guess is taken off.
        let mut bowl = log(&pool, "u", "grilled salmon rice bowl", "1", "lunch", "today", None).await.unwrap().remove(0);
        assert_eq!(bowl.source, "guess", "{:?}", bowl);
        bowl.choices = 3;
        save(&pool, &bowl).await.unwrap();
        let cleared = clear_guess(&pool, bowl.id).await.unwrap();
        assert!(cleared.source == "none" && cleared.choices == 3 && cleared.numbers.kcal == 0.0, "{:?}", cleared);
        assert_eq!(entry(&pool, bowl.id).await.unwrap().choices, 3);
        // Nothing but a guess is ever cleared.
        let eggs = log(&pool, "u", "eggs", "2", "lunch", "today", None).await.unwrap().remove(0);
        assert_eq!(clear_guess(&pool, eggs.id).await.unwrap().numbers.kcal, eggs.numbers.kcal);
        // A made dish the table has by its name keeps its typical numbers, marked to check as
        // before, and so does a row that has every word said.
        let mut home = log(&pool, "u", "chili", "1 bowl", "dinner", "today", None).await.unwrap();
        home.extend(log(&pool, "u", "turkey sandwich", "1", "dinner", "today", None).await.unwrap());
        home.extend(log(&pool, "u", "edamame", "1 cup", "dinner", "today", None).await.unwrap());
        assert!(home.iter().all(|e| e.source == "guess" && e.numbers.kcal > 0.0 && guess_stands(e)), "{:?}", home);
        let before: Vec<f32> = home.iter().map(|e| e.numbers.kcal).collect();
        assert_eq!(crate::commands::kits::estimate_unsure(&pool, "local", &mut home).await, 0);
        assert!(home.iter().zip(&before).all(|(e, k)| e.source == "guess" && e.numbers.kcal == *k && !e.matched.is_empty()), "{:?}", home);
        let t = total(&entries(&pool, "u", &day, &day).await);
        let note = logged_note(&home, &t, &g, &day).unwrap();
        assert!(note.contains("I was not sure which food \"chili\", \"turkey sandwich\", \"edamame\" is in the table; check it in the food log.") && !note.contains("no numbers"), "{}", note);
        // The person's own numbers, logged with an amount the app cannot scale, stay theirs:
        // nothing takes them off, and no estimate is asked for in their place.
        let broth = log(&pool, "u", "bone broth", "1 cup", "lunch", "today", None).await.unwrap().remove(0);
        assert!(broth.source == "none" && wants_estimate(&broth), "{:?}", broth);
        update(&pool, broth.id, Change { kcal: Some(40.0), protein: Some(9.0), ..Default::default() }).await.unwrap();
        let mut mug = log(&pool, "u", "bone broth", "1 mug", "lunch", "today", None).await.unwrap();
        assert!(mug[0].source == "guess" && own_numbers(&mug[0]) && guess_stands(&mug[0]) && !wants_estimate(&mug[0]), "{:?}", mug[0]);
        assert_eq!(crate::commands::kits::estimate_unsure(&pool, "local", &mut mug).await, 0);
        assert!(mug[0].source == "guess" && mug[0].numbers.kcal == 40.0 && mug[0].matched == "your numbers for 1 cup", "{:?}", mug[0]);
    }

    /// How the table came by a row says whether the row stands for the whole of what was
    /// said. A part-match is another food more often than not (docs/BENCHMARKS.md 5c).
    #[test]
    fn how_the_table_came_by_a_row_says_whether_it_stands_for_the_whole_dish() {
        let how = |food: &str, amount: &str| lookup(food, amount).map(|f| f.how);
        assert_eq!(how("eggs", "2"), Some(How::Name));
        assert_eq!(how("grilled chicken breast", "6 oz"), Some(How::Name));
        assert_eq!(how("chili", "1 bowl"), Some(How::Typical));
        assert_eq!(how("turkey sandwich", "1"), Some(How::Typical));
        assert_eq!(how("turkey chili", "1 bowl"), Some(How::Kind));
        assert_eq!(how("edamame", "1 cup"), Some(How::Row));
        for part in ["fish and chips", "Applebee's fish and chips", "grilled salmon rice bowl", "chicken alfredo", "bacon cheeseburger", "Olive Garden Shrimp Alfredo"] {
            assert_eq!(how(part, "1"), Some(How::Part), "{part}");
        }
        assert_eq!(how("McDonald's Deluxe McCrispy", "1"), Some(How::Words));
        assert!(How::Name.whole() && How::Typical.whole() && How::Row.whole() && How::Kind.whole() && !How::Part.whole() && !How::Words.whole());
        // Sure is what it was: a common name with nothing beside it that changes the food.
        assert!(lookup("eggs", "2").unwrap().sure && !lookup("chili", "1 bowl").unwrap().sure && !lookup("fish and chips", "1").unwrap().sure);
    }

    /// KI-162: a dish that shares its name with products online is still estimated, and the
    /// products stay on offer until one is picked.
    #[tokio::test]
    async fn an_estimate_is_given_even_when_products_online_share_the_name() {
        let pool = pool().await;
        let g = Goals { kcal: Some(2500.0), carbs: Some(25.0), protein: None, fat: None, way: "keto".into(), net: true, online: true };
        let day = today().format("%Y-%m-%d").to_string();
        let mut bowl = log(&pool, "u", "grilled salmon rice bowl", "1", "lunch", "today", None).await.unwrap().remove(0);
        bowl.choices = 1;
        save(&pool, &bowl).await.unwrap();
        let bowl = entry(&pool, bowl.id).await.unwrap();
        assert!(bowl.source == "guess" && bowl.choices == 1 && wants_estimate(&bowl), "{:?}", bowl);
        let est = Numbers { kcal: 620.0, protein: 38.0, fat: 22.0, carbs: 70.0, fiber: 4.0 };
        let e = apply_estimate(&pool, bowl.id, &est, "salmon over white rice with vegetables", "Claude").await.unwrap();
        assert!(is_estimate(&e) && e.numbers.kcal == 620.0 && e.choices == 1 && !wants_estimate(&e), "{:?}", e);
        // The offer is kept with the entry, not only in what was returned.
        let kept = entry(&pool, bowl.id).await.unwrap();
        assert!(is_estimate(&kept) && kept.choices == 1, "{:?}", kept);
        let t = total(&entries(&pool, "u", &day, &day).await);
        let note = logged_note(&[e.clone()], &t, &g, &day).unwrap();
        assert!(note.contains("\"grilled salmon rice bowl\" is an estimate by Claude: salmon over white rice with vegetables. Change it in the food log if it is off. One product online also matches \"grilled salmon rice bowl\": tap it in the food log to use a label's numbers instead."), "{}", note);
        let said = logged_spoken(&[e.clone()], &t, &g, &day).unwrap();
        assert!(said.starts_with("Logged 1 grilled salmon rice bowl, 620 calories. grilled salmon rice bowl is an estimate by Claude.") && !said.contains("pick a product"), "{}", said);
        // Numbers of the person's own end the offer: the estimate was looked at and replaced.
        let own = update(&pool, bowl.id, Change { kcal: Some(700.0), ..Default::default() }).await.unwrap();
        assert!(!is_estimate(&own) && !entry_tags(&own).iter().any(|t| t.starts_with("pick:")), "{:?}", entry_tags(&own));
        // Something with no products online is asked about as before, and a sure food never is.
        let hash = log(&pool, "u", "smoked brisket hash skillet", "1", "lunch", "today", None).await.unwrap().remove(0);
        let eggs = log(&pool, "u", "eggs", "2", "lunch", "today", None).await.unwrap().remove(0);
        assert!(wants_estimate(&hash) && !wants_estimate(&eggs), "{:?} {:?}", hash, eggs);
    }

    /// The real thing, once: `set -a; . ~/.local/share/zynkbot/.env; set +a` first.
    #[tokio::test]
    #[ignore]
    async fn live_estimate_of_what_the_table_is_unsure_of() {
        let pool = pool().await;
        let mut logged = Vec::new();
        for (food, amount) in [("Applebee's fish and chips", "1"), ("chicken alfredo", "1 plate"), ("eggs", "2")] {
            logged.extend(log(&pool, "u", food, amount, "dinner", "today", None).await.unwrap());
        }
        for e in &logged { println!("LIVE before: {} | {} | {} kcal | {}", e.food, e.source, e.numbers.kcal, e.matched); }
        let t = std::time::Instant::now();
        let n = crate::commands::kits::estimate_unsure(&pool, &std::env::var("LIVE_BACKEND").unwrap_or("anthropic".into()), &mut logged).await;
        println!("LIVE estimated {} in {:.1} s", n, t.elapsed().as_secs_f32());
        for e in &logged { println!("LIVE after: {} | {} | {} kcal | {}", e.food, e.source, e.numbers.kcal, e.matched); }
        let g = Goals { kcal: Some(2500.0), carbs: Some(35.0), protein: None, fat: None, way: "keto".into(), net: true, online: false };
        let day = today().format("%Y-%m-%d").to_string();
        let tot = total(&entries(&pool, "u", &day, &day).await);
        println!("LIVE note: {}", logged_note(&logged, &tot, &g, &day).unwrap_or_default());
        println!("LIVE said: {}", logged_spoken(&logged, &tot, &g, &day).unwrap_or_default());
    }

    #[tokio::test]
    async fn a_product_picked_from_a_lookup_is_kept_for_the_food() {
        let pool = pool().await;
        let day = today().format("%Y-%m-%d").to_string();
        // Off unless ticked; with it off the log asks nobody (this test would hang on a network call).
        assert!(!online_allowed(&crate::kits::answers(&pool, "diet").await));
        let first = log(&pool, "u", "hormel chili", "", "lunch", "today", None).await.unwrap().remove(0);
        assert!(crate::diet_online::wanted_for(&first), "{:?}", first);
        let p = crate::diet_online::Product { code: "0037600223188".into(), name: "Hormel Chili with Beans".into(), brand: "Hormel".into(), serving: "1 serving (247 g)".into(), serving_g: 247.0,
            per100: Numbers { kcal: 109.31, protein: 6.07, fat: 4.05, carbs: 12.55, fiber: 2.83 } };
        let e = apply_product(&pool, first.id, &p).await.unwrap();
        assert_eq!((e.source.as_str(), e.matched.as_str(), e.grams, e.numbers.kcal, e.numbers.fiber), ("online", "Open Food Facts: Hormel Chili with Beans", 247.0, 270.0, 7.0));
        // The next time, by the serving and by weight, with nobody asked; the kept row is no log entry.
        let two = log(&pool, "u", "Hormel chili", "2", "dinner", "today", None).await.unwrap().remove(0);
        assert_eq!((two.source.as_str(), two.grams, two.numbers.kcal, two.matched.as_str()), ("online", 494.0, 540.0, "Open Food Facts: Hormel Chili with Beans"));
        let oz = log(&pool, "u", "hormel chili", "6 oz", "dinner", "today", None).await.unwrap().remove(0);
        assert_eq!(oz.numbers.kcal, 186.0);
        assert_eq!(entries(&pool, "u", &day, &day).await.len(), 3);
        // Another amount on the entry is worked out from the product again.
        let half = update(&pool, e.id, Change { amount: Some("half".into()), ..Default::default() }).await.unwrap();
        assert_eq!((half.grams, half.numbers.kcal, half.source.as_str()), (123.5, 135.0, "online"));
        let note = logged_note(&[two.clone()], &total(&[two]), &goals_from(&serde_json::Map::new()), &day).unwrap();
        assert!(note.contains("\"Hormel chili\" was looked up online and counted as Hormel Chili with Beans. If that is not what you ate, pick another in the food log."), "{}", note);
        // A product scanned by its barcode is logged under the package's own name.
        let scanned = log_product(&pool, "u", &p, "2", "", "today").await.unwrap();
        assert_eq!((scanned.food.as_str(), scanned.grams, scanned.numbers.kcal, scanned.source.as_str()), ("Hormel Chili with Beans", 494.0, 540.0, "online"));
        assert_eq!(entries(&pool, "u", &day, &day).await.len(), 4);
        // Numbers typed by hand take the product's place; forgetting goes back to the table.
        update(&pool, e.id, Change { kcal: Some(300.0), ..Default::default() }).await.unwrap();
        assert!(own_foods(&pool, "u").await.iter().filter(|o| o.key == food_key("hormel chili")).all(|o| o.label.is_empty()));
        assert!(forget_own(&pool, "u", "hormel chili").await.unwrap());
        let mut on = serde_json::Map::new(); on.insert("online".into(), "yes".into());
        assert!(online_allowed(&on) && goals_from(&on).online && !goals_from(&serde_json::Map::new()).online);
    }

    #[tokio::test]
    async fn forgetting_on_an_entry_puts_it_back_and_weight_and_the_file_keep_to_themselves() {
        let pool = pool().await;
        let day = today().format("%Y-%m-%d").to_string();
        // Matt's steps 6 and 7 (2026-12-06): numbers typed for broccoli, logged again with
        // them, then "Forget my numbers for this food" on that entry.
        let first = log(&pool, "u", "broccoli", "1 cup", "lunch", "today", None).await.unwrap().remove(0);
        let table_kcal = first.numbers.kcal;
        update(&pool, first.id, Change { carbs: Some(3.0), fiber: Some(0.0), ..Default::default() }).await.unwrap();
        let again = log(&pool, "u", "broccoli", "1 cup", "dinner", "today", None).await.unwrap().remove(0);
        assert_eq!((again.source.as_str(), again.numbers.carbs), ("stated", 3.0));
        let back = forget_own_on_entry(&pool, "u", again.id).await.unwrap();
        assert_eq!((back.source.as_str(), back.numbers.kcal, back.meal.as_str(), back.id), ("table", table_kcal, "dinner", again.id));
        assert!(back.numbers.carbs > 3.0, "the table's carbs again: {}", back.numbers.carbs);
        assert!(own_foods(&pool, "u").await.is_empty());
        assert_eq!(entries(&pool, "u", &day, &day).await.iter().find(|e| e.id == again.id).unwrap().source, "table");

        // Weight: one a day, the newer in place of the older, never counted as food.
        assert!(set_weight(&pool, "u", "today", 3.0, "lb").await.is_err());
        set_weight(&pool, "u", "today", 183.44, "lb").await.unwrap();
        let w = set_weight(&pool, "u", "today", 182.0, "lb").await.unwrap();
        set_weight(&pool, "u", "yesterday", 83.0, "kg").await.unwrap();
        let all = weights(&pool, "u").await;
        assert_eq!(all.iter().map(|w| (w.value, w.unit.as_str())).collect::<Vec<_>>(), vec![(83.0, "kg"), (182.0, "lb")]);
        assert_eq!(entries(&pool, "u", "0000-00-00", &day).await.len(), 2, "weights are not food entries");
        assert!(update(&pool, w.id, Change::default()).await.is_err() && delete_weight(&pool, "other", w.id).await.is_err());

        // The file: a header, a row an entry, the weights after them, and no formula let through.
        let mut es = entries(&pool, "u", "0000-00-00", &day).await;
        es[0].food = "=SUM(A1), \"x\"".into();
        let text = csv(&es, &all);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "Date,Meal,Food,Amount,Grams,Calories,Carbs (g),Fiber (g),Net carbs (g),Protein (g),Fat (g),Numbers from");
        assert!(lines[1].starts_with(&format!("{},lunch,\"'=SUM(A1), \"\"x\"\"\",1 cup,", day)), "{}", lines[1]);
        assert!(lines[2].ends_with(",USDA food table") && lines[4] == "Date,Weight,Unit" && lines[6] == format!("{},182,lb", day), "{}", text);
        delete_weight(&pool, "u", w.id).await.unwrap();
        assert_eq!(weights(&pool, "u").await.len(), 1);
    }

    #[test]
    fn said_aloud_is_short_and_someone_elses_food_is_told_from_talk() {
        let g = Goals { kcal: Some(2500.0), carbs: Some(35.0), protein: None, fat: None, way: "keto".into(), net: true, online: true };
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap().and_hms_opt(12, 30, 0).unwrap();
        let eggs = build_entry("eggs", "2", "lunch", "", None, now);
        let mut broth = build_entry("bone broth", "1 cup", "lunch", "", None, now);
        broth.source = "none".into(); broth.numbers = Numbers::zero(); broth.choices = 7;
        let t = Numbers { kcal: 1600.0, protein: 98.6, fat: 87.5, carbs: 107.7, fiber: 16.5 };
        let said = logged_spoken(&[eggs.clone(), broth.clone()], &t, &g, "2026-12-06").unwrap();
        assert_eq!(said, format!("Logged 2 eggs and 1 cup bone broth, {} calories. I did not pick a product for bone broth. Choose one in the food log. Today so far: 1,600 of 2,500 calories and 91 of 35 grams of net carbs.", whole(eggs.numbers.kcal)));
        assert!(!said.contains('(') && !said.contains("kcal"));
        // The written note says how many products there are to choose from.
        let note = logged_note(&[broth.clone()], &t, &g, "2026-12-06").unwrap();
        assert!(note.contains("Several products online match for \"bone broth\": tap it in the food log to choose.") && !note.contains("Add the numbers"), "{}", note);
        assert!(entry_tags(&broth).contains(&"pick:7".to_string()) && entry_from_row(1, Some("bone broth".into()), &entry_tags(&broth)).choices == 7);
        // A made dish is not a product to pick: its numbers are not known, said so, with the
        // two ways to get them (Matt, 2026-12-09: "I did not pick a product for the cabbage rolls").
        let mut rolls = build_entry("stuffed cabbage rolls", "2", "dinner", "", None, now);
        rolls.source = "none".into(); rolls.numbers = Numbers::zero(); rolls.choices = 5;
        let said = logged_spoken(&[rolls.clone()], &t, &g, "2026-12-06").unwrap();
        assert!(said.starts_with("Logged 2 stuffed cabbage rolls with no numbers. Tap it in the food log to fill them in.") && !said.contains("pick") && !said.contains("rolls, 0 calories"), "{}", said);
        let note = logged_note(&[rolls.clone()], &t, &g, "2026-12-06").unwrap();
        assert!(note.starts_with("Logged 2 stuffed cabbage rolls with no numbers. Tap it in the food log to fill them in.") && !note.contains("products online"), "{}", note);
        assert!(names_dish("Stuffed cabbage rolls") && names_dish("turkey sandwich") && !names_dish("bone broth") && !names_dish("eggs"));
        assert_eq!(changed_spoken(&[eggs.clone()]).unwrap(), format!("eggs is now 2, {} calories.", whole(eggs.numbers.kcal)));

        assert!(someone_elses_food("my son ate three hot dogs") && someone_elses_food("She had a salad for lunch."));
        for no in ["she had a great time", "my son had a fever", "I had three hot dogs", "my wife and I had pizza", "the president has resigned", "they got married"] {
            assert!(!someone_elses_food(no), "{}", no);
        }
    }

    #[tokio::test]
    async fn a_favorite_outlives_its_entry_and_logs_again_as_it_was() {
        let pool = pool().await;
        let day = today().format("%Y-%m-%d").to_string();
        let e = log(&pool, "u", "eggs", "2", "snack", "today", None).await.unwrap().remove(0);
        // His numbers, so the copy can be told from what the table would say.
        let e = update(&pool, e.id, Change { kcal: Some(111.0), carbs: Some(4.0), ..Default::default() }).await.unwrap();
        let kept = keep_favorite(&pool, "u", e.id).await.unwrap();
        assert_eq!((kept.food.as_str(), kept.amount.as_str(), kept.numbers.kcal), ("eggs", "2", 111.0));
        // Kept twice is kept once; it is not an entry of the log, and it is not an "own" correction row.
        keep_favorite(&pool, "u", e.id).await.unwrap();
        let mine = favorites(&pool, "u").await;
        assert_eq!(mine.len(), 1);
        assert_eq!(entries(&pool, "u", &day, &day).await.len(), 1);
        assert!(delete(&pool, mine[0].id).await.is_err() && update(&pool, mine[0].id, Change::default()).await.is_err());
        // The entry goes, the kept food stays, and logging it again is a copy under the meal asked for.
        delete(&pool, e.id).await.unwrap();
        assert!(entries(&pool, "u", &day, &day).await.is_empty());
        let again = log_favorite(&pool, "u", mine[0].id, "breakfast", "").await.unwrap();
        assert_eq!((again.meal.as_str(), again.day.as_str(), again.numbers.kcal, again.numbers.carbs, again.source.as_str()), ("breakfast", day.as_str(), 111.0, 4.0, "stated"));
        assert_eq!(entries(&pool, "u", &day, &day).await.len(), 1);
        // An entry moves to another meal; nobody else's food can be logged or forgotten.
        let moved = update(&pool, again.id, Change { meal: Some("dinner".into()), ..Default::default() }).await.unwrap();
        assert_eq!((moved.meal.as_str(), moved.numbers.kcal), ("dinner", 111.0));
        assert!(log_favorite(&pool, "someone else", mine[0].id, "", "").await.is_err());
        assert!(forget_favorite(&pool, "someone else", mine[0].id).await.is_err());
        forget_favorite(&pool, "u", mine[0].id).await.unwrap();
        assert!(favorites(&pool, "u").await.is_empty());
        assert_eq!(entries(&pool, "u", &day, &day).await.len(), 1);
    }

    #[tokio::test]
    async fn the_log_is_written_read_changed_and_removed() {
        let pool = pool().await;
        let day = today().format("%Y-%m-%d").to_string();
        let yesterday = (today() - chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
        // A reply's lines, as chat.rs hands them over, with the message they answer.
        let line = |fields: &[&str]| crate::kits::KitAction { kit: "diet".into(), verb: "log".into(), fields: fields.iter().map(|s| s.to_string()).collect() };
        let msg = "I had two eggs and coffee with heavy cream for breakfast, and a ribeye yesterday";
        let applied = crate::kits::apply_actions(&pool, "u", &[
            line(&["two eggs", "2", "breakfast", "today"]),
            line(&["coffee with heavy cream", "1 cup", "breakfast", "today"]),
            line(&["ribeye steak", "8 oz", "dinner", "yesterday", "900 kcal, 0 g carbs"]),   // numbers the user never gave
            line(&["turkey sandwich", "1", "lunch", "today"]),                                // the example, copied
        ], Some(msg)).await;
        assert_eq!(applied.logged.iter().map(|e| e.food.as_str()).collect::<Vec<_>>(), vec!["eggs", "coffee", "heavy cream", "ribeye steak"], "{:?}", applied.log);
        assert_eq!(applied.refused, 1);
        let steak = &applied.logged[3];
        assert_eq!((steak.source.as_str(), steak.day.as_str()), ("table", yesterday.as_str()), "invented numbers are not the user's");
        assert!((steak.grams - 226.8).abs() < 1.0 && steak.numbers.kcal > 400.0 && steak.numbers.kcal < 800.0);

        let todays = entries(&pool, "u", &day, &day).await;
        assert_eq!(todays.len(), 3);
        assert!(todays.iter().all(|e| e.meal == "breakfast" && e.source == "table"));
        assert!((todays[0].grams - 100.0).abs() < 1.0, "two eggs: {}", todays[0].grams);
        assert_eq!(entries(&pool, "u", &yesterday, &day).await.len(), 4);
        // The rows are memories of the diet namespace, with words a person can read.
        let (ns, content): (String, String) = sqlx::query_as("SELECT namespace, content FROM memories WHERE id = ?").bind(todays[0].id).fetch_one(&pool).await.unwrap();
        assert_eq!(ns, "diet");
        assert!(content.starts_with("Ate two eggs (breakfast, ") && content.contains(" kcal, "), "{}", content);

        // A question logs nothing, whatever the model wrote.
        let asked = crate::kits::apply_actions(&pool, "u", &[line(&["eggs", "2", "breakfast", "today"])], Some("how am I doing today?")).await;
        assert!(asked.logged.is_empty() && asked.refused == 1);
        assert_eq!(entries(&pool, "u", &day, &day).await.len(), 3);

        // The window: a new amount is worked out again, numbers typed win, and an entry goes.
        let eggs = update(&pool, todays[0].id, Change { amount: Some("3".into()), ..Default::default() }).await.unwrap();
        assert!((eggs.grams - 150.0).abs() < 1.0 && eggs.source == "table");
        let typed = update(&pool, todays[1].id, Change { kcal: Some(5.0), carbs: Some(1.0), ..Default::default() }).await.unwrap();
        assert_eq!((typed.source.as_str(), typed.matched.as_str(), typed.numbers.kcal), ("stated", "your numbers", 5.0));
        // His own numbers follow a new amount: two slices made one slice is half.
        let bread = log(&pool, "u", "keto bread", "2 slices", "lunch", "today", None).await.unwrap().remove(0);
        update(&pool, bread.id, Change { kcal: Some(220.0), carbs: Some(2.0), fiber: Some(0.0), ..Default::default() }).await.unwrap();
        let one = update(&pool, bread.id, Change { amount: Some("1 slice".into()), ..Default::default() }).await.unwrap();
        assert_eq!((one.numbers.kcal, one.numbers.carbs, one.source.as_str(), one.amount.as_str()), (110.0, 1.0, "stated", "1 slice"));
        assert_eq!(update(&pool, bread.id, Change { amount: Some("3 slices".into()), ..Default::default() }).await.unwrap().numbers.kcal, 330.0);
        delete(&pool, bread.id).await.unwrap();
        forget_own(&pool, "u", "keto bread").await.unwrap();
        delete(&pool, todays[2].id).await.unwrap();
        assert!(remove_by_name(&pool, "u", "ribeye", "yesterday").await.unwrap());
        assert!(!remove_by_name(&pool, "u", "ribeye", "yesterday").await.unwrap());
        let left = entries(&pool, "u", &yesterday, &day).await;
        assert_eq!(left.iter().map(|e| e.food.as_str()).collect::<Vec<_>>(), vec!["eggs", "coffee"]);
        assert!(day_note(&left, &Goals::default()).starts_with("Today so far: "));
        assert!(day_note(&[], &Goals::default()).starts_with("Nothing is in your food log"));

        // A calorie count put right in words changes the entry and adds nothing (KI-143).
        let chili = log(&pool, "u", "chili, no beans", "2 bowls", "dinner", "today", Some(Numbers { kcal: 1200.0, protein: 80.0, fat: 60.0, carbs: 40.0, fiber: 10.0 })).await.unwrap().remove(0);
        let before = entries(&pool, "u", &day, &day).await.len();
        let fix = kcal_fix("It was 600, not 1200.").unwrap();
        let (fixed, was) = apply_kcal_fix(&pool, "u", &fix).await.unwrap().unwrap();
        assert_eq!((fixed.id, was, fixed.numbers.kcal, fixed.numbers.protein, fixed.source.as_str()), (chili.id, 1200.0, 600.0, 40.0, "stated"));
        assert_eq!(entries(&pool, "u", &day, &day).await.len(), before);
        let text = kcal_fix_text(&fixed, was, &total(&entries(&pool, "u", &day, &day).await), &Goals::default(), &day, false);
        assert!(text.starts_with("Changed in the food log: chili, no beans is 600 kcal, not 1,200. Nothing was added. Today so far: ") && text.ends_with("Your number is kept for the next time you log chili, no beans."), "{text}");
        // By name, and the number is used the next time the food is logged.
        let (again, was) = apply_kcal_fix(&pool, "u", &kcal_fix("change the chili to 500 calories").unwrap()).await.unwrap().unwrap();
        assert_eq!((again.id, was, again.numbers.kcal), (chili.id, 600.0, 500.0));
        let next = log(&pool, "u", "chili, no beans", "2 bowls", "lunch", "today", None).await.unwrap().remove(0);
        assert_eq!((next.numbers.kcal, next.source.as_str()), (500.0, "stated"));
        delete(&pool, next.id).await.unwrap();
        // Nothing in the log says 900, and there is no lasagna: nothing is changed, and it is said.
        assert!(apply_kcal_fix(&pool, "u", &kcal_fix("it was 300, not 900").unwrap()).await.unwrap().is_none());
        assert!(apply_kcal_fix(&pool, "u", &kcal_fix("the lasagna was 700 calories, not 900").unwrap()).await.unwrap().is_none());
        assert!(kcal_fix_missed(&kcal_fix("it was 300, not 900").unwrap()).starts_with("Nothing in your food log for today or yesterday says 900 calories"));
        delete(&pool, chili.id).await.unwrap();
        forget_own(&pool, "u", "chili, no beans").await.unwrap();

        // A correction is kept (Matt, 2026-12-06). Numbers typed for a cup of broccoli are used the
        // next time, by weight: two cups is twice them. A food picked by hand is that food from then on.
        let b = log(&pool, "u", "steamed broccoli", "1 cup", "dinner", "today", None).await.unwrap().remove(0);
        update(&pool, b.id, Change { carbs: Some(3.0), fiber: Some(0.0), ..Default::default() }).await.unwrap();
        let again = log(&pool, "u", "steamed broccoli", "2 cups", "dinner", "today", None).await.unwrap().remove(0);
        assert_eq!((again.source.as_str(), again.matched.as_str(), again.numbers.carbs, again.numbers.fiber, again.numbers.kcal), ("stated", "your numbers", 6.0, 0.0, 110.0), "{:?}", again);
        let broth = log(&pool, "u", "bone broth", "1 cup", "lunch", "today", None).await.unwrap().remove(0);
        assert_eq!(broth.source, "none");
        update(&pool, broth.id, Change { kcal: Some(40.0), protein: Some(9.0), ..Default::default() }).await.unwrap();
        let broth2 = log(&pool, "u", "Bone broth", "2 cups", "lunch", "today", None).await.unwrap().remove(0);
        assert_eq!((broth2.source.as_str(), broth2.numbers.kcal, broth2.numbers.protein), ("stated", 80.0, 18.0));
        let mug = log(&pool, "u", "bone broth", "1 mug", "lunch", "today", None).await.unwrap().remove(0);
        assert_eq!((mug.source.as_str(), mug.matched.as_str(), mug.numbers.kcal), ("guess", "your numbers for 1 cup", 40.0));
        let own = own_foods(&pool, "u").await;
        assert_eq!(own.iter().map(|o| o.key.as_str()).collect::<Vec<_>>(), vec!["coffee", "broccoli steamed", "bone broth"]);
        // The kept corrections are not log entries, and "forget my numbers" goes back to the table.
        assert!(entries(&pool, "u", &day, &day).await.iter().all(|e| !e.food.is_empty() && !e.day.is_empty()));
        assert!(forget_own(&pool, "u", "steamed broccoli").await.unwrap());
        let table = log(&pool, "u", "steamed broccoli", "1 cup", "dinner", "today", None).await.unwrap().remove(0);
        assert_eq!((table.source.as_str(), table.numbers.carbs), ("table", 11.2));

        // By voice: a new amount, and an entry taken out; never for a sentence about a list.
        let act = |verb: &str, fields: &[&str]| crate::kits::KitAction { kit: "diet".into(), verb: verb.into(), fields: fields.iter().map(|s| s.to_string()).collect() };
        // The model's `log` line under "no, the stew is only 600" puts the entry right and logs nothing (KI-143);
        // "I had another stew, 600 calories" is a second entry.
        let stew = log(&pool, "u", "beef stew", "1 bowl", "dinner", "today", Some(Numbers { kcal: 1200.0, protein: 60.0, fat: 60.0, carbs: 40.0, fiber: 0.0 })).await.unwrap().remove(0);
        let count = |es: &[Entry]| es.iter().filter(|e| e.food == "beef stew").count();
        let r = crate::kits::apply_actions(&pool, "u", &[act("log", &["beef stew", "1 bowl", "dinner", "today", "600 kcal"])], Some("no, the stew is only 600")).await;
        let today_s = today().format("%Y-%m-%d").to_string();
        let now = entries(&pool, "u", &today_s, &today_s).await;
        assert_eq!((r.logged.len(), r.changed.len(), count(&now), now.iter().find(|e| e.id == stew.id).unwrap().numbers.kcal), (0, 1, 1, 600.0), "{:?}", r.log);
        let r = crate::kits::apply_actions(&pool, "u", &[act("log", &["beef stew", "1 bowl", "dinner", "today", "700 kcal"])], Some("I had another bowl of stew, 700 calories")).await;
        assert_eq!((r.logged.len(), r.changed.len()), (1, 0), "{:?}", r.log);
        // Matt's dinner of 2026-12-07: "The bowl of chili is about 600 calories and I'm also having a
        // cup of yogurt". Whatever line the model writes for the chili (a change with calories, a
        // second log, a change with nothing), the chili is put right and only the yogurt is logged.
        let said = "The bowl of chili is about 600 calories and I'm also having a cup of yogurt that has 2 grams of carbs.";
        for line in [act("change", &["chili", "600 kcal"]), act("log", &["chili", "1 bowl", "dinner", "today", "600 kcal"]), act("log", &["bowl of chili", "1", "dinner"]), act("change", &["chili"])] {
            let chili = log(&pool, "u", "chili, no beans", "1 large bowl", "dinner", "today", None).await.unwrap().remove(0);
            assert!(chili.numbers.kcal > 600.0 && chili.source == "guess", "a large bowl of chili without beans is about 640 kcal and a guess: {:?}", chili);
            let r = crate::kits::apply_actions(&pool, "u", &[line.clone(), act("log", &["yogurt", "1 cup", "dinner", "today"])], Some(said)).await;
            let now = entries(&pool, "u", &day, &day).await;
            assert_eq!((r.logged.iter().map(|e| e.food.as_str()).collect::<Vec<_>>(), r.changed.len(), now.iter().filter(|e| e.food.contains("chili")).count(), now.iter().find(|e| e.id == chili.id).unwrap().numbers.kcal),
                (vec!["yogurt"], 1, 1, 600.0), "{:?}: {:?}", line.fields, r.log);
            for e in now.iter().filter(|e| e.food.contains("chili") || e.food == "yogurt") { delete(&pool, e.id).await.unwrap(); }
            forget_own(&pool, "u", "chili, no beans").await.unwrap();
        }
        for e in entries(&pool, "u", &today_s, &today_s).await.into_iter().filter(|e| e.food == "beef stew") { delete(&pool, e.id).await.unwrap(); }
        forget_own(&pool, "u", "beef stew").await.unwrap();
        let r = crate::kits::apply_actions(&pool, "u", &[act("change", &["eggs", "2", "today"])], Some("make that two eggs, not three")).await;
        assert_eq!(r.changed.len(), 1, "{:?}", r.log);
        assert!((r.changed[0].grams - 100.0).abs() < 1.0);
        assert!(changed_note(&r.changed, &Goals::default()).unwrap().starts_with("Changed in the food log: eggs is now 2 ("));
        let r = crate::kits::apply_actions(&pool, "u", &[act("remove", &["eggs"])], Some("we're out of eggs")).await;
        assert!(r.unlogged.is_empty() && r.refused == 1, "{:?}", r.log);
        let r = crate::kits::apply_actions(&pool, "u", &[act("remove", &["eggs", "today"])], Some("I didn't have the eggs after all")).await;
        assert_eq!(r.unlogged, vec!["eggs".to_string()], "{:?}", r.log);
        let r = crate::kits::apply_actions(&pool, "u", &[act("remove", &["toast"])], Some("take the toast out of my food log")).await;
        assert_eq!(r.not_in_log, vec!["toast".to_string()]);
        // Calories put right in words (KI-143).
        let fix = |m: &str| kcal_fix(m).map(|f| (f.kcal, f.not, f.food, f.yesterday, f.outright));
        assert_eq!(fix("It was 600, not 1200."), Some((600.0, Some(1200.0), String::new(), false, true)));
        assert_eq!(fix("No, it was 600 calories, not 1,200"), Some((600.0, Some(1200.0), String::new(), false, true)));
        assert_eq!(fix("the chili was only 600 calories not 1200"), Some((600.0, Some(1200.0), "chili".into(), false, true)));
        assert_eq!(fix("not 1200, it was 600"), Some((600.0, Some(1200.0), String::new(), false, true)));
        assert_eq!(fix("Change the turkey sandwich I had yesterday to 400 calories"), Some((400.0, None, "turkey sandwich".into(), true, true)));
        assert_eq!(fix("change the calories for the turkey sandwich to 400"), Some((400.0, None, "turkey sandwich".into(), false, true)));
        assert_eq!(fix("the chili should be 600 calories"), Some((600.0, None, "chili".into(), false, false)));
        // Not corrections of an entry's calories.
        for m in ["I had a 600 calorie chili", "change the eggs to 3", "it was 600 calories", "how many calories was the chili?", "it was half a cup, not a cup",
                  "today was 1800 calories, not 2000", "I had 2 eggs and 3 strips of bacon", "make my calorie goal 1800 calories", "remind me at 600, not 1200"] {
            assert_eq!(kcal_fix(m), None, "{m}");
        }
        assert!(said_to_change("actually it was half a cup of hash browns", "hash browns") && !said_to_change("take bread off the list", "bread") && !said_to_change("I need more eggs", "eggs") && !said_to_change("I’m out of eggs", "eggs"));
    }

    #[test]
    fn a_made_dish_is_the_dish_or_is_not_found() {
        let k = |food: &str, amount: &str| lookup(food, amount).map(|f| (f.numbers.kcal.round() as i32, f.sure));
        let near = |got: Option<(i32, bool)>, want: i32| got.map_or(false, |(v, sure)| !sure && (v - want).abs() <= want / 12);
        // Matt, 2026-12-08: a turkey sandwich was 4 oz of roast turkey, 180 kcal and no carbs.
        let t = lookup("turkey sandwich", "1").unwrap();
        assert!(t.matched.contains("sandwich") && t.numbers.carbs > 20.0 && !t.sure && (t.numbers.kcal - 270.0).abs() < 15.0, "{:?}", t);
        assert!(near(k("ham sandwich", ""), 278) && near(k("grilled cheese sandwich", ""), 417) && near(k("egg salad sandwich", "1"), 417) && near(k("peanut butter and jelly sandwich", ""), 417), "a sandwich with no row of its own is a typical sandwich, marked unsure");
        assert!(lookup("ice cream sandwich", "1").unwrap().matched.starts_with("Ice cream sandwich"));
        // A bowl of chili is a cup and a half; a large one half as much again (he said about 600).
        assert!(near(k("chili", "1 bowl"), 388) && near(k("chili, no beans", "1 large bowl"), 637) && near(k("chili", "1 cup"), 259) && near(k("turkey chili", "1 bowl"), 388), "{:?} {:?}", k("chili, no beans", "1 large bowl"), k("chili", "1 cup"));
        assert!(near(k("beef stew", "1 bowl"), 356) && near(k("chicken noodle soup", "1 bowl"), 150) && near(k("soup", "1 bowl"), 180) && near(k("lasagna", "1 piece"), 518) && near(k("spaghetti and meatballs", ""), 680));
        // An ingredient is never taken for the dish: with no row for it, it is not found.
        for dish in ["chicken salad", "caesar salad", "cobb salad", "tuna casserole", "chicken curry", "turkey wrap"] { assert!(lookup(dish, "1").is_none(), "{dish}: {:?}", lookup(dish, "1")); }
        assert_eq!(k("salad", "1").map(|x| x.0), Some(16));
        // Plain foods are as they were.
        assert_eq!((k("eggs", "2"), k("turkey", "4 oz").map(|x| x.1), k("grilled chicken breast", "1").map(|x| x.1)), (Some((155, true)), Some(true), Some(true)));
        // Sizes: by the bowl, glass, slice or serving; an egg is not made larger.
        assert_eq!((split_amount("a large bowl of chili"), split_amount("1 large egg")), (("a large bowl".into(), "chili".into()), ("1".into(), "large egg".into())));
        assert_eq!((parse_amount("1 large bowl").size, parse_amount("a small glass").size, parse_amount("2 cups").size), (1.5, 0.7, 1.0));
        assert_eq!(lookup("egg", "1 large").map(|f| f.grams), Some(50.0));
        // Stuffed into a thing is not the thing, and a cabbage roll is not a bread roll.
        assert!(lookup("stuffed cabbage rolls", "2").is_none() && lookup("cabbage rolls", "").is_none() && lookup("stuffed mushrooms", "2").is_none() && lookup("lobster roll", "").is_none());
        assert!(lookup("dinner roll", "1").is_some() && lookup("egg roll", "1").is_some() && lookup("rolls", "2").is_some() && lookup("stuffed olives", "5").is_some());
        assert!((lookup("pizza", "1 large slice").unwrap().grams - 160.5).abs() < 1.0 && (lookup("rice", "1 large cup").unwrap().grams - 158.0).abs() < 1.0);
    }

    #[test]
    fn a_correction_in_part_of_a_message_is_found() {
        let said = "The bowl of chili is about 600 calories and I'm also having a cup of yogurt that has 2 grams of carbs.";
        assert_eq!(clauses(said), vec!["The bowl of chili is about 600 calories", "I'm also having a cup of yogurt that has 2 grams of carbs"]);
        assert_eq!(clauses("I had mac and cheese and a salad, 1,200 calories."), vec!["I had mac and cheese", "a salad", "1200 calories"]);
        assert_eq!(clause_fix(said, "chili, no beans").map(|f| (f.kcal, f.food)), Some((600.0, "chili".into())));
        assert_eq!(clause_fix(said, "bowl of chili").map(|f| f.kcal), Some(600.0));
        assert!(clause_fix(said, "yogurt").is_none() && clause_fix("I had another bowl of chili, about 600 calories", "chili").is_none() && clause_fix("mac and cheese was 400 calories", "cheese").is_none());
        assert!(!says_more_eaten_of(said, "chili") && says_more_eaten_of(said, "yogurt") && says_more_eaten_of("I had another bowl of stew, 700 calories", "beef stew") && !says_more_eaten_of("no, the stew is only 600", "beef stew"));
        let log = vec!["chili, no beans".to_string(), "keto bread".to_string(), "butter".to_string()];
        let line = |verb: &str, food: &str| crate::kits::KitAction { kit: "diet".into(), verb: verb.into(), fields: vec![food.into()] };
        assert_eq!(missed_kcal_fixes(said, &log, &[line("log", "1 cup yogurt")]), vec![("chili, no beans".to_string(), 600.0)]);
        assert!(missed_kcal_fixes(said, &log, &[line("change", "chili"), line("log", "yogurt")]).is_empty(), "the reply has a line about the chili: that line is put right in kits.rs");
        assert!(missed_kcal_fixes("The chili was 600 calories.", &log, &[]).is_empty() && missed_kcal_fixes("I had a cup of yogurt and the butter was fine", &log, &[]).is_empty());
        // The same shape with another dish, from an empty day.
        let stew = "The beef stew is about 450 calories and I'm also having an apple.";
        assert_eq!(clause_fix(stew, "beef stew").map(|f| f.kcal), Some(450.0));
        assert!(clause_fix(stew, "apple").is_none() && says_more_eaten_of(stew, "apple") && !says_more_eaten_of(stew, "beef stew"));
        assert_eq!(missed_kcal_fixes(stew, &["beef stew".to_string()], &[line("log", "1 apple")]), vec![("beef stew".to_string(), 450.0)]);
    }

    #[test]
    fn slices_of_a_product_are_not_servings_unless_the_package_says_so() {
        use crate::diet_online::grams_of_product as g;
        // Matt's keto bread: no serving in the entry, "2 slices" was 200 g.
        assert_eq!(g(0.0, "", "keto bread", "2 slices"), 58.0);
        assert_eq!((g(28.0, "1 slice (28 g)", "keto bread", "2 slices"), g(56.0, "2 slices (56 g)", "keto bread", "2 slices"), g(56.0, "2 Slices", "keto bread", "1 slice")), (56.0, 56.0, 28.0));
        assert_eq!((g(100.0, "100 g", "keto bread", "2 slices"), g(0.0, "", "zzz loaf", "2 slices")), (58.0, 60.0));
        // By weight, by the serving and by the cup it is as it was.
        assert_eq!((g(247.0, "1 serving (247 g)", "chili", "2"), g(0.0, "", "chili", ""), g(170.0, "1 container", "yogurt", "a cup"), g(30.0, "", "x", "6 oz").round()), (494.0, 100.0, 170.0, 170.0));
    }

    #[test]
    fn an_estimate_is_read_only_when_it_can_be_right() {
        let (n, basis) = read_estimate("Here you go:\n```json\n{\"kcal\": 294, \"protein_g\": 19.2, \"fat_g\": 17, \"carbs_g\": \"13\", \"fiber_g\": 0.8, \"basis\": \"One thick slice, beef with a ketchup glaze.\"}\n```").unwrap();
        assert_eq!((n.kcal, n.protein, n.fat, n.carbs, n.fiber), (294.0, 19.2, 17.0, 13.0, 0.8));
        assert_eq!(basis, "One thick slice, beef with a ketchup glaze");
        // A glass of wine: the calories are more than the three add up to, and that is right.
        assert!(read_estimate("{\"kcal\": 125, \"protein_g\": 0.1, \"fat_g\": 0, \"carbs_g\": 4, \"fiber_g\": 0, \"basis\": \"5 oz red wine\"}").is_some());
        for bad in [
            "{\"unknown\": true}",
            "I cannot estimate that.",
            "{\"kcal\": 100, \"protein_g\": 30, \"fat_g\": 20, \"carbs_g\": 40, \"fiber_g\": 2}",   // 460 from the parts
            "{\"kcal\": -5, \"protein_g\": 1, \"fat_g\": 1, \"carbs_g\": 1, \"fiber_g\": 0}",
            "{\"kcal\": 90000, \"protein_g\": 1, \"fat_g\": 1, \"carbs_g\": 1, \"fiber_g\": 0}",
            "{\"kcal\": 200, \"protein_g\": 5, \"fat_g\": 5, \"carbs_g\": 10, \"fiber_g\": 30}",
            "{\"kcal\": 400, \"protein_g\": 0, \"fat_g\": 0, \"carbs_g\": 0, \"fiber_g\": 0}",
            "{\"protein_g\": 5}",
        ] { assert!(read_estimate(bad).is_none(), "{}", bad); }
        let p = estimate_prompt("meat loaf", "");
        assert!(p.contains("\"meat loaf\"") && p.contains("one typical serving"), "{}", p);
    }

    /// Not a test: DIET_ESTIMATE names a backend ("anthropic") and DIET_TRY a file of
    /// "amount food" lines; each is put to that model and the reading printed.
    #[tokio::test]
    #[ignore]
    async fn try_estimates() {
        let (Ok(backend), Ok(file)) = (std::env::var("DIET_ESTIMATE"), std::env::var("DIET_TRY")) else { return };
        for line in std::fs::read_to_string(file).unwrap().lines().filter(|l| !l.trim().is_empty()) {
            let (amount, food) = split_amount(line);
            match crate::call_backend_with_prompt(&estimate_prompt(&food, &amount), &backend).await {
                Ok(r) => println!("--- {:28} {:?}  raw: {}", line, read_estimate(&r), r.replace('\n', " ").chars().take(160).collect::<String>()),
                Err(e) => println!("--- {:28} failed: {}", line, e),
            }
        }
    }

    /// A look at what lines come out as: DIET_TRY=/path/lines.txt (one "amount food" per line),
    /// cargo test --lib diet::tests::try_lines -- --ignored --nocapture
    #[test]
    #[ignore]
    fn try_lines() {
        let path = std::env::var("DIET_TRY").expect("DIET_TRY=/path/lines.txt");
        for line in std::fs::read_to_string(path).unwrap().lines().filter(|l| !l.trim().is_empty()) {
            let (amount, food) = split_amount(line);
            match lookup(&food, &amount) {
                Some(f) => println!("{:34} {:6.0} g {:5.0} kcal {:5.1} c {:5.1} p {:5.1} f  {} {}", line, f.grams, f.numbers.kcal, f.numbers.carbs, f.numbers.protein, f.numbers.fat, if f.sure { "  " } else { "??" }, f.matched),
                None => println!("{:34} NOT FOUND", line),
            }
        }
    }
}

/// A measurement, not a test (Matt, 2026-12-09: "run a test of what the model guesses things
/// are against a menu"). For each food in a file it prints what the table makes of it and
/// what each cloud model estimates with the app's own question, so both can be set beside
/// the numbers a restaurant publishes. Costs a few cents of API use; never runs by itself.
///   BENCH_TSV=menu_truth.tsv BENCH_BACKENDS=anthropic,openai BENCH_RUNS=3 \
///     cargo test --features cuda --lib menu_bench -- --ignored --nocapture | grep ^BENCH
/// The file is tab-separated with a heading line: chain, category, item, then anything; a
/// ninth column, when there, is the amount (else "1"). Keys come from the environment.
#[cfg(test)]
mod menu_bench {
    use super::*;
    #[tokio::test]
    #[ignore]
    async fn menu_bench() {
        let Ok(path) = std::env::var("BENCH_TSV") else { eprintln!("set BENCH_TSV"); return };
        let backends: Vec<String> = std::env::var("BENCH_BACKENDS").unwrap_or_default().split(',').map(|b| b.trim().to_string()).filter(|b| !b.is_empty()).collect();
        let runs: usize = std::env::var("BENCH_RUNS").ok().and_then(|r| r.parse().ok()).unwrap_or(3);
        for line in std::fs::read_to_string(path).unwrap().lines().skip(1) {
            let c: Vec<&str> = line.split('\t').collect();
            if c.len() < 3 { continue; }
            let (chain, item) = (c[0].trim(), c[2].trim());
            let amount = c.get(8).map(|a| a.trim()).filter(|a| !a.is_empty()).unwrap_or("1");
            let food = if chain.is_empty() { item.to_string() } else { format!("{} {}", chain, item) };
            match lookup(&food, amount) {
                Some(x) => println!("BENCH\t{}\ttable\t0\t{:.0}\t{:.1}\t{:.1}\t{:.1}\t{}\t{:?}", food, x.numbers.kcal, x.numbers.fat, x.numbers.carbs, x.numbers.protein, x.matched, x.how),
                None => println!("BENCH\t{}\ttable\t0\t\t\t\t\tnone", food),
            }
            let prompt = estimate_prompt(&food, amount);
            for b in &backends {
                let mut set = tokio::task::JoinSet::new();
                for run in 0..runs { let (p, b) = (prompt.clone(), b.clone()); set.spawn(async move { (run, tokio::time::timeout(std::time::Duration::from_secs(60), crate::call_backend_with_prompt(&p, &b)).await) }); }
                while let Some(Ok((run, reply))) = set.join_next().await {
                    match reply.ok().and_then(|r| r.ok()).and_then(|t| read_estimate(&t)) {
                        Some((n, basis)) => println!("BENCH\t{}\t{}\t{}\t{:.0}\t{:.1}\t{:.1}\t{:.1}\t{}", food, b, run + 1, n.kcal, n.fat, n.carbs, n.protein, basis),
                        None => println!("BENCH\t{}\t{}\t{}\t\t\t\t\tnone", food, b, run + 1),
                    }
                }
            }
        }
    }
}
