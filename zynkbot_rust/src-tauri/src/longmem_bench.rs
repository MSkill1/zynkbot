//! LongMemEval through the app's own memory code (Matt, 2026-12-27: "We haven't discussed the
//! benchmark long mem eval, but go ahead and do it and then explain it to me.").
//!
//! LongMemEval (Wu et al., ICLR 2025; MIT license) is 500 questions about what a chat
//! assistant remembers of a made-up user. Each question comes with that user's earlier
//! conversations with an assistant, each with its date, and with the right answer. The data
//! is not in this repository; `labs/longmemeval/README.md` says where it comes from.
//!
//! What this test does with one question:
//! 1. The made-up user's messages go to the app's memory-making step one by one, in the
//!    order of their dates, each as of the moment it was sent (`memory_extras::TOLD_AT`), each
//!    with the two turns before it, as the app hands them over: `commands::chat::extract_facts`
//!    (call 2) and, for each fact, `commands::chat::run_memory_background` (the duplicate
//!    checks, call 3, the storing), put together as `memory_jobs::process` puts them. What
//!    the assistant of the data answered is never made into a memory, because the app makes
//!    memories of the person's own messages only.
//! 2. A card the app raises ("these two contradict each other") is answered "keep both".
//! 3. The question is asked as a first message of a new conversation: the app's search, the
//!    linked memories, the budget, the prompt (`ConversationEngine::build_prompt`) and one
//!    call to the model. The clock in the prompt is set to the question's own date.
//! 4. A second model judges the reply against the right answer with LongMemEval's own
//!    judging texts (`src/evaluation/evaluate_qa.py` of the benchmark), yes or no.
//!
//!   LONGMEM_FILE       longmemeval_oracle.json or longmemeval_s_cleaned.json
//!   LONGMEM_IDS        a JSON list of question ids to run (optional: all)
//!   LONGMEM_BACKEND    anthropic, openai, xai, mistral or the path of a .gguf file
//!   LONGMEM_JUDGE      the judging backend (openai)
//!   LONGMEM_OUT        the result file; a run that is started again goes on after the
//!                      questions the file already holds
//!   LONGMEM_MAX_CALLS  no more model calls than this, the ones in the file included
//!
//! The keys are read from the desktop's own installation (`memory_bench::load_desktop_env`).
#![cfg(test)]

use serde_json::{json, Value};
use std::collections::HashSet;

const USER: &str = "lme";

fn own_data_folder() -> std::path::PathBuf {
    let data = std::env::temp_dir().join(format!("zynkbot-longmem-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(data.join("zynkbot")).unwrap();
    std::env::set_var("XDG_DATA_HOME", &data);
    assert_eq!(crate::db::get_app_data_dir(), data.join("zynkbot"), "the app is not using the run's own data folder");
    crate::memory_bench::load_desktop_env();
    data
}

/// "2023/04/10 (Mon) 17:50" on the person's clock.
fn moment(text: &str) -> chrono::DateTime<chrono::Utc> {
    use chrono::TimeZone;
    let t = text.trim();
    let day = chrono::NaiveDate::parse_from_str(t.get(..10).unwrap_or(""), "%Y/%m/%d").unwrap_or_else(|e| panic!("date {t}: {e}"));
    let clock = t.rsplit(' ').next().and_then(|c| chrono::NaiveTime::parse_from_str(c, "%H:%M").ok()).unwrap_or_else(|| chrono::NaiveTime::from_hms_opt(12, 0, 0).unwrap());
    chrono::Local.from_local_datetime(&day.and_time(clock)).earliest().expect("a time on the local clock").with_timezone(&chrono::Utc)
}

/// LongMemEval's judging text for a question (evaluate_qa.py, `get_anscheck_prompt`).
fn judging_text(kind: &str, abstention: bool, question: &str, answer: &str, reply: &str) -> String {
    if abstention {
        return format!("I will give you an unanswerable question, an explanation, and a response from a model. Please answer yes if the model correctly identifies the question as unanswerable. The model could say that the information is incomplete, or some other information is given but the asked information is not.\n\nQuestion: {question}\n\nExplanation: {answer}\n\nModel Response: {reply}\n\nDoes the model correctly identify the question as unanswerable? Answer yes or no only.");
    }
    match kind {
        "single-session-user" | "single-session-assistant" | "multi-session" => format!("I will give you a question, a correct answer, and a response from a model. Please answer yes if the response contains the correct answer. Otherwise, answer no. If the response is equivalent to the correct answer or contains all the intermediate steps to get the correct answer, you should also answer yes. If the response only contains a subset of the information required by the answer, answer no. \n\nQuestion: {question}\n\nCorrect Answer: {answer}\n\nModel Response: {reply}\n\nIs the model response correct? Answer yes or no only."),
        "temporal-reasoning" => format!("I will give you a question, a correct answer, and a response from a model. Please answer yes if the response contains the correct answer. Otherwise, answer no. If the response is equivalent to the correct answer or contains all the intermediate steps to get the correct answer, you should also answer yes. If the response only contains a subset of the information required by the answer, answer no. In addition, do not penalize off-by-one errors for the number of days. If the question asks for the number of days/weeks/months, etc., and the model makes off-by-one errors (e.g., predicting 19 days when the answer is 18), the model's response is still correct. \n\nQuestion: {question}\n\nCorrect Answer: {answer}\n\nModel Response: {reply}\n\nIs the model response correct? Answer yes or no only."),
        "knowledge-update" => format!("I will give you a question, a correct answer, and a response from a model. Please answer yes if the response contains the correct answer. Otherwise, answer no. If the response contains some previous information along with an updated answer, the response should be considered as correct as long as the updated answer is the required answer.\n\nQuestion: {question}\n\nCorrect Answer: {answer}\n\nModel Response: {reply}\n\nIs the model response correct? Answer yes or no only."),
        "single-session-preference" => format!("I will give you a question, a rubric for desired personalized response, and a response from a model. Please answer yes if the response satisfies the desired response. Otherwise, answer no. The model does not need to reflect all the points in the rubric. The response is correct as long as it recalls and utilizes the user's personal information correctly.\n\nQuestion: {question}\n\nRubric: {answer}\n\nModel Response: {reply}\n\nIs the model response correct? Answer yes or no only."),
        other => panic!("LongMemEval has no judging text for the kind {other}"),
    }
}

fn text_of(v: &Value) -> String {
    match v { Value::String(s) => s.clone(), other => other.to_string() }
}

async fn ask(prompt: &str, backend: &str, calls: &mut usize) -> Result<String, String> {
    let mut last = Err("not tried".to_string());
    for attempt in 0..3u64 {
        if attempt > 0 { tokio::time::sleep(std::time::Duration::from_secs(5 * attempt)).await; }
        *calls += 1;
        last = crate::call_backend_with_prompt(prompt, backend).await;
        if last.is_ok() { break; }
    }
    last
}

#[test]
fn the_dates_of_the_data_are_read_on_the_persons_clock_and_every_kind_has_a_judging_text() {
    use chrono::{Datelike, Timelike};
    let at = moment("2023/04/10 (Mon) 17:50").with_timezone(&chrono::Local);
    assert_eq!((at.year(), at.month(), at.day(), at.hour(), at.minute()), (2023, 4, 10, 17, 50));
    for kind in ["single-session-user", "single-session-assistant", "multi-session", "temporal-reasoning", "knowledge-update", "single-session-preference"] {
        let t = judging_text(kind, false, "Q?", "A.", "R.");
        assert!(t.contains("Question: Q?") && t.contains("Model Response: R.") && t.ends_with("Answer yes or no only."), "{t}");
    }
    assert!(judging_text("multi-session", true, "Q?", "A.", "R.").contains("unanswerable question"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn longmemeval() {
    let _env = crate::chat_harness_tests::hold_env();
    let file = std::env::var("LONGMEM_FILE").expect("LONGMEM_FILE: the benchmark's question file");
    let backend = std::env::var("LONGMEM_BACKEND").expect("LONGMEM_BACKEND: anthropic, openai, xai, mistral or the path of a .gguf file");
    let judge = std::env::var("LONGMEM_JUDGE").unwrap_or_else(|_| "openai".into());
    let out_file = std::env::var("LONGMEM_OUT").expect("LONGMEM_OUT: the result file");
    let cap: usize = std::env::var("LONGMEM_MAX_CALLS").ok().and_then(|v| v.parse().ok()).expect("LONGMEM_MAX_CALLS: no more model calls than this");
    let on_device = crate::commands::chat::is_local_backend(&backend);
    let max_facts = crate::memory_prompts::max_facts(on_device);

    let all: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&file).expect("the question file")).expect("the question file parses");
    let wanted: Option<HashSet<String>> = std::env::var("LONGMEM_IDS").ok().map(|p| {
        let ids: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(p).expect("the id file")).expect("the id file parses");
        ids.iter().map(text_of).collect()
    });
    let questions: Vec<&Value> = all.iter().filter(|q| wanted.as_ref().map_or(true, |w| w.contains(&text_of(&q["question_id"])))).collect();

    // A run that is started again goes on after what the file holds.
    let mut records: Vec<Value> = std::fs::read_to_string(&out_file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["questions"].as_array().cloned()).unwrap_or_default();
    let done: HashSet<String> = records.iter().map(|r| text_of(&r["question_id"])).collect();
    let mut calls: usize = records.iter().map(|r| r["model_calls_at_most"].as_u64().unwrap_or(0) as usize).sum();

    let data = own_data_folder();
    let model = if on_device { std::path::Path::new(&backend).file_stem().and_then(|s| s.to_str()).unwrap_or("model").to_string() } else {
        let var = format!("{}_MODEL", backend.to_uppercase());
        std::env::var(&var).unwrap_or_else(|_| format!("{backend}, the app's default"))
    };
    let judge_model = std::env::var(format!("{}_MODEL", judge.to_uppercase())).unwrap_or_else(|_| format!("{judge}, the app's default"));
    let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(4)
        .after_connect(|conn, _| Box::pin(async move { sqlx::query("PRAGMA busy_timeout=15000").execute(&mut *conn).await?; Ok(()) }))
        .connect(&crate::db::get_db_url()).await.expect("the run's database");
    sqlx::migrate!("./migrations").run(&pool).await.expect("migrations");
    let sink: std::sync::Arc<dyn crate::response_sink::ResponseSink> = std::sync::Arc::new(crate::memory_jobs::NullSink);
    let engine = crate::conversation_engine::ConversationEngine::new().with_on_device(on_device);
    let started = std::time::Instant::now();
    let mut stopped_at: Option<String> = None;

    let write_out = |records: &Vec<Value>, calls: usize, stopped_at: &Option<String>, seconds: u64| {
        let scored: Vec<&Value> = records.iter().filter(|r| r["right"].is_boolean()).collect();
        let mut by_kind: std::collections::BTreeMap<String, (usize, usize)> = Default::default();
        for r in &scored {
            let kind = if r["abstention"] == json!(true) { "abstention".to_string() } else { text_of(&r["kind"]) };
            let e = by_kind.entry(kind).or_default();
            e.1 += 1;
            if r["right"] == json!(true) { e.0 += 1; }
        }
        let run = json!({
            "what": "LongMemEval questions through the app's memory-making step, its recall and one reply, judged with the benchmark's own judging texts",
            "file": std::path::Path::new(&file).file_name().and_then(|n| n.to_str()),
            "backend": if on_device { "a model on the device" } else { backend.as_str() }, "model": model, "judge": judge_model,
            "app_rules": { "bar": crate::memory::RECALL_BAR, "at_least": crate::memory::RECALL_AT_LEAST },
            "questions_asked_for": questions.len(), "questions_scored": scored.len(),
            "right": scored.iter().filter(|r| r["right"] == json!(true)).count(),
            "by_kind": by_kind.iter().map(|(k, (right, of))| json!({ "kind": k, "right": right, "of": of })).collect::<Vec<_>>(),
            "model_calls_at_most": calls, "no_more_calls_than": cap, "stopped_before_question": stopped_at, "seconds_this_start": seconds,
            "questions": records,
        });
        std::fs::write(&out_file, serde_json::to_string(&run).unwrap()).expect("the result file");
    };

    for q in &questions {
        let qid = text_of(&q["question_id"]);
        if done.contains(&qid) { continue; }
        let kind = text_of(&q["question_type"]);
        let abstention = qid.ends_with("_abs");
        // The sessions in the order of their dates.
        let mut sessions: Vec<(chrono::DateTime<chrono::Utc>, String, &Vec<Value>)> = Vec::new();
        for ((sid, date), turns) in q["haystack_session_ids"].as_array().unwrap().iter().zip(q["haystack_dates"].as_array().unwrap()).zip(q["haystack_sessions"].as_array().unwrap()) {
            sessions.push((moment(&text_of(date)), text_of(sid), turns.as_array().unwrap()));
        }
        sessions.sort_by(|a, b| a.0.cmp(&b.0));
        let user_turns: usize = sessions.iter().map(|s| s.2.iter().filter(|t| t["role"] == json!("user")).count()).sum();
        // Room for this question's messages, its reply and its judging, by a fair guess of
        // two calls a message; the hard stop is inside the loop.
        if calls + 2 * user_turns + 2 > cap { stopped_at = Some(qid.clone()); break; }

        for table in ["memory_links", "memory_entities", "memory_cards", "memory_jobs", "sync_outbox", "memories", "conversation_sessions"] {
            sqlx::query(&format!("DELETE FROM {table}")).execute(&pool).await.unwrap_or_else(|e| panic!("could not empty {table}: {e}"));
        }
        let calls_before = calls;
        let t0 = std::time::Instant::now();
        let mut from_evidence: HashSet<i32> = HashSet::new();
        let (mut evidence_user_turns, mut evidence_assistant_turns, mut sent, mut not_sent, mut failed, mut cards_answered) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
        let mut out_of_room = false;

        'sessions: for (at, sid, turns) in &sessions {
            let session = format!("lme-{qid}-{sid}");
            sqlx::query("INSERT OR IGNORE INTO conversation_sessions (session_id, user_id, title) VALUES (?, ?, 'LongMemEval')").bind(&session).bind(USER).execute(&pool).await.expect("the conversation");
            for (i, turn) in turns.iter().enumerate() {
                let evidence = turn["has_answer"] == json!(true);
                if turn["role"] != json!("user") { if evidence { evidence_assistant_turns += 1; } continue; }
                if evidence { evidence_user_turns += 1; }
                let message = text_of(&turn["content"]);
                if !engine.is_memory_worthy(&message) || crate::memory_extras::is_rewrite_request(&message) { not_sent += 1; continue; }
                if calls + 1 + max_facts + 2 > cap { out_of_room = true; break 'sessions; }
                let told_at = *at + chrono::Duration::minutes(i as i64);
                *crate::memory_extras::TOLD_AT.lock().unwrap() = Some(told_at);
                let last_memory: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM memories").fetch_one(&pool).await.unwrap();
                let last_link: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM memory_links").fetch_one(&pool).await.unwrap();
                // The last two turns as "User: … / Zynkbot: …", each cut to 300 characters
                // (`commands::chat::recent_turns_text`).
                let before: Vec<String> = turns[i.saturating_sub(2)..i].iter().map(|t| {
                    let who = if t["role"] == json!("user") { "User" } else { "Zynkbot" };
                    format!("{}: {}", who, crate::conversation_engine::cut_chars(&text_of(&t["content"]), 300))
                }).collect();
                let (query_entities, _, _) = crate::memory_check::search_inputs(&message).await;
                let bg = crate::commands::chat::MemoryBg {
                    bg_message: message.clone(), bg_user_id: USER.into(), bg_session_id: session.clone(), bg_forced_backend: backend.clone(),
                    bg_source_type: "conversation", bg_containment_mode: "sovereign".into(), bg_sink: sink.clone(),
                    bg_is_explicit_remember: false, bg_user_name: None, bg_recent_turns: if before.is_empty() { None } else { Some(before.join("\n")) }, query_entities,
                    bg_correction: crate::memory_prompts::detect_name_correction(&message), bg_sibling_ids: Vec::new(),
                    bg_pictures: std::sync::Arc::new(Vec::new()), bg_picture_follows_request: false,
                };
                let mut facts: Result<Vec<crate::memory_prompts::ExtractedFact>, String> = Err("not tried".into());
                for attempt in 0..3u64 {
                    if calls + 1 + max_facts + 2 > cap { break; }
                    if attempt > 0 { tokio::time::sleep(std::time::Duration::from_secs(5 * attempt)).await; }
                    calls += 1;
                    facts = crate::commands::chat::extract_facts(&bg).await;
                    if facts.is_ok() { break; }
                }
                let Ok(facts) = facts else { failed += 1; continue };
                sent += 1;
                let mut stored: Vec<i32> = Vec::new();
                for fact in facts {
                    let mut this = bg.clone();
                    this.bg_sibling_ids = stored.clone();
                    calls += 1;
                    if let Some(id) = crate::commands::chat::run_memory_background(this, fact).await { stored.push(id); }
                }
                for a in 0..stored.len() {
                    for b in (a + 1)..stored.len() {
                        let _ = crate::memory::create_memory_link(&pool, stored[b], stored[a], "related", 1.0, Some("said in the same message"), "same_message").await;
                    }
                }
                // A card the app would raise now: both facts are kept.
                for card in crate::commands::memory::list_pending_memory_cards(USER.into()).await.unwrap_or_default() {
                    let Some(card_id) = card["card_id"].as_i64() else { continue };
                    let old_id = card["memoryA"]["id"].as_i64().unwrap_or(0) as i32;
                    let _ = match card.get("stored_memory_id").and_then(|v| v.as_i64()) {
                        Some(new_id) => crate::commands::memory::resolve_stored_conflict(new_id as i32, old_id, "keep_both".into(), None, USER.into(), session.clone()).await,
                        None => crate::commands::memory::resolve_memory_conflict_v2(card["pending_memory"].to_string(), old_id, "keep_both".into(), None, card["relationships"].to_string(), USER.into(), session.clone()).await,
                    };
                    let _ = crate::commands::memory::answer_memory_card(card_id, "keep_both".into()).await;
                    cards_answered += 1;
                }
                let new_ids: Vec<i32> = sqlx::query_scalar("SELECT id FROM memories WHERE id > ? ORDER BY id").bind(last_memory).fetch_all(&pool).await.unwrap();
                for id in &new_ids {
                    sqlx::query("UPDATE memories SET created_at = ?, updated_at = ? WHERE id = ?").bind(told_at).bind(told_at).bind(id).execute(&pool).await.unwrap();
                    if evidence { from_evidence.insert(*id); }
                }
                let new_links: Vec<i32> = sqlx::query_scalar("SELECT id FROM memory_links WHERE id > ? ORDER BY id").bind(last_link).fetch_all(&pool).await.unwrap();
                for link in new_links {
                    sqlx::query("UPDATE memory_links SET created_at = ? WHERE id = ?").bind(told_at + chrono::Duration::seconds(link as i64)).bind(link).execute(&pool).await.unwrap();
                }
            }
        }
        *crate::memory_extras::TOLD_AT.lock().unwrap() = None;
        if out_of_room { stopped_at = Some(qid.clone()); break; }

        // A passing memory runs out by the question's own day, not by the day of this run.
        let asked_at = moment(&text_of(&q["question_date"]));
        let now = chrono::Utc::now();
        let marked: Vec<(i32, Option<chrono::DateTime<chrono::Utc>>)> = sqlx::query_as("SELECT id, expires_at FROM memories WHERE is_ephemeral = 1").fetch_all(&pool).await.unwrap();
        let mut ran_out: HashSet<i32> = HashSet::new();
        for (id, expires_at) in &marked {
            let over = expires_at.map_or(false, |day| day.date_naive() < asked_at.date_naive());
            if over { ran_out.insert(*id); }
            let day = if over { now - chrono::Duration::days(3) } else { now + chrono::Duration::days(10) };
            sqlx::query("UPDATE memories SET expires_at = ? WHERE id = ?").bind(day).bind(id).execute(&pool).await.unwrap();
        }
        let written: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memories").fetch_one(&pool).await.unwrap();

        // The question, as the first message of a new conversation.
        let question = text_of(&q["question"]);
        let (names, vectors, hints) = crate::memory_check::search_inputs(&question).await;
        let found = crate::memory::hybrid_search_multi(&pool, &vectors, names.clone(), &hints, Some(USER), None, None, if on_device { 10 } else { 30 }).await.expect("search");
        let found = crate::memory::the_persons_own(found);
        let linked = crate::memory::linked_to(&pool, &found).await;
        let for_the_model: Vec<crate::conversation_engine::Memory> = found.iter().chain(linked.iter())
            .map(|mem| crate::conversation_engine::Memory {
                id: mem.id, content: mem.content.clone(), original_text: mem.original_text.clone(), title: mem.title.clone(),
                similarity: mem.similarity, created_at: mem.created_at, event_date: mem.event_date,
            }).collect();
        let handed: Vec<crate::conversation_engine::Memory> = engine.within_budget(&for_the_model, &question, !on_device).into_iter().cloned().collect();
        let clock = |at: chrono::DateTime<chrono::Local>| at.format("%A, %B %-d, %Y at %-I:%M %p %Z").to_string();
        let before_build = clock(chrono::Local::now());
        let prompt = engine.build_prompt(&question, None, if handed.is_empty() { None } else { Some(&handed) }, !on_device, None);
        let after_build = clock(chrono::Local::now());
        let then = clock(asked_at.with_timezone(&chrono::Local));
        assert!(prompt.contains(&before_build) || prompt.contains(&after_build), "the prompt does not hold the clock where this test looks for it");
        let prompt = prompt.replace(&before_build, &then).replace(&after_build, &then);

        let reply = ask(&prompt, &backend, &mut calls).await;
        let answer = text_of(&q["answer"]);
        let (verdict, right) = match &reply {
            Ok(r) => match ask(&judging_text(&kind, abstention, &question, &answer, r), &judge, &mut calls).await {
                Ok(v) => { let yes = v.to_lowercase().contains("yes"); (Some(v), Some(yes)) }
                Err(e) => (Some(format!("the judge could not be asked: {}", e.chars().take(160).collect::<String>())), None),
            },
            Err(_) => (None, None),
        };
        let handed_ids: HashSet<i32> = handed.iter().map(|m| m.id).collect();
        records.push(json!({
            "question_id": qid, "kind": kind, "abstention": abstention, "question": question, "answer": answer,
            "asked_on": text_of(&q["question_date"]), "sessions": sessions.len(),
            "messages": user_turns, "messages_to_the_memory_step": sent, "messages_never_sent": not_sent, "messages_failed": failed,
            "memories_written": written, "marked_passing": marked.len(), "run_out_by_the_question": ran_out.len(), "cards_answered_keep_both": cards_answered,
            "evidence_in_user_messages": evidence_user_turns, "evidence_in_assistant_turns": evidence_assistant_turns,
            "memories_from_evidence_messages": from_evidence.len(),
            "evidence_memories_handed": from_evidence.iter().filter(|id| handed_ids.contains(id)).count(),
            "evidence_memories_run_out": from_evidence.iter().filter(|id| ran_out.contains(id)).count(),
            "found": found.len(), "linked": linked.len(), "handed": handed.len(),
            "reply": reply.as_ref().ok(), "reply_error": reply.as_ref().err().map(|e| e.chars().take(200).collect::<String>()),
            "judge_said": verdict, "right": right,
            "model_calls_at_most": calls - calls_before, "seconds": t0.elapsed().as_secs(),
        }));
        write_out(&records, calls, &stopped_at, started.elapsed().as_secs());
        let scored = records.iter().filter(|r| r["right"].is_boolean()).count();
        let right_so_far = records.iter().filter(|r| r["right"] == json!(true)).count();
        println!("[LongMemEval] {} of {} questions, {} right of {} scored, at most {} model calls, {} s", records.len(), questions.len(), right_so_far, scored, calls, started.elapsed().as_secs());
    }
    write_out(&records, calls, &stopped_at, started.elapsed().as_secs());
    println!("[LongMemEval] done: {} questions in the file, at most {} model calls -> {out_file} (the run's data folder: {})", records.len(), calls, data.display());
}
