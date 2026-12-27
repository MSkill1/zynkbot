//! Which model makes the right memories? The same tasks the app runs after a message,
//! fed with known inputs, scored, one table per backend (labs/memory_bench/cases.json,
//! 2026-10-22). Quality does not depend on the phone, so this runs on the desktop with
//! the same GGUF files; speed is measured on the phone separately.
//!
//!   MEMORY_BENCH_BACKENDS="/path/a.gguf,/path/b.gguf,anthropic" \
//!   LD_LIBRARY_PATH=lib/vosk cargo test --lib memory_bench -- --ignored --nocapture
//!
//! MEMORY_BENCH_SKIP_RELATIONSHIPS runs the extraction cases only.
//! MEMORY_BENCH_SET overrides the case file; MEMORY_BENCH_OUT the results folder
//! (default ~/Documents/Zynk_related/memory_bench). Cloud backends need their key in the
//! environment or in the desktop app's .env, which is read if present.
//!
//! 2026-10-24: extraction is call 2 of the rewritten pipeline (memory_prompts.rs): facts
//! with titles, dates, tags, tone and entities in one JSON answer. Titles and dates are
//! scored too. The 10-22 result files were made with the older one-fact-per-line prompt.

use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct Cases { subject: String, extraction: Vec<ExtractionCase>, relationships: Vec<RelationshipCase> }
#[derive(Deserialize)]
struct ExtractionCase {
    id: String, message: String, #[serde(default)] context: Option<String>, expected: Vec<Expected>,
    /// Pictures sent with the message (2026-12-10): file names under `pictures/` beside the
    /// case file. A provider reads them with call 2, as the app does; a model on the device
    /// gets the words alone.
    #[serde(default)] pictures: Vec<String>,
    /// Words no fact may hold: what a picture shows when the message did not ask to keep it.
    #[serde(default)] forbid: Vec<String>,
}
#[derive(Deserialize)]
struct Expected { must: Vec<String>, #[serde(default)] days_ago: Option<i64> }
#[derive(Deserialize)]
struct RelationshipCase { id: String, new_fact: String, existing: Vec<Existing>, expected: ExpectedRel }
#[derive(Deserialize)]
struct Existing { id: i32, content: String, title: Option<String> }
#[derive(Deserialize)]
struct ExpectedRel { memory_id: i32, #[serde(rename = "type")] kind: String }

#[derive(Serialize, Default)]
struct ExtractionResult {
    id: String, raw: String, facts: Vec<String>, titles: Vec<String>, dates: Vec<Option<String>>,
    found: usize, missed: usize, invented: usize, junk: usize, titles_ok: usize, dates_ok: usize, dates_wrong: usize,
    /// How many of the case's forbidden words turned up in a fact.
    kept_unasked: usize,
    seconds: f32, error: Option<String>,
}
#[derive(Serialize, Default)]
struct RelationshipResult { id: String, expected: String, got: String, confidence: Option<f32>, correct: bool, seconds: f32, error: Option<String> }
#[derive(Serialize)]
struct Report { backend: String, date: String, extraction: Vec<ExtractionResult>, relationships: Vec<RelationshipResult>, summary: Summary }
#[derive(Serialize, Default, Clone)]
struct Summary {
    cases_with_facts: usize, expected_facts: usize, found: usize, missed: usize, invented: usize,
    cases_without_facts: usize, clean: usize, junk: usize,
    facts_total: usize, titles_ok: usize, dates_expected: usize, dates_ok: usize, dates_wrong: usize,
    relationship_cases: usize, relationships_correct: usize, errors: usize, seconds: f32,
    kept_unasked: usize,
}

/// Does a produced fact match an expected one: every `must` term present, case-insensitive.
fn matches(fact: &str, exp: &Expected) -> bool {
    let f = fact.to_lowercase();
    exp.must.iter().all(|m| f.contains(&m.to_lowercase()))
}

pub(crate) fn load_desktop_env() {
    let Some(home) = std::env::var_os("HOME") else { return };
    let path = std::path::PathBuf::from(home).join(".local/share/zynkbot/.env");
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim(); let v = v.trim().trim_matches('"').trim_matches('\'');
            if std::env::var_os(k).is_none() && !v.is_empty() { std::env::set_var(k, v); }
        }
    }
}

fn short_name(backend: &str) -> String {
    std::path::Path::new(backend).file_stem().and_then(|s| s.to_str()).unwrap_or(backend).to_string()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn memory_bench() {
    load_desktop_env();
    let set = std::env::var("MEMORY_BENCH_SET").unwrap_or_else(|_| format!("{}/../../labs/memory_bench/cases.json", env!("CARGO_MANIFEST_DIR")));
    let cases: Cases = serde_json::from_str(&std::fs::read_to_string(&set).expect("case file")).expect("case file parses");
    let out_dir = std::env::var("MEMORY_BENCH_OUT").unwrap_or_else(|_| format!("{}/Documents/Zynk_related/memory_bench", std::env::var("HOME").unwrap_or_default()));
    std::fs::create_dir_all(&out_dir).ok();
    let backends: Vec<String> = std::env::var("MEMORY_BENCH_BACKENDS").expect("MEMORY_BENCH_BACKENDS").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let date = chrono::Local::now().format("%Y%m%d-%H%M").to_string();
    let today = chrono::Local::now().date_naive();
    // MEMORY_BENCH_DELAY_MS: pause between calls for rate-limited keys (Mistral answered
    // 429 to 98 of 128 back-to-back calls on 2026-10-24).
    let delay_ms: u64 = std::env::var("MEMORY_BENCH_DELAY_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let pause = || async move { if delay_ms > 0 { tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await; } };

    for backend in &backends {
        println!("\n=== {} ===", backend);
        let mut report = Report { backend: backend.clone(), date: date.clone(), extraction: Vec::new(), relationships: Vec::new(), summary: Summary::default() };
        let mut sm = Summary::default();
        let t_all = std::time::Instant::now();

        let skip_extraction = std::env::var("MEMORY_BENCH_SKIP_EXTRACTION").is_ok();
        for c in cases.extraction.iter().filter(|_| !skip_extraction) {
            pause().await;
            // MEMORY_BENCH_SLIM: the phone's prompt and schema (fact, title, date, passing), so a
            // model tuned on that prompt is scored on it (2026-10-28, labs/finetune).
            let slim = std::env::var("MEMORY_BENCH_SLIM").is_ok();
            // MEMORY_BENCH_NO_PICTURES: a case's pictures are left out, which is what the app
            // did until 2026-12-10, for the before and after.
            // As the app does, a picture goes along only when the words ask to keep something.
            let images: Vec<crate::llm::ImageAttachment> = if std::env::var("MEMORY_BENCH_NO_PICTURES").is_ok() || !crate::reads_pictures(backend) || !crate::memory_prompts::asks_to_keep(&c.message) { Vec::new() } else {
                c.pictures.iter().map(|name| {
                    use base64::Engine as _;
                    let path = std::path::Path::new(&set).parent().unwrap_or(std::path::Path::new(".")).join("pictures").join(name);
                    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("picture {}: {}", path.display(), e));
                    let mime = if name.to_lowercase().ends_with(".png") { "image/png" } else { "image/jpeg" };
                    crate::llm::ImageAttachment { base64: base64::engine::general_purpose::STANDARD.encode(bytes), mime_type: mime.to_string() }
                }).collect()
            };
            let with_pictures = !images.is_empty();
            let prompt = if with_pictures { crate::memory_prompts::extraction_prompt_pictures(&c.message, &cases.subject, c.context.as_deref(), today, images.len()) }
                else { crate::memory_prompts::extraction_prompt_with(&c.message, &cases.subject, c.context.as_deref(), today, slim) };
            let schema = if slim { crate::memory_prompts::EXTRACTION_SCHEMA_SLIM } else { crate::memory_prompts::EXTRACTION_SCHEMA };
            let t = std::time::Instant::now();
            let mut r = ExtractionResult { id: c.id.clone(), ..Default::default() };
            // MEMORY_BENCH_NO_SCHEMA: let a local model answer free-form (the JSON is parsed
            // leniently) to measure what the grammar itself costs in recall (2026-10-24).
            let answer = if with_pictures { crate::call_backend_with_pictures(&prompt, backend, &images).await }
                else if std::env::var("MEMORY_BENCH_NO_SCHEMA").is_ok() { crate::call_backend_with_prompt(&prompt, backend).await }
                else { crate::call_backend_with_schema(&prompt, backend, schema).await };
            match answer {
                Ok(text) => {
                    r.raw = text.clone();
                    let facts = crate::memory_prompts::parse_extraction_from(&text, &c.message, with_pictures, crate::memory_prompts::max_facts(slim));
                    r.facts = facts.iter().map(|f| f.fact.clone()).collect();
                    r.titles = facts.iter().map(|f| f.title.clone().unwrap_or_default()).collect();
                    r.dates = facts.iter().map(|f| f.extras.event_date.clone()).collect();
                    r.titles_ok = r.titles.iter().filter(|t| !t.trim().is_empty() && t.chars().count() <= 50).count();
                    r.kept_unasked = c.forbid.iter().filter(|w| r.facts.iter().any(|f| f.to_lowercase().contains(&w.to_lowercase()))).count();
                    sm.kept_unasked += r.kept_unasked;
                    sm.facts_total += facts.len(); sm.titles_ok += r.titles_ok;
                    if c.expected.is_empty() {
                        sm.cases_without_facts += 1;
                        if r.facts.is_empty() { sm.clean += 1; } else { r.junk = r.facts.len(); sm.junk += 1; }
                    } else {
                        sm.cases_with_facts += 1; sm.expected_facts += c.expected.len();
                        let mut used = vec![false; r.facts.len()];
                        for exp in &c.expected {
                            match r.facts.iter().position(|f| matches(f, exp)) {
                                Some(i) => {
                                    r.found += 1; used[i] = true;
                                    if let Some(days) = exp.days_ago {
                                        sm.dates_expected += 1;
                                        let want = (today - chrono::Duration::days(days)).format("%Y-%m-%d").to_string();
                                        if r.dates[i].as_deref() == Some(want.as_str()) { r.dates_ok += 1; sm.dates_ok += 1; } else { r.dates_wrong += 1; sm.dates_wrong += 1; }
                                    }
                                }
                                None => r.missed += 1,
                            }
                        }
                        r.invented = used.iter().filter(|u| !**u).count();
                        sm.found += r.found; sm.missed += r.missed; sm.invented += r.invented;
                    }
                }
                Err(e) => { r.error = Some(e); sm.errors += 1; if c.expected.is_empty() { sm.cases_without_facts += 1 } else { sm.cases_with_facts += 1; sm.expected_facts += c.expected.len(); sm.missed += c.expected.len(); } }
            }
            r.seconds = t.elapsed().as_secs_f32();
            let mark = if r.error.is_some() { "ERR" } else if r.kept_unasked > 0 { "KEPT" } else if c.expected.is_empty() { if r.junk == 0 { "clean" } else { "JUNK" } } else if r.missed == 0 && r.invented == 0 { "ok" } else { "part" };
            let shown: Vec<String> = r.facts.iter().zip(r.titles.iter()).zip(r.dates.iter())
                .map(|((f, t), d)| format!("{} [{}{}]", f, t, d.as_ref().map(|d| format!(", {d}")).unwrap_or_default())).collect();
            println!("  {} {:5} {:4.1}s  {:?}", c.id, mark, r.seconds, shown);
            report.extraction.push(r);
        }

        let slim_rel = std::env::var("MEMORY_BENCH_SLIM").is_ok();
        // MEMORY_BENCH_SKIP_RELATIONSHIPS: extraction only (a prompt change to call 2 leaves call 3 as it was).
        let skip_rel = std::env::var("MEMORY_BENCH_SKIP_RELATIONSHIPS").is_ok();
        for c in cases.relationships.iter().filter(|_| !skip_rel) {
            pause().await;
            let similar: Vec<(i32, String, Option<String>, f32)> = c.existing.iter().map(|e| (e.id, e.content.clone(), e.title.clone(), 0.8)).collect();
            let t = std::time::Instant::now();
            let mut r = RelationshipResult { id: c.id.clone(), expected: c.expected.kind.clone(), ..Default::default() };
            sm.relationship_cases += 1;
            // MEMORY_BENCH_SLIM scores the phone's own relationship step (links only, the
            // slim prompt) instead of the desktop's title+links+extras call (2026-10-28).
            let answer = if slim_rel {
                crate::ask_llm_for_links_only(&c.new_fact, &similar, backend).await.map(|rels| (None, rels, crate::memory_extras::MemoryExtras::default()))
            } else {
                crate::ask_llm_for_relationships(&c.new_fact, &similar, backend).await
            };
            match answer {
                Ok((_title, rels, _extras)) => {
                    let hit = rels.iter().find(|x| x.memory_id() == c.expected.memory_id);
                    let got = hit.map(|x| x.relationship_type().to_string()).unwrap_or_else(|| "none".to_string());
                    r.confidence = hit.and_then(|x| x.confidence());
                    r.got = got.clone();
                    r.correct = got.eq_ignore_ascii_case(&c.expected.kind);
                    if r.correct { sm.relationships_correct += 1; }
                }
                Err(e) => { r.error = Some(e); sm.errors += 1; r.got = "error".into(); }
            }
            r.seconds = t.elapsed().as_secs_f32();
            println!("  {} {} expected {:<11} got {:<11} {:4.1}s", c.id, if r.correct { "ok  " } else { "MISS" }, r.expected, r.got, r.seconds);
            report.relationships.push(r);
        }

        // Confidence floor sweep: how many relationship cases would be right if every link
        // under the floor were treated as "none"? Shows whether a floor helps the local
        // model's habit of linking unrelated facts without costing the real links.
        print!("    floor sweep (correct of {}):", report.relationships.len());
        for floor in [0.0f32, 0.5, 0.6, 0.7, 0.8, 0.9] {
            let ok = report.relationships.iter().filter(|r| {
                let got = if r.got != "none" && r.confidence.map_or(false, |c| c < floor) { "none" } else { r.got.as_str() };
                got.eq_ignore_ascii_case(&r.expected)
            }).count();
            print!("  {:.1}→{}", floor, ok);
        }
        println!();
        let floored = report.relationships.iter().filter(|r| {
            let got = if r.got != "none" && r.confidence.map_or(false, |c| c < crate::LOCAL_LINK_CONFIDENCE_FLOOR) { "none" } else { r.got.as_str() };
            got.eq_ignore_ascii_case(&r.expected)
        }).count();
        println!("    with the app's floor ({:.2}) for on-device models: {} correct", crate::LOCAL_LINK_CONFIDENCE_FLOOR, floored);
        sm.seconds = t_all.elapsed().as_secs_f32();
        println!("--- {} summary: facts found {}/{}, invented {}, junk on {}/{} no-fact messages, titles ok {}/{}, dates ok {}/{}, relationships {}/{} correct, errors {}, {:.0}s",
            short_name(backend), sm.found, sm.expected_facts, sm.invented, sm.junk, sm.cases_without_facts, sm.titles_ok, sm.facts_total, sm.dates_ok, sm.dates_expected, sm.relationships_correct, sm.relationship_cases, sm.errors, sm.seconds);
        if cases.extraction.iter().any(|c| !c.forbid.is_empty()) {
            println!("    kept from a picture without being asked: {} forbidden word(s) in a fact", sm.kept_unasked);
        }
        report.summary = sm.clone();
        let path = format!("{}/{}-{}.json", out_dir, short_name(backend), date);
        std::fs::write(&path, serde_json::to_string_pretty(&report).unwrap()).expect("write report");
        println!("    written to {}", path);
    }
}


/// A second look at each new memory (Matt, 2026-12-12: "would there be any value in having
/// the onboard model check when memories are created if they are correct?"). Reads the
/// reports the bench wrote, asks a judge about every fact in them, and counts: of the
/// facts the case set wanted, how many the judge would drop; of the ones it did not want,
/// how many the judge would drop.
///
///   SECOND_PASS_REPORTS=a.json,b.json SECOND_PASS_SET=cases.json SECOND_PASS_JUDGE=<gguf or provider> \
///   SECOND_PASS_QUESTION=stated|keep cargo test --lib second_pass_trial -- --ignored --nocapture
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn second_pass_trial() {
    load_desktop_env();
    let set = std::env::var("SECOND_PASS_SET").expect("SECOND_PASS_SET");
    let cases: Cases = serde_json::from_str(&std::fs::read_to_string(&set).expect("case file")).expect("case file parses");
    let judge = std::env::var("SECOND_PASS_JUDGE").expect("SECOND_PASS_JUDGE");
    let question = std::env::var("SECOND_PASS_QUESTION").unwrap_or_else(|_| "stated".into());
    let on_device = judge.ends_with(".gguf");
    // A cloud judge is sent a made-up name, never the one in the case file.
    let name = |s: &str| if on_device { s.to_string() } else { s.replace(&cases.subject, "Sam") };
    let subject = name(&cases.subject);
    let (mut good_kept, mut good_dropped, mut bad_kept, mut bad_dropped) = (0, 0, 0, 0);
    for path in std::env::var("SECOND_PASS_REPORTS").expect("SECOND_PASS_REPORTS").split(',') {
        let report: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path.trim()).expect("report")).expect("report parses");
        for r in report["extraction"].as_array().cloned().unwrap_or_default() {
            let Some(case) = cases.extraction.iter().find(|c| Some(c.id.as_str()) == r["id"].as_str()) else { continue };
            for fact in r["facts"].as_array().cloned().unwrap_or_default() {
                let fact = fact.as_str().unwrap_or("").to_string();
                let wanted = case.expected.iter().any(|e| matches(&fact, e));
                let (m, f) = (name(&case.message).replace('"', "'"), name(&fact).replace('"', "'"));
                let prompt = if question == "keep" {
                    format!("{subject} wrote this message to an assistant:\n\"{m}\"\n\nThe assistant is about to keep this note about {subject} for good:\n\"{f}\"\n\nShould the note be kept? Answer no when the note is about something that will be over in a few days, when it only restates a question {subject} asked, when it comes from text {subject} quoted or asked about and is not about {subject}, or when it names a thing only vaguely, such as 'that thing'. Otherwise answer yes. Answer with one word: yes or no.")
                } else {
                    format!("{subject} wrote this message:\n\"{m}\"\n\nThis note was made from it:\n\"{f}\"\n\nDoes the message itself say everything that is in the note? Answer with one word: yes or no.")
                };
                let keep = match crate::call_backend_with_prompt(&prompt, &judge).await {
                    Ok(a) => crate::chat_modes::says_yes(&a),
                    Err(e) => { println!("  judge error: {}", e.chars().take(80).collect::<String>()); true }
                };
                match (wanted, keep) { (true, true) => good_kept += 1, (true, false) => good_dropped += 1, (false, true) => bad_kept += 1, (false, false) => bad_dropped += 1 }
                if !wanted || !keep { println!("  {} {} {}: {}", r["id"].as_str().unwrap_or("?"), if wanted { "WANTED" } else { "unwanted" }, if keep { "kept" } else { "dropped" }, fact.chars().take(110).collect::<String>()); }
            }
        }
    }
    println!("--- second pass ({question}) by {}: wanted kept {good_kept}, wanted dropped {good_dropped}; unwanted dropped {bad_dropped}, unwanted kept {bad_kept}", short_name(&judge));
}
