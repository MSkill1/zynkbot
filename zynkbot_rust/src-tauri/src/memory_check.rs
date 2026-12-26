//! The memory check (labs/memory_check, 2026-12-23). Matt: "a general purpose test of the
//! memory system to see if the memories recalled are appropriate or if not, and whether
//! wrong memories are being recalled".
//!
//! A made-up person (`person.txt`, 250 memories) is written into an empty database the way
//! the memory-making step writes: the names stored with a memory come from the name
//! finder run over the fact, as in `commands/chat.rs`. Each question of `questions.txt`
//! then goes through the steps a reply goes through, calling the app's own code for each:
//! the name finder, `memory::meaningful_names`, `query_hints`, the embedding with its
//! parts, `hybrid_search_multi`, `memory::the_persons_own`, `memory::linked_to`, and
//! `ConversationEngine::within_budget`, for a cloud model, a computer's own model and the
//! phone's own model. What was found, what was linked in and what the model would be
//! handed is written to `results/run.json`; `report.py` counts from that file.
//!
//! The file also holds every memory's score parts for every question, so that another
//! rule can be tried in `report.py` without a new run. The parts are checked here against
//! the scores the app's search returned.
//!
//!   LD_LIBRARY_PATH=lib/vosk cargo test --features cuda --lib memory_check -- --ignored
//!
//! MEMORY_CHECK_DIR names another folder than ../../labs/memory_check, MEMORY_CHECK_OUT
//! another result file than run.json, and MEMORY_CHECK_OLD_CALL=1 runs the embedding
//! model as the app ran it until 2026-12-26, with two inputs in the wrong places
//! (`llm/local_embeddings.rs`, `run_model`), to measure against it.
#![cfg(test)]

use std::collections::HashMap;
use sqlx::SqlitePool;

const USER: &str = "u1";

struct Fact {
    key: String,
    subjects: Vec<String>,
    namespace: String,
    told_on: String,
    title: String,
    fact: String,
    tags: Vec<String>,
    names: Vec<(String, String)>,
    marks: Vec<(String, String)>,
}

struct Question { id: String, kind: String, text: String, needs: Vec<String>, subjects: Vec<String>, before: String }

fn fields(line: &str) -> Vec<String> { line.split('|').map(|f| f.trim().to_string()).collect() }
fn list(field: &str) -> Vec<String> { field.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect() }
fn data_lines(text: &str) -> Vec<&str> { text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).collect() }

fn read_person(text: &str) -> Vec<Fact> {
    data_lines(text).into_iter().map(|line| {
        let f = fields(line);
        assert_eq!(f.len(), 9, "nine fields: {line}");
        Fact {
            key: f[0].clone(), subjects: list(&f[1]), namespace: f[2].clone(), told_on: f[3].clone(),
            title: f[4].clone(), fact: f[5].clone(), tags: list(&f[6]),
            names: list(&f[7]).iter().map(|n| { let (name, kind) = n.rsplit_once(':').expect("name:kind"); (name.to_string(), kind.to_string()) }).collect(),
            marks: list(&f[8]).iter().map(|m| match m.split_once('=') { Some((a, b)) => (a.to_string(), b.to_string()), None => (m.clone(), String::new()) }).collect(),
        }
    }).collect()
}

fn read_questions(text: &str) -> Vec<Question> {
    data_lines(text).into_iter().map(|line| {
        let f = fields(line);
        assert_eq!(f.len(), 6, "six fields: {line}");
        Question { id: f[0].clone(), kind: f[1].clone(), text: f[2].clone(), needs: list(&f[3]), subjects: list(&f[4]), before: f[5].clone() }
    }).collect()
}

/// The names the name finder picks out of each text, as the JSON the memory-making step
/// stores in `entities_detected` (`commands/chat.rs`, "Extract entities").
async fn names_as_stored(texts: Vec<String>) -> Vec<String> {
    tokio::task::spawn_blocking(move || {
        let enhancer = crate::nlp_enhancer::NLPEnhancer::new();
        texts.iter().map(|t| {
            let ents = enhancer.extract_entities(t);
            serde_json::json!(ents.iter().map(|e| serde_json::json!({
                "word": e.word, "label": e.label, "score": e.score, "start": e.start, "end": e.end
            })).collect::<Vec<_>>()).to_string()
        }).collect()
    }).await.expect("name finder")
}

/// Writes the person. Returns key -> id.
async fn load(pool: &SqlitePool, person: &[Fact]) -> HashMap<String, i32> {
    let stored_names = names_as_stored(person.iter().map(|f| f.fact.clone()).collect()).await;
    let mut ids: HashMap<String, i32> = HashMap::new();
    let mut texts: Vec<(i32, String)> = Vec::new();
    for (f, names) in person.iter().zip(&stored_names) {
        let when = format!("{}T12:00:00+00:00", f.told_on);
        let tags = serde_json::to_string(&f.tags).unwrap();
        let id: i32 = sqlx::query_scalar(
            "INSERT INTO memories (title, content, namespace, user_id, session_id, source_type, is_syncable, is_shareable, entities_detected, tags, created_at, updated_at)
             VALUES (?, ?, ?, ?, 'memory-check', 'conversation', 1, 0, ?, ?, ?, ?) RETURNING id")
            .bind(&f.title).bind(&f.fact).bind(&f.namespace).bind(USER).bind(names).bind(&tags).bind(&when).bind(&when)
            .fetch_one(pool).await.unwrap_or_else(|e| panic!("could not store {}: {e}", f.key));
        assert!(ids.insert(f.key.clone(), id).is_none(), "key twice: {}", f.key);
        texts.push((id, crate::memory::embedding_text(Some(&f.title), &f.fact)));
        let entities: Vec<crate::memory_extras::EntityOut> = f.names.iter()
            .map(|(name, kind)| crate::memory_extras::EntityOut { name: name.clone(), kind: kind.clone() }).collect();
        crate::memory::insert_memory_entities(pool, id, &entities).await.expect("named things");
    }

    // One text at a time, as the memory-making step embeds a memory when it stores it.
    let batch: Vec<String> = texts.iter().map(|(_, t)| t.clone()).collect();
    let embs: Vec<Vec<f32>> = tokio::task::spawn_blocking(move || batch.iter().map(|t| crate::llm::local_embeddings::generate_local_embedding(t).expect("embedding")).collect())
        .await.expect("embedding task");
    for ((id, _), e) in texts.iter().zip(embs) {
        let blob: Vec<u8> = e.iter().flat_map(|f| f.to_le_bytes()).collect();
        sqlx::query("UPDATE memories SET embedding = ?, embedding_scheme = ? WHERE id = ?").bind(blob).bind(crate::memory::EMBEDDING_SCHEME).bind(id).execute(pool).await.unwrap();
    }

    let now = chrono::Utc::now();
    for f in person {
        let id = ids[&f.key];
        for (mark, value) in &f.marks {
            match mark.as_str() {
                // A newer memory replaced this one: the "updates" link runs from the newer one.
                "replaced-by" => {
                    let newer = *ids.get(value).unwrap_or_else(|| panic!("{}: no memory {value}", f.key));
                    crate::memory::create_memory_link(pool, newer, id, "updates", 0.9, Some("replaces the older fact"), "system").await.expect("link");
                    crate::memory::set_temporal_status(pool, id, Some("superseded")).await.expect("status");
                }
                "done" => crate::memory::set_temporal_status(pool, id, Some("completed")).await.expect("status"),
                // A passing fact leaves recall when its day is over (`memory_extras::passing_expiry`).
                "until" | "ran-out" => {
                    let day = if mark == "until" { now + chrono::Duration::days(10) } else { now - chrono::Duration::days(3) };
                    sqlx::query("UPDATE memories SET is_ephemeral = 1, expires_at = ? WHERE id = ?").bind(day).bind(id).execute(pool).await.unwrap();
                }
                "related" | "contradicts" => {
                    let other = *ids.get(value).unwrap_or_else(|| panic!("{}: no memory {value}", f.key));
                    crate::memory::create_memory_link(pool, id, other, mark, 0.8, None, "system").await.expect("link");
                }
                other => panic!("{}: unknown mark {other}", f.key),
            }
        }
    }
    // In the app a link is made when the newer of its two memories is stored, so its time
    // is that memory's. Here all links were made in one second; give each its own time,
    // because `get_memory_links` hands them back newest first.
    let told: HashMap<i32, &str> = person.iter().map(|f| (ids[&f.key], f.told_on.as_str())).collect();
    let made: Vec<(i32, i32, i32)> = sqlx::query_as("SELECT id, source_memory_id, target_memory_id FROM memory_links ORDER BY id").fetch_all(pool).await.unwrap();
    for (link, source, target) in made {
        let day = told[&source].max(told[&target]);
        let when = chrono::DateTime::parse_from_rfc3339(&format!("{day}T12:00:00+00:00")).unwrap().with_timezone(&chrono::Utc) + chrono::Duration::seconds(link as i64);
        sqlx::query("UPDATE memory_links SET created_at = ? WHERE id = ?").bind(when).bind(link).execute(pool).await.unwrap();
    }
    ids
}

/// The person's own name in place of "I", "me" and "my": a trial, not what the app does.
/// The memories say "Sam drives a truck"; the question says "What do I drive?".
fn with_the_name(text: &str, name: &str) -> String {
    text.split(' ').map(|word| {
        let core = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'');
        let put = match core {
            "I" | "me" | "myself" => Some(name.to_string()),
            "my" | "My" | "mine" => Some(format!("{name}'s")),
            "I'm" => Some(format!("{name} is")),
            "I've" => Some(format!("{name} has")),
            "I'd" => Some(format!("{name} would")),
            "I'll" => Some(format!("{name} will")),
            _ => None,
        };
        match put { Some(p) => word.replacen(core, &p, 1), None => word.to_string() }
    }).collect::<Vec<_>>().join(" ")
}

/// What the search is given for a message: the names, the vectors (the message, then its
/// parts) and the hints, each made as `generate_reply` makes them.
pub(crate) async fn search_inputs(text: &str) -> (Vec<String>, Vec<Vec<f32>>, crate::memory::QueryHints) {
    let t = text.to_string();
    let extracted = tokio::task::spawn_blocking(move || crate::nlp_enhancer::NLPEnhancer::new().extract_entities(&t)).await.expect("name finder");
    let names = crate::memory::meaningful_names(extracted.into_iter().map(|e| e.word.to_lowercase()).collect());
    let t = text.to_string();
    let whole = tokio::task::spawn_blocking(move || crate::llm::local_embeddings::generate_local_embedding(&t)).await.expect("embedding task").expect("embedding");
    let vectors = crate::commands::chat::embed_with_parts(whole, text).await;
    (names, vectors, crate::memory::query_hints(text))
}

struct Stored { id: i32, embedding: Option<Vec<u8>>, entities: Option<String>, namespace: String, tags: Option<String> }

/// Every memory's score parts for one message, and every memory the app's search returns
/// for it when nothing is cut off. The parts are checked against the returned scores.
async fn all_scores(pool: &SqlitePool, stored: &[Stored], names: &[String], vectors: &[Vec<f32>], hints: &crate::memory::QueryHints) -> (Vec<serde_json::Value>, Vec<serde_json::Value>) {
    let names_lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let mut parts: HashMap<i32, (f64, f64, bool, f64)> = HashMap::new();
    for s in stored {
        let semantic = s.embedding.as_ref().map(|b| crate::memory::best_similarity(vectors, &crate::memory::blob_to_f32_pub(b))).unwrap_or(0.0);
        let entity = crate::memory::entity_overlap_score_pub(&s.entities, &names_lower);
        let namespace_hit = hints.namespaces.iter().any(|n| *n == s.namespace);
        let tags = crate::memory::tag_overlap_score_pub(&s.tags, &hints.words);
        parts.insert(s.id, (semantic, entity, namespace_hit, tags));
    }
    let returned = crate::memory::hybrid_search_multi(pool, vectors, names.to_vec(), hints, Some(USER), None, None, 100_000).await.expect("search");
    let mut candidates = Vec::new();
    for m in &returned {
        let (semantic, entity, namespace_hit, tags) = parts[&m.id];
        let mine = crate::memory::hybrid_score(semantic, entity, namespace_hit, tags, crate::memory::NAMESPACE_BOOST, crate::memory::TAG_WEIGHT);
        let theirs = m.similarity.expect("a returned memory has a score");
        assert!((mine - theirs).abs() < 1e-9, "memory {}: the parts give {mine}, the search gave {theirs}", m.id);
        candidates.push(serde_json::json!([m.id, theirs]));
    }
    let every = stored.iter().map(|s| { let (semantic, entity, namespace_hit, tags) = parts[&s.id]; serde_json::json!([s.id, semantic, entity, namespace_hit, tags]) }).collect();
    (candidates, every)
}

/// The steps of a reply after the inputs are made, for one kind of model.
async fn as_a_reply(pool: &SqlitePool, text: &str, names: &[String], vectors: &[Vec<f32>], hints: &crate::memory::QueryHints, cloud: bool, phone: bool) -> serde_json::Value {
    // "Cloud: 30 ... local stays lean" (`memory_search_limit` in generate_reply)
    let limit = if cloud { 30 } else { 10 };
    let found = crate::memory::hybrid_search_multi(pool, vectors, names.to_vec(), hints, Some(USER), None, None, limit).await.expect("search");
    let found = crate::memory::the_persons_own(found);
    let linked = crate::memory::linked_to(pool, &found).await;
    // "Convert recalled memories to conversation engine format" (generate_reply)
    let for_the_model: Vec<crate::conversation_engine::Memory> = found.iter().chain(linked.iter())
        .map(|mem| crate::conversation_engine::Memory {
            id: mem.id, content: mem.content.clone(), original_text: mem.original_text.clone(), title: mem.title.clone(),
            similarity: mem.similarity, created_at: mem.created_at, event_date: mem.event_date,
        }).collect();
    let engine = crate::conversation_engine::ConversationEngine::new().with_on_device(phone);
    let handed: Vec<i32> = engine.within_budget(&for_the_model, text, cloud).iter().map(|m| m.id).collect();
    let handed_set: std::collections::HashSet<i32> = handed.iter().copied().collect();
    serde_json::json!({
        "found": found.iter().map(|m| m.id).collect::<Vec<_>>(),
        "linked": linked.iter().map(|m| m.id).collect::<Vec<_>>(),
        // the line under the reply, made as generate_reply makes it ("STEP 8")
        "shown": crate::commands::chat::listed_under_the_reply(found.iter().chain(linked.iter()), &handed_set).iter().map(|m| m.id).collect::<Vec<_>>(),
        "handed": handed,
    })
}

#[tokio::test]
#[ignore]
async fn memory_check() {
    let dir = std::env::var("MEMORY_CHECK_DIR").unwrap_or_else(|_| "../../labs/memory_check".into());
    let person = read_person(&std::fs::read_to_string(format!("{dir}/person.txt")).expect("person.txt"));
    let questions = read_questions(&std::fs::read_to_string(format!("{dir}/questions.txt")).expect("questions.txt"));

    let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    let ids = load(&pool, &person).await;

    let rows: Vec<(i32, Option<Vec<u8>>, Option<String>, String, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, embedding, entities_detected, namespace, tags, temporal_status, expires_at FROM memories ORDER BY id").fetch_all(&pool).await.unwrap();
    let today: String = sqlx::query_scalar("SELECT date('now')").fetch_one(&pool).await.unwrap();
    let key_of: HashMap<i32, &Fact> = person.iter().map(|f| (ids[&f.key], f)).collect();
    let mut memories = Vec::new();
    let mut stored = Vec::new();
    for (id, embedding, entities, namespace, tags, status, expires_at) in rows {
        let f = key_of[&id];
        // "current" is what recall may hand over; the other three it must not.
        let state = match (status.as_deref(), expires_at.as_deref()) {
            (Some("superseded"), _) => "replaced",
            (Some("completed"), _) => "done",
            (_, Some(day)) if day.get(..10).unwrap_or("") < today.as_str() => "ran out",
            _ => "current",
        };
        let stored_names: Vec<String> = entities.as_deref().and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
            .and_then(|v| v.as_array().cloned()).unwrap_or_default().iter()
            .filter_map(|e| e.get("word").and_then(|w| w.as_str()).map(String::from)).collect();
        memories.push(serde_json::json!({
            "id": id, "key": f.key, "subjects": f.subjects, "namespace": namespace, "title": f.title, "fact": f.fact,
            "state": state, "passing": expires_at.is_some(), "names_stored": stored_names,
            "names_written": f.names.iter().map(|(n, k)| serde_json::json!([n, k])).collect::<Vec<_>>(),
        }));
        stored.push(Stored { id, embedding, entities, namespace, tags });
    }
    let links: Vec<(i32, i32, String, f32)> = sqlx::query_as("SELECT source_memory_id, target_memory_id, relation_type, confidence FROM memory_links ORDER BY id").fetch_all(&pool).await.unwrap();
    // Each memory's linked memories in the order `memory::linked_to` walks them: as
    // `get_memory_links` returns them, then the strongest first.
    let mut link_order = serde_json::Map::new();
    for s in &stored {
        let mut ls = crate::memory::get_memory_links(&pool, s.id).await.unwrap();
        ls.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal));
        let others: Vec<i32> = ls.iter().map(|l| if l.source_memory_id == s.id { l.target_memory_id } else { l.source_memory_id }).collect();
        if !others.is_empty() { link_order.insert(s.id.to_string(), serde_json::json!(others)); }
    }

    let models = [("cloud", true, false), ("computer", false, false), ("phone", false, true)];
    let mut out = Vec::new();
    let mut previous = String::new();
    for q in &questions {
        assert!(!crate::is_query_about_zynkbot(&q.text), "{}: a question about Zynkbot itself searches its built-in texts, not the person's memories", q.id);
        // The message before: a follow-up has its own; any other question has the question
        // before it in the file, a change of subject.
        let before = if !q.before.is_empty() { q.before.clone() } else { previous.clone() };
        let (names, vectors, hints) = search_inputs(&q.text).await;
        // A short follow-up that points back is searched with the message before it, as
        // `generate_reply` does (`memory::search_text`).
        let searched = crate::memory::search_text(&q.text, &names, if before.is_empty() { None } else { Some(before.as_str()) });
        let (names, vectors, hints) = match &searched { Some(both) => search_inputs(both).await, None => (names, vectors, hints) };
        let (candidates, every) = all_scores(&pool, &stored, &names, &vectors, &hints).await;
        let mut record = serde_json::json!({
            "id": q.id, "kind": q.kind, "text": q.text, "subjects": q.subjects, "before": q.before,
            "searched_with_the_message_before": searched.is_some(),
            "needs": q.needs.iter().map(|k| *ids.get(k).unwrap_or_else(|| panic!("{}: no memory {k}", q.id))).collect::<Vec<_>>(),
            "names": names, "hint_namespaces": hints.namespaces, "hint_words": hints.words, "parts": vectors.len() - 1,
            // how many of its best memories this message is handed whatever they score
            "at_least": hints.at_least,
            "candidates": candidates, "every": every,
        });
        for (name, cloud, phone) in models {
            record[name] = as_a_reply(&pool, &q.text, &names, &vectors, &hints, cloud, phone).await;
        }
        // Two trials, neither of them what the app does; `report.py` says what each would
        // change.
        // 1. Every message searched together with the message before it, to see what that
        //    costs when the message does not point back.
        if !before.is_empty() {
            let joined = format!("{before} {}", q.text);
            let (names, vectors, hints) = search_inputs(&joined).await;
            let (_, every) = all_scores(&pool, &stored, &names, &vectors, &hints).await;
            record["joined"] = serde_json::json!({ "text": joined, "names": names, "every": every, "follow_up": !q.before.is_empty() });
        }
        // 2. The person's name in place of "I" and "my" for the meaning only: the names
        //    and the hints stay those of the message as it was said.
        let named = with_the_name(&q.text, "Sam");
        if named != q.text {
            let (_, named_vectors, _) = search_inputs(&named).await;
            let (_, every) = all_scores(&pool, &stored, &names, &named_vectors, &hints).await;
            record["named"] = serde_json::json!({ "text": named, "names": names, "every": every });
        }
        previous = q.text.clone();
        out.push(record);
    }

    let run = serde_json::json!({
        "model_call": if crate::llm::local_embeddings::corrected_call() { "corrected" } else { "as the app called it until 2026-12-26" },
        // What `report.py` must assume to rebuild the app's lists from the recorded parts:
        // the rules of the code this test was built from (memory.rs: `names_meet`,
        // `linked_to`, `search_text`). A result file without this entry is from before
        // 2026-12-23, when names met as pieces of words, a link brought back a run-out
        // memory, and no follow-up was searched with the message before it. A file without
        // "shown" is from before the line under a reply listed only what was handed. A file
        // without "bar" is from before 2026-12-26: the bar stood at 0.35 and no message was
        // handed its best memories whatever they scored.
        "app_rules": { "names": "whole", "links_skip_run_out": true, "follow_up_with_the_message_before": true, "shown": "handed",
                       "bar": crate::memory::RECALL_BAR, "at_least": crate::memory::RECALL_AT_LEAST },
        "memories": memories,
        "links": links.iter().map(|(s, t, r, c)| serde_json::json!({ "source": s, "target": t, "relation": r, "confidence": c })).collect::<Vec<_>>(),
        "link_order": link_order,
        "questions": out,
    });
    std::fs::create_dir_all(format!("{dir}/results")).unwrap();
    let path = format!("{dir}/results/{}", std::env::var("MEMORY_CHECK_OUT").unwrap_or_else(|_| "run.json".into()));
    std::fs::write(&path, serde_json::to_string(&run).unwrap()).unwrap();
    println!("[memory check] {} memories, {} links, {} questions -> {path}", person.len(), links.len(), questions.len());
}

/// How the scores of two alike texts moved when the sentence model's inputs were put in
/// their places (2026-12-26), for the numbers that mark two texts as the same thing: the
/// duplicate check (0.93), the near copy (0.87) and two facts of one message (0.86). Those
/// were set on vectors made the old way. Every text is embedded both ways, one at a time as
/// a memory is embedded when it is stored, and every pair of texts is scored both ways.
/// For each old bar: how many pairs reached it the old way, and for the new bars from 0.50
/// to 0.99 how many pairs reach each the new way and how many of those are the same pairs.
/// Numbers only: no text, no id and no count of the texts is printed or written.
///
/// The texts are the made-up person's 250 memories (labs/memory_check), or with
/// SCALE_BENCH_DB=<a database copy> that copy's memories from conversation.
/// SCALE_BENCH_OUT names a file for the report.
///
///   LD_LIBRARY_PATH=lib/vosk cargo test --features cuda --lib scale_bench -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn scale_bench() {
    let texts: Vec<String> = match std::env::var("SCALE_BENCH_DB") {
        Ok(db) => {
            let pool = SqlitePool::connect(&format!("sqlite:{}?mode=ro", db)).await.expect("db");
            let rows: Vec<(Option<String>, String)> = sqlx::query_as(
                "SELECT title, content FROM memories WHERE embedding IS NOT NULL AND user_id != 'system' AND namespace != '_zynkbot' \
                 AND source_type IN ('conversation', 'hands_free', 'user_explanation')").fetch_all(&pool).await.expect("rows");
            rows.iter().map(|(t, c)| crate::memory::embedding_text(t.as_deref(), c)).collect()
        }
        Err(_) => {
            let dir = std::env::var("MEMORY_CHECK_DIR").unwrap_or_else(|_| "../../labs/memory_check".into());
            read_person(&std::fs::read_to_string(format!("{dir}/person.txt")).expect("person.txt"))
                .iter().map(|f| crate::memory::embedding_text(Some(&f.title), &f.fact)).collect()
        }
    };
    let embed = crate::llm::local_embeddings::generate_local_embedding;
    let new: Vec<Vec<f32>> = texts.iter().map(|t| embed(t).expect("embedding")).collect();
    let old: Vec<Vec<f32>> = crate::llm::local_embeddings::in_the_old_call(|| texts.iter().map(|t| embed(t).expect("embedding")).collect());
    let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    // Only pairs that are alike in one way or the other are kept.
    let mut pairs: Vec<(f32, f32)> = Vec::new();
    let (mut all, mut sum_old, mut sum_new) = (0u64, 0f64, 0f64);
    for i in 0..texts.len() {
        for j in (i + 1)..texts.len() {
            let (o, n) = (dot(&old[i], &old[j]), dot(&new[i], &new[j]));
            all += 1; sum_old += o as f64; sum_new += n as f64;
            if o >= 0.70 || n >= 0.45 { pairs.push((o, n)); }
        }
    }
    let mut report = format!("# How alike two texts score, the old call and the new ({})\n\nThe middle pair of texts scores {:.2} the old way and {:.2} the new way (the mean over all pairs).\n",
        if std::env::var("SCALE_BENCH_DB").is_ok() { "a database copy" } else { "the made-up person" }, sum_old / all.max(1) as f64, sum_new / all.max(1) as f64);
    for old_bar in [0.86f32, 0.87, 0.93] {
        let was = pairs.iter().filter(|(o, _)| *o >= old_bar).count();
        report.push_str(&format!("\n## Old bar {old_bar}: {was} pairs reached it\n\n| new bar | pairs that reach it | the same pairs | only the old way | only the new way |\n|---|---|---|---|---|\n"));
        let mut best: (f32, f32) = (0.0, -1.0);
        for step in 50..=99 {
            let new_bar = step as f32 / 100.0;
            let now = pairs.iter().filter(|(_, n)| *n >= new_bar).count();
            let both = pairs.iter().filter(|(o, n)| *o >= old_bar && *n >= new_bar).count();
            let f1 = if was + now == 0 { 1.0 } else { 2.0 * both as f32 / (was + now) as f32 };
            if f1 > best.1 { best = (new_bar, f1); }
            if (step % 2 == 0 && (60..=96).contains(&step)) || step == (old_bar * 100.0).round() as i32 {
                report.push_str(&format!("| {new_bar:.2} | {now} | {both} | {} | {} |\n", was - both, now - both));
            }
        }
        // The new scores of the pairs that stood at the old bar, give or take 0.01.
        let mut at_the_bar: Vec<f32> = pairs.iter().filter(|(o, _)| (*o - old_bar).abs() <= 0.01).map(|(_, n)| *n).collect();
        at_the_bar.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mid = at_the_bar.get(at_the_bar.len() / 2).copied();
        report.push_str(&format!("\nThe new bar that marks most nearly the same pairs: {:.2}. Pairs that stood within 0.01 of the old bar: {}, their middle new score: {}.\n",
            best.0, at_the_bar.len(), mid.map(|m| format!("{m:.2}")).unwrap_or_else(|| "none".into())));
    }
    println!("\n{report}");
    if let Ok(path) = std::env::var("SCALE_BENCH_OUT") { std::fs::write(&path, &report).expect("report file"); println!("written {path}"); }
}

/// What the search of the app's own guide pages hands over for a question about Zynkbot,
/// for setting the score a passage needs (`commands/chat.rs`, 0.30 until 2026-12-26, set
/// on vectors made the old way). The shipped guides are indexed in a database of this
/// test's own, as a first start indexes them, and each question is searched as the reply
/// path searches it. Run once as it is and once with MEMORY_CHECK_OLD_CALL=1, each with
/// its own GUIDE_BENCH_OUT file, and compare the two files.
///
///   GUIDE_BENCH_OUT=/path/new.json LD_LIBRARY_PATH=lib/vosk cargo test --features cuda --lib guide_bench -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn guide_bench() {
    const QUESTIONS: &[&str] = &[
        "How do I pair my phone with ZynkSync?",
        "How do I turn on Hey Zynk in Zynkbot?",
        "How do I back up my Zynkbot memories?",
        "Where does Zynkbot store my memories?",
        "How do I install Zynkbot on Windows?",
        "How do I install Zynkbot on Linux?",
        "Which models can Zynkbot use?",
        "How do I use a local model with Zynkbot?",
        "How do I set up Ollama with Zynkbot?",
        "What is Ensemble mode in Zynkbot?",
        "How does the Diet snap-in work in Zynkbot?",
        "How do I add something to my grocery list in Zynkbot?",
        "How do I set a reminder in Zynkbot?",
        "What is the Knowledge Base in Zynkbot?",
        "How do I delete a memory in Zynkbot?",
        "What does Zynkbot's Quick window do?",
        "What does Child Mode do in Zynkbot?",
        "How do I add an API key to Zynkbot?",
        "Does Zynkbot work without the internet?",
        "How do I use the Remember command in Zynkbot?",
        "What are snap-ins in Zynkbot?",
        "Zynkbot will not start after installing. What can I do?",
        "How do I change Zynkbot's voice?",
        "How do I use Zynkbot hands-free?",
        "How do I sync Zynkbot between my phone and my computer?",
        "What is the Kitchen kit in Zynkbot?",
        "How do I send a picture to Zynkbot?",
        "How do I use web search in Zynkbot?",
        "What is HIPAA mode in Zynkbot?",
        "How do I restore a Zynkbot backup?",
        "How do I use Fix the text in Zynkbot?",
        "Can Zynkbot translate text?",
    ];
    let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    for (name, text) in crate::commands::onboarding::SHIPPED_GUIDES {
        crate::kb_rag::index_text_as_document(&pool, "_system", name, text).await.unwrap_or_else(|e| panic!("could not index {name}: {e}"));
    }
    let passages: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM kb_chunks").fetch_one(&pool).await.unwrap();
    let mut out = Vec::new();
    for q in QUESTIONS {
        let hits = crate::kb_rag::search_kb_chunks(&pool, "_system", q, 5, false).await.expect("search");
        out.push(serde_json::json!({
            "question": q,
            "about_zynkbot": crate::is_query_about_zynkbot(q),
            "hits": hits.iter().map(|h| serde_json::json!({ "passage": format!("{}#{}", h.file_name, h.chunk_index), "score": h.similarity_score })).collect::<Vec<_>>(),
        }));
    }
    let run = serde_json::json!({
        "model_call": if crate::llm::local_embeddings::corrected_call() { "corrected" } else { "as the app called it until 2026-12-26" },
        "passages": passages, "questions": out,
    });
    let path = std::env::var("GUIDE_BENCH_OUT").expect("GUIDE_BENCH_OUT");
    std::fs::write(&path, serde_json::to_string(&run).unwrap()).unwrap();
    println!("[guide bench] {} passages, {} questions -> {path}", passages, QUESTIONS.len());
}

// ---------------------------------------------------------------------------------------
// The second half (2026-12-26): are the memories a model writes found again?
// ---------------------------------------------------------------------------------------

const SESSION: &str = "memory-check-written";

/// The app's data folder for a run that calls a model: its own, never the real one. The
/// keys are then read from the desktop's own installation.
fn own_data_folder() -> std::path::PathBuf {
    let data = std::env::temp_dir().join(format!("zynkbot-memory-written-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(data.join("zynkbot")).unwrap();
    std::env::set_var("XDG_DATA_HOME", &data);
    assert_eq!(crate::db::get_app_data_dir(), data.join("zynkbot"), "the app is not using the run's own data folder");
    crate::memory_bench::load_desktop_env();
    data
}

/// Old passing marks judged again (`passing_again`, Matt 2026-12-26), measured on the
/// made-up person: a result file of `written_by_a_model` holds the memories a model wrote
/// and which of them it marked. Those memories go into a store of the run's own, each with
/// the day its fact was told, and the app's own step runs batch after batch until it says
/// it is done. The result names which marked facts still carry the mark.
///
///   MEMORY_AGAIN_FROM         the result file of the earlier run
///   MEMORY_WRITTEN_BACKEND    anthropic, openai, xai, mistral or the path of a .gguf file
///   MEMORY_AGAIN_OUT          the result file
///   MEMORY_AGAIN_MAX_CALLS    stop before more model calls than this
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn old_marks_judged_again() {
    use serde_json::json;
    let _env = crate::chat_harness_tests::hold_env();
    let from = std::env::var("MEMORY_AGAIN_FROM").expect("MEMORY_AGAIN_FROM: a result file of written_by_a_model");
    let backend = std::env::var("MEMORY_WRITTEN_BACKEND").expect("MEMORY_WRITTEN_BACKEND");
    let out_file = std::env::var("MEMORY_AGAIN_OUT").expect("MEMORY_AGAIN_OUT: the result file");
    let cap: usize = std::env::var("MEMORY_AGAIN_MAX_CALLS").ok().and_then(|v| v.parse().ok()).expect("MEMORY_AGAIN_MAX_CALLS");
    let on_device = crate::commands::chat::is_local_backend(&backend);
    let earlier: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&from).expect("the earlier result file")).expect("JSON");
    let told_on: HashMap<String, String> = earlier["messages"].as_array().unwrap().iter()
        .map(|m| (m["key"].as_str().unwrap().to_string(), m["told_on"].as_str().unwrap().to_string())).collect();

    let data = own_data_folder();
    let model = model_under_test(&backend, on_device);
    let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(2).connect(&crate::db::get_db_url()).await.expect("the run's database");
    sqlx::migrate!("./migrations").run(&pool).await.expect("migrations");
    let mut key_of: HashMap<i64, String> = HashMap::new();
    let mut marked_before: Vec<String> = Vec::new();
    for m in earlier["memories"].as_array().unwrap() {
        let key = m["key"].as_str().unwrap().to_string();
        let day = told_on.get(&key).cloned().expect("the day the fact was told");
        let marked = m["marked_passing_by_the_model"].as_bool().unwrap();
        let id: i64 = sqlx::query_scalar("INSERT INTO memories (user_id, content, namespace, created_at, is_ephemeral, expires_at) VALUES (?, ?, 'personal', ?, ?, ?) RETURNING id")
            .bind(USER).bind(m["fact"].as_str().unwrap()).bind(format!("{day} 12:00:00")).bind(marked)
            .bind(if marked { Some(format!("{day} 12:00:00")) } else { None }).fetch_one(&pool).await.expect("a memory of the earlier run");
        if marked { marked_before.push(key.clone()); }
        key_of.insert(id, key);
    }
    let started = std::time::Instant::now();
    let (mut calls, mut asked, mut taken_off, mut done) = (0usize, 0usize, 0usize, false);
    while calls < cap {
        match crate::passing_again::one_batch(&pool, USER, "Sam", &backend).await {
            Ok(None) => { done = true; break; }
            Ok(Some((a, t))) => { calls += 1; asked += a; taken_off += t; }
            Err(e) => { calls += 1; println!("[again] a call failed: {}", crate::conversation_engine::cut_chars(&e, 160)); }
        }
    }
    // Stopped at the cap with nothing left below the place the step has reached: all judged.
    if !done {
        let reached: Option<i64> = sqlx::query_scalar::<_, String>("SELECT value FROM app_settings WHERE key LIKE 'passing_judged_again:%'").fetch_optional(&pool).await.unwrap().and_then(|v| v.parse().ok());
        if let Some(reached) = reached {
            let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memories WHERE is_ephemeral = 1 AND expires_at IS NOT NULL AND id < ?").bind(reached).fetch_one(&pool).await.unwrap();
            done = left == 0;
        }
    }
    let still: Vec<i64> = sqlx::query_scalar("SELECT id FROM memories WHERE is_ephemeral = 1 AND expires_at IS NOT NULL ORDER BY id").fetch_all(&pool).await.unwrap();
    let still_marked: Vec<&String> = still.iter().map(|id| &key_of[id]).collect();
    let result = json!({ "model": model, "backend": if on_device { "a model on the device" } else { backend.as_str() }, "from": std::path::Path::new(&from).file_name().and_then(|n| n.to_str()),
        "model_calls": calls, "no_more_calls_than": cap, "all_judged": done, "facts_in_a_call": if on_device { crate::passing_again::BATCH_ON_DEVICE } else { crate::passing_again::BATCH_CLOUD },
        "asked": asked, "taken_off": taken_off, "seconds": started.elapsed().as_secs(), "marked_before": marked_before, "still_marked": still_marked });
    std::fs::write(&out_file, serde_json::to_string_pretty(&result).unwrap()).expect("the result file");
    println!("[again] {model}: {calls} call(s), {asked} asked, {taken_off} taken off, {} still marked, all judged: {done}", still_marked.len());
    pool.close().await;
    let _ = std::fs::remove_dir_all(&data);
}

/// The name of the model under test, for the result file.
fn model_under_test(backend: &str, on_device: bool) -> String {
    if on_device {
        return std::path::Path::new(backend).file_stem().and_then(|s| s.to_str()).unwrap_or("a model on the device").to_string();
    }
    let named = ["ANTHROPIC", "OPENAI", "XAI", "MISTRAL"].iter().find(|p| backend.contains(&p.to_lowercase())).map(|p| format!("{p}_MODEL"));
    named.and_then(|n| std::env::var(n).ok()).unwrap_or_else(|| "the provider's default in this version".into())
}

/// `messages.txt`: the made-up person's facts as he would say them, by key.
fn read_messages(text: &str) -> HashMap<String, String> {
    data_lines(text).into_iter().map(|line| {
        let (key, said) = line.split_once('|').unwrap_or_else(|| panic!("key | message: {line}"));
        (key.trim().to_string(), said.trim().to_string())
    }).collect()
}

/// The questions asked of the store as it stands: what each kind of model is handed. The
/// inputs are made as in `memory_check`: a short follow-up that points back is searched
/// together with the message before it (`memory::search_text`).
async fn ask_all(pool: &SqlitePool, questions: &[Question]) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    let mut previous = String::new();
    for q in questions {
        let before = if !q.before.is_empty() { q.before.clone() } else { previous.clone() };
        let (names, vectors, hints) = search_inputs(&q.text).await;
        let searched = crate::memory::search_text(&q.text, &names, if before.is_empty() { None } else { Some(before.as_str()) });
        let (names, vectors, hints) = match &searched { Some(both) => search_inputs(both).await, None => (names, vectors, hints) };
        let mut record = serde_json::json!({
            "id": q.id, "kind": q.kind, "needs": q.needs, "subjects": q.subjects,
            "searched_with_the_message_before": searched.is_some(), "at_least": hints.at_least,
        });
        for (name, cloud, phone) in [("cloud", true, false), ("computer", false, false), ("phone", false, true)] {
            record[name] = as_a_reply(pool, &q.text, &names, &vectors, &hints, cloud, phone).await;
        }
        previous = q.text.clone();
        out.push(record);
    }
    out
}

fn noon_of(day: &str) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339(&format!("{day}T12:00:00+00:00")).unwrap_or_else(|e| panic!("{day}: {e}")).with_timezone(&chrono::Utc)
}

/// The made-up person tells Zynkbot his 250 facts, one message each (`messages.txt`), in
/// the order of the days they were told, and the app's own memory-making step writes the
/// memories with the model under test: `commands::chat::extract_facts` (call 2) and, for
/// each fact, `commands::chat::run_memory_background` (the duplicate checks, call 3, the
/// storing), put together as `memory_jobs::process` puts them. The app's data folder is a
/// scratch folder of this run's own. Then the 94 questions are asked as in `memory_check`,
/// of the store as the model wrote it, and once more with each vector made from the title
/// and the fact (`memory::embedding_text`) where the conversation's own storing makes it
/// from the fact alone.
///
/// What the test does in the person's place:
/// - A card the app raises ("these two contradict each other") is answered as he would
///   answer it: "keep the new one" where `person.txt` says the older fact was replaced by
///   this one, "keep both" where it says the two stand side by side, "not a contradiction"
///   otherwise.
/// - Each memory gets the day its message was told as its date, since all 250 messages are
///   sent within the hour. A memory the model marked as passing runs out as if it had been
///   told on that day; the ones `person.txt` calls passing are set as `memory_check` sets
///   them (run out three days ago, or good for ten more days), so that the two halves ask
///   of the same state of the world. A task marked "done" there is marked completed.
/// - Since 2026-12-26 the memory step is also told that it is the day the message was told
///   (`memory_extras::TOLD_AT`): the model reads "Today's date" as that day, and the app's
///   rule about a day that has passed compares with it. Before that every message was read
///   against the day of the run.
///
/// What is not part of it: the reply. A cloud model's own yes or no on whether a message
/// holds anything to keep (the MEMORY line of its reply) is not asked for; every message
/// goes to the memory step.
///
///   MEMORY_WRITTEN_BACKEND    anthropic, openai, xai, mistral, or the path of a .gguf file
///   MEMORY_WRITTEN_OUT        the result file
///   MEMORY_WRITTEN_MAX_CALLS  no more model calls than this (600 for a cloud model); the
///                             run stops before the message that could go over it
///   MEMORY_WRITTEN_DELAY_MS   a pause after each model call
///   MEMORY_WRITTEN_FIRST      only the first N messages, for a trial
///
/// The keys are read from the desktop's own installation (`memory_bench::load_desktop_env`);
/// a model name set in front of the command (ANTHROPIC_MODEL and the like) stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn written_by_a_model() {
    use serde_json::json;
    let _env = crate::chat_harness_tests::hold_env();
    let dir = std::env::var("MEMORY_CHECK_DIR").unwrap_or_else(|_| "../../labs/memory_check".into());
    let backend = std::env::var("MEMORY_WRITTEN_BACKEND").expect("MEMORY_WRITTEN_BACKEND: anthropic, openai, xai, mistral or the path of a .gguf file");
    let out_file = std::env::var("MEMORY_WRITTEN_OUT").expect("MEMORY_WRITTEN_OUT: the result file");
    let on_device = crate::commands::chat::is_local_backend(&backend);
    let cap: usize = std::env::var("MEMORY_WRITTEN_MAX_CALLS").ok().and_then(|v| v.parse().ok()).unwrap_or(if on_device { usize::MAX / 2 } else { 600 });
    let delay = std::time::Duration::from_millis(std::env::var("MEMORY_WRITTEN_DELAY_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(0));
    let first: usize = std::env::var("MEMORY_WRITTEN_FIRST").ok().and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);

    let person = read_person(&std::fs::read_to_string(format!("{dir}/person.txt")).expect("person.txt"));
    let questions = read_questions(&std::fs::read_to_string(format!("{dir}/questions.txt")).expect("questions.txt"));
    let said = read_messages(&std::fs::read_to_string(format!("{dir}/messages.txt")).expect("messages.txt"));
    for f in &person { assert!(said.contains_key(&f.key), "messages.txt has no message for {}", f.key); }
    let by_key: HashMap<&str, &Fact> = person.iter().map(|f| (f.key.as_str(), f)).collect();

    let data = own_data_folder();
    let model = model_under_test(&backend, on_device);

    let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(4)
        .after_connect(|conn, _| Box::pin(async move { sqlx::query("PRAGMA busy_timeout=15000").execute(&mut *conn).await?; Ok(()) }))
        .connect(&crate::db::get_db_url()).await.expect("the run's database");
    sqlx::migrate!("./migrations").run(&pool).await.expect("migrations");
    // The app writes down here why a fact was not stored (`set_extraction_outcome`).
    sqlx::query("INSERT INTO conversation_sessions (session_id, user_id, title) VALUES (?, ?, 'memory check')").bind(SESSION).bind(USER).execute(&pool).await.expect("the conversation");

    let mut told: Vec<&Fact> = person.iter().collect();
    told.sort_by(|a, b| a.told_on.cmp(&b.told_on)); // the file's order within a day
    let sink: std::sync::Arc<dyn crate::response_sink::ResponseSink> = std::sync::Arc::new(crate::memory_jobs::NullSink);
    let engine = crate::conversation_engine::ConversationEngine::new();
    let max_facts = crate::memory_prompts::max_facts(on_device);
    let started = std::time::Instant::now();
    let mut calls = 0usize;
    let mut stopped_before: Option<usize> = None;
    let mut key_of: HashMap<i32, String> = HashMap::new();
    let mut records: Vec<serde_json::Value> = Vec::new();

    for (n, f) in told.iter().enumerate().take(first) {
        // Call 2, one call for each fact it may list, and one for a name correction.
        if calls + 2 + max_facts > cap { stopped_before = Some(n); break; }
        let message = &said[&f.key];
        let t = std::time::Instant::now();
        *crate::memory_extras::TOLD_AT.lock().unwrap() = Some(noon_of(&f.told_on));
        let last_memory: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM memories").fetch_one(&pool).await.unwrap();
        let last_link: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM memory_links").fetch_one(&pool).await.unwrap();
        let mut record = json!({ "key": f.key, "told_on": f.told_on, "message": message });

        // "Gate 1" of `generate_reply`: filler and requests to rewrite never reach a model.
        if !engine.is_memory_worthy(message) || crate::memory_extras::is_rewrite_request(message) {
            record["outcome"] = json!("never sent to the memory step");
            records.push(record);
            continue;
        }
        let (query_entities, _, _) = search_inputs(message).await;
        // As `memory_jobs::process` makes it from a job.
        let bg = crate::commands::chat::MemoryBg {
            bg_message: message.clone(), bg_user_id: USER.into(), bg_session_id: SESSION.into(), bg_forced_backend: backend.clone(),
            bg_source_type: "conversation", bg_containment_mode: "sovereign".into(), bg_sink: sink.clone(),
            bg_is_explicit_remember: false, bg_user_name: Some("Sam".into()), bg_recent_turns: None, query_entities,
            bg_correction: crate::memory_prompts::detect_name_correction(message), bg_sibling_ids: Vec::new(),
            bg_pictures: std::sync::Arc::new(Vec::new()), bg_picture_follows_request: false,
        };

        // Call 2. A failed call is tried again, as the job queue tries a failed job again.
        let mut facts: Result<Vec<crate::memory_prompts::ExtractedFact>, String> = Err("not tried".into());
        for attempt in 0..3u64 {
            if calls + 2 + max_facts > cap { break; }
            if attempt > 0 { tokio::time::sleep(std::time::Duration::from_secs(5 * attempt)).await; }
            calls += 1;
            facts = crate::commands::chat::extract_facts(&bg).await;
            tokio::time::sleep(delay).await;
            if facts.is_ok() { break; }
        }
        let mut facts = match facts {
            Ok(found) => found,
            Err(e) => {
                record["outcome"] = json!("call 2 failed");
                record["error"] = json!(e.chars().take(200).collect::<String>());
                records.push(record);
                continue;
            }
        };
        if let Some((wrong, right)) = &bg.bg_correction {
            if !facts.iter().any(|x| x.fact.contains(right.as_str()) && x.fact.contains(wrong.as_str())) {
                facts.insert(0, crate::memory_prompts::ExtractedFact {
                    fact: format!("{} and {} are the same person; the correct name is {}. Earlier memories that say {} mean {}.", wrong, right, right, wrong, right),
                    title: Some(format!("Name correction: {} is {}", wrong, right)),
                    extras: Default::default(),
                });
            }
        }
        record["facts"] = json!(facts.iter().map(|x| json!({ "fact": x.fact, "title": x.title, "passing": x.extras.passing, "event_date": x.extras.event_date })).collect::<Vec<_>>());
        let listed = facts.len();

        let mut stored: Vec<i32> = Vec::new();
        let mut why: Vec<String> = Vec::new();
        for fact in facts {
            let mut this = bg.clone();
            this.bg_sibling_ids = stored.clone();
            sqlx::query("UPDATE conversation_sessions SET last_extraction = NULL WHERE session_id = ?").bind(SESSION).execute(&pool).await.unwrap();
            calls += 1;
            let id = crate::commands::chat::run_memory_background(this, fact).await;
            let outcome: Option<String> = sqlx::query_scalar("SELECT last_extraction FROM conversation_sessions WHERE session_id = ?").bind(SESSION).fetch_one(&pool).await.unwrap();
            why.push(outcome.unwrap_or_else(|| "no outcome written down".into()));
            if let Some(id) = id { stored.push(id); }
            tokio::time::sleep(delay).await;
        }
        if stored.len() > 1 {
            for i in 0..stored.len() {
                for j in (i + 1)..stored.len() {
                    let _ = crate::memory::create_memory_link(&pool, stored[j], stored[i], "related", 1.0, Some("said in the same message"), "same_message").await;
                }
            }
        }

        // A card the app would raise now, answered as the made-up person would answer it.
        let mut cards = Vec::new();
        for card in crate::commands::memory::list_pending_memory_cards(USER.into()).await.unwrap_or_default() {
            let Some(card_id) = card["card_id"].as_i64() else { continue };
            let old_id = card["memoryA"]["id"].as_i64().unwrap_or(0) as i32;
            let old_key = key_of.get(&old_id).cloned().unwrap_or_default();
            let replaced = by_key.get(old_key.as_str()).map_or(false, |old| old.marks.iter().any(|(m, v)| m == "replaced-by" && *v == f.key));
            let side_by_side = f.marks.iter().any(|(m, v)| m == "contradicts" && *v == old_key);
            let answer = if replaced { "keep_new" } else if side_by_side { "keep_both" } else { "not_a_contradiction" };
            // The on-device model's card is about two stored memories; a cloud model's holds
            // the new one back until the answer.
            let held_back = card.get("stored_memory_id").and_then(|v| v.as_i64()).is_none();
            let done = match card.get("stored_memory_id").and_then(|v| v.as_i64()) {
                Some(new_id) => crate::commands::memory::resolve_stored_conflict(new_id as i32, old_id, answer.into(), None, USER.into(), SESSION.into()).await,
                None => crate::commands::memory::resolve_memory_conflict_v2(card["pending_memory"].to_string(), old_id, answer.into(), None, card["relationships"].to_string(), USER.into(), SESSION.into()).await,
            };
            let _ = crate::commands::memory::answer_memory_card(card_id, answer.into()).await;
            cards.push(json!({ "about": old_key, "answer": answer, "held_back": held_back, "error": done.err() }));
        }

        // The day the message was told, for the memories and the links it made.
        let when = noon_of(&f.told_on);
        let new_ids: Vec<i32> = sqlx::query_scalar("SELECT id FROM memories WHERE id > ? ORDER BY id").bind(last_memory).fetch_all(&pool).await.unwrap();
        for id in &new_ids {
            key_of.insert(*id, f.key.clone());
            sqlx::query("UPDATE memories SET created_at = ?, updated_at = ? WHERE id = ?").bind(when).bind(when).bind(id).execute(&pool).await.unwrap();
        }
        let new_links: Vec<i32> = sqlx::query_scalar("SELECT id FROM memory_links WHERE id > ? ORDER BY id").bind(last_link).fetch_all(&pool).await.unwrap();
        for link in new_links {
            sqlx::query("UPDATE memory_links SET created_at = ? WHERE id = ?").bind(when + chrono::Duration::seconds(link as i64)).bind(link).execute(&pool).await.unwrap();
        }

        record["outcome"] = json!(if !new_ids.is_empty() { "stored" } else if listed == 0 { "call 2 listed nothing" } else { "not stored" });
        record["stored"] = json!(new_ids);
        record["why"] = json!(why);
        record["cards"] = json!(cards);
        record["seconds"] = json!((t.elapsed().as_secs_f64() * 10.0).round() / 10.0);
        records.push(record);
        if (n + 1) % 10 == 0 {
            println!("[memory check, written] {} of {} messages, at most {} model calls, {} s", n + 1, told.len().min(first), calls, started.elapsed().as_secs());
            let _ = std::fs::write(format!("{out_file}.partial"), serde_json::to_string(&json!({ "messages": records })).unwrap());
        }
    }
    *crate::memory_extras::TOLD_AT.lock().unwrap() = None;
    let writing_seconds = started.elapsed().as_secs();

    // The state of the world the questions are asked in (see the note above the test).
    let now = chrono::Utc::now();
    let written: Vec<(i32, Option<String>, i64, Option<chrono::DateTime<chrono::Utc>>)> = sqlx::query_as(
        "SELECT id, temporal_status, is_ephemeral, expires_at FROM memories ORDER BY id").fetch_all(&pool).await.unwrap();
    let mut marked_passing: std::collections::HashSet<i32> = std::collections::HashSet::new();
    for (id, status, passing, expires_at) in &written {
        let f = by_key[key_of[id].as_str()];
        let has = |mark: &str| f.marks.iter().any(|(m, _)| m == mark);
        if *passing != 0 {
            marked_passing.insert(*id);
            let day = if has("until") { now + chrono::Duration::days(10) }
                else if has("ran-out") { now - chrono::Duration::days(3) }
                else { expires_at.unwrap_or(noon_of(&f.told_on) + chrono::Duration::days(crate::memory_extras::PASSING_DAYS)) };
            sqlx::query("UPDATE memories SET expires_at = ? WHERE id = ?").bind(day).bind(id).execute(&pool).await.unwrap();
        }
        if has("done") && status.as_deref() != Some("superseded") {
            crate::memory::set_temporal_status(&pool, *id, Some("completed")).await.expect("status");
        }
    }

    let asked = ask_all(&pool, &questions).await;

    let rows: Vec<(i32, Option<String>, String, String, Option<String>, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, title, content, namespace, tags, temporal_status, expires_at, entities_detected FROM memories ORDER BY id").fetch_all(&pool).await.unwrap();
    let today: String = sqlx::query_scalar("SELECT date('now')").fetch_one(&pool).await.unwrap();
    let memories: Vec<serde_json::Value> = rows.iter().map(|(id, title, content, namespace, tags, status, expires_at, entities)| {
        let f = by_key[key_of[id].as_str()];
        let state = match (status.as_deref(), expires_at.as_deref()) {
            (Some("superseded"), _) => "replaced",
            (Some("completed"), _) => "done",
            (_, Some(day)) if day.get(..10).unwrap_or("") < today.as_str() => "ran out",
            _ => "current",
        };
        let names: Vec<String> = entities.as_deref().and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
            .and_then(|v| v.as_array().cloned()).unwrap_or_default().iter()
            .filter_map(|e| e.get("word").and_then(|w| w.as_str()).map(String::from)).collect();
        json!({
            "id": id, "key": f.key, "subjects": f.subjects, "namespace": namespace, "title": title, "fact": content,
            "tags": tags.as_deref().and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok()),
            "state": state, "marked_passing_by_the_model": marked_passing.contains(id), "names_stored": names,
        })
    }).collect();
    let links: Vec<(i32, i32, String, f32, String)> = sqlx::query_as(
        "SELECT source_memory_id, target_memory_id, relation_type, confidence, created_by FROM memory_links ORDER BY id").fetch_all(&pool).await.unwrap();

    // The same store with each vector made from the title and the fact, as an edit, a
    // restore and the renewal make it.
    let texts: Vec<(i32, String)> = rows.iter().map(|(id, title, content, ..)| (*id, crate::memory::embedding_text(title.as_deref(), content))).collect();
    let batch: Vec<String> = texts.iter().map(|(_, t)| t.clone()).collect();
    let vectors: Vec<Vec<f32>> = tokio::task::spawn_blocking(move || batch.iter().map(|t| crate::llm::local_embeddings::generate_local_embedding(t).expect("embedding")).collect())
        .await.expect("embedding task");
    for ((id, _), v) in texts.iter().zip(vectors) {
        let blob: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
        sqlx::query("UPDATE memories SET embedding = ?, embedding_scheme = ? WHERE id = ?").bind(blob).bind(crate::memory::EMBEDDING_SCHEME).bind(id).execute(&pool).await.unwrap();
    }
    let asked_title_and_fact = ask_all(&pool, &questions).await;

    let run = json!({
        "what": "the made-up person's messages through the app's memory-making step with one model, then the questions",
        "backend": if on_device { "a model on the device" } else { backend.as_str() },
        "model": model,
        "app_rules": { "bar": crate::memory::RECALL_BAR, "at_least": crate::memory::RECALL_AT_LEAST },
        "each_message_told_on_its_own_day": true,
        "messages_in_all": told.len(), "stopped_before_message": stopped_before,
        "model_calls_at_most": calls, "no_more_calls_than": if cap > 1_000_000 { None } else { Some(cap) },
        "seconds_writing": writing_seconds, "seconds": started.elapsed().as_secs(),
        "messages": records, "memories": memories,
        "links": links.iter().map(|(s, t, r, c, by)| json!({ "source": s, "target": t, "relation": r, "confidence": c, "made_by": by })).collect::<Vec<_>>(),
        "asked": asked, "asked_title_and_fact": asked_title_and_fact,
    });
    std::fs::write(&out_file, serde_json::to_string(&run).unwrap()).expect("the result file");
    let _ = std::fs::remove_file(format!("{out_file}.partial"));
    println!("[memory check, written] {}: {} messages, {} memories, at most {} model calls, {} s -> {out_file} (the run's data folder: {})",
        run["model"], run["messages"].as_array().map_or(0, |m| m.len()), run["memories"].as_array().map_or(0, |m| m.len()), calls, started.elapsed().as_secs(), data.display());
}

/// A fact about someone else in the person's life, told inside a conversation (Matt,
/// 2026-12-26, on the smaller findings of the second half: "go ahead and measure what you
/// suggest for the first one"). 45 of the made-up person's 250 messages say no I, me, my
/// or we ("Ruth lives in Dover with her husband Theo and their daughter Ana."), and told
/// alone many of them gave no memory: the fact-listing call is asked for the facts about
/// the person and cannot know whose sister Ruth is. In the app that call also gets the two
/// turns just before the message. Here each of the 45 goes to that call twice with the
/// model under test: after two turns that speak of the same person or thing, and after two
/// turns about something else (`turns_before.txt`). Nothing is stored; what is counted is
/// how often the call lists a fact.
///
///   MEMORY_WRITTEN_BACKEND    as for `written_by_a_model`
///   MEMORY_WRITTEN_OUT        the result file
///   MEMORY_WRITTEN_MAX_CALLS  no more model calls than this (90: two for each message);
///                             a call that fails is not made again
///   MEMORY_WRITTEN_DELAY_MS   a pause after each model call
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn people_facts_in_a_conversation() {
    use serde_json::json;
    let _env = crate::chat_harness_tests::hold_env();
    let dir = std::env::var("MEMORY_CHECK_DIR").unwrap_or_else(|_| "../../labs/memory_check".into());
    let backend = std::env::var("MEMORY_WRITTEN_BACKEND").expect("MEMORY_WRITTEN_BACKEND: anthropic, openai, xai, mistral or the path of a .gguf file");
    let out_file = std::env::var("MEMORY_WRITTEN_OUT").expect("MEMORY_WRITTEN_OUT: the result file");
    let on_device = crate::commands::chat::is_local_backend(&backend);
    let cap: usize = std::env::var("MEMORY_WRITTEN_MAX_CALLS").ok().and_then(|v| v.parse().ok()).unwrap_or(90);
    let delay = std::time::Duration::from_millis(std::env::var("MEMORY_WRITTEN_DELAY_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(0));

    let person = read_person(&std::fs::read_to_string(format!("{dir}/person.txt")).expect("person.txt"));
    let said = read_messages(&std::fs::read_to_string(format!("{dir}/messages.txt")).expect("messages.txt"));
    // key or the start of several keys | what the person said just before | what Zynkbot answered
    let turns: Vec<Vec<String>> = data_lines(&std::fs::read_to_string(format!("{dir}/turns_before.txt")).expect("turns_before.txt")).into_iter().map(|line| {
        let f = fields(line);
        assert_eq!(f.len(), 3, "key | the person | Zynkbot: {line}");
        f
    }).collect();
    // As `recent_turns_text` in commands/chat.rs makes it from a conversation.
    let as_the_app_gives_it = |t: &Vec<String>| format!("User: {}\nZynkbot: {}", crate::conversation_engine::cut_chars(&t[1], 300), crate::conversation_engine::cut_chars(&t[2], 300));
    let something_else = turns.iter().find(|t| t[0] == "*").expect("turns_before.txt: the line that starts with a star");

    let data = own_data_folder();
    let model = model_under_test(&backend, on_device);
    let sink: std::sync::Arc<dyn crate::response_sink::ResponseSink> = std::sync::Arc::new(crate::memory_jobs::NullSink);
    let engine = crate::conversation_engine::ConversationEngine::new();
    let started = std::time::Instant::now();
    let about_others: Vec<&Fact> = person.iter().filter(|f| !crate::memory::speaks_of_the_person(&said[&f.key])).collect();
    const SETTINGS: [&str; 2] = ["the same person or thing", "something else"];
    let (mut calls, mut failed, mut listed, mut stopped) = (0usize, 0usize, [0usize; 2], false);
    let mut records: Vec<serde_json::Value> = Vec::new();

    'messages: for f in &about_others {
        let message = &said[&f.key];
        assert!(engine.is_memory_worthy(message) && !crate::memory_extras::is_rewrite_request(message), "never sent to the memory step: {message}");
        let same: Vec<&Vec<String>> = turns.iter().filter(|t| t[0] != "*" && f.key.starts_with(t[0].as_str())).collect();
        assert_eq!(same.len(), 1, "turns_before.txt: one line for {}", f.key);
        let (query_entities, _, _) = search_inputs(message).await;
        // Read against the day the message was told, as in `written_by_a_model`.
        *crate::memory_extras::TOLD_AT.lock().unwrap() = Some(noon_of(&f.told_on));
        for (n, before) in [same[0], something_else].into_iter().enumerate() {
            if calls >= cap { stopped = true; break 'messages; }
            let bg = crate::commands::chat::MemoryBg {
                bg_message: message.clone(), bg_user_id: USER.into(), bg_session_id: SESSION.into(), bg_forced_backend: backend.clone(),
                bg_source_type: "conversation", bg_containment_mode: "sovereign".into(), bg_sink: sink.clone(),
                bg_is_explicit_remember: false, bg_user_name: Some("Sam".into()), bg_recent_turns: Some(as_the_app_gives_it(before)),
                query_entities: query_entities.clone(), bg_correction: None, bg_sibling_ids: Vec::new(),
                bg_pictures: std::sync::Arc::new(Vec::new()), bg_picture_follows_request: false,
            };
            calls += 1;
            let found = crate::commands::chat::extract_facts(&bg).await;
            tokio::time::sleep(delay).await;
            let mut record = json!({ "key": f.key, "message": message, "turns_about": SETTINGS[n], "turns": bg.bg_recent_turns });
            match found {
                Ok(facts) => {
                    if !facts.is_empty() { listed[n] += 1; }
                    record["facts"] = json!(facts.iter().map(|x| json!({ "fact": x.fact, "title": x.title, "passing": x.extras.passing })).collect::<Vec<_>>());
                }
                Err(e) => {
                    failed += 1;
                    record["error"] = json!(e.chars().take(200).collect::<String>());
                }
            }
            records.push(record);
        }
        if records.len() % 20 == 0 {
            println!("[memory check, in a conversation] {} of {} messages, {} model calls, {} s", records.len() / 2, about_others.len(), calls, started.elapsed().as_secs());
        }
    }

    *crate::memory_extras::TOLD_AT.lock().unwrap() = None;
    let run = json!({
        "what": "the made-up person's messages that say no I, me, my or we, through the app's fact-listing call with the two turns before them",
        "backend": if on_device { "a model on the device" } else { backend.as_str() },
        "model": model, "messages_in_all": about_others.len(), "stopped_early": stopped,
        "model_calls": calls, "calls_that_failed": failed, "no_more_calls_than": cap, "seconds": started.elapsed().as_secs(),
        "listed_a_fact": { SETTINGS[0]: listed[0], SETTINGS[1]: listed[1] },
        "calls": records,
    });
    std::fs::write(&out_file, serde_json::to_string(&run).unwrap()).expect("the result file");
    println!("[memory check, in a conversation] {}: {} messages; a fact was listed for {} after turns about {}, for {} after turns about {}; {} model calls, {} failed, {} s -> {out_file} (the run's data folder: {})",
        run["model"], about_others.len(), listed[0], SETTINGS[0], listed[1], SETTINGS[1], calls, failed, started.elapsed().as_secs(), data.display());
}
