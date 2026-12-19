use crate::ConversationTurn;
use crate::ReplyResponse;
use crate::Memory;

/// Tauri command: cancel the in-flight LLM generation.
/// Sets the global GENERATION_CANCELLED flag; the streaming loops in llm/openai.rs
/// and llm/anthropic.rs check this flag at the top of each iteration and break out.
#[tauri::command]
pub fn cancel_generation() {
    crate::GENERATION_CANCELLED.store(true, std::sync::atomic::Ordering::SeqCst);
    // Every turn begun so far, whichever model answers it: the device's model reads this
    // (stop.rs), and a turn that begins later does not take it back.
    crate::stop::TURNS.stop_all();
    println!("[Rust] 🛑 Generation cancellation requested");
}

/// Returns the ZynkSync mTLS-capable HTTP client if `base_url` points to a paired peer,
/// otherwise returns a plain client that accepts self-signed certificates (for LAN Ollama).
async fn build_custom_client(base_url: &str) -> reqwest::Client {
    let guard = crate::ZYNKSYNC_SERVICE.lock().await;
    if let Some(service) = guard.as_ref() {
        if let Some(client) = service.get_peer_client_for_url(base_url).await {
            println!("[mTLS] Using ZynkSync mTLS client for custom endpoint: {}", base_url);
            return client;
        }
    }
    crate::llm::openai::default_client(true)
}

/// Is this backend string a model on this device? For a local model the string is the
/// full file path, so it must be tested before any provider word: a path with "claude",
/// Which of the thread's earlier pictures travel again, from the pictures of each user turn,
/// oldest turn first: the newest turn that had pictures travels whole, however many (KI-130,
/// Matt, 2026-12-07: a message with four screenshots was never sent again, because the cap of
/// three was applied turn by turn and a turn of four never fitted), and earlier turns are
/// added while the total stays within three.
pub fn carry_pictures<T: Clone>(groups: Vec<Vec<T>>) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    let mut newest_taken = false;
    for g in groups.into_iter().rev() {
        if g.is_empty() { continue; }
        if !newest_taken { out = g; newest_taken = true; continue; }
        if out.len() + g.len() > 3 { break; }
        let mut v = g; v.extend(out); out = v;
    }
    out
}

/// "gpt" or "mistral" in it was answered by that provider while the page said the local
/// model was in use (found 2026-11-10).
/// The one test for "is this backend a local model" (code review, 2026-11-26: it was
/// written four times with two meanings; lib.rs took only the exact word "local").
/// A local model's backend string is its file path, or the word "local".
/// Said to a device that still has DeepSeek's cloud service chosen (removed 2026-12-09).
pub(crate) const DEEPSEEK_REMOVED: &str = "DeepSeek's cloud service is no longer part of Zynkbot. It was removed on 9 December 2026 because of its data policy. Choose another model under System Controls → Current Model.";

/// A model's answer that failed, with its reason in the log (2026-12-18: a picture
/// question to a cloud model failed on a phone and the log held the request's start and
/// nothing after it). The provider's own words, cut short; they hold no user text.
fn answer_failed(reason: &str) -> String {
    let short: String = reason.chars().take(300).collect();
    println!("[RUST] ❌ The model's answer failed: {}", short);
    reason.to_string()
}

pub(crate) fn is_local_backend(backend: &str) -> bool {
    backend.ends_with(".gguf") || backend.to_lowercase().contains("local")
}

/// Can the "local" backend (or this .gguf path) actually answer on this device?
/// On Android too since 2026-10-22 (the engine builds for the phone; a model file in
/// the phone's models folder is all it takes).
fn local_backend_usable(backend: &str) -> bool {
    if backend.ends_with(".gguf") {
        return std::path::Path::new(backend).is_file();
    }
    crate::llm::local_models::resolve_default_model_path().is_ok()
}

/// Said when the model the person chose on this device cannot be loaded and no other model
/// on the device can stand in (KI-176).
pub(crate) const CHOSEN_MODEL_GONE: &str = "The model on this device that you chose could not be loaded: its file is not there. Nothing was sent to a cloud model in its place. Choose a model under System Controls → Current Model.";

/// Did the person choose a model on this device? Its backend string is then the model's
/// file path. The bare word "local" is the placeholder of a fresh install, not a choice.
pub(crate) fn chose_a_model_on_this_device(backend: &str) -> bool {
    backend.to_lowercase().ends_with(".gguf")
}

/// What stands in for a chosen on-device model whose file is gone (KI-176, 2026-12-10):
/// another model on this device, or nothing. Never a cloud model: until this date the
/// message, with the memories recalled for it, went to the first provider that had a key,
/// and the only sign was the waiting line.
fn stand_in_on_this_device(other: Result<String, String>) -> Result<String, String> {
    match other {
        Ok(p) if std::path::Path::new(&p).is_file() => Ok(p),
        _ => Err(CHOSEN_MODEL_GONE.to_string()),
    }
}

/// Order: custom endpoint, a downloaded local model, then any API provider with a key
/// (same provider order as the hands-free path). None only when nothing can answer.
fn get_best_available_backend() -> Option<String> {
    let custom_url = std::env::var("CUSTOM_API_URL").unwrap_or_default();
    let custom_model = std::env::var("CUSTOM_MODEL").unwrap_or_default();
    if !custom_url.is_empty() && !custom_model.is_empty() {
        return Some("custom".to_string());
    }
    if !cfg!(target_os = "android") {
        let models_dir = crate::db::get_models_dir().join("user");
        if let Ok(entries) = std::fs::read_dir(&models_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file()
                    && path.extension().map(|e| e.eq_ignore_ascii_case("gguf")).unwrap_or(false)
                {
                    return Some(path.to_string_lossy().to_string());
                }
            }
        }
    }
    for (var, name) in [
        ("ANTHROPIC_API_KEY", "anthropic"),
        ("OPENAI_API_KEY", "openai"),
        ("XAI_API_KEY", "xai"),
        ("MISTRAL_API_KEY", "mistral"),
    ] {
        if !std::env::var(var).unwrap_or_default().is_empty() {
            return Some(name.to_string());
        }
    }
    None
}

#[cfg(test)]
mod backend_fallback_tests {
    use super::local_backend_usable;

    #[test]
    fn a_chosen_model_on_the_device_that_is_gone_never_becomes_a_cloud_model() {
        use super::{chose_a_model_on_this_device, stand_in_on_this_device, CHOSEN_MODEL_GONE};
        // A file path is a choice; the fresh install's placeholder and a provider are not.
        assert!(chose_a_model_on_this_device("/home/sam/models/user/Sophro.gguf"));
        assert!(chose_a_model_on_this_device("C:\\models\\claude-notes.GGUF"));
        assert!(!chose_a_model_on_this_device("local"));
        assert!(!chose_a_model_on_this_device("anthropic"));
        assert!(!chose_a_model_on_this_device("custom"));
        // No other model on the device: nothing is sent, and the person is told.
        assert_eq!(stand_in_on_this_device(Err("none".into())), Err(CHOSEN_MODEL_GONE.to_string()));
        assert_eq!(stand_in_on_this_device(Ok("/definitely/not/here/other.gguf".into())), Err(CHOSEN_MODEL_GONE.to_string()));
        assert!(CHOSEN_MODEL_GONE.contains("Nothing was sent to a cloud model"));
        // Another model on the device may stand in: it is as private.
        let dir = std::env::temp_dir().join(format!("zynk_standin_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("other.gguf");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(stand_in_on_this_device(Ok(file.to_string_lossy().to_string())), Ok(file.to_string_lossy().to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_gguf_path_that_does_not_exist_is_not_usable() {
        assert!(!local_backend_usable("/definitely/not/here/model.gguf"));
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn a_gguf_file_that_exists_is_usable_on_desktop() {
        let dir = std::env::temp_dir().join(format!("zb_gguf_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tiny.gguf");
        std::fs::write(&file, b"not a real model").unwrap();
        assert!(local_backend_usable(file.to_str().unwrap()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn format_api_error(backend: &str, raw: &str) -> String {
    let provider = if is_local_backend(backend) { "the local model" }
        else if backend.contains("anthropic") || backend.contains("claude") { "Anthropic" }
        else if backend.contains("openai") || backend.contains("gpt") { "OpenAI" }
        else if backend.contains("xai") || backend.contains("grok") { "xAI" }
        else if backend.contains("mistral") { "Mistral" }
        else { "the provider" };

    if raw.contains("401") || raw.contains("nauthorized") || raw.contains("invalid_api_key") || raw.contains("invalid api key") {
        format!("❌ {} rejected the API key. Check your key in Settings → API Keys.", provider)
    } else if raw.contains("403") || raw.contains("model_not_found") || raw.contains("not have access") || raw.contains("does not have") {
        format!("❌ Your {} account doesn't have access to this model. Try selecting a different model in Settings → API Keys.", provider)
    } else if raw.contains("429") || raw.contains("rate_limit") || raw.contains("quota") {
        format!("❌ {} rate limit reached. Wait a moment and try again.", provider)
    } else if raw.contains("529") || raw.contains("overloaded") {
        format!("❌ {} is overloaded right now. Wait a moment and try again.", provider)
    } else if raw.contains("empty reply") {
        format!("❌ {} returned an empty reply. Try again.", provider)
    } else if raw.contains("connect") || raw.contains("timeout") || raw.contains("dns") || raw.contains("network") {
        format!("❌ Can't reach {}. Check your internet connection.", provider)
    } else {
        format!("❌ {} error: {}", provider, raw)
    }
}

/// Tauri command: builds a WebView-emitting sink and delegates to the
/// runtime-agnostic core below. Keep this thin — all logic lives in `generate_reply`.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn send_message_with_memory(
    app: tauri::AppHandle,
    message: String,
    user_id: String,
    session_id: String,
    backend: String,
    containment_mode: String,
    conversation_history: Option<Vec<ConversationTurn>>,
    skip_containment: Option<bool>,
    skip_memory_storage: Option<bool>,
    kb_enabled: Option<bool>,
    user_query: Option<String>,
    image_data: Option<Vec<crate::llm::ImageAttachment>>,
    mode: Option<String>,
    // The page's own web search results when this call writes the answer from them
    // ({ query, results }), so they are saved with the answer (2026-10-30).
    web_sources: Option<serde_json::Value>,
) -> Result<ReplyResponse, String> {
    let sink: std::sync::Arc<dyn crate::response_sink::ResponseSink> =
        std::sync::Arc::new(crate::response_sink::TauriSink::new(app));
    generate_reply(
        sink, message, user_id, session_id, backend, containment_mode,
        conversation_history, skip_containment, skip_memory_storage,
        kb_enabled, user_query, image_data,
        false, // hands_free: this is the in-app path
        mode,
        web_sources,
    )
    .await
}

/// Runtime-agnostic chat core: produces a reply, streaming tokens and side-channel
/// events to `sink`, with no dependency on Tauri's `AppHandle`. The Tauri command
/// above passes a `TauriSink`; the planned native Android assistant path passes a
/// JNI-backed sink so this can run and speak a reply with no WebView present.
/// No Flask dependency — handles everything in Rust.
#[allow(clippy::too_many_arguments)]
/// What the screen says while the app waits for the cloud model's first word.
fn waiting_text(backend: &str) -> String {
    let b = backend.to_lowercase();
    let who = if is_local_backend(&b) { "the model" }
        else if b.contains("anthropic") || b.contains("claude") { "Claude" }
        else if b.contains("openai") || b.contains("gpt") { "OpenAI" }
        else if b.contains("xai") || b.contains("grok") { "Grok" }
        else if b.contains("mistral") { "Mistral" }
        else { "the model" };
    format!("Waiting for {}…", who)
}

pub async fn generate_reply(
    sink: std::sync::Arc<dyn crate::response_sink::ResponseSink>,
    message: String,
    user_id: String,
    session_id: String,
    backend: String,
    containment_mode: String,
    conversation_history: Option<Vec<ConversationTurn>>,
    skip_containment: Option<bool>,
    skip_memory_storage: Option<bool>,
    kb_enabled: Option<bool>,
    user_query: Option<String>,
    image_data: Option<Vec<crate::llm::ImageAttachment>>,
    hands_free: bool,
    // A conversation mode's name (chat_modes.rs), None for normal.
    mode: Option<String>,
    // Sources the caller already has for this answer (a typed search the page ran, or the
    // hands-free search below): shown under the answer and saved with it (0028).
    page_sources: Option<serde_json::Value>,
) -> Result<ReplyResponse, String> {
    use crate::conversation_engine::ConversationEngine;

    // Reset cancellation flag at the start of every new request so stale
    // cancellations from a previous stopped generation don't leak into this one.
    crate::GENERATION_CANCELLED.store(false, std::sync::atomic::Ordering::SeqCst);
    // This turn's number (stop.rs): a Stop pressed from here on ends it, also while the
    // device's model is still loading or reading, and also after the next turn has begun.
    let turn = crate::stop::TURNS.begin();

    // Normalize brand name misspellings from voice transcription before any processing
    let message = crate::normalize_brand_names(message);
    // The question carried apart from an attached file or the hands-free note is what is
    // stored and shown: it gets the same spelling.
    let user_query = user_query.map(crate::normalize_brand_names);

    // HIPAA mode (Matt, 2026-11-10): a typed message, or an attached file, with an
    // identifier in it is not sent. The user is told what was found, and nothing is
    // logged, stored or sent: a matching identifier is a sign of other patient detail
    // the patterns cannot see, so removing the one thing found would give false
    // comfort. Text the user did not type (recalled memories, Knowledge Base passages,
    // pages read from the web, the write-up pass of a search) has its identifiers
    // removed instead, on the finished prompt just before the model call: a refusal
    // over text the user cannot see would be baffling. A call that skips containment
    // (the search write-up, the second pass of a hands-free search) carries such text
    // in the message, so it is cleaned rather than refused.
    let is_hipaa = containment_mode.to_lowercase() == "hipaa";
    let mut phi_removed: crate::containment::PhiFound = Vec::new();
    let (message, user_query) = if is_hipaa {
        let (clean, found) = crate::containment::redact_phi(&message);
        if !found.is_empty() && !skip_containment.unwrap_or(false) {
            println!("[HIPAA] 🛑 Message not sent: {}", crate::containment::describe_phi(&found));
            crate::containment::audit_phi_refused("chat", &found);
            return Ok(ReplyResponse {
                reply_text: crate::containment::phi_refusal(&found),
                picture_note: None,
                recalled_memories: None,
                model_backend: Some(backend),
                containment_mode: Some(containment_mode),
                schema: None,
                blocked: Some(true),
                web_search_needed: None,
                web_search_query: None,
                original_query: None,
                pre_search_reply: None,
                kb_note: None,
                web_search_results: None,
            });
        }
        crate::containment::merge_phi(&mut phi_removed, found);
        // With a file attached the question is carried separately; it is part of
        // `message` too, so its identifiers are already counted.
        (clean, user_query.map(|q| crate::containment::redact_phi(&q).0))
    } else {
        (message, user_query)
    };

    let request_start = std::time::Instant::now();
    // "Remind me in 2 minutes" counts from now, not from when the reply ends (kits::apply_actions_at).
    let received = chrono::Local::now().naive_local();
    println!("[⏱️ PERF] Request start");
    // Time to the first word is logged, and the screen is told what the wait is for.
    // A nested call (the second pass of a hands-free search) is already wrapped.
    let sink: std::sync::Arc<dyn crate::response_sink::ResponseSink> =
        std::sync::Arc::new(crate::response_sink::TimedSink::new(sink, request_start));
    sink.event("chat-status", serde_json::json!("Looking through your memories…"));
    println!("\n╔══════════════════════════════════════════════════════════════╗");
    println!("║  💬 NEW CHAT REQUEST                                         ║");
    println!("╚══════════════════════════════════════════════════════════════╝");
    {
        // A picked photo once arrived as megabytes of text and went into the log whole
        // (2026-10-25): show the first 1,500 characters and the size.
        let n = message.chars().count();
        // HIPAA mode keeps the text out of the app log (2026-11-12): the length only.
        if is_hipaa { println!("▶ ({} characters; HIPAA mode)", n); }
        else if n > 1500 { println!("▶ {} … ({} characters)", message.chars().take(1500).collect::<String>(), n); } else { println!("▶ {}", message); }
    }
    println!();
    println!("[RUST] Backend: {}", backend);

    // Child mode: Force OpenAI backend for all responses
    let mut forced_backend = backend.clone();
    if containment_mode.to_lowercase() == "child" {
        println!("[RUST] 🧒 Child mode detected - forcing OpenAI backend");
        forced_backend = "openai".to_string();
    }

    // If the selected backend has no key, fall back to custom endpoint or local model
    if containment_mode.to_lowercase() != "child" {
        let has_key = match forced_backend.as_str() {
            // The local arm comes first: a local model's string is its file path, which
            // can contain a provider's name.
            b if is_local_backend(b) => local_backend_usable(b),
            b if b.contains("anthropic") || b.contains("claude") => {
                !std::env::var("ANTHROPIC_API_KEY").unwrap_or_default().is_empty()
            }
            b if b.contains("openai") || b.contains("gpt") => {
                !std::env::var("OPENAI_API_KEY").unwrap_or_default().is_empty()
            }
            b if b.contains("xai") || b.contains("grok") => {
                !std::env::var("XAI_API_KEY").unwrap_or_default().is_empty()
            }
            b if b.contains("mistral") => {
                !std::env::var("MISTRAL_API_KEY").unwrap_or_default().is_empty()
            }
            // "local" is what a fresh install stores before anything is chosen. A phone
            // has no local models at all, and a desktop may have nothing downloaded, so
            // treat a local backend that cannot load like a provider with no key and fall
            // through to whatever can answer, as the hands-free path already does
            // (android_jni::resolve_voice_backend). A lone phone with a typed-in OpenAI
            // key answered "Hey Zynk" but showed "Local models not supported on Android"
            // for every typed message (tester, Pixel 7a, 2026-09-22).
            _ => true, // custom — assume present until actually tried
        };

        if !has_key {
            println!("[RUST] ⚠️ No API key for '{}' — checking fallbacks", forced_backend);
            if chose_a_model_on_this_device(&forced_backend) {
                let other = crate::llm::local_models::resolve_default_model_path().map_err(|e| e.to_string());
                forced_backend = stand_in_on_this_device(other)?;
                println!("[RUST] 🔄 The chosen model's file is gone; another model on this device answers");
            } else if let Some(fallback) = get_best_available_backend() {
                println!("[RUST] 🔄 Falling back to: {}", fallback);
                forced_backend = fallback;
            } else {
                return Err(
                    "No API key is configured for this provider, and no local models or custom endpoint are available. Add an API key in Settings → API Keys.".to_string()
                );
            }
        }
    }

    // When a file is attached, `message` contains the full dump (file content + question).
    // `user_query` carries only the clean question — use it for safety checks, memory search,
    // KB search, and conversation history. Falls back to `message` when no file is attached.
    let query = user_query.unwrap_or_else(|| message.clone());
    // "…and save it as a document called X" (documents.rs, 2026-12-06): the model is asked
    // for the writing only, and the app keeps its reply as a file further down. What is
    // stored and shown is the message as the person wrote it.
    let save_request = if image_data.is_none() { crate::documents::request(&query) } else { None };
    let message = match &save_request {
        Some(r) if message.contains(query.as_str()) => message.replacen(query.as_str(), &r.ask, 1),
        _ => message,
    };
    // Editing mode sends its own short prompt (chat_modes::editing_prompt, 2026-11-17):
    // no memory recall, no companion prompt, no earlier pictures, no MEMORY line.
    // Translate (2026-12-12) is lean in the same way (chat_modes::translate_prompt). In both,
    // what is sent is text to be worked on, not something said to the app: "remind me to call
    // the plumber" is corrected or translated, not put on the To-do list, and "what time is
    // it" is not answered from the clock. "Save that as a document" still works.
    let lean_editing = crate::chat_modes::is_lean(mode.as_deref());
    // The Quick window answers on its own: nothing about the person is recalled for it, as
    // nothing is remembered from it (Matt, 2026-12-08: "I think you might confuse quick
    // responses if you send a bunch of memories"; a personal question belongs in the main
    // window). Its thread is `quick-questions-<user>`; the searched answer it writes is the same.
    let no_recall = lean_editing || session_id.starts_with("quick-questions-");

    // Put the thread in History now, not after the reply: a thread whose first
    // answer was still streaming was invisible there (2026-09-14). HIPAA keeps no
    // history at all. Hands-free turns wait for the reply as before: the model may
    // judge the transcript a TV line (NO_QUERY), and such a turn must never open or
    // name a thread. A failure here must not cost the user the reply.
    if containment_mode.to_lowercase() != "hipaa" && !skip_containment.unwrap_or(false) && !hands_free {
        match sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            Ok(pool) => {
                if let Err(e) = crate::conversation_history::open_session(
                    &pool, &session_id, &user_id, &query, &forced_backend, &containment_mode,
                ).await {
                    eprintln!("[ConvHistory] ⚠️ Could not open thread {}: {}", &session_id.chars().take(8).collect::<String>(), e);
                }
            }
            Err(e) => eprintln!("[ConvHistory] ⚠️ DB pool error: {}", e),
        }
    }

    // "Save that as a document called X" (documents.rs, 2026-12-06): the app keeps the reply
    // before this message as a file and answers itself. No model call, no memory.
    if image_data.is_none() && !skip_containment.unwrap_or(false) {
        if let Some(title) = crate::documents::command(&query) {
            let last = conversation_history.as_ref().and_then(|h| h.iter().rev()
                .find(|t| t.role == "assistant" && !t.content.trim().is_empty() && !crate::documents::is_saved_note(&t.content))
                .map(|t| t.content.clone()));
            let text = match last {
                Some(reply) => match crate::documents::save(title.as_deref(), &reply) {
                    Ok(saved) => crate::documents::saved_note(&saved),
                    Err(e) => format!("Not saved: {}", e),
                },
                None => "Not saved: there is no reply in this conversation to save yet.".to_string(),
            };
            sink.token(&text);
            if containment_mode.to_lowercase() != "hipaa" {
                if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                    if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &text, "document", &containment_mode, !hands_free, if hands_free { "hands_free" } else { "typed" }).await {
                        eprintln!("[ConvHistory] ⚠️ Failed to log the save exchange: {}", e);
                    }
                }
            }
            return Ok(ReplyResponse {
                reply_text: text,
                picture_note: None,
                recalled_memories: None,
                model_backend: Some("document".to_string()),
                containment_mode: Some(containment_mode),
                schema: None,
                blocked: None,
                web_search_needed: None,
                web_search_query: None,
                original_query: None,
                pre_search_reply: None,
                kb_note: None,
                web_search_results: None,
            });
        }
    }

    // "Save that as a recipe", "show me the lentil soup recipe", "what recipes do I have"
    // (recipes.rs, 2026-12-09): the Kitchen kit's recipes are kept and read back by the app,
    // with no model call. Matt had asked for two recipes to be saved far down a thread; the
    // model said they were, and nothing was (KI-170). Here the sentence is written after the
    // row is, and when no reply reads like a recipe the app says so and saves nothing.
    if image_data.is_none() && !lean_editing && !skip_containment.unwrap_or(false) && crate::recipes::may_answer(&query) {
        if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            if crate::kits::is_enabled(&pool, "kitchen").await {
                let turns: Vec<(String, String)> = conversation_history.as_ref().map(|h| h.iter().map(|t| (t.role.clone(), t.content.clone())).collect()).unwrap_or_default();
                // HIPAA mode keeps no history: the turns the page holds are the thread then.
                let kept = if containment_mode.to_lowercase() == "hipaa" { None } else { Some(session_id.as_str()) };
                if let Some(text) = crate::recipes::answer(&pool, &user_id, kept, &turns, &query).await {
                    sink.event("kit-items-changed", serde_json::json!({ "kits": ["kitchen"] }));
                    sink.token(&text);
                    if containment_mode.to_lowercase() != "hipaa" {
                        if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &text, "kitchen", &containment_mode, !hands_free, if hands_free { "hands_free" } else { "typed" }).await {
                            eprintln!("[ConvHistory] ⚠️ Failed to log the kitchen exchange: {}", e);
                        }
                    }
                    pool.close().await;
                    return Ok(ReplyResponse { reply_text: text, picture_note: None, recalled_memories: None, model_backend: Some("kitchen".to_string()), containment_mode: Some(containment_mode), schema: None, blocked: None, web_search_needed: None, web_search_query: None, original_query: None, pre_search_reply: None, kb_note: None, web_search_results: None });
                }
            }
            pool.close().await;
        }
    }

    // "Remind me to call the plumber", "add call the plumber to my to-do list", "don't let
    // me forget to ..." (kits::todo_asked): the plainest ways of asking for a task are done
    // by the app, with no model call, so they are instant and the same every time (Matt,
    // 2026-12-07: "I don't have any problem with having the user begin with a command phrase
    // like add to the to-do list, if that makes it easier"). Anything said more loosely
    // still goes to the model with the kit's instructions.
    // "We finished the brisket": its leftovers are done (meals.rs, 2026-12-07), by the app.
    if image_data.is_none() && !lean_editing && !skip_containment.unwrap_or(false) {
        if let Some(dish) = crate::meals::finished_dish(&query) {
            if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                if crate::kits::is_enabled(&pool, "kitchen").await {
                    let meals = crate::meals::list(&pool, &user_id).await;
                    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
                    if let Some(m) = crate::meals::find_named(&meals, &dish).filter(|m| crate::meals::has_leftovers(m, &today)) {
                        let text = match crate::meals::set_until(&pool, m.id, None).await {
                            Ok(_) => { println!("[Kits] kitchen: leftovers finished by the app"); format!("Noted: the {} is finished.", m.name) }
                            Err(e) => { eprintln!("[Kits] kitchen: could not clear leftovers ({})", e); String::new() }
                        };
                        if !text.is_empty() {
                            sink.event("kit-items-changed", serde_json::json!({ "kits": ["kitchen"] }));
                            sink.token(&text);
                            if containment_mode.to_lowercase() != "hipaa" {
                                if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &text, "kitchen", &containment_mode, !hands_free, if hands_free { "hands_free" } else { "typed" }).await {
                                    eprintln!("[ConvHistory] ⚠️ Failed to log the kitchen exchange: {}", e);
                                }
                            }
                            pool.close().await;
                            return Ok(ReplyResponse { reply_text: text, picture_note: None, recalled_memories: None, model_backend: Some("kitchen".to_string()), containment_mode: Some(containment_mode), schema: None, blocked: None, web_search_needed: None, web_search_query: None, original_query: None, pre_search_reply: None, kb_note: None, web_search_results: None });
                        }
                    }
                }
                pool.close().await;
            }
        }
    }
    // "Add marinara to my kitchen", "I have brisket in the fridge": the kitchen's own lists, by
    // the app (KI-131, 2026-12-07; the model had put the marinara on the Grocery list).
    if image_data.is_none() && !lean_editing && !skip_containment.unwrap_or(false) {
        if let Some((list, things)) = crate::kits::kitchen_have(&query) {
            if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                if crate::kits::is_enabled(&pool, "kitchen").await {
                    // What is already in its place is said too, after what was added (KI-154).
                    let already = crate::kits::kitchen_already(&pool, list, &things).await;
                    let there = if already.is_empty() { String::new() } else { format!(" Already there: {}.", already.join(", ")) };
                    let text = match crate::kits::kitchen_add(&pool, list, &things).await {
                        Ok(added) if added.is_empty() && list == crate::kits::KITCHEN && !already.is_empty() => there.trim().to_string(),
                        Ok(added) if added.is_empty() => format!("{} already in your kitchen.", if things.len() == 1 { format!("{} is", things[0]) } else { "Those are".to_string() }),
                        // The freezer counts (freezer.rs, 2026-12-08): "In the freezer now: chili ×3, hamburger (1 lb) ×6."
                        // "I froze the rest of the chili": its leftovers in the fridge are finished too.
                        Ok(added) if list == crate::freezer::LIST => {
                            println!("[Kits] kitchen: {} put in the freezer by the app", added.len());
                            if crate::freezer::moved_from_fridge(&query) {
                                let meals = crate::meals::list(&pool, &user_id).await;
                                let today = chrono::Local::now().format("%Y-%m-%d").to_string();
                                for t in &things {
                                    if let Some(m) = crate::meals::find_named(&meals, t) {
                                        if crate::meals::has_leftovers(m, &today) {
                                            if let Err(e) = crate::meals::set_until(&pool, m.id, None).await { eprintln!("[Kits] kitchen: could not clear leftovers ({})", e); }
                                        }
                                        // What went in is the dish itself: the Kitchen does not ask whether making it used that up (KI-216).
                                        if let Err(e) = crate::meals::mark_frozen(&pool, m.id).await { eprintln!("[Kits] kitchen: could not note the dish as frozen ({})", e); }
                                    }
                                }
                            }
                            sink.event("kit-items-changed", serde_json::json!({ "kits": ["kitchen"] }));
                            format!("In the freezer now: {}.", added.join(", "))
                        }
                        // "To the kitchen": each thing where it is kept, "Noted: chicken thighs in your fridge." (KI-153).
                        Ok(added) if list == crate::kits::KITCHEN => { println!("[Kits] kitchen: {} thing(s) put where they are kept by the app", things.len()); format!("Noted: {}.{}", added.join(", "), there) }
                        Ok(added) => { println!("[Kits] kitchen: {} put in the {} by the app", added.len(), list); format!("Noted: {} in your {}.{}", added.join(", "), match list { "fridge" => "fridge", "spices" => "spice rack", _ => "cupboard" }, there) }
                        Err(e) => { eprintln!("[Kits] kitchen: could not add ({})", e); String::new() }
                    };
                    if !text.is_empty() {
                        // The Kitchen window shows the kit's answers as the page last loaded them: tell it
                        // they changed (KI-134, 2026-12-08: chicken went into the freezer and did not appear).
                        sink.event("kits-updated", serde_json::json!({}));
                        sink.token(&text);
                        if containment_mode.to_lowercase() != "hipaa" {
                            if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &text, "kitchen", &containment_mode, !hands_free, if hands_free { "hands_free" } else { "typed" }).await {
                                eprintln!("[ConvHistory] ⚠️ Failed to log the kitchen exchange: {}", e);
                            }
                        }
                        pool.close().await;
                        return Ok(ReplyResponse { reply_text: text, picture_note: None, recalled_memories: None, model_backend: Some("kitchen".to_string()), containment_mode: Some(containment_mode), schema: None, blocked: None, web_search_needed: None, web_search_query: None, original_query: None, pre_search_reply: None, kb_note: None, web_search_results: None });
                    }
                }
                pool.close().await;
            }
        }
    }
    // "I took a chili out of the freezer", "thawed a pound of hamburger": the freezer's count goes
    // down by the app (freezer.rs, 2026-12-08). A thing the freezer does not hold goes to the model.
    // The thing is found by its words, and when none or several fit the app says what the
    // freezer holds and asks which (2026-12-18): a model cannot change the count.
    if image_data.is_none() && !lean_editing && !skip_containment.unwrap_or(false) {
        if let Some((name, n)) = crate::freezer::took(&query) {
            if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                if crate::kits::is_enabled(&pool, "kitchen").await {
                    let text = match crate::freezer::take_said(&pool, &name, n).await {
                        Ok(crate::freezer::Taken::Took(had, left)) => { println!("[Kits] kitchen: freezer count changed by the app ({} left)", left); crate::freezer::took_text(&had, n, left) }
                        Ok(other) => { println!("[Kits] kitchen: nothing taken from the freezer, the app asks which"); crate::freezer::not_taken_text(&name, &other) }
                        Err(e) => { eprintln!("[Kits] kitchen: could not change the freezer ({})", e); String::new() }
                    };
                    if !text.is_empty() {
                        sink.event("kits-updated", serde_json::json!({}));
                        sink.token(&text);
                        if containment_mode.to_lowercase() != "hipaa" {
                            if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &text, "kitchen", &containment_mode, !hands_free, if hands_free { "hands_free" } else { "typed" }).await {
                                eprintln!("[ConvHistory] ⚠️ Failed to log the kitchen exchange: {}", e);
                            }
                        }
                        pool.close().await;
                        return Ok(ReplyResponse { reply_text: text, picture_note: None, recalled_memories: None, model_backend: Some("kitchen".to_string()), containment_mode: Some(containment_mode), schema: None, blocked: None, web_search_needed: None, web_search_query: None, original_query: None, pre_search_reply: None, kb_note: None, web_search_results: None });
                    }
                }
                pool.close().await;
            }
        }
        // "We're out of chili": whatever else happens to the message (the Grocery kit puts it on
        // the list), the freezer no longer holds it.
        // Not what is only running low ("we're running out of chili": some is left).
        let low = crate::kits::low_on(&query);
        let outs: Vec<String> = crate::kits::out_of(&query).into_iter().filter(|t| !low.contains(t)).collect();
        if !outs.is_empty() {
            if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                if crate::kits::is_enabled(&pool, "kitchen").await {
                    for t in &outs {
                        match crate::freezer::take(&pool, t, None).await {
                            Ok(Some(_)) => { println!("[Kits] kitchen: out of a thing, so out of the freezer too"); sink.event("kits-updated", serde_json::json!({})); }
                            Ok(None) => {}
                            Err(e) => eprintln!("[Kits] kitchen: could not change the freezer ({})", e),
                        }
                    }
                }
                pool.close().await;
            }
        }
    }
    // "It was 600, not 1200", "change the turkey sandwich to 400 calories": the calories of an
    // entry already in the food log are put right by the app (diet::kcal_fix, KI-143, Matt,
    // 2026-12-08). Left to the model, the correction was written as a second `log` line and the
    // day's count went up by the corrected number.
    if image_data.is_none() && !lean_editing && !skip_containment.unwrap_or(false) {
        if let Some(fix) = crate::diet::kcal_fix(&query) {
            if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                if crate::kits::is_enabled(&pool, "diet").await {
                    let text = match crate::diet::apply_kcal_fix(&pool, &user_id, &fix).await {
                        Ok(Some((e, was))) => {
                            println!("[Kits] diet: calories of an entry put right by the app");
                            let goals = crate::diet::goals_from(&crate::kits::answers(&pool, "diet").await);
                            let today = crate::diet::today().format("%Y-%m-%d").to_string();
                            let day_entries = crate::diet::entries(&pool, &user_id, &e.day, &e.day).await;
                            crate::diet::kcal_fix_text(&e, was, &crate::diet::total(&day_entries), &goals, &today, hands_free)
                        }
                        // Said outright as a correction, and nothing in the log fits: say so, and log nothing.
                        Ok(None) if fix.outright => { println!("[Kits] diet: a correction named nothing in the log"); crate::diet::kcal_fix_missed(&fix) }
                        Ok(None) => String::new(),
                        Err(e) => { eprintln!("[Kits] diet: could not change the entry ({})", e); String::new() }
                    };
                    if !text.is_empty() {
                        sink.event("kit-items-changed", serde_json::json!({ "kits": ["diet"] }));
                        sink.token(&text);
                        if containment_mode.to_lowercase() != "hipaa" {
                            if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &text, "diet", &containment_mode, !hands_free, if hands_free { "hands_free" } else { "typed" }).await {
                                eprintln!("[ConvHistory] ⚠️ Failed to log the diet exchange: {}", e);
                            }
                        }
                        pool.close().await;
                        return Ok(ReplyResponse { reply_text: text, picture_note: None, recalled_memories: None, model_backend: Some("diet".to_string()), containment_mode: Some(containment_mode), schema: None, blocked: None, web_search_needed: None, web_search_query: None, original_query: None, pre_search_reply: None, kb_note: None, web_search_results: None });
                    }
                }
                pool.close().await;
            }
        }
    }
    let plain_task = if image_data.is_none() && !lean_editing && !skip_containment.unwrap_or(false) { crate::kits::todo_asked(&query) } else { None };
    if let Some(task) = plain_task {
        if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            // "Remind me to get bread" with the Grocery kit on: the app puts bread on the Grocery
            // list itself (KI-129, 2026-12-07; until then the model chose, and chose the To-do list).
            let shopping = crate::kits::shopping_item(&task);
            if let (Some(thing), true) = (shopping.clone(), crate::kits::is_enabled(&pool, "grocery").await) {
                if let Some(g) = crate::kits::get("grocery") {
                    let text = match crate::kits::add_grocery(&pool, &user_id, g, &thing, None, None, None, Some(query.as_str()), true).await {
                        Ok(_) => { println!("[Kits] grocery: asked for as a task, added by the app: {}", thing); crate::kits::added_to(&thing, "grocery list") }
                        Err(e) => { eprintln!("[Kits] grocery: could not add {} ({})", thing, e); String::new() }
                    };
                    if !text.is_empty() {
                        sink.token(&text);
                        if containment_mode.to_lowercase() != "hipaa" {
                            if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &text, "grocery", &containment_mode, !hands_free, if hands_free { "hands_free" } else { "typed" }).await {
                                eprintln!("[ConvHistory] ⚠️ Failed to log the grocery exchange: {}", e);
                            }
                        }
                        pool.close().await;
                        return Ok(ReplyResponse { reply_text: text, picture_note: None, recalled_memories: None, model_backend: Some("grocery".to_string()), containment_mode: Some(containment_mode), schema: None, blocked: None, web_search_needed: None, web_search_query: None, original_query: None, pre_search_reply: None, kb_note: None, web_search_results: None });
                    }
                }
            }
            let shopping = shopping.is_some() && crate::kits::is_enabled(&pool, "grocery").await;
            if !shopping && crate::kits::is_enabled(&pool, "todo").await {
                let kit = crate::kits::get("todo").expect("the To-do kit is shipped");
                let text = match crate::kits::add_task(&pool, &user_id, kit, &task, &[], Some(&query)).await {
                    Ok(added) => {
                        let mut text = crate::kits::added_to(&added.name, "to-do list");
                        if let Some(note) = crate::kits::reminder_note(&added.reminder().into_iter().collect::<Vec<_>>()) { text.push(' '); text.push_str(&note); }
                        // "Every month on the 1st at 9": a way of repeating the app does not do (todo.rs).
                        if added.not_repeated { if let Some(note) = crate::kits::no_repeat_note(&[added.name.clone()]) { text.push(' '); text.push_str(&note); } }
                        crate::todo::push_reminders(&pool).await;
                        println!("[Kits] todo: asked for in plain words, added by the app: {}{}", added.name, if added.every.is_some() { " (repeating)" } else { "" });
                        text
                    }
                    Err(e) => { eprintln!("[Kits] todo: could not add the task asked for in plain words ({}); the model is asked", e); String::new() }
                };
                if text.is_empty() { pool.close().await; } else {
                sink.token(&text);
                if containment_mode.to_lowercase() != "hipaa" {
                    if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &text, "todo", &containment_mode, !hands_free, if hands_free { "hands_free" } else { "typed" }).await {
                        eprintln!("[ConvHistory] ⚠️ Failed to log the to-do exchange: {}", e);
                    }
                }
                pool.close().await;
                return Ok(ReplyResponse {
                    reply_text: text,
                    picture_note: None,
                    recalled_memories: None,
                    model_backend: Some("todo".to_string()),
                    containment_mode: Some(containment_mode),
                    schema: None,
                    blocked: None,
                    web_search_needed: None,
                    web_search_query: None,
                    original_query: None,
                    pre_search_reply: None,
                    kb_note: None,
                    web_search_results: None,
                });
                }
            }
            pool.close().await;
        }
    }

    // "What's on my to-do list?" (kits.rs, 2026-12-06): the app reads the list itself. No model
    // call: the phone's model, asked, read back a task from the kit's own example that was
    // not on the list.
    if image_data.is_none() && !lean_editing && !skip_containment.unwrap_or(false) && crate::kits::asks_about_todo(&query) {
        if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            if crate::kits::is_enabled(&pool, "todo").await {
                let text = crate::kits::todo_reading(&crate::kits::list_items(&pool, &user_id, "todo").await);
                println!("[Kits] todo: a question about the list, answered by the app");
                sink.token(&text);
                if containment_mode.to_lowercase() != "hipaa" {
                    if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &text, "todo", &containment_mode, !hands_free, if hands_free { "hands_free" } else { "typed" }).await {
                        eprintln!("[ConvHistory] ⚠️ Failed to log the to-do exchange: {}", e);
                    }
                }
                pool.close().await;
                return Ok(ReplyResponse {
                    reply_text: text,
                    picture_note: None,
                    recalled_memories: None,
                    model_backend: Some("todo".to_string()),
                    containment_mode: Some(containment_mode),
                    schema: None,
                    blocked: None,
                    web_search_needed: None,
                    web_search_query: None,
                    original_query: None,
                    pre_search_reply: None,
                    kb_note: None,
                    web_search_results: None,
                });
            }
            pool.close().await;
        }
    }

    // "What's on my grocery list?" with a model on the device (kits.rs, 2026-12-09): the app
    // reads the list itself, as it does for the To-do list. The phone's model, asked, wrote the
    // kit's own example lines or read the example's items out as if they were on the list. A
    // cloud model reads the list right and is still asked.
    if image_data.is_none() && !lean_editing && !skip_containment.unwrap_or(false) && is_local_backend(&forced_backend) && crate::kits::asks_about_grocery(&query) {
        if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            if crate::kits::is_enabled(&pool, "grocery").await {
                let text = crate::kits::grocery_reading(&crate::kits::list_items(&pool, &user_id, "grocery").await);
                println!("[Kits] grocery: a question for the whole list with a model on the device, answered by the app");
                sink.token(&text);
                if containment_mode.to_lowercase() != "hipaa" {
                    if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &text, "grocery", &containment_mode, !hands_free, if hands_free { "hands_free" } else { "typed" }).await {
                        eprintln!("[ConvHistory] ⚠️ Failed to log the grocery exchange: {}", e);
                    }
                }
                pool.close().await;
                return Ok(ReplyResponse {
                    reply_text: text,
                    picture_note: None,
                    recalled_memories: None,
                    model_backend: Some("grocery".to_string()),
                    containment_mode: Some(containment_mode),
                    schema: None,
                    blocked: None,
                    web_search_needed: None,
                    web_search_query: None,
                    original_query: None,
                    pre_search_reply: None,
                    kb_note: None,
                    web_search_results: None,
                });
            }
            pool.close().await;
        }
    }

    // "Something else" after a dinner suggestion, with a model on the device (dinner_ideas.rs,
    // 2026-12-17; tester Mike got the same dinner each time, and Matt: "ask it to generate 3
    // recipes as possibilities, and if the same one pops up, block that one and select
    // another"). The model was asked for three dinners at the first request (further down) and
    // the app kept those it did not show. The next request is answered from them here, with no
    // model call, and never with a dinner this conversation already suggested. When none is
    // kept the message goes on to the model, which is asked for a new list. A new question
    // what to make starts over.
    if crate::dinner_ideas::asks_what_to_make(&query) { crate::dinner_ideas::forget(&session_id); }
    if image_data.is_none() && !lean_editing && !skip_containment.unwrap_or(false) && is_local_backend(&forced_backend)
        && crate::dinner_ideas::bare_request(&query) && crate::dinner_ideas::kept_count(&session_id) > 0 {
        let turns: Vec<(String, String)> = conversation_history.as_ref().map(|h| h.iter().map(|t| (t.role.clone(), t.content.clone())).collect()).unwrap_or_default();
        if let Some(suggested) = crate::dinner_ideas::suggested_so_far(&query, &turns) {
            if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                let kitchen_on = crate::kits::is_enabled(&pool, "kitchen").await;
                if let Some(text) = if kitchen_on { crate::dinner_ideas::next_kept(&session_id, &suggested) } else { None } {
                    println!("[Kits] kitchen: another dinner from the ones kept, no model call ({} more kept)", crate::dinner_ideas::kept_count(&session_id));
                    sink.token(&text);
                    if containment_mode.to_lowercase() != "hipaa" {
                        if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &text, "kitchen", &containment_mode, !hands_free, if hands_free { "hands_free" } else { "typed" }).await {
                            eprintln!("[ConvHistory] ⚠️ Failed to log the kitchen exchange: {}", e);
                        }
                    }
                    pool.close().await;
                    return Ok(ReplyResponse {
                        reply_text: text,
                        picture_note: None,
                        recalled_memories: None,
                        model_backend: Some("kitchen".to_string()),
                        containment_mode: Some(containment_mode),
                        schema: None,
                        blocked: None,
                        web_search_needed: None,
                        web_search_query: None,
                        original_query: None,
                        pre_search_reply: None,
                        kb_note: None,
                        web_search_results: None,
                    });
                }
                pool.close().await;
            }
        }
    }

    // "What time is it?", "What's the date?" (clock.rs, 2026-12-09, after KI-160): the app
    // reads the device's clock itself. No model call, so the answer is instant and cannot be
    // a minute the model copied from an earlier answer in the thread.
    if image_data.is_none() && !lean_editing && explicit_remember(&query).is_none() && !skip_containment.unwrap_or(false) {
        if let Some(ask) = crate::clock::asked(&query) {
            let text = crate::clock::answer(ask, chrono::Local::now().naive_local(), hands_free);
            println!("[Clock] answered by the app ({:?}{})", ask, if hands_free { ", spoken" } else { "" });
            sink.token(&text);
            if containment_mode.to_lowercase() != "hipaa" {
                if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                    if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &text, "clock", &containment_mode, !hands_free, if hands_free { "hands_free" } else { "typed" }).await {
                        eprintln!("[ConvHistory] ⚠️ Failed to log the clock exchange: {}", e);
                    }
                    pool.close().await;
                }
            }
            return Ok(ReplyResponse {
                reply_text: text,
                picture_note: None,
                recalled_memories: None,
                model_backend: Some("clock".to_string()),
                containment_mode: Some(containment_mode),
                schema: None,
                blocked: None,
                web_search_needed: None,
                web_search_query: None,
                original_query: None,
                pre_search_reply: None,
                kb_note: None,
                web_search_results: None,
            });
        }
    }

    // Weather (2026-10-25, Matt): a weather question is answered from Open-Meteo here,
    // before containment and before any model call. If the lookup fails (offline,
    // unknown place) the question goes on to the model as usual.
    if image_data.is_none() && explicit_remember(&query).is_none() && !skip_containment.unwrap_or(false) {
        if let Some(ask) = crate::weather::detect(&query) {
            match crate::weather::answer(&ask, &user_id).await {
                Ok(text) => {
                    // The place is the person's own (often their home): the line says only whether
                    // one was named, so neither the log nor a problem report carries it (2026-12-16).
                    println!("[Weather] answered from Open-Meteo ({:?}, place {})", ask.when, if ask.place.is_some() { "named" } else { "not named" });
                    sink.token(&text);
                    if containment_mode.to_lowercase() != "hipaa" {
                        if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                            if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &text, "weather", &containment_mode, !hands_free, if hands_free { "hands_free" } else { "typed" }).await {
                                eprintln!("[ConvHistory] ⚠️ Failed to log weather exchange: {}", e);
                            }
                        }
                    }
                    return Ok(ReplyResponse {
                        reply_text: text,
                        picture_note: None,
                        recalled_memories: None,
                        model_backend: Some("weather".to_string()),
                        containment_mode: Some(containment_mode),
                        schema: None,
                        blocked: None,
                        web_search_needed: None,
                        web_search_query: None,
                        original_query: None,
                        pre_search_reply: None,
                        kb_note: None,
                        web_search_results: None,
                    });
                }
                Err(e) => println!("[Weather] {} — asking the model instead", e),
            }
        }
    }

    // Words heard after the wake word, with a model on the device to answer them (KI-166,
    // 2026-12-09). That model cannot judge whether such words are for it: given the note
    // that asks for the verdict it stayed silent on 34 of 37 things that deserved an answer,
    // and asked only to answer it answered 20 of 21. So here the app decides, by the shape
    // of the words (voice_prefs::reads_as_asked) and by whether a kit that is on acts on
    // them as they stand (kits::heard_statement), and the model gets the words alone, as
    // if typed (voice_prefs::for_device says why no note goes with them). Everything the
    // app answers itself has returned above. Tested for a local model first: a cloud
    // model keeps the whole note and makes the judgement itself.
    // Matt, 2026-12-09: "it's more important to preserve the ability to ask a question than
    // the integrity of a conversation": a remark that follows on from a reply is not answered.
    let message = if hands_free && image_data.is_none() && is_local_backend(&forced_backend) {
        let on: Vec<String> = match sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            Ok(pool) => { let ids = crate::kits::enabled_kits(&pool).await.iter().map(|k| k.id.clone()).collect(); pool.close().await; ids }
            Err(_) => Vec::new(),
        };
        let on: Vec<&str> = on.iter().map(|s| s.as_str()).collect();
        if !crate::voice_prefs::device_answers(&query, crate::kits::heard_statement(&query, &on)) {
            println!("[HandsFree] a model on the device: not a question, a request or a kit's sentence; silent, no model call");
            return Ok(ReplyResponse {
                reply_text: crate::voice_prefs::NO_QUERY.to_string(),
                picture_note: None,
                recalled_memories: None,
                model_backend: Some(forced_backend),
                containment_mode: Some(containment_mode),
                schema: None,
                blocked: None,
                web_search_needed: None,
                web_search_query: None,
                original_query: None,
                pre_search_reply: None,
                kb_note: None,
                web_search_results: None,
            });
        }
        crate::voice_prefs::for_device(&message)
    } else { message };

    // STEP 1: Safety check via containment layer (skip for internal operations like web search synthesis)
    let mut warning_prefix: Option<String> = None;

    if !skip_containment.unwrap_or(false) {
        let step_start = std::time::Instant::now();

        // Child mode: Use OpenAI Moderation API for safety check
        if containment_mode.to_lowercase() == "child" {
            println!("[RUST] 🧒 Child mode - checking with OpenAI Moderation API...");
            let layer = crate::containment::ContainmentLayer::new(&containment_mode)?;

            match layer.check_openai_moderation(&query).await {
                Ok(Some(block_message)) => {
                    // Content blocked by OpenAI moderation
                    println!("[RUST] 🛑 Content BLOCKED by OpenAI Moderation");
                    println!("[⏱️ PERF] OpenAI moderation check: {:.3}s", step_start.elapsed().as_secs_f32());
                    return Ok(ReplyResponse {
                        reply_text: block_message,
                        picture_note: None,
                        recalled_memories: None,
                        model_backend: Some(forced_backend),
                        containment_mode: Some(containment_mode),
                        schema: None,
                        blocked: Some(true),
                        web_search_needed: None,
                        web_search_query: None,
                        original_query: None,
                        pre_search_reply: None,
                        kb_note: None,
                        web_search_results: None,
                    });
                }
                Ok(None) => {
                    // Content passed OpenAI moderation
                    println!("[RUST] ✅ Content passed OpenAI Moderation - proceeding with normal flow");
                }
                Err(e) => {
                    // API error - block for safety in Child mode
                    println!("[RUST] ❌ OpenAI Moderation API error: {}", e);
                    return Ok(ReplyResponse {
                        reply_text: format!(
                            "I'm having trouble checking if this is safe for Child Mode. Please try again later.\n\nError: {}",
                            e
                        ),
                        picture_note: None,
                        recalled_memories: None,
                        model_backend: Some(forced_backend),
                        containment_mode: Some(containment_mode),
                        schema: None,
                        blocked: Some(true),
                        web_search_needed: None,
                        web_search_query: None,
                        original_query: None,
                        pre_search_reply: None,
                        kb_note: None,
                        web_search_results: None,
                    });
                }
            }
            println!("[⏱️ PERF] OpenAI moderation check: {:.3}s", step_start.elapsed().as_secs_f32());
        } else {
            // Non-child modes: Use standard containment check
            let safety_check = crate::commands::safety::check_containment(query.clone(), containment_mode.clone()).await;
            println!("[⏱️ PERF] Safety check: {:.3}s", step_start.elapsed().as_secs_f32());

            match safety_check {
                Ok(Some(message)) => {
                    // Check if this is a warning (Sovereign mode) or a block
                    if message.starts_with("[WARN_ALLOW]") {
                        // Sovereign mode: Extract warning, continue with LLM
                        println!("[RUST] ⚠️ Sovereign mode warning - will prepend to LLM response");
                        warning_prefix = Some(message.trim_start_matches("[WARN_ALLOW]").trim().to_string());
                    } else {
                        // Hard block (Guardian, HIPAA)
                        println!("[RUST] 🛑 Content BLOCKED by containment layer");
                        return Ok(ReplyResponse {
                            reply_text: message,
                            picture_note: None,
                            recalled_memories: None,
                            model_backend: Some(forced_backend),
                            containment_mode: Some(containment_mode),
                            schema: None,
                            blocked: Some(true),
                            web_search_needed: None,
                            web_search_query: None,
                            original_query: None,
                            pre_search_reply: None,
                        kb_note: None,
                        web_search_results: None,
                        });
                    }
                }
                Ok(None) => {
                    // Content passed safety check
                }
                Err(e) => {
                    println!("[RUST] ⚠️ Safety check failed: {}", e);
                    // Continue anyway - don't block on safety check errors
                }
            }
        }
    }

    // STEP 2: Recall memories using entity-based + semantic hybrid search
    // (Contradiction check moved to async background task after memory storage)
    // (Web search detection moved to main LLM response parsing)
    let step_start = std::time::Instant::now();

    // Extract entities from user's message using BERT NER
    let query_text = query.clone();
    let extracted_entities = tokio::task::spawn_blocking(move || {
        let enhancer = crate::nlp_enhancer::NLPEnhancer::new();
        enhancer.extract_entities(&query_text)
    })
    .await
    .map_err(|e| format!("Failed to run entity extraction: {}", e))?;

    // Convert Entity objects to strings (just the word values, lowercased for comparison)
    let all_entities: Vec<String> = extracted_entities
        .into_iter()
        .map(|e| e.word.to_lowercase())  // IMPORTANT: Lowercase to match SQL's LOWER(elem->>'word')
        .collect();

    // Filter out stop words to improve entity matching quality
    // Stop words dilute the entity overlap score in hybrid search
    let stop_words: std::collections::HashSet<&str> = vec![
        "i", "me", "my", "myself", "we", "our", "ours", "ourselves", "you", "your", "yours",
        "yourself", "yourselves", "he", "him", "his", "himself", "she", "her", "hers", "herself",
        "it", "its", "itself", "they", "them", "their", "theirs", "themselves",
        "what", "which", "who", "whom", "this", "that", "these", "those",
        "am", "is", "are", "was", "were", "be", "been", "being", "have", "has", "had", "having",
        "do", "does", "did", "doing", "a", "an", "the", "and", "but", "if", "or", "because", "as",
        "until", "while", "of", "at", "by", "for", "with", "about", "against", "between", "into",
        "through", "during", "before", "after", "above", "below", "to", "from", "up", "down", "in",
        "out", "on", "off", "over", "under", "again", "further", "then", "once",
        "here", "there", "when", "where", "why", "how", "all", "both", "each", "few", "more", "most",
        "other", "some", "such", "no", "nor", "not", "only", "own", "same", "so", "than", "too",
        "very", "s", "t", "can", "will", "just", "don", "should", "now",
        ".", ",", "!", "?", ";", ":", "-", "'", "\"",
        // Add common words that aren't meaningful as entities
        "never", "always", "anything", "something", "nothing", "everything",
        // Contractions the fallback extractor let through as names ("i'm", 2026-11-12)
        "i'm", "i've", "i'd", "i'll", "it's", "that's", "there's", "what's", "let's", "don't", "can't",
        "didn't", "won't", "isn't", "wasn't", "you're", "we're", "they're", "im", "ive", "dont",
    ].into_iter().collect();

    let query_entities: Vec<String> = all_entities
        .into_iter()
        .filter(|e| !stop_words.contains(e.as_str()) && e.len() > 1)  // Keep entities longer than 1 char
        .collect();

    println!("[RUST] ✅ Extracted {} meaningful entities from query: {:?}",
        query_entities.len(),
        query_entities.iter().take(10).collect::<Vec<_>>());

    // Connect to database
    let db_url = crate::db::get_db_url();

    let db_pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;
    println!("[⏱️ PERF] Database connection: {:.3}s", step_start.elapsed().as_secs_f32());

    // Generate embedding for hybrid search. Editing mode recalls nothing, so it does not
    // embed either: the whole-message and per-part embeddings cost two to three seconds
    // on the phone and were thrown away (code review, 2026-11-26).
    let step_start = std::time::Instant::now();
    let query_embeddings: Vec<Vec<f32>> = if no_recall { Vec::new() } else {
        let query_text_for_embedding = query.clone();
        let query_embedding = tokio::task::spawn_blocking(move || {
            crate::llm::local_embeddings::generate_local_embedding(&query_text_for_embedding)
        })
        .await
        .map_err(|e| format!("Failed to run embedding task: {}", e))?
        .map_err(|e| format!("Failed to generate embedding: {}", e))?;
        // The kits' routing compares this same vector with its sentences; it does not compute it again.
        crate::kits::remember_vector(&query, &query_embedding);
        embed_with_parts(query_embedding, &query).await
    };

    // HYBRID SEARCH: Use hybrid_search for weighted entity + semantic scoring
    // Search limit matches build_memory_context caps: API gets more headroom, local stays lean
    // The web-search answer pass carries the fetched pages; for a local model it does not
    // also carry recalled memories (18 were recalled for "the weather in Morocco" and read
    // at 20 tokens/s on a warm phone, 2026-10-22).
    let search_pass = message.starts_with("Answer the user's question using the web search results");
    // Cloud: 30 (was 15 until 2026-10-28). The bench's short no-name questions ranked their
    // memory 16th and 29th; a memory line is 60-100 tokens, so 30 is ~1,500 tokens more.
    let memory_search_limit = if search_pass && !ConversationEngine::is_api_model(&forced_backend) { 0 } else { if ConversationEngine::is_api_model(&forced_backend) { 30 } else { 10 } };

    // Smart namespace filtering: search ONLY system memories if query is about Zynkbot
    let is_zynkbot_query = crate::is_query_about_zynkbot(&query);
    let (search_user_id, namespace_filter) = if is_zynkbot_query {
        ("system", Some("_zynkbot"))  // Search system user's memories in _zynkbot namespace
    } else {
        (user_id.as_str(), None)  // Search user's memories, filter system memories manually below
    };

    let query_hints = crate::memory::query_hints(&query);
    println!("[RUST] Query hints: namespaces {:?}, words {:?}", query_hints.namespaces, query_hints.words);
    let recalled_memories = if no_recall {
        println!("[Mode] {}: no memory recall", if crate::chat_modes::is_translate(mode.as_deref()) { "translate" } else if lean_editing { "editing" } else { "quick question" });
        Vec::new()
    } else {
        crate::memory::hybrid_search_multi(
            &db_pool,
            &query_embeddings,
            query_entities.clone(),  // Clone so we can use it again for entity search
            &query_hints,
            Some(search_user_id),
            None,  // Don't filter by session - search ALL memories across all sessions!
            namespace_filter,  // Search system namespace if Zynkbot query, else all namespaces
            memory_search_limit,
        )
        .await
        .map_err(|e| format!("Memory search failed: {}", e))?
    };

    // Filter out system memories for non-Zynkbot queries
    let recalled_memories: Vec<crate::memory::Memory> = if is_zynkbot_query {
        recalled_memories  // Keep all (should only be system memories anyway)
    } else {
        recalled_memories.into_iter()
            .filter(|m| m.namespace != "_zynkbot")
            // Food log entries are not recalled as memories: there are several a day, and the
            // Diet block carries the day and the week when the snap-in is on (2026-12-06).
            .filter(|m| crate::kits::shown_as_memory(&m.namespace, m.source_type.as_deref()))
            .collect()
    };

    // ONE-HOP GRAPH TRAVERSAL: For each recalled memory, pull in all directly
    // linked memories regardless of relation type (related, contradicts, updates,
    // resolves), skipping memories a newer one has replaced. Links are sorted by confidence so the
    // strongest associations are included first. Capped at 8 hop-memories total to
    // bound prompt size; build_memory_context enforces the final per-model limit.
    const MAX_HOP_MEMORIES: usize = 8;
    let mut linked_memories: Vec<crate::memory::Memory> = Vec::new();
    if !is_zynkbot_query {
        let already_included_ids: std::collections::HashSet<i32> = recalled_memories.iter()
            .map(|m| m.id)
            .collect();
        let mut already_included_content: std::collections::HashSet<String> = recalled_memories.iter()
            .map(|m| m.content.clone())
            .collect();

        'outer: for mem in &recalled_memories {
            if let Ok(mut links) = crate::memory::get_memory_links(&db_pool, mem.id).await {
                // Strongest links first so the cap preserves the most meaningful ones
                links.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal));
                for link in links {
                    if linked_memories.len() >= MAX_HOP_MEMORIES {
                        break 'outer;
                    }
                    let linked_id = if link.source_memory_id == mem.id {
                        link.target_memory_id
                    } else {
                        link.source_memory_id
                    };
                    if already_included_ids.contains(&linked_id)
                        || linked_memories.iter().any(|m| m.id == linked_id)
                    {
                        continue;
                    }
                    if let Ok(Some(linked_mem)) = crate::memory::get_memory(&db_pool, linked_id).await {
                        if matches!(linked_mem.temporal_status.as_deref(), Some("superseded") | Some("completed")) {
                            continue;
                        }
                        if already_included_content.contains(&linked_mem.content) {
                            continue;
                        }
                        println!("[RUST] 🔗 Graph traversal: memory #{} → linked #{} ({:?}) via '{}' (conf {:.2})",
                            mem.id, linked_id, linked_mem.title, link.relation_type, link.confidence);
                        already_included_content.insert(linked_mem.content.clone());
                        linked_memories.push(linked_mem);
                    }
                }
            }
        }

        if !linked_memories.is_empty() {
            println!("[RUST] ✅ Graph traversal added {} linked memories", linked_memories.len());
        }
    }

    let total_memories = recalled_memories.len() + linked_memories.len();
    println!("[RUST] ✅ Found {} relevant memories ({} hybrid search + {} linked)",
             total_memories, recalled_memories.len(), linked_memories.len());
    println!("[⏱️ PERF] Vector search: {:.3}s", step_start.elapsed().as_secs_f32());

    // Prepare similar memories for relationship classification (reuse the same memories we found!)
    // Format: Vec<(id, content, title, similarity)>
    let _similar_memories_for_relationships: Vec<(i32, String, Option<String>, f32)> = recalled_memories
        .iter()
        .map(|m| (m.id, m.content.clone(), m.title.clone(), m.similarity.unwrap_or(0.0) as f32))
        .collect();

    // Determine if this is an API model (for adaptive context limits)
    let is_api_model = ConversationEngine::is_api_model(&forced_backend);

    // STEP 3: Knowledge Base RAG search (opt-in via UI button)
    // Only searches when user clicks "Search Knowledge Base" button
    let kb_enabled = kb_enabled.unwrap_or(false);
    let mut kb_context = String::new();
    // What the search actually found. Drives the prompt wording (kb_prompt.rs),
    // the note shown in the chat, and whether memory extraction runs: an answer
    // given when the KB had no real match is not allowed to become a stored fact.
    let mut kb_grounded = true;
    let mut kb_note: Option<String> = None;

    if kb_enabled {
        let kb_start = std::time::Instant::now();

        // EXPLICIT KB SEARCH (user clicked KB button)
        // - 10 chunks (comprehensive coverage)
        // - 15% threshold (cast wide net - user knows what they're looking for)
        // - below the threshold, the 5 best chunks are still shown but labelled weak
        // On-device model (2026-10-22): four chunks, not ten. Ten chunks were 5,649
        // characters, and with the rest of the prompt that was 4,212 tokens in a 4K
        // window: "Prompt too long" instead of an answer.
        let on_device = is_local_backend(&forced_backend);
        let kb_chunk_limit = if on_device { 4 } else { 10 };
        let kb_similarity_threshold = 0.15;
        let kb_weak_limit = if on_device { 2 } else { 5 };

        println!(
            "[KB RAG] 🔍 EXPLICIT KB SEARCH ({} chunks, {:.0}% threshold)",
            kb_chunk_limit,
            kb_similarity_threshold * 100.0
        );

        // Explicit KB search: exclude system docs - user wants THEIR documents only
        match crate::kb_rag::search_kb_chunks(&db_pool, &user_id, &query, kb_chunk_limit, false).await {
            Ok(kb_results) => {
                let built = crate::kb_prompt::build(&kb_results, kb_similarity_threshold, kb_weak_limit);
                println!(
                    "[KB RAG] outcome {:?}: {} chunks returned (best: {:.1}%)",
                    built.outcome,
                    kb_results.len(),
                    kb_results.first().map(|r| r.similarity_score * 100.0).unwrap_or(0.0)
                );
                kb_grounded = built.grounded();
                kb_note = built.note;
                kb_context = built.context;
            }
            Err(e) => {
                eprintln!("[KB RAG] ⚠️ Knowledge base search failed: {}", e);
                // Continue without KB context - don't fail the entire request
            }
        }

        println!("[⏱️ PERF] KB RAG search: {:.3}s", kb_start.elapsed().as_secs_f32());
    }

    // Look up the user's display name from their first onboarding memory so the
    // LLM can address them by name and use the name in MEMORY_EXTRACT lines.
    let user_display_name = crate::memory::get_user_display_name(&db_pool, &user_id).await;

    // A question about Zynkbot itself: consult the built-in user guides, indexed under the
    // `_system` knowledge-base user, the way the KB button consults the user's own
    // documents (Matt, 2026-10-26). Not when the KB button is on, which asks for the
    // user's documents. Fewer passages on the phone, where the prompt is tight.
    // Runs here, before the pool closes: until 2026-10-27 it ran after the close and
    // every guide search failed with "attempted to acquire a connection on a closed pool".
    // Never for Fix the text or Translate (2026-12-19): there the message is text to work
    // on, not a question. Matt sent a message he had dictated, which mentioned Zynkbot,
    // through Fix the text, and five passages of the Models guide went to the editor with it
    // (1,800 tokens in, where the next one took 195).
    let mut guide_block: Option<String> = None;
    if is_zynkbot_query && !kb_enabled && !lean_editing {
        let guide_limit = if is_api_model { 5 } else { 3 };
        match crate::kb_rag::search_kb_chunks(&db_pool, "_system", &query, guide_limit, false).await {
            Ok(hits) => match crate::kb_prompt::build_guides(&hits, 0.30, guide_limit) {
                Some(block) => {
                    println!("[System KB] {} guide passages added for a Zynkbot question (best {:.0}%)",
                        hits.iter().filter(|h| h.similarity_score > 0.30).count().min(guide_limit),
                        hits.first().map(|h| h.similarity_score * 100.0).unwrap_or(0.0));
                    guide_block = Some(block);
                }
                None => println!("[System KB] no guide passage matched the Zynkbot question (best {:.0}%)",
                    hits.first().map(|h| h.similarity_score * 100.0).unwrap_or(0.0)),
            },
            Err(e) => eprintln!("[System KB] guide search failed (non-fatal): {}", e),
        }
    }

    // The kits that are on: their instructions, answers and current items (kits.rs).
    // Only the kits this message could be for (kits::route_kits, 2026-12-07); the person's
    // two messages before it count too, so a follow-up stays with its kit.
    let earlier_said: Vec<String> = conversation_history.as_ref().map(|h| h.iter().filter(|t| t.role == "user").map(|t| t.content.clone()).collect()).unwrap_or_default();
    // A cloud model also gets a saved recipe whole and the way to hand over recipes to keep (recipes.rs).
    // A model on the device gets one kit at most (kits.rs "one kit for a model on the device";
    // Matt, 2026-12-18): when more than one fits, that model is asked which, in a short
    // question read apart from the conversation, and the kit it names goes alone.
    // `kit_routed`: every kit that fitted, sent or not. The app's own checks after the reply
    // go by these, so a thing the app does itself ("we're out of eggs", "remind me to ...")
    // does not hang on which kit the model was given.
    let mut kit_routed: Vec<String> = Vec::new();
    // Held from the question to the reply, so no background call takes the model between them.
    let mut kit_guard: Option<crate::llm::local_models::ForegroundGuard> = None;
    let kit_block = if lean_editing { None } else {
        match crate::kits::route_for(&db_pool, &user_id, &query, &earlier_said).await {
            None => None,
            Some(mut routed) => {
                kit_routed = routed.ids();
                if is_local_backend(&forced_backend) {
                    if let Some(question) = routed.one_kit(&query, &earlier_said) {
                        let asked = std::time::Instant::now();
                        let path = if forced_backend.ends_with(".gguf") { Ok(forced_backend.clone()) } else { crate::llm::local_models::resolve_default_model_path().map_err(|e| e.to_string()) };
                        let said = match path {
                            Ok(path) => {
                                kit_guard = Some(crate::llm::local_models::ForegroundGuard::new());
                                tokio::task::spawn_blocking(move || crate::llm::local_models::for_turn(turn, || crate::llm::local_models::aside(|| {
                                    crate::llm::local_models::generate_with_local_model(&path, vec![crate::llm::Message { role: "user".to_string(), content: question }], Some(12), Some(0.0))
                                }))).await.ok().and_then(|r| r.ok()).map(|r| r.content)
                            }
                            Err(_) => None,
                        };
                        routed.answered(&query, &earlier_said, said.as_deref(), asked.elapsed().as_secs_f32());
                    }
                }
                crate::kits::block_of(&db_pool, &user_id, &query, &earlier_said, ConversationEngine::is_api_model(&forced_backend), &routed).await
            }
        }
    };
    let kit_fitted = |id: &str| kit_routed.iter().any(|k| k == id);
    // A model on another server of the user's (Ollama) is not a cloud model to the kits, and its
    // reply is shown as it is written: it is asked for one other dinner, not for the list.
    let kit_block = if is_local_backend(&forced_backend) { kit_block } else { kit_block.map(|b| b.replace(crate::dinner_ideas::LIST_NOTE, crate::dinner_ideas::ELSE_NOTE)) };
    // "Something else" with a model on the device: the kit's block asks for a list of three
    // dinners, which the app reads when the reply is done (dinner_ideas.rs). The dinners this
    // conversation already suggested are what it drops from the list.
    let dinner_list_asked = is_local_backend(&forced_backend) && kit_block.as_deref().map_or(false, |b| b.contains(crate::dinner_ideas::LIST_NOTE));
    let dinners_suggested: Vec<String> = if dinner_list_asked {
        let turns: Vec<(String, String)> = conversation_history.as_ref().map(|h| h.iter().map(|t| (t.role.clone(), t.content.clone())).collect()).unwrap_or_default();
        crate::dinner_ideas::suggested_so_far(&query, &turns).unwrap_or_default()
    } else { Vec::new() };
    // And what the kitchen holds: a listed dinner that names a food it does not hold is dropped too.
    let kitchen_holds: Vec<String> = if dinner_list_asked {
        crate::dinner_ideas::held_from(&crate::kits::answers(&db_pool, "kitchen").await, &crate::kits::list_items(&db_pool, &user_id, "grocery").await)
    } else { Vec::new() };

    // Close database connection
    db_pool.close().await;

    // STEP 5: Build prompt using conversation engine
    let engine = ConversationEngine::new()
        .with_on_device(is_local_backend(&forced_backend));

    // Convert conversation history to conversation engine format
    let engine_history: Option<Vec<crate::conversation_engine::ConversationTurn>> = conversation_history.as_ref().map(|hist| {
        hist.iter().map(|turn| {
            let mut content = history_turn_for_model(&turn.role, &turn.content);
            if turn.images.as_ref().map_or(false, |v| !v.is_empty()) { content.push_str(" [sent with a picture]"); }
            crate::conversation_engine::ConversationTurn { role: turn.role.clone(), content }
        }).collect()
    });

    // Pictures from earlier turns of this thread, oldest first, the newest three at most
    // (2026-10-28): the page keeps them while the thread is open and sends them again, so
    // "which looks better?" after two photos has both to look at. Before this, a picture
    // lived only in the message it came with and the next turn could not see it.
    let earlier_pictures: Vec<(String, crate::llm::ImageAttachment)> = {
        let mut v: Vec<(String, crate::llm::ImageAttachment)> = conversation_history.as_ref().map(|hist| {
            hist.iter().filter(|t| t.role == "user").flat_map(|t| {
                let said: String = t.content.lines().next().unwrap_or("").chars().take(80).collect();
                t.images.clone().unwrap_or_default().into_iter().map(move |img| (said.clone(), img))
            }).collect()
        }).unwrap_or_default();
        let groups: Vec<Vec<(String, crate::llm::ImageAttachment)>> = conversation_history.as_ref().map(|hist| {
            hist.iter().filter(|t| t.role == "user").map(|t| {
                let said: String = t.content.lines().next().unwrap_or("").chars().take(80).collect();
                t.images.clone().unwrap_or_default().into_iter().map(|img| (said.clone(), img)).collect::<Vec<_>>()
            }).collect()
        }).unwrap_or_default();
        let _ = v.len();
        v = carry_pictures(groups);
        if lean_editing { v.clear(); }
        v
    };
    let vision_images: Option<Vec<crate::llm::ImageAttachment>> = {
        let mut all: Vec<crate::llm::ImageAttachment> = earlier_pictures.iter().map(|(_, i)| i.clone()).collect();
        all.extend(image_data.clone().unwrap_or_default());
        if all.is_empty() || !is_api_model { None } else { Some(all) }
    };
    // A picture the model sees, with words that ask to keep something (2026-12-10, Matt's
    // screenshot of his business details: the reply said it was saving them and nothing was
    // stored). The app then reads the picture for memory after the reply, whatever the
    // reply's MEMORY line says, and the reply is told so (memory_prompts::PICTURE_KEEP_LINE).
    // Not where nothing is learned from a message anyway: memory switched off for it, HIPAA
    // mode, a mode that keeps nothing, a request to translate or rewrite.
    let picture_to_keep = vision_images.as_ref().map_or(false, |v| !v.is_empty())
        && crate::memory_prompts::asks_to_keep(&query)
        && !lean_editing
        && !skip_memory_storage.unwrap_or(false)
        && containment_mode.to_lowercase() != "hipaa"
        && crate::chat_modes::records_memory(mode.as_deref())
        && !crate::memory_extras::is_rewrite_request(&query);

    // Convert recalled memories to conversation engine format
    // Include semantic results AND one-hop graph-linked memories only.
    // entity_matched_memories are for contradiction/duplicate detection in the background
    // task and should NOT be injected into the prompt — they failed the hybrid search threshold.
    let engine_memories: Vec<crate::conversation_engine::Memory> = recalled_memories
        .iter()
        .chain(linked_memories.iter())
        .map(|mem| crate::conversation_engine::Memory {
            id: mem.id,
            content: mem.content.clone(),
            original_text: mem.original_text.clone(),
            title: mem.title.clone(),  // Already Option<String>, no need to wrap in Some()
            similarity: mem.similarity,
            created_at: mem.created_at,
            event_date: mem.event_date,
        })
        .collect();

    // Build full prompt (user_display_name was fetched before the pool was closed)
    let mut full_prompt = if lean_editing {
        let translate = crate::chat_modes::is_translate(mode.as_deref());
        println!("[Mode] {}: lean prompt, no memories or earlier turns", if translate { "translate" } else { "editing" });
        let last_reply = conversation_history.as_ref()
            .and_then(|h| h.iter().rev().find(|t| t.role == "assistant").map(|t| t.content.clone()));
        let with_picture = image_data.as_ref().map_or(false, |v| !v.is_empty());
        if translate {
            let language = crate::chat_modes::translate_to(mode.as_deref());
            if is_local_backend(&forced_backend) {
                // A model on the device: the app asks it which way to go, then for one plain
                // translation (chat_modes::translate_check_prompt has the measurements).
                let mut target = language.clone();
                if language != "English" {
                    let path = if forced_backend.ends_with(".gguf") { Ok(forced_backend.clone()) } else { crate::llm::local_models::resolve_default_model_path().map_err(|e| e.to_string()) };
                    if let Ok(path) = path {
                        let check = crate::chat_modes::translate_check_prompt(&message, &language);
                        let said = tokio::task::spawn_blocking(move || crate::llm::local_models::generate_with_local_model(&path, vec![crate::llm::Message { role: "user".to_string(), content: check }], Some(8), Some(0.0))).await;
                        if let Ok(Ok(r)) = said {
                            if crate::chat_modes::says_yes(&r.content) { target = "English".to_string(); }
                        }
                    }
                }
                println!("[Mode] translate: on-device model, into {}", if target == language { "the chosen language" } else { "English (the text is in the chosen language)" });
                crate::chat_modes::translate_prompt_plain(&message, &target)
            } else {
                crate::chat_modes::translate_prompt(&message, &language, last_reply.as_deref(), with_picture)
            }
        } else {
            crate::chat_modes::editing_prompt(&message, last_reply.as_deref(), with_picture)
        }
    } else {
        // With the marks where a cloud prompt may be cut for a provider's cache; they are
        // taken out again below, before the call (conversation_engine::CACHE_CUT).
        engine.build_prompt_marked(
            &message,
            engine_history.as_deref(),
            Some(&engine_memories),
            is_api_model,
            user_display_name.as_deref(),
        )
    };

    // The conversation mode's block goes in front of everything (2026-10-28).
    if let Some(b) = crate::chat_modes::block(mode.as_deref()).filter(|_| !lean_editing) {
        println!("[Mode] {}", mode.as_deref().unwrap_or(""));
        full_prompt = format!("{}\n\n{}", b, full_prompt);
    }

    // Text that goes in front of the instructions and is different for every question
    // (passages found for this message, a page read for it). With it the prompt has no
    // beginning in common with the one before, so nothing is marked for a cache then:
    // marking would pay the cache's write price for a beginning never read again.
    let mut changing_front = false;

    // Prepend KB context if available
    if !kb_context.is_empty() {
        changing_front = true;
        full_prompt = format!("{}{}", kb_context, full_prompt);
        println!("[KB RAG] Added {} chars of KB context to prompt", kb_context.len());
    }

    // The guide passages found before the pool closed (see above the close).
    if let Some(block) = guide_block {
        changing_front = true;
        full_prompt = format!("{}{}", block, full_prompt);
    }

    // A web address in the message: the page itself is read, on this device, and its text
    // goes in front of the prompt (Matt, 2026-10-27: "can you scan that page"). A search
    // engine returns its index; this returns the page the user is looking at. Works for
    // every backend. Less text on the phone, where the prompt is tight.
    let mut read_sources: Option<serde_json::Value> = None;
    // Not for Fix the text or Translate: a link in a text to be corrected or translated is
    // part of the text, not a page the person asked to have read.
    let page_urls = if lean_editing { Vec::new() } else { crate::web_read::find_urls(&query) };
    if !page_urls.is_empty() {
        sink.event("chat-status", serde_json::json!("Reading the page…"));
        let cap = if is_api_model { 8000 } else { 3000 };
        let mut pages = Vec::new();
        let mut failures: Vec<(String, String)> = Vec::new();
        for url in page_urls.iter().take(2) {
            match crate::web_read::read_page(url, cap).await {
                Ok(p) => {
                    println!("[WebRead] {}: {} chars read{}", url, p.text.chars().count(), if p.cut > 0 { ", cut to fit" } else { "" });
                    pages.push(p);
                }
                Err(e) => {
                    println!("[WebRead] {}: {}", url, e);
                    failures.push((url.clone(), e));
                }
            }
        }
        changing_front = true;
        full_prompt = format!("{}{}", crate::web_read::build_block(&pages, &failures), full_prompt);
        if !pages.is_empty() {
            read_sources = Some(serde_json::json!({
                "query": format!("Read: {}", pages.iter().map(|p| crate::llm::xai::host_of(&p.url)).collect::<Vec<_>>().join(", ")),
                "results": pages.iter().map(|p| serde_json::json!({
                    "title": if p.title.is_empty() { crate::llm::xai::host_of(&p.url) } else { p.title.clone() },
                    "url": p.url,
                    "snippet": p.text.chars().take(160).collect::<String>(),
                })).collect::<Vec<_>>(),
                "num_results": pages.len(),
            }));
        }
    }

    // What each picture is, and the one-line record asked for (2026-10-28). Not in
    // Editing mode: a picture there is text to fix, and the reply is the text alone.
    if let Some(imgs) = vision_images.as_ref().filter(|_| !lean_editing) {
        let now = image_data.as_ref().map_or(0, |v| v.len());
        let mut block = String::from("\n\nPictures attached, in order:");
        for (n, (said, _)) in earlier_pictures.iter().enumerate() {
            block.push_str(&format!("\n- Picture {}: sent earlier in this thread with the message \"{}\".", n + 1, said));
        }
        for n in 0..now {
            block.push_str(&format!("\n- Picture {}: sent with this message.", earlier_pictures.len() + n + 1));
        }
        if now > 0 {
            if !earlier_pictures.is_empty() {
                block.push_str("\nWhen the user says \"this picture\", they mean the one sent with this message, not an earlier one.");
            }
            block.push_str("\nAt the very end of your reply, on its own last line, write PICTURE: followed by one plain sentence saying what the picture sent with this message shows (who or what, where; no opinion). That line is the thread's record of the picture and is not part of your answer.");
        }
        // The app will read the picture for memory after the reply, so the reply is told.
        if picture_to_keep {
            block.push_str(crate::memory_prompts::PICTURE_KEEP_LINE);
        }
        let _ = imgs;
        full_prompt.push_str(&block);
    }

    // HIPAA mode: the finished prompt is cleaned as a whole, for every backend. This is
    // where identifiers in recalled memories, Knowledge Base passages, earlier turns and
    // pages read from the web are removed. The typed message is already known to hold
    // none (it would have been refused). A picture cannot be read this way.
    // The kits' block (2026-11-27) goes last, nearest the question: a format asked for at
    // the end is followed by small models, one asked for 600 tokens earlier is not, and on
    // the phone a block that changes with the list only invalidates the kept context
    // after it.
    if let Some(b) = &kit_block {
        full_prompt = crate::kits::place_block(&full_prompt, b);
        println!("[Kits] block of {} chars before the question", b.len());
    }
    if is_hipaa {
        let (clean, found) = crate::containment::redact_phi(&full_prompt);
        full_prompt = clean;
        crate::containment::merge_phi(&mut phi_removed, found);
        if !phi_removed.is_empty() {
            println!("[HIPAA] 🔒 Removed before the model call: {}", crate::containment::describe_phi(&phi_removed));
            crate::containment::audit_phi_removed("chat", &phi_removed);
        }
    }

    // The prompt in pieces for Anthropic's cache, where that can save anything (KI-170,
    // 2026-12-09): a cloud model, a prompt the engine marked, nothing changing in front of
    // it. Not in HIPAA mode, where nothing is asked to be kept at a provider even for the
    // five minutes a cache entry lives. Every other call gets the text with the marks out.
    let cache_pieces: Option<Vec<String>> = Some(full_prompt.split(crate::conversation_engine::CACHE_CUT).map(|p| p.to_string()).collect::<Vec<_>>())
        .filter(|p| p.len() > 1 && is_api_model && !is_hipaa && !changing_front);
    let full_prompt = full_prompt.replace(crate::conversation_engine::CACHE_CUT, "");

    // STEP 6: Call LLM based on backend (use forced_backend for Child mode)
    // All API backends use SSE streaming so the frontend can display tokens as they arrive.
    // Local GGUF models are blocking and cannot stream, so they continue to return all at once.
    let _api_start = std::time::Instant::now();
    sink.event("chat-status", serde_json::json!(waiting_text(&forced_backend)));


    // A local model's backend string is its file path; it is answered on the device
    // whatever provider word the path contains.
    let local_backend = is_local_backend(&forced_backend);
    let reply_text = if !local_backend && (forced_backend.to_lowercase().contains("anthropic") || forced_backend.to_lowercase().contains("claude")) {
        // Use Anthropic with streaming
        let api_key = std::env::var("ANTHROPIC_API_KEY")
            .map_err(|_| "ANTHROPIC_API_KEY not set".to_string())?;

        let model_name_owned = std::env::var("ANTHROPIC_MODEL")
            .unwrap_or_else(|_| crate::llm::DEFAULT_ANTHROPIC_MODEL.to_string());
        let model_name = model_name_owned.as_str();

        let sink_c = sink.clone();

        if let Some(ref imgs) = vision_images {
            println!("[⏱️ PERF] Calling Anthropic API ({}) with vision streaming...", model_name);
            let response = crate::llm::anthropic::send_vision_streaming(
                &api_key,
                model_name,
                &full_prompt,
                imgs,
                None,
                Some(CLOUD_REPLY_TOKENS),
                move |token| { sink_c.token(&token); },
            ).await.map_err(|e| answer_failed(&e.to_string()))?;
            response.content
        } else {
            println!("[⏱️ PERF] Calling Anthropic API ({}) with streaming...", model_name);
            let response = if let Some(pieces) = cache_pieces.as_ref() {
                // Cut where the engine marked it: the unchanged beginning of a long thread
                // is then billed at Anthropic's cache price (llm::anthropic::cached_content).
                crate::llm::anthropic::send_pieces_streaming(
                    &api_key,
                    model_name,
                    pieces,
                    Some(CLOUD_REPLY_TOKENS),
                    move |token| { sink_c.token(&token); },
                ).await
            } else {
                let messages = vec![crate::llm::Message {
                    role: "user".to_string(),
                    content: full_prompt,
                }];
                crate::llm::anthropic::send_message_streaming(
                    &api_key,
                    model_name,
                    messages,
                    None,
                    Some(CLOUD_REPLY_TOKENS),
                    None,
                    move |token| { sink_c.token(&token); },
                ).await
            }.map_err(|e| format_api_error(&forced_backend, &e.to_string()))?;
            response.content
        }

    } else if !local_backend && (forced_backend.to_lowercase().contains("openai") || forced_backend.to_lowercase().contains("gpt")) {
        // Use OpenAI with streaming (including Child mode)
        let api_key = std::env::var("OPENAI_API_KEY")
            .map_err(|_| "OPENAI_API_KEY not set".to_string())?;

        let openai_model_owned = std::env::var("OPENAI_MODEL")
            .unwrap_or_else(|_| crate::llm::DEFAULT_OPENAI_MODEL.to_string());
        let model_name = openai_model_owned.as_str();

        let sink_c = sink.clone();

        if let Some(ref imgs) = vision_images {
            println!("[⏱️ PERF] Calling OpenAI API ({}) with vision streaming...", model_name);
            let response = crate::llm::openai::send_vision_streaming(
                &api_key,
                model_name,
                &full_prompt,
                imgs,
                "https://api.openai.com/v1/chat/completions",
                move |token| { sink_c.token(&token); },
            ).await.map_err(|e| answer_failed(&e.to_string()))?;
            response.content
        } else {
            println!("[⏱️ PERF] Calling OpenAI API ({}) with streaming...", model_name);
            let mut messages = Vec::new();
            if containment_mode.to_lowercase() == "child" {
                messages.push(crate::llm::Message {
                    role: "system".to_string(),
                    content: crate::containment::CHILD_MODE_SYSTEM_PROMPT.to_string(),
                });
                println!("[RUST] 🧒 Child mode - injecting child safety system prompt");
            }
            messages.push(crate::llm::Message {
                role: "user".to_string(),
                content: full_prompt,
            });
            let response = crate::llm::openai::send_message_streaming(
                &api_key,
                model_name,
                messages,
                Some(CLOUD_REPLY_TOKENS),
                None,
                "https://api.openai.com/v1/chat/completions",
                crate::llm::openai::default_client(false),
                move |token| { sink_c.token(&token); },
            ).await.map_err(|e| format_api_error(&forced_backend, &e.to_string()))?;
            response.content
        }

    } else if !local_backend && (forced_backend.to_lowercase().contains("xai") || forced_backend.to_lowercase().contains("grok")) {
        // Use xAI (Grok) with streaming - OpenAI-compatible format
        let api_key = std::env::var("XAI_API_KEY")
            .map_err(|_| "XAI_API_KEY not set. Get your API key from https://console.x.ai/".to_string())?;

        let xai_model_owned = std::env::var("XAI_MODEL")
            .unwrap_or_else(|_| crate::llm::DEFAULT_XAI_MODEL.to_string());
        let xai_model = xai_model_owned.as_str();
        let sink_c = sink.clone();

        if let Some(ref imgs) = vision_images {
            println!("[⏱️ PERF] Calling xAI API ({}) with vision streaming...", xai_model);
            let response = crate::llm::openai::send_vision_streaming(
                &api_key,
                xai_model,
                &full_prompt,
                imgs,
                "https://api.x.ai/v1/chat/completions",
                move |token| { sink_c.token(&token); },
            ).await.map_err(|e| answer_failed(&e.to_string()))?;
            response.content
        } else {
            println!("[⏱️ PERF] Calling xAI API ({}) with streaming...", xai_model);
            let messages = vec![crate::llm::Message {
                role: "user".to_string(),
                content: full_prompt,
            }];
            let response = crate::llm::openai::send_message_streaming(
                &api_key,
                xai_model,
                messages,
                Some(CLOUD_REPLY_TOKENS),
                None,
                "https://api.x.ai/v1/chat/completions",
                crate::llm::openai::default_client(false),
                move |token| { sink_c.token(&token); },
            ).await.map_err(|e| format_api_error(&forced_backend, &e.to_string()))?;
            response.content
        }

    } else if !local_backend && forced_backend.to_lowercase().contains("mistral") {
        let api_key = std::env::var("MISTRAL_API_KEY")
            .map_err(|_| "MISTRAL_API_KEY not set".to_string())?;
        let mistral_model_owned = std::env::var("MISTRAL_MODEL")
            .unwrap_or_else(|_| "mistral-large-latest".to_string());
        let mistral_model = mistral_model_owned.as_str();
        let sink_c = sink.clone();

        if let Some(ref imgs) = vision_images {
            println!("[⏱️ PERF] Calling Mistral API ({}) with vision streaming...", mistral_model);
            let response = crate::llm::openai::send_vision_streaming(
                &api_key,
                mistral_model,
                &full_prompt,
                imgs,
                "https://api.mistral.ai/v1/chat/completions",
                move |token| { sink_c.token(&token); },
            ).await.map_err(|e| answer_failed(&e.to_string()))?;
            response.content
        } else {
            println!("[⏱️ PERF] Calling Mistral API ({}) with streaming...", mistral_model);
            let messages = vec![crate::llm::Message {
                role: "user".to_string(),
                content: full_prompt,
            }];
            let response = crate::llm::openai::send_message_streaming(
                &api_key,
                mistral_model,
                messages,
                Some(CLOUD_REPLY_TOKENS),
                None,
                "https://api.mistral.ai/v1/chat/completions",
                crate::llm::openai::default_client(false),
                move |token| { sink_c.token(&token); },
            ).await.map_err(|e| format_api_error(&forced_backend, &e.to_string()))?;
            response.content
        }

    } else if !local_backend && forced_backend.to_lowercase().contains("deepseek") {
        // DeepSeek's cloud service was offered from 2026-12-07 and taken out on 2026-12-09
        // (Matt: "go ahead and remove DeepSeek"). It worked. Its policy keeps what is sent on
        // servers in China for as long as it finds necessary and offers no way out of
        // training, and every question to a cloud model carries memories with it (CHANGELOG,
        // "Removed"). A device that still has it chosen is told so; it is not moved to another
        // provider without a word. A DeepSeek model file run on the device is a local model
        // and never comes here.
        return Err(DEEPSEEK_REMOVED.to_string());

    } else if forced_backend.to_lowercase() == "custom" {
        // Custom / Ollama — OpenAI-compatible endpoint at user-supplied URL
        let base_url = std::env::var("CUSTOM_API_URL")
            .map_err(|_| "Custom endpoint not configured. Add it in API Settings.".to_string())?;
        let model_name = std::env::var("CUSTOM_MODEL")
            .map_err(|_| "No model selected for custom endpoint. Configure it in API Settings.".to_string())?;
        let api_key = std::env::var("CUSTOM_API_KEY").unwrap_or_default();
        let api_url = format!("{}/chat/completions", base_url.trim_end_matches('/'));

        if image_data.is_some() {
            return Err("Image attachments are not supported with custom/Ollama endpoints.".to_string());
        }

        let sink_c = sink.clone();
        let messages = vec![crate::llm::Message {
            role: "user".to_string(),
            content: full_prompt,
        }];

        println!("[⏱️ PERF] Calling custom endpoint ({}) model: {}", api_url, model_name);
        let custom_client = build_custom_client(&base_url).await;
        let response = crate::llm::openai::send_message_streaming(
            &api_key,
            &model_name,
            messages,
            Some(4096),
            None,
            &api_url,
            custom_client,
            move |token| { sink_c.token(&token); },
        ).await.map_err(|e| format!("Custom endpoint error: {} — is Ollama running?", e))?;
        response.content

    } else if is_local_backend(&forced_backend) {
        if image_data.is_some() {
            return Err("This local model can't read pictures. Switch to a cloud model (Claude, OpenAI, Grok or Mistral) for this question.".to_string());
        }
        // Use local GGUF model

        // Determine model path
        let model_path = if forced_backend.ends_with(".gguf") {
            // Explicit path provided
            forced_backend.clone()
        } else {
            // LOCAL_MODEL_PATH override, else whichever model is actually installed
            crate::llm::local_models::resolve_default_model_path()
                .map_err(|e| e.to_string())?
        };

        let messages = vec![crate::llm::Message {
            role: "user".to_string(),
            content: full_prompt,
        }];

        let model_path_clone = model_path.clone();
        let inference_start = std::time::Instant::now();
        // The user's turn comes first: background memory calls step aside while this
        // guard is held (local_models "foreground first", 2026-10-22).
        let foreground = kit_guard.take().unwrap_or_else(crate::llm::local_models::ForegroundGuard::new);
        let sink_local = sink.clone();
        let response = tokio::task::spawn_blocking(move || {
            let _hold = foreground;
            crate::llm::local_models::for_turn(turn, || crate::llm::local_models::with_cached_session(&model_path_clone, |session| {
                // Streams like the cloud paths do (2026-10-22): each piece of text goes to the
                // page as it is written. Not the list of dinners the app reads first (2026-12-17).
                let mut emit = |t: &str| { if !dinner_list_asked { sink_local.token(t) } };
                session.generate_streaming(messages, Some(4096), None, None, Some(&mut emit))
            }))
        })
        .await
        .map_err(|e| format!("Failed to run local model task: {}", e))?
        .map_err(|e| e.to_string())?;
        println!("[⏱️ PERF] Local model inference: {:.2}s", inference_start.elapsed().as_secs_f32());

        // A list of dinners is read by the app before any of it is shown: stopped part-way,
        // there is nothing the person has seen, so nothing is kept of it.
        if dinner_list_asked && crate::stop::TURNS.stopped(turn) { return Err(crate::stop::STOPPED.to_string()); }

        if dinner_list_asked {
            // The first dinner on the list that this conversation has not suggested is the
            // reply; the others are kept for the next "something else" (dinner_ideas.rs).
            let (shown, kept) = crate::dinner_ideas::shown_and_kept(&response.content, &dinners_suggested, &crate::dinner_ideas::known_foods(), &kitchen_holds);
            println!("[Kits] kitchen: the model listed {} dinner(s); {} suggested before; one shown, {} kept for this conversation",
                crate::dinner_ideas::read_ideas(&response.content).len(), dinners_suggested.len(), kept.len());
            crate::dinner_ideas::keep(&session_id, kept);
            sink.token(&shown);
            shown
        } else {
            response.content
        }

    } else {
        return Err(format!(
            "Unsupported backend: {}. Use 'anthropic', 'openai', 'xai' (grok), 'local', or provide a .gguf file path",
            forced_backend
        ));
    };

    // An empty reply is a failure, not an answer. On 2026-10-21 Anthropic closed four
    // streams with no text (an error event the client then ignored) and the page
    // showed an empty bubble each time. The page renders an Err as an error message.
    if reply_text.trim().is_empty() {
        println!("[RUST] ✗ {} returned an empty reply", forced_backend);
        return Err(format_api_error(&forced_backend, "empty reply"));
    }

    println!("[RUST] ✅ Pure Rust conversation complete");

    // Extract recalled memory IDs for later use
    let _recalled_memory_ids: Vec<i32> = recalled_memories.iter().map(|m| m.id).collect();

    // STEP 6.5: Check if LLM requested a web search. Tolerant of how small models write
    // the marker: Qwen3-4B wrote `Web search needed: "current weather in Lima, Peru"` on
    // 2026-10-22 and the search never ran.
    let web_search_marker = find_web_search_marker(&reply_text);
    let web_search_detected = web_search_marker.is_some();
    let web_search_query = if let Some((_, after_pos)) = web_search_marker {
        println!("[RUST] LLM detected need for web search");
        let after_marker = &reply_text[after_pos..];
        let query_end = after_marker.find('\n').unwrap_or(after_marker.len());
        let query = after_marker[..query_end].trim().trim_matches(|c: char| matches!(c, '"' | '\'' | '“' | '”' | '[' | ']' | '*')).trim().to_string();
        println!("[RUST] Suggested search query: {}", query);
        if query.is_empty() { None } else { Some(query) }
    } else {
        None
    };

    // Hands-free always searches, never asks first (Matt, 2026-09-20, GitHub #26):
    // "want me to search?" has no way to be answered by voice — there is no button off
    // screen, and a spoken "yes" just looked like a new, unrelated question, which the
    // model sometimes "answered" by inventing a search for the word "yes" itself. The
    // synthesis below is a second, memory-free turn; its reply is what the user hears.
    if hands_free && web_search_query.is_some() {
        let search_query = web_search_query.clone().unwrap_or_default();
        sink.event("web-search", serde_json::json!({ "query": search_query }));
        sink.event("chat-status", serde_json::json!("Searching the web…"));
        println!("[RUST] Hands-free auto search: {}", search_query);
        let mut context = format!("Here are the web search results for \"{}\":\n\n", search_query);
        // The sources go back with the reply so the chat can show the same "View n
        // search sources" drop-down a typed search gets; page bodies stay out of it.
        let mut web_sources: Option<serde_json::Value> = None;
        // A cloud model's own search tool comes back with the answer written (2026-10-27);
        // that answer is the reply, with no synthesis call after it.
        let mut provider_answer: Option<String> = None;
        let streaming_sink = sink.clone();
        match crate::web_search::search_with_content_streaming(&search_query, 5, 3, Some(&forced_backend), &move |t: &str| streaming_sink.token(t)).await {
            Ok(results) if results.answer.is_some() => {
                provider_answer = results.answer.clone();
                web_sources = Some(serde_json::json!({
                    "query": search_query,
                    "results": results.results.iter().map(|r| serde_json::json!({
                        "title": r.title, "url": r.url, "snippet": r.snippet,
                    })).collect::<Vec<_>>(),
                    "num_results": results.results.len(),
                }));
            }
            Ok(results) if !results.results.is_empty() => {
                for (i, r) in results.results.iter().enumerate() {
                    context.push_str(&format!("Source {}: {}\nURL: {}\n", i + 1, r.title, r.url));
                    if !r.snippet.is_empty() { context.push_str(&format!("Summary: {}\n", r.snippet)); }
                    // A local model reads at ~40 tokens/s: 800 characters a page made the second
                    // pass a 1,850-token, 64 s read on 2026-10-22. Half that for local models.
                    let body_chars = if ConversationEngine::is_api_model(&forced_backend) { 800 } else { 300 };
                    if let Some(body) = r.content.as_deref() { context.push_str(&format!("Content: {}\n", body.chars().take(body_chars).collect::<String>())); }
                    context.push('\n');
                }
                web_sources = Some(serde_json::json!({
                    "query": search_query,
                    "results": results.results.iter().map(|r| serde_json::json!({
                        "title": r.title, "url": r.url, "snippet": r.snippet,
                    })).collect::<Vec<_>>(),
                    "num_results": results.results.len(),
                }));
            }
            Ok(_) => context.push_str("No results found.\n"),
            Err(e) => context.push_str(&format!("The search failed: {}\n", e)),
        }
        let prompt = format!(
            "Answer the user's question using the web search results below. Be direct and concise — do not explain your reasoning process, do not narrate what you are doing, just answer.\n\nQuestion: \"{}\"\n\n{}\n\nAnswer directly based on the search results. If the results don't contain enough information, say so briefly.",
            query, context);
        // What the model said before it decided to search is often worth keeping (a
        // partial answer, a caveat). It stays as its own turn, on screen and in the
        // history, and the searched answer follows it (Matt, 2026-09-20). The page
        // does the same for a screen-on search.
        // This path returns before the usual marker stripping, so the memory marker comes
        // off here too, and a first turn that only announces the search ("let me flag it
        // for a search") is not kept: on 2026-11-30 the OnePlus thread showed that line,
        // marker and all, as a second reply after the searched answer (Matt's report).
        let first_answer = crate::conversation_engine::strip_memory_marker(&strip_web_search_marker(&reply_text));
        let first_answer = if first_answer.is_empty() || is_search_announcement(&first_answer) { None } else { Some(first_answer) };
        if let Some(first) = first_answer.clone() {
            if containment_mode.to_lowercase() != "hipaa" {
                // Written before the searched answer, not beside it: two tasks racing for
                // the database put the answer first and this turn after it.
                match sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                    Ok(pool) => if let Err(e) = crate::conversation_history::log_exchange(&pool, &session_id, &user_id, &query, &first, &forced_backend, &containment_mode, true, "hands_free").await {
                        eprintln!("[ConvHistory] ⚠️ Failed to log pre-search answer: {}", e);
                    },
                    Err(e) => eprintln!("[ConvHistory] ⚠️ Failed to open the database for the pre-search answer: {}", e),
                }
            }
        }
        if let Some(answer) = provider_answer {
            // Its words already went to the sink while the provider wrote them.
            if containment_mode.to_lowercase() != "hipaa" {
                let (s, u, m, a, b, c, src) = (session_id.clone(), user_id.clone(), query.clone(), answer.clone(), forced_backend.clone(), containment_mode.clone(), web_sources.clone());
                tokio::spawn(async move {
                    if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                        if let Err(e) = crate::conversation_history::log_exchange_with_sources(&pool, &s, &u, &m, &a, &b, &c, true, "hands_free", src.as_ref()).await {
                            eprintln!("[ConvHistory] ⚠️ Failed to log searched answer: {}", e);
                        }
                    }
                });
            }
            return Ok(ReplyResponse {
                reply_text: answer,
                model_backend: Some(forced_backend.clone()),
                containment_mode: Some(containment_mode.clone()),
                original_query: Some(query.clone()),
                pre_search_reply: first_answer,
                web_search_results: web_sources,
                ..Default::default()
            });
        }
        let synthesized = Box::pin(generate_reply(
            sink.clone(), prompt, user_id.clone(), session_id.clone(), forced_backend.clone(), containment_mode.clone(),
            None, Some(true), Some(true), Some(kb_enabled), Some(query.clone()), None, true, None, web_sources.clone(),
        )).await?;
        return Ok(ReplyResponse { original_query: Some(query.clone()), pre_search_reply: first_answer, web_search_results: web_sources, ..synthesized });
    }

    // Parse MEMORY_EXTRACT facts from the LLM response — fires for any message type,
    // no is_question gate. Both API and local models use the same MEMORY_EXTRACT marker.

    let mut extracted_facts: Vec<String> = Vec::new();

    // Tolerant parse (KI-049): small local models wrap the marker in markdown, echo the
    // prompt's own heading as the label, or put the label on one line and the fact on
    // the next. Lines consumed here are also hidden from the displayed reply below, so
    // parser and display stay in step.
    let reply_lines: Vec<&str> = reply_text.lines().collect();
    let mut consumed_extract_lines: std::collections::HashSet<usize> = std::collections::HashSet::new();
    // Call 1 of the memory pipeline (2026-10-24): cloud and custom replies end with
    // "MEMORY: yes|no" (conversation_engine); "REMEMBER:" is the older spelling. Taken from
    // the last such line, hidden from the display, and only when the word stands alone
    // ("Remember no matter what..." is prose). None when the model wrote none: on the cloud
    // that means nothing is stored, logged below; the on-device model is not asked for a
    // marker and its call 2 decides.
    let mut memory_flag: Option<bool> = None;
    for (idx, line) in reply_lines.iter().enumerate().rev() {
        let t = line.trim().trim_matches(|c: char| matches!(c, '*' | '`' | '_' | '#' | '-' | ' ')).to_lowercase();
        if let Some(rest) = t.strip_prefix("memory").or_else(|| t.strip_prefix("remember")) {
            let word = rest.trim_start_matches(|c: char| matches!(c, ':' | ' ' | '-' | '—'))
                .trim_end_matches(|c: char| matches!(c, '.' | '!' | ' '));
            if word == "yes" { memory_flag = Some(true); consumed_extract_lines.insert(idx); break; }
            if word == "no" { memory_flag = Some(false); consumed_extract_lines.insert(idx); break; }
        }
    }
    // The marker glued to the end of the last sentence instead of on its own line
    // ("...enjoy the game. MEMORY: no"): a Pixel hands-free reply showed and spoke it
    // (Matt, 2026-10-25). Taken from the last non-empty line and cut off it for display.
    let mut inline_marker_line: Option<(usize, String)> = None;
    if memory_flag.is_none() {
        if let Some((idx, line)) = reply_lines.iter().enumerate().rev().find(|(_, l)| !l.trim().is_empty()) {
            if let Some((flag, rest)) = split_inline_memory_marker(line) {
                memory_flag = Some(flag);
                inline_marker_line = Some((idx, rest));
            }
        }
    }
    if let Some(flag) = memory_flag { println!("[RUST] MEMORY line: {}", if flag { "yes" } else { "no" }); }
    let mut heading_without_fact = false;
    let mut li = 0;
    while li < reply_lines.len() {
        if let Some(rem) = extract_marker_remainder(reply_lines[li]) {
            consumed_extract_lines.insert(li);
            let mut fact = rem;
            if fact.is_empty() {
                // Label alone on its line: the fact is the next non-empty line, unless that
                // line is another label or the PART 2 heading.
                let mut lj = li + 1;
                while lj < reply_lines.len() && reply_lines[lj].trim().is_empty() { lj += 1; }
                if lj < reply_lines.len()
                    && extract_marker_remainder(reply_lines[lj]).is_none()
                    && !reply_lines[lj].trim_start().to_uppercase().starts_with("PART ")
                {
                    fact = reply_lines[lj].trim().trim_matches(|c: char| matches!(c, '*' | '`' | '_')).trim().to_string();
                    consumed_extract_lines.insert(lj);
                    li = lj;
                } else {
                    heading_without_fact = true;
                }
            }
            if !fact.is_empty() {
                extracted_facts.push(fact);
            }
        }
        li += 1;
    }
    if extracted_facts.is_empty() && heading_without_fact {
        println!("[RUST] ⚠️ Reply had a fact-extraction heading but no fact after it — nothing stored (model formatting, KI-049)");
    }

    // An old-style MEMORY_EXTRACT line (a model keeping the June habit) counts as a yes;
    // its text is not stored, call 2 extracts the facts like for any other message.
    let legacy_fact_line = !extracted_facts.is_empty();
    if legacy_fact_line { println!("[RUST] Reply carried a MEMORY_EXTRACT line (older prompt habit); treated as MEMORY: yes"); }

    // STEP 8: Convert memory::Memory to lib.rs Memory for response
    // Include linked memories in UI display so user can see what was pulled in via graph traversal
    let response_memories: Vec<Memory> = recalled_memories
        .iter()
        .chain(linked_memories.iter())
        .map(|mem| Memory {
            id: mem.id,
            title: mem.title.clone(),
            content: mem.content.clone(),
            source_type: mem.source_type.clone(),
            session_id: mem.session_id.clone(),
            user_id: mem.user_id.clone(),
            namespace: mem.namespace.clone(),
            is_syncable: Some(mem.is_syncable),
            is_shareable: Some(mem.is_shareable),
            created_at: mem.created_at.to_rfc3339(),
            updated_at: mem.updated_at.map(|dt| dt.to_rfc3339()),
            similarity: mem.similarity,
            event_type: mem.event_type.clone(),
            event_date: mem.event_date.map(|dt| dt.to_string()),
            link_count: Some(mem.link_count),
            is_ephemeral: Some(mem.is_ephemeral),
            expires_at: mem.expires_at.map(|dt| dt.to_string()),
            entities_detected: mem.entities_detected.clone(),
            original_text: mem.original_text.clone(),
            temporal_status: mem.temporal_status.clone(),
        })
        .collect();

    // Strip the WEB_SEARCH_NEEDED marker line from the displayed text; the marker is for
    // internal detection only. Text on either side of it is kept: until 2026-10-20 everything
    // after the marker was dropped, and GPT had started writing the marker first and the
    // useful answer (a drafted email, a partial answer) after it, so the answer the user
    // watched stream in vanished when the stream ended (Matt, 2026-10-20).
    let reply_text = if web_search_detected { strip_web_search_marker(&reply_text) } else { reply_text };

    // Strip <think>...</think> blocks produced by reasoning models (DeepSeek R1, Qwen3).
    // Three cases:
    //   1. Full block:   <think>...</think>\nresponse  → keep response
    //   2. No open tag:  reasoning...</think>\nresponse → keep response (DeepSeek: open tag
    //                    is in the injected prefix, not the generated output)
    //   3. Unclosed:     <think>reasoning...            → strip to end
    let reply_text = {
        let mut text = reply_text;
        loop {
            let think_start = text.find("<think>");
            let think_end   = text.find("</think>");
            match (think_start, think_end) {
                (Some(start), Some(end)) if start < end => {
                    // Case 1: properly wrapped block
                    let after = text[end + "</think>".len()..].trim_start().to_string();
                    println!("[RUST] Stripped <think> block from response");
                    text = after;
                }
                (None, Some(end)) => {
                    // Case 2: no opening tag — reasoning was injected as prefix
                    let after = text[end + "</think>".len()..].trim_start().to_string();
                    println!("[RUST] Stripped leading reasoning block (no open tag) from response");
                    text = after;
                }
                (Some(start), None) => {
                    // Case 3: unclosed <think> — strip from here to end
                    text = text[..start].trim_end().to_string();
                    println!("[RUST] Stripped unclosed <think> block from response");
                    break;
                }
                _ => break,
            }
        }
        text
    };

    // Strip MEMORY_EXTRACT lines and model meta-commentary from displayed response.
    // Weak local models (3B) sometimes append "Note: The assistant's response..." paragraphs
    // that expose internal prompt instructions. Truncate at the first such paragraph break.
    let reply_text = {
        // Truncate at "Note: The assistant" / "Note: The MEMORY_EXTRACT" meta-commentary.
        let truncated = if let Some(pos) = reply_text.find("\n\nNote: ") {
            &reply_text[..pos]
        } else if let Some(pos) = reply_text.find("\nNote: The assistant") {
            &reply_text[..pos]
        } else if let Some(pos) = reply_text.find("\nNote: The MEMORY") {
            &reply_text[..pos]
        } else {
            &reply_text
        };

        let filtered: Vec<String> = truncated
            .lines()
            .enumerate()
            .filter_map(|(idx, line)| {
                // Lines the tolerant parser consumed (marker, echoed heading, or the fact
                // line under a bare label) never reach the display (KI-049).
                if consumed_extract_lines.contains(&idx) { return None; }
                if let Some((mi, ref rest)) = inline_marker_line { if mi == idx { return Some(rest.clone()); } }
                let t = line.trim_start();
                if t.contains("MEMORY_EXTRACT:") { return None; }
                // The indices above were taken before the web-search marker and any
                // <think> block were cut out, which moves every line after them up. A
                // "MEMORY: no" under a web-search line reached the screen on the Pixel on
                // 2026-10-27. The marker line is known by its own text as well.
                if is_memory_flag_line(line) { return None; }
                // Handle "PART N — ..." lines from local models following the two-part format.
                // If content follows the separator, keep it. If it's just a header, drop the line.
                // Case-insensitive and colon-tolerant: Mistral 7B spoke "Part 2: This is a test
                // question…" through the phone's TTS on 2026-09-13.
                if t.to_uppercase().starts_with("PART ") && t.len() > 5 {
                    if t.chars().nth(5).map_or(false, |c| c.is_ascii_digit()) {
                        for sep in &[" \u{2014} ", " \u{2013} ", " - ", ": ", ":"] {
                            if let Some(pos) = t.find(sep) {
                                let content = t[pos + sep.len()..].trim_start();
                                return if content.is_empty() { None } else { Some(content.to_string()) };
                            }
                        }
                        return None;
                    }
                }
                Some(line.to_string())
            })
            .collect();
        let joined = filtered.join("\n");
        let trimmed = joined.trim().to_string();
        if trimmed != reply_text.trim() {
            println!("[RUST] Stripped MEMORY_EXTRACT line(s) and/or meta-commentary from displayed response");
        }
        trimmed
    };

    // Strip leading "{name}, " or "{name}: " added by weak local models that address
    // the user by name at the start of every single response despite being told not to.
    let reply_text = if let Some(ref name) = user_display_name {
        let prefix_comma = format!("{}, ", name);
        let prefix_colon = format!("{}: ", name);
        if reply_text.starts_with(&prefix_comma) {
            reply_text[prefix_comma.len()..].trim_start().to_string()
        } else if reply_text.starts_with(&prefix_colon) {
            reply_text[prefix_colon.len()..].trim_start().to_string()
        } else {
            reply_text
        }
    } else {
        reply_text
    };

    // Hands-free: a model that wrote the verdict in words ("No query.") gave the verdict.
    // Everything below looks for `NO_QUERY` at the start; until 2026-12-09 the worded form
    // was read aloud and kept as a turn (KI-166).
    let reply_text = if hands_free { crate::voice_prefs::settled_verdict(reply_text) } else { reply_text };

    // Prepend Sovereign mode warning if present (with proper spacing)
    // Add medical disclaimer for HIPAA mode if health-related content detected
    // A NO_QUERY verdict (hands-free fragment the model judged not a request) gets
    // no warning: there is nothing to warn about, and the prefix would hide the
    // verdict from every `starts_with("NO_QUERY")` check — the Pixel read the warning
    // aloud over a flagged TV line on 2026-10-20 16:18.
    // HIPAA mode: say what was removed, in the same place a Sovereign warning goes.
    let warning_prefix = if phi_removed.is_empty() {
        warning_prefix
    } else {
        Some(format!("🔒 HIPAA mode removed {} from the recalled text before the model saw this.", crate::containment::describe_phi(&phi_removed)))
    };
    let mut final_reply_text = match warning_prefix {
        Some(warning) if !reply_text.trim().starts_with("NO_QUERY") => format!("{}\n\n{}", warning, reply_text),
        _ => reply_text,
    };

    // HIPAA Mode: Auto-add medical disclaimer if health-related terms detected
    if containment_mode.to_lowercase() == "hipaa" {
        let health_keywords = ["symptom", "treatment", "medication", "diagnosis", "disease",
                               "condition", "health", "medical", "doctor", "patient", "therapy"];
        let lower_reply = final_reply_text.to_lowercase();

        if health_keywords.iter().any(|keyword| lower_reply.contains(keyword)) {
            let disclaimer = "\n\n⚕️ AI-generated. Not a substitute for clinical judgment or current clinical guidelines.";
            final_reply_text.push_str(disclaimer);
        }
    }

    let picture_note = if image_data.is_some() { take_picture_line(&mut final_reply_text) } else { None };
    if let Some(ref n) = picture_note { println!("[Picture] note kept with the message: {}", n); }

    // A kit's action lines (kits.rs): off the reply, onto the list. A turn that changed a
    // list is not also sent through the memory extractor: the item is the memory.
    // Recipes written out between the Kitchen kit's two marker lines come off first: the
    // markers go, the recipes stay to be read, and the app keeps them below (recipes.rs).
    let recipe_blocks = if kit_block.as_deref().map_or(false, |b| b.contains("Kitchen kit is on.")) { crate::recipes::take_blocks(&mut final_reply_text) } else { Vec::new() };
    let mut kit_actions = if kit_block.is_some() { crate::kits::take_actions(&mut final_reply_text) } else { Vec::new() };
    // Meal prep's suggestions change no list: things go on the Grocery list when a dish is
    // picked (prep.rs). And with the week of dinners set aside, a plan line is not applied.
    let dropped = crate::prep::suggestions_only(&query, &mut kit_actions);
    if dropped > 0 { println!("[Kits] kitchen: meal prep suggestions; {} line(s) that would have changed a list were dropped", dropped); }
    let dropped = crate::meals::drop_plan_lines_when_off(&mut kit_actions);
    if dropped > 0 { println!("[Kits] kitchen: the week of dinners is set aside; {} plan line(s) were dropped", dropped); }
    // The app's own checks read what the person said (`query`), not `message`: on the phone's
    // voice path `message` carries the hands-free preface after the words, and until
    // 2026-12-06 "we're out of chicken" said to the phone was read with that preface as the
    // thing they were out of, so the catch below never fired there.
    // What the app adds after a kit's lines is also sent as a `reply-note` event in a form
    // for the ear: the phone's voice stops reading at the first line, so until 2026-12-06
    // "Logged: 2 eggs ... Today so far ..." was shown and never said.
    let say = |text: &str| { if !text.trim().is_empty() { sink.event("reply-note", serde_json::json!({ "text": text })); } };
    // A question about the grocery list changes nothing with a model on the device, whatever
    // lines the model wrote; when it wrote nothing else, the app reads the list
    // (kits::drop_grocery_lines_on_a_question, 2026-12-09: "did I put bread on my shopping
    // list" came back from the phone's model as an add line in three runs of three). Before
    // the check for a copied example, so that such a reply becomes the list and not "Sorry, I
    // lost my thread there". The plain forms never reach here: the app answered them before
    // the model was asked.
    if is_local_backend(&forced_backend) && crate::kits::drop_grocery_lines_on_a_question(&query, &mut kit_actions) {
        println!("[Kits] grocery: a question about the list with a model on the device; the reply's change lines were dropped");
        if final_reply_text.trim().is_empty() {
            if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                final_reply_text = crate::kits::grocery_reading(&crate::kits::list_items(&pool, &user_id, "grocery").await);
                pool.close().await;
                say(&final_reply_text);
                sink.token(&final_reply_text);
            }
        }
    }
    // A reply that is the kit's own example, or its instructions read back, changes nothing;
    // and "remind me to X" is a task whether or not the model wrote the line
    // (kits::mend_copied_reply, 2026-12-07).
    if kit_block.is_some() || !kit_routed.is_empty() {
        let todo_sent = kit_fitted("todo");
        for line in crate::kits::mend_copied_reply(&query, todo_sent, &mut final_reply_text, &mut kit_actions) { println!("[Kits] {}", line); }
        if final_reply_text == crate::kits::LOST_THREAD { say(&final_reply_text); sink.token(&final_reply_text); }
    }
    // The recipes a cloud model wrote out to be kept: the app keeps them and says which, after
    // whatever the model wrote. A recipe the reply did not finish is not kept, and that is said too.
    if !recipe_blocks.is_empty() {
        if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            if let Some(note) = crate::recipes::keep_blocks(&pool, &user_id, &recipe_blocks).await {
                let add = if final_reply_text.trim().is_empty() { note } else { format!("\n\n{}", note) };
                final_reply_text.push_str(&add);
                say(add.trim());
                sink.token(&add);
                sink.event("kit-items-changed", serde_json::json!({ "kits": ["kitchen"] }));
            }
            pool.close().await;
        }
    }
    // A dish picked for a large batch, and its recipe given (prep.rs, 2026-12-18): the app
    // keeps which, so the Kitchen window can ask how many portions went in the freezer when
    // the dish is made. The model is told nothing of it.
    if kit_fitted("kitchen") && crate::prep::note(&query, &earlier_said) == Some(crate::prep::PICK_NOTE) && crate::prep::looks_like_a_recipe(&final_reply_text) {
        if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            match crate::prep::picked(&pool, &user_id, &query, &final_reply_text).await {
                Ok(Some(_)) => { println!("[Kits] kitchen: a dish was picked for a large batch; kept, to ask about the freezer when it is made"); sink.event("kit-items-changed", serde_json::json!({ "kits": ["kitchen"] })); }
                Ok(None) => {}
                Err(e) => println!("[Kits] kitchen: the picked dish was not kept: {}", e),
            }
            pool.close().await;
        }
    }
    // Told to save recipes in words the app does not carry out itself ("save both recipes"),
    // and this reply kept none: the phone's own model has no way to, and a cloud model may
    // not have used its form. The app says so, whatever the model wrote (Matt, 2026-12-09:
    // it said two recipes were saved, and nothing was).
    if recipe_blocks.is_empty() && kit_fitted("kitchen")
        && !final_reply_text.trim().starts_with("NO_QUERY") && crate::recipes::save_meant(&query) {
        println!("[Kits] kitchen: asked to save recipes and the reply kept none; the app says so");
        let add = if final_reply_text.trim().is_empty() { crate::recipes::NOT_KEPT.to_string() } else { format!("\n\n{}", crate::recipes::NOT_KEPT) };
        final_reply_text.push_str(&add);
        say(crate::recipes::NOT_KEPT);
        sink.token(&add);
    }
    // "We're out of chicken" with the Grocery kit on is an add whether or not the model wrote
    // the line (kits::add_missed_out_of). When it wrote none at all, its remark ("No chicken
    // in the kitchen. You can add it to the list if you want") is replaced by what was done.
    if kit_fitted("grocery") {
        let had_lines = !kit_actions.is_empty();
        let missed = crate::kits::add_missed_out_of(&query, &mut kit_actions);
        if !missed.is_empty() {
            println!("[Kits] grocery: the message says {} is out or gone bad; the reply had no line for it, added by the app", missed.join(", "));
            if !had_lines { final_reply_text = String::new(); }
            else { let add = format!("\n\n{}", crate::kits::added_to(&missed.join(" and "), "grocery list")); final_reply_text.push_str(&add); say(add.trim()); sink.token(&add); }
        }
    }
    // The same for the food log: a food in today's log that the message takes back by name,
    // with no line about it in the reply, is removed (diet::missed_removals).
    if kit_fitted("diet") && crate::diet::intent_of(&query) == crate::diet::Intent::Remove {
        if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            let today = crate::diet::today().format("%Y-%m-%d").to_string();
            let logged: Vec<String> = crate::diet::entries(&pool, &user_id, &today, &today).await.into_iter().map(|e| e.food).collect();
            pool.close().await;
            for food in crate::diet::missed_removals(&query, &logged, &kit_actions) {
                println!("[Kits] diet: the message takes back a food in today's log and the reply had no line for it; removed by the app");
                kit_actions.push(crate::kits::KitAction { kit: "diet".into(), verb: "remove".into(), fields: vec![food, "today".into()] });
            }
        }
    }
    // And a food in the log whose calories the message puts right in passing ("The bowl of chili
    // is about 600 calories and I'm also having a cup of yogurt"), with no line about it in the
    // reply, is changed (diet::missed_kcal_fixes; Matt's dinner of 2026-12-07, where the reply
    // said the chili was corrected and the log still said 283).
    if kit_fitted("diet") && crate::diet::clauses(&query).len() > 1 {
        if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            let t = crate::diet::today();
            let (from, to) = ((t - chrono::Duration::days(1)).format("%Y-%m-%d").to_string(), t.format("%Y-%m-%d").to_string());
            let logged: Vec<String> = crate::diet::entries(&pool, &user_id, &from, &to).await.into_iter().map(|e| e.food).collect();
            pool.close().await;
            for (food, kcal) in crate::diet::missed_kcal_fixes(&query, &logged, &kit_actions) {
                println!("[Kits] diet: the message puts right the calories of a food in the log and the reply had no line for it; changed by the app");
                kit_actions.push(crate::kits::KitAction { kit: "diet".into(), verb: "change".into(), fields: vec![food, format!("{} kcal", kcal)] });
            }
        }
    }
    // A question touching the to-do list changes nothing, whatever lines the model wrote; when
    // it wrote nothing else, the app reads the list (kits::drop_todo_lines_on_a_question,
    // 2026-12-06). The plain forms never reach here: the app answered them before the model.
    if crate::kits::drop_todo_lines_on_a_question(&query, &mut kit_actions) {
        println!("[Kits] todo: a question about the list; the reply's change lines were dropped");
        if final_reply_text.trim().is_empty() {
            if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                final_reply_text = crate::kits::todo_reading(&crate::kits::list_items(&pool, &user_id, "todo").await);
                pool.close().await;
                say(&final_reply_text);
                sink.token(&final_reply_text);
            }
        }
    }
    let kit_acted = !kit_actions.is_empty();
    if kit_acted && final_reply_text.trim().is_empty() {
        final_reply_text = crate::kits::describe(&kit_actions);   // the model wrote only the lines
        sink.token(&final_reply_text);
    }
    if kit_acted {
        match sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            Ok(pool) => {
                let mut applied = crate::kits::apply_actions_at(&pool, &user_id, &kit_actions, Some(&query), received).await;
                for line in &applied.log { println!("[Kits] {}", line); }
                // What the table is not sure of is estimated by the cloud model being talked to,
                // before the day is added up and said (KI-156, 2026-12-09).
                crate::commands::kits::estimate_unsure(&pool, &forced_backend, &mut applied.logged).await;
                // A dish still without numbers (a local model, or no estimate came): the page may
                // ask a cloud model and show it for approval (DietEstimate.jsx; Matt, 2026-12-08).
                for e in applied.logged.iter().filter(|e| e.source == "none") {
                    sink.event("diet-estimate-wanted", serde_json::json!({ "id": e.id, "food": e.food, "amount": e.amount }));
                }
                // A removal is said back in the app's words, with the way to undo it (KI-114, 2026-11-28).
                if let Some(note) = crate::kits::removal_note(&applied.removed) {
                    let add = if final_reply_text.trim().is_empty() { note } else { format!("\n\n{}", note) };
                    final_reply_text.push_str(&add);
                    say(add.trim());
                    sink.token(&add);
                }
                // A task added with a time: the app says when it will remind, and sets it (todo.rs, 2026-12-07).
                if let Some(note) = crate::kits::reminder_note(&applied.reminders) {
                    let add = if final_reply_text.trim().is_empty() { note } else { format!("\n\n{}", note) };
                    final_reply_text.push_str(&add);
                    say(add.trim());
                    sink.token(&add);
                }
                // A week of dinners was asked for: they are suggestions until chosen (meals.rs, 2026-12-18).
                if let Some(note) = crate::meals::suggested_note(applied.suggested) {
                    let add = if final_reply_text.trim().is_empty() { note } else { format!("\n\n{}", note) };
                    final_reply_text.push_str(&add);
                    say(add.trim());
                    sink.token(&add);
                }
                // A task whose words asked for a way of repeating the app does not do (todo.rs, 2026-12-09).
                if let Some(note) = crate::kits::no_repeat_note(&applied.not_repeated) {
                    let add = if final_reply_text.trim().is_empty() { note } else { format!("\n\n{}", note) };
                    final_reply_text.push_str(&add);
                    say(add.trim());
                    sink.token(&add);
                }
                if kit_actions.iter().any(|a| a.kit == "todo") { crate::todo::push_reminders(&pool).await; }
                // The food log's numbers are the app's, from the food table: what was logged
                // and the day so far against the goals, after whatever the model wrote (2026-12-06).
                let mut diet_notes: Vec<String> = crate::diet::unlogged_note(&applied.unlogged).into_iter().collect();
                let mut spoken: Vec<String> = diet_notes.clone();
                if !applied.changed.is_empty() || !applied.not_in_log.is_empty() || !applied.unlogged.is_empty() {
                    let goals = crate::diet::goals_from(&crate::kits::answers(&pool, "diet").await);
                    diet_notes.extend(crate::diet::changed_note(&applied.changed, &goals));
                    spoken.extend(crate::diet::changed_spoken(&applied.changed));
                    if !applied.not_in_log.is_empty() { let n = format!("Not in the food log for that day: {}.", applied.not_in_log.join(", ")); spoken.push(n.clone()); diet_notes.push(n); }
                    // A change or a removal moves the day: say where it stands now (today's, the usual case).
                    if applied.logged.is_empty() && (!applied.changed.is_empty() || !applied.unlogged.is_empty()) {
                        let today = crate::diet::today().format("%Y-%m-%d").to_string();
                        let day_entries = crate::diet::entries(&pool, &user_id, &today, &today).await;
                        diet_notes.push(format!("Today so far: {}.", crate::diet::against_goals(&crate::diet::total(&day_entries), &goals)));
                        spoken.push(format!("Today so far: {}.", crate::diet::spoken_day(&crate::diet::total(&day_entries), &goals)));
                    }
                }
                if let Some(first) = applied.logged.first() {
                    let day_entries = crate::diet::entries(&pool, &user_id, &first.day, &first.day).await;
                    let goals = crate::diet::goals_from(&crate::kits::answers(&pool, "diet").await);
                    let today = crate::diet::today().format("%Y-%m-%d").to_string();
                    diet_notes.extend(crate::diet::logged_note(&applied.logged, &crate::diet::total(&day_entries), &goals, &today));
                    spoken.extend(crate::diet::logged_spoken(&applied.logged, &crate::diet::total(&day_entries), &goals, &today));
                }
                say(&spoken.join(" "));
                for note in diet_notes {
                    let add = if final_reply_text.trim().is_empty() { note } else { format!("\n\n{}", note) };
                    final_reply_text.push_str(&add);
                    sink.token(&add);
                }
                // Food log lines the app refused, and nothing logged: the reply must not go on
                // saying "Logged your lunch" (the model copies its example for a question).
                if applied.refused > 0 && applied.logged.is_empty() { final_reply_text = crate::diet::without_logged_claim(&final_reply_text); }
                // The model wrote only food log lines and none stood (a question answered with a
                // line): the app says where the day is, so the reply is never empty.
                if final_reply_text.trim().is_empty() && applied.refused > 0 && crate::diet::about_someone_else(&query) {
                    final_reply_text.push_str(crate::diet::NOT_YOURS_NOTE);
                    say(crate::diet::NOT_YOURS_NOTE);
                    sink.token(crate::diet::NOT_YOURS_NOTE);
                }
                if final_reply_text.trim().is_empty() && kit_actions.iter().any(|a| a.kit == "diet") {
                    let today = crate::diet::today().format("%Y-%m-%d").to_string();
                    let day_entries = crate::diet::entries(&pool, &user_id, &today, &today).await;
                    let goals = crate::diet::goals_from(&crate::kits::answers(&pool, "diet").await);
                    let add = crate::diet::day_note(&day_entries, &goals);
                    final_reply_text.push_str(&add);
                    say(&format!("Today so far: {}.", crate::diet::spoken_day(&crate::diet::total(&day_entries), &goals)));
                    sink.token(&add);
                }
                pool.close().await;
                let kits: Vec<&str> = kit_actions.iter().map(|a| a.kit.as_str()).collect();
                sink.event("kit-items-changed", serde_json::json!({ "kits": kits }));
            }
            Err(e) => println!("[Kits] could not open the database to apply {} action(s): {}", kit_actions.len(), e),
        }
    }

    // The request ended with "save it as a document" (or began with "make a document"):
    // the reply is kept as a file and the app says where. Not for a reply that is only
    // the request for a web search; the answer written after the search is kept instead.
    if let Some(req) = &save_request {
        let body = final_reply_text.trim().to_string();
        if !body.is_empty() && !body.starts_with("NO_QUERY") && web_search_query.is_none() {
            let note = match crate::documents::save(req.title.as_deref(), &body) {
                Ok(saved) => crate::documents::saved_note(&saved),
                Err(e) => format!("Not saved as a document: {}", e),
            };
            let add = format!("\n\n{}", note);
            final_reply_text.push_str(&add);
            sink.token(&add);
        }
    }

    println!("[⏱️ PERF] Total request time: {:.2}s", request_start.elapsed().as_secs_f32());

    // Pages the model read for this answer, else what the caller searched (0028).
    let answer_sources: Option<serde_json::Value> = read_sources.or(page_sources);

    // STEP 9: RETURN RESPONSE IMMEDIATELY (before memory processing)
    let immediate_response = ReplyResponse {
        reply_text: final_reply_text.clone(),
        picture_note: picture_note.clone(),
        recalled_memories: Some(response_memories.clone()),
        model_backend: Some(forced_backend.clone()),
        containment_mode: Some(containment_mode.clone()),
        schema: None,
        blocked: Some(false),
        web_search_needed: web_search_query.as_ref().map(|_| true),
        web_search_query: web_search_query.clone(),
        original_query: Some(query.clone()),
        pre_search_reply: None,
        kb_note: kb_note.clone(),
        web_search_results: answer_sources.clone(),
    };

    // Said to the phone by voice, "my son ate three hot dogs" is a statement, and the model
    // answers statements heard hands-free with NO_QUERY: silence (Matt, 2026-12-06: "it just
    // responded, no query"). With the Diet snap-in on, food someone else ate gets the app's
    // one line instead, so the person knows it was heard and why nothing was logged.
    if final_reply_text.trim().starts_with("NO_QUERY") && kit_fitted("diet") && crate::diet::someone_elses_food(&query) {
        println!("[Kits] diet: someone else's food, answered NO_QUERY by the model; the app says it is not logged");
        final_reply_text = crate::diet::NOT_YOURS_NOTE.to_string();
        sink.event("reply-note", serde_json::json!({ "text": crate::diet::NOT_YOURS_NOTE }));
        sink.token(crate::diet::NOT_YOURS_NOTE);
    }

    // STEP 10: LOG EXCHANGE TO CONVERSATION HISTORY (non-blocking, skipped in HIPAA mode,
    // and skipped when the model answered NO_QUERY to a hands-free fragment — see
    // android_jni::HANDS_FREE_NOTE — so a TV line never becomes part of the thread)
    let is_no_query = final_reply_text.trim().starts_with("NO_QUERY");
    if containment_mode.to_lowercase() != "hipaa" && !is_no_query {
        let ch_session = session_id.clone();
        let ch_user = user_id.clone();
        // Store clean question, not file dump; the picture's one-line record goes under it.
        let ch_message = match &picture_note { Some(n) => format!("{}\n[Picture: {}]", query, n), None => query.clone() };
        // A reply that was only the WEB_SEARCH_NEEDED marker is empty once the marker is
        // stripped; an empty assistant turn sat in History as a blank bubble (2026-09-20).
        let ch_reply = match (&web_search_query, final_reply_text.trim().is_empty()) {
            (Some(q), true) => format!("Web search needed: \"{}\"", q),
            _ => final_reply_text.clone(),
        };
        let ch_backend = forced_backend.clone();
        let ch_mode = containment_mode.clone();
        // Any real exchange may name the thread, hands-free included. The old rule
        // (hands-free never names) left a thread whose first three questions were
        // spoken titled by a later typed message, and the user could not find it
        // (2026-09-08). Fragments and NO_QUERY turns never reach this point anyway.
        let ch_name_thread = true;
        let ch_hands_free = hands_free;
        let ch_sources = answer_sources.clone();
        // Pictures sent with this message are kept on the device with the thread, for the
        // five threads last written to (thread_pictures.rs, 2026-12-09).
        let ch_pictures = image_data.clone().unwrap_or_default();
        tokio::spawn(async move {
            { let db_url = crate::db::get_db_url();
                match sqlx::SqlitePool::connect(&db_url).await {
                    Ok(pool) => {
                        if let Err(e) = crate::conversation_history::log_exchange_with_sources(
                            &pool, &ch_session, &ch_user, &ch_message,
                            &ch_reply, &ch_backend, &ch_mode, ch_name_thread,
                            if ch_hands_free { "hands_free" } else { "typed" },
                            ch_sources.as_ref(),
                        ).await {
                            eprintln!("[ConvHistory] ⚠️ Failed to log exchange: {}", e);
                        } else {
                            crate::thread_pictures::keep(&pool, &ch_session, &ch_message, &ch_pictures).await;
                            if ch_mode.to_lowercase() != "hipaa" {
                                // The thread names itself, by the local model, when due (thread_names.rs).
                                crate::thread_names::after_exchange(ch_session.clone(), ch_user.clone());
                            }
                        }
                    }
                    Err(e) => eprintln!("[ConvHistory] ⚠️ DB pool error: {}", e),
                }
            }
        });
    }

    // STEP 11: BACKGROUND MEMORY PROCESSING (async, non-blocking)
    // This runs AFTER user has received their conversational response

    // HIPAA Mode: Disable memory extraction and storage entirely for compliance
    let hipaa_ephemeral_enforcement = containment_mode.to_lowercase() == "hipaa";
    let explicit_remember_content = explicit_remember(&query);
    let is_explicit_remember = explicit_remember_content.is_some();
    // A KB-button answer that the search could not ground (nothing found, or
    // weak matches only) is not trusted enough to learn from: a tester's
    // invented answer was stored as a memory and then "confirmed" by a later
    // memory (GitHub #17/#22). An explicit "Remember:" still stores verbatim.
    let kb_ungrounded_reply = kb_enabled && !kb_grounded && !is_explicit_remember && !picture_to_keep;
    // Tool, Premise and Editing conversations teach Zynkbot nothing about the user
    // (chat_modes::records_memory, 2026-11-17); "Remember:" still stores in every mode.
    let mode_keeps_nothing = !is_explicit_remember && !crate::chat_modes::records_memory(mode.as_deref());
    let effective_skip_memory = skip_memory_storage.unwrap_or(false)
        || hipaa_ephemeral_enforcement
        || kb_ungrounded_reply
        || mode_keeps_nothing
        || kit_acted
        || !recipe_blocks.is_empty();   // the recipes kept are the record of this turn

    if mode_keeps_nothing {
        println!("[Mode] {}: nothing is learned about the user from this message", mode.as_deref().unwrap_or("").trim().to_lowercase());
    }

    if hipaa_ephemeral_enforcement {
        println!("[HIPAA] 🔒 Ephemeral mode enforced - memory extraction and storage disabled");
    }
    if kb_ungrounded_reply {
        println!("[KB RAG] memory extraction skipped: the knowledge base had no real match for this question");
    }

    // Gate 1: pure trivia (single-word acks, filler phrases) never reaches a model.
    // Explicit "Remember:" bypasses it.
    // A request to translate, reprint, rewrite or proofread carries someone else's words;
    // nothing in it is learned about the user (Matt, 2026-10-26). "Remember:" still stores.
    let rewrite_request = !is_explicit_remember && crate::memory_extras::is_rewrite_request(&query);
    if rewrite_request { println!("[RUST] Translate/rewrite request: no memory extraction for this message"); }
    // A picture the user asks to keep passes too: "Save this" and "Please save this" are
    // two and three words, and the gate reads them as filler (2026-12-10).
    let memory_gate_passed = is_explicit_remember || picture_to_keep || (engine.is_memory_worthy(&query) && !rewrite_request);
    let on_device_flow = is_local_backend(&forced_backend);
    // Call 1's answer. Cloud and custom: the MEMORY line, or an old-style fact line, says
    // yes; no line at all means no memory. On-device: no marker is asked for, so every
    // non-trivial message goes to call 2, which decides (an explicit "no" is honoured).
    let remember_content: Option<String> = explicit_remember_content.filter(|t| !t.is_empty());
    // A picture the user asks to keep: call 2 runs whatever the reply's MEMORY line says,
    // and reads the picture. Claude wrote "no" for "Can you save my company information?"
    // beside a registry page in a live run, since the typed words state no fact.
    let call1_yes = if is_explicit_remember || picture_to_keep { true }
        else if on_device_flow { memory_flag != Some(false) }
        else { memory_flag == Some(true) || legacy_fact_line };
    if !is_explicit_remember && !on_device_flow && memory_flag.is_none() && !legacy_fact_line && memory_gate_passed && !effective_skip_memory {
        println!("[RUST] Reply carried no MEMORY line; nothing stored (call 1 of the memory pipeline)");
    }
    if !effective_skip_memory && memory_gate_passed && call1_yes {
        let bg_message = query.clone();  // Store clean question in memories, not file dump
        let bg_user_id = user_id.clone();
        let bg_session_id = session_id.clone();
        let bg_forced_backend = forced_backend.clone();
        // A memory extracted from a "Hey Zynk" turn is marked so it can be reviewed or
        // removed as a group: a fluent TV line slipped past the fragment gate and was
        // stored as the user's own biography (2026-09-08).
        let bg_source_type: &'static str = if hands_free { "hands_free" } else { "conversation" };
        let bg_containment_mode = containment_mode.clone();
        let bg_sink = sink.clone();
        let bg_is_explicit_remember = is_explicit_remember;
        let bg_user_name = user_display_name.clone();
        // The last exchange, so call 2 can resolve "she" and "it"; facts come from the message only.
        let bg_recent_turns = recent_turns_text(conversation_history.as_deref());
        // The pictures the reply's model saw wait in memory for the job (2026-12-10): call 2
        // reads them too, so what a picture shows can be stored when the message asks. Only
        // then: without a word that asks to keep something they stay out of call 2, as they
        // always were (memory_prompts::asks_to_keep).
        if let Some(seen) = vision_images.as_ref().filter(|v| !v.is_empty()) {
            if picture_to_keep {
                crate::memory_jobs::hold_pictures(&bg_session_id, &bg_message, seen.clone());
            } else {
                println!("[Picture] not read for memory: the message does not ask to keep anything");
            }
        }
        // The memory job queue (memory_jobs.rs, 2026-10-24): one row per message, one
        // worker, oldest first. A spawned task per message raced the next question for the
        // phone's one model and gave up after three interruptions.
        let job = crate::memory_jobs::Job {
            id: 0, session_id: bg_session_id, user_id: bg_user_id, message: bg_message, backend: bg_forced_backend,
            source_type: bg_source_type.to_string(), containment_mode: bg_containment_mode,
            explicit_remember: bg_is_explicit_remember, remember_text: remember_content, user_name: bg_user_name,
            recent_turns: bg_recent_turns, query_entities: query_entities.clone(), attempts: 0,
        };
        crate::memory_jobs::ensure_worker(bg_sink.clone());
        match sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
            Ok(pool) => {
                // A busy database must not lose the job, and with it the memory: the live
                // picture test met "database is locked" here once in ten runs (2026-12-10),
                // while the exchange was being written by its own task. A few tries.
                let mut queued = crate::memory_jobs::enqueue(&pool, &job).await;
                for wait_ms in [300u64, 800, 1500] {
                    if queued.is_ok() { break; }
                    tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
                    queued = crate::memory_jobs::enqueue(&pool, &job).await;
                }
                match queued {
                    Ok(id) => println!("[RUST] Memory job {} queued", id),
                    Err(e) => {
                        println!("[RUST] ⚠️ Could not queue the memory job: {}", e);
                        crate::memory_jobs::release_pictures(&job.session_id, &job.message);
                    }
                }
                pool.close().await;
            }
            Err(e) => {
                println!("[RUST] ⚠️ Could not open the database for the memory job: {}", e);
                crate::memory_jobs::release_pictures(&job.session_id, &job.message);
            }
        }
    }
 else {
        // Nothing was extracted for this exchange. Record why, so "103 sessions with no
        // memories" can be told apart into gate-refused vs. deliberately skipped.
        let reason = if mode_keeps_nothing { "mode_skipped" } else if effective_skip_memory { "skipped" } else if !memory_gate_passed { "gate_skipped" } else { "model_declined" };
        let sid = session_id.clone();
        tokio::spawn(async move {
            if let Ok(pool) = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await {
                crate::conversation_history::set_extraction_outcome(&pool, &sid, reason).await;
                pool.close().await;
            }
        });
    }

    // Return immediate response to user
    Ok(immediate_response)
}

// The legacy rule-based relationship detection code has been removed.
// Memory processing now happens entirely in the background task above.

#[tauri::command]
pub async fn run_ensemble(
    _app: tauri::AppHandle,
    message: String,
    models: Vec<String>,
    user_id: String,
    session_id: String,
    containment_mode: String,
    kb_enabled: Option<bool>,
    user_query: Option<String>,
    image_data: Option<Vec<crate::llm::ImageAttachment>>,
    coordinator: Option<String>,
) -> Result<serde_json::Value, String> {
    // Accepted for wire-contract parity with the frontend; ensemble does not yet
    // thread a session through. Do not rename to `_session_id` — see tests/command_contract.rs
    let _ = session_id;

    // HIPAA mode: a question, or attached file text, with an identifier in it is not
    // sent, as in generate_reply. The refusal is the error the Ensemble window shows.
    let is_hipaa = containment_mode.to_lowercase() == "hipaa";
    let mut phi_removed: crate::containment::PhiFound = Vec::new();
    if is_hipaa {
        let (_, found) = crate::containment::redact_phi(&message);
        if !found.is_empty() {
            println!("[Ensemble] 🛑 HIPAA: question not sent: {}", crate::containment::describe_phi(&found));
            crate::containment::audit_phi_refused("ensemble", &found);
            return Err(crate::containment::phi_refusal(&found));
        }
    }

    println!("\n╔══════════════════════════════════════════════════════════════╗");
    println!("║  🔀 ENSEMBLE REQUEST                                         ║");
    println!("╚══════════════════════════════════════════════════════════════╝");
    {
        // A picked photo once arrived as megabytes of text and went into the log whole
        // (2026-10-25): show the first 1,500 characters and the size.
        let n = message.chars().count();
        // HIPAA mode keeps the text out of the app log (2026-11-12): the length only.
        if is_hipaa { println!("▶ ({} characters; HIPAA mode)", n); }
        else if n > 1500 { println!("▶ {} … ({} characters)", message.chars().take(1500).collect::<String>(), n); } else { println!("▶ {}", message); }
    }
    println!("  Models: {}", models.join(", "));
    println!();
    println!("[Ensemble] Running multi-model ensemble with {} models", models.len());
    println!("[Ensemble] Containment mode: {}", containment_mode);

    if models.len() < 2 {
        return Err("Need at least 2 models for ensemble".to_string());
    }

    // Ensemble follows the containment mode in force, the same check a typed message
    // gets (Matt, 2026-11-10). Until then it checked nothing in any mode; only its
    // button was disabled, and only in Child mode. A refusal comes back as the error
    // the Ensemble window shows, so nothing is added to the conversation.
    let mut ensemble_warning: Option<String> = None;
    {
        let asked = user_query.as_deref().unwrap_or(&message).to_string();
        match crate::commands::safety::check_containment(asked, containment_mode.clone()).await {
            Ok(Some(m)) if m.starts_with("[WARN_ALLOW]") => {
                ensemble_warning = Some(m.trim_start_matches("[WARN_ALLOW]").trim().to_string());
            }
            Ok(Some(m)) => {
                println!("[Ensemble] 🛑 Refused by containment ({})", containment_mode);
                return Err(m.trim_start_matches("[BLOCK]").trim_start_matches("[GENTLE]").trim().to_string());
            }
            Ok(None) => {}
            // As in generate_reply: a check that could not run does not stop the question.
            Err(e) => println!("[Ensemble] ⚠️ Safety check failed: {}", e),
        }
    }

    // ENSEMBLE MODE: Lightweight research tool
    // - Includes: containment check, memory context, KB context, web search
    // - Excludes: memory storage, relationship detection

    // Model names read from user preferences (set in API Settings)
    let anthropic_model = std::env::var("ANTHROPIC_MODEL")
        .unwrap_or_else(|_| crate::llm::DEFAULT_ANTHROPIC_MODEL.to_string());
    let openai_model = std::env::var("OPENAI_MODEL")
        .unwrap_or_else(|_| crate::llm::DEFAULT_OPENAI_MODEL.to_string());
    let xai_model = std::env::var("XAI_MODEL")
        .unwrap_or_else(|_| crate::llm::DEFAULT_XAI_MODEL.to_string());
    let mistral_model = std::env::var("MISTRAL_MODEL")
        .unwrap_or_else(|_| "mistral-large-latest".to_string());

    // Determine coordinator model upfront: Anthropic > xAI > OpenAI > Mistral > custom > first local model
    // A local model (a file path) is never taken for a provider, whatever its path says.
    let coordinator_model = models.iter()
        .find(|m| !is_local_backend(m) && m.to_lowercase().contains("anthropic"))
        .or_else(|| models.iter().find(|m| !is_local_backend(m) && (m.to_lowercase().contains("xai") || m.to_lowercase().contains("grok"))))
        .or_else(|| models.iter().find(|m| !is_local_backend(m) && (m.to_lowercase().contains("openai") || m.to_lowercase().contains("gpt"))))
        .or_else(|| models.iter().find(|m| !is_local_backend(m) && m.to_lowercase().contains("mistral")))
        .or_else(|| models.iter().find(|m| m.to_lowercase() == "custom"))
        .unwrap_or(&models[0])
        .clone();
    // The person may pick the coordinator among the models in the run (2026-12-06, KI-124);
    // a pick is kept even when that model declines the question (crate::ensemble).
    let coordinator_chosen = coordinator.as_deref().map(|c| models.iter().any(|m| m == c)).unwrap_or(false);
    let coordinator_model = if coordinator_chosen { coordinator.clone().unwrap_or(coordinator_model) } else { coordinator_model };

    // Get database connection
    let database_url = crate::db::get_db_url();
    let db_pool = sqlx::SqlitePool::connect(&database_url)
        .await
        .map_err(|e| format!("Database connection failed: {}", e))?;

    // Use clean user_query for memory/KB search when a file is attached (message may contain file dump)
    let search_query = user_query.as_deref().unwrap_or(&message).to_string();

    // Lightweight context gathering (no storage, no relationships)

    // Extract entities from question for memory search (use spawn_blocking for CPU-intensive work)
    let message_for_nlp = search_query.clone();
    let query_entities = tokio::task::spawn_blocking(move || {
        let enhancer = crate::nlp_enhancer::NLPEnhancer::new();
        enhancer.extract_entities(&message_for_nlp)
    })
    .await
    .map_err(|e| format!("Entity extraction failed: {}", e))?;

    // Convert entities to strings for hybrid search
    let query_entity_strings: Vec<String> = query_entities.iter().map(|e| e.word.clone()).collect();

    // Generate embedding for hybrid search
    let message_for_embedding = search_query.clone();
    let query_embedding = tokio::task::spawn_blocking(move || {
        crate::llm::local_embeddings::generate_local_embedding(&message_for_embedding)
    })
    .await
    .map_err(|e| format!("Failed to run embedding task: {}", e))?
    .map_err(|e| format!("Failed to generate embedding: {}", e))?;
    let query_embeddings = embed_with_parts(query_embedding, &search_query).await;

    // Search for relevant memories using hybrid search
    let recalled_memories = crate::memory::hybrid_search_multi(
        &db_pool,
        &query_embeddings,
        query_entity_strings,
        &crate::memory::query_hints(&search_query),
        Some(&user_id),
        None, // No session filter - search all sessions
        None, // No namespace filter
        5     // Top 5 relevant memories
    )
    .await
    .unwrap_or_else(|e| {
        println!("[Ensemble] Memory search failed: {}", e);
        Vec::new()
    });
    // Apply a higher similarity threshold for ensemble to reduce noise
    let recalled_memories: Vec<_> = recalled_memories.into_iter()
        .filter(|m| m.similarity.unwrap_or(0.0) >= 0.50)
        .collect();
    println!("[Ensemble] {} memories above 0.50 threshold", recalled_memories.len());

    // Build context string from memories
    let mut context = String::new();

    if !recalled_memories.is_empty() {
        context.push_str("\n\n[BACKGROUND CONTEXT]\nThe following facts about the user may be relevant. Use this as silent background to inform your answer. Do not enumerate, list, or explicitly reference these items unless directly asked.\n\n");
        for mem in recalled_memories.iter() {
            context.push_str(&format!("- {}\n", mem.content));
        }
        context.push_str("[END BACKGROUND CONTEXT]\n");
    }

    // KB context (if enabled) — same wording rules as the single-model path
    if kb_enabled.unwrap_or(false) {
        match crate::kb_rag::search_kb_chunks(&db_pool, &user_id, &search_query, 8, false).await {
            Ok(kb_results) => {
                let built = crate::kb_prompt::build(&kb_results, 0.15, 5);
                println!("[Ensemble] KB outcome {:?} ({} chunks returned)", built.outcome, kb_results.len());
                context.push_str(&built.context);
            }
            Err(e) => println!("[Ensemble] KB search failed (non-fatal): {}", e),
        }
    }

    // HIPAA mode: recalled memories and Knowledge Base passages are cleaned too.
    if is_hipaa {
        let (clean, found) = crate::containment::redact_phi(&context);
        context = clean;
        crate::containment::merge_phi(&mut phi_removed, found);
        if !phi_removed.is_empty() {
            println!("[HIPAA] 🔒 Removed before the Ensemble model calls: {}", crate::containment::describe_phi(&phi_removed));
            crate::containment::audit_phi_removed("ensemble", &phi_removed);
        }
    }

    // Phase 0: Assess if question needs web search
    println!("[Ensemble] Phase 0: Assessing if question needs web search");

    let assessment_prompt = format!(
        "Question: \"{}\"\n\n\
        Does this question require CURRENT, UP-TO-DATE information that may have changed recently?\n\n\
        Examples that need web search:\n\
        - Latest version of software/library (\"What is the latest version of React?\")\n\
        - Current events, news, or recent developments\n\
        - Current prices, statistics, or numbers that change over time\n\
        - Recent releases, updates, or announcements\n\n\
        Examples that DON'T need web search:\n\
        - Conceptual questions (\"How does async/await work?\")\n\
        - Historical facts with fixed dates (\"When was Python created?\")\n\
        - How-to questions about established technology\n\
        - Opinion or advice questions\n\n\
        Respond with ONLY:\n\
        - 'NO' if the question can be answered with existing knowledge\n\
        - 'YES: <brief search query>' if current information is needed\n\n\
        Example: 'YES: React latest stable version 2026'",
        message
    );

    let engine = crate::conversation_engine::ConversationEngine::new();
    let assessment_full_prompt = engine.build_prompt(&assessment_prompt, None, None, true, None);

    // Use coordinator to assess
    let coordinator_local = is_local_backend(&coordinator_model);
    let needs_search = if !coordinator_local && coordinator_model.to_lowercase().contains("anthropic") {
        let api_key = std::env::var("ANTHROPIC_API_KEY").unwrap_or_default();
        if !api_key.is_empty() {
            let messages = vec![crate::llm::Message { role: "user".to_string(), content: assessment_full_prompt.clone() }];
            crate::llm::anthropic::send_message(&api_key, &anthropic_model, messages, None, Some(256), None)
                .await.map(|r| r.content).ok()
        } else { None }
    } else if !coordinator_local && (coordinator_model.to_lowercase().contains("openai") || coordinator_model.to_lowercase().contains("gpt")) {
        let api_key = std::env::var("OPENAI_API_KEY").unwrap_or_default();
        if !api_key.is_empty() {
            let messages = vec![crate::llm::Message { role: "user".to_string(), content: assessment_full_prompt.clone() }];
            crate::llm::openai::send_message(&api_key, &openai_model, messages, Some(256), None)
                .await.map(|r| r.content).ok()
        } else { None }
    } else if !coordinator_local && (coordinator_model.to_lowercase().contains("xai") || coordinator_model.to_lowercase().contains("grok")) {
        let api_key = std::env::var("XAI_API_KEY").unwrap_or_default();
        if !api_key.is_empty() {
            let messages = vec![crate::llm::Message { role: "user".to_string(), content: assessment_full_prompt.clone() }];
            crate::llm::xai::send_message(&api_key, &xai_model, messages, Some(256), None)
                .await.map(|r| r.content).ok()
        } else { None }
    } else if !coordinator_local && coordinator_model.to_lowercase().contains("mistral") {
        let api_key = std::env::var("MISTRAL_API_KEY").unwrap_or_default();
        if !api_key.is_empty() {
            let messages = vec![crate::llm::Message { role: "user".to_string(), content: assessment_full_prompt.clone() }];
            crate::llm::openai::send_message_streaming(&api_key, &mistral_model, messages, Some(256), None, "https://api.mistral.ai/v1/chat/completions", crate::llm::openai::default_client(false), |_| {})
                .await.map(|r| r.content).ok()
        } else { None }
    } else if coordinator_model.to_lowercase() == "custom" {
        let base_url = std::env::var("CUSTOM_API_URL").unwrap_or_default();
        let model_name = std::env::var("CUSTOM_MODEL").unwrap_or_default();
        let api_key = std::env::var("CUSTOM_API_KEY").unwrap_or_default();
        if !base_url.is_empty() && !model_name.is_empty() {
            let api_url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
            let messages = vec![crate::llm::Message { role: "user".to_string(), content: assessment_full_prompt.clone() }];
            let custom_client = build_custom_client(&base_url).await;
            crate::llm::openai::send_message_streaming(&api_key, &model_name, messages, Some(256), None, &api_url, custom_client, |_| {})
                .await.map(|r| r.content).ok()
        } else { None }
    } else {
        None
    };

    // If assessment says yes, do web search
    let mut search_results_text = String::new();
    let mut search_results_json = serde_json::Value::Null;

    if let Some(assessment) = needs_search {
        if assessment.to_uppercase().starts_with("YES") {
            println!("[Ensemble] 🔍 Question needs current information");

            // Extract search query from assessment (format: "YES: query here")
            // Take text after "YES:" but stop at first newline or period (to avoid extra explanation)
            let search_query = if assessment.contains(':') {
                let after_colon = assessment.split(':').nth(1).unwrap_or(&message);
                // Stop at first newline, period, or "because" to get just the query
                let query = after_colon
                    .split('\n').next().unwrap_or(after_colon)
                    .split('.').next().unwrap_or(after_colon)
                    .split(" because").next().unwrap_or(after_colon)
                    .split(" The ").next().unwrap_or(after_colon)
                    .trim();
                query
            } else {
                &message
            };

            println!("[Ensemble] 🔍 Searching web for: {}", search_query);

            // Trigger web search with 5-second timeout
            match tokio::time::timeout(
                std::time::Duration::from_secs(5),
                crate::web_search::search(search_query, 3, None)
            ).await {
                Ok(Ok(search_response)) => {
                    println!("[Ensemble] ✅ Got {} search results", search_response.num_results);
                    search_results_text = format!("\n\n[CURRENT INFORMATION FROM WEB SEARCH - Use this to answer the question with up-to-date facts]\nQuery: \"{}\"\n\n", search_query);
                    for (idx, result) in search_response.results.iter().take(3).enumerate() {
                        search_results_text.push_str(&format!(
                            "Source {}: {}\n{}\n{}\n\n",
                            idx + 1,
                            result.title,
                            result.url,
                            result.snippet
                        ));
                    }
                    // Store search results for UI display
                    search_results_json = serde_json::to_value(&search_response).unwrap_or(serde_json::Value::Null);
                }
                Ok(Err(e)) => {
                    println!("[Ensemble] ⚠️ Web search failed: {}", e);
                }
                Err(_) => {
                    println!("[Ensemble] ⚠️ Web search timed out");
                }
            }
        } else {
            println!("[Ensemble] ✅ Question can be answered with existing knowledge");
        }
    }

    // Phase 1: Get responses from all models (direct API calls - no memory storage, no web search capability)
    println!("[Ensemble] Phase 1: Collecting responses from {} models", models.len());
    // Build complete prompt with context + question + search results
    let mut full_question = String::new();

    // Add memories and KB context first
    if !context.is_empty() {
        full_question.push_str(&context);
        full_question.push_str("\n\n");
    }

    // Add web search results if available
    if !search_results_text.is_empty() {
        full_question.push_str(&search_results_text);
        full_question.push_str("\n\n");
    }

    // Add the actual question
    full_question.push_str(&format!("Question: {}", message));

    // Call all models in parallel
    let model_futures: Vec<_> = models.iter().map(|model_backend| {
        let model_backend = model_backend.clone();
        let full_question = full_question.clone();
        let anthropic_model = anthropic_model.clone();
        let openai_model = openai_model.clone();
        let xai_model = xai_model.clone();
        let mistral_model = mistral_model.clone();
        let image_data = image_data.clone();

        async move {
            println!("[Ensemble] Querying model: {}", model_backend);
            let result: Result<String, String> = async {
                let member_local = is_local_backend(&model_backend);
                if !member_local && model_backend.to_lowercase().contains("anthropic") {
                    let api_key = std::env::var("ANTHROPIC_API_KEY").unwrap_or_default();
                    if api_key.is_empty() { return Err("ANTHROPIC_API_KEY not set".to_string()); }
                    if let Some(ref imgs) = image_data {
                        crate::llm::anthropic::send_vision_streaming(
                            &api_key, &anthropic_model, &full_question, imgs, None, Some(4096), |_| {}
                        ).await.map(|r| r.content).map_err(|e| e.to_string())
                    } else {
                        let messages = vec![crate::llm::Message { role: "user".to_string(), content: full_question.clone() }];
                        crate::llm::anthropic::send_message(&api_key, &anthropic_model, messages, None, Some(4096), None)
                            .await.map(|r| r.content).map_err(|e| e.to_string())
                    }
                } else if !member_local && (model_backend.to_lowercase().contains("openai") || model_backend.to_lowercase().contains("gpt")) {
                    let api_key = std::env::var("OPENAI_API_KEY").unwrap_or_default();
                    if api_key.is_empty() { return Err("OPENAI_API_KEY not set".to_string()); }
                    if let Some(ref imgs) = image_data {
                        crate::llm::openai::send_vision_streaming(
                            &api_key, &openai_model, &full_question, imgs,
                            "https://api.openai.com/v1/chat/completions", |_| {}
                        ).await.map(|r| r.content).map_err(|e| e.to_string())
                    } else {
                        let messages = vec![crate::llm::Message { role: "user".to_string(), content: full_question.clone() }];
                        crate::llm::openai::send_message(&api_key, &openai_model, messages, Some(4096), None)
                            .await.map(|r| r.content).map_err(|e| e.to_string())
                    }
                } else if !member_local && (model_backend.to_lowercase().contains("xai") || model_backend.to_lowercase().contains("grok")) {
                    let api_key = std::env::var("XAI_API_KEY").unwrap_or_default();
                    if api_key.is_empty() { return Err("XAI_API_KEY not set".to_string()); }
                    if let Some(ref imgs) = image_data {
                        crate::llm::openai::send_vision_streaming(
                            &api_key, &xai_model, &full_question, imgs,
                            "https://api.x.ai/v1/chat/completions", |_| {}
                        ).await.map(|r| r.content).map_err(|e| e.to_string())
                    } else {
                        let messages = vec![crate::llm::Message { role: "user".to_string(), content: full_question.clone() }];
                        crate::llm::xai::send_message(&api_key, &xai_model, messages, Some(4096), None)
                            .await.map(|r| r.content).map_err(|e| e.to_string())
                    }
                } else if !member_local && model_backend.to_lowercase().contains("mistral") {
                    let api_key = std::env::var("MISTRAL_API_KEY").unwrap_or_default();
                    if api_key.is_empty() { return Err("MISTRAL_API_KEY not set".to_string()); }
                    if let Some(ref imgs) = image_data {
                        crate::llm::openai::send_vision_streaming(
                            &api_key, &mistral_model, &full_question, imgs,
                            "https://api.mistral.ai/v1/chat/completions", |_| {}
                        ).await.map(|r| r.content).map_err(|e| e.to_string())
                    } else {
                        let messages = vec![crate::llm::Message { role: "user".to_string(), content: full_question.clone() }];
                        crate::llm::openai::send_message_streaming(&api_key, &mistral_model, messages, Some(4096), None, "https://api.mistral.ai/v1/chat/completions", crate::llm::openai::default_client(false), |_| {})
                            .await.map(|r| r.content).map_err(|e| e.to_string())
                    }
                } else if model_backend.to_lowercase() == "custom" {
                    let base_url = std::env::var("CUSTOM_API_URL")
                        .map_err(|_| "Custom endpoint not configured. Add it in API Settings.".to_string())?;
                    let model_name = std::env::var("CUSTOM_MODEL")
                        .map_err(|_| "No model selected for custom endpoint.".to_string())?;
                    let api_key = std::env::var("CUSTOM_API_KEY").unwrap_or_default();
                    let api_url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
                    let messages = vec![crate::llm::Message { role: "user".to_string(), content: full_question.clone() }];
                    let custom_client = build_custom_client(&base_url).await;
                    crate::llm::openai::send_message_streaming(
                        &api_key, &model_name, messages, Some(2048), None, &api_url, custom_client, |_| {}
                    ).await.map(|r| r.content).map_err(|e| format!("Custom endpoint error: {} — is Ollama running?", e))
                } else {
                    if image_data.is_some() {
                        return Err("Image attachments are not supported with local models.".to_string());
                    }
                    if !std::path::Path::new(&model_backend).exists() {
                        return Err(format!("Local model file not found: {}", model_backend));
                    }
                    let model_path = model_backend.clone();
                    let question = full_question.clone();
                    let result = tokio::task::spawn_blocking(move || {
                        let messages = vec![crate::llm::Message { role: "user".to_string(), content: question }];
                        crate::llm::local_models::generate_with_local_model(&model_path, messages, Some(512), None)
                    }).await.map_err(|e| format!("Local model task failed: {}", e))?;
                    result.map(|r| r.content).map_err(|e| e.to_string())
                }
            }.await;
            (model_backend, result)
        }
    }).collect();

    let phase1_results = futures::future::join_all(model_futures).await;

    let individual_responses: Vec<serde_json::Value> = phase1_results.into_iter().map(|(model, result)| {
        match result {
            Ok(response) => serde_json::json!({
                "model": model,
                "response": response,
                "success": true
            }),
            Err(e) => {
                println!("[Ensemble] Model {} failed: {}", model, e);
                serde_json::json!({
                    "model": model,
                    "response": format!("Error: {}", e),
                    "success": false
                })
            }
        }
    }).collect();

    // Filter successful responses
    let successful_responses: Vec<&serde_json::Value> = individual_responses
        .iter()
        .filter(|r| r["success"].as_bool().unwrap_or(false))
        .collect();

    if successful_responses.is_empty() {
        return Err("All models failed to respond. Check your API keys and connections.".to_string());
    }
    if successful_responses.len() < 2 {
        // Only 1 model responded — log which ones failed and continue with synthesis
        let failed: Vec<&str> = individual_responses.iter()
            .filter(|r| !r["success"].as_bool().unwrap_or(false))
            .map(|r| r["model"].as_str().unwrap_or("unknown"))
            .collect();
        println!("[Ensemble] Warning: only 1 model succeeded. Failed: {:?}. Proceeding with single response.", failed);
    }

    // Who answered and who declined, counted by the app from the wording (KI-124: the
    // coordinator once reported "all models decline" when one had answered). A model that
    // declined does not write the combined answer when another answered, unless it was picked.
    let replies: Vec<(String, String)> = successful_responses.iter()
        .map(|r| (r["model"].as_str().unwrap_or("").to_string(), r["response"].as_str().unwrap_or("").to_string()))
        .collect();
    let count = crate::ensemble::tally(&replies);
    let usual_coordinator = coordinator_model.clone();
    let coordinator_model = crate::ensemble::synthesizer(&usual_coordinator, coordinator_chosen, &count);
    let coordinator_local = is_local_backend(&coordinator_model);
    let coordinator_switched = coordinator_model != usual_coordinator;
    if !count.declined.is_empty() {
        println!("[Ensemble] Answered: [{}]; declined: [{}]", count.answered.join(", "), count.declined.join(", "));
    }
    if coordinator_switched {
        println!("[Ensemble] {} declined the question; the combined answer is written by {}", usual_coordinator, coordinator_model);
    }

    // Phase 2: Synthesis - Coordinator combines all responses
    println!("[Ensemble] Phase 2: Synthesizing best answer");
    println!("[Ensemble] Using coordinator model: {}", coordinator_model);

    // Build synthesis prompt with all responses
    let mut synthesis_prompt = format!("Original Question: {}\n\n", message);

    // Note if web search was performed
    if !search_results_text.is_empty() {
        synthesis_prompt.push_str("[Note: Models were provided with current web search results]\n\n");
    }

    synthesis_prompt.push_str("AGENT RESPONSES:\n");
    for (idx, response) in successful_responses.iter().enumerate() {
        let model = response["model"].as_str().unwrap_or("unknown");
        let answer = response["response"].as_str().unwrap_or("");
        synthesis_prompt.push_str(&format!("\nModel {} ({}):\n{}\n", idx + 1, model, answer));
    }

    synthesis_prompt.push_str("\n\nYou are the ensemble coordinator. Your job is to EVALUATE the responses and produce the best answer, NOT to average them.\n\n");
    synthesis_prompt.push_str("PROCESS:\n");
    synthesis_prompt.push_str("1. Identify where models AGREE (high confidence), DISAGREE (choose the better-supported position), or where one adds unique important detail\n");
    synthesis_prompt.push_str("2. Multi-model agreement = more reliable. When models disagree on specific facts (dates, APIs, library names, etc.) with no clear winner: state it's uncertain or omit if not essential\n");
    synthesis_prompt.push_str("3. Do NOT introduce new specific facts (library names, file paths, versions, API endpoints, product names) that don't appear in ANY response\n");
    synthesis_prompt.push_str("4. Prefer conservative, privacy-preserving, local-first approaches when multiple options exist\n");
    synthesis_prompt.push_str("5. Be concise but accurate - prioritize correctness over brevity\n");
    synthesis_prompt.push_str("6. CRITICAL - Time-sensitive and version-specific claims:\n");
    synthesis_prompt.push_str("   - If the question asks about future dates (e.g., '2026') or versions beyond your training data, treat ALL specific version numbers, release years, and named future features as POTENTIALLY SPECULATIVE\n");
    synthesis_prompt.push_str("   - Be especially cautious about: specific version numbers (e.g., 'WebAssembly 3.0'), exact future release years, named standards or products that may not exist yet\n");
    synthesis_prompt.push_str("   - Do NOT treat multi-model consensus on these future details as proof they are correct - models can share the same hallucination\n");
    synthesis_prompt.push_str("   - Either OMIT speculative version/date claims from your answer, OR explicitly mark them as 'models suggest... but this may be speculative'\n");
    synthesis_prompt.push_str("   - You SHOULD still provide timeless, practical guidance (e.g., 'when to use X vs Y') even if specific future details are uncertain\n\n");
    synthesis_prompt.push_str(crate::ensemble::rules_for_coordinator(&count).trim_start_matches('\n'));
    synthesis_prompt.push_str("\nOUTPUT FORMAT (required):\n\n");
    synthesis_prompt.push_str("**CONSENSUS & UNCERTAINTY** (2-4 brief bullets):\n");
    synthesis_prompt.push_str("- Strong consensus (verified or timeless): [facts all models agree on that are well-supported]\n");
    synthesis_prompt.push_str("- Uncertain/speculative claims: [version numbers, future dates, or details that may be hallucinated - mark as speculative]\n");
    synthesis_prompt.push_str("- Key disagreements: [where models differ on approach, opinion, or trade-offs]\n\n");
    synthesis_prompt.push_str("**SYNTHESIZED ANSWER:**\n");
    synthesis_prompt.push_str("[Your unified answer here, incorporating consensus and resolving disagreements]\n\n");
    synthesis_prompt.push_str("Keep the consensus section brief (2-3 bullets total). Do not copy verbatim - synthesize into a unified voice.\n\n");
    synthesis_prompt.push_str("Provide your synthesis directly without any system markers or requests:");

    // For synthesis, we skip ALL pre-checks and memory search - just get the LLM response
    // Build the prompt directly without memory context
    let engine = crate::conversation_engine::ConversationEngine::new();
    let full_prompt = engine.build_prompt(&synthesis_prompt, None, None, true, None);

    // Call LLM directly without all the overhead
    let reply_text = if !coordinator_local && coordinator_model.to_lowercase().contains("anthropic") {
        let api_key = std::env::var("ANTHROPIC_API_KEY")
            .map_err(|_| "ANTHROPIC_API_KEY not set".to_string())?;
        let messages = vec![crate::llm::Message { role: "user".to_string(), content: full_prompt }];
        crate::llm::anthropic::send_message_streaming(&api_key, &anthropic_model, messages, None, Some(4096), None, |_| {})
            .await.map_err(|e| e.to_string())?.content
    } else if !coordinator_local && (coordinator_model.to_lowercase().contains("xai") || coordinator_model.to_lowercase().contains("grok")) {
        let api_key = std::env::var("XAI_API_KEY")
            .map_err(|_| "XAI_API_KEY not set".to_string())?;
        let messages = vec![crate::llm::Message { role: "user".to_string(), content: full_prompt }];
        let response = crate::llm::xai::send_message(&api_key, &xai_model, messages, Some(4096), None)
            .await.map_err(|e| e.to_string())?;
        response.content
    } else if !coordinator_local && (coordinator_model.to_lowercase().contains("openai") || coordinator_model.to_lowercase().contains("gpt")) {
        let api_key = std::env::var("OPENAI_API_KEY")
            .map_err(|_| "OPENAI_API_KEY not set".to_string())?;
        let messages = vec![crate::llm::Message { role: "user".to_string(), content: full_prompt }];
        let response = crate::llm::openai::send_message(&api_key, &openai_model, messages, Some(4096), None)
            .await.map_err(|e| e.to_string())?;
        response.content
    } else if !coordinator_local && coordinator_model.to_lowercase().contains("mistral") {
        let api_key = std::env::var("MISTRAL_API_KEY")
            .map_err(|_| "MISTRAL_API_KEY not set".to_string())?;
        let messages = vec![crate::llm::Message { role: "user".to_string(), content: full_prompt }];
        crate::llm::openai::send_message_streaming(&api_key, &mistral_model, messages, Some(4096), None, "https://api.mistral.ai/v1/chat/completions", crate::llm::openai::default_client(false), |_| {})
            .await.map_err(|e| e.to_string())?.content
    } else if coordinator_model.to_lowercase() == "custom" {
        let base_url = std::env::var("CUSTOM_API_URL")
            .map_err(|_| "Custom endpoint not configured".to_string())?;
        let model_name = std::env::var("CUSTOM_MODEL")
            .map_err(|_| "No model selected for custom endpoint".to_string())?;
        let api_key = std::env::var("CUSTOM_API_KEY").unwrap_or_default();
        let api_url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
        let messages = vec![crate::llm::Message { role: "user".to_string(), content: full_prompt }];
        let custom_client = build_custom_client(&base_url).await;
        crate::llm::openai::send_message_streaming(&api_key, &model_name, messages, Some(4096), None, &api_url, custom_client, |_| {})
            .await.map_err(|e| e.to_string())?.content
    } else {
        // Local model coordinator — enables fully offline ensemble
        println!("[Ensemble] Using local model as coordinator: {}", coordinator_model);
        let model_path = if coordinator_model.ends_with(".gguf") {
            coordinator_model.clone()
        } else {
            crate::llm::local_models::resolve_default_model_path()
                .map_err(|e| e.to_string())?
        };
        let messages = vec![crate::llm::Message {
            role: "user".to_string(),
            content: full_prompt,
        }];
        let model_path_clone = model_path.clone();
        let response = tokio::task::spawn_blocking(move || {
            crate::llm::local_models::generate_with_local_model(&model_path_clone, messages, Some(2048), None)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
        response.content
    };

    // A Sovereign warning, and what HIPAA mode removed, go in front of the answer.
    let mut notes: Vec<String> = Vec::new();
    if let Some(w) = ensemble_warning { notes.push(w); }
    if !phi_removed.is_empty() {
        notes.push(format!("🔒 HIPAA mode removed {} from the shared context before the models saw this.", crate::containment::describe_phi(&phi_removed)));
    }
    // The app's own count goes above the combined answer, and an answer the combined one
    // dropped goes under it, unchanged (crate::ensemble).
    if let Some(line) = crate::ensemble::tally_line(&count) { notes.push(line); }
    let reply_text = match crate::ensemble::kept_answer(&reply_text, &count, &replies) {
        Some(kept) => { println!("[Ensemble] The combined answer declined; the answer given is added under it"); format!("{}\n\n{}", reply_text, kept) }
        None => reply_text,
    };
    let synthesized_response = if notes.is_empty() { reply_text } else { format!("{}\n\n{}", notes.join("\n\n"), reply_text) };

    // Every run is filed in the standing Ensemble thread before the window sees it
    // (2026-11-18), so a window closed by accident loses nothing: "Earlier" in the window
    // reads it back, on every synced device. A failure to save is logged, not returned,
    // since the answer itself is in hand.
    {
        let standing = format!("{}{}", super::conversation::ENSEMBLE_PREFIX, user_id);
        let asked = user_query.as_deref().unwrap_or(&message);
        if let Err(e) = super::conversation::log_ensemble_exchange(
            &db_pool, &standing, &user_id, asked, &synthesized_response, &models, &containment_mode,
            &coordinator_model, &serde_json::Value::Array(individual_responses.clone()), &search_results_json,
        ).await {
            eprintln!("[Ensemble] ⚠️ {}", e);
        }
    }

    // Clean up database connection
    db_pool.close().await;

    println!("[Ensemble] Ensemble complete!");

    Ok(serde_json::json!({
        "individual_responses": individual_responses,
        "synthesized_response": synthesized_response,
        "coordinator_model": coordinator_model,
        "coordinator_switched_from": if coordinator_switched { serde_json::Value::String(usual_coordinator.clone()) } else { serde_json::Value::Null },
        "answered": count.answered,
        "declined": count.declined,
        "models_used": models.len(),
        "successful_models": successful_responses.len(),
        "search_results": search_results_json
    }))
}

/// The explicit "Remember:" command. Returns the text after the keyword,
/// trimmed, or `None` when the message is not a Remember command.
///
/// Accepted forms, all case-insensitive:
/// - typed: `Remember: ...`
/// - spoken: `remember colon ...` — dictation never produces punctuation, so
///   the user says the word "colon". The offline Vosk model does not know
///   that word well and has transcribed it as "cohen" and "call and" in real
///   use (OnePlus, 2026-09-07: "remember cohen the gate code is..." was stored
///   as a memory about someone named Cohen). The spelling variants below are
///   the ones seen or phonetically adjacent; each must be followed by a space
///   or end of text so "remember colonial history" is not a command.
/// - punctuation right after the keyword is ignored ("Remember colon, the...").
pub fn explicit_remember(query: &str) -> Option<String> {
    const SPOKEN_COLON: [&str; 8] = [
        "colon", "colin", "collin", "cohen", "colan", "call and", "call in", "call on",
    ];
    let trimmed = query.trim();
    let lower = trimmed.to_ascii_lowercase();

    // Typed form: "remember:" with anything after.
    if let Some(rest) = lower.strip_prefix("remember:") {
        let rest_start = trimmed.len() - rest.len();
        return Some(trimmed[rest_start..].trim().to_string());
    }

    // Spoken form: "remember" + one of the colon spellings + separator. Dictation
    // often puts a comma after "remember" ("remember, colon the ferry runs hourly"),
    // and that comma made the whole command invisible: the request went to the model
    // as chat and the extractor stored its own paraphrase instead of the words said
    // (Matt, 2026-10-07, "User noted that the ferry runs hourly in summer").
    let after_remember = match lower.strip_prefix("remember") {
        Some(r) if r.starts_with(char::is_whitespace) || r.starts_with([',', '.', ';']) => {
            r.trim_start_matches(|c: char| c.is_whitespace() || c == ',' || c == '.' || c == ';')
        }
        _ => return None,
    };
    for variant in SPOKEN_COLON {
        if let Some(rest) = after_remember.strip_prefix(variant) {
            // A space or sentence punctuation may follow; an apostrophe may not,
            // so "remember cohen's birthday" stays an ordinary sentence.
            const SEPARATORS: [char; 6] = [',', '.', ';', ':', '!', '?'];
            let separated = rest.is_empty()
                || rest.starts_with(char::is_whitespace)
                || rest.starts_with(SEPARATORS);
            if !separated {
                continue;
            }
            let rest_start = trimmed.len() - rest.len();
            let content = trimmed[rest_start..]
                .trim_start_matches(|c: char| SEPARATORS.contains(&c) || c.is_whitespace())
                .trim_end()
                .to_string();
            return Some(content);
        }
    }
    None
}

/// "…enjoy the game. MEMORY: no" → (false, "…enjoy the game."). The marker must be the
/// last thing on the line, preceded by real text; a line that is only the marker is the
/// own-line case handled before this. Case-insensitive; markdown and end punctuation
/// around the marker are ignored.
pub(crate) fn split_inline_memory_marker(line: &str) -> Option<(bool, String)> {
    let lower = line.to_lowercase();
    let key_pos = ["memory", "remember"].iter()
        .filter_map(|k| lower.rfind(k).map(|p| (p, k.len())))
        .max_by_key(|(p, _)| *p)?;
    let (pos, klen) = key_pos;
    // A separator is required: "I remember no such thing" is prose, "MEMORY: no" is the marker.
    let tail = lower[pos + klen..].trim_start_matches(|c: char| matches!(c, ' ' | '*' | '_' | '`'));
    if !tail.starts_with(|c: char| matches!(c, ':' | '-' | '—')) { return None; }
    let after = tail
        .trim_start_matches(|c: char| matches!(c, ':' | ' ' | '-' | '—' | '*' | '_' | '`'))
        .trim_end_matches(|c: char| matches!(c, '.' | '!' | ' ' | '*' | '_' | '`' | ')' | ']'));
    let flag = match after { "yes" => true, "no" => false, _ => return None };
    let before = line[..pos].trim_end_matches(|c: char| matches!(c, '*' | '_' | '`' | '(' | '[' | ' ' | '-' | '—' | '|'));
    let before = before.trim_end();
    if before.is_empty() { return None; }
    Some((flag, before.to_string()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn clock_lines_in_the_history_are_handed_over_as_app_actions() {
        use super::history_turn_for_model as h;
        assert_eq!(h("assistant", "⏰ Alarm set for 8 15 AM."), "[Zynkbot's own clock did this, not you: Alarm set for 8 15 AM.]");
        assert_eq!(h("assistant", "⏱️ Timer set for ten minutes."), "[Zynkbot's own clock did this, not you: Timer set for ten minutes.]");
        assert_eq!(h("assistant", "The 7 30 AM alarm is cancelled."), "[Zynkbot's own clock did this, not you: The 7 30 AM alarm is cancelled.]");
        assert_eq!(h("assistant", "The 7 30 AM alarm is canceled."), "[Zynkbot's own clock did this, not you: The 7 30 AM alarm is canceled.]");
        assert_eq!(h("assistant", "Timer canceled."), "[Zynkbot's own clock did this, not you: Timer canceled.]");
        assert_eq!(h("assistant", "Stopwatch started."), "[Zynkbot's own clock did this, not you: Stopwatch started.]");
        // The model's own words, and the user's, pass through untouched.
        assert_eq!(h("assistant", "You drive a blue Subaru Outback."), "You drive a blue Subaru Outback.");
        assert_eq!(h("user", "Alarm set for 8 15 AM."), "Alarm set for 8 15 AM.");
        assert_eq!(h("assistant", "The timer on the oven is broken, you said."), "The timer on the oven is broken, you said.");
    }

    #[test]
    fn inline_memory_marker_is_cut_off_the_last_line() {
        use super::split_inline_memory_marker as s;
        assert_eq!(s("Enjoy the game tonight. MEMORY: no"), Some((false, "Enjoy the game tonight.".to_string())));
        assert_eq!(s("Got it, I'll keep that in mind. **MEMORY: yes**"), Some((true, "Got it, I'll keep that in mind.".to_string())));
        assert_eq!(s("Sure thing — Memory: No."), Some((false, "Sure thing".to_string())));
        assert_eq!(s("MEMORY: no"), None, "the own-line case is not this helper's");
        assert_eq!(s("I remember no such thing."), None);
        assert_eq!(s("I remember no."), None);
        assert_eq!(s("Working memory: yesterday's list is gone."), None);
    }

    #[test]
    fn web_search_marker_keeps_text_on_both_sides() {
        use super::strip_web_search_marker as strip;
        assert_eq!(strip("WEB_SEARCH_NEEDED: weather in Rutland"), "");
        assert_eq!(strip("Web search needed: \"current weather in Lima, Peru\""), "");
        assert_eq!(strip("**WEB_SEARCH_NEEDED**: news today"), "");
        assert_eq!(super::find_web_search_marker("Web search needed: \"weather\"").map(|(a, b)| (a, &"Web search needed: \"weather\""[b..])), Some((0, "\"weather\"")));
        assert_eq!(strip("WEB_SEARCH_NEEDED: weather\n"), "");
        assert_eq!(strip("Here is what I know.\n\nWEB_SEARCH_NEEDED: q"), "Here is what I know.");
        assert_eq!(strip("WEB_SEARCH_NEEDED: q\n\nMeanwhile, a draft:\nDear Senator"), "Meanwhile, a draft:\nDear Senator");
        assert_eq!(strip("First part.\nWEB_SEARCH_NEEDED: q\nSecond part."), "First part.\n\nSecond part.");
        assert_eq!(strip("No marker at all"), "No marker at all");
    }

    #[test]
    fn a_reply_that_only_announces_the_search_is_not_kept() {
        assert!(super::is_search_announcement("This needs current information I don't have reliably stored, so let me flag it for a search."));
        assert!(super::is_search_announcement("Let me look that up for you."));
        assert!(super::is_search_announcement("I'll search for the latest on that.\n"));
        assert!(!super::is_search_announcement("The capital of Peru is Lima. Let me search for the current weather there."));
        assert!(!super::is_search_announcement("Bohmian mechanics keeps definite positions."));
        assert!(!super::is_search_announcement(""));
    }

    use super::explicit_remember;

    #[test]
    fn a_dictated_comma_after_remember_still_makes_it_a_command() {
        assert_eq!(explicit_remember("remember, colon the ferry runs hourly in summer").as_deref(), Some("the ferry runs hourly in summer"));
        assert_eq!(explicit_remember("Remember. colon, the spare key is with Priya").as_deref(), Some("the spare key is with Priya"));
        assert_eq!(explicit_remember("remember colon the library card expires in march").as_deref(), Some("the library card expires in march"));
        assert!(explicit_remember("remember, we talked about colons in grammar").is_none());
    }

    #[test]
    fn remember_keyword_is_case_insensitive() {
        assert_eq!(explicit_remember("Remember: I park on level 3").as_deref(), Some("I park on level 3"));
        assert_eq!(explicit_remember("remember: I park on level 3").as_deref(), Some("I park on level 3"));
        assert_eq!(explicit_remember("REMEMBER: I park on level 3").as_deref(), Some("I park on level 3"));
        assert_eq!(explicit_remember("  ReMeMbEr:   spaced out  ").as_deref(), Some("spaced out"));
    }

    #[test]
    fn spoken_remember_colon_from_dictation_works_too() {
        assert_eq!(explicit_remember("remember colon i park on level three").as_deref(), Some("i park on level three"));
        assert_eq!(explicit_remember("Remember colon the gate code is four two one").as_deref(), Some("the gate code is four two one"));
        assert_eq!(explicit_remember("remember colon").as_deref(), Some(""));
    }

    #[test]
    fn vosk_misspellings_of_colon_are_accepted() {
        // Both transcripts are verbatim from the OnePlus log, 2026-09-07.
        assert_eq!(explicit_remember("remember cohen the gate code is for to one").as_deref(), Some("the gate code is for to one"));
        assert_eq!(explicit_remember("remember call and i park on level three").as_deref(), Some("i park on level three"));
        assert_eq!(explicit_remember("remember colin my locker is twelve").as_deref(), Some("my locker is twelve"));
    }

    #[test]
    fn punctuation_after_the_keyword_is_ignored() {
        assert_eq!(explicit_remember("Remember colon, the gate code is 9247.").as_deref(), Some("the gate code is 9247."));
        assert_eq!(explicit_remember("Remember:  the cat is grey").as_deref(), Some("the cat is grey"));
    }

    #[test]
    fn remember_without_a_colon_is_an_ordinary_message() {
        assert!(explicit_remember("remember my birthday").is_none());
        assert!(explicit_remember("Do you remember: the cat?").is_none());
        assert!(explicit_remember("remember colonial history for me").is_none());
        assert!(explicit_remember("remember cohen's birthday is in may").is_none());
        assert!(explicit_remember("remembering colon cancer risks").is_none());
        assert!(explicit_remember("i remember colon the gate").is_none());
        assert!(explicit_remember("").is_none());
    }

    #[test]
    fn remember_with_nothing_after_it_is_empty_not_none() {
        assert_eq!(explicit_remember("Remember:").as_deref(), Some(""));
    }
}

/// Recognise a fact-extraction marker line tolerantly (KI-049). Returns the text after the
/// marker; empty when the label stands alone and the fact follows on the next line.
/// Accepts the canonical `MEMORY_EXTRACT:` and what small local models actually write:
/// True when a reply before a search only says that it is going to search ("This needs
/// current information, so let me flag it for a search."): every sentence is about the
/// search and there is no answer in it to keep (2026-11-30). A partial answer followed by
/// "let me search for the rest" is kept, since its first sentence carries content.
pub fn is_search_announcement(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 300 { return false; }
    let cues = ["search", "look that up", "look it up", "look this up", "look up", "look online", "check the web", "check online", "flag", "current information", "up-to-date", "up to date", "latest information", "real-time", "real time"];
    t.split(|c: char| matches!(c, '.' | '!' | '?' | '\n'))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .all(|s| { let l = s.to_lowercase(); cues.iter().any(|c| l.contains(c)) })
}

/// The reply without its `WEB_SEARCH_NEEDED: query` line. The marker and the rest of its
/// line go; text before it and text after it are both kept, joined by a blank line.
/// A reply that was only the marker becomes empty.
/// Where the web-search marker starts and where its query begins, if a reply has one.
/// Accepts `WEB_SEARCH_NEEDED:` and the ways small models write it: any case, spaces or
/// underscores, markdown around it, a colon or dash after it (2026-10-22).
/// A timer, alarm or stopwatch line in the thread was written by Zynkbot's own clock, not
/// by the model, and is handed to the model as that. Until 2026-10-27 the line went in as
/// the model's own words; the cloud model then read "Alarm set for 8 15 AM" as a claim it
/// had made, and disowned it in its next reply ("I don't actually have the ability to set
/// alarms"), while the alarm was set. The page marks these lines with ⏰ or ⏱️; the phrases
/// are the ones VoiceCommands.kt and useVoiceSession.js speak.
/// Reply allowance for a cloud chat call (2026-11-17): 8192, up from 4096. On Sonnet 5,
/// Opus 5 and gpt-5.x the model's thinking shares this allowance with the answer, and at
/// 4096 one Pixel reply thought through all of it and wrote nothing. The effort level sent
/// with each call (anthropic.rs, openai.rs) keeps the thinking short; this is the margin.
pub(crate) const CLOUD_REPLY_TOKENS: u32 = 8192;

pub(crate) fn history_turn_for_model(role: &str, content: &str) -> String {
    if role != "assistant" { return content.to_string(); }
    let text = content.trim();
    let after_icon = text.strip_prefix("⏰").or_else(|| text.strip_prefix("⏱️")).or_else(|| text.strip_prefix("⏱"));
    const PHRASES: &[&str] = &[
        "Timer set for", "Alarm set for", "Timer canceled", "Alarm canceled", "Timer cancelled", "Alarm cancelled", "No timer is running",
        "No alarm is set", "There is no alarm", "There is no ", "One alarm, at", "Stopwatch ", "The stopwatch",
    ];
    let is_clock_line = after_icon.is_some()
        || PHRASES.iter().any(|p| text.starts_with(p))
        || (text.starts_with("The ") && (text.ends_with(" timer is canceled.") || text.ends_with(" alarm is canceled.")
            // The spelling these lines had until 2026-12-11: older conversations still hold it.
            || text.ends_with(" timer is cancelled.") || text.ends_with(" alarm is cancelled.")))
        || (text.starts_with("You have ") && (text.contains(" timers:") || text.contains(" alarms:")));
    if !is_clock_line { return content.to_string(); }
    let plain = after_icon.unwrap_or(text).trim();
    format!("[Zynkbot's own clock did this, not you: {}]", plain)
}

/// A line that is only the call-1 marker: "MEMORY: yes", "**Memory: no**", "REMEMBER: no".
/// The "PICTURE: …" line a vision reply ends with (2026-10-28): taken out of the reply
/// and returned on its own. Tolerant of bold markers around the label.
pub(crate) fn take_picture_line(reply: &mut String) -> Option<String> {
    let mut lines: Vec<&str> = reply.lines().collect();
    let idx = lines.iter().rposition(|l| {
        let t = l.trim().trim_start_matches(|c: char| matches!(c, '*' | '_' | '`' | '#' | ' ')).to_uppercase();
        t.starts_with("PICTURE:")
    })?;
    let raw = lines[idx].trim().trim_start_matches(|c: char| matches!(c, '*' | '_' | '`' | '#' | ' '));
    let note = raw[raw.to_uppercase().find("PICTURE:").unwrap_or(0) + 8..].trim().trim_matches('*').trim().to_string();
    lines.remove(idx);
    *reply = lines.join("\n").trim_end().to_string();
    if note.is_empty() { None } else { Some(note) }
}

/// A candidate's hybrid score marks a duplicate above 0.98. A memory put in front of the
/// classifier by a name correction carries a score of 1.0 that was set, not measured, so that
/// score never makes it a duplicate; the pure-cosine check after it still applies.
pub(crate) fn duplicate_by_hybrid(hybrid_score: f32, forced: bool) -> bool {
    !forced && hybrid_score > 0.98
}

#[cfg(test)]
mod name_correction_tests {
    use super::duplicate_by_hybrid;

    #[test]
    fn a_forced_candidate_is_not_a_duplicate_by_its_set_score() {
        assert!(duplicate_by_hybrid(0.99, false), "a measured 0.99 is a duplicate");
        assert!(!duplicate_by_hybrid(0.97, false));
        assert!(!duplicate_by_hybrid(1.0, true), "the name correction's forced 1.0 is not");
    }
}

#[cfg(test)]
mod carry_tests {
    use super::carry_pictures;
    #[test]
    fn the_newest_picture_turn_travels_whole_and_earlier_ones_while_three_fit() {
        assert_eq!(carry_pictures(vec![vec![1, 2, 3, 4]]), vec![1, 2, 3, 4], "four in one turn all travel (KI-130)");
        assert_eq!(carry_pictures(vec![vec![1], vec![], vec![2], vec![3], vec![4]]), vec![2, 3, 4]);
        assert_eq!(carry_pictures(vec![vec![1, 2], vec![3, 4]]), vec![3, 4]);
        assert_eq!(carry_pictures(vec![vec![1], vec![2, 3]]), vec![1, 2, 3]);
        assert!(carry_pictures::<i32>(vec![vec![], vec![]]).is_empty());
    }
}

#[cfg(test)]
mod picture_line_tests {
    use super::take_picture_line;

    #[test]
    fn the_last_line_comes_out_and_the_reply_keeps_the_rest() {
        let mut r = "The longer cut suits you.\n\n**PICTURE:** A man with shoulder-length curly hair, indoors by a window.".to_string();
        assert_eq!(take_picture_line(&mut r).as_deref(), Some("A man with shoulder-length curly hair, indoors by a window."));
        assert_eq!(r, "The longer cut suits you.");
        let mut plain = "No line here.".to_string();
        assert!(take_picture_line(&mut plain).is_none());
        assert_eq!(plain, "No line here.");
    }
}

fn is_memory_flag_line(line: &str) -> bool {
    let t = line.trim().trim_matches(|c: char| matches!(c, '*' | '`' | '_' | '#' | '-' | ' ')).to_lowercase();
    let Some(rest) = t.strip_prefix("memory").or_else(|| t.strip_prefix("remember")) else { return false };
    let word = rest.trim_start_matches(|c: char| matches!(c, ':' | ' ' | '-' | '—'))
        .trim_end_matches(|c: char| matches!(c, '.' | '!' | ' '));
    word == "yes" || word == "no"
}

fn find_web_search_marker(text: &str) -> Option<(usize, usize)> {
    let lower = text.to_ascii_lowercase();
    let start = ["web_search_needed", "web search needed", "web-search-needed"]
        .iter().filter_map(|m| lower.find(m).map(|i| (i, m.len()))).min_by_key(|(i, _)| *i)?;
    let (pos, len) = start;
    let mut after = pos + len;
    let bytes = text.as_bytes();
    while after < bytes.len() && matches!(bytes[after], b' ' | b':' | b'-' | b'*' | b'_' | b'`') { after += 1; }
    // Markdown wrappers before the marker belong to it too.
    let mut begin = pos;
    while begin > 0 && matches!(bytes[begin - 1], b'*' | b'_' | b'`' | b'#' | b'>' | b' ') && bytes[begin - 1] != b'\n' { begin -= 1; }
    Some((begin, after))
}

fn strip_web_search_marker(text: &str) -> String {
    let Some((pos, _)) = find_web_search_marker(text) else { return text.trim().to_string() };
    let before = text[..pos].trim();
    let rest = &text[pos..];
    let after = match rest.find('\n') { Some(i) => rest[i + 1..].trim(), None => "" };
    match (before.is_empty(), after.is_empty()) {
        (true, true) => String::new(),
        (false, true) => before.to_string(),
        (true, false) => after.to_string(),
        (false, false) => format!("{}\n\n{}", before, after),
    }
}

/// markdown wrappers (`**MEMORY_EXTRACT:**`, `- MEMORY_EXTRACT:`), a space for the
/// underscore, the prompt's own headings echoed as labels ("FACT EXTRACTION:",
/// "PERSONAL FACT EXTRACTION:", "PART 1 — FACT EXTRACTION:"), and a bare heading with no
/// colon. 2026-09-12, llama3.2:3b wrote "FACT EXTRACTION:" on one line and
/// "Albert has a dog named Mike." on the next, and the strict parser stored nothing, silently.
fn extract_marker_remainder(line: &str) -> Option<String> {
    // Drop markdown emphasis/code wrappers anywhere, then leading list/heading decoration.
    let cleaned: String = line.chars().filter(|c| !matches!(c, '*' | '`')).collect();
    let mut t: &str = cleaned.trim().trim_start_matches(|c: char| matches!(c, '-' | '•' | '#' | '>' | '_' | ' ' | '\t'));
    // The local prompt's "PART 1 — " prefix.
    if t.get(..6).map_or(false, |h| h.eq_ignore_ascii_case("part 1")) {
        t = t[6..].trim_start_matches(|c: char| matches!(c, ' ' | '\u{2014}' | '\u{2013}' | '-' | ':'));
    }
    let upper = t.to_uppercase();
    for marker in ["MEMORY_EXTRACT", "MEMORY EXTRACT", "PERSONAL FACT EXTRACTION", "FACT EXTRACTION"] {
        if !upper.starts_with(marker) { continue; }
        let rest = match t.get(marker.len()..) { Some(r) => r, None => return None };
        let rest_t = rest.trim_start();
        if let Some(after) = rest_t.strip_prefix(':') {
            return Some(after.trim().trim_matches(|c: char| matches!(c, '_' | ':')).trim().to_string());
        }
        // No colon: only a bare heading counts (a sentence that merely mentions the
        // marker must not be mistaken for one).
        if rest_t.is_empty() { return Some(String::new()); }
        return None;
    }
    None
}

/// Everything the background memory task needs from the turn that spawned it.
#[derive(Clone)]
pub(crate) struct MemoryBg {
    pub(crate) bg_message: String,
    pub(crate) bg_user_id: String,
    pub(crate) bg_session_id: String,
    pub(crate) bg_forced_backend: String,
    pub(crate) bg_source_type: &'static str,
    pub(crate) bg_containment_mode: String,
    pub(crate) bg_sink: std::sync::Arc<dyn crate::response_sink::ResponseSink>,
    pub(crate) bg_is_explicit_remember: bool,
    pub(crate) bg_user_name: Option<String>,
    /// The last exchange or two, for call 2's pronouns (2026-10-24).
    pub(crate) bg_recent_turns: Option<String>,
    pub(crate) query_entities: Vec<String>,
    /// Memories already stored from this same message: never call 3 candidates (they are
    /// linked to each other by the worker; the phone called a sibling "updates" and raised
    /// a card about it, 2026-10-24).
    pub(crate) bg_sibling_ids: Vec<i32>,
    /// A name correction in the message (wrong, right): memories holding the wrong name
    /// are put in front of the relationship classifier (2026-10-25).
    pub(crate) bg_correction: Option<(String, String)>,
    /// The pictures the reply's model saw with this message, for call 2 (2026-12-10,
    /// memory_jobs::hold_pictures). Empty for a message with none.
    pub(crate) bg_pictures: std::sync::Arc<Vec<crate::llm::ImageAttachment>>,
}

/// The message's embedding and, for a long message, one per part of it
/// (memory::recall_chunks, 2026-11-12), so recall is not lost on a 114-word question.
/// A part that cannot be embedded is logged and left out; the message's own always stays.
async fn embed_with_parts(whole: Vec<f32>, message: &str) -> Vec<Vec<f32>> {
    let mut out = vec![whole];
    let parts = crate::memory::recall_chunks(message);
    if parts.is_empty() { return out; }
    let n = parts.len();
    let t = std::time::Instant::now();
    match tokio::task::spawn_blocking(move || crate::llm::local_embeddings::generate_local_embeddings_batch(parts, Some(8))).await {
        Ok(Ok(embs)) => {
            out.extend(embs);
            println!("[RUST] Long message: {} parts embedded in {:.2}s", n, t.elapsed().as_secs_f32());
        }
        Ok(Err(e)) => println!("[RUST] Long message: {} parts not embedded: {}", n, e),
        Err(e) => println!("[RUST] Long message: {} parts not embedded: {}", n, e),
    }
    out
}

/// The last two turns as "User: … / Zynkbot: …", each cut to 300 characters.
fn recent_turns_text(history: Option<&[ConversationTurn]>) -> Option<String> {
    let h = history?;
    let start = h.len().saturating_sub(2);
    let lines: Vec<String> = h[start..].iter().map(|t| {
        let who = if t.role.eq_ignore_ascii_case("user") { "User" } else { "Zynkbot" };
        format!("{}: {}", who, crate::conversation_engine::cut_chars(&t.content, 300))
    }).collect();
    if lines.is_empty() { None } else { Some(lines.join("\n")) }
}

/// Call 2 of the memory pipeline for one message: the facts, each with title and date, and
/// on the cloud also tags, tone and named things (memory_prompts.rs). A local model is held
/// to the JSON schema and gets the slim form; a cloud model answers free-form and is parsed
/// leniently. Ok(empty) means nothing to store; Err carries "interrupted" when the user's
/// next message took the model, so the job queue can wait instead of giving up.
pub(crate) async fn extract_facts(bg: &MemoryBg) -> Result<Vec<crate::memory_prompts::ExtractedFact>, String> {
    let subject = bg.bg_user_name.clone().unwrap_or_else(|| "User".to_string());
    let today = chrono::Local::now().date_naive();
    let on_device = is_local_backend(&bg.bg_forced_backend);
    // A message that came with pictures (2026-12-10): call 2 is handed the pictures the
    // reply's model saw, or a fact that is only in a picture can never be stored. Only a
    // cloud provider reads pictures; anything else gets the words, as before.
    let with_pictures = !bg.bg_pictures.is_empty() && crate::reads_pictures(&bg.bg_forced_backend);
    let answer = if with_pictures {
        println!("[RUST BACKGROUND] Call 2 reads the {} picture(s) sent with the message", bg.bg_pictures.len());
        let prompt = crate::memory_prompts::extraction_prompt_pictures(&bg.bg_message, &subject, bg.bg_recent_turns.as_deref(), today, bg.bg_pictures.len());
        crate::call_backend_with_pictures(&prompt, &bg.bg_forced_backend, &bg.bg_pictures).await
    } else {
        let prompt = crate::memory_prompts::extraction_prompt_with(&bg.bg_message, &subject, bg.bg_recent_turns.as_deref(), today, on_device);
        let schema = if on_device { crate::memory_prompts::EXTRACTION_SCHEMA_SLIM } else { crate::memory_prompts::EXTRACTION_SCHEMA };
        crate::call_backend_with_schema(&prompt, &bg.bg_forced_backend, schema).await
    };
    let text = answer.map_err(|e| { println!("[RUST BACKGROUND] Call 2 failed: {}", e); e })?;
    let facts = crate::memory_prompts::parse_extraction_from(&text, &bg.bg_message, with_pictures, crate::memory_prompts::max_facts(on_device));
    let facts = drop_near_duplicates(facts);
    println!("[RUST BACKGROUND] Call 2: {} fact(s)", facts.len());
    Ok(facts)
}

/// Two facts from one message that mean the same thing keep only the first: the word rule
/// in the parser catches restatements, this catches rewordings ("I'm at 0.4" / "the reading
/// came back point four") by embedding similarity. The threshold sits under the storage
/// path's cross-memory duplicate check, which these pairs slipped past on 2026-10-24.
pub(crate) const SAME_MESSAGE_DUPLICATE_SIMILARITY: f32 = 0.86;
fn drop_near_duplicates(facts: Vec<crate::memory_prompts::ExtractedFact>) -> Vec<crate::memory_prompts::ExtractedFact> {
    if facts.len() < 2 { return facts; }
    let mut kept: Vec<(crate::memory_prompts::ExtractedFact, Option<Vec<f32>>)> = Vec::new();
    for f in facts {
        let emb = crate::llm::local_embeddings::generate_local_embedding(&f.fact).ok();
        let dup = match &emb {
            Some(e) => kept.iter().find(|(k, ke)| ke.as_ref().map_or(false, |ke| crate::llm::local_embeddings::cosine_similarity(e, ke) >= SAME_MESSAGE_DUPLICATE_SIMILARITY)).map(|(k, _)| k.fact.clone()),
            None => None,
        };
        if let Some(d) = dup { println!("[RUST BACKGROUND] Call 2: dropped a near-duplicate of \"{}\": {}", d, f.fact); continue; }
        kept.push((f, emb));
    }
    kept.into_iter().map(|(f, _)| f).collect()
}

/// Call 2's fields where it gave them, call 3's otherwise.
fn merge_extras(a: crate::memory_extras::MemoryExtras, b: crate::memory_extras::MemoryExtras) -> crate::memory_extras::MemoryExtras {
    crate::memory_extras::MemoryExtras {
        event_date: a.event_date.or(b.event_date),
        namespace: a.namespace.or(b.namespace),
        tags: a.tags.or(b.tags),
        tone: a.tone.or(b.tone),
        entities: a.entities.or(b.entities),
        passing: a.passing.or(b.passing),
    }
}

/// The background memory pipeline for one candidate fact (or, with None, for the raw
/// message): embedding, duplicate and contradiction checks, the memory decision,
/// relationships, storage. Was the body of the spawned task in send_message_with_memory
/// until 2026-10-22; lifted out so the local-model flow can run it once per fact.
/// Returns the id of the memory it stored, None when nothing was stored (duplicate, held for a
/// contradiction card, or an error), so the caller can link the facts of one message.
pub(crate) async fn run_memory_background(bg: MemoryBg, fact: crate::memory_prompts::ExtractedFact) -> Option<i32> {
    let MemoryBg { bg_message, bg_user_id, bg_session_id, bg_forced_backend, bg_source_type, bg_containment_mode,
        bg_sink, bg_is_explicit_remember, bg_user_name: _, bg_recent_turns: _, query_entities, bg_sibling_ids, bg_correction, bg_pictures: _ } = bg;
            // The stored text is the fact from call 2 (or the words after "Remember:"), never
            // the raw message: until 2026-10-24 a cloud reply with no fact line stored the
            // user's message verbatim (219 of them in September).
            let factual_content = fact.fact.clone();

            // Generate embedding FIRST (needed for duplicate check and storage)
            let factual_clone = factual_content.clone();
            let message_embedding = match tokio::task::spawn_blocking(move || {
                crate::llm::local_embeddings::generate_local_embedding(&factual_clone)
            })
            .await {
                Ok(Ok(embedding)) => embedding,
                Ok(Err(e)) => {
                    println!("[RUST BACKGROUND] ⚠️ Failed to generate embedding: {}", e);
                    return None;
                }
                Err(e) => {
                    println!("[RUST BACKGROUND] ⚠️ Embedding task panicked: {}", e);
                    return None;
                }
            };

            // Pending indicator for the Memory Manager spinner: every call here has a fact.
            let has_memory_candidate = true;
            let pending_id: u64 = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            if has_memory_candidate {
                bg_sink.event("memory-processing-started", serde_json::json!({ "pending_id": pending_id }));
            }

            // Reconnect to database for memory storage
            let db_url = crate::db::get_db_url();

            let db_pool = match sqlx::SqlitePool::connect(&db_url).await {
                Ok(pool) => pool,
                Err(e) => {
                    println!("[RUST BACKGROUND] ⚠️ Failed to connect to database: {}", e);
                    return None;
                }
            };

            // Do a BROADER search for relationship detection (more memories, lower threshold)
            // This ensures we catch relationships even if the memory wasn't in the top 5 for conversation

            // No hints here: the text is the user's message, not a question, and the
            // relationship search should keep finding memories by meaning and names alone.
            let relationship_search_results = match crate::memory::hybrid_search(
                &db_pool,
                message_embedding.clone(),
                query_entities.clone(),
                &crate::memory::QueryHints::default(),
                Some(&bg_user_id),
                None,  // All sessions
                None,  // All namespaces
                15,    // Search more memories (15 instead of 5)
            ).await {
                Ok(results) => results,
                Err(e) => {
                    println!("[RUST BACKGROUND] ⚠️ Relationship search failed: {}", e);
                    db_pool.close().await;
                    return None;
                }
            };

            // Filter to >35% similarity — matches the hybrid search floor. The LLM handles
            // false candidates correctly (returns NONE), so a conservative pre-filter here
            // only causes missed relationships like niece/nephews at the same event (41%).
            let mut similar_memories: Vec<(i32, String, Option<String>, f32)> = relationship_search_results
                .into_iter()
                .filter(|m| m.similarity.unwrap_or(0.0) >= 0.35)
                .map(|m| (m.id, m.content.clone(), m.title.clone(), m.similarity.unwrap_or(0.0) as f32))
                .collect();

            // Sort by similarity (most relevant first) for relationship classification
            // We want the MOST similar memories, not the most recent ones
            similar_memories.sort_by(|a, b| b.3.partial_cmp(&a.3).unwrap_or(std::cmp::Ordering::Equal));

            // API models handle larger candidate sets well; local 7B models degrade with more context
            // Cloud 10; the phone 4 (6 until 2026-10-24), the same number as its recall, since
            // every candidate is prompt the phone reads at ~40 tokens/s.
            let relationship_candidate_limit = if crate::conversation_engine::ConversationEngine::is_api_model(&bg_forced_backend) { 10 } else { 4 };
            similar_memories.retain(|(id, _, _, _)| !bg_sibling_ids.contains(id));
            // A name correction: every memory that holds the wrong name goes first, whatever
            // its similarity, so the classifier sees the pair that conflicts (2026-10-25).
            // Their score of 1.0 is set, not measured, so the duplicate check below ignores
            // it (2026-11-12: it read 1.0 as "already stored" and dropped the correction).
            let mut forced_ids: Vec<i32> = Vec::new();
            if let Some((wrong, _)) = &bg_correction {
                let held: Vec<(i32, String, Option<String>)> = sqlx::query_as(
                    "SELECT id, content, title FROM memories WHERE user_id = ? AND (temporal_status IS NULL OR temporal_status NOT IN ('superseded', 'completed')) AND (expires_at IS NULL OR substr(expires_at, 1, 10) >= date('now')) AND content LIKE ? ORDER BY created_at DESC LIMIT 10")
                    .bind(&bg_user_id).bind(format!("%{}%", wrong)).fetch_all(&db_pool).await.unwrap_or_default();
                let mut forced: Vec<(i32, String, Option<String>, f32)> = held.into_iter().filter(|(id, _, _)| !bg_sibling_ids.contains(id)).map(|(id, content, title)| (id, content, title, 1.0)).collect();
                println!("[RUST BACKGROUND] Name correction {} -> {}: {} memories hold the old name", wrong, bg_correction.as_ref().map(|c| c.1.as_str()).unwrap_or(""), forced.len());
                similar_memories.retain(|(id, _, _, _)| !forced.iter().any(|(f, _, _, _)| f == id));
                forced_ids = forced.iter().map(|f| f.0).collect();
                forced.extend(similar_memories.drain(..));
                similar_memories = forced;
            }
            similar_memories.truncate(relationship_candidate_limit);

            if !similar_memories.is_empty() {
                println!("[RUST BACKGROUND] Found {} similar memories (>35% similarity) for relationship classification", similar_memories.len());
            }

            // DUPLICATE CHECK: Check if this is a duplicate
            // First check hybrid score (>98%), then pure cosine (>93%)
            // Hybrid score of 1.0 = exact match even if pure cosine is slightly lower due to entity boosting

            let mut is_duplicate = false;
            for (mem_id, _mem_content, _mem_title, hybrid_score) in &similar_memories {
                // Check 1: Very high hybrid score indicates duplicate (entity + semantic match)
                if duplicate_by_hybrid(*hybrid_score, forced_ids.contains(mem_id)) {
                    println!("[RUST BACKGROUND] 🔄 DUPLICATE DETECTED: Memory {} has {:.1}% hybrid similarity",
                             mem_id, hybrid_score * 100.0);
                    println!("[RUST BACKGROUND] Skipping memory storage for duplicate");
                    is_duplicate = true;
                    break;
                }

                // Check 2: Pure cosine similarity (lowered threshold to 0.93 to catch near-duplicates)
                if let Ok(Some(candidate_mem)) = crate::memory::get_memory(&db_pool, *mem_id).await {
                    if let Some(ref candidate_embedding_vec) = candidate_mem.embedding {
                        let pure_similarity = crate::llm::local_embeddings::cosine_similarity(
                            &message_embedding,
                            candidate_embedding_vec
                        );

                        if pure_similarity > 0.93 {
                            println!("[RUST BACKGROUND] 🔄 DUPLICATE DETECTED: Memory {} has {:.1}% pure cosine similarity",
                                     mem_id, pure_similarity * 100.0);
                            println!("[RUST BACKGROUND] Skipping memory storage for duplicate");
                            is_duplicate = true;
                            break;
                        }
                    }
                }
            }

            if is_duplicate {
                if has_memory_candidate {
                    bg_sink.event("memory-processing-complete", serde_json::json!({ "pending_id": pending_id, "status": "skipped" }));
                }
                crate::conversation_history::set_extraction_outcome(&db_pool, &bg_session_id, "duplicate").await;
                db_pool.close().await;
                return None;
            }

            println!("[RUST BACKGROUND] ✅ Proceeding with relationship classification");

            // Call 3: how the fact relates to the similar memories. Title, date, tags, tone and
            // named things come from call 2 when it gave them; call 3's own are the fallback
            // ("Remember:" skips call 2, so its title comes from here). On-device links go
            // through the floor and the dropped-types list (lib.rs LOCAL_LINK_CONFIDENCE_FLOOR /
            // LOCAL_DROPPED_LINK_TYPES, memory bench 2026-10-22/23) and are tagged "local_llm".
            let bg_on_device = is_local_backend(&bg_forced_backend);
            let link_created_by = if bg_on_device { "local_llm" } else { "llm" };
            // The phone stores the fact first and asks for its links after (Matt, 2026-11-09):
            // on the Pixel the reply, the fact call and the links call took two minutes and
            // more per message, one after another, and the memory was written only after the
            // last of them; a question asked a minute after the statement found nothing. Call 2
            // gave the fact and its title, the duplicate check has passed, so the memory is as
            // certain as it gets; the links call runs below once the row is on disk.
            let links_after_store = bg_on_device && fact.title.is_some() && !similar_memories.is_empty();
            let (should_remember, llm_title, llm_relationships, llm_extras) = if similar_memories.is_empty() && fact.title.is_some() {
                println!("[RUST BACKGROUND] No similar memories; call 3 skipped");
                (true, fact.title.clone(), Vec::new(), fact.extras.clone())
            } else if links_after_store {
                println!("[RUST BACKGROUND] Phone: storing the fact now, links after");
                (true, fact.title.clone(), Vec::new(), fact.extras.clone())
            } else {
                match crate::ask_llm_for_relationships(&factual_content, &similar_memories, &bg_forced_backend).await {
                    Ok((title3, rels, extras3)) => {
                        let before = rels.len();
                        let rels = if bg_on_device { crate::filter_local_links(rels) } else { rels };
                        if rels.len() < before { println!("[RUST BACKGROUND] Dropped {} link(s) from the local model (floor / dropped types)", before - rels.len()); }
                        println!("[RUST BACKGROUND] ✅ Relationship classifier: {} relationships", rels.len());
                        (true, fact.title.clone().or(title3), rels, merge_extras(fact.extras.clone(), extras3))
                    }
                    Err(e) => {
                        println!("[RUST BACKGROUND] ⚠️ Relationship classifier failed: {} — storing without links", e);
                        let fallback = fact.title.clone().unwrap_or_else(|| crate::generate_title_from_content(&factual_content));
                        (true, Some(fallback), Vec::new(), fact.extras.clone())
                    }
                }
            };

            // Explicit "Remember:" command overrides LLM decision — user is the authority.
            // The title comes from the user's own words too: the classifier sees the raw
            // query, and on a dictated "remember cohen the gate code..." it titled the
            // memory "Gate code for Cohen" (2026-09-07). The stored content is already
            // the text after the keyword, so the title is cut from that.
            let (should_remember, llm_title) = if bg_is_explicit_remember {
                if !should_remember {
                    println!("[RUST BACKGROUND] ✅ Explicit 'Remember:' command — overriding LLM decision to store");
                }
                let fallback_title = factual_content.chars().take(60).collect::<String>();
                let fallback_title = if factual_content.chars().count() > 60 {
                    format!("{}…", fallback_title)
                } else {
                    fallback_title
                };
                (true, Some(fallback_title))
            } else {
                (should_remember, llm_title)
            };

            if !should_remember {
                bg_sink.event("memory-processing-complete", serde_json::json!({ "pending_id": pending_id, "status": "skipped" }));
                crate::conversation_history::set_extraction_outcome(&db_pool, &bg_session_id, "model_declined").await;
                db_pool.close().await;
                return None;
            }

            println!("[RUST BACKGROUND] ✅ LLM decided to remember: {:?}", llm_title);

            // CHECK FOR CONTRADICTIONS (BEFORE STORAGE!)
            // If LLM detected contradiction with sufficient confidence, emit event to frontend
            // Require >= 0.65 to avoid false positives from local models
            let contradiction_detected = llm_relationships.iter()
                .any(|rel| rel.relationship_type == "contradicts" && rel.confidence.unwrap_or(0.0) >= 0.65);

            // An explicit "Remember:" is stored no matter what. The contradiction modal
            // needs the page in front to be answered; hands-free there is no page, so
            // holding the memory for it meant the fact the user just dictated was never
            // saved while the reply said it was (OnePlus, 2026-09-07). The user has
            // already stated the new fact; the older memory stays and can be resolved
            // or deleted in Memory Manager.
            if contradiction_detected && bg_is_explicit_remember {
                println!("[RUST BACKGROUND] ⚠️ Contradiction noted, but this is an explicit Remember — storing anyway");
            }
            // On-device model (2026-10-23): store first, ask after. Its background pass can
            // take minutes on a phone, the card then arrives when the user has moved on, and
            // a memory held for an unanswered card was simply lost (the kitchen-scale test).
            // So the new memory is stored like any other, and the card is raised afterwards
            // about the already-stored pair (resolve_stored_conflict). Cloud models keep the
            // ask-first card: theirs arrives in seconds.
            let ask_after_store = contradiction_detected && !bg_is_explicit_remember && bg_on_device;
            if ask_after_store {
                println!("[RUST BACKGROUND] ⚠️ Contradiction from the on-device model — storing first, asking after");
            }
            if contradiction_detected && !bg_is_explicit_remember && !bg_on_device {
                println!("[RUST BACKGROUND] ⚠️ CONTRADICTION DETECTED - emitting event to frontend (NOT storing yet)");

                // Find the contradicting relationship
                if let Some(contradiction) = llm_relationships.iter()
                    .find(|rel| rel.relationship_type == "contradicts") {

                    // Fetch the conflicting memory details
                    if let Ok(Some(conflicting_memory)) = crate::memory::get_memory(&db_pool, contradiction.memory_id).await {
                        // Prepare payload for frontend (memoryA = OLD, memoryB = NEW)
                        let payload = serde_json::json!({
                            "memoryA": {
                                "id": conflicting_memory.id,
                                "content": conflicting_memory.content,
                                "title": conflicting_memory.title,
                                "created_at": conflicting_memory.created_at.to_rfc3339(),
                            },
                            "memoryB": {
                                "content": factual_content.clone(),
                                "title": llm_title.clone(),
                                "created_at": chrono::Utc::now().to_rfc3339(),
                            },
                            "reason": contradiction.reason,
                            "confidence": contradiction.confidence.unwrap_or(0.75),
                            "pending_memory": {
                                "content": factual_content.clone(),
                                "title": llm_title.clone(),
                                "embedding": message_embedding.clone(),
                                "original_text": bg_message.clone(),
                            },
                            "relationships": llm_relationships,
                            "user_id": bg_user_id.clone(),
                            "session_id": bg_session_id.clone(),
                        });

                        // Emit event to frontend to show modal
                        // Written down first: the window may be gone by now (migration 0024).
                        let mut payload = payload;
                        match crate::memory::insert_memory_card(&db_pool, &bg_user_id, &bg_session_id, &payload).await {
                            Ok(card_id) => { payload["card_id"] = serde_json::json!(card_id); }
                            Err(e) => eprintln!("[RUST BACKGROUND] card not saved: {}", e),
                        }
                        bg_sink.event("contradiction-detected", payload);
                        bg_sink.card_notice("Zynkbot has a question about a memory", "Tap to answer it.");
                        println!("[RUST BACKGROUND] 🔔 Contradiction event emitted - modal should appear");

                        // Don't store memory yet - wait for user decision via resolve_memory_conflict_v2
                        bg_sink.event("memory-processing-complete", serde_json::json!({ "pending_id": pending_id, "status": "contradiction" }));
                        crate::conversation_history::set_extraction_outcome(&db_pool, &bg_session_id, "contradiction").await;
                        db_pool.close().await;
                        return None;
                    }
                }
            }

            // HIPAA mode: Enable ephemeral memory (8-hour expiration)
            let _is_ephemeral = bg_containment_mode == "hipaa";

            // Extract entities using NLP enhancer (no tags - entities handle everything)
            // Note: We use LLM-generated title, NLP for entities/events
            let message_for_nlp = factual_content.clone();
            let (entities, event_type, event_date, namespace) = match tokio::task::spawn_blocking(move || {
                let enhancer = crate::nlp_enhancer::NLPEnhancer::new();

                // Generate namespace and detect events
                let enhancement = enhancer.enhance(&message_for_nlp);

                // Extract entities (includes both proper nouns AND common nouns)
                let ents = enhancer.extract_entities(&message_for_nlp);
                let entities_json = serde_json::json!(ents.iter().map(|e| {
                    serde_json::json!({
                        "word": e.word,
                        "label": e.label,
                        "score": e.score,
                        "start": e.start,
                        "end": e.end
                    })
                }).collect::<Vec<_>>());

                (entities_json, enhancement.event_type, enhancement.event_date, enhancement.namespace)
            })
            .await {
                Ok(result) => result,
                Err(e) => {
                    println!("[RUST BACKGROUND] ⚠️ Failed to enhance memory: {}", e);
                    db_pool.close().await;
                    return None;
                }
            };

            // The decision call's own fields win over the NLP guesses when present and
            // valid (2026-09-07): a real event date, a namespace from the known list,
            // tags, tone, and named entities. NLP stays as the fallback.
            let today = chrono::Utc::now().date_naive();
            let namespace = crate::memory_extras::resolve_namespace(llm_extras.namespace.as_deref(), &namespace);
            let event_date = crate::memory_extras::validate_event_date(llm_extras.event_date.as_deref(), &bg_message, today)
                .map(|d| d.and_hms_opt(0, 0, 0).unwrap().and_utc())
                .or(event_date);
            let tags = crate::memory_extras::clean_tags(llm_extras.tags.as_deref());
            let (sentiment_label, sentiment_score) = crate::memory_extras::tone_to_sentiment(llm_extras.tone.as_deref());
            let llm_entities = crate::memory_extras::clean_entities(llm_extras.entities.as_deref());

            // Store memory in database (with LLM-generated title, NLP entities, and events!)
            let memory_id = match crate::memory::insert_memory(
                &db_pool,
                llm_title.as_deref(),              // title (LLM-generated!)
                &factual_content,                  // content (factual statements only!)
                Some(bg_source_type),              // source_type ("hands_free" for wake-word turns)
                Some(&bg_session_id),              // session_id
                Some(message_embedding),           // embedding
                None,                              // parent_scroll_id
                None,                              // chunk_index
                Some(&bg_user_id),                 // user_id
                &namespace,                        // namespace (NLP-detected)
                true,                              // is_syncable
                false,                             // is_shareable
                Some(entities.clone()),            // entities_detected (includes proper + common nouns!)
                event_type.as_deref(),             // event_type (auto-detected!)
                event_date,                        // event_date (auto-extracted!)
                Some(&bg_message),                 // original_text (FULL original user message for context!)
            ).await {
                Ok(id) => {
                    println!("[RUST BACKGROUND] ✅ Memory stored with ID: {}", id);
                    // A passing fact (an errand, a parking level, this week's trip) leaves recall
                    // two weeks after its day and stays in Memory Manager with a Keep button
                    // (Matt, 2026-10-26). Lasting facts are untouched.
                    if llm_extras.passing == Some(true) {
                        let until = crate::memory_extras::passing_expiry(event_date, chrono::Utc::now());
                        match sqlx::query("UPDATE memories SET is_ephemeral = 1, expires_at = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?").bind(until).bind(id).execute(&db_pool).await {
                            Ok(_) => println!("[RUST BACKGROUND] Passing fact: memory #{} leaves recall after {}", id, until.format("%Y-%m-%d")),
                            Err(e) => println!("[RUST BACKGROUND] ⚠️ Could not mark memory #{} as passing: {}", id, e),
                        }
                    }
                    bg_sink.event("memory-processing-complete", serde_json::json!({ "pending_id": pending_id, "status": "stored", "memory_id": id }));
                    crate::conversation_history::set_extraction_outcome(&db_pool, &bg_session_id, "stored").await;
                    id
                }
                Err(e) => {
                    println!("[RUST BACKGROUND] ⚠️ Failed to store memory: {}", e);
                    bg_sink.event("memory-processing-complete", serde_json::json!({ "pending_id": pending_id, "status": "error" }));
                    crate::conversation_history::set_extraction_outcome(&db_pool, &bg_session_id, "error").await;
                    db_pool.close().await;
                    return None;
                }
            };

            let _ = sqlx::query("UPDATE memories SET provenance_json = ? WHERE id = ?")
                .bind(serde_json::json!({ "annotated": "at write", "by": bg_forced_backend.clone(), "requested": bg_is_explicit_remember }).to_string())
                .bind(memory_id).execute(&db_pool).await;
            if let Err(e) = crate::memory::set_memory_extras(&db_pool, memory_id, &tags, sentiment_label, sentiment_score).await {
                println!("[RUST BACKGROUND] ⚠️ Could not save tags/tone: {}", e);
            }
            // Entities: the model's list when it gave one, else the name-finder's proper nouns.
            let entity_rows: Vec<crate::memory_extras::EntityOut> = if !llm_entities.is_empty() {
                llm_entities
            } else {
                entities.as_array().map(|arr| arr.iter().filter_map(|e| {
                    let word = e.get("word")?.as_str()?.trim().to_string();
                    let label = e.get("label")?.as_str().unwrap_or("").to_string();
                    let score = e.get("score").and_then(|v| v.as_f64()).unwrap_or(1.0);
                    if word.chars().count() < 3 || word.starts_with("##") || score < 0.6 { return None; }
                    let kind = if label.contains("PER") { "person" } else if label.contains("LOC") { "place" } else if label.contains("ORG") { "org" } else if word.chars().next().map_or(false, |c| c.is_uppercase()) { "thing" } else { return None; };
                    Some(crate::memory_extras::EntityOut { name: word, kind: kind.to_string() })
                }).collect()).unwrap_or_default()
            };
            match crate::memory::insert_memory_entities(&db_pool, memory_id, &entity_rows).await {
                Ok(n) if n > 0 => println!("[RUST BACKGROUND] {} entit{} recorded", n, if n == 1 { "y" } else { "ies" }),
                Ok(_) => {}
                Err(e) => println!("[RUST BACKGROUND] ⚠️ Could not save entities: {}", e),
            }

            // The phone's links call, now that the memory is on disk (links_after_store above).
            // Title, tags and entities are already set; only the relationships and the card come
            // from here. A failed call leaves the memory as it is, without links.
            let (llm_relationships, ask_after_store) = if links_after_store {
                let rels = match crate::ask_llm_for_links_only(&factual_content, &similar_memories, &bg_forced_backend).await {
                    Ok(rels) => {
                        let before = rels.len();
                        let rels = crate::filter_local_links(rels);
                        if rels.len() < before { println!("[RUST BACKGROUND] Dropped {} link(s) from the local model (floor / dropped types)", before - rels.len()); }
                        println!("[RUST BACKGROUND] ✅ Links (phone, after store): {} relationships for memory #{}", rels.len(), memory_id);
                        rels
                    }
                    Err(e) => {
                        println!("[RUST BACKGROUND] ⚠️ Link call failed: {} — memory #{} stays without links", e, memory_id);
                        Vec::new()
                    }
                };
                let contradiction = rels.iter()
                    .any(|rel| rel.relationship_type == "contradicts" && rel.confidence.unwrap_or(0.0) >= 0.65);
                if contradiction && !bg_is_explicit_remember {
                    println!("[RUST BACKGROUND] ⚠️ Contradiction from the on-device model — the memory is stored, asking now");
                }
                (rels, contradiction && !bg_is_explicit_remember)
            } else {
                (llm_relationships, ask_after_store)
            };

            // Store LLM-classified relationships (if any)
            if !llm_relationships.is_empty() {
                println!("[RUST BACKGROUND] Creating {} LLM-classified relationships...", llm_relationships.len());

                for rel in &llm_relationships {
                    // Skip "none" relationships
                    if rel.relationship_type == "none" {
                        continue;
                    }

                    // Create relationship in database
                    match crate::memory::create_memory_link(
                        &db_pool,
                        memory_id,
                        rel.memory_id,
                        &rel.relationship_type,
                        rel.confidence.unwrap_or(0.75),
                        Some(&rel.reason),
                        link_created_by,
                    ).await {
                        Ok(link_id) => {
                            println!("[RUST BACKGROUND] ✅ Created {} relationship (link #{}): {} -> {}",
                                     rel.relationship_type, link_id, memory_id, rel.memory_id);
                        }
                        Err(e) => {
                            println!("[RUST BACKGROUND] ⚠️ Failed to create relationship: {}", e);
                        }
                    }

                    // "updates": the new memory replaces the older state of the same thing.
                    // The older memory leaves recall and stays as history; Memory Manager
                    // shows it as replaced with a way back (migration 0022, 2026-10-23).
                    if rel.relationship_type == "updates" {
                        match crate::memory::set_temporal_status(&db_pool, rel.memory_id, Some("superseded")).await {
                            Ok(()) => {
                                println!("[RUST BACKGROUND] 🔁 Memory #{} replaces #{}; the older one is kept as history", memory_id, rel.memory_id);
                                bg_sink.event("memory-superseded", serde_json::json!({ "new_memory_id": memory_id, "old_memory_id": rel.memory_id }));
                            }
                            Err(e) => println!("[RUST BACKGROUND] ⚠️ Could not mark memory #{} as replaced: {}", rel.memory_id, e),
                        }
                    }
                }

                // Update timestamps to trigger sync
                let relationship_count = llm_relationships.iter()
                    .filter(|r| r.relationship_type != "none" && r.memory_id > 0)
                    .count();

                if relationship_count > 0 {
                    let memory_ids: Vec<i32> = llm_relationships.iter()
                        .filter(|r| r.relationship_type != "none" && r.memory_id > 0)
                        .map(|r| r.memory_id)
                        .chain(std::iter::once(memory_id))
                        .collect();

                    for mem_id in memory_ids {
                        let _ = sqlx::query("UPDATE memories SET updated_at = datetime('now') WHERE id = ?")
                            .bind(mem_id)
                            .execute(&db_pool)
                            .await;
                    }
                    println!("[RUST BACKGROUND] ✅ Updated {} memory timestamps to trigger relationship sync", relationship_count + 1);
                }
            }

            // The on-device model's card, raised about the stored pair (see ask_after_store).
            if ask_after_store {
                if let Some(contradiction) = llm_relationships.iter()
                    .find(|rel| rel.relationship_type == "contradicts") {
                    if let Ok(Some(conflicting_memory)) = crate::memory::get_memory(&db_pool, contradiction.memory_id).await {
                        let payload = serde_json::json!({
                            "stored_memory_id": memory_id,
                            "memoryA": {
                                "id": conflicting_memory.id,
                                "content": conflicting_memory.content,
                                "title": conflicting_memory.title,
                                "created_at": conflicting_memory.created_at.to_rfc3339(),
                            },
                            "memoryB": {
                                "id": memory_id,
                                "content": factual_content.clone(),
                                "title": llm_title.clone(),
                                "created_at": chrono::Utc::now().to_rfc3339(),
                            },
                            "reason": contradiction.reason,
                            "confidence": contradiction.confidence.unwrap_or(0.75),
                            "relationships": llm_relationships,
                            "user_id": bg_user_id.clone(),
                            "session_id": bg_session_id.clone(),
                        });
                        // Written down first: the window may be gone by now (migration 0024).
                        let mut payload = payload;
                        match crate::memory::insert_memory_card(&db_pool, &bg_user_id, &bg_session_id, &payload).await {
                            Ok(card_id) => { payload["card_id"] = serde_json::json!(card_id); }
                            Err(e) => eprintln!("[RUST BACKGROUND] card not saved: {}", e),
                        }
                        bg_sink.event("contradiction-detected", payload);
                        bg_sink.card_notice("Zynkbot has a question about a memory", "Tap to answer it.");
                        println!("[RUST BACKGROUND] 🔔 Card raised about stored memory #{} and #{}", memory_id, conflicting_memory.id);
                    }
                }
            }

            // Relationship classification complete
            if !llm_relationships.is_empty() {
                println!("[RUST BACKGROUND] ✅ Classified {} relationships", llm_relationships.len());
            }

            db_pool.close().await;
            println!("[RUST BACKGROUND] 🏁 Memory processing complete");
            Some(memory_id)
}


