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
//! another result file than run.json, and MEMORY_CHECK_CORRECTED_CALL=1 runs the embedding
//! model with its inputs in their places (`llm/local_embeddings.rs`, `run_model`).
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
        sqlx::query("UPDATE memories SET embedding = ? WHERE id = ?").bind(blob).bind(id).execute(pool).await.unwrap();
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
async fn search_inputs(text: &str) -> (Vec<String>, Vec<Vec<f32>>, crate::memory::QueryHints) {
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
    serde_json::json!({
        "found": found.iter().map(|m| m.id).collect::<Vec<_>>(),
        "linked": linked.iter().map(|m| m.id).collect::<Vec<_>>(),
        // the line under the reply lists the found and the linked ones ("STEP 8" in generate_reply)
        "shown": found.iter().chain(linked.iter()).map(|m| m.id).collect::<Vec<_>>(),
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
        "model_call": if crate::llm::local_embeddings::corrected_call() { "corrected" } else { "as the app calls it" },
        // What `report.py` must assume to rebuild the app's lists from the recorded parts:
        // the rules of the code this test was built from (memory.rs: `names_meet`,
        // `linked_to`, `search_text`). A result file without this entry is from before
        // 2026-12-23, when names met as pieces of words, a link brought back a run-out
        // memory, and no follow-up was searched with the message before it.
        "app_rules": { "names": "whole", "links_skip_run_out": true, "follow_up_with_the_message_before": true },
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
