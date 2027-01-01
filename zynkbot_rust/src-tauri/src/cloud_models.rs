//! The lists of cloud models keep themselves up to date (Matt, 2026-12-16: "Is there a way
//! that we can implement an automatic check for new models and update the lists for API
//! calls, and also notify the user when a newer model is out from one of these companies?";
//! go-ahead 2026-12-23, built 2026-12-31).
//!
//! The providers add and retire models every few weeks. The lists in the API Keys window,
//! the defaults and the prices behind the cost page are fixed in each build. The answer to
//! the once-a-day version check (`commands/update_check.rs`, the website's `latest.json`)
//! may now also carry a `models` block: for each provider the current models, the newest
//! one to suggest, and the prices. Nothing more leaves the device for it: the request is
//! the same one, with the version and the platform and nothing else, and it is not made in
//! HIPAA mode.
//!
//! What the app does with the block, and what it never does:
//! - The API Keys window shows the site's list in place of the built-in one, and the cost
//!   page uses the site's prices where it has them.
//! - The app says once that a provider whose key is saved has a newer model, with a button
//!   to switch. It never switches by itself: a person who chose nothing goes on being
//!   answered by the default of their build.
//! - Only the four providers the app already knows are read, and only names that look like
//!   that provider's own. Anything malformed for a provider drops that provider back to the
//!   built-in list. Whoever could change the one file on the website can at most put other
//!   names of the same provider into a list; they cannot add a provider, an address or a key.
//! - A block that is not newer than the lists of this build is ignored, so a newer build is
//!   never set back by an older file kept on the device.
//!
//! The block as the site sends it:
//!
//! ```json
//! "models": {
//!   "checked": "2027-01-01",
//!   "min_app": "1.0.0",
//!   "anthropic": {
//!     "default": "claude-sonnet-5-5",
//!     "models": [ { "id": "claude-sonnet-5-5", "label": "Claude Sonnet 5.5", "price": [2.0, 2.5, 0.10, 10.0] } ]
//!   }
//! }
//! ```
//!
//! `price` is US dollars per million tokens in the order of `usage_log`'s list: input,
//! written to the cache, read from the cache, output. It may be left out; the model then
//! has the price of the build, or none. `min_app` may be left out; a copy older than it
//! ignores the block (a name that needs newer code is kept away from older copies).

use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::RwLock;

/// The day the lists built into this copy were last brought up to the providers' own
/// (`src/components/APIKeyModal.jsx`). A block from the site counts only when it is newer.
pub const BUILT_IN_CHECKED: &str = "2026-12-17";

/// The providers the app knows, with how each one's model names begin.
const PROVIDERS: [(&str, &[&str]); 4] = [
    ("anthropic", &["claude-"]),
    ("openai", &["gpt-", "o1", "o3", "o4"]),
    ("xai", &["grok-"]),
    ("mistral", &["mistral-", "codestral-", "magistral-", "ministral-"]),
];

const MOST_MODELS: usize = 40;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Model {
    pub id: String,
    pub label: String,
    /// Input, written to the cache, read from the cache, output: dollars per million tokens.
    pub price: Option<[f64; 4]>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ProviderList {
    /// The newest model to suggest. The app says so once and never switches by itself.
    pub default: String,
    pub models: Vec<Model>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Lists {
    /// The day the site's lists were read from the providers' own, "2027-01-01".
    pub checked: String,
    pub providers: BTreeMap<String, ProviderList>,
}

/// "2027-01-01": ten characters, digits and two dashes. Such days sort as text.
fn is_day(s: &str) -> bool {
    s.len() == 10 && s.char_indices().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() })
}

/// A model name the app will show and send: the provider's own beginning, then lower-case
/// letters, digits, dots and dashes. OpenAI's "-pro" models are refused: they are served
/// only by another address than the one every request here goes to (`llm/openai.rs`).
pub(crate) fn name_fits(provider: &str, id: &str) -> bool {
    let Some((_, starts)) = PROVIDERS.iter().find(|(p, _)| *p == provider) else { return false };
    !id.is_empty() && id.len() <= 64
        && starts.iter().any(|s| id.starts_with(s))
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
        && !id.contains("..")
        && !(provider == "openai" && (id.ends_with("-pro") || id.contains("-pro-")))
}

/// The words beside a name in the list: plain text, sixty characters at most.
pub(crate) fn label_fits(label: &str) -> bool {
    let n = label.chars().count();
    n >= 1 && n <= 60 && label.trim() == label
        && label.chars().all(|c| c.is_ascii_alphanumeric() || " .,()-+:/'".contains(c))
}

fn one_provider(provider: &str, v: &serde_json::Value) -> Option<ProviderList> {
    let found = v.get("models")?.as_array()?;
    if found.is_empty() || found.len() > MOST_MODELS { return None; }
    let mut models: Vec<Model> = Vec::with_capacity(found.len());
    for m in found {
        let id = m.get("id")?.as_str()?;
        let label = m.get("label")?.as_str()?;
        if !name_fits(provider, id) || !label_fits(label) || models.iter().any(|have| have.id == id) { return None; }
        let price = match m.get("price") {
            None | Some(serde_json::Value::Null) => None,
            Some(p) => {
                let p = p.as_array()?;
                if p.len() != 4 { return None; }
                let mut four = [0.0f64; 4];
                for (i, x) in p.iter().enumerate() {
                    let x = x.as_f64()?;
                    if !x.is_finite() || x < 0.0 || x > 1000.0 { return None; }
                    four[i] = x;
                }
                Some(four)
            }
        };
        models.push(Model { id: id.to_string(), label: label.to_string(), price });
    }
    let default = v.get("default")?.as_str()?;
    if !models.iter().any(|m| m.id == default) { return None; }
    Some(ProviderList { default: default.to_string(), models })
}

/// The lists in the site's answer, if it carries any this copy may use. `newer` says
/// whether one version is newer than another (`update_check`'s own compare).
pub fn from_site(body: &serde_json::Value, app_version: &str, newer: impl Fn(&str, &str) -> bool) -> Option<Lists> {
    let block = body.get("models")?;
    let checked = block.get("checked")?.as_str()?;
    if !is_day(checked) || checked <= BUILT_IN_CHECKED { return None; }
    if let Some(min) = block.get("min_app") {
        if newer(min.as_str()?, app_version) { return None; }
    }
    let providers: BTreeMap<String, ProviderList> = PROVIDERS.iter()
        .filter_map(|(p, _)| block.get(*p).and_then(|v| one_provider(p, v)).map(|list| (p.to_string(), list)))
        .collect();
    if providers.is_empty() { return None; }
    Some(Lists { checked: checked.to_string(), providers })
}

impl Lists {
    /// The price of a model on the site's list: its own name, or the plain name it is a
    /// dated form of, the longest name winning (the rule of `usage_log::price_of`).
    pub fn price_of(&self, provider: &str, model: &str) -> Option<[f64; 4]> {
        let m = model.trim().to_lowercase();
        self.providers.get(provider)?.models.iter()
            .filter(|have| have.price.is_some())
            .filter(|have| m.strip_prefix(have.id.as_str()).map_or(false, |rest| rest.is_empty() || crate::usage_log::is_date_suffix(rest)))
            .max_by_key(|have| have.id.len())
            .and_then(|have| have.price)
    }

    pub fn has_prices(&self) -> bool {
        self.providers.values().any(|p| p.models.iter().any(|m| m.price.is_some()))
    }
}

/// What the site last sent, as it was received: kept in `<app data dir>/cloud_models.json`
/// and read through `from_site` again at every start, so a file kept by an older build is
/// held to the rules of this one.
static NOW: RwLock<Option<Option<Lists>>> = RwLock::new(None);

fn kept_path() -> std::path::PathBuf {
    crate::db::get_app_data_dir().join("cloud_models.json")
}

/// The lists in use, or nothing when the build's own lists stand. In a test nothing is ever
/// read from the data folder of whoever runs the tests.
pub fn current() -> Option<Lists> {
    if cfg!(test) { return None; }
    if let Ok(now) = NOW.read() {
        if let Some(known) = now.as_ref() { return known.clone(); }
    }
    let version = env!("CARGO_PKG_VERSION");
    let read = std::fs::read_to_string(kept_path()).ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|body| from_site(&body, version, crate::commands::update_check::is_newer));
    if let Ok(mut now) = NOW.write() { *now = Some(read.clone()); }
    read
}

/// After the site was read: its lists are kept when it carries usable ones, and what was
/// kept before is dropped when it carries none, so taking the block off the site puts every
/// copy back on its built-in lists at its next check. A check that failed changes nothing.
pub fn take_from_site(body: &serde_json::Value, app_version: &str) {
    if cfg!(test) { return; }
    let lists = from_site(body, app_version, crate::commands::update_check::is_newer);
    match (&lists, body.get("models")) {
        (Some(l), Some(block)) => {
            if let Ok(text) = serde_json::to_string(&serde_json::json!({ "models": block })) {
                let _ = std::fs::write(kept_path(), text);
            }
            log::info!("Model lists: the site's lists of {} are in use ({} of 4 providers)", l.checked, l.providers.len());
        }
        _ => {
            if kept_path().exists() {
                let _ = std::fs::remove_file(kept_path());
                log::info!("Model lists: the site carries none this copy can use; back to the built-in lists");
            }
        }
    }
    if let Ok(mut now) = NOW.write() { *now = Some(lists); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::update_check::is_newer;
    use serde_json::json;

    fn site() -> serde_json::Value {
        json!({ "version": "1.0.0", "models": {
            "checked": "2027-01-01",
            "anthropic": { "default": "claude-sonnet-6", "models": [
                { "id": "claude-sonnet-6", "label": "Claude Sonnet 6", "price": [2.0, 2.5, 0.1, 10.0] },
                { "id": "claude-sonnet-5-5", "label": "Claude Sonnet 5.5" },
                { "id": "claude-haiku-5-5", "label": "Claude Haiku 5.5 (fast, low cost)", "price": [0.1, 0.125, 0.01, 0.5] },
            ] },
            "openai": { "default": "gpt-6.2-sol", "models": [ { "id": "gpt-6.2-sol", "label": "GPT-6.2 Sol (everyday)" } ] },
        } })
    }

    #[test]
    fn a_well_formed_block_is_read_and_the_other_providers_keep_the_built_in_lists() {
        let lists = from_site(&site(), "1.0.0", is_newer).expect("read");
        assert_eq!(lists.checked, "2027-01-01");
        assert_eq!(lists.providers.keys().collect::<Vec<_>>(), ["anthropic", "openai"]);
        let a = &lists.providers["anthropic"];
        assert_eq!((a.default.as_str(), a.models.len()), ("claude-sonnet-6", 3));
        assert_eq!(a.models[1].price, None);
        assert!(lists.has_prices());
    }

    #[test]
    fn a_block_no_newer_than_this_build_or_meant_for_a_newer_app_is_ignored() {
        let mut old = site();
        old["models"]["checked"] = json!(BUILT_IN_CHECKED);
        assert_eq!(from_site(&old, "1.0.0", is_newer), None);
        for bad_day in ["2027-1-1", "tomorrow", "2027/01/01", "20270101xx"] {
            let mut b = site();
            b["models"]["checked"] = json!(bad_day);
            assert_eq!(from_site(&b, "1.0.0", is_newer), None, "{bad_day}");
        }
        let mut later = site();
        later["models"]["min_app"] = json!("1.1.0");
        assert_eq!(from_site(&later, "1.0.0", is_newer), None);
        assert!(from_site(&later, "1.1.0", is_newer).is_some());
        assert!(from_site(&later, "1.2.0-beta1", is_newer).is_some());
        // The file as it is today, with no block at all.
        assert_eq!(from_site(&json!({ "version": "0.9.7", "url": "https://containai.ai/zynkbot/" }), "1.0.0", is_newer), None);
    }

    /// One provider's list that breaks a rule is dropped whole, and the others are kept.
    #[test]
    fn a_malformed_list_puts_that_provider_back_on_the_built_in_list() {
        let cases: Vec<(&str, serde_json::Value)> = vec![
            ("a name of another provider", json!({ "default": "gpt-9", "models": [ { "id": "gpt-9", "label": "GPT-9" } ] })),
            ("a name with other characters", json!({ "default": "claude-x", "models": [ { "id": "claude-x?key=1", "label": "X" } ] })),
            ("an upper-case name", json!({ "default": "claude-Sonnet-6", "models": [ { "id": "claude-Sonnet-6", "label": "X" } ] })),
            ("a default that is not on the list", json!({ "default": "claude-opus-9", "models": [ { "id": "claude-sonnet-6", "label": "Claude Sonnet 6" } ] })),
            ("no default", json!({ "models": [ { "id": "claude-sonnet-6", "label": "Claude Sonnet 6" } ] })),
            ("an empty list", json!({ "default": "claude-sonnet-6", "models": [] })),
            ("a name twice", json!({ "default": "claude-sonnet-6", "models": [ { "id": "claude-sonnet-6", "label": "A" }, { "id": "claude-sonnet-6", "label": "B" } ] })),
            ("a label with markup", json!({ "default": "claude-sonnet-6", "models": [ { "id": "claude-sonnet-6", "label": "<b>Claude</b>" } ] })),
            ("a label that is too long", json!({ "default": "claude-sonnet-6", "models": [ { "id": "claude-sonnet-6", "label": "x".repeat(61) } ] })),
            ("a price below zero", json!({ "default": "claude-sonnet-6", "models": [ { "id": "claude-sonnet-6", "label": "A", "price": [-1.0, 1.0, 1.0, 1.0] } ] })),
            ("a price out of all reason", json!({ "default": "claude-sonnet-6", "models": [ { "id": "claude-sonnet-6", "label": "A", "price": [1.0, 1.0, 1.0, 5000.0] } ] })),
            ("three prices", json!({ "default": "claude-sonnet-6", "models": [ { "id": "claude-sonnet-6", "label": "A", "price": [1.0, 1.0, 1.0] } ] })),
            ("a price in words", json!({ "default": "claude-sonnet-6", "models": [ { "id": "claude-sonnet-6", "label": "A", "price": "cheap" } ] })),
            ("not a list", json!("claude-sonnet-6")),
        ];
        for (what, bad) in cases {
            let mut b = site();
            b["models"]["anthropic"] = bad;
            let lists = from_site(&b, "1.0.0", is_newer).expect("the other provider still counts");
            assert_eq!(lists.providers.keys().collect::<Vec<_>>(), ["openai"], "{what}");
        }
        let too_many: Vec<_> = (0..41).map(|i| json!({ "id": format!("claude-n{i}"), "label": "N" })).collect();
        let mut b = site();
        b["models"]["anthropic"] = json!({ "default": "claude-n0", "models": too_many });
        assert!(!from_site(&b, "1.0.0", is_newer).unwrap().providers.contains_key("anthropic"));
        // Nothing usable at all is no lists at all.
        let mut none = site();
        none["models"]["anthropic"] = json!(null);
        none["models"]["openai"] = json!({ "default": "x", "models": [] });
        assert_eq!(from_site(&none, "1.0.0", is_newer), None);
    }

    #[test]
    fn a_provider_the_app_does_not_know_is_not_read_and_a_pro_model_is_refused() {
        let mut b = site();
        b["models"]["someone"] = json!({ "default": "claude-sonnet-6", "models": [ { "id": "claude-sonnet-6", "label": "A" } ] });
        b["models"]["openai"] = json!({ "default": "gpt-7-pro", "models": [ { "id": "gpt-7-pro", "label": "GPT-7 Pro" } ] });
        let lists = from_site(&b, "1.0.0", is_newer).unwrap();
        assert_eq!(lists.providers.keys().collect::<Vec<_>>(), ["anthropic"]);
        assert!(name_fits("openai", "gpt-6.2-sol") && name_fits("openai", "o4-mini") && name_fits("xai", "grok-4.20-0309-reasoning"));
        assert!(name_fits("mistral", "ministral-14b-latest") && name_fits("anthropic", "claude-opus-4-5-20251101"));
        assert!(!name_fits("openai", "gpt-5.5-pro") && !name_fits("openai", "gpt-5.5-pro-2026-01-01") && !name_fits("openai", "omni"));
        assert!(!name_fits("someone", "claude-sonnet-6") && !name_fits("xai", "") && !name_fits("anthropic", "claude-..-x"));
    }

    #[test]
    fn a_dated_name_takes_the_sites_price_of_its_plain_name() {
        let lists = from_site(&site(), "1.0.0", is_newer).unwrap();
        assert_eq!(lists.price_of("anthropic", "claude-sonnet-6"), Some([2.0, 2.5, 0.1, 10.0]));
        assert_eq!(lists.price_of("anthropic", "Claude-Sonnet-6-20270105 "), Some([2.0, 2.5, 0.1, 10.0]));
        assert_eq!(lists.price_of("anthropic", "claude-sonnet-5-5"), None, "listed with no price: the build's price stands");
        assert_eq!(lists.price_of("anthropic", "claude-sonnet-60"), None);
        assert_eq!(lists.price_of("openai", "claude-sonnet-6"), None);
        assert_eq!(lists.price_of("xai", "grok-4.7"), None);
    }

    /// The lists and defaults built into this copy pass the rules the site's block is held
    /// to, so a block made from them is always one the app reads; and the page's defaults
    /// are the ones the core falls back to when a person chose nothing.
    #[test]
    fn the_built_in_lists_pass_the_rules_for_the_sites_lists() {
        let page = include_str!("../../src/components/APIKeyModal.jsx");
        let between = |line: &str, start: &str| line.split_once(start).and_then(|(_, rest)| rest.split_once('"')).map(|(v, _)| v.to_string());
        let mut provider: Option<&str> = None;
        let mut seen: BTreeMap<&str, (usize, Option<String>)> = BTreeMap::new();
        for line in page.lines() {
            let t = line.trim();
            if let Some(key) = between(t, "key: \"").filter(|_| t.starts_with("key:")) {
                provider = match key.as_str() { "ANTHROPIC_API_KEY" => Some("anthropic"), "OPENAI_API_KEY" => Some("openai"), "XAI_API_KEY" => Some("xai"), "MISTRAL_API_KEY" => Some("mistral"), _ => None };
            }
            let Some(p) = provider else { continue };
            if t.starts_with("{ id: \"") {
                let (id, label) = (between(t, "id: \"").unwrap(), between(t, "label: \"").unwrap());
                assert!(name_fits(p, &id), "{p} {id}");
                assert!(label_fits(&label), "{p} {label}");
                seen.entry(p).or_default().0 += 1;
            }
            if let Some(d) = between(t, "defaultModel: \"") {
                seen.entry(p).or_default().1 = Some(d);
                provider = None;
            }
        }
        let default_of = |p: &str| seen.get(p).and_then(|s| s.1.clone()).unwrap_or_default();
        assert_eq!(seen.len(), 4, "the four providers of the API Keys window");
        assert!(seen.values().all(|(n, _)| *n >= 1 && *n <= MOST_MODELS));
        assert_eq!(default_of("anthropic"), crate::llm::DEFAULT_ANTHROPIC_MODEL);
        assert_eq!(default_of("openai"), crate::llm::DEFAULT_OPENAI_MODEL);
        assert_eq!(default_of("xai"), crate::llm::DEFAULT_XAI_MODEL);
        assert_eq!(default_of("mistral"), "mistral-large-latest");
        assert!(is_day(BUILT_IN_CHECKED));

        // The block made for the site from this build (labs/model_lists/make_block.py) is
        // one the app reads, and it names the same models and defaults as the page. When a
        // list changes on the page, the tool is run again and this passes again.
        let mut made: serde_json::Value = serde_json::from_str(include_str!("../../../labs/model_lists/models_block.json")).expect("the block is JSON");
        assert!(is_day(made["checked"].as_str().unwrap_or("")));
        made["checked"] = json!("2999-01-01");
        made.as_object_mut().unwrap().remove("min_app");
        let lists = from_site(&json!({ "models": made }), "1.0.0", is_newer).expect("the made block is read");
        assert_eq!(lists.providers.len(), 4);
        for (p, list) in &lists.providers {
            assert_eq!(Some(list.models.len()), seen.get(p.as_str()).map(|s| s.0), "{p}: run labs/model_lists/make_block.py again");
            assert_eq!(list.default, default_of(p), "{p}: run labs/model_lists/make_block.py again");
            for m in &list.models {
                assert!(page.contains(&format!("{{ id: \"{}\", label: \"{}\" }}", m.id, m.label)), "{p} {}: run labs/model_lists/make_block.py again", m.id);
            }
        }
    }
}
