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
const FIELDS: &str = "code,product_name,brands,serving_size,serving_quantity,nutriments,countries_tags";
/// What the app calls itself to the service. They ask for "AppName/Version (contact address)";
/// which name and address go here is Matt's to decide and is not decided (asked 2026-12-06).
const AGENT: &str = concat!("food-log-app/", env!("CARGO_PKG_VERSION"));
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

/// One product from the service's JSON. None when it has no name or no calories, or numbers
/// that cannot be per 100 g (volunteers type them in; some entries are plainly wrong).
pub fn product_from(v: &Value) -> Option<Product> {
    let n = v.get("nutriments")?;
    let kcal = num(n.get("energy-kcal_100g")).or_else(|| num(n.get("energy_100g")).map(|kj| kj / 4.184))?;
    let name = text(v.get("product_name"));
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
pub fn best<'a>(food: &str, products: &'a [Product]) -> Option<&'a Product> {
    let q = crate::diet::food_tokens(food);
    if q.is_empty() { return None; }
    let has_all = |text: &str| { let t = crate::diet::food_tokens(text); q.iter().all(|w| t.contains(w)) };
    products.iter().find(|p| has_all(&p.name)).or_else(|| products.iter().find(|p| has_all(&format!("{} {}", p.brand, p.name))))
}

/// The weight of an amount of a product: a weight as said ("6 oz"), else so many servings
/// ("2", "a cup", "half"), else 100 g when the entry gives no serving.
pub fn grams_for(serving_g: f32, amount: &str) -> f32 {
    let a = crate::diet::parse_amount(amount);
    if let Some(g) = crate::diet::weight_of(&a) { return g; }
    a.qty * if serving_g > 0.0 { serving_g } else { 100.0 }
}

/// Put a product's numbers on an entry, for the entry's amount.
pub fn put_on(e: &mut Entry, p: &Product) {
    let g = grams_for(p.serving_g, &e.amount);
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
    let resp = client.get(url).query(query).send().await.map_err(|_| "Could not reach Open Food Facts. Check the connection.".to_string())?;
    if !resp.status().is_success() { return Err(format!("Open Food Facts answered with an error ({}).", resp.status().as_u16())); }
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
    Ok(products_from(&v).into_iter().next())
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
