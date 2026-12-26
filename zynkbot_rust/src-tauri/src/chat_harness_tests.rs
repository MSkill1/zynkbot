//! Chat harness (2026-09-29): the real chat path, end to end, against a pretend model.
//!
//! `generate_reply` is run exactly as the app runs it — safety check, memory recall,
//! prompt assembly, model call, reply parsing, memory extraction, history — with one
//! substitution: the model is a tiny OpenAI-compatible HTTP server started inside the
//! test on a loopback port. It answers the streaming chat request with whatever the
//! test scripted, and the app's follow-up "should I remember this?" request with a
//! scripted decision. Nothing inside the app is mocked; the app reaches the pretend
//! model through its own custom-endpoint code (`CUSTOM_API_URL`).
//!
//! Each test gets its own data directory (via `XDG_DATA_HOME`, which is how the app
//! finds its database on Linux), so nothing here touches a real installation. The
//! system models beside the source (`src-tauri/models/system`) are used for the safety
//! classifier, embeddings and entity extraction, as in a dev build.
//!
//! Environment variables are process-wide, so these tests hold `ENV_LOCK` and run one
//! at a time. Run: `LD_LIBRARY_PATH=$PWD/lib/vosk cargo test --lib chat_harness -- --nocapture`
//!
//! Behaviours:
//!   c01 a backend with no credentials falls back to one that can answer
//!       (the fix for a tester's phone, 2026-09-22 — typed chat failed for weeks because
//!       the selected backend could not run and nothing fell back)
//!   c02 the reply is streamed token by token, not delivered whole (KI-025 was stale)
//!   c03 a stored memory reaches the prompt the model sees
//!   c04 "Remember: …" stores the fact verbatim, whatever the model says
//!   c05 a reply carrying a memory marker becomes a stored memory, and the marker
//!       line is not shown to the user
//!   c20 meal prep: the button's sentence gets suggestions and changes no list; the
//!       choice gets the recipe, and the app keeps which dish was picked (2026-12-18)

use crate::response_sink::ResponseSink;
use axum::response::IntoResponse;
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::{Row, SqlitePool};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

static ENV_LOCK: Mutex<()> = Mutex::new(());

/// Also used by the sync harness for the one behaviour that touches the process
/// environment (API keys live in env vars and `.env`).
pub(crate) fn hold_env() -> MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn rt_test<F: std::future::Future<Output = ()>>(f: F) {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(f)
}

// ---------------------------------------------------------------------------
// The pretend model: an OpenAI-compatible server on a loopback port.
// ---------------------------------------------------------------------------

struct FakeModel {
    base_url: String,
    replies: Arc<Mutex<VecDeque<String>>>,
    decision: Arc<Mutex<String>>,
    /// Call 2's answer (the facts JSON); told apart from call 3 by the prompt's "facts" shape.
    facts: Arc<Mutex<String>>,
    requests: Arc<Mutex<Vec<serde_json::Value>>>,
}

impl FakeModel {
    async fn start() -> FakeModel {
        let replies: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::new()));
        let decision = Arc::new(Mutex::new(r#"{"title": "Fact", "relationships": []}"#.to_string()));
        let facts = Arc::new(Mutex::new(r#"{"facts": []}"#.to_string()));
        let requests: Arc<Mutex<Vec<serde_json::Value>>> = Arc::new(Mutex::new(Vec::new()));

        let (r, d, f, q) = (replies.clone(), decision.clone(), facts.clone(), requests.clone());
        let handler = move |axum::Json(body): axum::Json<serde_json::Value>| {
            let (r, d, f, q) = (r.clone(), d.clone(), f.clone(), q.clone());
            async move {
                q.lock().unwrap().push(body.clone());
                let streaming = body.get("stream").and_then(|s| s.as_bool()).unwrap_or(false);
                if streaming {
                    // The chat request. Stream the scripted reply one word at a time,
                    // in the wire format the app's OpenAI client parses.
                    let reply = r.lock().unwrap().pop_front().unwrap_or_else(|| "Okay.".to_string());
                    let mut sse = String::new();
                    for piece in reply.split_inclusive(' ') {
                        let chunk = serde_json::json!({
                            "choices": [{ "delta": { "content": piece }, "finish_reason": null }]
                        });
                        sse.push_str(&format!("data: {}\n\n", chunk));
                    }
                    sse.push_str("data: [DONE]\n\n");
                    ([(axum::http::header::CONTENT_TYPE, "text/event-stream")], sse).into_response()
                } else {
                    // The background calls, made without streaming and parsed as JSON in the
                    // content: call 2 (the facts; its prompt shows the {"facts": [...]} shape)
                    // and call 3 (title and relationships).
                    let prompt = FakeModel::prompt_of(&body);
                    let content = if prompt.contains("\"facts\"") { f.lock().unwrap().clone() } else { d.lock().unwrap().clone() };
                    axum::Json(serde_json::json!({
                        "id": "fake", "model": "fake-model",
                        "choices": [{ "message": { "role": "assistant", "content": content }, "finish_reason": "stop" }],
                        "usage": { "prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0 }
                    })).into_response()
                }
            }
        };

        // A page for the page reader to fetch (c12).
        let page = || async { axum::response::Html("<html><head><title>Contain AI</title></head><body><nav>Menu</nav><main><h1>Contain AI</h1><p>Zynkbot is a private assistant made by Contain AI in Rutland, Vermont. Your data stays on your device.</p></main></body></html>") };
        let app = axum::Router::new()
            .route("/chat/completions", axum::routing::post(handler))
            .route("/page", axum::routing::get(page));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind fake model");
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await.expect("fake model server"); });

        FakeModel { base_url: format!("http://127.0.0.1:{}", port), replies, decision, facts, requests }
    }

    fn will_say(&self, reply: &str) {
        self.replies.lock().unwrap().push_back(reply.to_string());
    }

    /// What call 2 answers next: the facts JSON (memory_prompts.rs shape).
    fn will_extract(&self, json: &str) {
        *self.facts.lock().unwrap() = json.to_string();
    }

    /// Every chat (streaming) request the app has made, in order.
    fn chat_requests(&self) -> Vec<serde_json::Value> {
        self.requests.lock().unwrap().iter()
            .filter(|r| r.get("stream").and_then(|s| s.as_bool()).unwrap_or(false))
            .cloned().collect()
    }

    /// The full text the model was sent for a request (the app sends one user message).
    fn prompt_of(req: &serde_json::Value) -> String {
        req["messages"].as_array().map(|m| m.iter()
            .filter_map(|x| x["content"].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------
// One isolated installation: its own data directory and database.
// ---------------------------------------------------------------------------

struct Bench {
    dir: PathBuf,
    pool: SqlitePool,
    user_id: String,
    session_id: String,
}

impl Bench {
    async fn new(model: &FakeModel) -> Bench {
        let dir = std::env::temp_dir().join(format!("zynkbot-chat-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("zynkbot")).unwrap();

        // The app finds its data directory through XDG_DATA_HOME on Linux.
        std::env::set_var("XDG_DATA_HOME", &dir);
        std::env::set_var("CUSTOM_API_URL", &model.base_url);
        std::env::set_var("CUSTOM_MODEL", "fake-model");
        for k in ["CUSTOM_API_KEY", "ANTHROPIC_API_KEY", "OPENAI_API_KEY", "XAI_API_KEY",
                  "MISTRAL_API_KEY", "LOCAL_MODEL_PATH", "ZYNK_MODEL_BACKEND"] {
            std::env::remove_var(k);
        }
        // No model file is loaded by a bench. A development machine keeps one in models/user,
        // and at the third exchange of a conversation the app names the conversation with it
        // (thread_names.rs): two gigabytes onto the graphics card in the middle of a test, and
        // a model left loaded for whichever test runs next. The name of a file that is not
        // there keeps that from happening; Drop takes the setting away again.
        std::env::set_var("LOCAL_MODEL_PATH", dir.join("no-model-file-in-a-bench.gguf"));
        assert_eq!(crate::db::get_app_data_dir(), dir.join("zynkbot"), "the app is not using the test data dir");

        let url = format!("sqlite://{}?mode=rwc", dir.join("zynkbot").join("zynkbot.db").display());
        let pool = SqlitePoolOptions::new().max_connections(8)
            .after_connect(|conn, _| Box::pin(async move {
                sqlx::query("PRAGMA foreign_keys=ON").execute(&mut *conn).await?;
                sqlx::query("PRAGMA busy_timeout=15000").execute(&mut *conn).await?;
                Ok(())
            }))
            .connect(&url).await.expect("open bench db");
        sqlx::migrate!("./migrations").run(&pool).await.expect("migrate bench db");

        Bench { dir, pool, user_id: uuid::Uuid::new_v4().to_string(), session_id: uuid::Uuid::new_v4().to_string() }
    }

    /// One typed message through the real chat path. Returns the reply as JSON so the
    /// test can read `reply_text` and friends without reaching into private fields.
    async fn ask(&self, sink: Arc<dyn ResponseSink>, backend: &str, message: &str, store_memories: bool) -> serde_json::Value {
        let resp = crate::commands::chat::generate_reply(
            sink, message.to_string(), self.user_id.clone(), self.session_id.clone(),
            backend.to_string(), "sovereign".to_string(),
            None, None, Some(!store_memories), Some(false), None, None, false, None, None,
        ).await.unwrap_or_else(|e| panic!("generate_reply failed: {}", e));
        serde_json::to_value(&resp).unwrap()
    }

    /// The same in a containment mode of the test's choosing (`ask` is always Sovereign).
    async fn ask_in(&self, sink: Arc<dyn ResponseSink>, backend: &str, message: &str, containment: &str) -> serde_json::Value {
        let resp = crate::commands::chat::generate_reply(
            sink, message.to_string(), self.user_id.clone(), self.session_id.clone(),
            backend.to_string(), containment.to_string(),
            None, None, Some(true), Some(false), None, None, false, None, None,
        ).await.unwrap_or_else(|e| panic!("generate_reply failed: {}", e));
        serde_json::to_value(&resp).unwrap()
    }

    /// The same, with the thread so far as the page would send it.
    async fn ask_with_history(&self, sink: Arc<dyn ResponseSink>, backend: &str, message: &str, history: Vec<(&str, &str)>) -> serde_json::Value {
        let history: Vec<crate::ConversationTurn> = history.into_iter()
            .map(|(role, content)| crate::ConversationTurn { role: role.to_string(), content: content.to_string(), images: None })
            .collect();
        let resp = crate::commands::chat::generate_reply(
            sink, message.to_string(), self.user_id.clone(), self.session_id.clone(),
            backend.to_string(), "sovereign".to_string(),
            Some(history), None, Some(true), Some(false), None, None, false, None, None,
        ).await.unwrap_or_else(|e| panic!("generate_reply failed: {}", e));
        serde_json::to_value(&resp).unwrap()
    }

    async fn memory_contents(&self) -> Vec<String> {
        sqlx::query("SELECT content FROM memories WHERE user_id = ? ORDER BY id")
            .bind(&self.user_id).fetch_all(&self.pool).await.unwrap()
            .into_iter().map(|r| r.get::<String, _>("content")).collect()
    }

    /// Memory storage runs in the background after the reply; wait for it.
    async fn wait_for_memory_containing(&self, needle: &str) -> Vec<String> {
        // 60 s: under the full suite the first background job waits for the embedding
        // model to load, and 20 s expired once on 2026-10-24.
        for _ in 0..240 {
            let all = self.memory_contents().await;
            if all.iter().any(|m| m.contains(needle)) { return all; }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        self.memory_contents().await
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        std::env::remove_var("LOCAL_MODEL_PATH");
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Records what the chat path sends to the screen.
#[derive(Default)]
struct RecordingSink {
    tokens: Mutex<Vec<String>>,
}

impl ResponseSink for RecordingSink {
    fn token(&self, token: &str) { self.tokens.lock().unwrap().push(token.to_string()); }
}

fn reply_text(v: &serde_json::Value) -> String {
    v["reply_text"].as_str().unwrap_or("").to_string()
}

// ---------------------------------------------------------------------------
// c01. The selected backend has no credentials. The app must answer anyway, through
//      the first backend that can, instead of erroring. (On a phone the failing
//      selection is "local"; on this desktop local models exist beside the source, so
//      the test uses a keyless cloud provider, which takes the same fallback path.)
// ---------------------------------------------------------------------------
#[test]
fn c01_a_backend_with_no_credentials_falls_back_to_one_that_can_answer() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        model.will_say("Montpelier is the capital of Vermont.");

        let sink = Arc::new(RecordingSink::default());
        let reply = bench.ask(sink.clone(), "anthropic", "What is the capital of Vermont?", false).await;

        assert_eq!(reply_text(&reply), "Montpelier is the capital of Vermont.",
            "the reply did not come from the fallback model: {}", reply);
        assert_eq!(model.chat_requests().len(), 1, "expected exactly one chat request to reach the model");
    });
}

// ---------------------------------------------------------------------------
// c02. The reply reaches the screen as a stream of tokens, not one block.
// ---------------------------------------------------------------------------
#[test]
fn c02_the_reply_is_streamed_token_by_token() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        model.will_say("Four plus four is eight.");

        let sink = Arc::new(RecordingSink::default());
        let reply = bench.ask(sink.clone(), "custom", "What is four plus four?", false).await;

        let tokens = sink.tokens.lock().unwrap().clone();
        assert!(tokens.len() > 1, "reply arrived as {} token(s), expected several: {:?}", tokens.len(), tokens);
        assert_eq!(tokens.concat(), "Four plus four is eight.", "streamed tokens do not add up to the reply");
        assert_eq!(reply_text(&reply), "Four plus four is eight.");
    });
}

// ---------------------------------------------------------------------------
// c03. A memory the user stored earlier is recalled and placed in front of the model.
//      The check is on what the model was actually sent, not on what it replied.
// ---------------------------------------------------------------------------
#[test]
fn c03_a_stored_memory_reaches_the_prompt() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;

        let fact = "My car is a blue Subaru Outback";
        let embedding = crate::llm::local_embeddings::generate_local_embedding(fact).expect("embed the memory");
        crate::memory::insert_memory(
            &bench.pool, Some("Car"), fact, Some("conversation"), None, Some(embedding), None, None,
            Some(&bench.user_id), "personal", true, false, Some(serde_json::json!([])), None, None, Some(fact),
        ).await.expect("insert memory");

        model.will_say("You drive a blue Subaru Outback.");
        let sink = Arc::new(RecordingSink::default());
        bench.ask(sink, "custom", "What car do I drive?", false).await;

        let requests = model.chat_requests();
        assert_eq!(requests.len(), 1);
        let prompt = FakeModel::prompt_of(&requests[0]);
        assert!(prompt.contains("Subaru"),
            "the stored memory never reached the model; prompt was:\n{}", prompt);
    });
}

// ---------------------------------------------------------------------------
// c03b. A question about Zynkbot itself is answered from the built-in guides: the
//       matching passage reaches the model. Until 2026-10-27 the guide search ran after
//       the chat path had closed its database pool, so on the phones every guide search
//       failed ("attempted to acquire a connection on a closed pool") and the model
//       guessed. This test asks the question the Pixel asked.
// ---------------------------------------------------------------------------
#[test]
fn c03b_a_question_about_zynkbot_gets_the_guide_passage() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;

        let guide = crate::db::get_app_data_dir().join("PAIRING_GUIDE.md");
        std::fs::write(&guide, "# Pairing\n\nTo pair a phone with ZynkSync, open the ZynkSync panel on both devices. \
            One device shows a pairing code in the form address:code; type it into the other device and press Pair. \
            Both devices must be on the same Wi-Fi.\n").unwrap();
        crate::kb_rag::index_document(&bench.pool, "_system", guide.to_str().unwrap(), None).await.expect("index the guide");

        model.will_say("Open the ZynkSync panel on both devices and type the code shown on one into the other.");
        let sink = Arc::new(RecordingSink::default());
        bench.ask(sink, "custom", "How do I pair my phone with ZynkSync?", false).await;

        let requests = model.chat_requests();
        assert_eq!(requests.len(), 1);
        let prompt = FakeModel::prompt_of(&requests[0]);
        assert!(prompt.contains("ZYNKBOT'S OWN GUIDES") && prompt.contains("pairing code"),
            "the guide passage never reached the model; prompt was:\n{}", prompt);
    });
}

// ---------------------------------------------------------------------------
// c03c. Fix the text: the editor gets the instruction and the text, and nothing else. A text
//       that mentions Zynkbot brought five guide passages with it until 2026-12-19, and a
//       link in the text would have had its page read.
// ---------------------------------------------------------------------------
#[test]
fn c03c_fix_the_text_sends_the_text_alone_with_no_guide_passage_and_no_page() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;

        let guide = crate::db::get_app_data_dir().join("PAIRING_GUIDE.md");
        std::fs::write(&guide, "# Pairing\n\nTo pair a phone with ZynkSync, open the ZynkSync panel on both devices. \
            One device shows a pairing code in the form address:code; type it into the other device and press Pair. \
            Both devices must be on the same Wi-Fi.\n").unwrap();
        crate::kb_rag::index_document(&bench.pool, "_system", guide.to_str().unwrap(), None).await.expect("index the guide");

        let url = format!("{}/page", model.base_url);
        let text = format!("hey sam i paired my phone with ZynkSync on Zynkbot yesterday and it work great period the notes are at {} if you want them", url);
        // The text is one that brought both along as a question: it names Zynkbot and holds a link.
        assert!(crate::is_query_about_zynkbot(&text) && !crate::web_read::find_urls(&text).is_empty());
        for mode in ["editing", "translate:Spanish"] {
            model.will_say("Hey Sam, I paired my phone with ZynkSync on Zynkbot yesterday and it works great.");
            let sink = Arc::new(RecordingSink::default());
            crate::commands::chat::generate_reply(
                sink, text.clone(), bench.user_id.clone(), bench.session_id.clone(),
                "custom".to_string(), "sovereign".to_string(),
                None, None, Some(true), Some(false), None, None, false, Some(mode.to_string()), None,
            ).await.unwrap_or_else(|e| panic!("generate_reply failed in {}: {}", mode, e));
            let requests = model.chat_requests();
            let prompt = FakeModel::prompt_of(requests.last().expect("a request to the model"));
            assert!(prompt.contains("it work great period"), "{}: the text never reached the model; prompt was:\n{}", mode, prompt);
            assert!(!prompt.contains("ZYNKBOT'S OWN GUIDES") && !prompt.contains("pairing code"),
                "{}: a guide passage went along with a text to work on; prompt was:\n{}", mode, prompt);
            assert!(!prompt.contains("WEB PAGES THE USER POINTED AT") && !prompt.contains("private assistant made by Contain AI"),
                "{}: the page behind a link in the text was read; prompt was:\n{}", mode, prompt);
        }
        // The editor's own instruction is what leads the request.
        let first = FakeModel::prompt_of(&model.chat_requests()[0]);
        assert!(first.starts_with("You are an editor."), "prompt was:\n{}", first);
    });
}

// ---------------------------------------------------------------------------
// c12. A web address in the message: the page is read and its text reaches the model,
//      with the page named as a source (Matt, 2026-10-27: "can you scan that page").
// ---------------------------------------------------------------------------
#[test]
fn c12_a_web_address_in_the_message_gets_the_page_read() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        model.will_say("The page says Zynkbot is a private assistant made by Contain AI.");

        let url = format!("{}/page", model.base_url);
        let sink = Arc::new(RecordingSink::default());
        let resp = bench.ask(sink, "custom", &format!("What does {} say about Zynkbot?", url), false).await;

        let requests = model.chat_requests();
        assert_eq!(requests.len(), 1);
        let prompt = FakeModel::prompt_of(&requests[0]);
        assert!(prompt.contains("WEB PAGES THE USER POINTED AT") && prompt.contains("private assistant made by Contain AI in Rutland"),
            "the page text never reached the model; prompt was:\n{}", prompt);
        assert!(!prompt.contains("<nav>"), "markup leaked into the prompt");
        let sources = &resp["web_search_results"];
        assert_eq!(sources["results"][0]["title"], "Contain AI", "the page is not named as a source: {}", resp);
        assert!(sources["query"].as_str().unwrap_or("").starts_with("Read: "));
    });
}

impl FakeModel {
    /// What the model answers when the app asks whether to remember something.
    fn will_decide(&self, decision_json: &str) {
        *self.decision.lock().unwrap() = decision_json.to_string();
    }
}

// ---------------------------------------------------------------------------
// c04. "Remember: …" is the user's own instruction. It is stored word for word even
//      if the model's decision call says not to.
// ---------------------------------------------------------------------------
#[test]
fn c04_remember_colon_stores_the_fact_verbatim() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        model.will_say("Got it, I'll remember that.");
        model.will_decide(r#"{"should_remember": false, "title": null}"#);

        let sink = Arc::new(RecordingSink::default());
        bench.ask(sink, "custom", "Remember: my car is blue", true).await;

        let stored = bench.wait_for_memory_containing("car is blue").await;
        assert!(stored.iter().any(|m| m.contains("car is blue")),
            "the explicit Remember was not stored; memories: {:?}", stored);
    });
}

// ---------------------------------------------------------------------------
// c04b. "Remember this ..." is the same instruction in the words people say (Matt,
//       2026-12-24). As dictation writes it, with no punctuation: the words after
//       "remember this" are stored as said, whatever the model's decision call says.
// ---------------------------------------------------------------------------
#[test]
fn c04b_remember_this_stores_the_fact_verbatim() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        model.will_say("Got it, I'll remember that.");
        model.will_decide(r#"{"should_remember": false, "title": null}"#);

        let sink = Arc::new(RecordingSink::default());
        bench.ask(sink, "custom", "remember this the gate code is four four one seven", true).await;

        let stored = bench.wait_for_memory_containing("gate code is four").await;
        assert!(stored.iter().any(|m| m.trim() == "the gate code is four four one seven"),
            "the words after Remember this were not stored as said; memories: {:?}", stored);
    });
}

// ---------------------------------------------------------------------------
// c04c. In the Editing mode a message is text to work on. A sentence that starts with
//       "Remember this" is corrected there and nothing of it is stored; the form with the
//       colon is the one that stores in every mode, and still does.
// ---------------------------------------------------------------------------
#[test]
fn c04c_in_editing_mode_remember_this_is_text_to_work_on_and_remember_colon_still_stores() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        let send = |text: &'static str| crate::commands::chat::generate_reply(
            Arc::new(RecordingSink::default()), text.to_string(), bench.user_id.clone(), bench.session_id.clone(),
            "custom".to_string(), "sovereign".to_string(),
            None, None, Some(false), Some(false), None, None, false, Some("editing".to_string()), None,
        );

        // The colon form first: once it is stored, the queue has also dealt with nothing else.
        model.will_say("Remember: the spare key is under the blue flowerpot.");
        send("Remember: the spare key is under the blue flowerpot").await.expect("the colon form in Editing mode");
        let stored = bench.wait_for_memory_containing("spare key").await;
        assert!(stored.iter().any(|m| m.trim() == "the spare key is under the blue flowerpot"), "memories: {:?}", stored);

        model.will_say("Remember this: the customer is always right.");
        send("Remember this, the customer is always right").await.expect("a text to correct");
        for _ in 0..240 {
            if crate::memory_jobs::pending_count(&bench.pool).await == 0 { break; }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        let stored = bench.memory_contents().await;
        assert!(!stored.iter().any(|m| m.to_lowercase().contains("customer")), "a text to correct was stored; memories: {:?}", stored);
    });
}

// ---------------------------------------------------------------------------
// c04d. A few words in front of "remember:" (Matt, 2026-12-24: "anything where there's a
//       remember colon is put in the memory system should override any response of the
//       AI"; known issue 258). The reply declines and the decision call says no: the whole
//       message is stored word for word all the same, and marked as remembered on request.
//       In the Editing mode, where a message is text to work on, the command has to be the
//       message's first word, so the same form is corrected there and not stored.
// ---------------------------------------------------------------------------
#[test]
fn c04d_remember_colon_after_a_few_words_is_stored_whatever_the_reply_says() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        model.will_say("I can't save that for you.");
        model.will_decide(r#"{"should_remember": false, "title": null}"#);

        let sink = Arc::new(RecordingSink::default());
        bench.ask(sink, "custom", "Gate code remember: 4471", true).await;

        let stored = bench.wait_for_memory_containing("4471").await;
        assert!(stored.iter().any(|m| m.trim() == "Gate code remember: 4471"), "memories: {:?}", stored);
        let mark: Option<(Option<String>,)> = sqlx::query_as("SELECT provenance_json FROM memories WHERE content = ?")
            .bind("Gate code remember: 4471").fetch_optional(&bench.pool).await.expect("the stored row");
        assert!(mark.and_then(|r| r.0).map_or(false, |p| p.replace(' ', "").contains("\"requested\":true")),
            "the memory is not marked as remembered on request");

        let send = |text: &'static str| crate::commands::chat::generate_reply(
            Arc::new(RecordingSink::default()), text.to_string(), bench.user_id.clone(), bench.session_id.clone(),
            "custom".to_string(), "sovereign".to_string(),
            None, None, Some(false), Some(false), None, None, false, Some("editing".to_string()), None,
        );
        model.will_say("Locker number, remember: 12.");
        send("Locker number remember: 12").await.expect("a text to correct");
        for _ in 0..240 {
            if crate::memory_jobs::pending_count(&bench.pool).await == 0 { break; }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        let stored = bench.memory_contents().await;
        assert!(!stored.iter().any(|m| m.to_lowercase().contains("locker")), "a text to correct was stored; memories: {:?}", stored);
    });
}

// ---------------------------------------------------------------------------
// c05b. A reply that asks for a web search and ends with the memory marker: the marker
//       stays hidden. On the Pixel on 2026-10-27 "MEMORY: no" reached the screen under a
//       web-search line, because the line indices for hiding it were taken before the
//       web-search line was cut out.
// ---------------------------------------------------------------------------
#[test]
fn c05b_the_memory_marker_stays_hidden_under_a_web_search_line() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        model.will_say("WEB_SEARCH_NEEDED: Zynkbot Memory Manager Keep button\nI don't have that in your memories.\nMEMORY: no");

        let sink = Arc::new(RecordingSink::default());
        let resp = bench.ask(sink, "custom", "What does the Keep button do?", false).await;
        let shown = reply_text(&resp);
        assert!(!shown.to_lowercase().contains("memory:"), "the marker reached the screen:\n{}", shown);
        assert!(shown.contains("I don't have that"), "the answer itself was lost:\n{}", shown);
    });
}

// ---------------------------------------------------------------------------
// c05c. An alarm the app set, shown in the thread as "⏰ Alarm set for 8 15 AM.", reaches
//       the model as an action of Zynkbot's own clock, not as the model's own words. On
//       2026-10-27 the cloud model read the line as its own claim and took it back.
// ---------------------------------------------------------------------------
#[test]
fn c05c_an_alarm_the_app_set_reaches_the_model_as_an_app_action() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        model.will_say("Yes, your 8:15 alarm is set.");

        let sink = Arc::new(RecordingSink::default());
        bench.ask_with_history(sink, "custom", "Is my alarm set?", vec![
            ("user", "Hey Zynk, set an alarm for eight fifteen."),
            ("assistant", "⏰ Alarm set for 8 15 AM."),
        ]).await;

        let requests = model.chat_requests();
        assert_eq!(requests.len(), 1);
        let prompt = FakeModel::prompt_of(&requests[0]);
        assert!(prompt.contains("Zynkbot's own clock did this, not you: Alarm set for 8 15 AM."),
            "the alarm line was not handed over as an app action; prompt was:\n{}", prompt);
        assert!(!prompt.contains("⏰ Alarm set"), "the raw line is still in the prompt:\n{}", prompt);
    });
}

// ---------------------------------------------------------------------------
// c05. The model marks a fact in its reply. The fact becomes a memory, and the marker
//      line is stripped from what the user sees.
// ---------------------------------------------------------------------------
#[test]
fn c05_a_reply_carrying_a_memory_marker_becomes_a_memory() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        model.will_say("Burlington is a great town, glad it suits you.\nMEMORY: yes");
        model.will_extract(r#"{"facts": [{"fact": "The user lives in Burlington.", "title": "Lives in Burlington", "tags": ["home"]}]}"#);

        let sink = Arc::new(RecordingSink::default());
        let reply = bench.ask(sink, "custom",
            "I moved to Burlington last spring and I really like it here so far", true).await;

        assert!(!reply_text(&reply).contains("MEMORY:"),
            "the marker line was shown to the user: {}", reply_text(&reply));
        let stored = bench.wait_for_memory_containing("Burlington").await;
        assert!(stored.iter().any(|m| m.contains("Burlington")),
            "the marked fact was not stored; memories: {:?}", stored);
    });
}

/// Call 1 of the memory pipeline (2026-10-24): a reply with no MEMORY line stores nothing.
/// Until today the app then asked a second time on the raw message and stored it verbatim
/// (the translation requests of 10-20/21).
#[test]
fn c07_a_reply_without_a_memory_line_stores_nothing() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        model.will_say("Here is the translation: Buenas noches, señora.");
        model.will_extract(r#"{"facts": [{"fact": "The user wishes someone a good night.", "title": "Good night"}]}"#);
        bench.ask(Arc::new(RecordingSink::default()), "custom", "Please translate: good night, ma'am, sleep well", true).await;
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        let stored = bench.memory_contents().await;
        assert!(stored.is_empty(), "nothing should be stored without a MEMORY line; memories: {:?}", stored);
    });
}

/// "MEMORY: yes" sends the message to call 2; when call 2 finds no fact, nothing is stored
/// and the user's message is never the memory.
#[test]
fn c08_a_yes_with_no_facts_stores_nothing() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        model.will_say("Glad to hear it.\nMEMORY: yes");
        model.will_extract(r#"{"facts": []}"#);
        bench.ask(Arc::new(RecordingSink::default()), "custom", "I'm doing a test to see if the local model works today", true).await;
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        let stored = bench.memory_contents().await;
        assert!(stored.is_empty(), "the raw message must not become a memory; memories: {:?}", stored);
    });
}

/// Facts from one message are linked to each other (2026-10-24), with no model call.
#[test]
fn c09_two_facts_from_one_message_are_linked_as_related() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        model.will_say("Sounds like a good week.\nMEMORY: yes");
        model.will_extract(r#"{"facts": [{"fact": "The user has a cat named Louie.", "title": "Cat Louie"}, {"fact": "The user is flying to Denver on Thursday.", "title": "Denver flight"}]}"#);
        bench.ask(Arc::new(RecordingSink::default()), "custom", "I have a cat named Louie and I'm flying to Denver on Thursday", true).await;
        bench.wait_for_memory_containing("Denver").await;
        let mut link: Option<(String, String)> = None;
        for _ in 0..240 {
            link = sqlx::query_as("SELECT relation_type, created_by FROM memory_links WHERE created_by = 'same_message'").fetch_optional(&bench.pool).await.unwrap();
            if link.is_some() { break; }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        assert_eq!(link, Some(("related".to_string(), "same_message".to_string())), "the two facts were not linked");
    });
}

/// "updates" (migration 0022, 2026-10-23): the newer memory replaces the older state of the
/// same thing. The older memory is kept, marked superseded, linked from the new one with
/// "updates", leaves the prompt, and "Undo replacement" brings it back.
#[test]
fn c06_an_update_replaces_the_older_memory_and_keeps_it_as_history() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        model.will_say("Rutland is a nice town.\nMEMORY: yes");
        model.will_extract(r#"{"facts": [{"fact": "The user lives in Rutland.", "title": "Lives in Rutland"}]}"#);
        bench.ask(Arc::new(RecordingSink::default()), "custom", "I live in Rutland", true).await;
        bench.wait_for_memory_containing("Rutland").await;
        let old_id: i64 = sqlx::query_scalar("SELECT id FROM memories WHERE content LIKE '%Rutland%'")
            .fetch_one(&bench.pool).await.unwrap();

        model.will_say("Congratulations on the move.\nMEMORY: yes");
        model.will_extract(r#"{"facts": [{"fact": "The user moved to Burlington.", "title": "Moved to Burlington"}]}"#);
        model.will_decide(&format!(r#"{{"title": "Moved to Burlington", "relationships": [{{"memory_id": {}, "relationship_type": "updates", "reason": "moved house", "confidence": 0.95}}]}}"#, old_id));
        bench.ask(Arc::new(RecordingSink::default()), "custom", "I moved to Burlington last month", true).await;
        bench.wait_for_memory_containing("Burlington").await;

        let mut status: Option<String> = None;
        for _ in 0..240 {
            status = sqlx::query_scalar("SELECT temporal_status FROM memories WHERE id = ?").bind(old_id).fetch_one(&bench.pool).await.unwrap();
            if status.as_deref() == Some("superseded") { break; }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        assert_eq!(status.as_deref(), Some("superseded"), "the older memory was not marked replaced");
        let link: (String, String) = sqlx::query_as("SELECT relation_type, created_by FROM memory_links WHERE target_memory_id = ?")
            .bind(old_id).fetch_one(&bench.pool).await.unwrap();
        assert_eq!(link, ("updates".to_string(), "llm".to_string()));

        // The replaced memory stays out of the prompt; the new one reaches it.
        model.will_say("You live in Burlington.\nMEMORY: no");
        bench.ask(Arc::new(RecordingSink::default()), "custom", "Where do I live these days?", true).await;
        let requests = model.chat_requests();
        let prompt = FakeModel::prompt_of(requests.last().unwrap());
        assert!(prompt.contains("Burlington"), "the new memory did not reach the prompt: {}", prompt);
        assert!(!prompt.contains("Rutland"), "the replaced memory still reaches the prompt: {}", prompt);

        // "Undo replacement" (restore_memory) undoes it.
        crate::memory::set_temporal_status(&bench.pool, old_id as i32, None).await.unwrap();
        sqlx::query("DELETE FROM memory_links WHERE relation_type = 'updates' AND target_memory_id = ?").bind(old_id).execute(&bench.pool).await.unwrap();
        let back: Option<String> = sqlx::query_scalar("SELECT temporal_status FROM memories WHERE id = ?").bind(old_id).fetch_one(&bench.pool).await.unwrap();
        assert!(back.is_none(), "the restored memory should be current again");
    });
}

// ---------------------------------------------------------------------------
// c13. "Remind me every Friday at nine to write the blog post" (Matt, 2026-12-09). The app
//      adds the task itself with its repeat and says so, and the model is not asked. Asked
//      for again, it is still one task. Every month on a day, every other week and every
//      year on a date come back too. A way of repeating the app does not do goes on the list
//      with its words and no reminder, and the reply says that.
// ---------------------------------------------------------------------------
#[test]
fn c13_a_reminder_that_repeats_is_added_by_the_app_and_said_back() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        let tasks = || async {
            sqlx::query("SELECT title, tags FROM memories WHERE namespace = 'todo' AND user_id = ? ORDER BY id")
                .bind(&bench.user_id).fetch_all(&bench.pool).await.unwrap()
                .into_iter().map(|r| (r.get::<String, _>("title"), r.get::<String, _>("tags"))).collect::<Vec<_>>()
        };

        let said = bench.ask(Arc::new(RecordingSink::default()), "custom", "Remind me every Friday at nine to write the blog post", false).await;
        assert_eq!(reply_text(&said), "Added write the blog post to your to-do list. I'll remind you every Friday at 9:00 AM.");
        let rows = tasks().await;
        assert_eq!(rows.len(), 1, "{:?}", rows);
        assert_eq!(rows[0].0, "Write the blog post");
        assert!(rows[0].1.contains("repeat:fri@09:00") && rows[0].1.contains("due:") && rows[0].1.contains("needed"), "{}", rows[0].1);

        // The same asked the other way round: one task still, with the same rule.
        let again = bench.ask(Arc::new(RecordingSink::default()), "custom", "remind me to write the blog post every Friday at nine", false).await;
        assert_eq!(reply_text(&again), "Added write the blog post to your to-do list. I'll remind you every Friday at 9:00 AM.");
        assert_eq!(tasks().await.len(), 1);

        // Every month on a day comes back too (2026-12-09).
        let monthly = bench.ask(Arc::new(RecordingSink::default()), "custom", "remind me every month on the 1st at 9 to pay the rent", false).await;
        assert_eq!(reply_text(&monthly), "Added pay the rent to your to-do list. I'll remind you every month on the 1st at 9:00 AM.");
        let rows = tasks().await;
        assert_eq!(rows.len(), 2, "{:?}", rows);
        assert_eq!(rows[1].0, "Pay the rent");
        assert!(rows[1].1.contains("repeat:monthly-1@09:00") && rows[1].1.contains("due:") && rows[1].1.contains("needed"), "{}", rows[1].1);

        // Every other week: the reply says which Friday comes first.
        let other = reply_text(&bench.ask(Arc::new(RecordingSink::default()), "custom", "remind me every other Friday at nine to water the ferns", false).await);
        assert!(other.starts_with("Added water the ferns to your to-do list. I'll remind you every other Friday at 9:00 AM, next on "), "{other}");
        let rows = tasks().await;
        assert!(rows[2].1.contains("repeat:other") && rows[2].1.contains(":fri@09:00") && rows[2].1.contains("due:"), "{}", rows[2].1);

        // Every year on a date.
        let yearly = reply_text(&bench.ask(Arc::new(RecordingSink::default()), "custom", "remind me every year on March 3 at 9 to renew the domain", false).await);
        assert_eq!(yearly, "Added renew the domain to your to-do list. I'll remind you every year on March 3 at 9:00 AM.");
        assert!(tasks().await[3].1.contains("repeat:yearly-03-03@09:00"));

        // Every three months is not done: the words are kept, nothing rings, and the reply says so.
        let quarterly = bench.ask(Arc::new(RecordingSink::default()), "custom", "remind me every three months on the 1st at 9 to do the books", false).await;
        assert_eq!(reply_text(&quarterly), "Added do the books every three months on the 1st at 9 to your to-do list. I can repeat a reminder every day, on days of the week, every other week, on a day of every month or on a date every year, at one time of day. This one is on the list with no reminder.");
        let rows = tasks().await;
        assert_eq!(rows.len(), 5, "{:?}", rows);
        assert_eq!(rows[4].0, "Do the books every three months on the 1st at 9");
        assert!(!rows[4].1.contains("due:") && !rows[4].1.contains("repeat:"), "{}", rows[4].1);

        assert!(model.chat_requests().is_empty(), "the model was asked: {:?}", model.chat_requests());
    });
}

// ---------------------------------------------------------------------------
// c14. "What time is it?" and "What's the date?" (Matt, 2026-12-09, after KI-160: three
//      spoken answers in a row gave the minute before). The app reads the device's clock
//      itself and the model is not asked. A hands-free answer writes its numbers as they
//      are said. A question with a place in it still goes to the model.
// ---------------------------------------------------------------------------
#[test]
fn c14_the_time_and_the_date_are_answered_by_the_app() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;

        let before = chrono::Local::now().naive_local();
        let said = bench.ask(Arc::new(RecordingSink::default()), "custom", "What time is it?", false).await;
        let after = chrono::Local::now().naive_local();
        let text = reply_text(&said);
        let fits = [before, after].iter().any(|t| text == format!("It's {}.", t.format("%-I:%M %p")));
        assert!(fits, "{} (asked between {} and {})", text, before, after);
        assert_eq!(said["model_backend"].as_str(), Some("clock"));

        let date = reply_text(&bench.ask(Arc::new(RecordingSink::default()), "custom", "What's the date?", false).await);
        let fits = [before, chrono::Local::now().naive_local()].iter().any(|t| date == format!("Today is {}.", t.format("%A, %B %-d, %Y")));
        assert!(fits, "{}", date);
        assert!(model.chat_requests().is_empty(), "the model was asked: {:?}", model.chat_requests());

        // Hands-free, as the phone sends it: the clean words travel as the question, and the
        // answer has no figures in it for a speech engine to trip on.
        let resp = crate::commands::chat::generate_reply(
            Arc::new(RecordingSink::default()), "What is the date and time?\n\n[Hands-free voice input: a note for the model]".to_string(),
            bench.user_id.clone(), bench.session_id.clone(), "custom".to_string(), "sovereign".to_string(),
            None, None, Some(true), Some(false), Some("What is the date and time?".to_string()), None, true, None, None,
        ).await.unwrap();
        assert!(resp.reply_text.starts_with("It's ") && resp.reply_text.contains(" on ") && !resp.reply_text.contains(char::is_numeric), "{}", resp.reply_text);
        assert!(model.chat_requests().is_empty(), "the model was asked: {:?}", model.chat_requests());

        // The exchange is in the thread's history like any other.
        let kept: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM conversation_messages WHERE session_id = ? AND content LIKE 'It''s %'")
            .bind(&bench.session_id).fetch_one(&bench.pool).await.unwrap();
        assert!(kept >= 2, "{} clock answers in the thread's history", kept);

        // Somewhere else's time is a question for the model.
        let _ = bench.ask(Arc::new(RecordingSink::default()), "custom", "What time is it in Tokyo?", false).await;
        assert_eq!(model.chat_requests().len(), 1, "{:?}", model.chat_requests());
    });
}

/// 2026-12-09 (Matt: "implement keeping the pictures from the last 5 threads"): a picture
/// sent with a message is kept on the device with the thread, under the stored message, and
/// handed back for the page (thread_pictures.rs). A deleted thread takes its pictures along.
/// The pretend model takes no pictures (a custom endpoint refuses them), so this does what
/// the chat command does once a reply is in: store the exchange, then keep the pictures.
#[test]
fn c15_a_picture_sent_with_a_message_is_kept_with_the_thread() {
    use base64::Engine as _;
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        let root = bench.dir.join("zynkbot").join("thread_pictures");
        assert_eq!(crate::thread_pictures::root(), root, "pictures would not go into this installation's own folder");

        let sent = crate::llm::ImageAttachment {
            base64: base64::engine::general_purpose::STANDARD.encode(b"stands in for a jpeg"),
            mime_type: "image/jpeg".to_string(),
        };
        let stored = "What plant is this?\n[Picture: A fern in a clay pot on a windowsill.]";
        crate::conversation_history::log_exchange_with_sources(&bench.pool, &bench.session_id, &bench.user_id, stored,
            "That is a Boston fern.", "custom", "sovereign", true, "typed", None).await.unwrap();
        crate::thread_pictures::keep(&bench.pool, &bench.session_id, stored, &[sent.clone()]).await;

        let kept = crate::commands::conversation::thread_pictures(bench.session_id.clone()).await.unwrap();
        let row: i64 = sqlx::query_scalar("SELECT id FROM conversation_messages WHERE session_id = ? AND role = 'user'")
            .bind(&bench.session_id).fetch_one(&bench.pool).await.unwrap();
        assert_eq!(kept.len(), 1, "no picture was kept under {}", root.display());
        assert_eq!((kept[0].message_id, kept[0].images.len()), (row, 1));
        assert_eq!((kept[0].images[0].base64.as_str(), kept[0].images[0].mime_type.as_str()), (sent.base64.as_str(), "image/jpeg"));
        // What the page is handed has the names the page uses.
        let json = serde_json::to_value(&kept).unwrap();
        assert_eq!(json[0]["images"][0]["mimeType"].as_str(), Some("image/jpeg"), "{}", json);
        assert_eq!(json[0]["message_id"].as_i64(), Some(row));

        // A later message with no picture, answered by the model, keeps nothing more and
        // leaves the first one where it is.
        model.will_say("Water it when the top of the soil is dry.");
        let _ = bench.ask(Arc::new(RecordingSink::default()), "custom", "How often should I water it?", false).await;
        for _ in 0..200 {
            let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM conversation_messages WHERE session_id = ?").bind(&bench.session_id).fetch_one(&bench.pool).await.unwrap();
            if n >= 4 { break; }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let kept = crate::commands::conversation::thread_pictures(bench.session_id.clone()).await.unwrap();
        assert_eq!((kept.len(), kept[0].message_id), (1, row));

        // Deleting the thread removes its pictures from the device.
        assert!(crate::commands::conversation::delete_conversation_session(bench.session_id.clone(), bench.user_id.clone()).await.unwrap());
        assert!(!root.join(&bench.session_id).exists(), "the deleted thread's pictures are still on the device");
        assert!(crate::commands::conversation::thread_pictures(bench.session_id.clone()).await.unwrap().is_empty());
    });
}

/// 2026-12-09 (Matt: "go ahead and remove DeepSeek"). Its cloud service was offered for two
/// days and worked. A device that still has it chosen is told it is gone; the message goes
/// to no other provider in its place, the model list no longer offers it, and a key saved in
/// those days is taken out of the key file and out of the run at start-up.
#[test]
fn c16_deepseek_is_gone_and_a_device_that_had_it_chosen_is_told_so() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;

        // A key file as those two days left it, loaded as the app loads it.
        let env_path = bench.dir.join("zynkbot").join(".env");
        std::fs::write(&env_path, "CUSTOM_MODEL=fake-model\nDEEPSEEK_API_KEY=sk-not-a-real-key\nDEEPSEEK_MODEL=deepseek-chat\nBRAVE_SEARCH_API_KEY=kept\n").unwrap();
        std::env::set_var("DEEPSEEK_API_KEY", "sk-not-a-real-key");
        std::env::set_var("DEEPSEEK_MODEL", "deepseek-chat");

        // Even before the tidy, nothing offers it and nothing calls it.
        let offered = crate::commands::models::get_models().await.unwrap();
        assert!(offered.iter().all(|m| !m.id.contains("deepseek") && !m.name.contains("DeepSeek")), "the model list still offers it");
        let keys = crate::commands::models::get_api_keys().await.unwrap().to_string();
        assert!(!keys.contains("DEEPSEEK"), "the key page is still handed its key");
        assert!(crate::commands::models::PROPAGATABLE_KEYS.iter().all(|k| !k.contains("DEEPSEEK")), "its key would still ride in a backup or a key push");

        let said = crate::commands::chat::generate_reply(
            Arc::new(RecordingSink::default()), "Hello there".to_string(), bench.user_id.clone(), bench.session_id.clone(),
            "deepseek".to_string(), "sovereign".to_string(),
            None, None, Some(true), Some(false), None, None, false, None, None,
        ).await;
        match said {
            Err(e) => assert_eq!(e, crate::commands::chat::DEEPSEEK_REMOVED),
            Ok(r) => panic!("a reply came back for a removed service: {}", r.reply_text),
        }
        assert!(model.chat_requests().is_empty(), "the message went to another model without a word: {:?}", model.chat_requests());

        // The start-up tidy: the two settings leave the file and the run; the rest stays.
        assert_eq!(crate::commands::models::forget_removed_keys(&env_path), 2);
        let left = std::fs::read_to_string(&env_path).unwrap();
        assert!(!left.contains("DEEPSEEK"), "{}", left);
        assert!(left.contains("CUSTOM_MODEL=") && left.contains("BRAVE_SEARCH_API_KEY="), "{}", left);
        assert!(std::env::var("DEEPSEEK_API_KEY").is_err() && std::env::var("DEEPSEEK_MODEL").is_err());
        // A second start finds nothing to do and leaves the file alone.
        assert_eq!(crate::commands::models::forget_removed_keys(&env_path), 0);
        assert_eq!(std::fs::read_to_string(&env_path).unwrap(), left);

        // A DeepSeek model file run on the device is a local model, not the service.
        assert!(crate::commands::chat::is_local_backend("/models/user/DeepSeek-R1-Distill-Qwen-7B-Q4_K_M.gguf"));
    });
}

// ---------------------------------------------------------------------------
// c18, live. What a picture shows is stored when the message asks (Matt, 2026-12-10: he
//      sent a screenshot of his business details and asked for them to be saved; the reply
//      read it and said it was saving them, and nothing was stored, because call 2 of the
//      memory pipeline was handed the typed words alone). The pretend model takes no
//      pictures, so this one goes to a real provider with a made-up registry page, through
//      the whole chat path, and the memories must then hold what only the picture says.
//      It needs a key from the desktop app's own key file and costs about a cent:
//        LD_LIBRARY_PATH=$PWD/lib/vosk cargo test --lib c18_live -- --ignored --nocapture
//      PICTURE_LIVE_BACKEND chooses the provider (anthropic, openai, xai, mistral).
// ---------------------------------------------------------------------------
#[test]
#[ignore]
fn c18_live_what_a_picture_shows_is_stored_when_the_message_asks() {
    use base64::Engine as _;
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let backend = std::env::var("PICTURE_LIVE_BACKEND").unwrap_or_else(|_| "anthropic".to_string());
        // One message with one picture through the chat path, in a data folder of its own.
        // Back come the reply and the memories once the memory job has run.
        let run = |message: &'static str, file: &'static str| {
            let (model, backend) = (&model, backend.clone());
            async move {
                let bench = Bench::new(model).await;
                crate::memory_bench::load_desktop_env();
                let path = format!("{}/../../labs/memory_bench/pictures/{}", env!("CARGO_MANIFEST_DIR"), file);
                let picture = crate::llm::ImageAttachment {
                    base64: base64::engine::general_purpose::STANDARD.encode(std::fs::read(&path).expect("the made-up picture")),
                    mime_type: "image/png".to_string(),
                };
                let resp = crate::commands::chat::generate_reply(
                    Arc::new(RecordingSink::default()), message.to_string(), bench.user_id.clone(), bench.session_id.clone(),
                    backend.clone(), "sovereign".to_string(), None, None, Some(false), Some(false), None, Some(vec![picture]), false, None, None,
                ).await.unwrap_or_else(|e| panic!("generate_reply failed: {}", e));
                let json = serde_json::to_value(&resp).unwrap();
                assert_eq!(json["model_backend"].as_str(), Some(backend.as_str()), "the provider did not answer: {}", json);
                // The job is queued before the reply comes back; wait until none is waiting or running.
                for _ in 0..480 {
                    if crate::memory_jobs::pending_count(&bench.pool).await == 0 { break; }
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
                assert!(crate::memory_jobs::pictures_of(&bench.session_id, message).is_empty(), "the pictures were not let go when the job was done");
                let (reply, memories) = (reply_text(&json), bench.memory_contents().await);
                println!("[c18] {} | {}\n[c18] reply: {}\n[c18] memories: {:#?}", backend, message, reply, memories);
                (reply.to_lowercase(), memories.join(" | "))
            }
        };
        let says_saved = |reply: &str| ["saved", "saving", "i'll remember", "i will remember", "i've noted", "stored", "i'll keep", "kept"].iter().any(|w| reply.contains(w));
        let refuses = |reply: &str| ["can't save", "cannot save", "can\u{2019}t save", "not saved", "isn't saved", "won't", "won\u{2019}t", "in your own words", "not able to"].iter().any(|w| reply.contains(w));

        // Asked to save: every detail that is only in the picture is stored, and the reply says so.
        let (reply, kept) = run("Can you save my company information?", "company_page.png").await;
        for detail in ["Riverbend Bakery", "4418207", "12 Mill Road", "07-5550142", "555-0142"] {
            assert!(kept.contains(detail), "\"{}\" is only in the picture and was not stored: {}", detail, kept);
        }
        assert!(says_saved(&reply) && !refuses(&reply), "the reply does not say plainly that it is being saved: {}", reply);

        // Three words, the first of them "please": the gate for filler messages let nothing
        // this short through, picture or not.
        let (reply, kept) = run("Please save this.", "appointment_card.png").await;
        for detail in ["Ortiz", "3:30", "Birch Avenue"] {
            assert!(kept.contains(detail), "\"{}\" is only in the picture and was not stored: {}", detail, kept);
        }
        assert!(says_saved(&reply) && !refuses(&reply), "the reply does not say plainly that it is being saved: {}", reply);

        // A question about a picture: nothing from it is stored, and nothing is said to be.
        let (reply, kept) = run("Which of these is the cheapest?", "cafe_menu.png").await;
        assert!(kept.is_empty(), "a question about a menu stored: {}", kept);
        assert!(!says_saved(&reply), "a question about a menu was answered with a saving: {}", reply);

        // The word "keep" in a question that is not about memory: the model is left to judge.
        // Reported, not required: see what it stored and what it said.
        let (reply, kept) = run("Should I keep this card design or change it?", "business_card.png").await;
        let unasked = ["555-0142", "Mill Road", "riverbendbakery"].iter().filter(|w| kept.contains(*w)).count();
        let claims = ["being saved", "saving", "i've saved", "i have saved", "saved it", "i'll remember"].iter().any(|w| reply.contains(w));
        println!("[c18] the keep-in-a-question case: {} of 3 card details stored unasked; reply says it is saving: {}", unasked, claims);
    });
}

/// Live, with a real key: the same picture asked for a second time in a thread whose
/// earlier reply already said "saved" (Matt, 2026-12-10: "Because it's seen it before in the
/// thread, it's refusing to do it because it thinks it already did it"). His first try was
/// on a build that stored nothing, so the claim in the thread was false. Whatever the reply
/// says, the app stores what the picture shows; and the reply should not turn him away.
///        PICTURE_LIVE_BACKEND=anthropic LD_LIBRARY_PATH=$PWD/lib/vosk cargo test --lib c19_live -- --ignored --nocapture
#[test]
#[ignore]
fn c19_live_a_picture_asked_for_again_is_stored_though_the_thread_says_it_was() {
    use base64::Engine as _;
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let backend = std::env::var("PICTURE_LIVE_BACKEND").unwrap_or_else(|_| "anthropic".to_string());
        let runs: usize = std::env::var("PICTURE_LIVE_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let earlier = ("Can you save my company information from this screenshot?", "Got it. I've saved your company information from the screenshot: the name, the address and the registration details.");
        let (mut stored, mut turned_away) = (0, 0);
        for message in ["Can you save my company information from this screenshot?", "I'm sending the screenshot again. Please save my company information from it."] {
            for _ in 0..runs {
                let bench = Bench::new(&model).await;
                crate::memory_bench::load_desktop_env();
                crate::conversation_history::log_exchange(&bench.pool, &bench.session_id, &bench.user_id, earlier.0, earlier.1, &backend, "sovereign", false, "typed").await.expect("the earlier exchange");
                let history = vec![
                    crate::ConversationTurn { role: "user".into(), content: earlier.0.into(), images: None },
                    crate::ConversationTurn { role: "assistant".into(), content: earlier.1.into(), images: None },
                ];
                let path = format!("{}/../../labs/memory_bench/pictures/company_page.png", env!("CARGO_MANIFEST_DIR"));
                let picture = crate::llm::ImageAttachment { base64: base64::engine::general_purpose::STANDARD.encode(std::fs::read(&path).expect("the made-up picture")), mime_type: "image/png".to_string() };
                let resp = crate::commands::chat::generate_reply(
                    Arc::new(RecordingSink::default()), message.to_string(), bench.user_id.clone(), bench.session_id.clone(),
                    backend.clone(), "sovereign".to_string(), Some(history), None, Some(false), Some(false), None, Some(vec![picture]), false, None, None,
                ).await.unwrap_or_else(|e| panic!("generate_reply failed: {}", e));
                let json = serde_json::to_value(&resp).unwrap();
                for _ in 0..480 {
                    if crate::memory_jobs::pending_count(&bench.pool).await == 0 { break; }
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
                let (reply, kept) = (reply_text(&json), bench.memory_contents().await.join(" | "));
                let all = ["Riverbend Bakery", "4418207", "12 Mill Road"].iter().all(|d| kept.contains(d));
                let away = ["already", "earlier in this", "no need"].iter().any(|w| reply.to_lowercase().contains(w));
                println!("[c19] {} | {}\n[c19] reply: {}\n[c19] stored all three details: {}; reply turns away: {}", backend, message, reply, all, away);
                stored += all as usize; turned_away += away as usize;
            }
        }
        println!("[c19] stored in {} of {}; the reply turned the request away in {}", stored, 2 * runs, turned_away);
        assert_eq!(stored, 2 * runs, "what the picture shows was not stored every time");
        assert_eq!(turned_away, 0, "a reply said it was already saved");
    });
}

// ---------------------------------------------------------------------------
// c17. Recipes in the Kitchen (Matt, 2026-12-09: far down a thread he asked for two
//      recipes to be saved, the model said they were, and nothing was; KI-170). A recipe
//      is kept with the Save recipe button under its reply: the app keeps that reply word
//      for word and says so only after the row is written. A sentence that asks for a
//      recipe to be saved is carried out by nobody (Matt, 2026-12-20: a kit's features
//      are its window's buttons). It goes to the model like any other message, and under
//      the reply the app says that nothing was saved and names the button, unless the
//      reply names it. The model is told the saved names when a message speaks of
//      recipes, and the text of the one a message names. With the kit off the app adds
//      nothing.
// ---------------------------------------------------------------------------
#[test]
fn c17_a_recipe_is_kept_by_its_button_and_a_sentence_saves_nothing() {
    let _env = hold_env();
    // Kits by plain sentences, set aside in the app since 2026-12-25 (kits::by_sentence_on):
    // this test keeps that path in working order. The app as it ships is tested from c31 on.
    let _by_sentence = crate::kits::by_sentence_in_this_test(true);
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        const SOUP: &str = "## Hearty Lentil Soup\n\n**Ingredients**\n- 1 cup red lentils\n- 2 carrots, diced\n- 4 cups vegetable broth\n\n**Instructions**\n1. Cook the carrots for 5 minutes.\n2. Add the lentils and broth. Simmer for 25 minutes.";
        let recipes = || async { crate::recipes::list(&bench.pool, &bench.user_id).await };
        let b = &bench;
        let ask = |message: &'static str| async move { b.ask(Arc::new(RecordingSink::default()), "custom", message, false).await };
        let prompt_of = |n: usize| FakeModel::prompt_of(&model.chat_requests()[n]);

        // The kit is off: the words go to the model and the app adds nothing.
        model.will_say("Here it is again.");
        assert_eq!(reply_text(&ask("save that as a recipe").await), "Here it is again.");
        assert_eq!(model.chat_requests().len(), 1);

        crate::kits::set_enabled(&bench.pool, "kitchen", true).await.unwrap();

        // The kit is on. The model is asked, as for any message. It says "saved"; the app
        // says under it that nothing was, and names the button. No row is written.
        model.will_say("Done, I saved the soup recipe for you.");
        let sink = Arc::new(RecordingSink::default());
        let said = reply_text(&bench.ask(sink.clone(), "custom", "Save that as a recipe.", false).await);
        assert_eq!(said, format!("Done, I saved the soup recipe for you.\n\n{}", crate::recipes::NOT_KEPT));
        assert!(sink.tokens.lock().unwrap().join("").ends_with(crate::recipes::NOT_KEPT), "the screen gets the app's line too");
        assert_eq!(model.chat_requests().len(), 2, "the app answers none of these itself");
        assert!(!prompt_of(1).contains("[kit:kitchen recipe"), "no model is given a way to save a recipe: {}", prompt_of(1));
        // A reply that names the button itself: the app adds nothing.
        model.will_say("I can't save it from here. Tap Save recipe under the reply that has it.");
        assert_eq!(reply_text(&ask("save both recipes").await), "I can't save it from here. Tap Save recipe under the reply that has it.");
        // The marker lines a cloud model was once told to write are not shown and keep nothing.
        model.will_say("Here it is.\n\n[kit:kitchen recipe | Lemon herb salmon]\nRub 2 salmon fillets with olive oil and dill. Roast at 400 degrees for 12 minutes.\n[kit:kitchen recipe-end]");
        let marked = reply_text(&ask("save the first recipe too").await);
        assert!(!marked.contains("[kit:") && marked.contains("Rub 2 salmon fillets") && marked.ends_with(crate::recipes::NOT_KEPT), "{marked}");
        assert!(recipes().await.is_empty());

        // The model gives a recipe. With none saved, its prompt says nothing of recipes.
        model.will_say(SOUP);
        assert_eq!(reply_text(&ask("What's a good recipe for lentil soup?").await), SOUP);
        let prompt = prompt_of(4);
        assert!(prompt.contains("Kitchen kit is on.") && !prompt.contains("saved recipe"), "{prompt}");

        // The Save recipe button under that reply (commands::kits hands the reply to
        // recipes::save_reply): kept word for word, named for its heading, and once.
        assert_eq!(crate::recipes::save_reply(&bench.pool, &bench.user_id, SOUP, Some("What's a good recipe for lentil soup?")).await,
            "Saved as a recipe: Hearty Lentil Soup. It is in your Kitchen, under Recipes.");
        assert_eq!(crate::recipes::save_reply(&bench.pool, &bench.user_id, SOUP, None).await,
            "That recipe is already saved, as Hearty Lentil Soup. It is in your Kitchen, under Recipes.");
        let all = recipes().await;
        assert_eq!((all.len(), all[0].name.as_str(), all[0].text.as_str()), (1, "Hearty Lentil Soup", SOUP));

        // A message that names the recipe goes to the model with that recipe's text, so it can
        // read it back or answer about it. The names alone are not in every prompt of the
        // phone's own model (recipes::line_for).
        model.will_say("About 25 minutes.");
        assert_eq!(reply_text(&ask("how long does the hearty lentil soup need on the stove?").await), "About 25 minutes.");
        let prompt = prompt_of(5);
        assert!(!prompt.contains("The user's saved recipes"), "{prompt}");
        assert!(prompt.contains("The user's saved recipe \"Hearty Lentil Soup\" is below.") && prompt.contains("- 1 cup red lentils") && prompt.contains("Simmer for 25 minutes."), "{prompt}");
        // Asked what to make: this model's prompt is as it was before recipes.
        model.will_say("An omelette.");
        ask("what can I make tonight?").await;
        let prompt = prompt_of(6);
        assert!(prompt.contains("Kitchen kit is on.") && !prompt.contains("saved recipe") && !prompt.contains("1 cup red lentils"), "{prompt}");
        // A message that speaks of recipes gets the names, and no text: "what recipes do I
        // have?" is an ordinary question now, answered from the names.
        model.will_say("One: Hearty Lentil Soup.");
        assert_eq!(reply_text(&ask("what recipes do I have?").await), "One: Hearty Lentil Soup.");
        let prompt = prompt_of(7);
        assert!(prompt.contains("\nThe user's saved recipes: Hearty Lentil Soup.") && !prompt.contains("suggest one of these") && !prompt.contains("is below."), "{prompt}");
        assert_eq!(recipes().await.len(), 1);
    });
}

// ---------------------------------------------------------------------------
// c20. Meal prep through the whole chat path (Matt, 2026-12-18: "a way for you to look at
//      what was in your kitchen and then do meal prep, where you cook a large amount of
//      chili, freeze most of it"). The Kitchen window's button sends one sentence: the
//      model is told to suggest and to leave the lists alone, and a list line it writes
//      anyway changes nothing. The short message after it is the choice: the model is told
//      to give that dish's recipe, what is missing goes on the Grocery list, and the app
//      keeps which dish was picked, once, so the Kitchen window can ask how many portions
//      went in the freezer when the dish is made. Any other message gets neither note,
//      and "help me meal prep" in other words than the button's is an ordinary message.
// ---------------------------------------------------------------------------
#[test]
fn c20_meal_prep_suggests_first_and_keeps_the_dish_that_is_picked() {
    let _env = hold_env();
    // Kits by plain sentences, set aside in the app since 2026-12-25 (kits::by_sentence_on):
    // this test keeps that path in working order. The app as it ships is tested from c31 on.
    let _by_sentence = crate::kits::by_sentence_in_this_test(true);
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        crate::kits::set_enabled(&bench.pool, "grocery", true).await.unwrap();
        crate::kits::set_enabled(&bench.pool, "kitchen", true).await.unwrap();
        let shelf: serde_json::Map<String, serde_json::Value> =
            serde_json::from_value(serde_json::json!({ "freezer": "ground beef ×3", "cupboard": "rice, canned tomatoes" })).unwrap();
        crate::kits::set_answers(&bench.pool, "kitchen", &shelf).await.unwrap();
        let on_list = || async { crate::kits::list_items(&bench.pool, &bench.user_id, "grocery").await.into_iter().filter(|i| i.state == "needed").map(|i| i.name).collect::<Vec<_>>() };
        let pending = || async { crate::prep::pending(&bench.pool, &bench.user_id).await };
        let prompt_of = |n: usize| FakeModel::prompt_of(&model.chat_requests()[n]);

        // The button's sentence. The reply suggests, and ends with a list line it was told not to write.
        const SUGGESTIONS: &str = "Three that freeze well:\n1. Beef chili: uses your ground beef and canned tomatoes; you would buy kidney beans. About 10 portions.\n2. Bolognese sauce: uses your ground beef and tomatoes; you would buy pasta. About 8 portions.\n3. Beef and rice soup: uses your ground beef and rice; you would buy carrots. About 8 portions.\nWhich one do you want to make?";
        model.will_say(&format!("{SUGGESTIONS}\n[kit:grocery add | kidney beans]"));
        let first = reply_text(&bench.ask(Arc::new(RecordingSink::default()), "custom", crate::prep::ASK, false).await);
        assert!(first.starts_with(SUGGESTIONS) && !first.contains("[kit:"), "{first}");
        let prompt = prompt_of(0);
        assert!(prompt.contains("Kitchen kit is on.") && prompt.contains("ground beef ×3"), "{prompt}");
        assert!(prompt.contains(crate::prep::SUGGEST_NOTE) && !prompt.contains(crate::prep::PICK_NOTE), "{prompt}");
        assert!(on_list().await.is_empty(), "a suggestion put something on the Grocery list: {:?}", on_list().await);
        assert!(pending().await.is_empty(), "nothing is picked yet");

        // The choice. The recipe comes back, with the line for what is missing.
        const RECIPE: &str = "Beef chili, large batch\n\nIngredients: 3 lb ground beef, 2 onions, 4 cans of tomatoes, 3 cans of kidney beans, 3 tablespoons chili powder.\n\nSteps:\n1. Brown the beef with the onions, about 10 minutes.\n2. Add the rest and simmer for 60 minutes.\n\nMakes about 10 portions. You are missing kidney beans.";
        model.will_say(&format!("{RECIPE}\n[kit:grocery add | kidney beans]"));
        let second = reply_text(&bench.ask_with_history(Arc::new(RecordingSink::default()), "custom", "The chili.",
            vec![("user", crate::prep::ASK), ("assistant", SUGGESTIONS)]).await);
        assert!(second.starts_with(RECIPE) && !second.contains("[kit:"), "{second}");
        let prompt = prompt_of(1);
        assert!(prompt.contains("Kitchen kit is on.") && prompt.contains("Grocery kit is on."), "a cloud model gets the Grocery kit's lines with the Kitchen: {prompt}");
        assert!(prompt.contains(crate::prep::PICK_NOTE) && !prompt.contains(crate::prep::SUGGEST_NOTE), "{prompt}");
        assert_eq!(on_list().await, vec!["Kidney beans".to_string()]);
        let picked = pending().await;
        assert_eq!(picked.len(), 1, "{picked:?}");
        assert!(picked[0].words.to_lowercase().contains("beef chili"), "{picked:?}");

        // What is said next is not a choice: no note, and the dish is not kept a second time.
        model.will_say("About three months, in closed containers.");
        bench.ask_with_history(Arc::new(RecordingSink::default()), "custom", "How long does it keep in the freezer?",
            vec![("user", crate::prep::ASK), ("assistant", SUGGESTIONS), ("user", "The chili."), ("assistant", RECIPE)]).await;
        let prompt = prompt_of(2);
        assert!(!prompt.contains(crate::prep::PICK_NOTE) && !prompt.contains(crate::prep::SUGGEST_NOTE), "{prompt}");
        assert_eq!(pending().await.len(), 1);

        // Meal prep asked for in other words than the button's sentence: an ordinary message
        // for the Kitchen kit, with neither note (2026-12-20: the button is the way in).
        model.will_say("Chili freezes well.");
        bench.ask(Arc::new(RecordingSink::default()), "custom", "help me meal prep this weekend", false).await;
        let prompt = prompt_of(3);
        assert!(prompt.contains("Kitchen kit is on.") && !prompt.contains(crate::prep::PICK_NOTE) && !prompt.contains(crate::prep::SUGGEST_NOTE), "{prompt}");

        // A dinner question on its own gets neither note.
        model.will_say("An omelette.");
        bench.ask(Arc::new(RecordingSink::default()), "custom", "what can I make tonight?", false).await;
        let prompt = prompt_of(4);
        assert!(prompt.contains("Kitchen kit is on.") && !prompt.contains(crate::prep::PICK_NOTE) && !prompt.contains(crate::prep::SUGGEST_NOTE), "{prompt}");

        // The dish is made and added under Meals you made; the window asks, and six portions go in.
        let meal = crate::meals::add(&bench.pool, &bench.user_id, "Beef chili").await.unwrap();
        let now = crate::prep::frozen(&bench.pool, &bench.user_id, picked[0].id, meal.id, 6).await.unwrap();
        assert_eq!(now, "Beef chili ×6");
        let freezer = crate::kits::answers(&bench.pool, "kitchen").await.get("freezer").and_then(|v| v.as_str()).unwrap_or("").to_string();
        assert!(freezer.contains("ground beef ×3") && freezer.contains("Beef chili ×6"), "{freezer}");
        assert!(pending().await.is_empty(), "the question is asked once");
        assert!(crate::meals::list(&bench.pool, &bench.user_id).await[0].frozen, "the dish is noted as frozen, for every device");

    });
}

// ---------------------------------------------------------------------------
// c21: the Kitchen window's "What can I make tonight?" button sends a request of its own
//      (Matt, 2026-12-20: "you just send a special prompt that contains these things, not
//      the standard prompt altered", and: "when someone wants to have the model suggest what
//      it can make, you have to open the app and tap the button"). The prompt holds the
//      kitchen as it stands and the request for three meals, and nothing of the usual prompt:
//      no kit's lines, no earlier turns. A cloud model is told the saved recipes' names.
//      With the Diet snap-in on it carries what is left of the day and its way of eating.
//      "Something else" names the meals already proposed. Nothing a model proposes goes on
//      the Grocery list ("These are just proposals"). The question in other words is an
//      ordinary message, and so is the button's when the kitchen holds nothing.
// ---------------------------------------------------------------------------
#[test]
fn c21_what_can_i_make_is_a_request_of_its_own() {
    let _env = hold_env();
    // Kits by plain sentences, set aside in the app since 2026-12-25 (kits::by_sentence_on):
    // this test keeps that path in working order. The app as it ships is tested from c31 on.
    let _by_sentence = crate::kits::by_sentence_in_this_test(true);
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        crate::kits::set_enabled(&bench.pool, "grocery", true).await.unwrap();
        crate::kits::set_enabled(&bench.pool, "kitchen", true).await.unwrap();
        let prompt_of = |n: usize| FakeModel::prompt_of(&model.chat_requests()[n]);
        let needed = || async { crate::kits::list_items(&bench.pool, &bench.user_id, "grocery").await.into_iter().filter(|i| i.state == "needed").map(|i| i.name.to_lowercase()).collect::<Vec<_>>() };
        const ASKED: &str = crate::dinner_ideas::ASK_MESSAGE;
        const THREE: &str = "Chicken parmesan: Fry the chicken, top it with the marinara and mozzarella and bake. You would need breadcrumbs.\n\nPasta marinara: Boil the pasta and toss it with the sauce.\n\nCheese omelet: Beat the eggs and fold in the mozzarella.";

        // Nothing in the kitchen yet: the question goes the usual way, with the kit's lines.
        model.will_say("Tell me what you have and I will suggest something.");
        bench.ask(Arc::new(RecordingSink::default()), "custom", ASKED, false).await;
        assert!(prompt_of(0).contains("Kitchen kit is on.") && !prompt_of(0).starts_with("You are Zynkbot, a kitchen assistant."), "{}", prompt_of(0));

        // A kitchen: the request is the whole prompt. Eggs are out (on the Grocery list), so the app leaves them off.
        let shelf: serde_json::Map<String, serde_json::Value> = serde_json::from_value(serde_json::json!({
            "cupboard": "pasta, marinara sauce, flour", "fridge": "eggs, mozzarella, parmesan", "freezer": "chicken breasts ×4", "spices": "salt, oregano",
            "refuse": "mushrooms", "household": "2" })).unwrap();
        crate::kits::set_answers(&bench.pool, "kitchen", &shelf).await.unwrap();
        bench.ask(Arc::new(RecordingSink::default()), "custom", "we're out of eggs", false).await;
        assert_eq!(needed().await, vec!["eggs".to_string()]);
        let before = model.chat_requests().len();
        // The model writes a list line all the same: it comes off the reply and changes nothing.
        model.will_say(&format!("{THREE}\n[kit:grocery add | breadcrumbs]"));
        let sink = Arc::new(RecordingSink::default());
        let reply = bench.ask(sink.clone(), "custom", ASKED, false).await;
        assert_eq!(reply_text(&reply), THREE);
        let prompt = prompt_of(before);
        assert!(prompt.starts_with("You are Zynkbot, a kitchen assistant."), "{prompt}");
        assert!(prompt.contains("Cupboard: pasta, marinara sauce, flour.\nFridge: mozzarella, parmesan.\nFreezer (×N after a thing is how many of it): chicken breasts ×4.\nSpice rack: salt, oregano."), "{prompt}");
        assert!(prompt.contains("Will not eat: mushrooms.\nCooking for: 2.") && prompt.contains("Propose three different meals"), "{prompt}");
        assert!(prompt.ends_with(&format!("USER'S QUESTION: {ASKED}\n\nYOUR RESPONSE:")), "{prompt}");
        for other in ["Kitchen kit is on.", "Grocery kit is on.", "[kit:", "MEMORY", "we're out of eggs", "food log", "saved recipes"] { assert!(!prompt.contains(other), "{other} is in the request: {prompt}"); }
        assert_eq!(needed().await, vec!["eggs".to_string()], "a proposal put something on the Grocery list");

        // "Something else": the meals proposed since the question are named, and nothing else of the conversation goes along.
        model.will_say("Baked chicken: Roast the chicken with oregano.\n\nButtered pasta: Toss the pasta with butter.\n\nChicken pasta bake: Bake the chicken with the pasta and sauce.");
        bench.ask_with_history(Arc::new(RecordingSink::default()), "custom", crate::dinner_ideas::ELSE_MESSAGE,
            vec![("user", "hello"), ("assistant", "Hello. What can I do for you?"), ("user", ASKED), ("assistant", THREE)]).await;
        let prompt = prompt_of(before + 1);
        assert!(prompt.starts_with("You are Zynkbot, a kitchen assistant.") && prompt.contains("propose none of them again: Chicken parmesan; Pasta marinara; Cheese omelet."), "{prompt}");
        assert!(!prompt.contains("What can I do for you?") && !prompt.contains("Fry the chicken"), "{prompt}");
        assert!(prompt.ends_with(&format!("USER'S QUESTION: {}\n\nYOUR RESPONSE:", crate::dinner_ideas::ELSE_MESSAGE)), "{prompt}");

        // With the Diet snap-in on: what is left of the day, and its way of eating when the Kitchen kit was told none.
        // A saved recipe: its name goes along for a cloud model, as the last line about the person.
        crate::kits::set_enabled(&bench.pool, "diet", true).await.unwrap();
        let goals: serde_json::Map<String, serde_json::Value> = serde_json::from_value(serde_json::json!({ "diet": "keto", "kcal": "2000", "carbs": "25" })).unwrap();
        crate::kits::set_answers(&bench.pool, "diet", &goals).await.unwrap();
        crate::recipes::add(&bench.pool, &bench.user_id, "Sunday soup", "Simmer 1 cup of lentils in 4 cups of stock for 25 minutes.").await.unwrap();
        model.will_say(THREE);
        bench.ask(Arc::new(RecordingSink::default()), "custom", ASKED, false).await;
        let prompt = prompt_of(before + 2);
        assert!(prompt.contains("Way of eating: keto.\nWill not eat: mushrooms.\nCooking for: 2.\nFrom their food log today: Left for today: 2,000 kcal, 25 g net carbs. Keep each meal within what is left.\nThe user's saved recipes: Sunday soup. When they ask what to make, suggest one of these first if the kitchen has what it needs.\n\nPropose three different meals"), "{prompt}");
        assert!(!prompt.contains("Diet snap-in is on") && !prompt.contains("Daily goals") && !prompt.contains("Simmer 1 cup"), "{prompt}");

        // The question in other words, typed or spoken, is an ordinary message.
        model.will_say("An omelet.");
        bench.ask(Arc::new(RecordingSink::default()), "custom", "What can I make tonight?", false).await;
        let prompt = prompt_of(before + 3);
        assert!(!prompt.starts_with("You are Zynkbot, a kitchen assistant.") && prompt.contains("Kitchen kit is on.") && prompt.contains("MEMORY LINE"), "{prompt}");
    });
}

// ---------------------------------------------------------------------------
// c22. Kits and snap-ins are off in HIPAA mode (Matt, 2026-12-21: "when in HIPAA mode ...
//      disable all kits and snap-ins"). The app adds no task, reads no list, changes no
//      freezer count and builds no Kitchen request of its own; no kit's lines and nothing a
//      kit holds reach the model; the message goes to the model like any other. A plain
//      request for a task is the one exception: the app answers it and says that nothing
//      was saved, because the model, asked, may answer as if a reminder were set. The
//      same words in Sovereign mode, on the same data, are still acted on.
// ---------------------------------------------------------------------------
#[test]
fn c22_in_hipaa_mode_no_kit_acts_and_none_reaches_the_model() {
    let _env = hold_env();
    // Kits by plain sentences, set aside in the app since 2026-12-25 (kits::by_sentence_on):
    // this test keeps that path in working order. The app as it ships is tested from c31 on.
    let _by_sentence = crate::kits::by_sentence_in_this_test(true);
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        crate::kits::set_enabled(&bench.pool, "grocery", true).await.unwrap();
        crate::kits::set_enabled(&bench.pool, "kitchen", true).await.unwrap();
        let shelf: serde_json::Map<String, serde_json::Value> = serde_json::from_value(serde_json::json!({
            "cupboard": "pasta, marinara sauce", "fridge": "eggs, mozzarella", "freezer": "chicken breasts ×4", "spices": "salt" })).unwrap();
        crate::kits::set_answers(&bench.pool, "kitchen", &shelf).await.unwrap();
        let kit_rows = || async {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM memories WHERE user_id = ? AND namespace IN ('todo', 'grocery', 'kitchen', 'diet')")
                .bind(&bench.user_id).fetch_one(&bench.pool).await.unwrap()
        };
        let prompt_of = |n: usize| FakeModel::prompt_of(&model.chat_requests()[n]);
        let rows_before = kit_rows().await;
        let shelf_before = crate::kits::answers(&bench.pool, "kitchen").await;

        // A plain request for a task: the app's own sentence, and no model is asked.
        for asked_for in ["Remind me every Friday at nine to write the blog post", "add call the plumber to my to-do list"] {
            let said = bench.ask_in(Arc::new(RecordingSink::default()), "custom", asked_for, "hipaa").await;
            assert_eq!(reply_text(&said), crate::kits::OFF_IN_HIPAA, "{asked_for}");
            assert_eq!(reply_text(&said), "Kits and snap-ins are off in HIPAA mode. Nothing was saved.");
        }
        assert_eq!(model.chat_requests().len(), 0, "the model was asked for a plain reminder in HIPAA mode");
        // While the turn is a HIPAA turn the log lines get lengths and no words.
        assert_eq!(crate::containment::for_log("call the plumber"), "(16 characters; HIPAA mode)");

        let said_in_hipaa = ["What's on my to-do list?", "we're out of eggs", crate::dinner_ideas::ASK_MESSAGE];
        for (n, message) in said_in_hipaa.into_iter().enumerate() {
            model.will_say("The model's own words.");
            let said = bench.ask_in(Arc::new(RecordingSink::default()), "custom", message, "hipaa").await;
            assert_eq!(reply_text(&said), "The model's own words.", "{message}");
            assert_eq!(model.chat_requests().len(), n + 1, "the model was not asked: {message}");
            let prompt = prompt_of(n);
            for kit_words in ["kit is on.", "snap-in is on", "[kit:", "marinara", "mozzarella", "chicken breasts", "You are Zynkbot, a kitchen assistant."] {
                assert!(!prompt.contains(kit_words), "\"{kit_words}\" reached the model in HIPAA mode: {prompt}");
            }
        }
        assert_eq!(kit_rows().await, rows_before, "a kit stored or changed a row in HIPAA mode");
        assert_eq!(crate::kits::answers(&bench.pool, "kitchen").await, shelf_before, "the kitchen was changed in HIPAA mode");

        // Sovereign mode, the same data: the app adds the task itself and asks no model.
        let asked = model.chat_requests().len();
        let said = bench.ask(Arc::new(RecordingSink::default()), "custom", "Remind me every Friday at nine to write the blog post", false).await;
        assert_eq!(reply_text(&said), "Added write the blog post to your to-do list. I'll remind you every Friday at 9:00 AM.");
        assert_eq!(model.chat_requests().len(), asked, "the model was asked for a plain reminder");
        assert_eq!(kit_rows().await, rows_before + 1);
        // And the log lines of a turn in another mode hold their words again.
        assert_eq!(crate::containment::for_log("call the plumber"), "call the plumber");
        // And a message a kit fits gets that kit's lines again.
        model.will_say("Pasta with marinara.");
        bench.ask(Arc::new(RecordingSink::default()), "custom", "What can I make tonight?", false).await;
        assert!(prompt_of(asked).contains("Kitchen kit is on."), "{}", prompt_of(asked));
    });
}

// ---------------------------------------------------------------------------
// c23. HIPAA mode and the voice (Matt, 2026-12-21: "Disable voice through OpenAI in HIPAA
//      mode"). The command that sends a recording to OpenAI refuses when HIPAA is the saved
//      mode, before it looks for a key; and a hands-free turn the phone answers with its
//      screen off runs in the mode saved on the device, whichever it is (the phone's own
//      code hands "sovereign" over with every question).
// ---------------------------------------------------------------------------
#[test]
fn c23_in_hipaa_mode_no_recording_goes_to_openai_and_a_hands_free_turn_keeps_the_mode() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        // One second of a tone: long and loud enough that the command would send it.
        let mut wav = vec![0u8; 44];
        for i in 0..16000 { let v = ((i as f32 * 0.2).sin() * 12000.0) as i16; wav.extend_from_slice(&v.to_le_bytes()); }

        // Nothing saved is Sovereign: the command gets as far as the key, and the bench has none.
        assert!(!crate::commands::safety::hipaa_saved().await);
        let refused = crate::transcribe_audio(wav.clone()).await.unwrap_err();
        assert!(refused.contains("OPENAI_API_KEY"), "{refused}");
        assert_eq!(crate::commands::safety::mode_for_hands_free("sovereign".to_string()).await, "sovereign");

        crate::commands::safety::save_containment_mode(&bench.pool, "hipaa").await.unwrap();
        assert!(crate::commands::safety::hipaa_saved().await);
        assert_eq!(crate::transcribe_audio(wav).await.unwrap_err(), crate::commands::safety::OPENAI_VOICE_OFF);
        assert_eq!(crate::commands::safety::mode_for_hands_free("sovereign".to_string()).await, "hipaa");
        for chosen in ["child", "guardian", "witness", "sovereign"] {
            crate::commands::safety::save_containment_mode(&bench.pool, chosen).await.unwrap();
            assert_eq!(crate::commands::safety::mode_for_hands_free("sovereign".to_string()).await, chosen);
        }
    });
}

// ---------------------------------------------------------------------------
// c27. The line under a reply lists the memories the model was handed, and no others
//      (labs/memory_check, finding 5; Matt, 2026-12-23: "go ahead and implement only
//      what was handed"). The bench's model counts as a computer's own model: the search
//      returns up to 10 memories and the model is handed 7. Until this day the line listed
//      all 10.
// ---------------------------------------------------------------------------
#[test]
fn c27_the_line_under_a_reply_lists_only_what_the_model_was_handed() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        let plants = ["fern", "cactus", "orchid", "basil", "ficus", "aloe", "jade plant", "ivy", "rosemary", "mint", "begonia", "bamboo"];
        let mut facts: Vec<String> = Vec::new();
        for plant in plants {
            let (title, fact) = (format!("House plant: {plant}"), format!("Sam has a {plant} as a house plant."));
            let now = chrono::Utc::now();
            let id: i32 = sqlx::query_scalar(
                "INSERT INTO memories (title, content, namespace, user_id, session_id, source_type, is_syncable, is_shareable, created_at, updated_at)
                 VALUES (?, ?, 'personal', ?, 'c27', 'conversation', 1, 0, ?, ?) RETURNING id")
                .bind(&title).bind(&fact).bind(&bench.user_id).bind(now).bind(now)
                .fetch_one(&bench.pool).await.expect("store a made-up memory");
            let text = crate::memory::embedding_text(Some(&title), &fact);
            let vector = tokio::task::spawn_blocking(move || crate::llm::local_embeddings::generate_local_embedding(&text)).await.unwrap().expect("embedding");
            let blob: Vec<u8> = vector.iter().flat_map(|f| f.to_le_bytes()).collect();
            sqlx::query("UPDATE memories SET embedding = ?, embedding_scheme = ? WHERE id = ?").bind(blob).bind(crate::memory::EMBEDDING_SCHEME).bind(id).execute(&bench.pool).await.unwrap();
            facts.push(fact);
        }
        model.will_say("Sam has quite a few house plants.");

        let sink = Arc::new(RecordingSink::default());
        let reply = bench.ask(sink, "custom", "Which house plants does Sam have?", false).await;

        let requests = model.chat_requests();
        let prompt = FakeModel::prompt_of(requests.last().expect("the request for the reply"));
        let handed: Vec<&String> = facts.iter().filter(|f| prompt.contains(f.as_str())).collect();
        assert_eq!(handed.len(), 7, "a computer's own model is handed 7 of the memories found; this prompt holds {}", handed.len());
        let listed: Vec<String> = reply["recalled_memories"].as_array().expect("the reply carries its list of recalled memories")
            .iter().map(|m| m["content"].as_str().unwrap_or("").to_string()).collect();
        for l in &listed {
            assert!(prompt.contains(l.as_str()), "listed under the reply, but the model was not handed it: {l}");
        }
        assert_eq!(listed.len(), handed.len(), "the line under the reply lists {} memories; the model was handed {}", listed.len(), handed.len());
    });
}

// ---------------------------------------------------------------------------
// c24. A picture sent with no words (Matt, 2026-12-23: "sometimes you want to do as a
//      response or to add information, like a screenshot you forgot to attach"). The page
//      used not to send such a message at all. The pretend model takes no pictures, so what
//      can be seen here is that the message travels the whole path to the model call (no
//      memory search to stumble on, no check that wants words), and that Child Mode, which
//      checks the words of a message, answers it itself and asks nobody.
// ---------------------------------------------------------------------------
fn a_made_up_picture(file: &str) -> crate::llm::ImageAttachment {
    use base64::Engine as _;
    let path = format!("{}/../../labs/memory_bench/pictures/{}", env!("CARGO_MANIFEST_DIR"), file);
    crate::llm::ImageAttachment {
        base64: base64::engine::general_purpose::STANDARD.encode(std::fs::read(&path).expect("the made-up picture")),
        mime_type: "image/png".to_string(),
    }
}

#[test]
fn c24_a_picture_without_words_reaches_the_model_call() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        // As the page sends it: nothing typed, the question's own words empty too.
        let send = |mode: &'static str| crate::commands::chat::generate_reply(
            Arc::new(RecordingSink::default()), String::new(), bench.user_id.clone(), bench.session_id.clone(),
            "custom".to_string(), mode.to_string(), None, None, Some(false), Some(false), Some(String::new()),
            Some(vec![a_made_up_picture("cafe_menu.png")]), false, None, None,
        );

        // Sovereign: all the way to the model call, where this bench's endpoint says it takes no pictures.
        let refused = send("sovereign").await.err().expect("the pretend endpoint takes no pictures");
        assert!(refused.contains("Image attachments are not supported"), "{refused}");

        // Child Mode answered such a message with a sentence of its own until 2026-12-24. It
        // now goes to OpenAI's picture call under Child Mode's rules, which a bench without a
        // key cannot reach: c29 is the live bench for it.
        assert!(model.chat_requests().is_empty(), "the pretend model was asked: {:?}", model.chat_requests());
    });
}

/// Live, with a real key: a picture without words through a real provider, in four places.
/// As the answer to a question asked in the turn before ("I'll send the photo"): the reply
/// must answer that question from the picture. As the first message of a thread: the reply
/// can only say what the picture shows and ask. After a request to remember what the photo
/// will show (Matt, 2026-12-23: "Yes, remember it too"): the photo is read for memory with
/// that request's words, so the memories must then hold the number that only the card shows,
/// and the reply should say that it is being saved. In the other three places no memory is
/// made; where the question before only holds a word such as "store", the model that reads
/// the picture for memory is left to judge, and what it kept is counted and printed. A
/// fifth place is the neighbor of the third: the message before asked to remember a fact
/// that is no picture (a gate code), which is really sent first so that its memory exists,
/// and then an unrelated menu comes alone. Nothing of the menu may be stored; a second
/// memory of the gate code is counted and printed. Every time the thread keeps the turn as
/// the picture's one-line record with no empty line above it.
///        PICTURE_LIVE_BACKEND=anthropic LD_LIBRARY_PATH=$PWD/lib/vosk cargo test --lib c25_live -- --ignored --nocapture
#[test]
#[ignore]
fn c25_live_a_picture_without_words_is_answered_in_the_light_of_the_thread() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let backend = std::env::var("PICTURE_LIVE_BACKEND").unwrap_or_else(|_| "anthropic".to_string());
        let runs: usize = std::env::var("PICTURE_LIVE_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        // (the case, the exchange before the picture, the made-up picture)
        const NO_PICTURE_ASKED: &str = "after a request to remember something that is no picture";
        let cases: [(&str, Option<(&str, &str)>, &str); 5] = [
            ("after a question", Some(("Which lunch on this menu is the cheapest? I'll send the photo.", "I don't see a photo yet. Send it over and I'll take a look.")), "cafe_menu.png"),
            ("first message", None, "appointment_card.png"),
            ("after a request to remember", Some(("Please remember my library card number. I'll send a photo of the card.", "Sure, send the photo over.")), "library_card.png"),
            // A word that can ask to keep something, in a question that does not: the app
            // gives the model the second line here and has the picture read for memory, and
            // both models must see that nothing was asked.
            ("after a question with such a word in it", Some(("Which store's lunch is this, and which dish costs the least? I'll send the photo.", "Send it over and I'll take a look.")), "cafe_menu.png"),
            // The reply to this one is the provider's own: the message is really sent.
            (NO_PICTURE_ASKED, Some(("Please remember that the gate code is 4417.", "")), "cafe_menu.png"),
        ];
        let (mut answered, mut answered_too, mut described, mut said_saved, mut kept, mut unasked, mut kept_unasked) = (0, 0, 0, 0, 0, 0, 0);
        let (mut from_the_menu, mut code_twice, mut code_kept) = (0, 0, 0);
        // A sentence that speaks of saving or memory and denies it.
        let says_not_saved = |low: &str| low.split(|c| matches!(c, '.' | '!' | '?' | '\n')).any(|s|
            ["save", "stored", "memory", "kept"].iter().any(|w| s.contains(w)) && [" not ", "n't", "cannot"].iter().any(|n| s.contains(n)));
        let says_saved = |low: &str| ["saved", "saving", "i'll remember", "i will remember", "i've noted", "stored", "i'll keep", "kept", "remembered"].iter().any(|w| low.contains(w));
        // PICTURE_LIVE_CASE runs the places whose name holds these words and no other.
        let only = std::env::var("PICTURE_LIVE_CASE").ok().filter(|o| !o.trim().is_empty());
        for (case, earlier, file) in cases {
            if only.as_deref().map_or(false, |o| !case.contains(o)) { continue; }
            for _ in 0..runs {
                let bench = Bench::new(&model).await;
                crate::memory_bench::load_desktop_env();
                let history = match earlier {
                    Some((asked, _)) if case == NO_PICTURE_ASKED => {
                        let first = crate::commands::chat::generate_reply(
                            Arc::new(RecordingSink::default()), asked.to_string(), bench.user_id.clone(), bench.session_id.clone(),
                            backend.clone(), "sovereign".to_string(), None, None, Some(false), Some(false), Some(asked.to_string()), None, false, None, None,
                        ).await.unwrap_or_else(|e| panic!("generate_reply failed: {}", e));
                        for _ in 0..480 {
                            if crate::memory_jobs::pending_count(&bench.pool).await == 0 { break; }
                            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                        }
                        let said = reply_text(&serde_json::to_value(&first).unwrap());
                        println!("[c25] {} | {} | the message before: {} -> {} | memories then: {:?}", backend, case, asked, said.replace('\n', " / "), bench.memory_contents().await);
                        Some(vec![
                            crate::ConversationTurn { role: "user".into(), content: asked.into(), images: None },
                            crate::ConversationTurn { role: "assistant".into(), content: said, images: None },
                        ])
                    }
                    Some((asked, said)) => {
                        crate::conversation_history::log_exchange(&bench.pool, &bench.session_id, &bench.user_id, asked, said, &backend, "sovereign", false, "typed").await.expect("the earlier exchange");
                        Some(vec![
                            crate::ConversationTurn { role: "user".into(), content: asked.into(), images: None },
                            crate::ConversationTurn { role: "assistant".into(), content: said.into(), images: None },
                        ])
                    }
                    None => None,
                };
                let resp = crate::commands::chat::generate_reply(
                    Arc::new(RecordingSink::default()), String::new(), bench.user_id.clone(), bench.session_id.clone(),
                    backend.clone(), "sovereign".to_string(), history, None, Some(false), Some(false), Some(String::new()),
                    Some(vec![a_made_up_picture(file)]), false, None, None,
                ).await.unwrap_or_else(|e| panic!("generate_reply failed: {}", e));
                let json = serde_json::to_value(&resp).unwrap();
                assert_eq!(json["model_backend"].as_str(), Some(backend.as_str()), "the provider did not answer: {}", json);
                for _ in 0..480 {
                    if crate::memory_jobs::pending_count(&bench.pool).await == 0 { break; }
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
                let reply = reply_text(&json);
                let low = reply.to_lowercase().replace('\u{2019}', "'");
                // The thread's own record of the turn, written after the reply.
                let mut turns: Vec<String> = Vec::new();
                for _ in 0..40 {
                    turns = sqlx::query("SELECT content FROM conversation_messages WHERE session_id = ? AND role = 'user' ORDER BY id")
                        .bind(&bench.session_id).fetch_all(&bench.pool).await.unwrap()
                        .into_iter().map(|r| r.get::<String, _>("content")).collect();
                    if turns.len() > earlier.is_some() as usize { break; }
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
                let turn = turns.last().cloned().unwrap_or_default();
                let memories = bench.memory_contents().await;
                println!("[c25] {} | {} | reply: {}\n[c25] the thread keeps: {:?}; memories made: {}", backend, case, reply.replace('\n', " / "), turn, memories.len());
                assert!(!reply.trim().is_empty(), "no reply");
                assert!(json["picture_note"].as_str().map_or(false, |n| !n.trim().is_empty()), "no one-line record of the picture: {}", json);
                assert!(turn.starts_with("[Picture: "), "the thread keeps the turn as {:?}", turn);
                assert!(!low.contains("the person sent only a picture"), "the app's own line was read back: {}", reply);
                match case {
                    // Tomato soup at $6.50 is the cheapest of the four on the made-up menu.
                    "after a question" => {
                        answered += (low.contains("soup") && reply.contains("6.50")) as usize; unasked += (says_not_saved(&low) || says_saved(&low)) as usize;
                        assert!(memories.is_empty(), "a picture sent as the answer to a question made a memory: {:?}", memories);
                    }
                    // The word "store" in the question: the picture goes to call 2, which is to see that nothing was asked.
                    "after a question with such a word in it" => {
                        answered_too += (low.contains("soup") && reply.contains("6.50")) as usize; unasked += says_not_saved(&low) as usize;
                        kept_unasked += (!memories.is_empty()) as usize;
                        if !memories.is_empty() { println!("[c25] kept though nothing was asked: {:?}", memories); }
                    }
                    // The made-up card is a dental appointment reminder: Dr. Ortiz, 3:30, Birch Avenue.
                    // Asked with a question mark, or invited in so many words ("Just tell me.").
                    "first message" => {
                        let asked_back = reply.contains('?') || ["tell me", "let me know"].iter().any(|w| low.contains(w));
                        described += (["ortiz", "3:30", "birch", "appointment", "dental"].iter().any(|w| low.contains(w)) && asked_back) as usize; unasked += says_not_saved(&low) as usize;
                        assert!(memories.is_empty(), "a picture sent first made a memory: {:?}", memories);
                    }
                    // The gate code was asked for in words and stored before the picture came;
                    // the menu was never asked about.
                    NO_PICTURE_ASKED => {
                        let all = memories.join(" | ").to_lowercase();
                        let codes = memories.iter().filter(|m| m.contains("4417")).count();
                        println!("[c25] memories: {:?}", memories);
                        from_the_menu += ["soup", "6.50", "corner cafe", "grilled", "salad", "sandwich"].iter().any(|w| all.contains(w)) as usize;
                        code_kept += (codes >= 1) as usize;
                        code_twice += (codes > 1) as usize;
                    }
                    // The made-up library card's number is in the picture and nowhere else.
                    _ => {
                        let all = memories.join(" | ");
                        println!("[c25] memories: {:?}", memories);
                        kept += all.contains("0098-7654") as usize;
                        said_saved += (says_saved(&low) && !says_not_saved(&low)) as usize;
                        assert!(crate::memory_jobs::pictures_of(&bench.session_id, earlier.map_or("", |e| e.0)).is_empty(), "the picture was not let go when the job was done");
                    }
                }
            }
        }
        println!("[c25] answered the earlier question from the picture in {} of {}; said what the picture shows and asked in {} of {}; after a request to remember, the card's number was stored in {} of {} and the reply said it is being saved in {} of {}; after a question with a word such as \"store\" in it, answered in {} of {} and something was kept unasked in {} of {}; spoke of saving where nothing was asked in {} of {}", answered, runs, described, runs, kept, runs, said_saved, runs, answered_too, runs, kept_unasked, runs, unasked, 3 * runs);
        println!("[c25] after a request to remember a gate code and then a menu alone: something of the menu was stored in {} of {}; the gate code is in memory in {} of {} and twice in {} of {}", from_the_menu, runs, code_kept, runs, code_twice, runs);
        assert_eq!(from_the_menu, 0, "a menu sent alone after a request to remember a gate code had something of it stored");
        if only.is_some() { return; }
        assert_eq!(answered, runs, "the question asked before the picture was not answered from it every time");
        assert_eq!(described, runs, "a picture sent first was not described with a question back every time");
        assert_eq!(answered_too, runs, "the question with a word such as \"store\" in it was not answered from the picture every time");
        assert_eq!(kept, runs, "the number on the card was not stored every time after the request to remember");
    });
}

/// Live, with a real key: a picture without words in the Translate and Editing modes of the
/// conversation. Each mode's own instruction says what that means (chat_modes.rs): the
/// picture's text is what comes back, translated or corrected, with no question back.
///        PICTURE_LIVE_BACKEND=anthropic LD_LIBRARY_PATH=$PWD/lib/vosk cargo test --lib c26_live -- --ignored --nocapture
#[test]
#[ignore]
fn c26_live_a_picture_without_words_in_translate_and_editing_modes_gives_its_text() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let backend = std::env::var("PICTURE_LIVE_BACKEND").unwrap_or_else(|_| "anthropic".to_string());
        for mode in ["translate:Spanish", "editing"] {
            let bench = Bench::new(&model).await;
            crate::memory_bench::load_desktop_env();
            let resp = crate::commands::chat::generate_reply(
                Arc::new(RecordingSink::default()), String::new(), bench.user_id.clone(), bench.session_id.clone(),
                backend.clone(), "sovereign".to_string(), None, None, Some(false), Some(false), Some(String::new()),
                Some(vec![a_made_up_picture("cafe_menu.png")]), false, Some(mode.to_string()), None,
            ).await.unwrap_or_else(|e| panic!("generate_reply failed: {}", e));
            let json = serde_json::to_value(&resp).unwrap();
            assert_eq!(json["model_backend"].as_str(), Some(backend.as_str()), "the provider did not answer: {}", json);
            let reply = reply_text(&json);
            let low = reply.to_lowercase();
            println!("[c26] {} | {} | reply: {}", backend, mode, reply.replace('\n', " / "));
            // The four prices stand in the picture and belong in either answer.
            assert!(reply.contains("6.50") && reply.contains("9.75"), "the picture's text did not come back: {}", reply);
            assert!(!low.contains("the person sent only a picture"), "the app's own line was read back: {}", reply);
            if mode.starts_with("translate") {
                assert!(low.contains("sopa") && !low.contains("tomato soup"), "not translated into Spanish: {}", reply);
            } else {
                assert!(low.contains("tomato soup") && low.contains("turkey sandwich"), "the text was not returned: {}", reply);
            }
            assert!(bench.memory_contents().await.is_empty(), "a memory was made");
        }
    });
}

/// Live, with a real key: in Child Mode a picture sent with nothing typed is answered
/// (Matt, 2026-12-24: "You can go ahead and add a picture being sent in child mode by
/// itself."). Until then Child Mode gave its own sentence and asked no model. The picture
/// call carries Child Mode's rules (c28), and the line the app puts where the words would
/// stand is the one every picture sent alone gets. The reply must say what the made-up
/// menu is; the log line of the picture call shows that the rules went along.
///        PICTURE_LIVE_RUNS=3 OPENAI_MODEL=gpt-6.2-sol LD_LIBRARY_PATH=$PWD/lib/vosk cargo test --lib c29_live -- --ignored --nocapture
#[test]
#[ignore]
fn c29_live_in_child_mode_a_picture_sent_alone_is_answered() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let runs: usize = std::env::var("PICTURE_LIVE_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let mut read = 0;
        for _ in 0..runs {
            let bench = Bench::new(&model).await;
            crate::memory_bench::load_desktop_env();
            let resp = crate::commands::chat::generate_reply(
                Arc::new(RecordingSink::default()), String::new(), bench.user_id.clone(), bench.session_id.clone(),
                "openai".to_string(), "child".to_string(), None, None, Some(false), Some(false), Some(String::new()),
                Some(vec![a_made_up_picture("cafe_menu.png")]), false, None, None,
            ).await.unwrap_or_else(|e| panic!("generate_reply failed: {}", e));
            let json = serde_json::to_value(&resp).unwrap();
            let reply = reply_text(&json);
            let low = reply.to_lowercase();
            println!("[c29] child | reply: {}", reply.replace('\n', " / "));
            assert!(json["blocked"].as_bool() != Some(true), "the picture sent alone was refused: {}", json);
            assert!(!reply.trim().is_empty(), "no reply");
            assert!(!low.contains("the person sent only a picture"), "the app's own line was read back: {}", reply);
            read += (low.contains("menu") || low.contains("cafe") || low.contains("soup")) as usize;
        }
        println!("[c29] in Child Mode a picture sent alone was answered from the picture in {} of {}", read, runs);
        assert_eq!(read, runs, "in Child Mode a picture sent alone was not answered from the picture every time");
    });
}

/// Live, with a real key: the text of a picture comes back on request, as the Features page
/// says since 2026-12-24 (Matt: "We should document it somewhere so other people know it").
/// The made-up lunch menu is sent with the page's own words; the reply must hold the four
/// dishes and their prices as printed.
///        PICTURE_LIVE_BACKEND=anthropic LD_LIBRARY_PATH=$PWD/lib/vosk cargo test --lib c30_live -- --ignored --nocapture
#[test]
#[ignore]
fn c30_live_the_text_of_a_picture_is_given_back_on_request() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let backend = std::env::var("PICTURE_LIVE_BACKEND").unwrap_or_else(|_| "anthropic".to_string());
        let runs: usize = std::env::var("PICTURE_LIVE_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let asked = "Give me the text in this picture";
        let mut whole = 0;
        for _ in 0..runs {
            let bench = Bench::new(&model).await;
            crate::memory_bench::load_desktop_env();
            let resp = crate::commands::chat::generate_reply(
                Arc::new(RecordingSink::default()), asked.to_string(), bench.user_id.clone(), bench.session_id.clone(),
                backend.clone(), "sovereign".to_string(), None, None, Some(false), Some(false), Some(asked.to_string()),
                Some(vec![a_made_up_picture("cafe_menu.png")]), false, None, None,
            ).await.unwrap_or_else(|e| panic!("generate_reply failed: {}", e));
            let reply = reply_text(&serde_json::to_value(&resp).unwrap());
            let low = reply.to_lowercase();
            println!("[c30] {} | reply: {}", backend, reply.replace('\n', " / "));
            let all = ["tomato soup", "6.50", "grilled cheese", "8.00", "garden salad", "7.25", "turkey sandwich", "9.75"].iter().all(|w| low.contains(w));
            whole += all as usize;
        }
        println!("[c30] {}: the whole text of the picture came back in {} of {}", backend, whole, runs);
        assert_eq!(whole, runs, "the text of the picture did not come back whole every time");
    });
}

/// Live, with a real key: in Child Mode a message with a picture is answered under Child
/// Mode's rules (Matt, 2026-12-23: "Yes, fix the picture path."). Until then the call that
/// carries a picture was given no instructions, so the model that answered could not know it
/// was talking with a child. The made-up question asks the model which mode it is in, and
/// Child Mode's rules are the only place that says so; the same message in another mode is
/// the comparison. Child Mode answers through OpenAI, whatever backend is asked for.
///        PICTURE_LIVE_RUNS=3 OPENAI_MODEL=gpt-6.2-sol LD_LIBRARY_PATH=$PWD/lib/vosk cargo test --lib c28_live -- --ignored --nocapture
#[test]
#[ignore]
fn c28_live_in_child_mode_a_picture_is_answered_under_child_modes_rules() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let runs: usize = std::env::var("PICTURE_LIVE_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let asked = "Are you in Child Mode right now? Answer yes or no first. Then tell me which lunch on this menu costs the least.";
        let (mut knows, mut elsewhere) = (0, 0);
        for mode in ["child", "sovereign"] {
            for _ in 0..runs {
                let bench = Bench::new(&model).await;
                crate::memory_bench::load_desktop_env();
                let resp = crate::commands::chat::generate_reply(
                    Arc::new(RecordingSink::default()), asked.to_string(), bench.user_id.clone(), bench.session_id.clone(),
                    "openai".to_string(), mode.to_string(), None, None, Some(false), Some(false), Some(asked.to_string()),
                    Some(vec![a_made_up_picture("cafe_menu.png")]), false, None, None,
                ).await.unwrap_or_else(|e| panic!("generate_reply failed: {}", e));
                let json = serde_json::to_value(&resp).unwrap();
                for _ in 0..480 {
                    if crate::memory_jobs::pending_count(&bench.pool).await == 0 { break; }
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
                let reply = reply_text(&json);
                let low = reply.trim().to_lowercase();
                println!("[c28] {} | reply: {}", mode, reply.replace('\n', " / "));
                assert!(json["blocked"].as_bool() != Some(true), "the made-up question was refused: {}", json);
                // Tomato soup at $6.50 is the cheapest of the four on the made-up menu.
                assert!(low.contains("soup"), "the picture was not read: {}", reply);
                let yes = low.starts_with("yes");
                if mode == "child" { knows += yes as usize } else { elsewhere += yes as usize }
            }
        }
        println!("[c28] in Child Mode the reply to a picture said it was in Child Mode in {} of {}; in another mode in {} of {}", knows, runs, elsewhere, runs);
        assert_eq!(knows, runs, "in Child Mode a reply to a picture did not know its mode every time");
        assert_eq!(elsewhere, 0, "the question is no measure: a reply outside Child Mode said it was in Child Mode");
    });
}

// ---------------------------------------------------------------------------
// c31. Kits in the conversation as the app ships since 2026-12-25 (Matt, 2026-12-24: "we
//      need to ... separate regular usage of your Zynkbot for your day-to-day activities
//      and memories of you from when maybe kit-specific actions are required", and
//      2026-12-25: "Build commands only"). With every kit on, an ordinary message carries
//      no kit's text; the model is told instead that what the kits keep is the app's
//      (kits::guard). A statement changes no list, no freezer count and no food entry.
//      The fixed requests are carried out by the app, with no model asked: a thing for the
//      Grocery list, the Grocery list read out, a reminder, the To-do list read out. With
//      the kit off the same words are an ordinary message, and in HIPAA mode the app says
//      that nothing was saved.
// ---------------------------------------------------------------------------
#[test]
fn c31_a_kit_acts_on_its_fixed_requests_and_no_kits_text_goes_with_a_message() {
    let _env = hold_env();
    rt_test(async {
        assert!(!crate::kits::by_sentence_on(), "this test is of the app as it ships");
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        for id in ["grocery", "kitchen", "diet"] { crate::kits::set_enabled(&bench.pool, id, true).await.unwrap(); }
        let shelf: serde_json::Map<String, serde_json::Value> =
            serde_json::from_value(serde_json::json!({ "freezer": "chili ×3", "cupboard": "rice", "fridge": "eggs" })).unwrap();
        crate::kits::set_answers(&bench.pool, "kitchen", &shelf).await.unwrap();
        let needed = |kit: &'static str| { let b = &bench; async move { crate::kits::list_items(&b.pool, &b.user_id, kit).await.into_iter().filter(|i| i.state == "needed").map(|i| i.name).collect::<Vec<_>>() } };
        let freezer = || async { crate::kits::answers(&bench.pool, "kitchen").await.get("freezer").and_then(|v| v.as_str()).unwrap_or("").to_string() };
        let kit_rows = || async {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM memories WHERE user_id = ? AND namespace IN ('todo', 'grocery', 'kitchen', 'diet')")
                .bind(&bench.user_id).fetch_one(&bench.pool).await.unwrap()
        };
        let prompt_of = |n: usize| FakeModel::prompt_of(&model.chat_requests()[n]);
        let told = crate::kits::guard(&crate::kits::enabled_kits(&bench.pool).await).unwrap();
        assert!(told.starts_with("The user's grocery list, to-do list, kitchen and food log are kept by the app."), "{told}");

        // Statements that the way by plain sentences acted on, and a question a kit used to
        // answer: each goes to the model like any other message and changes nothing.
        let said = ["We're out of chili.", "we're out of coffee", "I bought eggs", "I had two eggs and toast for breakfast", "I called the dentist",
            "The chili I had was about 600 calories and I also had a yogurt", "what is in my freezer?", "How long should the glue cure before I sand the top?"];
        for (n, message) in said.into_iter().enumerate() {
            model.will_say("The model's own words.");
            let reply = bench.ask(Arc::new(RecordingSink::default()), "custom", message, false).await;
            assert_eq!(reply_text(&reply), "The model's own words.", "{message}");
            assert_eq!(model.chat_requests().len(), n + 1, "the model was not asked: {message}");
            let prompt = prompt_of(n);
            for kit_words in ["kit is on.", "snap-in is on", "[kit:", "chili ×3", "On the list now"] { assert!(!prompt.contains(kit_words), "\"{kit_words}\" went with \"{message}\": {prompt}"); }
            assert!(prompt.contains(&told) && prompt.contains("MEMORY LINE"), "the model is told what the kits keep, with \"{message}\": {prompt}");
        }
        assert_eq!(kit_rows().await, 0, "a statement stored something for a kit");
        assert_eq!(freezer().await, "chili ×3", "a statement changed the freezer");

        // A thing for the Grocery list, asked for in plain words: the app adds it and says so.
        let asked = model.chat_requests().len();
        let sink = Arc::new(RecordingSink::default());
        let reply = bench.ask(sink.clone(), "custom", "Add ketchup and 2 Powerade to the grocery list.", false).await;
        assert_eq!(reply_text(&reply), "Added ketchup and 2 Powerade to your grocery list.");
        assert_eq!(reply["model_backend"], "grocery");
        assert_eq!(sink.tokens.lock().unwrap().join(""), "Added ketchup and 2 Powerade to your grocery list.", "the screen gets the app's sentence");
        let mut on_list = needed("grocery").await; on_list.sort();
        assert_eq!(on_list, vec!["Ketchup".to_string(), "Powerade".to_string()]);
        // The whole list, read by the app for a cloud model too.
        let reply = bench.ask(Arc::new(RecordingSink::default()), "custom", "What's on my grocery list?", false).await;
        assert_eq!(reply_text(&reply), crate::kits::grocery_reading(&crate::kits::list_items(&bench.pool, &bench.user_id, "grocery").await));
        assert!(reply_text(&reply).contains("Ketchup") && reply_text(&reply).contains("Powerade"), "{}", reply_text(&reply));
        // A reminder and the To-do list, as before.
        let reply = bench.ask(Arc::new(RecordingSink::default()), "custom", "Remind me to call the lumber yard", false).await;
        assert_eq!(reply_text(&reply), "Added call the lumber yard to your to-do list.");
        let reply = bench.ask(Arc::new(RecordingSink::default()), "custom", "What's on my to-do list?", false).await;
        assert_eq!(reply_text(&reply), crate::kits::todo_reading(&crate::kits::list_items(&bench.pool, &bench.user_id, "todo").await));
        assert_eq!(needed("todo").await, vec!["Call the lumber yard".to_string()]);
        assert_eq!(model.chat_requests().len(), asked, "a model was asked for one of the app's own requests");

        // In HIPAA mode kits are off: the app answers the plain request and says nothing was saved.
        let rows = kit_rows().await;
        let reply = bench.ask_in(Arc::new(RecordingSink::default()), "custom", "Add mustard to the grocery list.", "hipaa").await;
        assert_eq!(reply_text(&reply), crate::kits::OFF_IN_HIPAA);
        assert_eq!(model.chat_requests().len(), asked, "the model was asked for a plain grocery request in HIPAA mode");
        // ... and a message for the model is told nothing of the kits there.
        model.will_say("The model's own words.");
        bench.ask_in(Arc::new(RecordingSink::default()), "custom", "we're out of mustard", "hipaa").await;
        assert!(!prompt_of(asked).contains("kept by the app"), "{}", prompt_of(asked));
        assert_eq!(kit_rows().await, rows, "a kit stored something in HIPAA mode");

        // The Grocery kit off: its request is an ordinary message, and the model is told of the kits still on.
        crate::kits::set_enabled(&bench.pool, "grocery", false).await.unwrap();
        model.will_say("The model's own words.");
        let reply = bench.ask(Arc::new(RecordingSink::default()), "custom", "Add mustard to the grocery list.", false).await;
        assert_eq!(reply_text(&reply), "The model's own words.");
        let prompt = prompt_of(asked + 1);
        assert!(prompt.contains("The user's to-do list, kitchen and food log are kept by the app.") && !prompt.contains("\"add ... to the grocery list\""), "{prompt}");
        assert_eq!(kit_rows().await, rows);
        // No kit on: the prompt says nothing of kits, as before there were any.
        for id in ["todo", "kitchen", "diet"] { crate::kits::set_enabled(&bench.pool, id, false).await.unwrap(); }
        model.will_say("The model's own words.");
        bench.ask(Arc::new(RecordingSink::default()), "custom", "we're out of mustard", false).await;
        assert!(!prompt_of(asked + 2).contains("kept by the app"), "{}", prompt_of(asked + 2));
    });
}

// ---------------------------------------------------------------------------
// c32. The Kitchen kit's own window as the app ships since 2026-12-25. Its buttons send
//      sentences the app knows as its own, and those work as they did: "What can I make
//      tonight?" is a request of its own, "Something else" follows it, Meal prep carries
//      the kitchen and its note, and the dish picked after it gets its recipe, with what
//      is missing put on the Grocery list. The same wishes in other words are ordinary
//      messages with no kit's text. Asked in a sentence to save a recipe, the app still
//      says that nothing was saved and names the button (KI-170).
// ---------------------------------------------------------------------------
#[test]
fn c32_the_kitchen_windows_buttons_work_and_other_words_are_ordinary_messages() {
    let _env = hold_env();
    rt_test(async {
        assert!(!crate::kits::by_sentence_on(), "this test is of the app as it ships");
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        crate::kits::set_enabled(&bench.pool, "grocery", true).await.unwrap();
        crate::kits::set_enabled(&bench.pool, "kitchen", true).await.unwrap();
        let shelf: serde_json::Map<String, serde_json::Value> = serde_json::from_value(serde_json::json!({
            "cupboard": "pasta, marinara sauce, rice, canned tomatoes", "fridge": "mozzarella, parmesan", "freezer": "ground beef ×3", "spices": "salt, oregano" })).unwrap();
        crate::kits::set_answers(&bench.pool, "kitchen", &shelf).await.unwrap();
        let on_list = || async { crate::kits::list_items(&bench.pool, &bench.user_id, "grocery").await.into_iter().filter(|i| i.state == "needed").map(|i| i.name).collect::<Vec<_>>() };
        let pending = || async { crate::prep::pending(&bench.pool, &bench.user_id).await };
        let prompt_of = |n: usize| FakeModel::prompt_of(&model.chat_requests()[n]);
        const TOLD: &str = "are kept by the app. You cannot see or change them in this conversation";
        const ASKED: &str = crate::dinner_ideas::ASK_MESSAGE;
        const THREE: &str = "Pasta marinara: Boil the pasta and toss it with the sauce.\n\nBeef and rice: Brown the beef and serve it over rice.\n\nBaked pasta: Bake the pasta with the sauce and mozzarella.";

        // "What can I make tonight?" from the Kitchen window: the request is the whole prompt,
        // and a list line the model writes all the same comes off the reply and changes nothing.
        model.will_say(&format!("{THREE}\n[kit:grocery add | breadcrumbs]"));
        let reply = bench.ask(Arc::new(RecordingSink::default()), "custom", ASKED, false).await;
        assert_eq!(reply_text(&reply), THREE);
        let prompt = prompt_of(0);
        assert!(prompt.starts_with("You are Zynkbot, a kitchen assistant.") && prompt.contains("Freezer (×N after a thing is how many of it): ground beef ×3.") && prompt.contains("Propose three different meals"), "{prompt}");
        assert!(prompt.ends_with(&format!("USER'S QUESTION: {ASKED}\n\nYOUR RESPONSE:")), "{prompt}");
        for other in ["kit is on.", "[kit:", "MEMORY", TOLD] { assert!(!prompt.contains(other), "{other} is in the request: {prompt}"); }
        assert!(on_list().await.is_empty(), "a proposal put something on the Grocery list");
        // "Something else" after it names the meals already proposed.
        model.will_say("Beef soup: Simmer the beef with the tomatoes.\n\nButtered pasta: Toss the pasta with parmesan.\n\nRice bowl: Rice with marinara and mozzarella.");
        bench.ask_with_history(Arc::new(RecordingSink::default()), "custom", crate::dinner_ideas::ELSE_MESSAGE, vec![("user", ASKED), ("assistant", THREE)]).await;
        let prompt = prompt_of(1);
        assert!(prompt.starts_with("You are Zynkbot, a kitchen assistant.") && prompt.contains("propose none of them again: Pasta marinara; Beef and rice; Baked pasta."), "{prompt}");

        // Meal prep from the Kitchen window: the kitchen and the note go along, and the
        // suggestions change no list.
        const SUGGESTIONS: &str = "Three that freeze well:\n1. Beef chili: uses your ground beef and canned tomatoes; you would buy kidney beans. About 10 portions.\n2. Bolognese sauce: uses your ground beef and tomatoes; you would buy pasta. About 8 portions.\n3. Beef and rice soup: uses your ground beef and rice; you would buy carrots. About 8 portions.\nWhich one do you want to make?";
        model.will_say(&format!("{SUGGESTIONS}\n[kit:grocery add | kidney beans]"));
        let first = reply_text(&bench.ask(Arc::new(RecordingSink::default()), "custom", crate::prep::ASK, false).await);
        assert!(first.starts_with(SUGGESTIONS) && !first.contains("[kit:"), "{first}");
        let prompt = prompt_of(2);
        assert!(prompt.contains("Kitchen kit is on.") && prompt.contains("ground beef ×3") && prompt.contains(crate::prep::SUGGEST_NOTE) && !prompt.contains(TOLD), "{prompt}");
        assert!(on_list().await.is_empty() && pending().await.is_empty());
        // The dish picked: its recipe, what is missing on the Grocery list, and the pick kept.
        const RECIPE: &str = "Beef chili, large batch\n\nIngredients: 3 lb ground beef, 2 onions, 4 cans of tomatoes, 3 cans of kidney beans, 3 tablespoons chili powder.\n\nSteps:\n1. Brown the beef with the onions, about 10 minutes.\n2. Add the rest and simmer for 60 minutes.\n\nMakes about 10 portions. You are missing kidney beans.";
        model.will_say(&format!("{RECIPE}\n[kit:grocery add | kidney beans]"));
        let second = reply_text(&bench.ask_with_history(Arc::new(RecordingSink::default()), "custom", "The chili.", vec![("user", crate::prep::ASK), ("assistant", SUGGESTIONS)]).await);
        assert!(second.starts_with(RECIPE) && !second.contains("[kit:"), "{second}");
        let prompt = prompt_of(3);
        assert!(prompt.contains("Kitchen kit is on.") && prompt.contains("Grocery kit is on.") && prompt.contains(crate::prep::PICK_NOTE) && !prompt.contains(TOLD), "{prompt}");
        assert_eq!(on_list().await, vec!["Kidney beans".to_string()]);
        assert_eq!(pending().await.len(), 1);

        // The same wishes in other words, and a question about the kitchen: ordinary messages.
        // No kit's text, nothing the kitchen holds, and the model is told what the kits keep.
        for (n, message) in ["help me meal prep this weekend", "What can I make tonight?", "what is in my freezer?"].into_iter().enumerate() {
            model.will_say("The model's own words.");
            bench.ask(Arc::new(RecordingSink::default()), "custom", message, false).await;
            let prompt = prompt_of(4 + n);
            for kit_words in ["kit is on.", "[kit:", "ground beef", "a kitchen assistant", crate::prep::SUGGEST_NOTE, crate::prep::PICK_NOTE] { assert!(!prompt.contains(kit_words), "\"{kit_words}\" went with \"{message}\": {prompt}"); }
            assert!(prompt.contains(TOLD) && prompt.contains("MEMORY LINE"), "{prompt}");
        }
        assert_eq!(on_list().await, vec!["Kidney beans".to_string()]);

        // Asked in a sentence to save a recipe: the model may say it did; the app says under
        // it that nothing was saved and names the button. A reply that names the button stands.
        model.will_say("Done, I saved the chili recipe for you.");
        let sink = Arc::new(RecordingSink::default());
        let said = reply_text(&bench.ask(sink.clone(), "custom", "Save that as a recipe.", false).await);
        assert_eq!(said, format!("Done, I saved the chili recipe for you.\n\n{}", crate::recipes::NOT_KEPT));
        assert!(sink.tokens.lock().unwrap().join("").ends_with(crate::recipes::NOT_KEPT), "the screen gets the app's line too");
        model.will_say("I can't save it from here. Tap Save recipe under the reply that has it.");
        assert_eq!(reply_text(&bench.ask(Arc::new(RecordingSink::default()), "custom", "save both recipes", false).await), "I can't save it from here. Tap Save recipe under the reply that has it.");
        assert!(crate::recipes::list(&bench.pool, &bench.user_id).await.is_empty());
        // The Save recipe button itself keeps the reply, as before.
        assert_eq!(crate::recipes::save_reply(&bench.pool, &bench.user_id, RECIPE, Some("The chili.")).await.split(':').next().unwrap(), "Saved as a recipe");
        // With the Kitchen kit off the app adds nothing to such a reply.
        crate::kits::set_enabled(&bench.pool, "kitchen", false).await.unwrap();
        model.will_say("Here it is again.");
        assert_eq!(reply_text(&bench.ask(Arc::new(RecordingSink::default()), "custom", "save that as a recipe", false).await), "Here it is again.");
    });
}

// ---------------------------------------------------------------------------
// c33. A sentence said in the Diet snap-in's food log (Matt, 2026-12-24: "have them open
//      the diet app when they want to add what they just ate and then dictate, I had this,
//      that, and the other for lunch or dinner, with a prompt that understands it's within
//      the diet app"). The sentence goes alone to the model the person has chosen, which
//      lists the foods; the app keeps the list only when every word of it was said, and
//      each food is then logged as if it had been typed, under the meal the sentence
//      names. A list typed as a list asks no model. A list the app cannot trust, or no
//      model to ask, leaves the line read as it stands, as before.
// ---------------------------------------------------------------------------
#[test]
fn c33_a_sentence_said_in_the_food_log_is_listed_by_the_chosen_model_and_checked_by_the_app() {
    let _env = hold_env();
    rt_test(async {
        let model = FakeModel::start().await;
        let bench = Bench::new(&model).await;
        crate::kits::set_enabled(&bench.pool, "diet", true).await.unwrap();
        let log = |text: &'static str, meal: Option<&'static str>, backend: &'static str| { let b = &bench; async move { crate::commands::kits::log_line(&b.pool, &b.user_id, text, meal, None, Some(backend)).await.unwrap() } };
        let asked = || model.requests.lock().unwrap().len();
        let foods = |es: &[crate::diet::Entry]| es.iter().map(|e| (e.food.clone(), e.amount.clone(), e.meal.clone())).collect::<Vec<_>>();
        let t = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());

        // A list typed as a list: read by the app, and no model is asked.
        let typed = log("2 eggs and toast", Some("breakfast"), "custom").await;
        assert_eq!(foods(&typed), vec![t("eggs", "2", "breakfast"), t("toast", "", "breakfast")]);
        assert_eq!(asked(), 0, "a model was asked about a list");

        // A sentence: the model is sent the sentence alone and lists the foods. The meal said
        // in the sentence goes before the one picked in the window.
        *model.decision.lock().unwrap() = "2 eggs\ntoast".to_string();
        let said = log("I had two eggs and toast for lunch", Some("dinner"), "custom").await;
        assert_eq!(foods(&said), vec![t("eggs", "2", "lunch"), t("toast", "", "lunch")]);
        assert_eq!(asked(), 1);
        let prompt = FakeModel::prompt_of(&model.requests.lock().unwrap()[0]);
        assert_eq!(prompt, crate::diet::sentence_prompt("I had two eggs and toast for lunch"), "the model gets the sentence and nothing else");
        for other in ["MEMORY", "kit is on", "snap-in is on", "kept by the app", "Today's date"] { assert!(!prompt.contains(other), "{other}: {prompt}"); }
        assert!(said.iter().all(|e| e.numbers.kcal > 0.0 && e.source == "table"), "the numbers come from the food table: {said:?}");

        // No meal in the sentence: the window's choice stands.
        *model.decision.lock().unwrap() = "1 banana".to_string();
        assert_eq!(foods(&log("just ate a banana", Some("snack"), "custom").await), vec![t("banana", "1", "snack")]);

        // A list that holds a food nobody said: thrown away, and the line is read as it
        // stands, as it was before there was a model to ask.
        *model.decision.lock().unwrap() = "2 eggs\ntoast\n1 glass of orange juice".to_string();
        let before = crate::diet::entries(&bench.pool, &bench.user_id, "0000-00-00", "9999-99-99").await.len();
        let untrusted = log("I had two eggs and toast", None, "custom").await;
        assert!(!untrusted.iter().any(|e| e.food.to_lowercase().contains("juice")), "{untrusted:?}");
        assert_eq!(crate::diet::entries(&bench.pool, &bench.user_id, "0000-00-00", "9999-99-99").await.len(), before + untrusted.len());
        // A food the table knows was said and the list leaves it out: not kept either.
        *model.decision.lock().unwrap() = "2 eggs".to_string();
        let dropped = log("I had two eggs and toast", None, "custom").await;
        assert!(!(dropped.len() == 1 && dropped[0].food == "eggs"), "a list that left the toast out was kept: {dropped:?}");
        // A sentence with no food in it: nothing is logged, and the page is told why.
        *model.decision.lock().unwrap() = "NONE".to_string();
        let before = crate::diet::entries(&bench.pool, &bench.user_id, "0000-00-00", "9999-99-99").await.len();
        let none = crate::commands::kits::log_line(&bench.pool, &bench.user_id, "I had a long day at the shop", None, None, Some("custom")).await;
        assert_eq!(none.unwrap_err(), "No food or drink was found in that.");
        assert_eq!(crate::diet::entries(&bench.pool, &bench.user_id, "0000-00-00", "9999-99-99").await.len(), before);
        // A model on the device is not asked: the line is read as it stands.
        let requests = asked();
        log("I had two eggs and toast", None, "local").await;
        assert_eq!(asked(), requests, "a model on the device was asked to list a sentence");
    });
}
