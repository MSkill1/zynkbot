//! Online lookup for packaged and branded foods, behind the tick box in the Diet snap-in
//! (Matt, 2026-12-06: "a tick box where if you tick it inside the snap-in, you're allowing
//! those searches"). The food table inside the app (USDA SR Legacy) has no "Hormel chili";
//! Open Food Facts, a public database kept by a non-profit and filled in by volunteers, does.
//!
//! What a lookup sends: the food's name, or a barcode's digits, and with it what any request
//! carries: the device's internet address and the name the app gives itself. No account, no
//! user id, no other food, no goals. Nothing is sent unless the box is ticked and a lookup
//! happens: a food the table has no sure answer for is logged, or "Look up online" is pressed.
//!
//! A product once looked up is kept as one of the person's own foods (`diet::remember_product`),
//! so logging it again asks nobody.
//!
//! The service's rules (openfoodfacts.github.io/openfoodfacts-server/api, read 2026-12-06):
//! 10 searches and 15 product reads a minute for each address, no search as the user types,
//! a User-Agent that names the app. The data is under the Open Database License; the window
//! names the source wherever its numbers are shown.

use crate::diet::{Entry, Numbers};
use serde::Serialize;
use serde_json::Value;

/// How the source is named in an entry ("Open Food Facts: Hormel Chili with Beans").
pub const SOURCE: &str = "Open Food Facts";
const SEARCH_URL: &str = "https://search.openfoodfacts.org/search";
const PRODUCT_URL: &str = "https://world.openfoodfacts.org/api/v2/product";
const FIELDS: &str = "code,product_name,product_name_en,generic_name,brands,serving_size,serving_quantity,nutriments,countries_tags";
/// What the app calls itself to the service, which asks every app for "AppName/Version
/// (contact address)". The address is the developer's, the same in every copy of the app:
/// nothing about the person using it is in it (Matt, 2026-12-06: "they can contact me ...
/// I didn't want everyone who uses Zynkbot to have to send their personal information").
const AGENT: &str = concat!("Zynkbot/", env!("CARGO_PKG_VERSION"), " (matt@containai.ai)");
/// Under the service's limit of 10 searches a minute, with room for a retry by hand.
const PER_MINUTE: usize = 8;

/// One product as the service describes it, numbers per 100 g.
#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
pub struct Product {
    pub code: String,
    pub name: String,
    pub brand: String,
    /// The serving as the package words it ("1 cup (236 g)"), for the person to read.
    pub serving: String,
    /// What one serving weighs in grams; 0 when the entry does not say.
    pub serving_g: f32,
    pub per100: Numbers,
}

impl Product {
    /// "Open Food Facts: Hormel Chili with Beans".
    pub fn label(&self) -> String {
        let brand_said = !self.brand.is_empty() && self.name.to_lowercase().contains(&self.brand.to_lowercase());
        if self.brand.is_empty() || brand_said { format!("{}: {}", SOURCE, self.name) } else { format!("{}: {} {}", SOURCE, self.brand, self.name) }
    }
}

fn num(v: Option<&Value>) -> Option<f32> {
    match v? { Value::Number(n) => n.as_f64().map(|x| x as f32), Value::String(s) => s.trim().parse().ok(), _ => None }
}

/// A text field that is sometimes a string and sometimes a list with language marks ("xx:Hormel").
fn text(v: Option<&Value>) -> String {
    let clean = |s: &str| -> String {
        let s = s.trim();
        match s.split_once(':') { Some((lang, rest)) if lang.len() == 2 && lang.chars().all(|c| c.is_ascii_lowercase()) => rest.trim().to_string(), _ => s.to_string() }
    };
    match v {
        Some(Value::String(s)) => s.split(',').map(clean).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "),
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str()).map(clean).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}

/// What a product is called: its name, else its English name, its general name, or its brand
/// (a can scanned in Japan came back with a brand and numbers and no name, 2026-12-06).
fn name_of(v: &Value) -> String {
    ["product_name", "product_name_en", "generic_name", "brands"].iter()
        .map(|k| text(v.get(*k))).find(|s| !s.is_empty()).unwrap_or_default()
}

/// What a scan found: enough to put the thing on a list, and its numbers when it is a food
/// the service has numbers for.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Scanned {
    pub code: String,
    pub name: String,
    pub brand: String,
    pub product: Option<Product>,
}

/// A barcode's answer read for the scanner: the name and brand even when the entry has no
/// usable numbers. None when the service does not have the barcode or gives it no name.
pub fn scanned_from(code: &str, v: &Value) -> Option<Scanned> {
    let p = v.get("product")?;
    let name = name_of(p);
    if name.is_empty() { return None; }
    let brand = text(p.get("brands"));
    Some(Scanned { code: code.to_string(), brand: if brand == name { String::new() } else { brand }, name, product: product_from(p) })
}

/// One barcode for the Scanner kit. One request; the log gets the digit count, never the number.
pub async fn scan(code: &str) -> Result<Option<Scanned>, String> {
    let v = get(&format!("{}/{}", PRODUCT_URL, code), &[("fields", FIELDS)]).await?;
    let found = scanned_from(code, &v);
    println!("[Scanner] barcode lookup, {} digits: {}", code.len(), match &found { Some(s) if s.product.is_some() => "found, with numbers", Some(_) => "found, name only", None => "not found" });
    Ok(found)
}

/// One product from the service's JSON. None when it has no name or no calories, or numbers
/// that cannot be per 100 g (volunteers type them in; some entries are plainly wrong).
pub fn product_from(v: &Value) -> Option<Product> {
    let n = v.get("nutriments")?;
    let kcal = num(n.get("energy-kcal_100g")).or_else(|| num(n.get("energy_100g")).map(|kj| kj / 4.184))?;
    let name = name_of(v);
    if name.is_empty() { return None; }
    let g = |k: &str| num(n.get(k)).unwrap_or(0.0);
    let (protein, fat, mut carbs, fiber) = (g("proteins_100g"), g("fat_100g"), g("carbohydrates_100g"), g("fiber_100g"));
    if !(0.0..=950.0).contains(&kcal) || [protein, fat, carbs, fiber].iter().any(|x| !(0.0..=100.0).contains(x)) { return None; }
    // A label in the United States or Canada counts fiber inside carbohydrate, as the USDA
    // table does; a European label gives carbohydrate without it. The log's net carbs take
    // fiber off the total, so a product sold only elsewhere gets its fiber added back first.
    let countries: Vec<&str> = v.get("countries_tags").and_then(|c| c.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
    if !countries.is_empty() && !countries.iter().any(|c| matches!(*c, "en:united-states" | "en:canada")) { carbs = (carbs + fiber).min(100.0); }
    Some(Product {
        code: text(v.get("code")), name, brand: text(v.get("brands")), serving: text(v.get("serving_size")),
        serving_g: num(v.get("serving_quantity")).filter(|s| *s > 0.0 && *s < 2000.0).unwrap_or(0.0),
        per100: Numbers { kcal, protein, fat, carbs, fiber },
    })
}

/// The products in an answer: a search's "hits", the older search's "products", or one "product".
pub fn products_from(v: &Value) -> Vec<Product> {
    if let Some(p) = v.get("product") { return product_from(p).into_iter().collect(); }
    v.get("hits").or_else(|| v.get("products")).and_then(|a| a.as_array()).map(|a| a.iter().filter_map(product_from).collect()).unwrap_or_default()
}

/// The first product that has every word of the food in its name, or failing that in its
/// name and brand together: "hormel chili" takes "Hormel Chili with Beans" before "Stagg
/// Chili", which Hormel Foods also makes.
/// The product to take without asking: one whose brand the person named ("hormel chili",
/// "Campbell's beef stew") and whose name and brand hold every word said. With no brand
/// named nothing is taken: "bone broth" has dozens of products and the first was a powder
/// (Matt, 2026-12-06: "go ahead with automatic pick"); the entry then says how many match
/// and the person picks.
pub fn best_branded<'a>(food: &str, products: &'a [Product]) -> Option<&'a Product> {
    let q = crate::diet::food_tokens(food);
    let toks = |s: &str| crate::diet::food_tokens(s);
    // The brands of a product whose every word was said ("Hormel"; not "Hormel Foods" for "hormel chili").
    let said_brand = |p: &Product| -> Option<Vec<String>> { p.brand.split(',').map(toks).find(|b| !b.is_empty() && b.iter().all(|w| q.contains(w))) };
    let covers = |p: &Product| { let t = toks(&format!("{} {}", p.brand, p.name)); q.iter().all(|w| t.contains(w)) };
    let named: Vec<&Product> = products.iter().filter(|p| said_brand(p).is_some() && covers(p)).collect();
    // First the product whose own name holds every word, then one whose name holds all but the brand's.
    named.iter().find(|p| { let n = toks(&p.name); q.iter().all(|w| n.contains(w)) })
        .or_else(|| named.iter().find(|p| { let (n, b) = (toks(&p.name), said_brand(p).unwrap_or_default()); q.iter().all(|w| n.contains(w) || b.contains(w)) }))
        .or(named.first()).copied()
}

/// How many of the products could be the food said: every word of it is in the name or brand.
pub fn matching(food: &str, products: &[Product]) -> usize {
    let q = crate::diet::food_tokens(food);
    if q.is_empty() { return 0; }
    products.iter().filter(|p| { let t = crate::diet::food_tokens(&format!("{} {}", p.brand, p.name)); q.iter().all(|w| t.contains(w)) }).count()
}

pub fn best<'a>(food: &str, products: &'a [Product]) -> Option<&'a Product> {
    let q = crate::diet::food_tokens(food);
    if q.is_empty() { return None; }
    let has_all = |text: &str| { let t = crate::diet::food_tokens(text); q.iter().all(|w| t.contains(w)) };
    products.iter().find(|p| has_all(&p.name)).or_else(|| products.iter().find(|p| has_all(&format!("{} {}", p.brand, p.name))))
}

/// The weight of an amount of a product: a weight as said ("6 oz"), else so many servings
/// ("2", "a cup", "half"), else 100 g when the entry gives no serving.
pub fn grams_for(serving_g: f32, amount: &str) -> f32 { grams_of_product(serving_g, "", "", amount) }

/// The same, knowing the food and how the package words its serving. Slices, spoonfuls and
/// the like are not servings unless the package says so: "2 slices" of a bread whose entry
/// gives no serving was 200 g and 760 kcal (Matt's dinner of 2026-12-07). The package's own
/// count is used when it names the unit ("2 slices (56 g)"), else the food table's weight
/// for that unit of that food.
pub fn grams_of_product(serving_g: f32, serving: &str, food: &str, amount: &str) -> f32 {
    let a = crate::diet::parse_amount(amount);
    if let Some(g) = crate::diet::weight_of(&a) { return g; }
    if matches!(a.unit.as_str(), "slice" | "tbsp" | "tablespoon" | "tsp" | "teaspoon" | "strip" | "link" | "patty" | "stick" | "clove") {
        let unit = a.unit.as_str();
        let words: Vec<String> = serving.to_lowercase().split(|c: char| !(c.is_alphanumeric() || c == '.' || c == '/')).filter(|w| !w.is_empty()).map(|w| w.to_string()).collect();
        let named = words.iter().position(|w| w.trim_end_matches('s') == unit || (unit == "tablespoon" && w == "tbsp") || (unit == "tbsp" && w.starts_with("tablespoon")) || (unit == "teaspoon" && w == "tsp") || (unit == "tsp" && w.starts_with("teaspoon")));
        if let (Some(i), true) = (named, serving_g > 0.0) {
            let n = if i > 0 { crate::diet::parse_amount(&words[i - 1]).qty } else { 1.0 };
            return a.qty * serving_g / if n > 0.0 { n } else { 1.0 };
        }
        // The table's weight for that unit of that food, when it is a believable one (a food
        // the table does not know by the slice comes back as 100 g a slice).
        let usual = crate::diet::unit_grams(unit);
        if !food.trim().is_empty() { if let Some(f) = crate::diet::lookup(food, amount) { if f.grams > 0.0 && usual.map_or(true, |u| f.grams <= a.qty * u * 2.0) { return f.grams; } } }
        if let Some(g) = usual { return a.qty * g; }
    }
    a.qty * if serving_g > 0.0 { serving_g } else { 100.0 }
}

/// Put a product's numbers on an entry, for the entry's amount.
pub fn put_on(e: &mut Entry, p: &Product) {
    let g = grams_of_product(p.serving_g, &p.serving, &e.food, &e.amount);
    e.grams = g;
    e.numbers = p.per100.times(g / 100.0).rounded();
    e.fdc_id = None;
    e.matched = p.label();
    e.source = "online".into();
}

/// Whether an entry the table made is worth a lookup: nothing found, or a guess whose row
/// lacks a word the person said (the brand, usually).
pub fn wanted_for(e: &Entry) -> bool {
    match e.source.as_str() {
        "none" => true,
        "guess" => { let row = crate::diet::food_tokens(&e.matched); crate::diet::food_tokens(&e.food).iter().any(|w| !row.contains(w)) }
        _ => false,
    }
}

static RECENT: std::sync::Mutex<Vec<std::time::Instant>> = std::sync::Mutex::new(Vec::new());

/// Count a request against the minute. False when the minute is full.
fn within_limit() -> bool {
    let now = std::time::Instant::now();
    let mut r = RECENT.lock().unwrap_or_else(|p| p.into_inner());
    r.retain(|t| now.duration_since(*t).as_secs() < 60);
    if r.len() >= PER_MINUTE { return false; }
    r.push(now);
    true
}

async fn get(url: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    if !within_limit() { return Err("Too many lookups in a minute. Try again shortly.".into()); }
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(6)).user_agent(AGENT).build().map_err(|e| e.to_string())?;
    let resp = client.get(url).query(query).send().await.map_err(|e| { println!("[Diet] online lookup: not reached ({})", if e.is_timeout() { "timed out" } else if e.is_connect() { "no connection" } else { "request failed" }); "Could not reach Open Food Facts. Check the connection.".to_string() })?;
    // A barcode it does not have is answered with 404 and a body that says so: that is
    // "nothing found", not a failure (until 2026-12-06 the person was shown "an error (404)").
    if resp.status().as_u16() == 404 { println!("[Diet] online lookup: not found"); return Ok(Value::Null); }
    if !resp.status().is_success() { println!("[Diet] online lookup: the service answered {}", resp.status().as_u16()); return Err(format!("Open Food Facts answered with an error ({}).", resp.status().as_u16())); }
    resp.json::<Value>().await.map_err(|_| "Open Food Facts sent an answer that could not be read.".to_string())
}

/// Search by name. At most `n` products that have usable numbers.
pub async fn search(name: &str, n: usize) -> Result<Vec<Product>, String> {
    let name = name.trim();
    if name.is_empty() { return Ok(vec![]); }
    let v = get(SEARCH_URL, &[("q", name), ("page_size", "12"), ("langs", "en"), ("fields", FIELDS)]).await?;
    let mut ps = products_from(&v);
    ps.truncate(n);
    Ok(ps)
}

/// One product by the digits under its barcode. None when the service does not know it.
pub async fn by_barcode(code: &str) -> Result<Option<Product>, String> {
    let v = get(&format!("{}/{}", PRODUCT_URL, code), &[("fields", FIELDS)]).await?;
    let found = products_from(&v).into_iter().next();
    // The log says what happened and how long the number was, never the number: it is what someone ate.
    println!("[Diet] barcode lookup, {} digits: {}", code.len(), if found.is_some() { "found" } else { "not found, or without usable numbers" });
    Ok(found)
}

/// What the person typed into the lookup box: 8 to 14 digits are a barcode, anything else a name.
pub fn barcode_in(text: &str) -> Option<String> {
    let d: String = text.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    if (8..=14).contains(&d.len()) && d.chars().all(|c| c.is_ascii_digit()) { Some(d) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        serde_json::json!({ "hits": [
            { "code": "0071106061844", "product_name": "Stagg Chili Vegetable & Bean", "brands": "Hormel Foods", "serving_size": "1 portion (200 g)", "serving_quantity": 200,
              "nutriments": { "energy-kcal_100g": 96, "carbohydrates_100g": 12, "fiber_100g": 4.6, "proteins_100g": 4.1, "fat_100g": 2.5 }, "countries_tags": ["en:united-states"] },
            { "code": "0037600223188", "product_name": "Hormel Chili with Beans", "brands": ["xx:Hormel"], "serving_size": "1 serving (247 g)", "serving_quantity": "247.0",
              "nutriments": { "energy-kcal_100g": 109.31, "carbohydrates_100g": 12.55, "fiber_100g": 2.83, "proteins_100g": 6.07, "fat_100g": 4.05 }, "countries_tags": ["en:united-states"] },
            { "code": "1", "product_name": "No numbers", "brands": "X", "nutriments": {} },
            { "code": "2", "product_name": "Typed wrong", "nutriments": { "energy-kcal_100g": 4200, "carbohydrates_100g": 12 } },
            { "code": "3", "product_name": "Soupe de lentilles", "brands": "fr:Marque", "serving_quantity": 300,
              "nutriments": { "energy_100g": 418.4, "carbohydrates_100g": 10, "fiber_100g": 4, "proteins_100g": 6, "fat_100g": 2 }, "countries_tags": ["en:france"] }
        ]})
    }

    #[test]
    fn products_are_read_and_the_unusable_left_out() {
        let ps = products_from(&sample());
        assert_eq!(ps.iter().map(|p| p.code.as_str()).collect::<Vec<_>>(), vec!["0071106061844", "0037600223188", "3"]);
        let chili = &ps[1];
        assert_eq!((chili.brand.as_str(), chili.serving_g, chili.label().as_str()), ("Hormel", 247.0, "Open Food Facts: Hormel Chili with Beans"));
        assert_eq!(ps[0].label(), "Open Food Facts: Hormel Foods Stagg Chili Vegetable & Bean");
        // Kilojoules become calories, and a European label's carbohydrate gets its fiber back.
        assert_eq!((ps[2].per100.kcal.round(), ps[2].per100.carbs, ps[2].brand.as_str()), (100.0, 14.0, "Marque"));
        // One product, as the barcode answer gives it.
        assert_eq!(products_from(&serde_json::json!({ "status": 1, "product": sample()["hits"][1] })).len(), 1);
        assert!(products_from(&serde_json::json!({ "status": 0, "status_verbose": "no code or invalid code" })).is_empty());
    }

    #[test]
    fn the_product_with_every_word_is_taken_and_the_amount_becomes_grams() {
        let ps = products_from(&sample());
        assert_eq!(best("hormel chili", &ps).map(|p| p.code.as_str()), Some("0037600223188"));
        assert_eq!(best("chili", &ps).map(|p| p.code.as_str()), Some("0071106061844"));
        assert_eq!(best("hormel stagg chili", &ps).map(|p| p.code.as_str()), Some("0071106061844"), "the brand counts when the name alone does not have every word");
        assert!(best("wolf brand chili", &ps).is_none() && best("", &ps).is_none());
        // Taken without asking only when a brand was named; otherwise the person picks.
        assert_eq!(best_branded("hormel chili", &ps).map(|p| p.code.as_str()), Some("0037600223188"));
        assert!(best_branded("chili", &ps).is_none() && best_branded("chili with beans", &ps).is_none() && best_branded("", &ps).is_none());
        assert!(matching("chili", &ps) >= 2 && matching("wolf brand chili", &ps) == 0);
        assert_eq!((grams_for(247.0, ""), grams_for(247.0, "2"), grams_for(247.0, "half"), grams_for(0.0, "")), (247.0, 494.0, 123.5, 100.0));
        assert!((grams_for(247.0, "6 oz") - 170.1).abs() < 0.01);
        let mut e = crate::diet::build_entry("hormel chili", "1 cup", "lunch", "today", None, chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap().and_hms_opt(12, 0, 0).unwrap());
        assert!(wanted_for(&e), "the table has no Hormel: {:?}", e);
        put_on(&mut e, best("hormel chili", &ps).unwrap());
        assert_eq!((e.source.as_str(), e.matched.as_str(), e.grams, e.numbers.kcal, e.numbers.carbs, e.fdc_id), ("online", "Open Food Facts: Hormel Chili with Beans", 247.0, 270.0, 31.0, None));
        // A food the table knows for sure asks nobody.
        let eggs = crate::diet::build_entry("eggs", "2", "breakfast", "today", None, chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap().and_hms_opt(8, 0, 0).unwrap());
        assert!(!wanted_for(&eggs));
    }

    #[test]
    fn a_barcode_answer_is_read_and_an_unknown_one_is_nothing() {
        // The two packages Matt scanned on 2026-12-06, as the service answers for them (cut down).
        let nuts = serde_json::json!({ "code": "0029000020771", "status": 1, "product": { "code": "0029000020771", "product_name": "Planters, deluxe mixed nuts", "brands": "Planters",
            "serving_size": "22 pieces (28 g)", "serving_quantity": 28, "countries_tags": ["en:united-states"],
            "nutriments": { "energy-kcal_100g": 607.142857142857, "proteins_100g": 17.8571428571429, "fat_100g": 50, "carbohydrates_100g": 25, "fiber_100g": 7.14285714285714 } } });
        let p = products_from(&nuts).remove(0);
        assert_eq!((p.code.as_str(), p.label().as_str(), p.serving_g), ("0029000020771", "Open Food Facts: Planters, deluxe mixed nuts", 28.0));
        assert!((p.per100.kcal * 0.28 - 170.0).abs() < 0.1);
        // A barcode it does not have: 404, which get() turns into Null, and that is no product.
        assert!(products_from(&Value::Null).is_empty());
        // For the scanner the same answer is a name to put on a list, with the numbers beside it.
        let s = scanned_from("0029000020771", &nuts).unwrap();
        assert_eq!((s.name.as_str(), s.brand.as_str(), s.product.is_some()), ("Planters, deluxe mixed nuts", "Planters", true));
        assert!(scanned_from("1", &Value::Null).is_none());
        // Something that is not food has a name and no numbers: still a thing for the list.
        let polish = serde_json::json!({ "status": 1, "product": { "code": "5000204689204", "product_name": "Pledge", "brands": "Pledge" } });
        let s = scanned_from("5000204689204", &polish).unwrap();
        assert_eq!((s.name.as_str(), s.brand.as_str(), s.product.is_none()), ("Pledge", "", true));
        // No name in the language asked for: the brand stands in, and the numbers are kept.
        let cola = serde_json::json!({ "status": 1, "product": { "code": "4902102072618", "product_name": "", "brands": "Coca-Cola", "nutriments": { "energy-kcal_100g": 45, "carbohydrates_100g": 11.3 } } });
        let s = scanned_from("4902102072618", &cola).unwrap();
        assert_eq!((s.name.as_str(), s.product.map(|p| p.per100.kcal)), ("Coca-Cola", Some(45.0)));
        assert!(products_from(&serde_json::json!({ "code": "400638133393199", "status": 0, "status_verbose": "product not found" })).is_empty());
        // As typed from under the bars, spaces and all.
        assert_eq!(barcode_in("0 29000 02077 1").as_deref(), Some("029000020771"));
    }

    #[test]
    fn digits_are_a_barcode_and_words_are_a_name() {
        assert_eq!(barcode_in("0037600223188").as_deref(), Some("0037600223188"));
        assert_eq!(barcode_in("0 37600 22318 8").as_deref(), Some("037600223188"));
        assert!(barcode_in("hormel chili").is_none() && barcode_in("12345").is_none() && barcode_in("7 up").is_none());
    }

    /// Asks the real service: run by hand, never in the ordinary test run.
    #[tokio::test]
    #[ignore]
    async fn live_search_and_barcode() {
        let ps = search("hormel chili", 6).await.expect("search");
        println!("{} products; first: {:?}", ps.len(), ps.first());
        assert!(best("hormel chili", &ps).is_some());
        let one = by_barcode("0037600223188").await.expect("barcode");
        println!("{:?}", one);
        assert!(one.is_some());
    }
}
