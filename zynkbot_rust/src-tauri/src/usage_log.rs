//! What the cloud models cost (2026-12-09; Matt: "could you install some way to monitor
//! some cost and your spending"). Every call to a provider that comes back with token
//! counts adds them to one row per day, provider and model in `cloud_usage`, on this
//! device. Counts only: nothing of what was asked or answered. The cost page shows them by
//! month with a dollar figure worked out from the price list below, which carries the day
//! it was checked. The provider's own bill is the truth, and the page says so.
//!
//! Not counted: dictation sent to OpenAI (billed by the minute, not by tokens), and a call
//! that was stopped before its counts arrived.

use crate::llm::Usage;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};

static RECORDING: AtomicBool = AtomicBool::new(false);

/// Called once where the app starts. Until then `note` drops what it is given: the tests
/// and the reply bench call providers too, and must never write into the database of
/// whoever runs them.
pub fn start() {
    RECORDING.store(true, Ordering::SeqCst);
}

/// The day the prices below were read from each provider's own price page.
pub const PRICES_CHECKED: &str = "2026-12-10";

/// US dollars per million tokens: provider, model, input, written to the cache, read from
/// the cache, output. A dated name ("…-20251101", "…-2026-03-05") takes the price of its
/// plain name. A model that is not listed gets no dollar figure, only its counts: a wrong
/// price would be worse than none.
const PRICES: &[(&str, &str, f64, f64, f64, f64)] = &[
    // platform.claude.com/docs/en/about-claude/pricing (cache writes that live five minutes)
    ("anthropic", "claude-fable-5-2", 8.0, 10.0, 0.20, 40.0),
    ("anthropic", "claude-fable-5-1", 10.0, 12.5, 0.25, 50.0),
    ("anthropic", "claude-fable-5", 10.0, 12.5, 1.0, 50.0),
    ("anthropic", "claude-opus-5-5", 4.0, 5.0, 0.20, 20.0),
    ("anthropic", "claude-opus-5", 5.0, 6.25, 0.50, 25.0),
    ("anthropic", "claude-opus-4-8", 5.0, 6.25, 0.50, 25.0),
    ("anthropic", "claude-opus-4-7", 5.0, 6.25, 0.50, 25.0),
    ("anthropic", "claude-opus-4-6", 5.0, 6.25, 0.50, 25.0),
    ("anthropic", "claude-opus-4-5", 5.0, 6.25, 0.50, 25.0),
    ("anthropic", "claude-opus-4-1", 15.0, 18.75, 1.50, 75.0),
    ("anthropic", "claude-sonnet-5-5", 2.0, 2.5, 0.10, 10.0),
    ("anthropic", "claude-sonnet-5", 2.0, 2.5, 0.20, 10.0),
    ("anthropic", "claude-sonnet-4-6", 3.0, 3.75, 0.30, 15.0),
    ("anthropic", "claude-sonnet-4-5", 3.0, 3.75, 0.30, 15.0),
    ("anthropic", "claude-haiku-5-5", 0.10, 0.125, 0.01, 0.50),
    ("anthropic", "claude-haiku-4-5", 1.0, 1.25, 0.10, 5.0),
    // developers.openai.com/api/docs/pricing (standard tier; OpenAI caches by itself and
    // has no price for writing, so that column repeats the input price and is never used)
    // gpt-6.3-astra (released 2026-12-11): the same prices as 6.2 Astra, read on 2026-12-17
    // from several price lists that agree, not from OpenAI's own page.
    ("openai", "gpt-6.3-astra", 8.0, 8.0, 0.40, 40.0),
    ("openai", "gpt-6.2-astra", 8.0, 8.0, 0.40, 40.0),
    ("openai", "gpt-6.2-sol", 2.0, 2.0, 0.10, 10.0),
    ("openai", "gpt-6.1-sol", 2.0, 2.0, 0.10, 10.0),
    ("openai", "gpt-6.1-terra", 1.0, 1.0, 0.05, 5.0),
    ("openai", "gpt-6-astra", 10.0, 10.0, 1.0, 50.0),
    ("openai", "gpt-6-sol", 2.0, 2.0, 0.20, 10.0),
    ("openai", "gpt-6-luna", 0.10, 0.10, 0.01, 0.50),
    ("openai", "gpt-5.6-sol", 5.0, 5.0, 0.50, 30.0),
    ("openai", "gpt-5.6-terra", 2.0, 2.0, 0.20, 12.0),
    ("openai", "gpt-5.6-luna", 0.20, 0.20, 0.02, 1.20),
    ("openai", "gpt-5.5", 5.0, 5.0, 0.50, 30.0),
    ("openai", "gpt-5.4", 2.5, 2.5, 0.25, 15.0),
    ("openai", "gpt-5.4-mini", 0.75, 0.75, 0.075, 4.5),
    ("openai", "gpt-5.4-nano", 0.20, 0.20, 0.02, 1.25),
    ("openai", "gpt-5.2", 1.75, 1.75, 0.175, 14.0),
    ("openai", "gpt-5.1", 1.25, 1.25, 0.125, 10.0),
    ("openai", "gpt-5", 1.25, 1.25, 0.125, 10.0),
    ("openai", "gpt-5-mini", 0.25, 0.25, 0.025, 2.0),
    ("openai", "gpt-5-nano", 0.05, 0.05, 0.005, 0.40),
    ("openai", "gpt-4.1", 2.0, 2.0, 0.50, 8.0),
    ("openai", "gpt-4.1-mini", 0.40, 0.40, 0.10, 1.60),
    ("openai", "gpt-4o", 2.5, 2.5, 1.25, 10.0),
    ("openai", "gpt-4o-mini", 0.15, 0.15, 0.075, 0.60),
    ("openai", "o3", 2.0, 2.0, 0.50, 8.0),
    // docs.grok.com/docs/models (prompts under 200,000 tokens). xAI also sends its own
    // figure with every call, which is used in place of these when every call carried one.
    ("xai", "grok-4.7", 2.0, 2.0, 0.50, 6.0),
    ("xai", "grok-4.6", 2.0, 2.0, 0.50, 6.0),
    ("xai", "grok-4.5", 2.0, 2.0, 0.30, 6.0),
    ("xai", "grok-4.3", 1.25, 1.25, 0.20, 2.5),
    ("xai", "grok-4.20-0309-reasoning", 1.25, 1.25, 0.20, 2.5),
    ("xai", "grok-4.20-0309-non-reasoning", 1.25, 1.25, 0.20, 2.5),
    // docs.mistral.ai/inference/pricing (Large 4 and Small 4, which the two names lead to;
    // Small has no cache price, so its input price stands there)
    ("mistral", "mistral-large-latest", 0.70, 0.70, 0.07, 2.10),
    ("mistral", "mistral-small-latest", 0.15, 0.15, 0.15, 0.60),
];

/// US dollars per thousand web searches the provider runs itself, where its price page
/// gives one. They are billed on top of the tokens.
fn search_price(provider: &str) -> Option<f64> {
    match provider {
        "anthropic" | "openai" => Some(10.0),
        _ => None,
    }
}

/// "-20251101" and "-2026-03-05": what a dated name adds to the plain one.
pub(crate) fn is_date_suffix(rest: &str) -> bool {
    rest.strip_prefix('-').map_or(false, |r| r.len() >= 4 && r.chars().take(4).all(|c| c.is_ascii_digit()))
}

/// The price line of a model: its own name, or the plain name it is a dated form of. The
/// longest name wins, so "claude-opus-5-5" is never priced as "claude-opus-5".
fn price_of(provider: &str, model: &str) -> Option<&'static (&'static str, &'static str, f64, f64, f64, f64)> {
    let m = model.trim().to_lowercase();
    PRICES.iter()
        .filter(|p| p.0 == provider && m.strip_prefix(p.1).map_or(false, |rest| rest.is_empty() || is_date_suffix(rest)))
        .max_by_key(|p| p.1.len())
}

/// The provider behind an address: the four whose bills go to the person. A local or
/// custom server costs nothing and is not counted.
pub fn provider_of(url: &str) -> Option<&'static str> {
    [("https://api.anthropic.com/", "anthropic"), ("https://api.openai.com/", "openai"), ("https://api.x.ai/", "xai"), ("https://api.mistral.ai/", "mistral")]
        .iter().find(|(start, _)| url.starts_with(start)).map(|(_, name)| *name)
}

/// The counts of an OpenAI-style `usage` object (Chat Completions and Responses, as
/// OpenAI, xAI and Mistral send them), in the app's own terms:
/// - what was read from the provider's cache is taken out of the input count, since it is
///   billed at its own price;
/// - xAI leaves a reasoning model's thinking out of `completion_tokens` but bills it, so
///   the output is the total less the prompt when that is the larger number;
/// - xAI's own figure for the call, in ten-billionths of a dollar, when it sends one.
pub fn from_openai_style(u: &serde_json::Value) -> Option<(Usage, Option<f64>)> {
    if !u.is_object() { return None; }
    let n = |v: &serde_json::Value| v.as_u64().unwrap_or(0);
    let prompt = n(&u["prompt_tokens"]).max(n(&u["input_tokens"]));
    let completion = n(&u["completion_tokens"]).max(n(&u["output_tokens"]));
    let total = n(&u["total_tokens"]);
    let cached = n(&u["prompt_tokens_details"]["cached_tokens"]).max(n(&u["input_tokens_details"]["cached_tokens"])).min(prompt);
    let output = completion.max(total.saturating_sub(prompt));
    let reported = u["cost_in_usd_ticks"].as_f64().map(|t| t / 1e10);
    Some((Usage {
        input_tokens: (prompt - cached) as u32,
        output_tokens: output as u32,
        cache_read_tokens: cached as u32,
        cache_write_tokens: 0,
    }, reported))
}

/// One finished call. `searches` is how many web searches the provider ran for it, and
/// `reported_usd` the provider's own figure for the call where it sends one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Call {
    pub usage: Usage,
    pub searches: u32,
    pub reported_usd: Option<f64>,
}

/// Adds a call's counts to today's row, off to the side: the reply never waits for this,
/// and a failure here is a line in the log, never an error of the call.
pub fn note(provider: &str, model: &str, call: Call) {
    if !RECORDING.load(Ordering::SeqCst) { return; }
    let u = &call.usage;
    if u.input_tokens == 0 && u.output_tokens == 0 && u.cache_read_tokens == 0 && u.cache_write_tokens == 0 && call.searches == 0 { return; }
    let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
    let (provider, model) = (provider.to_string(), model.trim().to_lowercase());
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    handle.spawn(async move {
        use sqlx::Connection;
        let result = async {
            let mut conn = sqlx::SqliteConnection::connect(&crate::db::get_db_url()).await?;
            let r = record(&mut conn, &day, &provider, &model, &call).await;
            let _ = conn.close().await;
            r
        }.await;
        if let Err(e) = result { println!("[Usage] not counted ({} {}): {}", provider, model, e); }
    });
}

/// `note` for a call to an address: counted only when the address is one of the four
/// providers', so a local or custom server that speaks the same protocol never is.
pub fn note_at(url: &str, model: &str, call: Call) {
    if let Some(provider) = provider_of(url) { note(provider, model, call); }
}

/// One call added to the row of its day, provider and model.
pub async fn record(conn: &mut sqlx::SqliteConnection, day: &str, provider: &str, model: &str, call: &Call) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO cloud_usage (day, provider, model, calls, input_tokens, cache_write_tokens, cache_read_tokens, output_tokens, searches, reported_usd, reported_calls)
         VALUES (?, ?, ?, 1, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(day, provider, model) DO UPDATE SET
           calls = calls + 1,
           input_tokens = input_tokens + excluded.input_tokens,
           cache_write_tokens = cache_write_tokens + excluded.cache_write_tokens,
           cache_read_tokens = cache_read_tokens + excluded.cache_read_tokens,
           output_tokens = output_tokens + excluded.output_tokens,
           searches = searches + excluded.searches,
           reported_usd = reported_usd + excluded.reported_usd,
           reported_calls = reported_calls + excluded.reported_calls",
    )
    .bind(day).bind(provider).bind(model)
    .bind(call.usage.input_tokens as i64).bind(call.usage.cache_write_tokens as i64)
    .bind(call.usage.cache_read_tokens as i64).bind(call.usage.output_tokens as i64)
    .bind(call.searches as i64)
    .bind(call.reported_usd.unwrap_or(0.0)).bind(if call.reported_usd.is_some() { 1i64 } else { 0 })
    .execute(conn).await.map(|_| ())
}

/// One model's counts over a stretch of days, with what they come to.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UsageRow {
    pub provider: String,
    pub model: String,
    pub calls: i64,
    /// Input tokens billed at the full price.
    pub input_tokens: i64,
    pub cache_write_tokens: i64,
    pub cache_read_tokens: i64,
    pub output_tokens: i64,
    pub searches: i64,
    /// US dollars, or nothing for a model with no price on file.
    pub usd: Option<f64>,
    /// True when `usd` is the provider's own figure, not worked out from the price list.
    pub usd_from_provider: bool,
    /// True when searches were run whose price is not on file: they are billed on top of `usd`.
    pub searches_not_in_usd: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UsagePeriod {
    /// "2026-12-09" for a day, "2026-12" for a month.
    pub key: String,
    /// The sum of every row that has a dollar figure.
    pub usd: f64,
    /// True when a row has none, or has searches outside its figure: `usd` is then a floor.
    pub partial: bool,
    pub rows: Vec<UsageRow>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UsageReport {
    /// The first day anything was counted on this device, if any was.
    pub since: Option<String>,
    /// The day the prices in use were checked: the site's lists when they carry prices
    /// (`cloud_models`), and otherwise the list built into this copy.
    pub prices_checked: String,
    pub today: UsagePeriod,
    pub this_month: UsagePeriod,
    pub last_month: UsagePeriod,
}

/// What a row's counts come to. The provider's own figure when every call carried one
/// (xAI); otherwise the price list, with the searches added where their price is known.
fn priced(provider: &str, model: &str, calls: i64, counts: [i64; 5], reported_usd: f64, reported_calls: i64) -> (Option<f64>, bool, bool) {
    let [input, cache_write, cache_read, output, searches] = counts;
    if calls > 0 && reported_calls == calls {
        return (Some(reported_usd), true, false);
    }
    // The site's price where its lists carry one for this model (`cloud_models`), and the
    // price built into this copy otherwise.
    let from_site = crate::cloud_models::current().and_then(|lists| lists.price_of(provider, model));
    let Some(p) = from_site.or_else(|| price_of(provider, model).map(|p| [p.2, p.3, p.4, p.5])) else { return (None, false, searches > 0) };
    let tokens = (input as f64 * p[0] + cache_write as f64 * p[1] + cache_read as f64 * p[2] + output as f64 * p[3]) / 1e6;
    match (searches, search_price(provider)) {
        (0, _) => (Some(tokens), false, false),
        (n, Some(per_thousand)) => (Some(tokens + n as f64 * per_thousand / 1000.0), false, false),
        (_, None) => (Some(tokens), false, true),
    }
}

async fn period(conn: &mut sqlx::SqliteConnection, key: &str, from: &str, to: &str) -> Result<UsagePeriod, sqlx::Error> {
    let found: Vec<(String, String, i64, i64, i64, i64, i64, i64, f64, i64)> = sqlx::query_as(
        "SELECT provider, model, SUM(calls), SUM(input_tokens), SUM(cache_write_tokens), SUM(cache_read_tokens), SUM(output_tokens), SUM(searches), SUM(reported_usd), SUM(reported_calls)
         FROM cloud_usage WHERE day >= ? AND day <= ? GROUP BY provider, model",
    ).bind(from).bind(to).fetch_all(conn).await?;
    let mut rows: Vec<UsageRow> = found.into_iter().map(|(provider, model, calls, input, cache_write, cache_read, output, searches, reported_usd, reported_calls)| {
        let (usd, usd_from_provider, searches_not_in_usd) = priced(&provider, &model, calls, [input, cache_write, cache_read, output, searches], reported_usd, reported_calls);
        UsageRow { provider, model, calls, input_tokens: input, cache_write_tokens: cache_write, cache_read_tokens: cache_read, output_tokens: output, searches, usd, usd_from_provider, searches_not_in_usd }
    }).collect();
    // The dearest first; rows without a figure last, by their size.
    rows.sort_by(|a, b| b.usd.unwrap_or(-1.0).partial_cmp(&a.usd.unwrap_or(-1.0)).unwrap_or(std::cmp::Ordering::Equal)
        .then(b.input_tokens.cmp(&a.input_tokens)).then(a.model.cmp(&b.model)));
    Ok(UsagePeriod {
        key: key.to_string(),
        usd: rows.iter().filter_map(|r| r.usd).sum(),
        partial: rows.iter().any(|r| r.usd.is_none() || r.searches_not_in_usd),
        rows,
    })
}

/// Today, this month and last month as the cost page shows them. `today` is the device's
/// own calendar day.
pub async fn report(conn: &mut sqlx::SqliteConnection, today: chrono::NaiveDate) -> Result<UsageReport, sqlx::Error> {
    use chrono::Datelike;
    let day = today.format("%Y-%m-%d").to_string();
    let month = today.format("%Y-%m").to_string();
    let last_day_of_last_month = today.with_day(1).unwrap_or(today).pred_opt().unwrap_or(today);
    let last = last_day_of_last_month.format("%Y-%m").to_string();
    let since: Option<(Option<String>,)> = sqlx::query_as("SELECT MIN(day) FROM cloud_usage").fetch_optional(&mut *conn).await?;
    Ok(UsageReport {
        since: since.and_then(|s| s.0),
        prices_checked: crate::cloud_models::current().filter(|lists| lists.has_prices()).map(|lists| lists.checked).unwrap_or_else(|| PRICES_CHECKED.to_string()),
        today: period(&mut *conn, &day, &day, &day).await?,
        // Days are text, "2026-12-09": every day of a month sorts between "…-01" and "…-31".
        this_month: period(&mut *conn, &month, &format!("{month}-01"), &format!("{month}-31")).await?,
        last_month: period(&mut *conn, &last, &format!("{last}-01"), &format!("{last}-31")).await?,
    })
}

/// For the cost page: what was counted on this device, with what it comes to.
#[tauri::command]
pub async fn get_cloud_usage() -> Result<UsageReport, String> {
    use sqlx::Connection;
    let mut conn = sqlx::SqliteConnection::connect(&crate::db::get_db_url()).await.map_err(|e| format!("Database error: {}", e))?;
    let r = report(&mut conn, chrono::Local::now().date_naive()).await.map_err(|e| format!("Database error: {}", e));
    let _ = conn.close().await;
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::Connection;

    async fn db() -> sqlx::SqliteConnection {
        let mut conn = sqlx::SqliteConnection::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&mut conn).await.expect("migrations");
        conn
    }
    fn call(input: u32, cache_write: u32, cache_read: u32, output: u32) -> Call {
        Call { usage: Usage { input_tokens: input, output_tokens: output, cache_read_tokens: cache_read, cache_write_tokens: cache_write }, ..Default::default() }
    }
    fn close(a: f64, b: f64) -> bool { (a - b).abs() < 1e-9 }

    #[test]
    fn a_dated_name_takes_the_price_of_its_plain_name_and_the_longest_name_wins() {
        let p = |provider: &str, model: &str| price_of(provider, model).map(|p| (p.1, p.2));
        assert_eq!(p("anthropic", "claude-sonnet-5"), Some(("claude-sonnet-5", 2.0)));
        assert_eq!(p("anthropic", "claude-opus-5-5"), Some(("claude-opus-5-5", 4.0)), "not priced as claude-opus-5");
        assert_eq!(p("anthropic", "claude-opus-4-5-20251101"), Some(("claude-opus-4-5", 5.0)));
        assert_eq!(p("anthropic", "claude-haiku-4-5-20251001"), Some(("claude-haiku-4-5", 1.0)));
        assert_eq!(p("anthropic", "Claude-Sonnet-5 "), Some(("claude-sonnet-5", 2.0)));
        assert_eq!(p("openai", "gpt-5.4-mini"), Some(("gpt-5.4-mini", 0.75)), "not priced as gpt-5.4");
        assert_eq!(p("openai", "gpt-5.4-2026-03-05"), Some(("gpt-5.4", 2.5)));
        assert_eq!(p("openai", "gpt-5"), Some(("gpt-5", 1.25)));
        // No guessing: a name that only begins like a listed one has no price.
        assert_eq!(p("openai", "gpt-5.5-pro"), None);
        assert_eq!(p("openai", "gpt-5.3-codex"), None);
        assert_eq!(p("anthropic", "claude-opus-5-7"), None);
        assert_eq!(p("mistral", "codestral-latest"), None);
        // A name is priced under its own provider only.
        assert_eq!(p("xai", "gpt-5"), None);
        // Every line is a possible answer to itself, and no two lines share a name.
        for line in PRICES { assert_eq!(price_of(line.0, line.1).map(|p| p.1), Some(line.1)); }
        let mut names: Vec<_> = PRICES.iter().map(|p| (p.0, p.1)).collect();
        names.sort(); names.dedup();
        assert_eq!(names.len(), PRICES.len());
    }

    #[test]
    fn only_the_four_providers_addresses_are_counted() {
        assert_eq!(provider_of("https://api.openai.com/v1/chat/completions"), Some("openai"));
        assert_eq!(provider_of("https://api.x.ai/v1/responses"), Some("xai"));
        assert_eq!(provider_of("https://api.mistral.ai/v1/conversations"), Some("mistral"));
        assert_eq!(provider_of("https://api.anthropic.com/v1/messages"), Some("anthropic"));
        assert_eq!(provider_of("http://192.168.1.20:11434/v1/chat/completions"), None);
        assert_eq!(provider_of("https://api.openai.com.example.net/v1/chat/completions"), None);
    }

    /// The three shapes seen from the providers on 2026-12-09, with made-up requests.
    #[test]
    fn openai_style_counts_are_put_in_the_app_s_terms() {
        // OpenAI: reasoning is inside completion_tokens.
        let (u, usd) = from_openai_style(&serde_json::json!({"prompt_tokens": 12, "completion_tokens": 25, "total_tokens": 37,
            "prompt_tokens_details": {"cached_tokens": 0}, "completion_tokens_details": {"reasoning_tokens": 13}})).unwrap();
        assert_eq!((u.input_tokens, u.cache_read_tokens, u.output_tokens, usd), (12, 0, 25, None));
        // xAI: the thinking is billed but left out of completion_tokens; most of the prompt
        // came from its cache; and it says what the call cost.
        let (u, usd) = from_openai_style(&serde_json::json!({"prompt_tokens": 1221, "completion_tokens": 4, "total_tokens": 1297,
            "prompt_tokens_details": {"cached_tokens": 1152}, "completion_tokens_details": {"reasoning_tokens": 72}, "cost_in_usd_ticks": 9396000})).unwrap();
        assert_eq!((u.input_tokens, u.cache_read_tokens, u.output_tokens), (69, 1152, 76));
        assert!(close(usd.unwrap(), 0.0009396));
        // The price list gives the same figure xAI gave for that call.
        let (worked_out, _, _) = priced("xai", "grok-4.5", 1, [69, 0, 1152, 76, 0], 0.0, 0);
        assert!(close(worked_out.unwrap(), 0.0009396), "{worked_out:?}");
        // The Responses API names the same things differently.
        let (u, _) = from_openai_style(&serde_json::json!({"input_tokens": 9000, "input_tokens_details": {"cached_tokens": 2048}, "output_tokens": 400, "total_tokens": 9400})).unwrap();
        assert_eq!((u.input_tokens, u.cache_read_tokens, u.output_tokens), (6952, 2048, 400));
        assert!(from_openai_style(&serde_json::Value::Null).is_none());
    }

    #[tokio::test]
    async fn calls_add_up_by_day_provider_and_model() {
        let mut conn = db().await;
        record(&mut conn, "2026-12-09", "anthropic", "claude-sonnet-5", &call(171, 3324, 0, 43)).await.unwrap();
        record(&mut conn, "2026-12-09", "anthropic", "claude-sonnet-5", &call(269, 0, 3324, 35)).await.unwrap();
        record(&mut conn, "2026-12-09", "openai", "gpt-5.5", &call(1000, 0, 0, 200)).await.unwrap();
        record(&mut conn, "2026-12-08", "anthropic", "claude-sonnet-5", &call(100, 0, 0, 10)).await.unwrap();
        record(&mut conn, "2026-11-30", "anthropic", "claude-sonnet-5", &call(1_000_000, 0, 0, 100_000)).await.unwrap();
        record(&mut conn, "2026-10-31", "anthropic", "claude-sonnet-5", &call(5, 0, 0, 5)).await.unwrap();
        let r = report(&mut conn, chrono::NaiveDate::from_ymd_opt(2026, 12, 9).unwrap()).await.unwrap();
        assert_eq!(r.since.as_deref(), Some("2026-10-31"));
        assert_eq!(r.prices_checked, PRICES_CHECKED);

        assert_eq!(r.today.key, "2026-12-09");
        assert_eq!(r.today.rows.len(), 2);
        let sonnet = r.today.rows.iter().find(|x| x.model == "claude-sonnet-5").unwrap();
        assert_eq!((sonnet.calls, sonnet.input_tokens, sonnet.cache_write_tokens, sonnet.cache_read_tokens, sonnet.output_tokens), (2, 440, 3324, 3324, 78));
        // 440 at $2, 3,324 written at $2.50, 3,324 read at $0.20, 78 out at $10, per million.
        assert!(close(sonnet.usd.unwrap(), (440.0 * 2.0 + 3324.0 * 2.5 + 3324.0 * 0.20 + 78.0 * 10.0) / 1e6));
        let gpt = r.today.rows.iter().find(|x| x.model == "gpt-5.5").unwrap();
        assert!(close(gpt.usd.unwrap(), (1000.0 * 5.0 + 200.0 * 30.0) / 1e6));
        assert!(close(r.today.usd, sonnet.usd.unwrap() + gpt.usd.unwrap()));
        assert!(!r.today.partial);
        assert_eq!(r.today.rows[0].model, "gpt-5.5", "the dearest first");

        assert_eq!(r.this_month.key, "2026-12");
        assert_eq!(r.this_month.rows.iter().find(|x| x.model == "claude-sonnet-5").unwrap().calls, 3, "the 8th and the 9th, not November");
        assert_eq!(r.last_month.key, "2026-11");
        assert_eq!(r.last_month.rows.len(), 1);
        assert!(close(r.last_month.usd, 2.0 + 1.0), "a million in at $2 and 100,000 out at $10");
    }

    #[tokio::test]
    async fn january_looks_back_to_december() {
        let mut conn = db().await;
        record(&mut conn, "2026-12-31", "openai", "gpt-5", &call(10, 0, 0, 10)).await.unwrap();
        let r = report(&mut conn, chrono::NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()).await.unwrap();
        assert_eq!((r.this_month.key.as_str(), r.last_month.key.as_str()), ("2027-01", "2026-12"));
        assert_eq!(r.last_month.rows.len(), 1);
        assert!(r.this_month.rows.is_empty() && r.today.rows.is_empty());
        assert_eq!(r.this_month.usd, 0.0);
    }

    #[tokio::test]
    async fn searches_are_added_where_their_price_is_known_and_said_where_it_is_not() {
        let mut conn = db().await;
        let with = |searches: u32, reported: Option<f64>| Call { searches, reported_usd: reported, ..call(1000, 0, 0, 100) };
        record(&mut conn, "2026-12-09", "anthropic", "claude-sonnet-5", &with(3, None)).await.unwrap();
        record(&mut conn, "2026-12-09", "mistral", "mistral-small-latest", &with(2, None)).await.unwrap();
        record(&mut conn, "2026-12-09", "mistral", "codestral-latest", &with(0, None)).await.unwrap();
        record(&mut conn, "2026-12-09", "xai", "grok-4.5", &with(1, Some(0.03))).await.unwrap();
        record(&mut conn, "2026-12-09", "xai", "grok-4.5", &with(0, Some(0.01))).await.unwrap();
        // One call of two came with xAI's own figure: the price list is used for both.
        record(&mut conn, "2026-12-09", "xai", "grok-4.3", &with(0, Some(0.5))).await.unwrap();
        record(&mut conn, "2026-12-09", "xai", "grok-4.3", &with(0, None)).await.unwrap();
        let r = report(&mut conn, chrono::NaiveDate::from_ymd_opt(2026, 12, 9).unwrap()).await.unwrap();
        let row = |model: &str| r.today.rows.iter().find(|x| x.model == model).unwrap().clone();

        let claude = row("claude-sonnet-5");
        assert!(close(claude.usd.unwrap(), (1000.0 * 2.0 + 100.0 * 10.0) / 1e6 + 3.0 * 10.0 / 1000.0), "three searches at $10 a thousand");
        assert!(!claude.searches_not_in_usd && !claude.usd_from_provider);

        let small = row("mistral-small-latest");
        assert!(close(small.usd.unwrap(), (1000.0 * 0.15 + 100.0 * 0.60) / 1e6));
        assert!(small.searches_not_in_usd, "Mistral's search price is not on file");

        let unknown = row("codestral-latest");
        assert_eq!(unknown.usd, None);
        assert_eq!(unknown.input_tokens, 1000);

        let grok = row("grok-4.5");
        assert!(close(grok.usd.unwrap(), 0.04) && grok.usd_from_provider && !grok.searches_not_in_usd);
        let mixed = row("grok-4.3");
        assert!(!mixed.usd_from_provider);
        assert!(close(mixed.usd.unwrap(), 2.0 * (1000.0 * 1.25 + 100.0 * 2.5) / 1e6));

        assert!(r.today.partial, "a model without a price and searches outside the figure");
        assert!(close(r.today.usd, claude.usd.unwrap() + small.usd.unwrap() + 0.04 + mixed.usd.unwrap()));
        assert_eq!(r.today.rows.last().unwrap().model, "codestral-latest", "no figure, so last");
    }

    #[tokio::test]
    async fn nothing_is_written_until_the_app_has_started() {
        // RECORDING is false in every test: `note` returns before it touches anything.
        assert!(!RECORDING.load(Ordering::SeqCst));
        note("anthropic", "claude-sonnet-5", call(10, 0, 0, 10));
        note_at("https://api.openai.com/v1/chat/completions", "gpt-5.5", call(10, 0, 0, 10));
    }
}
