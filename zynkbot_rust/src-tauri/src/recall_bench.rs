//! Does recall find the right memory? (labs/recall_bench, 2026-10-25.) Questions against
//! a read-only copy of a real memory database, scored by where the first expected memory
//! ranks under the production hybrid formula (cosine, entity boost 0.6/0.4, threshold
//! 0.35). Four ways of embedding each memory are compared in one run, so the question
//! "is the new fact-per-memory pipeline worse at recall than storing the message?" has a
//! number: A the stored embedding (the fact, as the pipeline writes it today), B title +
//! fact, C fact + the first 300 characters of the source message, D the source message
//! alone (what the old pipeline stored and embedded).
//!
//!   RECALL_BENCH_DB=/path/copy.db LD_LIBRARY_PATH=lib/vosk \
//!   cargo test --features cuda --lib recall_bench -- --ignored --nocapture
//!
//! RECALL_BENCH_SET overrides the case file; RECALL_BENCH_OUT the results folder
//! (default ~/Documents/Zynk_related/recall_bench).
#![cfg(test)]

use std::collections::HashMap;

#[derive(serde::Deserialize)]
struct Case { q: String, expect: Vec<i32> }
#[derive(serde::Deserialize)]
struct Set { user_id: String, cases: Vec<Case> }

struct Row { id: i32, title: Option<String>, content: String, original_text: Option<String>, entities: Option<String>, stored: Option<Vec<f32>> }

/// The app's own rule for a question's names against a memory's names. Until 2026-12-23
/// this file kept a copy of it, which would have stayed behind when the rule changed.
fn entity_overlap(entities_json: &Option<String>, query_entities: &[String]) -> f64 {
    crate::memory::entity_overlap_score_pub(entities_json, query_entities)
}

fn rank_of(scores: &[(i32, f64)], expect: &[i32]) -> Option<usize> {
    scores.iter().position(|(id, _)| expect.contains(id)).map(|p| p + 1)
}

#[tokio::test]
#[ignore]
async fn recall_bench() {
    let db = std::env::var("RECALL_BENCH_DB").expect("RECALL_BENCH_DB");
    let set_path = std::env::var("RECALL_BENCH_SET").unwrap_or_else(|_| "../../labs/recall_bench/cases.json".into());
    let out_dir = std::env::var("RECALL_BENCH_OUT").map(std::path::PathBuf::from)
        .unwrap_or_else(|_| dirs::home_dir().unwrap().join("Documents/Zynk_related/recall_bench"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let mut set: Set = serde_json::from_str(&std::fs::read_to_string(&set_path).expect("case file")).expect("case json");
    // RECALL_BENCH_MAP: old memory id -> the ids of the facts that replaced it (memory_refactor
    // apply mode writes it); an expected old id then counts any of its replacements as a hit.
    if let Ok(mp) = std::env::var("RECALL_BENCH_MAP") {
        let map: std::collections::BTreeMap<i32, Vec<i32>> = serde_json::from_str(&std::fs::read_to_string(&mp).expect("map file")).expect("map json");
        for c in &mut set.cases { let extra: Vec<i32> = c.expect.iter().filter_map(|id| map.get(id)).flatten().copied().collect(); c.expect.extend(extra); }
    }

    let pool = sqlx::SqlitePool::connect(&format!("sqlite:{}?mode=ro", db)).await.expect("db");
    let raw: Vec<(i32, Option<String>, String, Option<String>, Option<String>, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT id, title, content, original_text, entities_detected, embedding FROM memories \
         WHERE user_id = ? AND (temporal_status IS NULL OR temporal_status != 'superseded')")
        .bind(&set.user_id).fetch_all(&pool).await.expect("rows");
    let rows: Vec<Row> = raw.into_iter().map(|(id, title, content, original_text, entities, emb)| Row {
        id, title, content, original_text, entities, stored: emb.map(|b| crate::memory::blob_to_f32_pub(&b)),
    }).collect();
    println!("{} memories", rows.len());

    // Variant texts
    let text_b: Vec<String> = rows.iter().map(|r| match &r.title { Some(t) if !t.is_empty() => format!("{}. {}", t, r.content), _ => r.content.clone() }).collect();
    let text_c: Vec<String> = rows.iter().map(|r| {
        let src = r.original_text.clone().unwrap_or_default();
        let src: String = src.chars().take(300).collect();
        if src.trim().is_empty() || src.trim() == r.content.trim() { r.content.clone() } else { format!("{} {}", r.content, src) }
    }).collect();
    let text_d: Vec<String> = rows.iter().map(|r| r.original_text.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| r.content.clone())).collect();
    let text_a_check: Vec<String> = rows.iter().map(|r| r.content.clone()).collect();

    let embed = |texts: Vec<String>| crate::llm::local_embeddings::generate_local_embeddings_batch(texts, Some(16)).expect("embed");
    let t0 = std::time::Instant::now();
    let emb_a_fresh = embed(text_a_check);
    let emb_b = embed(text_b);
    let emb_c = embed(text_c);
    let emb_d = embed(text_d);
    println!("embedded 4 x {} texts in {:.1}s", rows.len(), t0.elapsed().as_secs_f32());

    // Sanity: the stored embedding should equal a fresh embedding of the content.
    let mut same = 0; let mut checked = 0;
    for (i, r) in rows.iter().enumerate() {
        if let Some(s) = &r.stored { checked += 1; if crate::llm::local_embeddings::cosine_similarity(s, &emb_a_fresh[i]) > 0.98 { same += 1; } }
    }
    println!("stored embedding == embed(content) for {}/{} memories", same, checked);

    let variants: Vec<(&str, Vec<Option<Vec<f32>>>)> = vec![
        ("A stored fact", rows.iter().map(|r| r.stored.clone()).collect()),
        ("B title+fact", emb_b.into_iter().map(Some).collect()),
        ("C fact+source", emb_c.into_iter().map(Some).collect()),
        ("D source only", emb_d.into_iter().map(Some).collect()),
    ];

    let enhancer = crate::nlp_enhancer::NLPEnhancer::new();
    let mut table = String::new();
    table.push_str("| # | question | A | A @0.25 | B | B @0.25 | C | C @0.25 | D | D @0.25 |\n|---|---|---|---|---|---|---|---|---|---|\n");
    let mut hits: HashMap<&str, (usize, usize, f64)> = HashMap::new(); // hit@4, hit@10, sum reciprocal rank
    let mut scored_cases = 0usize;
    for (ci, case) in set.cases.iter().enumerate() {
        if case.expect.is_empty() { continue; }
        scored_cases += 1;
        let qe = crate::llm::local_embeddings::generate_local_embedding(&case.q).expect("q embed");
        let ents: Vec<String> = enhancer.extract_entities(&case.q).into_iter().map(|e| e.word.to_lowercase()).filter(|e| e.len() > 1).collect();
        let mut cells = Vec::new();
        for (name, embs, threshold) in variants.iter().flat_map(|(n, e)| [(n.to_string(), e, 0.35f64), (format!("{} @0.25", n), e, 0.25f64)]) {
            let name: &str = Box::leak(name.into_boxed_str());
            let mut scores: Vec<(i32, f64)> = rows.iter().enumerate().filter_map(|(i, r)| {
                let semantic = embs[i].as_ref().map(|e| crate::llm::local_embeddings::cosine_similarity(&qe, e) as f64).unwrap_or(0.0);
                let entity = entity_overlap(&r.entities, &ents);
                let score = if entity > 0.0 { entity * 0.6 + semantic * 0.4 } else { semantic };
                if score >= threshold || entity > 0.0 { Some((r.id, score)) } else { None }
            }).collect();
            scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            let rank = rank_of(&scores, &case.expect);
            let e = hits.entry(name).or_insert((0, 0, 0.0));
            if let Some(rk) = rank { if rk <= 4 { e.0 += 1; } if rk <= 10 { e.1 += 1; } e.2 += 1.0 / rk as f64; }
            cells.push(rank.map(|r| r.to_string()).unwrap_or_else(|| "–".into()));
        }
        table.push_str(&format!("| {} | {} | {} |\n", ci + 1, case.q, cells.join(" | ")));
    }
    let mut summary = String::new();
    summary.push_str("| variant | found in top 4 (phone) | found in top 10 (cloud) | mean reciprocal rank |\n|---|---|---|---|\n");
    let names: Vec<String> = variants.iter().flat_map(|(n, _)| [n.to_string(), format!("{} @0.25", n)]).collect();
    for name in &names {
        let (h4, h10, mrr) = hits[name.as_str()];
        summary.push_str(&format!("| {} | {}/{} | {}/{} | {:.2} |\n", name, h4, scored_cases, h10, scored_cases, mrr / scored_cases as f64));
    }
    let report = format!("# Recall bench {}\n\n{} memories in the database copy; {} scored questions. Rank of the first expected memory under the production hybrid formula (cosine, entity boost, threshold 0.35); – means not returned at all.\n\n## Summary\n\n{}\n## Per question (rank)\n\n{}\n\nStored embedding equals a fresh embedding of the content for {}/{} memories (format check).\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M"), rows.len(), scored_cases, summary, table, same, checked);
    println!("\n{}", report);
    let path = out_dir.join(format!("RESULTS_{}.md", chrono::Local::now().format("%Y-%m-%d")));
    std::fs::write(&path, &report).unwrap();
    println!("written {}", path.display());
}

/// Does the 60/40 name-versus-meaning weighting earn its place? (Matt, 2026-10-26: "an
/// arbitrary test decision" nine months ago, never measured.) Same database copy, same
/// questions and stored embeddings as `recall_bench`; only the scoring formula varies.
///
///   RECALL_BENCH_DB=/path/copy.db [RECALL_BENCH_MAP=...] LD_LIBRARY_PATH=lib/vosk \
///   cargo test --features cuda --lib weight_bench -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn weight_bench() {
    let db = std::env::var("RECALL_BENCH_DB").expect("RECALL_BENCH_DB");
    let set_path = std::env::var("RECALL_BENCH_SET").unwrap_or_else(|_| "../../labs/recall_bench/cases.json".into());
    let out_dir = std::env::var("RECALL_BENCH_OUT").map(std::path::PathBuf::from)
        .unwrap_or_else(|_| dirs::home_dir().unwrap().join("Documents/Zynk_related/recall_bench"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let mut set: Set = serde_json::from_str(&std::fs::read_to_string(&set_path).expect("case file")).expect("case json");
    if let Ok(mp) = std::env::var("RECALL_BENCH_MAP") {
        let map: std::collections::BTreeMap<i32, Vec<i32>> = serde_json::from_str(&std::fs::read_to_string(&mp).expect("map file")).expect("map json");
        for c in &mut set.cases { let extra: Vec<i32> = c.expect.iter().filter_map(|id| map.get(id)).flatten().copied().collect(); c.expect.extend(extra); }
    }
    let pool = sqlx::SqlitePool::connect(&format!("sqlite:{}?mode=ro", db)).await.expect("db");
    let raw: Vec<(i32, Option<String>, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT id, entities_detected, embedding FROM memories \
         WHERE user_id = ? AND (temporal_status IS NULL OR temporal_status != 'superseded') \
         AND (expires_at IS NULL OR substr(expires_at, 1, 10) >= date('now'))")
        .bind(&set.user_id).fetch_all(&pool).await.expect("rows");
    let rows: Vec<(i32, Option<String>, Option<Vec<f32>>)> = raw.into_iter()
        .map(|(id, ents, emb)| (id, ents, emb.map(|b| crate::memory::blob_to_f32_pub(&b)))).collect();

    // (name, score given entity overlap e and cosine s, include regardless of threshold when e > 0)
    type Formula = (&'static str, fn(f64, f64) -> f64, bool);
    let formulas: Vec<Formula> = vec![
        ("current 60/40",            |e, s| if e > 0.0 { 0.6 * e + 0.4 * s } else { s }, true),
        ("current, no forced entry", |e, s| if e > 0.0 { 0.6 * e + 0.4 * s } else { s }, false),
        ("never hurts: max(s, 60/40)", |e, s| if e > 0.0 { s.max(0.6 * e + 0.4 * s) } else { s }, true),
        ("meaning only",             |_, s| s, false),
        ("meaning + 0.3 x names",    |e, s| s + 0.3 * e, true),
        ("meaning + 0.6 x names",    |e, s| s + 0.6 * e, true),
        ("blend 30/70",              |e, s| if e > 0.0 { 0.3 * e + 0.7 * s } else { s }, true),
    ];
    const THRESHOLD: f64 = 0.35;

    let enhancer = crate::nlp_enhancer::NLPEnhancer::new();
    let mut table = String::from("| # | question | names found in the question | ");
    table.push_str(&formulas.iter().map(|f| f.0).collect::<Vec<_>>().join(" | "));
    table.push_str(" |\n|---|---|---|");
    table.push_str(&"---|".repeat(formulas.len()));
    table.push('\n');
    let mut hits: Vec<(usize, usize, f64)> = vec![(0, 0, 0.0); formulas.len()];
    let mut named_hits: Vec<(usize, usize, f64)> = vec![(0, 0, 0.0); formulas.len()];
    let mut scored_cases = 0usize;
    let mut named_cases = 0usize;
    for (ci, case) in set.cases.iter().enumerate() {
        if case.expect.is_empty() { continue; }
        scored_cases += 1;
        let qe = crate::llm::local_embeddings::generate_local_embedding(&case.q).expect("q embed");
        let ents: Vec<String> = enhancer.extract_entities(&case.q).into_iter().map(|e| e.word.to_lowercase()).filter(|e| e.len() > 1).collect();
        let named = !ents.is_empty();
        if named { named_cases += 1; }
        let mut cells = Vec::new();
        for (fi, (_, f, forced)) in formulas.iter().enumerate() {
            let mut scores: Vec<(i32, f64)> = rows.iter().filter_map(|(id, stored_ents, emb)| {
                let s = emb.as_ref().map(|e| crate::llm::local_embeddings::cosine_similarity(&qe, e) as f64).unwrap_or(0.0);
                let e = entity_overlap(stored_ents, &ents);
                let score = f(e, s);
                if score >= THRESHOLD || (*forced && e > 0.0) { Some((*id, score)) } else { None }
            }).collect();
            scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            let rank = rank_of(&scores, &case.expect);
            if let Some(rk) = rank {
                for h in [&mut hits[fi]].into_iter().chain(if named { Some(&mut named_hits[fi]) } else { None }) {
                    if rk <= 4 { h.0 += 1; } if rk <= 10 { h.1 += 1; } h.2 += 1.0 / rk as f64;
                }
            }
            cells.push(rank.map(|r| r.to_string()).unwrap_or_else(|| "–".into()));
        }
        table.push_str(&format!("| {} | {} | {} | {} |\n", ci + 1, case.q, ents.join(", "), cells.join(" | ")));
    }
    let summarise = |hits: &Vec<(usize, usize, f64)>, n: usize| {
        let mut s = String::from("| formula | found in top 4 (phone) | found in top 10 (cloud) | mean reciprocal rank |\n|---|---|---|---|\n");
        for (fi, f) in formulas.iter().enumerate() {
            let (h4, h10, mrr) = hits[fi];
            s.push_str(&format!("| {} | {}/{} | {}/{} | {:.2} |\n", f.0, h4, n, h10, n, if n > 0 { mrr / n as f64 } else { 0.0 }));
        }
        s
    };
    let report = format!(
        "# Weight bench {}\n\n{} memories in the database copy; {} scored questions, {} of them with a name the name-finder picked up. \
         Rank of the first expected memory under each scoring formula (e = share of the question's names found in the memory, s = cosine; threshold {}).\n\n\
         ## All questions\n\n{}\n## Questions with a name only\n\n{}\n## Per question (rank)\n\n{}",
        chrono::Local::now().format("%Y-%m-%d %H:%M"), rows.len(), scored_cases, named_cases, THRESHOLD,
        summarise(&hits, scored_cases), summarise(&named_hits, named_cases), table);
    println!("\n{}", report);
    let path = out_dir.join(format!("WEIGHTS_{}.md", chrono::Local::now().format("%Y-%m-%d")));
    std::fs::write(&path, &report).unwrap();
    println!("written {}", path.display());
}

/// Do the question's hints (the namespace its words point at, its words against the
/// memory's tags) help recall, and at what weight? Same database copy and questions as
/// `recall_bench`, stored embeddings only; the formula is `memory::hybrid_score` with the
/// hint weights varied. The six family questions added 2026-11-04 have no name in them,
/// which is where the hints should matter; the other forty must not get worse.
///
///   RECALL_BENCH_DB=/path/copy.db LD_LIBRARY_PATH=lib/vosk \
///   cargo test --features cuda --lib hint_bench -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn hint_bench() {
    let db = std::env::var("RECALL_BENCH_DB").expect("RECALL_BENCH_DB");
    let set_path = std::env::var("RECALL_BENCH_SET").unwrap_or_else(|_| "../../labs/recall_bench/cases.json".into());
    let out_dir = std::env::var("RECALL_BENCH_OUT").map(std::path::PathBuf::from)
        .unwrap_or_else(|_| dirs::home_dir().unwrap().join("Documents/Zynk_related/recall_bench"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let set: Set = serde_json::from_str(&std::fs::read_to_string(&set_path).expect("case file")).expect("case json");
    let pool = sqlx::SqlitePool::connect(&format!("sqlite:{}?mode=ro", db)).await.expect("db");
    let raw: Vec<(i32, Option<String>, String, Option<String>, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT id, entities_detected, namespace, tags, embedding FROM memories \
         WHERE user_id = ? AND (temporal_status IS NULL OR temporal_status != 'superseded') \
         AND (expires_at IS NULL OR substr(expires_at, 1, 10) >= date('now'))")
        .bind(&set.user_id).fetch_all(&pool).await.expect("rows");
    let rows: Vec<(i32, Option<String>, String, Option<String>, Option<Vec<f32>>)> = raw.into_iter()
        .map(|(id, ents, ns, tags, emb)| (id, ents, ns, tags, emb.map(|b| crate::memory::blob_to_f32_pub(&b)))).collect();

    // (name, namespace boost, tag weight, namespace admission: how far under the threshold
    // a memory in a named namespace is still let in, without being moved up)
    let settings: Vec<(&str, f64, f64, f64)> = vec![
        ("no hints (before)", 0.0, 0.0, 0.0),
        ("tags 0.25", 0.0, 0.25, 0.0),
        ("tags 0.30", 0.0, 0.30, 0.0),
        ("ns admit 0.15 + tags 0.25", 0.0, 0.25, 0.15),
        ("ns 0.05 + tags 0.25", 0.05, 0.25, 0.0),
        ("ns 0.05 + admit 0.10 + tags 0.25", 0.05, 0.25, 0.10),
        ("ns 0.15 + tags 0.25", 0.15, 0.25, 0.0),
        ("ns 0.20 + tags 0.30", 0.20, 0.30, 0.0),
    ];
    const THRESHOLD: f64 = 0.35;

    let enhancer = crate::nlp_enhancer::NLPEnhancer::new();
    let mut table = String::from("| # | question | names | namespaces | words | ");
    table.push_str(&settings.iter().map(|f| f.0).collect::<Vec<_>>().join(" | "));
    table.push_str(" |\n|---|---|---|---|---|");
    table.push_str(&"---|".repeat(settings.len()));
    table.push('\n');
    let mut hits: Vec<(usize, usize, f64)> = vec![(0, 0, 0.0); settings.len()];
    let mut topic_hits: Vec<(usize, usize, f64)> = vec![(0, 0, 0.0); settings.len()];
    let mut scored_cases = 0usize;
    let mut topic_cases = 0usize;
    for (ci, case) in set.cases.iter().enumerate() {
        if case.expect.is_empty() { continue; }
        scored_cases += 1;
        let qe = crate::llm::local_embeddings::generate_local_embedding(&case.q).expect("q embed");
        let ents: Vec<String> = enhancer.extract_entities(&case.q).into_iter().map(|e| e.word.to_lowercase()).filter(|e| e.len() > 1).collect();
        let hints = crate::memory::query_hints(&case.q);
        let topic = ents.is_empty() && !hints.namespaces.is_empty();
        if topic { topic_cases += 1; }
        let mut cells = Vec::new();
        for (si, (_, ns_boost, tag_w, admit)) in settings.iter().enumerate() {
            let mut scores: Vec<(i32, f64)> = rows.iter().filter_map(|(id, stored_ents, ns, tags, emb)| {
                let s = emb.as_ref().map(|e| crate::llm::local_embeddings::cosine_similarity(&qe, e) as f64).unwrap_or(0.0);
                let e = entity_overlap(stored_ents, &ents);
                let ns_hit = hints.namespaces.iter().any(|n| n == ns);
                let t = crate::memory::tag_overlap_score_pub(tags, &hints.words);
                let score = crate::memory::hybrid_score(s, e, ns_hit, t, *ns_boost, *tag_w);
                let line = if ns_hit { THRESHOLD - admit } else { THRESHOLD };
                if score >= line || e > 0.0 { Some((*id, score)) } else { None }
            }).collect();
            scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            let rank = rank_of(&scores, &case.expect);
            if let Some(rk) = rank {
                for h in [&mut hits[si]].into_iter().chain(if topic { Some(&mut topic_hits[si]) } else { None }) {
                    if rk <= 4 { h.0 += 1; } if rk <= 10 { h.1 += 1; } h.2 += 1.0 / rk as f64;
                }
            }
            cells.push(rank.map(|r| r.to_string()).unwrap_or_else(|| "–".into()));
        }
        table.push_str(&format!("| {} | {} | {} | {} | {} | {} |\n", ci + 1, case.q, ents.join(", "),
            hints.namespaces.join(", "), hints.words.join(", "), cells.join(" | ")));
    }
    let summarise = |hits: &Vec<(usize, usize, f64)>, n: usize| {
        let mut s = String::from("| setting | found in top 4 (phone) | found in top 10 (cloud) | mean reciprocal rank |\n|---|---|---|---|\n");
        for (si, f) in settings.iter().enumerate() {
            let (h4, h10, mrr) = hits[si];
            s.push_str(&format!("| {} | {}/{} | {}/{} | {:.2} |\n", f.0, h4, n, h10, n, if n > 0 { mrr / n as f64 } else { 0.0 }));
        }
        s
    };
    let report = format!(
        "# Hint bench {}\n\n{} memories in the database copy; {} scored questions, {} of them topic questions (no name, a namespace in the words). \
         Rank of the first expected memory when the namespace boost and the tag weight are added to the hybrid score (threshold {}); – means not returned at all.\n\n\
         ## All questions\n\n{}\n## Topic questions only\n\n{}\n## Per question (rank)\n\n{}",
        chrono::Local::now().format("%Y-%m-%d %H:%M"), rows.len(), scored_cases, topic_cases, THRESHOLD,
        summarise(&hits, scored_cases), summarise(&topic_hits, topic_cases), table);
    println!("\n{}", report);
    let tag = std::env::var("RECALL_BENCH_TAG").unwrap_or_default();
    let path = out_dir.join(format!("HINTS_{}{}.md", chrono::Local::now().format("%Y-%m-%d"), tag));
    std::fs::write(&path, &report).unwrap();
    println!("written {}", path.display());
}

/// Does searching a long message by its parts find what the whole misses? (2026-11-12,
/// after a 114-word hair-care question recalled nothing on the phone.) Same database copy
/// and questions as `hint_bench`, the shipped formula (namespace 0.05, tags 0.25, threshold
/// 0.35), two settings: the message alone, and the message with its parts from
/// `memory::recall_chunks` where a memory's meaning score is its best against any of them.
/// Reported for all questions and for the long ones (LONG_MESSAGE_WORDS and over).
///
///   RECALL_BENCH_DB=/path/copy.db LD_LIBRARY_PATH=lib/vosk \
///   cargo test --features cuda --lib chunk_bench -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn chunk_bench() {
    let db = std::env::var("RECALL_BENCH_DB").expect("RECALL_BENCH_DB");
    let set_path = std::env::var("RECALL_BENCH_SET").unwrap_or_else(|_| "../../labs/recall_bench/cases.json".into());
    let out_dir = std::env::var("RECALL_BENCH_OUT").map(std::path::PathBuf::from)
        .unwrap_or_else(|_| dirs::home_dir().unwrap().join("Documents/Zynk_related/recall_bench"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let set: Set = serde_json::from_str(&std::fs::read_to_string(&set_path).expect("case file")).expect("case json");
    let pool = sqlx::SqlitePool::connect(&format!("sqlite:{}?mode=ro", db)).await.expect("db");
    let raw: Vec<(i32, Option<String>, String, Option<String>, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT id, entities_detected, namespace, tags, embedding FROM memories \
         WHERE user_id = ? AND (temporal_status IS NULL OR temporal_status != 'superseded') \
         AND (expires_at IS NULL OR substr(expires_at, 1, 10) >= date('now'))")
        .bind(&set.user_id).fetch_all(&pool).await.expect("rows");
    let rows: Vec<(i32, Option<String>, String, Option<String>, Option<Vec<f32>>)> = raw.into_iter()
        .map(|(id, ents, ns, tags, emb)| (id, ents, ns, tags, emb.map(|b| crate::memory::blob_to_f32_pub(&b)))).collect();

    // (name, how the message's similarity and its best part's are joined)
    type Combine = (&'static str, fn(f64, f64) -> f64);
    let settings: Vec<Combine> = vec![
        ("message alone (before)", |w, _p| w),
        ("best of message and parts", |w, p| w.max(p)),
        ("best of message and 0.9 x parts", |w, p| w.max(0.9 * p)),
        ("mean of message and best part", |w, p| (w + p) / 2.0),
        ("shipped (memory::combine_similarity)", crate::memory::combine_similarity),
    ];
    const THRESHOLD: f64 = 0.35;
    let enhancer = crate::nlp_enhancer::NLPEnhancer::new();
    let mut table = String::from("| # | words | parts | question | ");
    table.push_str(&settings.iter().map(|f| f.0).collect::<Vec<_>>().join(" | "));
    table.push_str(" |\n|---|---|---|---|");
    table.push_str(&"---|".repeat(settings.len()));
    table.push('\n');
    let mut hits: Vec<(usize, usize, f64)> = vec![(0, 0, 0.0); settings.len()];
    let mut long_hits: Vec<(usize, usize, f64)> = vec![(0, 0, 0.0); settings.len()];
    let mut scored_cases = 0usize;
    let mut long_cases = 0usize;
    let mut embed_seconds = 0f32;
    for (ci, case) in set.cases.iter().enumerate() {
        if case.expect.is_empty() { continue; }
        scored_cases += 1;
        let words = case.q.split_whitespace().count();
        let long = words >= crate::memory::LONG_MESSAGE_WORDS;
        if long { long_cases += 1; }
        let qe = crate::llm::local_embeddings::generate_local_embedding(&case.q).expect("q embed");
        let parts = crate::memory::recall_chunks(&case.q);
        let n_parts = parts.len();
        let t = std::time::Instant::now();
        let part_embs = if parts.is_empty() { Vec::new() } else { crate::llm::local_embeddings::generate_local_embeddings_batch(parts, Some(8)).expect("part embed") };
        embed_seconds += t.elapsed().as_secs_f32();
        let ents: Vec<String> = enhancer.extract_entities(&case.q).into_iter().map(|e| e.word.to_lowercase()).filter(|e| e.len() > 1).collect();
        let hints = crate::memory::query_hints(&case.q);
        let mut cells = Vec::new();
        for (si, (_, combine)) in settings.iter().enumerate() {
            let mut scores: Vec<(i32, f64)> = rows.iter().filter_map(|(id, stored_ents, ns, tags, emb)| {
                let s = emb.as_ref().map(|e| {
                    let whole = crate::llm::local_embeddings::cosine_similarity(&qe, e) as f64;
                    if part_embs.is_empty() { whole } else {
                        let best_part = part_embs.iter().map(|p| crate::llm::local_embeddings::cosine_similarity(p, e) as f64).fold(f64::MIN, f64::max);
                        combine(whole, best_part)
                    }
                }).unwrap_or(0.0);
                let e = entity_overlap(stored_ents, &ents);
                let ns_hit = hints.namespaces.iter().any(|n| n == ns);
                let t = crate::memory::tag_overlap_score_pub(tags, &hints.words);
                let score = crate::memory::hybrid_score(s, e, ns_hit, t, crate::memory::NAMESPACE_BOOST, crate::memory::TAG_WEIGHT);
                if score >= THRESHOLD || e > 0.0 { Some((*id, score)) } else { None }
            }).collect();
            scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            let rank = rank_of(&scores, &case.expect);
            if let Some(rk) = rank {
                for h in [&mut hits[si]].into_iter().chain(if long { Some(&mut long_hits[si]) } else { None }) {
                    if rk <= 4 { h.0 += 1; } if rk <= 10 { h.1 += 1; } h.2 += 1.0 / rk as f64;
                }
            }
            cells.push(rank.map(|r| r.to_string()).unwrap_or_else(|| "–".into()));
        }
        let shown: String = case.q.chars().take(90).collect();
        table.push_str(&format!("| {} | {} | {} | {} | {} |\n", ci + 1, words, n_parts, shown, cells.join(" | ")));
    }
    let summarise = |hits: &Vec<(usize, usize, f64)>, n: usize| {
        let mut s = String::from("| setting | found in top 4 (phone) | found in top 10 (cloud) | mean reciprocal rank |\n|---|---|---|---|\n");
        for (si, (name, _)) in settings.iter().enumerate() {
            let (h4, h10, mrr) = hits[si];
            s.push_str(&format!("| {} | {}/{} | {}/{} | {:.2} |\n", name, h4, n, h10, n, if n > 0 { mrr / n as f64 } else { 0.0 }));
        }
        s
    };
    let report = format!(
        "# Chunk bench {}\n\n{} memories in the database copy; {} scored questions, {} of them long ({} words or more). \
         Rank of the first expected memory under the shipped formula when the message is searched alone and when its parts are searched too; – means not returned at all. \
         Embedding the parts took {:.1}s in all on this machine.\n\n\
         ## All questions\n\n{}\n## Long questions only\n\n{}\n## Per question (rank)\n\n{}",
        chrono::Local::now().format("%Y-%m-%d %H:%M"), rows.len(), scored_cases, long_cases, crate::memory::LONG_MESSAGE_WORDS, embed_seconds,
        summarise(&hits, scored_cases), summarise(&long_hits, long_cases), table);
    println!("\n{}", report);
    let tag = std::env::var("RECALL_BENCH_TAG").unwrap_or_default();
    let path = out_dir.join(format!("CHUNKS_{}{}.md", chrono::Local::now().format("%Y-%m-%d"), tag));
    std::fs::write(&path, &report).unwrap();
    println!("written {}", path.display());
}

/// Would a tighter cut on recall lose a memory that is needed, and how many would then go
/// along with a question? (Matt, 2026-12-19, on seeing 38 recalled memories of which a
/// good third had no bearing on what he had asked.) The shipped search keeps every memory
/// that scores 0.35 or shares a name with the question and sends the best 30 to a cloud
/// model, so with a thousand memories the 30 places are nearly always full. Same database
/// copy, questions and formula as `chunk_bench`'s shipped setting; only the cut varies.
/// For each cut: how many memories are sent, on how many questions the first expected
/// memory is no longer among them, and what share of all expected memories is kept.
/// Numbers only; nothing in the app reads this.
///
///   RECALL_BENCH_DB=/path/copy.db [RECALL_BENCH_SET=...] [RECALL_BENCH_TAG=_name] LD_LIBRARY_PATH=lib/vosk \
///   cargo test --features cuda --lib cut_bench -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn cut_bench() {
    let db = std::env::var("RECALL_BENCH_DB").expect("RECALL_BENCH_DB");
    let set_path = std::env::var("RECALL_BENCH_SET").unwrap_or_else(|_| "../../labs/recall_bench/cases.json".into());
    let out_dir = std::env::var("RECALL_BENCH_OUT").map(std::path::PathBuf::from)
        .unwrap_or_else(|_| dirs::home_dir().unwrap().join("Documents/Zynk_related/recall_bench"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let set: Set = serde_json::from_str(&std::fs::read_to_string(&set_path).expect("case file")).expect("case json");
    let pool = sqlx::SqlitePool::connect(&format!("sqlite:{}?mode=ro", db)).await.expect("db");
    // The candidates of `memory::hybrid_search_multi`, for this user.
    let raw: Vec<(i32, Option<String>, String, Option<String>, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT id, entities_detected, namespace, tags, embedding FROM memories \
         WHERE user_id = ? AND (embedding IS NOT NULL OR (entities_detected IS NOT NULL AND entities_detected != '[]')) \
         AND (temporal_status IS NULL OR temporal_status NOT IN ('superseded', 'completed')) \
         AND (expires_at IS NULL OR substr(expires_at, 1, 10) >= date('now'))")
        .bind(&set.user_id).fetch_all(&pool).await.expect("rows");
    let rows: Vec<(i32, Option<String>, String, Option<String>, Option<Vec<f32>>)> = raw.into_iter()
        .map(|(id, ents, ns, tags, emb)| (id, ents, ns, tags, emb.map(|b| crate::memory::blob_to_f32_pub(&b)))).collect();

    const SENT: usize = 30; // what a cloud model is sent at most (chat.rs, conversation_engine.rs)
    const FLOOR: f64 = 0.35; // memory::hybrid_search_multi
    // (name, how many of the sorted scores stay)
    type Cut = (String, Box<dyn Fn(&[f64]) -> usize>);
    let at_least = |k: usize, n: usize, len: usize| n.max(k).min(len);
    let mut cuts: Vec<Cut> = vec![("as shipped: the best 30".into(), Box::new(|s: &[f64]| s.len()))];
    for n in [20usize, 15, 10] { cuts.push((format!("the best {n}"), Box::new(move |s: &[f64]| s.len().min(n)))); }
    for f in [0.40f64, 0.45, 0.50, 0.55] { cuts.push((format!("score {f:.2} or more"), Box::new(move |s: &[f64]| s.iter().filter(|x| **x >= f).count()))); }
    for g in [0.30f64, 0.25, 0.20, 0.15, 0.10] { cuts.push((format!("within {g:.2} of the best"), Box::new(move |s: &[f64]| s.iter().filter(|x| **x >= s[0] - g).count()))); }
    for r in [0.60f64, 0.70, 0.80] { cuts.push((format!("{:.0}% of the best or more", r * 100.0), Box::new(move |s: &[f64]| s.iter().filter(|x| **x >= s[0] * r).count()))); }
    for (g, k) in [(0.20f64, 8usize), (0.15, 8), (0.20, 5), (0.15, 5), (0.10, 5)] {
        cuts.push((format!("within {g:.2} of the best, never fewer than {k}"), Box::new(move |s: &[f64]| at_least(k, s.iter().filter(|x| **x >= s[0] - g).count(), s.len()))));
    }

    struct Tally { sent: Vec<usize>, first_lost: usize, any_lost: usize, expected_kept: usize }
    let mut tallies: Vec<Tally> = cuts.iter().map(|_| Tally { sent: Vec::new(), first_lost: 0, any_lost: 0, expected_kept: 0 }).collect();
    let enhancer = crate::nlp_enhancer::NLPEnhancer::new();
    let (mut asked, mut labeled, mut first_in_30, mut expected_in_30) = (0usize, 0usize, 0usize, 0usize);
    let (mut passed_total, mut full) = (0usize, 0usize);
    let mut shape: Vec<[f64; 4]> = Vec::new(); // score at rank 1, 10, 20, 30
    let mut per_question = String::from("| # | pass the bar | best | at 10 | at 20 | at 30 | first expected at | expected among the 30 |\n|---|---|---|---|---|---|---|---|\n");
    for (ci, case) in set.cases.iter().enumerate() {
        asked += 1;
        let qe = crate::llm::local_embeddings::generate_local_embedding(&case.q).expect("q embed");
        let parts = crate::memory::recall_chunks(&case.q);
        let mut queries = vec![qe];
        if !parts.is_empty() { queries.extend(crate::llm::local_embeddings::generate_local_embeddings_batch(parts, Some(8)).expect("part embed")); }
        let ents: Vec<String> = enhancer.extract_entities(&case.q).into_iter().map(|e| e.word.to_lowercase()).filter(|e| e.len() > 1).collect();
        let hints = crate::memory::query_hints(&case.q);
        let mut scored: Vec<(i32, f64)> = rows.iter().filter_map(|(id, stored_ents, ns, tags, emb)| {
            let semantic = emb.as_ref().map(|e| crate::memory::best_similarity(&queries, e)).unwrap_or(0.0);
            let entity = entity_overlap(stored_ents, &ents);
            let ns_hit = hints.namespaces.iter().any(|n| n == ns);
            let t = crate::memory::tag_overlap_score_pub(tags, &hints.words);
            let score = crate::memory::hybrid_score(semantic, entity, ns_hit, t, crate::memory::NAMESPACE_BOOST, crate::memory::TAG_WEIGHT);
            if score >= FLOOR || entity > 0.0 { Some((*id, score)) } else { None }
        }).collect();
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        passed_total += scored.len();
        let top: Vec<(i32, f64)> = scored.iter().take(SENT).cloned().collect();
        if top.len() == SENT { full += 1; }
        let scores: Vec<f64> = top.iter().map(|x| x.1).collect();
        let at = |r: usize| scores.get(r - 1).copied().unwrap_or(f64::NAN);
        if !scores.is_empty() { shape.push([at(1), at(10), at(20), at(30)]); }
        let first = top.iter().position(|(id, _)| case.expect.contains(id));
        let expected_here: Vec<usize> = top.iter().enumerate().filter(|(_, (id, _))| case.expect.contains(id)).map(|(i, _)| i).collect();
        if !case.expect.is_empty() { labeled += 1; }
        if first.is_some() { first_in_30 += 1; }
        expected_in_30 += expected_here.len();
        for (ti, (_, keep)) in cuts.iter().enumerate() {
            let k = if scores.is_empty() { 0 } else { keep(&scores) };
            let t = &mut tallies[ti];
            t.sent.push(k);
            if let Some(f) = first { if f >= k { t.first_lost += 1; } }
            let kept = expected_here.iter().filter(|i| **i < k).count();
            t.expected_kept += kept;
            if kept < expected_here.len() { t.any_lost += 1; }
        }
        per_question.push_str(&format!("| {} | {} | {:.2} | {:.2} | {:.2} | {:.2} | {} | {} |\n", ci + 1, scored.len(), at(1), at(10), at(20), at(30),
            first.map(|f| (f + 1).to_string()).unwrap_or_else(|| if case.expect.is_empty() { "no label".into() } else { "not among them".into() }), expected_here.len()));
    }
    let mean = |v: &Vec<usize>| v.iter().sum::<usize>() as f64 / v.len().max(1) as f64;
    let median = |v: &Vec<usize>| { let mut s = v.clone(); s.sort(); s[s.len() / 2] };
    let col = |i: usize| { let v: Vec<f64> = shape.iter().map(|s| s[i]).filter(|x| !x.is_nan()).collect(); v.iter().sum::<f64>() / v.len().max(1) as f64 };
    let mut summary = String::from("| cut | memories sent, mean | median | fewest | questions that lose the first expected memory | questions that lose any expected memory | expected memories kept |\n|---|---|---|---|---|---|---|\n");
    for (ti, (name, _)) in cuts.iter().enumerate() {
        let t = &tallies[ti];
        summary.push_str(&format!("| {} | {:.1} | {} | {} | {} of {} | {} of {} | {} of {} |\n", name, mean(&t.sent), median(&t.sent), t.sent.iter().min().unwrap_or(&0),
            t.first_lost, first_in_30, t.any_lost, first_in_30, t.expected_kept, expected_in_30));
    }
    let report = format!(
        "# Cut bench {}\n\n{} memories can be recalled in this database copy; {} questions, {} of them with an expected memory. \
         On average {:.0} memories pass the bar of {:.2} (or share a name with the question); the best {} are sent, and on {} of {} questions all {} places are full. \
         Mean score at rank 1, 10, 20 and 30: {:.2}, {:.2}, {:.2}, {:.2}. On {} questions the first expected memory is among the {} sent as shipped; \
         {} expected memories are among them in all.\n\n## By cut\n\n{}\n## Per question\n\n{}",
        chrono::Local::now().format("%Y-%m-%d %H:%M"), rows.len(), asked, labeled, passed_total as f64 / asked.max(1) as f64, FLOOR, SENT, full, asked, SENT,
        col(0), col(1), col(2), col(3), first_in_30, SENT, expected_in_30, summary, per_question);
    let head: String = report.split("## Per question").next().unwrap_or("").to_string();
    println!("\n{}", head);
    let tag = std::env::var("RECALL_BENCH_TAG").unwrap_or_default();
    let path = out_dir.join(format!("CUT_{}{}.md", chrono::Local::now().format("%Y-%m-%d"), tag));
    std::fs::write(&path, &report).unwrap();
    println!("written {}", path.display());
}

/// Where should the bar sit once the embedding model is called with its inputs in their
/// places? (Matt, 2026-12-23: "proceed with doing the testing to determine where the bar
/// should be for the number of memories that are being sent to the cloud model".) Same
/// database copy and questions as `cut_bench`. Nothing here depends on the vectors stored
/// in the copy: every memory is embedded again, from the text the app embeds
/// (`memory::embedding_text`), with the model called as this run calls it
/// (MEMORY_CHECK_OLD_CALL=1 for the call as it stood until 2026-12-26). Each question is prepared as a
/// reply prepares it (`memory_check::search_inputs`) and scored with the app's own parts.
/// Then the bar is moved: at each height, what a cloud model, a computer's own model and
/// the phone's own model would be handed, by count (the best 30 of 30, 7 of 10, 4 of 10).
/// Linked memories are left out, as in `cut_bench`. Numbers only: the result file holds
/// no question, no memory and no count of the memories in the copy. Beside it a second
/// file, `BAR_parts_...json`, keeps every memory's score parts for every question (ids and
/// numbers, no text), so that another rule can be counted without a new run. Both files
/// stay in the private results folder.
///
///   RECALL_BENCH_DB=/path/copy.db [MEMORY_CHECK_OLD_CALL=1] [RECALL_BENCH_TAG=_name] LD_LIBRARY_PATH=lib/vosk \
///   cargo test --features cuda --lib bar_bench -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn bar_bench() {
    let db = std::env::var("RECALL_BENCH_DB").expect("RECALL_BENCH_DB");
    let set_path = std::env::var("RECALL_BENCH_SET").unwrap_or_else(|_| "../../labs/recall_bench/cases.json".into());
    let out_dir = std::env::var("RECALL_BENCH_OUT").map(std::path::PathBuf::from)
        .unwrap_or_else(|_| dirs::home_dir().unwrap().join("Documents/Zynk_related/recall_bench"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let set: Set = serde_json::from_str(&std::fs::read_to_string(&set_path).expect("case file")).expect("case json");
    let pool = sqlx::SqlitePool::connect(&format!("sqlite:{}?mode=ro", db)).await.expect("db");
    // What `memory::hybrid_search_multi` may return for this person, less Zynkbot's own texts
    // (`memory::the_persons_own`). The copy is older than the kits, so it holds no list rows.
    let rows: Vec<(i32, Option<String>, String, Option<String>, String, Option<String>)> = sqlx::query_as(
        "SELECT id, title, content, entities_detected, namespace, tags FROM memories \
         WHERE user_id = ? AND user_id != 'system' AND namespace != '_zynkbot' \
         AND (temporal_status IS NULL OR temporal_status NOT IN ('superseded', 'completed')) \
         AND (expires_at IS NULL OR substr(expires_at, 1, 10) >= date('now'))")
        .bind(&set.user_id).fetch_all(&pool).await.expect("rows");
    let texts: Vec<String> = rows.iter().map(|r| crate::memory::embedding_text(r.1.as_deref(), &r.2)).collect();
    let vectors = crate::llm::local_embeddings::generate_local_embeddings_batch(texts, Some(16)).expect("embed");
    let here: std::collections::HashSet<i32> = rows.iter().map(|r| r.0).collect();

    const BARS: [f64; 11] = [0.15, 0.20, 0.225, 0.25, 0.275, 0.30, 0.325, 0.35, 0.40, 0.45, 0.50];
    // (name, how many the search returns, how many the model is handed)
    const MODELS: [(&str, usize, usize); 3] = [("a cloud model", 30, 30), ("a computer's own model", 10, 7), ("the phone's own model", 10, 4)];
    #[derive(Default, Clone)]
    struct Tally { handed: usize, expected_handed: usize, with_one: usize, with_all: usize, unlabeled_handed: usize, unlabeled_with_some: usize }
    let mut tallies = vec![vec![Tally::default(); MODELS.len()]; BARS.len()];
    let (mut asked, mut labeled, mut unlabeled, mut expected_total) = (0usize, 0usize, 0usize, 0usize);
    // Where the expected memories stand when nothing is cut: within the first 4, 7, 10, 30.
    let mut places = [0usize; 4];
    let mut parts_out: Vec<serde_json::Value> = Vec::new();
    for case in &set.cases {
        asked += 1;
        let (names, queries, hints) = crate::memory_check::search_inputs(&case.q).await;
        let names_lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
        let mut every: Vec<serde_json::Value> = Vec::with_capacity(rows.len());
        let mut scored: Vec<(i32, f64, f64)> = rows.iter().zip(&vectors).map(|((id, _, _, ents, ns, tags), v)| {
            let semantic = crate::memory::best_similarity(&queries, v);
            let entity = entity_overlap(ents, &names_lower);
            let namespace_hit = hints.namespaces.iter().any(|n| n == ns);
            let tag_share = crate::memory::tag_overlap_score_pub(tags, &hints.words);
            let score = crate::memory::hybrid_score(semantic, entity, namespace_hit, tag_share, crate::memory::NAMESPACE_BOOST, crate::memory::TAG_WEIGHT);
            every.push(serde_json::json!([id, semantic, entity, namespace_hit, tag_share]));
            (*id, score, entity)
        }).collect();
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        let expect: Vec<i32> = case.expect.iter().copied().filter(|id| here.contains(id)).collect();
        parts_out.push(serde_json::json!({ "expect": expect, "names": names.len(), "words": case.q.split_whitespace().count(), "every": every }));
        if expect.is_empty() { unlabeled += 1; } else { labeled += 1; expected_total += expect.len(); }
        for id in &expect {
            let place = scored.iter().position(|s| s.0 == *id).map(|p| p + 1).unwrap_or(usize::MAX);
            for (i, p) in [4usize, 7, 10, 30].iter().enumerate() { if place <= *p { places[i] += 1; } }
        }
        for (bi, bar) in BARS.iter().enumerate() {
            let passing: Vec<i32> = scored.iter().filter(|s| s.1 >= *bar || s.2 > 0.0).map(|s| s.0).collect();
            for (mi, (_, returned, budget)) in MODELS.iter().enumerate() {
                let handed: Vec<i32> = passing.iter().take((*returned).min(*budget)).copied().collect();
                let t = &mut tallies[bi][mi];
                t.handed += handed.len();
                if expect.is_empty() {
                    t.unlabeled_handed += handed.len();
                    if !handed.is_empty() { t.unlabeled_with_some += 1; }
                } else {
                    let got = expect.iter().filter(|id| handed.contains(id)).count();
                    t.expected_handed += got;
                    if got > 0 { t.with_one += 1; }
                    if got == expect.len() { t.with_all += 1; }
                }
            }
        }
    }
    let call = if crate::llm::local_embeddings::corrected_call() { "with its inputs in their places" } else { "as the app called it until 2026-12-26" };
    let mut report = format!("# Bar bench {}\n\nThe embedding model {}. {} questions: {} with an expected memory ({} expected memories in all), {} with none named. \
        With nothing cut, the expected memories within the first 4, 7, 10 and 30 places: {}, {}, {} and {}.\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M"), call, asked, labeled, expected_total, unlabeled, places[0], places[1], places[2], places[3]);
    for (mi, (name, returned, budget)) in MODELS.iter().enumerate() {
        report.push_str(&format!("\n## {}: at most {} handed, the search returns up to {}\n\n| bar | expected memories handed, of {} | questions with at least one of theirs, of {} | questions with all of theirs, of {} | handed for one question, mean | handed for the {} questions with none named | on how many of them |\n|---|---|---|---|---|---|---|\n",
            name, budget, returned, expected_total, labeled, labeled, unlabeled));
        for (bi, bar) in BARS.iter().enumerate() {
            let t = &tallies[bi][mi];
            report.push_str(&format!("| {}{} | {} | {} | {} | {:.1} | {} | {} |\n", bar, if *bar == 0.35 { " (the app)" } else { "" },
                t.expected_handed, t.with_one, t.with_all, t.handed as f64 / asked.max(1) as f64, t.unlabeled_handed, t.unlabeled_with_some));
        }
    }
    println!("\n{}", report);
    let tag = std::env::var("RECALL_BENCH_TAG").unwrap_or_default();
    let path = out_dir.join(format!("BAR_{}{}.md", chrono::Local::now().format("%Y-%m-%d"), tag));
    std::fs::write(&path, &report).unwrap();
    println!("written {}", path.display());
    let parts = out_dir.join(format!("BAR_parts_{}{}.json", chrono::Local::now().format("%Y-%m-%d"), tag));
    std::fs::write(&parts, serde_json::json!({ "model_call": call, "questions": parts_out }).to_string()).unwrap();
    println!("written {}", parts.display());
}

/// Probe: what the built-in guide search returns for a question, with the same call and
/// threshold chat.rs uses. RECALL_BENCH_DB=<db copy> GUIDE_Q="How do I ...?"
#[tokio::test]
#[ignore]
async fn guide_probe() {
    let db = std::env::var("RECALL_BENCH_DB").expect("RECALL_BENCH_DB");
    let pool = sqlx::SqlitePool::connect(&format!("sqlite:{}?mode=ro", db)).await.expect("db");
    let qs = std::env::var("GUIDE_Q").expect("GUIDE_Q");
    for q in qs.split('|') {
        let hits = crate::kb_rag::search_kb_chunks(&pool, "_system", q, 3, false).await.expect("search");
        println!("Q: {}", q);
        for h in &hits {
            let snippet: String = h.content.chars().take(90).collect::<String>().replace('\n', " ");
            println!("   {:>5.1}%  {}  | {}", h.similarity_score * 100.0, h.file_name, snippet);
        }
        println!("   gate (>30%): {}", if hits.iter().any(|h| h.similarity_score > 0.30) { "PASS" } else { "no passage" });
    }
}

/// Probe: what DuckDuckGo returns for a query, from this machine, through the app's own
/// search. WEB_Q="query one|query two"
#[tokio::test]
#[ignore]
async fn web_search_probe() {
    let qs = std::env::var("WEB_Q").expect("WEB_Q");
    let backend = std::env::var("WEB_BACKEND").ok();
    for q in qs.split('|') {
        let t0 = std::time::Instant::now();
        let first = std::sync::Mutex::new(None::<f32>);
        let count = std::sync::atomic::AtomicUsize::new(0);
        let on_token = |_t: &str| {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            first.lock().unwrap().get_or_insert(t0.elapsed().as_secs_f32());
        };
        match crate::web_search::search_streaming(q, 5, backend.as_deref(), &on_token).await {
            Ok(r) => {
                println!("Q: {}  -> {} results via {}; {} pieces streamed, first at {:?}s, done at {:.1}s", q, r.results.len(), r.engine,
                    count.load(std::sync::atomic::Ordering::SeqCst), first.lock().unwrap(), t0.elapsed().as_secs_f32());
                for x in r.results.iter().take(3) { println!("    {} | {} | {}", x.title, x.url, x.snippet.chars().take(80).collect::<String>()); }
                if let Some(a) = &r.answer { println!("    ANSWER ({} chars): {}", a.len(), a.chars().take(400).collect::<String>().replace('\n', " ")); }
            }
            Err(e) => println!("Q: {}  -> ERROR {}", q, e),
        }
    }
}
