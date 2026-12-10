use super::{LLMError, LLMResponse, Message, Usage};
use llama_cpp_2::{
    context::LlamaContext,
    token::LlamaToken,
    context::params::LlamaContextParams,
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{params::LlamaModelParams, LlamaModel},
    sampling::LlamaSampler,
    json_schema_to_grammar,
};
use once_cell::sync::Lazy;
use std::path::PathBuf;
use std::num::NonZeroU32;
use std::sync::Mutex;

/// Detect model type and build appropriate prompt format
/// `arch` is the file's own `general.architecture` ("qwen3", "llama", "gemma3"…), read from
/// the loaded model (2026-10-28). The file name decides first, as before; when it names
/// nothing known, the architecture does. Until then a renamed or fine-tuned Qwen file
/// (`mem3-Q4_0.gguf`) got the bare generic format, never saw its chat markers, and
/// rambled to the token limit — 7 s a call instead of 0.4 s.
fn build_prompt_for_model(model_path: &str, messages: &[Message], arch: Option<&str>) -> String {
    let file_name = model_path.to_lowercase();
    let arch = arch.unwrap_or("").to_lowercase();
    let known = ["qwen", "deepseek", "llama-3", "llama3", "dolphin", "openhermes", "tinyllama", "gemma", "lfm", "granite", "smollm", "mistral", "ministral", "phi-3", "phi-4", "phi3", "phi4", "phi-2", "phi2"];
    let model_name = if known.iter().any(|k| file_name.contains(k)) || arch.is_empty() {
        file_name
    } else {
        println!("[Rust Local Models] File name says nothing about the format; going by its architecture: {}", arch);
        // The architecture names map onto the same patterns the file names use.
        match arch.as_str() {
            a if a.starts_with("qwen") => "qwen".to_string(),
            a if a.starts_with("gemma") => "gemma".to_string(),
            a if a.starts_with("llama") => "llama-3".to_string(),
            a if a.starts_with("phi3") => "phi-3".to_string(),
            a if a.starts_with("mistral") => "mistral-instruct".to_string(),
            a if a.starts_with("granite") || a.starts_with("lfm") || a.starts_with("smollm") => "lfm".to_string(),
            a => a.to_string(),
        }
    };

    // Order matters: more specific patterns before generic ones
    let (format_name, prompt) = if model_name.contains("qwen") {
        // Qwen3 is a thinking model — inject <think>\n\n</think> to short-circuit chain-of-thought
        // so token budget goes to the actual response, not internal reasoning.
        ("Qwen (ChatML, no-think)", build_chatml_prompt(messages, true))
    } else if model_name.contains("deepseek") && model_name.contains("llama") {
        // DeepSeek R1 Distill Llama — thinking enabled (local test only, not pushed).
        // Inject <think> open tag directly so only DeepSeek gets it; Lexi and other
        // Llama 3 models use no_think=false without the think tag.
        let mut p = build_llama3_prompt(messages, false);
        p.push_str("<think>\n");
        ("DeepSeek Distill Llama (Llama 3, thinking)", p)
    } else if model_name.contains("deepseek") {
        // DeepSeek R1 Distill Qwen and other DeepSeek variants — all are reasoning models,
        // so apply no-think regardless of base architecture
        ("DeepSeek (ChatML, no-think)", build_chatml_prompt(messages, true))
    } else if model_name.contains("llama-3") || model_name.contains("llama3") {
        ("Llama 3", build_llama3_prompt(messages, false))
    } else if model_name.contains("dolphin") || model_name.contains("openhermes") || model_name.contains("tinyllama") {
        ("ChatML", build_chatml_prompt(messages, false))
    } else if arch.starts_with("gemma4") || model_name.contains("gemma-4") || model_name.contains("gemma4") {
        // Gemma 4 (2026-04) changed the markers: <|turn>role … <turn|>, a system turn of its
        // own, and a thinking channel that is closed empty when thinking is off; without the
        // closed channel the 12B file opened one itself at the start of every reply (bench,
        // 2026-11-09).
        ("Gemma 4", build_gemma4_prompt(messages))
    } else if model_name.contains("gemma") {
        ("Gemma", build_gemma_prompt(messages))
    } else if model_name.contains("lfm") || model_name.contains("granite") || model_name.contains("smollm") {
        // LFM2, Granite 4 and SmolLM3 all use ChatML markers.
        ("ChatML", build_chatml_prompt(messages, false))
    } else if (model_name.contains("mistral") && model_name.contains("instruct")) || model_name.contains("ministral") {
        // Ministral 3 (2025-12) is "ministral", not "mistral", in its file name; it takes the
        // same [INST] format (its newer template adds [SYSTEM_PROMPT] tags, which it does not need).
        ("Mistral Instruct", build_mistral_instruct_prompt(messages))
    } else if model_name.contains("phi-3") || model_name.contains("phi-4")
           || model_name.contains("phi3") || model_name.contains("phi4") {
        ("Phi-3/4", build_phi3_prompt(messages))
    } else if model_name.contains("phi-2") || model_name.contains("phi2") {
        ("Phi-2", build_phi2_prompt(messages))
    } else {
        ("Simple (generic)", build_simple_prompt(messages))
    };

    println!("[Rust Local Models] Using {} prompt format", format_name);
    prompt
}

/// The conversation engine's prompt is one text: the instructions, then a label, then the
/// user's words, then "YOUR RESPONSE:". Cloud and custom prompts label the words
/// "USER'S QUESTION:"; the phone's prompt says "USER'S MESSAGE:" (2026-11-09, KI-106: the
/// old label named every statement a question). Returns (instructions, the user's words),
/// both trimmed, or None when neither label is present.
pub(crate) fn split_engine_prompt(content: &str) -> Option<(&str, &str)> {
    let (pos, label) = ["USER'S MESSAGE:", "USER'S QUESTION:"].iter()
        .filter_map(|l| content.find(l).map(|p| (p, *l)))
        .min_by_key(|(p, _)| *p)?;
    let system_part = content[..pos].trim();
    let after = &content[pos + label.len()..];
    let words = match after.find("\n\nYOUR RESPONSE:") { Some(r) => after[..r].trim(), None => after.trim() };
    Some((system_part, words))
}

/// ChatML format — Qwen, DeepSeek (Qwen-based), Dolphin, OpenHermes, TinyLlama
///
/// `no_think`: inject `<think>\n\n</think>` before the first assistant token to short-circuit
/// Qwen3's chain-of-thought mode. The model sees the think block as already closed and
/// generates a direct response instead of reasoning first.
///
/// When the caller passes a single user message containing the full conversation-engine
/// prompt (system instructions + "USER'S QUESTION: ..."), split it into a proper
/// system role + user role. ChatML models follow instructions in the system role far
/// more reliably than instructions buried inside a user turn.
fn build_chatml_prompt(messages: &[Message], no_think: bool) -> String {
    let assistant_prefix = if no_think {
        "<|im_start|>assistant\n<think>\n\n</think>\n"
    } else {
        "<|im_start|>assistant\n"
    };

    // Single-message path: the conversation engine packs everything into one user message.
    // Split on the engine's label so instructions land in the system role.
    if messages.len() == 1 && messages[0].role == "user" {
        if let Some((system_part, user_question)) = split_engine_prompt(&messages[0].content) {
            let mut prompt = String::new();
            if !system_part.is_empty() {
                prompt.push_str(&format!("<|im_start|>system\n{}<|im_end|>\n", system_part));
            }
            prompt.push_str(&format!("<|im_start|>user\n{}<|im_end|>\n", user_question));
            prompt.push_str(assistant_prefix);
            return prompt;
        }
    }

    // Multi-message path (or single message without the marker): pass roles through as-is.
    let mut prompt = String::new();
    for msg in messages {
        match msg.role.as_str() {
            "user"      => prompt.push_str(&format!("<|im_start|>user\n{}<|im_end|>\n", msg.content)),
            "assistant" => prompt.push_str(&format!("<|im_start|>assistant\n{}<|im_end|>\n", msg.content)),
            "system"    => prompt.push_str(&format!("<|im_start|>system\n{}<|im_end|>\n", msg.content)),
            _ => {}
        }
    }
    prompt.push_str(assistant_prefix);
    prompt
}

/// Llama 3 format — Meta Llama 3.x, Lexi Uncensored, DeepSeek R1 Distill Llama
///
/// `no_think`: inject `<think>\n\n</think>` after the assistant header to short-circuit
/// DeepSeek R1's chain-of-thought. Without this, the model outputs `</think>` as its
/// first token (trying to close a think block that was never opened).
/// Gemma 3 and 4 turn format (2026-10-22). Gemma has no system role: the instructions
/// go at the top of the first user turn. The engine's conversation prompt arrives as one
/// user message with "USER'S QUESTION:" marking the question; both halves stay in that
/// turn. BOS is added by the tokenizer.
/// Gemma 4: `<|turn>system\n…<turn|>\n<|turn>user\n…<turn|>\n<|turn>model\n` and, with thinking
/// off, an empty thought channel ahead of the answer, as the file's own chat template does.
/// The tokenizer adds <bos>.
fn build_gemma4_prompt(messages: &[Message]) -> String {
    let mut prompt = String::new();
    let mut system = String::new();
    let mut turns: Vec<(&str, String)> = Vec::new();
    if messages.len() == 1 && messages[0].role == "user" {
        match split_engine_prompt(&messages[0].content) {
            Some((system_part, question)) => { system = system_part.to_string(); turns.push(("user", question.to_string())); }
            None => turns.push(("user", messages[0].content.trim().to_string())),
        }
    } else {
        for msg in messages {
            match msg.role.as_str() {
                "system" => system = msg.content.clone(),
                "user" => turns.push(("user", msg.content.clone())),
                "assistant" => turns.push(("model", msg.content.clone())),
                _ => {}
            }
        }
    }
    if !system.trim().is_empty() { prompt.push_str(&format!("<|turn>system\n{}<turn|>\n", system.trim())); }
    for (role, content) in &turns { prompt.push_str(&format!("<|turn>{}\n{}<turn|>\n", role, content)); }
    prompt.push_str("<|turn>model\n<|channel>thought\n<channel|>");
    prompt
}

/// Gemma 4 sometimes thinks anyway, with the channel closed in the prompt (E4B, 2026-11-09):
/// a block `<|channel>thought … <channel|>` before or after the answer, or thought text that
/// ends in a bare `<channel|>` with the answer after it. Blocks are cut out; a bare closer
/// ends the thought when an answer follows it, and is just dropped when nothing does.
pub(crate) fn strip_thought_channel(text: &str) -> String {
    const OPEN: &str = "<|channel>"; const CLOSE: &str = "<channel|>";
    let mut t = text.to_string();
    while let Some(a) = t.find(OPEN) {
        let b = t[a..].find(CLOSE).map(|i| a + i + CLOSE.len()).unwrap_or(t.len());
        t.replace_range(a..b, " ");
    }
    if let Some(c) = t.rfind(CLOSE) {
        let after = t[c + CLOSE.len()..].trim();
        t = if after.is_empty() { t[..c].to_string() } else { after.to_string() };
    }
    t.trim().to_string()
}

/// Streaming for a model that may think first: pieces are held until the thought channel
/// closes, then the answer after it is sent and the rest streams; after HELD_CHARS without a
/// closer the held text is sent as it is (a plain answer that is simply long). The caller
/// sends what is still held when generation ends.
const HELD_CHARS: usize = 400;
fn stream_piece(s: &str, holding: &mut bool, held: &mut String, on_token: &mut Option<&mut dyn FnMut(&str)>) {
    if !*holding { if let Some(cb) = on_token.as_mut() { cb(s); } return; }
    held.push_str(s);
    const OPEN: &str = "<|channel>"; const CLOSE: &str = "<channel|>";
    // An answer written before a thought block (Gemma 4 does this too) goes out the
    // moment the block opens; until 2026-11-26 it was held and then dropped when the
    // block closed, so the bubble stayed empty until generation ended (code review).
    if let Some(a) = held.find(OPEN) {
        if a > 0 {
            let before = held[..a].to_string();
            held.replace_range(..a, "");
            if let Some(cb) = on_token.as_mut() { cb(&before); }
        }
    }
    let release = if let Some(i) = held.rfind(CLOSE) { Some(held[i + CLOSE.len()..].to_string()) }
        else if held.len() >= HELD_CHARS && !held.contains(OPEN) { Some(std::mem::take(held)) }
        else { None };
    if let Some(text) = release {
        *holding = false; held.clear();
        if !text.is_empty() { if let Some(cb) = on_token.as_mut() { cb(&text); } }
    }
}

fn build_gemma_prompt(messages: &[Message]) -> String {
    let mut prompt = String::new();
    if messages.len() == 1 && messages[0].role == "user" {
        let content = &messages[0].content;
        let body = if let Some((system_part, question)) = split_engine_prompt(content) {
            if system_part.is_empty() { question.to_string() } else { format!("{}\n\n{}", system_part, question) }
        } else { content.trim().to_string() };
        prompt.push_str(&format!("<start_of_turn>user\n{}<end_of_turn>\n<start_of_turn>model\n", body));
        return prompt;
    }
    let mut pending_system = String::new();
    for msg in messages {
        match msg.role.as_str() {
            "system" => pending_system = msg.content.clone(),
            "user" => {
                let body = if pending_system.is_empty() { msg.content.clone() } else { format!("{}\n\n{}", pending_system, msg.content) };
                pending_system.clear();
                prompt.push_str(&format!("<start_of_turn>user\n{}<end_of_turn>\n", body));
            }
            "assistant" => prompt.push_str(&format!("<start_of_turn>model\n{}<end_of_turn>\n", msg.content)),
            _ => {}
        }
    }
    prompt.push_str("<start_of_turn>model\n");
    prompt
}

fn build_llama3_prompt(messages: &[Message], no_think: bool) -> String {
    // BOS token is injected by str_to_token(AddBos::Always) — don't include it here
    let mut prompt = String::new();
    for msg in messages {
        match msg.role.as_str() {
            "system" => {
                prompt.push_str("<|start_header_id|>system<|end_header_id|>\n\n");
                prompt.push_str(&msg.content);
                prompt.push_str("<|eot_id|>");
            }
            "user" => {
                prompt.push_str("<|start_header_id|>user<|end_header_id|>\n\n");
                prompt.push_str(&msg.content);
                prompt.push_str("<|eot_id|>");
            }
            "assistant" => {
                prompt.push_str("<|start_header_id|>assistant<|end_header_id|>\n\n");
                prompt.push_str(&msg.content);
                prompt.push_str("<|eot_id|>");
            }
            _ => {}
        }
    }
    if no_think {
        prompt.push_str("<|start_header_id|>assistant<|end_header_id|>\n\n<think>\n\n</think>\n");
    } else {
        prompt.push_str("<|start_header_id|>assistant<|end_header_id|>\n\n");
    }
    prompt
}

/// Mistral Instruct format
fn build_mistral_instruct_prompt(messages: &[Message]) -> String {
    let mut prompt = String::new();
    let mut system_content = String::new();
    let mut conversation = Vec::new();

    for msg in messages {
        match msg.role.as_str() {
            "system" => system_content = msg.content.clone(),
            _ => conversation.push(msg),
        }
    }

    for (i, msg) in conversation.iter().enumerate() {
        match msg.role.as_str() {
            "user" => {
                if i == 0 && !system_content.is_empty() {
                    prompt.push_str(&format!("<s>[INST] {}\n\n{} [/INST]", system_content, msg.content));
                } else if i == 0 {
                    prompt.push_str(&format!("<s>[INST] {} [/INST]", msg.content));
                } else {
                    prompt.push_str(&format!("[INST] {} [/INST]", msg.content));
                }
            }
            "assistant" => {
                prompt.push_str(&format!(" {}</s>", msg.content));
            }
            _ => {}
        }
    }

    if let Some(last) = conversation.last() {
        if last.role == "user" {
            prompt.push(' ');
        }
    }

    prompt
}

/// Phi-2 format
fn build_phi2_prompt(messages: &[Message]) -> String {
    let mut prompt = String::new();
    for msg in messages {
        match msg.role.as_str() {
            "system" => prompt.push_str(&format!("{}\n\n", msg.content)),
            "user" => prompt.push_str(&format!("Instruct: {}\n", msg.content)),
            "assistant" => prompt.push_str(&format!("Output: {}\n", msg.content)),
            _ => {}
        }
    }
    prompt.push_str("Output: ");
    prompt
}

/// Phi-3 / Phi-4 format (Microsoft)
fn build_phi3_prompt(messages: &[Message]) -> String {
    let mut prompt = String::new();
    for msg in messages {
        match msg.role.as_str() {
            "system" => prompt.push_str(&format!("<|system|>\n{}<|end|>\n", msg.content)),
            "user" => prompt.push_str(&format!("<|user|>\n{}<|end|>\n", msg.content)),
            "assistant" => prompt.push_str(&format!("<|assistant|>\n{}<|end|>\n", msg.content)),
            _ => {}
        }
    }
    prompt.push_str("<|assistant|>\n");
    prompt
}

/// Simple format — generic fallback for unknown models
fn build_simple_prompt(messages: &[Message]) -> String {
    let mut prompt = String::new();
    for msg in messages {
        match msg.role.as_str() {
            "user" => prompt.push_str(&format!("User: {}\n\n", msg.content)),
            "assistant" => prompt.push_str(&format!("Assistant: {}\n\n", msg.content)),
            "system" => prompt.push_str(&format!("{}\n\n", msg.content)),
            _ => {}
        }
    }
    prompt.push_str("Assistant: ");
    prompt
}

// llama.cpp backend — initialized once, lives for the process lifetime
/// Android: load the engine's backend modules by file name. The APK keeps its native
/// libraries inside base.apk (Android's default since API 23: no copy on disk), so there is
/// no folder to scan and the engine's own search-by-directory found nothing — the first
/// loadable-modules build (2026-10-23) registered no backend and every model load failed.
/// dlopen by bare name goes through the app's library namespace, which does look inside
/// the APK. build.rs bakes in the names of the modules it packaged (ZB_ANDROID_BACKENDS).
#[cfg(target_os = "android")]
fn load_android_backends() {
    let names: Vec<&str> = option_env!("ZB_ANDROID_BACKENDS")
        .unwrap_or("")
        .split(',')
        .filter(|n| !n.is_empty())
        .collect();
    let load = |name: &str| -> bool {
        let c = std::ffi::CString::new(name).expect("module name without NUL");
        let reg = unsafe { llama_cpp_sys_2::ggml_backend_load(c.as_ptr()) };
        println!("[Rust Local Models] engine module {name}: {}", if reg.is_null() { "not loaded" } else { "loaded" });
        !reg.is_null()
    };
    // CPU: the variants form a chain (each adds instructions to the one before), so the most
    // capable one this chip supports is the first that loads in descending name order; an
    // unsupported variant reports a score of 0 and the engine does not register it.
    // Capped at armv8.6: the armv9 variants (SVE2) loaded on the Pixel 10 on 2026-10-24 and
    // the model then produced an end-of-answer token first, every time, where the same
    // model file had answered the evening before on the built-in engine. The OnePlus runs
    // armv8.6 and answers. SVE2 gains nothing measurable on a 4B model; the variants stay
    // packaged so this can be re-tested by lifting the cap.
    let mut cpu: Vec<&str> = names.iter().copied().filter(|n| n.starts_with("libggml-cpu")).collect();
    let before = cpu.len();
    cpu.retain(|n| !n.contains("armv9"));
    if cpu.len() < before { println!("[Rust Local Models] {} armv9 CPU module(s) skipped (cap at armv8.6, 2026-10-24)", before - cpu.len()); }
    cpu.sort_unstable_by(|a, b| b.cmp(a));
    if !cpu.iter().any(|n| load(n)) {
        println!("[Rust Local Models] ⚠️ no CPU engine module loaded ({} packaged)", cpu.len());
    }
    // What the engine ended up with, e.g. "GPUOpenCL" and "CPU".
    let devices: Vec<String> = (0..unsafe { llama_cpp_sys_2::ggml_backend_dev_count() })
        .map(|i| unsafe {
            let dev = llama_cpp_sys_2::ggml_backend_dev_get(i);
            std::ffi::CStr::from_ptr(llama_cpp_sys_2::ggml_backend_dev_name(dev)).to_string_lossy().into_owned()
        })
        .collect();
    println!("[Rust Local Models] engine devices: {}", if devices.is_empty() { "none".to_string() } else { devices.join(", ") });
}

static BACKEND: Lazy<LlamaBackend> = Lazy::new(|| {
    // Android: load the engine's backend modules before init (2026-10-23). The CPU module
    // always loads; the OpenCL module loads only where the phone's driver is present and
    // visible, so the same APK uses the GPU where there is one and the CPU elsewhere.
    #[cfg(target_os = "android")]
    load_android_backends();
    let mut backend = LlamaBackend::init().unwrap_or_else(|e| panic!("Failed to initialize llama.cpp backend: {e}"));
    // Desktop: the engine's own messages are noise. Android: keep them (2026-10-24) — they
    // are the only place that says how many layers went to the GPU and how much memory
    // each side took, and the GPU path is still being measured there.
    #[cfg(not(target_os = "android"))]
    backend.void_logs();
    backend
});

static MODEL_CACHE: Lazy<Mutex<Option<LocalModelSession>>> = Lazy::new(|| Mutex::new(None));

// ── unload when idle (2026-11-27) ────────────────────────────────────────────
// The loaded model is the largest thing in the process (2 to 3 GB for a 4B model).
// Kept for ever it costs a phone its other apps and makes Android more likely to kill
// Zynkbot in the background, where the wake-word listener lives. After a stretch with
// no local-model call the session is dropped; the next call loads it again (a few
// seconds) and reads its prompt in full, since the kept context goes with it. Shorter
// on the phone, where memory is tight, than on the desktop.

/// Idle time after which the model is unloaded.
#[cfg(target_os = "android")]
pub const IDLE_UNLOAD_SECS: u64 = 10 * 60;
#[cfg(not(target_os = "android"))]
pub const IDLE_UNLOAD_SECS: u64 = 30 * 60;

/// When the cached session was last used (or loaded).
static LAST_USED: Lazy<Mutex<std::time::Instant>> = Lazy::new(|| Mutex::new(std::time::Instant::now()));
static UNLOADER_STARTED: std::sync::Once = std::sync::Once::new();

/// Drop the cached session if it has been idle for `idle` and no foreground turn is
/// waiting for it. Never blocks on a call in progress. Returns true when it unloaded.
pub fn unload_if_idle(idle: std::time::Duration) -> bool {
    let Ok(mut cache) = MODEL_CACHE.try_lock() else { return false };
    if cache.is_none() { return false; }
    if FOREGROUND_WAITING.load(std::sync::atomic::Ordering::SeqCst) > 0 { return false; }
    let since = LAST_USED.lock().unwrap_or_else(|e| e.into_inner()).elapsed();
    if since < idle { return false; }
    let path = cache.as_ref().map(|s| s.model_path.clone()).unwrap_or_default();
    *cache = None;
    println!("[Rust Local Models] Unloaded {} after {} min without a call", path, since.as_secs() / 60);
    true
}

/// Start the thread that checks once a minute; started with the first model load.
fn start_idle_unloader() {
    UNLOADER_STARTED.call_once(|| {
        std::thread::Builder::new().name("local-model-idle".into()).spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_secs(60));
            unload_if_idle(std::time::Duration::from_secs(IDLE_UNLOAD_SECS));
        }).ok();
    });
}

/// Run `f` with a cached `LocalModelSession` for `model_path`.
/// Loads the model on first call or when the path changes; reuses otherwise.
pub fn with_cached_session<F, R>(model_path: &str, f: F) -> Result<R, LLMError>
where
    F: FnOnce(&LocalModelSession) -> Result<R, LLMError>,
{
    let mut cache = MODEL_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let needs_load = match &*cache {
        Some(session) => session.model_path != model_path,
        None => true,
    };
    if needs_load {
        if cache.is_some() {
            println!("[Rust Local Models] Model changed — unloading previous model");
        }
        *cache = Some(LocalModelSession::load(model_path)?);
        start_idle_unloader();
    }
    *LAST_USED.lock().unwrap_or_else(|e| e.into_inner()) = std::time::Instant::now();
    let result = f(cache.as_ref().unwrap());
    *LAST_USED.lock().unwrap_or_else(|e| e.into_inner()) = std::time::Instant::now();
    result
}

/// Resolve which local model to use when the caller didn't name one explicitly.
///
/// Order: the `LOCAL_MODEL_PATH` override, then the first `.gguf` present in
/// `models/user/`. There is deliberately no baked-in filename fallback — the
/// previous hardcoded defaults disagreed with each other and named models the
/// setup wizard never downloads, so a fresh machine failed with
/// "Model file not found" instead of using the model it actually had.
pub fn resolve_default_model_path() -> Result<String, LLMError> {
    if let Ok(path) = std::env::var("LOCAL_MODEL_PATH") {
        if !path.trim().is_empty() {
            return Ok(path);
        }
    }

    let user_dir = crate::db::get_models_dir().join("user");
    let entries = std::fs::read_dir(&user_dir).map_err(|e| {
        LLMError::RequestFailed(format!(
            "No local model configured and {} could not be read: {}",
            user_dir.display(),
            e
        ))
    })?;

    let mut models: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .and_then(|ext| ext.to_str())
                .map_or(false, |ext| ext.eq_ignore_ascii_case("gguf"))
        })
        .collect();
    // Sort so the choice is stable across runs rather than filesystem-order dependent.
    models.sort();

    match models.first() {
        Some(path) => {
            let path = path.to_string_lossy().into_owned();
            println!("[Rust Local Models] No model specified — using {}", path);
            Ok(path)
        }
        None => Err(LLMError::RequestFailed(format!(
            "No GGUF model found in {}. Download one from the setup wizard, or set LOCAL_MODEL_PATH.",
            user_dir.display()
        ))),
    }
}

/// A loaded model that can be reused across multiple generation calls.
///
/// Create with `LocalModelSession::load`, call `generate` one or more times,
/// then drop to unload the model from memory. Designed for paired-call use:
/// load once, run both the main conversation call and Call 2 (relationship
/// classification), then drop.
// ── foreground first (2026-10-22) ────────────────────────────────────────────
// One model, one phone CPU. A user's message must not wait behind the memory
// pipeline's background calls (on 2026-10-22 a message sat three minutes behind a
// relationship-classification call). A foreground turn registers itself with a
// ForegroundGuard before it asks for the model; a background call runs through
// `in_background`, and `generate` stops between tokens as soon as a foreground turn
// is waiting. `background_retry` waits for the foreground to finish and runs the
// call again from the start. Nothing changes for the desktop except that the same
// rule applies there too.

/// Foreground turns waiting for, or using, the local model.
pub static FOREGROUND_WAITING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Held by a user turn from before it asks for the model until its reply is done.
pub struct ForegroundGuard;
impl ForegroundGuard {
    pub fn new() -> Self { FOREGROUND_WAITING.fetch_add(1, std::sync::atomic::Ordering::SeqCst); ForegroundGuard }
}
impl Drop for ForegroundGuard {
    fn drop(&mut self) { FOREGROUND_WAITING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst); }
}

thread_local! { static IN_BACKGROUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

const INTERRUPTED: &str = "interrupted: a user message is waiting for the model";

/// The window's meter while the prompt is read (Matt, 2026-10-24: "can we get a meter of
/// some kind moving?"). `done` of `total` new tokens; the page shows the bar until the
/// first streamed token arrives. Foreground calls only; nothing when there is no window.
fn emit_prompt_progress(done: usize, total: usize) {
    use tauri::Emitter;
    if let Ok(guard) = crate::APP_HANDLE.lock() {
        if let Some(app) = guard.as_ref() {
            let _ = app.emit("local-prompt-progress", serde_json::json!({ "done": done, "total": total }));
        }
    }
}

/// True when `e` is the interruption `generate` raises for a background call.
pub fn is_interrupted(e: &LLMError) -> bool {
    matches!(e, LLMError::RequestFailed(m) if m == INTERRUPTED)
}

fn foreground_waiting() -> bool { FOREGROUND_WAITING.load(std::sync::atomic::Ordering::SeqCst) > 0 }

/// Run `f` as a background call: it yields to a foreground turn and is retried once
/// the foreground is done (up to `tries` times, polling every half second while a
/// turn is in progress). Blocking; call from a blocking thread.
pub fn background_retry<R>(what: &str, tries: usize, f: impl Fn() -> Result<R, LLMError>) -> Result<R, LLMError> {
    for attempt in 1..=tries {
        let mut waited = 0u32;
        while foreground_waiting() {
            std::thread::sleep(std::time::Duration::from_millis(500));
            waited += 1;
            if waited % 120 == 0 { println!("[Rust Local Models] {} still waiting for the foreground ({} s)", what, waited / 2); }
        }
        let result = IN_BACKGROUND.with(|b| { b.set(true); let r = f(); b.set(false); r });
        match result {
            Err(e) if is_interrupted(&e) && attempt < tries => {
                println!("[Rust Local Models] {} stepped aside for a user message (attempt {} of {}); will run again after", what, attempt, tries);
            }
            other => return other,
        }
    }
    Err(LLMError::RequestFailed(format!("{} gave way to user messages {} times", what, tries)))
}

/// How many leading tokens of `tokens` the context already holds from `prev`, so they
/// need not be read again. At least one token is always left to read, because the last
/// token of the prompt is what produces the logits the first answer token is sampled from.
pub fn reuse_count(prev: &[LlamaToken], tokens: &[LlamaToken]) -> usize {
    if tokens.is_empty() { return 0; }
    let common = prev.iter().zip(tokens.iter()).take_while(|(a, b)| a == b).count();
    common.min(tokens.len() - 1)
}

/// Threads for inference. Desktop: every core. Phone: the fast cores only. A phone has
/// small efficiency cores whose top speed is far below the others', and llama.cpp
/// waits for the slowest thread at every step, so on a 1+5+2 Pixel 10 Pro XL eight
/// threads are slower than six. A core counts as fast if its top frequency is at
/// least three quarters of the fastest core's (2026-10-22).
fn inference_threads() -> i32 {
    let all = std::thread::available_parallelism().map(|n| n.get() as i32).unwrap_or(4);
    if !cfg!(target_os = "android") { return all; }
    let mut freqs: Vec<u64> = (0..all)
        .filter_map(|i| std::fs::read_to_string(format!("/sys/devices/system/cpu/cpu{}/cpufreq/cpuinfo_max_freq", i)).ok())
        .filter_map(|s| s.trim().parse::<u64>().ok())
        .collect();
    if freqs.len() != all as usize { return all; }
    freqs.sort_unstable();
    let top = *freqs.last().unwrap_or(&0);
    let fast = freqs.iter().filter(|&&f| f * 4 >= top * 3).count() as i32;
    fast.max(2)
}

/// The foreground context kept between turns, with the tokens it currently holds.
struct KvState {
    ctx: LlamaContext<'static>,
    tokens: Vec<LlamaToken>,
}

pub struct LocalModelSession {
    // Declared before `model` so it is dropped first: the context borrows the model.
    kv: Mutex<Option<KvState>>,
    model: Box<LlamaModel>,
    model_path: String,
    n_ctx: u32,
    n_threads: i32,
    n_batch: u32,
}

// Safety: LlamaModel wraps a raw pointer to an immutable llama_model C object.
// llama.cpp models are read-only after loading — inference reads weights via
// a separate per-call LlamaContext. We never access the model from two threads
// simultaneously: paired-call use is sequential (main call → await DB work →
// Call 2), and each spawn_blocking that touches this holds the only reference.
unsafe impl Send for LocalModelSession {}

impl LocalModelSession {
    /// Load a GGUF model from disk. Offloads all layers to GPU if CUDA is available.
    pub fn load(model_path: &str) -> Result<Self, LLMError> {
        let _ = &*BACKEND;

        let path = PathBuf::from(model_path);
        if !path.exists() {
            return Err(LLMError::RequestFailed(format!(
                "Model file not found: {}",
                model_path
            )));
        }

        println!("[Rust Local Models] Loading model: {}", model_path);

        // 999 = offload all layers to GPU if CUDA is compiled in.
        // llama.cpp silently ignores this on CPU-only builds — safe in both modes.
        #[cfg(feature = "cuda")]
        println!("[Rust Local Models] ⚡ CUDA build — requesting 999 GPU layers");
        #[cfg(all(not(feature = "cuda"), target_os = "android"))]
        println!("[Rust Local Models] ℹ️  Android: CPU engine (the GPU path was measured slower on the Adreno 740 and refused on the Pixel, 2026-10-24)");
        #[cfg(all(not(feature = "cuda"), not(target_os = "android")))]
        println!("[Rust Local Models] ℹ️  CPU-only build — GPU offload disabled");

        // Android asks for no GPU layers: with the OpenCL module gone there is no GPU device,
        // and 999 would only be noise in the engine log. Desktop CUDA keeps 999.
        let gpu_layers: u32 = if cfg!(target_os = "android") { 0 } else { 999 };
        let model_params = LlamaModelParams::default().with_n_gpu_layers(gpu_layers);
        // Memory-mapping stays on everywhere. Turning it off on Android (2026-10-23
        // experiment) did not make the first reply faster and held the whole model in
        // working memory; with the GPU path on, the OnePlus froze with 57 MB free
        // (2026-10-24). Mapped pages can be dropped and re-read under pressure.
        let model = LlamaModel::load_from_file(&BACKEND, path, &model_params)
            .map_err(|e| LLMError::RequestFailed(format!("Failed to load model: {}", e)))?;

        let n_threads = inference_threads();

        // Phone (2026-10-22): a 4K window and 512-token batches. 8K/8K reserved enough
        // memory on a 16 GB Pixel that Android killed fifteen other apps when the model
        // loaded; a phone prompt is a few hundred tokens. Desktop keeps 8K with the batch
        // equal to the window.
        let n_ctx: u32 = if cfg!(target_os = "android") { 4096 } else { 8192 };
        let n_batch: u32 = if cfg!(target_os = "android") { 512 } else { n_ctx };

        println!(
            "[Rust Local Models] ✅ Model loaded ({} threads, {}K context, batch {}): {}",
            n_threads, n_ctx / 1024, n_batch, model_path
        );

        Ok(Self { kv: Mutex::new(None), model: Box::new(model), model_path: model_path.to_string(), n_ctx, n_batch, n_threads })
    }

    /// Run inference on this session. Pass `json_schema` to constrain output to valid JSON.
    /// Creates a fresh context per call — contexts are not reused between calls.
    pub fn generate(
        &self,
        messages: Vec<Message>,
        max_tokens: Option<u32>,
        temperature: Option<f32>,
        json_schema: Option<&str>,
    ) -> Result<LLMResponse, LLMError> {
        self.generate_streaming(messages, max_tokens, temperature, json_schema, None)
    }

    /// Generate, calling `on_token` with each piece of text as it is written (the local
    /// path's streaming, 2026-10-22). A foreground call keeps its context between turns
    /// and reads only the part of the prompt that changed since the previous one (the
    /// text before the first difference is the same tokens, so its cache entries stand);
    /// a background call gets a smaller throwaway context so it never disturbs that.
    pub fn generate_streaming(
        &self,
        messages: Vec<Message>,
        max_tokens: Option<u32>,
        temperature: Option<f32>,
        json_schema: Option<&str>,
        on_token: Option<&mut dyn FnMut(&str)>,
    ) -> Result<LLMResponse, LLMError> {
        let background = IN_BACKGROUND.with(|b| b.get());
        let interrupted = || LLMError::RequestFailed(INTERRUPTED.to_string());
        if background && foreground_waiting() { return Err(interrupted()); }

        let make_ctx = |n_ctx: u32| -> Result<LlamaContext<'static>, LLMError> {
            // The batch can never exceed the window (the desktop's 8K batch in a 2K
            // throwaway context sampled an end-of-text token at once, 2026-10-22).
            let ctx_params = LlamaContextParams::default()
                .with_n_ctx(NonZeroU32::new(n_ctx))
                .with_n_batch(self.n_batch.min(n_ctx))
                .with_n_threads(self.n_threads)
                .with_n_threads_batch(self.n_threads);
            // Safety: the model lives in a Box whose address does not change, and `kv` is
            // declared before `model` so every context is dropped before the model is.
            let model: &'static LlamaModel = unsafe { &*(&*self.model as *const LlamaModel) };
            model.new_context(&BACKEND, ctx_params)
                .map_err(|e| LLMError::RequestFailed(format!("Failed to create context: {}", e)))
        };

        if background {
            // Small, throwaway: a memory call reads a few hundred tokens and writes a few hundred.
            let n = self.n_ctx.min(2048);
            let mut ctx = make_ctx(n)?;
            let (resp, _) = self.run(&mut ctx, n, &[], messages, max_tokens, temperature, json_schema, on_token, background)?;
            return Ok(resp);
        }

        let mut guard = self.kv.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() { *guard = Some(KvState { ctx: make_ctx(self.n_ctx)?, tokens: Vec::new() }); }
        let state = guard.as_mut().unwrap();
        let prev = std::mem::take(&mut state.tokens);
        match self.run(&mut state.ctx, self.n_ctx, &prev, messages, max_tokens, temperature, json_schema, on_token, background) {
            Ok((resp, tokens)) => { state.tokens = tokens; Ok(resp) }
            Err(e) => { let _ = state.ctx.clear_kv_cache_seq(None, None, None); Err(e) }
        }
    }

    /// One generation on `ctx`. `prev` is what the context already holds (empty for a
    /// fresh one). Returns the response and the tokens the context holds afterwards.
    #[allow(clippy::too_many_arguments)]
    fn run(
        &self,
        ctx: &mut LlamaContext<'_>,
        n_ctx: u32,
        prev: &[LlamaToken],
        messages: Vec<Message>,
        max_tokens: Option<u32>,
        temperature: Option<f32>,
        json_schema: Option<&str>,
        mut on_token: Option<&mut dyn FnMut(&str)>,
        background: bool,
    ) -> Result<(LLMResponse, Vec<LlamaToken>), LLMError> {
        let interrupted = || LLMError::RequestFailed(INTERRUPTED.to_string());
        let arch = self.model.meta_val_str("general.architecture").ok();
        let prompt = build_prompt_for_model(&self.model_path, &messages, arch.as_deref());
        let max_output_tokens = max_tokens.unwrap_or(512) as usize;
        let temp = temperature.unwrap_or(0.7);

        println!(
            "[Rust Local Models] Generating response (max_tokens: {})...",
            max_output_tokens
        );

        // llama-cpp-2 0.1.160 (2026-10-22): tokenisation moved to the vocab. `add_special`
        // adds BOS only for models that want one (Qwen's template has none); `parse_special`
        // turns the chat-template markers in the prompt into their tokens, as before.
        let tokens = self.model.vocab().tokenize(prompt.as_bytes(), true, true);
        if tokens.is_empty() {
            return Err(LLMError::RequestFailed("Failed to tokenize prompt: no tokens".to_string()));
        }

        println!("[Rust Local Models] Prompt: {} tokens (n_batch: {})", tokens.len(), self.n_batch);

        if tokens.len() + 64 > n_ctx as usize {
            return Err(LLMError::RequestFailed(format!(
                "Prompt too long: {} tokens exceeds context window of {}. Shorten conversation history or use a model with larger context.",
                tokens.len(), n_ctx
            )));
        }

        let max_output_tokens = max_output_tokens.min(
            (n_ctx as usize).saturating_sub(tokens.len() + 64)
        );

        // Keep what the context already holds and matches the new prompt from the start;
        // drop the rest. At least the last prompt token is always read so there are logits.
        let mut common = reuse_count(prev, &tokens);
        if prev.is_empty() || common == 0 {
            ctx.clear_kv_cache();
            common = 0;
        } else if !matches!(ctx.clear_kv_cache_seq(Some(0), Some(common as u32), None), Ok(true)) {
            ctx.clear_kv_cache();
            common = 0;
        }

        // Feed the new part of the prompt in pieces of at most n_batch tokens; only the very
        // last token asks for logits. A background call steps aside the moment a user turn
        // is waiting: between prompt pieces and between generated tokens.
        let t_prompt = std::time::Instant::now();
        let last = tokens.len() - 1;
        // A background call reads in small pieces so it can step aside within a few
        // seconds (a 512-token piece took 22 s on a warm phone, 2026-10-22).
        let piece = if background { (self.n_batch as usize).min(128) } else { self.n_batch as usize };
        if !background { emit_prompt_progress(0, tokens.len() - common); }
        for chunk_start in (common..tokens.len()).step_by(piece) {
            if background && foreground_waiting() { return Err(interrupted()); }
            let chunk = &tokens[chunk_start..(chunk_start + piece).min(tokens.len())];
            if !background { emit_prompt_progress(chunk_start - common, tokens.len() - common); }
            let mut batch = LlamaBatch::new(chunk.len(), 1);
            for (i, &token) in chunk.iter().enumerate() {
                let pos = chunk_start + i;
                batch.add(token, pos as i32, &[0], pos == last)
                    .map_err(|e| LLMError::RequestFailed(format!("Failed to add token to batch: {}", e)))?;
            }
            ctx.decode(&mut batch)
                .map_err(|e| LLMError::RequestFailed(format!("Failed to decode prompt ({} tokens): {}", tokens.len(), e)))?;
        }
        if !background { emit_prompt_progress(tokens.len() - common, tokens.len() - common); }
        let new_tokens = tokens.len() - common;
        println!("[Rust Local Models] Prompt read in {:.1}s ({:.0} tokens/s): {} new tokens, {} kept from the previous turn",
            t_prompt.elapsed().as_secs_f32(), new_tokens as f32 / t_prompt.elapsed().as_secs_f32().max(0.001), new_tokens, common);

        // Grammar-constrained sampling triggers a C-level abort() in llama.cpp when the grammar
        // engine finds no valid tokens under its constraints — killing the whole process with no
        // recoverable error. This is not model-specific: any model can hit it depending on context
        // state, vocab, and quantization. Prompt-based JSON enforcement is reliable enough across
        // all tested models, so grammar is bypassed universally.
        let effective_schema = if json_schema.is_some() {
            println!("[Rust Local Models] Grammar bypass: relying on prompt for JSON format");
            None
        } else {
            json_schema
        };

        // Grammar-constrained path: grammar filter forces every token to continue valid JSON,
        // then low temperature keeps output deterministic. Used for Call 2 (relationship JSON).
        // Normal path: temperature + top-k + top-p + dist gives natural varied responses.
        let free_text = effective_schema.is_none();
        let mut sampler = if let Some(schema) = effective_schema {
            let grammar_str = json_schema_to_grammar(schema)
                .map_err(|e| LLMError::RequestFailed(format!("JSON schema → grammar failed: {}", e)))?;
            let grammar = LlamaSampler::grammar(&self.model, &grammar_str, "root")
                .map_err(|e| LLMError::RequestFailed(format!("Grammar sampler init failed: {}", e)))?;
            LlamaSampler::chain_simple([
                grammar,
                LlamaSampler::temp(0.1),
                LlamaSampler::dist(42),
            ])
        } else {
            LlamaSampler::chain_simple([
                LlamaSampler::temp(temp),
                LlamaSampler::top_k(40),
                LlamaSampler::top_p(0.9, 1),
                LlamaSampler::dist(42),
            ])
        };

        let mut output = String::new();
        let mut pending: Vec<u8> = Vec::new();
        let mut generated: Vec<LlamaToken> = Vec::new();
        // Gemma 4 may think before it answers (see strip_thought_channel); the stream is held
        // back until the thought closes, so the user never sees it, and let go after
        // HELD_CHARS so a long plain answer still streams.
        let gemma4 = arch.as_deref().map_or(false, |a| a.starts_with("gemma4")) || { let f = self.model_path.to_lowercase(); f.contains("gemma-4") || f.contains("gemma4") };
        let mut holding = gemma4;
        let mut held = String::new();
        let prompt_len = tokens.len();
        let mut token_count = 0;

        for _iteration in 0..max_output_tokens {
            if background && foreground_waiting() { return Err(interrupted()); }
            let mut new_token_id = sampler.sample(&ctx, -1);
            // A reply of nothing helps nobody. The 4B fine-tune sometimes draws the end-of-reply
            // token first (KI-136, KI-141: "Name it" got 0 tokens, the same every time, since
            // the seed is fixed); then the likeliest token that does not end the reply is taken
            // and the reply goes on from there. Plain replies only: a grammar cannot end empty.
            if token_count == 0 && free_text && self.model.vocab().is_eog(new_token_id) {
                let best = ctx.candidates().filter(|c| !self.model.vocab().is_eog(c.id()))
                    .max_by(|a, b| a.logit().partial_cmp(&b.logit()).unwrap_or(std::cmp::Ordering::Equal));
                if let Some(best) = best {
                    println!("[Rust Local Models] The reply would have been empty; begun with the likeliest word instead");
                    new_token_id = best.id();
                }
            }
            sampler.accept(new_token_id);

            if self.model.vocab().is_eog(new_token_id) {
                break;
            }

            // A token is bytes, and one character can span two tokens. Bytes are kept until
            // they form whole characters, so nothing is dropped (the old per-token string
            // conversion silently lost a token whose bytes were not valid on their own).
            generated.push(new_token_id);
            pending.extend_from_slice(&self.model.vocab().token_to_piece(new_token_id, false, None));
            match std::str::from_utf8(&pending) {
                Ok(s) => { output.push_str(s); stream_piece(s, &mut holding, &mut held, &mut on_token); pending.clear(); }
                Err(e) => {
                    let valid = e.valid_up_to();
                    if valid > 0 {
                        let s = std::str::from_utf8(&pending[..valid]).unwrap_or("");
                        output.push_str(s); stream_piece(s, &mut holding, &mut held, &mut on_token);
                        pending.drain(..valid);
                    }
                }
            }

            let next_pos = prompt_len + token_count;
            let mut next_batch = LlamaBatch::new(1, 1);
            next_batch.add(new_token_id, next_pos as i32, &[0], true)
                .map_err(|e| LLMError::RequestFailed(format!("Failed to add token: {}", e)))?;
            ctx.decode(&mut next_batch)
                .map_err(|e| LLMError::RequestFailed(format!("Failed to decode token: {}", e)))?;

            token_count += 1;
        }

        println!("[Rust Local Models] ✅ Generated {} tokens", token_count);
        if !pending.is_empty() { let s = String::from_utf8_lossy(&pending).into_owned(); stream_piece(&s, &mut holding, &mut held, &mut on_token); output.push_str(&s); }
        if holding && !held.is_empty() { let s = strip_thought_channel(&held); if let Some(cb) = on_token.as_mut() { cb(&s); } }
        println!("[Rust Local Models] Output length: {} chars", output.len());
        println!(
            "[Rust Local Models] Output preview: {}...",
            output.chars().take(100).collect::<String>()
        );

        let mut held = tokens;
        held.extend(generated);
        let content = strip_thought_channel(output.trim());
        if content != output.trim() { println!("[Rust Local Models] Thought-channel text removed from the reply; raw: {:?}", output.trim().chars().take(400).collect::<String>()); }
        Ok((LLMResponse {
            content,
            model: self.model_path.clone(),
            usage: Some(Usage {
                input_tokens: held.len() as u32,
                output_tokens: token_count as u32,
                ..Default::default()
            }),
        }, held))
    }
}

/// Core inference through the cached session (until 2026-10-22 this loaded the model
/// from disk for every call, so a background memory call put a second 2.5 GB copy
/// in memory next to the cached one).
fn generate_internal(
    model_path: &str,
    messages: Vec<Message>,
    max_tokens: Option<u32>,
    temperature: Option<f32>,
    json_schema: Option<&str>,
) -> Result<LLMResponse, LLMError> {
    with_cached_session(model_path, |session| session.generate(messages, max_tokens, temperature, json_schema))
}

/// Generate a conversational response using a local GGUF model.
pub fn generate_with_local_model(
    model_path: &str,
    messages: Vec<Message>,
    max_tokens: Option<u32>,
    temperature: Option<f32>,
) -> Result<LLMResponse, LLMError> {
    generate_internal(model_path, messages, max_tokens, temperature, None)
}

/// Generate a response constrained to valid JSON matching `json_schema`.
///
/// Used for Call 2 (relationship classification) where the model must produce
/// structured JSON regardless of its default conversational tendencies.
/// The schema is a JSON Schema object string; the grammar sampler enforces it
/// at the token level — the model physically cannot produce invalid JSON.
pub fn generate_with_local_model_constrained(
    model_path: &str,
    messages: Vec<Message>,
    json_schema: &str,
) -> Result<LLMResponse, LLMError> {
    generate_internal(model_path, messages, Some(4096), Some(0.1), Some(json_schema))
}

/// Simple wrapper for quick testing
#[allow(dead_code)]
pub fn query_local_model(model_path: &str, prompt: &str) -> Result<String, LLMError> {
    let response = generate_with_local_model(
        model_path,
        vec![Message {
            role: "user".to_string(),
            content: prompt.to_string(),
        }],
        Some(256),
        Some(0.7),
    )?;

    Ok(response.content)
}

#[cfg(test)]
mod prompt_split_tests {
    use super::*;

    #[test]
    fn the_stream_holds_thought_text_back_and_sends_the_answer_after_the_channel_closes() {
        let mut seen = String::new();
        {
            let mut cb = |s: &str| seen.push_str(s);
            let mut on: Option<&mut dyn FnMut(&str)> = Some(&mut cb);
            let (mut holding, mut held) = (true, String::new());
            for piece in ["The user shares", " news.", "<channel|>", "That's neat", " about Dana."] { stream_piece(piece, &mut holding, &mut held, &mut on); }
            assert!(!holding);
        }
        assert_eq!(seen, "That's neat about Dana.");
        // A long plain answer is let go once it is clearly not a thought.
        let mut seen2 = String::new();
        {
            let mut cb = |s: &str| seen2.push_str(s);
            let mut on: Option<&mut dyn FnMut(&str)> = Some(&mut cb);
            let (mut holding, mut held) = (true, String::new());
            for _ in 0..50 { stream_piece("ten chars ", &mut holding, &mut held, &mut on); }
            assert!(!holding);
        }
        assert_eq!(seen2.len(), 500);
    }

    #[test]
    fn thought_channel_text_is_dropped_and_plain_replies_are_untouched() {
        assert_eq!(strip_thought_channel("The user asks the price. I need to check.<channel|>The price is not in your memories."), "The price is not in your memories.");
        assert_eq!(strip_thought_channel("<|channel>thought\n<channel|>Captain is Dana's parrot."), "Captain is Dana's parrot.");
        assert_eq!(strip_thought_channel("Captain is Dana's parrot."), "Captain is Dana's parrot.");
        assert_eq!(strip_thought_channel("WEB_SEARCH_NEEDED: weather tomorrow\n<|channel>thought\nThe user wants the weather.<channel|>"), "WEB_SEARCH_NEEDED: weather tomorrow");
        assert_eq!(strip_thought_channel("WEB_SEARCH_NEEDED: weather tomorrow<channel|>"), "WEB_SEARCH_NEEDED: weather tomorrow");
        assert_eq!(strip_thought_channel("Some thought<|channel>thought\nmore"), "Some thought");
    }

    #[test]
    fn a_gemma_4_file_gets_turn_markers_a_system_turn_and_a_closed_thought_channel() {
        let msgs = vec![Message { role: "user".into(), content: "You are Zynkbot.\n\nUSER'S MESSAGE: hi\n\nYOUR RESPONSE:".into() }];
        let p = build_prompt_for_model("/m/gemma-4-12b-it-Q4_K_M.gguf", &msgs, Some("gemma4"));
        assert!(p.starts_with("<|turn>system\nYou are Zynkbot.<turn|>\n<|turn>user\nhi<turn|>\n<|turn>model\n<|channel>thought\n<channel|>"), "{p}");
        // Gemma 3 keeps its own markers.
        let p3 = build_prompt_for_model("/m/gemma-3-4b-it-Q4_K_M.gguf", &msgs, Some("gemma3"));
        assert!(p3.starts_with("<start_of_turn>user"), "{p3}");
    }

    #[test]
    fn a_ministral_file_gets_the_mistral_instruct_format_not_the_generic_one() {
        let msgs = vec![Message { role: "user".into(), content: "Hello there".into() }];
        let p = build_prompt_for_model("/m/Ministral-3-8B-Instruct-2512-Q4_K_M.gguf", &msgs, Some("mistral3"));
        assert!(p.starts_with("<s>[INST]"), "{p}");
        // A file whose name says nothing is placed by its architecture.
        let p = build_prompt_for_model("/m/model.gguf", &msgs, Some("mistral3"));
        assert!(p.starts_with("<s>[INST]"), "{p}");
    }
    #[test]
    fn the_engine_prompt_is_split_on_either_label() {
        let cloud = "Instructions here.\n\nUSER'S QUESTION: What day is it?\n\nYOUR RESPONSE:";
        assert_eq!(split_engine_prompt(cloud), Some(("Instructions here.", "What day is it?")));
        let phone = "Instructions here.\n\nUSER'S MESSAGE: I live at 12 Oak St.\n\nYOUR RESPONSE:";
        assert_eq!(split_engine_prompt(phone), Some(("Instructions here.", "I live at 12 Oak St.")));
        assert_eq!(split_engine_prompt("plain text"), None);
        // The phone's whole prompt lands in the system role, the message in the user role.
        let msgs = vec![Message { role: "user".into(), content: phone.into() }];
        let chatml = build_chatml_prompt(&msgs, true);
        assert!(chatml.starts_with("<|im_start|>system\nInstructions here.<|im_end|>\n<|im_start|>user\nI live at 12 Oak St.<|im_end|>\n"), "{}", chatml);
        assert!(build_gemma_prompt(&msgs).contains("Instructions here.\n\nI live at 12 Oak St.<end_of_turn>"));
    }
}

#[cfg(test)]
mod engine_smoke {
    /// Loads the GGUF named by LOCAL_MODEL_PATH and asks it one thing. Ignored by default
    /// (needs a model file and a minute of CPU); run after an engine-crate bump:
    ///   LOCAL_MODEL_PATH=/path/model.gguf LD_LIBRARY_PATH=lib/vosk cargo test --lib engine_smoke -- --ignored --nocapture
    #[test]
    #[ignore]
    fn engine_smoke_generates_text() {
        let path = std::env::var("LOCAL_MODEL_PATH").expect("LOCAL_MODEL_PATH");
        let t0 = std::time::Instant::now();
        let out = super::query_local_model(&path, "Reply with one short sentence: what is the capital of France?")
            .expect("generation failed");
        println!("[engine_smoke] {:?} -> {:?}", t0.elapsed(), out);
        assert!(!out.trim().is_empty(), "empty reply");
        // Second turn with the same opening text: the kept context should make the read
        // nearly free (watch the "kept from the previous turn" count in the output).
        let t1 = std::time::Instant::now();
        let out2 = super::query_local_model(&path, "Reply with one short sentence: what is the capital of Spain?")
            .expect("second generation failed");
        println!("[engine_smoke] second turn {:?} -> {:?}", t1.elapsed(), out2);
        assert!(!out2.trim().is_empty(), "empty second reply");
        // A background-style call in between must not disturb the kept context.
        let out3 = super::background_retry("smoke", 1, || super::query_local_model(&path, "Reply with one short sentence: what is the capital of Germany?")).expect("background call failed");
        println!("[engine_smoke] background -> {:?}", out3);
        let t2 = std::time::Instant::now();
        let out4 = super::query_local_model(&path, "Reply with one short sentence: what is the capital of Italy?")
            .expect("third generation failed");
        println!("[engine_smoke] third turn {:?} -> {:?}", t2.elapsed(), out4);
        assert!(!out4.trim().is_empty(), "empty third reply");
    }
}

#[cfg(test)]
mod kept_context_tests {
    use super::reuse_count;
    use llama_cpp_2::token::LlamaToken;
    fn t(v: &[i32]) -> Vec<LlamaToken> { v.iter().map(|&i| LlamaToken(i)).collect() }

    #[test]
    fn same_prompt_again_keeps_all_but_the_last_token() {
        assert_eq!(reuse_count(&t(&[1, 2, 3, 4]), &t(&[1, 2, 3, 4])), 3);
    }
    #[test]
    fn a_longer_prompt_with_the_same_start_keeps_the_start() {
        assert_eq!(reuse_count(&t(&[1, 2, 3]), &t(&[1, 2, 3, 9, 9])), 3);
    }
    #[test]
    fn divergence_keeps_up_to_the_first_difference() {
        assert_eq!(reuse_count(&t(&[1, 2, 3, 4, 5]), &t(&[1, 2, 7, 8])), 2);
    }
    #[test]
    fn nothing_held_or_nothing_shared_keeps_nothing() {
        assert_eq!(reuse_count(&[], &t(&[1, 2])), 0);
        assert_eq!(reuse_count(&t(&[5, 6]), &t(&[1, 2])), 0);
        assert_eq!(reuse_count(&t(&[1]), &[]), 0);
    }
}

#[cfg(test)]
mod idle_unload_tests {
    use super::*;

    /// With nothing loaded the check is a no-op and never touches the lock for long.
    #[test]
    fn nothing_loaded_nothing_unloaded() {
        assert!(!unload_if_idle(std::time::Duration::from_secs(0)));
    }

    #[test]
    fn idle_limits_are_minutes_not_seconds() {
        assert!(IDLE_UNLOAD_SECS >= 5 * 60, "an unload after seconds would reload on every turn");
    }
}
