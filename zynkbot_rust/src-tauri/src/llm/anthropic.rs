use super::{LLMError, LLMResponse, Message, Usage};
use futures::StreamExt;
use reqwest;
use serde::{Deserialize, Serialize};

#[allow(dead_code)]
const ANTHROPIC_API_URL: &str = "https://api.anthropic.com/v1/messages";

/// Anthropic API request structure
#[derive(Debug, Serialize)]
#[allow(dead_code)]
struct AnthropicRequest {
    model: String,
    max_tokens: u32,
    /// The messages as JSON: plain `{role, content}` pairs, or one user message cut into
    /// text blocks with cache marks (`cached_content`).
    messages: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_config: Option<serde_json::Value>,
}

/// Whether the model takes `output_config.effort`: Opus from 4.5, Sonnet from 4.6, Haiku
/// from 5, and every Fable, Mythos or 5-series id. Older ids reject the field.
pub(crate) fn supports_effort(model: &str) -> bool {
    let m = model.to_lowercase();
    let rest = match m.strip_prefix("claude-") { Some(r) => r, None => return false };
    let (family, ver) = match rest.split_once('-') { Some(x) => x, None => return false };
    // The older naming put the number first ("claude-3-5-sonnet-20241022",
    // "claude-3-7-sonnet-20250219", "claude-3-opus-…"): none of those take the field.
    // Until 2026-11-26 "3-5-…" parsed as major 5 and was sent effort (code review).
    if family.chars().next().map_or(false, |c| c.is_ascii_digit()) { return false; }
    let mut parts = ver.split('-').filter_map(|p| p.parse::<u32>().ok());
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    match family {
        "opus" => (major, minor) >= (4, 5),
        "sonnet" => (major, minor) >= (4, 6),
        "haiku" => major >= 5,
        "fable" | "mythos" => true,
        _ => major >= 5,
    }
}

/// How hard the model thinks before it answers (2026-11-17). Sonnet 5, Opus 5 and their
/// successors think whenever the request does not say how much, and the thinking counts
/// against max_tokens: on the Pixel (2026-11-16) an Editing reply thought through its
/// whole 4096-token allowance and wrote nothing, and another took 87 s. "low" is the
/// level for conversation; ZYNK_CLOUD_EFFORT overrides it (low, medium, high).
pub(crate) fn effort_config(model: &str) -> Option<serde_json::Value> {
    if !supports_effort(model) { return None; }
    let level = std::env::var("ZYNK_CLOUD_EFFORT").ok().map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty()).unwrap_or_else(|| "low".to_string());
    Some(serde_json::json!({ "effort": level }))
}

// --- Streaming SSE types ---

#[derive(Debug, Deserialize)]
struct AnthropicSSEEvent {
    #[serde(rename = "type")]
    event_type: String,
    #[serde(default)]
    delta: Option<AnthropicStreamDelta>,
    #[serde(default)]
    usage: Option<AnthropicStreamUsage>,
    /// On `message_start` the counts sit one level down, in `message.usage`. Until
    /// 2026-12-09 only the top level was read, so the input count of a stream was never
    /// seen and stayed 0.
    #[serde(default)]
    message: Option<AnthropicStreamMessage>,
    /// Present on `{"type":"error",...}` events, which Anthropic sends inside an
    /// otherwise successful stream for overload and rate-limit conditions.
    #[serde(default)]
    error: Option<AnthropicStreamError>,
}

#[derive(Debug, Deserialize)]
struct AnthropicStreamError {
    #[serde(rename = "type", default)]
    error_type: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AnthropicStreamDelta {
    #[serde(rename = "type", default)]
    delta_type: Option<String>,
    #[serde(default)]
    text: Option<String>,
    /// On the message_delta event: end_turn, max_tokens, stop_sequence, refusal.
    #[serde(default)]
    stop_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AnthropicStreamMessage {
    #[serde(default)]
    usage: Option<AnthropicStreamUsage>,
}

#[derive(Debug, Deserialize)]
struct AnthropicStreamUsage {
    #[serde(default)]
    input_tokens: Option<u32>,
    #[serde(default)]
    output_tokens: Option<u32>,
    /// Written to the prompt cache by this request, and read from it (see `cached_content`).
    #[serde(default)]
    cache_creation_input_tokens: Option<u32>,
    #[serde(default)]
    cache_read_input_tokens: Option<u32>,
}

/// The counts of one stream, gathered from its events: `message_start` carries the input
/// side, `message_delta` the output (and, on newer API versions, the input side again).
#[derive(Debug, Default)]
struct StreamCounts { usage: Usage }
impl StreamCounts {
    fn take(&mut self, u: &AnthropicStreamUsage) {
        if let Some(n) = u.input_tokens { self.usage.input_tokens = n; }
        if let Some(n) = u.output_tokens { self.usage.output_tokens = n; }
        if let Some(n) = u.cache_creation_input_tokens { self.usage.cache_write_tokens = n; }
        if let Some(n) = u.cache_read_input_tokens { self.usage.cache_read_tokens = n; }
    }
    fn of(&mut self, event: &AnthropicSSEEvent) {
        if let Some(u) = event.message.as_ref().and_then(|m| m.usage.as_ref()) { self.take(u); }
        if let Some(u) = event.usage.as_ref() { self.take(u); }
    }
}

/// One user message as text blocks, for Anthropic's prompt cache (2026-12-09, KI-170).
/// `pieces` is the prompt cut where the engine marked it (conversation_engine::CACHE_CUT):
/// the instructions, the thread in pieces of ten messages, and last the part that changes
/// with every question. The cache keeps a beginning only up to a block that is marked, and
/// finds it again only while that beginning is the same text: so the instructions are
/// marked, and the last full piece of the thread. The next question then reads everything
/// up to that piece at the cache price (a tenth, or less on newer models) and pays the full
/// price only for the newest messages. A beginning shorter than the model's minimum (512 to
/// 1,024 tokens on current models) is simply not cached. Entries live five minutes from the
/// request that last used them.
pub fn cached_content(pieces: &[String]) -> serde_json::Value {
    let kept: Vec<&String> = pieces.iter().filter(|p| !p.trim().is_empty()).collect();
    let last = kept.len().saturating_sub(1);
    serde_json::Value::Array(kept.iter().enumerate().map(|(i, text)| {
        // The last block is never marked: it is new every time, and marking it would pay
        // the cache's write price for text nobody reads again.
        if i < last && (i == 0 || i + 1 == last) {
            serde_json::json!({ "type": "text", "text": text, "cache_control": { "type": "ephemeral" } })
        } else {
            serde_json::json!({ "type": "text", "text": text })
        }
    }).collect())
}

/// Anthropic API response structure
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct AnthropicResponse {
    id: String,
    model: String,
    content: Vec<ContentBlock>,
    usage: UsageInfo,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct ContentBlock {
    #[serde(rename = "type")]
    content_type: String,
    // Only some block types carry `text` — thinking, redacted_thinking and tool_use
    // blocks do not. Without a default, one such block made serde reject the whole
    // response with "error decoding response body", which is what dropped Anthropic
    // out of ensemble Phase 1 while the streaming coordinator path still worked.
    // The consumer below already filters to content_type == "text"; it just never
    // got the chance to run. The streaming structs in this file are defensive the
    // same way.
    #[serde(default)]
    text: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct UsageInfo {
    input_tokens: u32,
    output_tokens: u32,
    #[serde(default)]
    cache_creation_input_tokens: Option<u32>,
    #[serde(default)]
    cache_read_input_tokens: Option<u32>,
}

/// Send a message to Claude via Anthropic API
/// This replaces Python's anthropic.Anthropic().messages.create()
#[allow(dead_code)]
pub async fn send_message(
    api_key: &str,
    model: &str,
    messages: Vec<Message>,
    system_prompt: Option<String>,
    max_tokens: Option<u32>,
    temperature: Option<f32>,
) -> Result<LLMResponse, LLMError> {
    let messages = crate::containment::messages_for_cloud(messages);   // Elder mode: numbers kept back
    let system_prompt = system_prompt.map(|s| crate::containment::for_cloud(&s).into_owned());
    let client = reqwest::Client::new();

    let request_body = AnthropicRequest {
        model: model.to_string(),
        max_tokens: max_tokens.unwrap_or(4096),
        messages: serde_json::to_value(&messages).map_err(|e| LLMError::RequestFailed(e.to_string()))?,
        system: system_prompt,
        temperature,
        stream: None,
        output_config: effort_config(model),
    };

    println!("[Rust Anthropic] Sending request to Claude: {}", model);

    let response = client
        .post(ANTHROPIC_API_URL)
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .json(&request_body)
        .send()
        .await
        .map_err(|e| LLMError::RequestFailed(e.to_string()))?;

    let status = response.status();
    if !status.is_success() {
        let error_text = response
            .text()
            .await
            .unwrap_or_else(|_| "Unknown error".to_string());
        return Err(LLMError::APIError(format!(
            "Status {}: {}",
            status, error_text
        )));
    }

    let anthropic_response: AnthropicResponse = response
        .json()
        .await
        .map_err(|e| LLMError::InvalidResponse(e.to_string()))?;

    // Extract text from content blocks
    let content = anthropic_response
        .content
        .into_iter()
        .filter(|block| block.content_type == "text")
        .map(|block| block.text)
        .collect::<Vec<String>>()
        .join("\n");

    println!("[Rust Anthropic] ✅ Received response from Claude");

    let usage = Usage {
        input_tokens: anthropic_response.usage.input_tokens,
        output_tokens: anthropic_response.usage.output_tokens,
        cache_read_tokens: anthropic_response.usage.cache_read_input_tokens.unwrap_or(0),
        cache_write_tokens: anthropic_response.usage.cache_creation_input_tokens.unwrap_or(0),
    };
    crate::usage_log::note("anthropic", model, crate::usage_log::Call { usage: usage.clone(), ..Default::default() });

    Ok(LLMResponse {
        content,
        model: anthropic_response.model,
        usage: Some(usage),
    })
}

/// Send a message to Claude via Anthropic API with SSE token streaming.
/// Calls `on_token` for each text delta as it arrives, then returns the
/// complete LLMResponse (with accumulated content) when the stream closes.
/// True for the errors Anthropic asks callers to retry after a short wait:
/// HTTP 529 / `overloaded_error` and HTTP 429 / `rate_limit_error`.
pub(crate) fn is_retryable(err: &LLMError) -> bool {
    let msg = err.to_string();
    msg.contains("overloaded") || msg.contains("529") || msg.contains("rate_limit") || msg.contains("429")
}

/// Streams a reply, retrying once after a short pause if Anthropic reports overload
/// or a rate limit before any text has been emitted. A retry after text has reached
/// the page would repeat that text, so it is not attempted.
#[allow(dead_code)]
pub async fn send_message_streaming<F>(
    api_key: &str,
    model: &str,
    messages: Vec<Message>,
    system_prompt: Option<String>,
    max_tokens: Option<u32>,
    temperature: Option<f32>,
    on_token: F,
) -> Result<LLMResponse, LLMError>
where
    F: Fn(String),
{
    let messages = crate::containment::messages_for_cloud(messages);   // Elder mode: numbers kept back
    let system_prompt = system_prompt.map(|s| crate::containment::for_cloud(&s).into_owned());
    let messages = serde_json::to_value(&messages).map_err(|e| LLMError::RequestFailed(e.to_string()))?;
    stream_with_retry(api_key, model, messages, system_prompt, max_tokens, temperature, on_token).await
}

/// `send_message_streaming` for a prompt cut into pieces: one user message whose text blocks
/// carry the cache marks (`cached_content`). The reply is the same; what changes is the bill.
pub async fn send_pieces_streaming<F>(
    api_key: &str,
    model: &str,
    pieces: &[String],
    max_tokens: Option<u32>,
    on_token: F,
) -> Result<LLMResponse, LLMError>
where
    F: Fn(String),
{
    let pieces_for_cloud: Vec<String> = pieces.iter().map(|p| crate::containment::for_cloud(p).into_owned()).collect();   // Elder mode: numbers kept back
    let pieces: &[String] = &pieces_for_cloud;
    let messages = serde_json::json!([{ "role": "user", "content": cached_content(pieces) }]);
    stream_with_retry(api_key, model, messages, None, max_tokens, None, on_token).await
}

async fn stream_with_retry<F>(
    api_key: &str,
    model: &str,
    messages: serde_json::Value,
    system_prompt: Option<String>,
    max_tokens: Option<u32>,
    temperature: Option<f32>,
    on_token: F,
) -> Result<LLMResponse, LLMError>
where
    F: Fn(String),
{
    let emitted = std::sync::atomic::AtomicBool::new(false);
    let first = send_message_streaming_once(
        api_key, model, messages.clone(), system_prompt.clone(), max_tokens, temperature,
        |t| { emitted.store(true, std::sync::atomic::Ordering::SeqCst); on_token(t) },
    ).await;
    match first {
        Err(ref e) if is_retryable(e) && !emitted.load(std::sync::atomic::Ordering::SeqCst) => {
            println!("[Rust Anthropic] Retrying once in 3 s after: {}", e);
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            send_message_streaming_once(
                api_key, model, messages, system_prompt, max_tokens, temperature, on_token,
            ).await
        }
        other => other,
    }
}

async fn send_message_streaming_once<F>(
    api_key: &str,
    model: &str,
    messages: serde_json::Value,
    system_prompt: Option<String>,
    max_tokens: Option<u32>,
    temperature: Option<f32>,
    on_token: F,
) -> Result<LLMResponse, LLMError>
where
    F: Fn(String),
{
    let client = reqwest::Client::new();

    let request_body = AnthropicRequest {
        model: model.to_string(),
        max_tokens: max_tokens.unwrap_or(4096),
        messages,
        system: system_prompt,
        temperature,
        stream: Some(true),
        output_config: effort_config(model),
    };

    println!("[Rust Anthropic] Starting streaming request to Claude: {}", model);

    let response = client
        .post(ANTHROPIC_API_URL)
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .json(&request_body)
        .send()
        .await
        .map_err(|e| LLMError::RequestFailed(e.to_string()))?;

    let status = response.status();
    if !status.is_success() {
        let error_text = response
            .text()
            .await
            .unwrap_or_else(|_| "Unknown error".to_string());
        return Err(LLMError::APIError(format!(
            "Status {}: {}",
            status, error_text
        )));
    }

    let mut byte_stream = response.bytes_stream();
    let mut line_buffer = String::new();
    let mut full_text = String::new();
    let mut counts = StreamCounts::default();
    let mut stop_reason: Option<String> = None;

    while let Some(chunk_result) = byte_stream.next().await {
        if crate::GENERATION_CANCELLED.load(std::sync::atomic::Ordering::SeqCst) {
            println!("[Rust Anthropic] 🛑 Cancelled mid-stream");
            break;
        }
        let bytes = chunk_result.map_err(|e| LLMError::RequestFailed(e.to_string()))?;
        let text = String::from_utf8_lossy(&bytes);
        line_buffer.push_str(&text);

        // Process all complete lines in the buffer
        while let Some(newline_pos) = line_buffer.find('\n') {
            let line = line_buffer[..newline_pos].trim().to_string();
            line_buffer = line_buffer[newline_pos + 1..].to_string();

            if !line.starts_with("data: ") {
                continue;
            }

            let data = &line[6..];
            if data == "[DONE]" {
                break;
            }

            let event: AnthropicSSEEvent = match serde_json::from_str(data) {
                Ok(e) => e,
                Err(_) => continue, // Skip malformed lines
            };
            counts.of(&event);

            match event.event_type.as_str() {
                "content_block_delta" => {
                    if let Some(delta) = event.delta {
                        if delta.delta_type.as_deref() == Some("text_delta") {
                            if let Some(text) = delta.text {
                                full_text.push_str(&text);
                                on_token(text);
                            }
                        }
                    }
                }
                "message_start" => {}
                "message_delta" => {
                    if let Some(d) = event.delta {
                        if d.stop_reason.is_some() { stop_reason = d.stop_reason; }
                    }
                }
                // Until 2026-10-21 this fell into the catch-all below: four replies
                // that day ended as "Streaming complete (0 tokens)" with the page
                // showing an empty bubble, because the overload error never surfaced.
                "error" => {
                    let (kind, msg) = event.error
                        .map(|e| (e.error_type.unwrap_or_default(), e.message.unwrap_or_default()))
                        .unwrap_or_default();
                    println!("[Rust Anthropic] ✗ Error event in stream: {} — {}", kind, msg);
                    return Err(LLMError::APIError(format!("{}: {}", kind, msg)));
                }
                "ping" | "content_block_start" | "content_block_stop" | "message_stop" => {}
                other => println!("[Rust Anthropic] Unrecognised stream event: {}", other),
            }
        }
    }

    let u = &counts.usage;
    println!("[Rust Anthropic] ✅ Streaming complete ({} tokens out; in: {} at full price, {} written to the cache, {} read from it)", u.output_tokens, u.input_tokens, u.cache_write_tokens, u.cache_read_tokens);
    // Counted before the check below: a reply that came back empty was paid for all the same.
    crate::usage_log::note("anthropic", model, crate::usage_log::Call { usage: counts.usage.clone(), ..Default::default() });
    if let Err(e) = starved_of_text(&full_text, stop_reason.as_deref(), max_tokens.unwrap_or(4096)) { return Err(e); }

    Ok(LLMResponse {
        content: full_text,
        model: model.to_string(),
        usage: Some(counts.usage),
    })
}

/// A stream that hit max_tokens with no text: the model spent the whole allowance
/// thinking (2026-11-16, Pixel: "Vision streaming complete (4096 tokens)" and an empty
/// reply). Named for what happened instead of "empty reply".
fn starved_of_text(text: &str, stop_reason: Option<&str>, max_tokens: u32) -> Result<(), LLMError> {
    if text.trim().is_empty() && stop_reason == Some("max_tokens") {
        println!("[Rust Anthropic] ✗ The model spent its whole allowance of {} tokens thinking and wrote no text", max_tokens);
        return Err(LLMError::APIError(format!("the model spent its whole reply allowance ({} tokens) thinking and wrote no text", max_tokens)));
    }
    Ok(())
}

/// Send a vision request (text + one or more images) to Claude with streaming.
/// Builds the multipart content array required by Anthropic's vision API.
pub async fn send_vision_streaming<F>(
    api_key: &str,
    model: &str,
    text: &str,
    images: &[super::ImageAttachment],
    system_prompt: Option<String>,
    max_tokens: Option<u32>,
    on_token: F,
) -> Result<LLMResponse, LLMError>
where
    F: Fn(String),
{
    let text_for_cloud = crate::containment::for_cloud(text);   // Elder mode: numbers kept back
    let text: &str = &text_for_cloud;
    let system_prompt = system_prompt.map(|s| crate::containment::for_cloud(&s).into_owned());
    let client = reqwest::Client::new();

    let mut content_blocks: Vec<serde_json::Value> = images.iter().map(|img| serde_json::json!({
        "type": "image",
        "source": {
            "type": "base64",
            "media_type": img.mime_type,
            "data": img.base64
        }
    })).collect();
    content_blocks.push(serde_json::json!({ "type": "text", "text": text }));
    let content = serde_json::Value::Array(content_blocks);

    let mut body = serde_json::json!({
        "model": model,
        "max_tokens": max_tokens.unwrap_or(4096),
        "stream": true,
        "messages": [{"role": "user", "content": content}]
    });

    if let Some(sys) = system_prompt {
        body["system"] = serde_json::json!(sys);
    }
    if let Some(cfg) = effort_config(model) {
        body["output_config"] = cfg;
    }

    println!("[Rust Anthropic] Starting vision streaming request to Claude: {}", model);

    let response = client
        .post(ANTHROPIC_API_URL)
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| LLMError::RequestFailed(e.to_string()))?;

    let status = response.status();
    if !status.is_success() {
        let error_text = response.text().await.unwrap_or_else(|_| "Unknown error".to_string());
        return Err(LLMError::APIError(format!("Status {}: {}", status, error_text)));
    }

    let mut byte_stream = response.bytes_stream();
    let mut line_buffer = String::new();
    let mut full_text = String::new();
    let mut counts = StreamCounts::default();
    let mut stop_reason: Option<String> = None;

    while let Some(chunk_result) = byte_stream.next().await {
        if crate::GENERATION_CANCELLED.load(std::sync::atomic::Ordering::SeqCst) {
            println!("[Rust Anthropic] 🛑 Cancelled mid-stream");
            break;
        }
        let bytes = chunk_result.map_err(|e| LLMError::RequestFailed(e.to_string()))?;
        let text = String::from_utf8_lossy(&bytes);
        line_buffer.push_str(&text);

        while let Some(newline_pos) = line_buffer.find('\n') {
            let line = line_buffer[..newline_pos].trim().to_string();
            line_buffer = line_buffer[newline_pos + 1..].to_string();

            if !line.starts_with("data: ") { continue; }
            let data = &line[6..];
            if data == "[DONE]" { break; }

            let event: AnthropicSSEEvent = match serde_json::from_str(data) {
                Ok(e) => e,
                Err(_) => continue,
            };
            counts.of(&event);

            match event.event_type.as_str() {
                "content_block_delta" => {
                    if let Some(delta) = event.delta {
                        if delta.delta_type.as_deref() == Some("text_delta") {
                            if let Some(text) = delta.text {
                                full_text.push_str(&text);
                                on_token(text);
                            }
                        }
                    }
                }
                "message_start" => {}
                "message_delta" => {
                    if let Some(d) = event.delta {
                        if d.stop_reason.is_some() { stop_reason = d.stop_reason; }
                    }
                }
                // Until 2026-10-21 this fell into the catch-all below: four replies
                // that day ended as "Streaming complete (0 tokens)" with the page
                // showing an empty bubble, because the overload error never surfaced.
                "error" => {
                    let (kind, msg) = event.error
                        .map(|e| (e.error_type.unwrap_or_default(), e.message.unwrap_or_default()))
                        .unwrap_or_default();
                    println!("[Rust Anthropic] ✗ Error event in stream: {} — {}", kind, msg);
                    return Err(LLMError::APIError(format!("{}: {}", kind, msg)));
                }
                "ping" | "content_block_start" | "content_block_stop" | "message_stop" => {}
                other => println!("[Rust Anthropic] Unrecognised stream event: {}", other),
            }
        }
    }

    println!("[Rust Anthropic] ✅ Vision streaming complete ({} tokens)", counts.usage.output_tokens);
    // Counted before the check below: a reply that came back empty was paid for all the same.
    crate::usage_log::note("anthropic", model, crate::usage_log::Call { usage: counts.usage.clone(), ..Default::default() });
    if let Err(e) = starved_of_text(&full_text, stop_reason.as_deref(), max_tokens.unwrap_or(4096)) { return Err(e); }

    Ok(LLMResponse {
        content: full_text,
        model: model.to_string(),
        usage: Some(counts.usage),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-09: `message_start` holds the counts one level down, in `message.usage`.
    /// Read at the top level only, a stream's input count was always 0.
    #[test]
    fn the_counts_of_a_stream_come_from_its_first_and_last_events() {
        let mut c = StreamCounts::default();
        let start: AnthropicSSEEvent = serde_json::from_str(
            r#"{"type":"message_start","message":{"id":"msg_1","usage":{"input_tokens":212,"cache_creation_input_tokens":1800,"cache_read_input_tokens":5400,"output_tokens":1}}}"#,
        ).unwrap();
        c.of(&start);
        let text: AnthropicSSEEvent = serde_json::from_str(r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hi"}}"#).unwrap();
        c.of(&text);
        let end: AnthropicSSEEvent = serde_json::from_str(r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":87}}"#).unwrap();
        c.of(&end);
        assert_eq!(c.usage, Usage { input_tokens: 212, output_tokens: 87, cache_read_tokens: 5400, cache_write_tokens: 1800 });
    }

    /// By hand, with a key in ANTHROPIC_API_KEY and made-up text only (three short replies
    /// are paid for): a thread sent a second time reads its beginning from the cache, a
    /// thread grown by one piece reads the old pieces and writes only the new one, and a
    /// fact from the thread's first message is still found 40 messages on.
    ///   cargo test --lib live_a_thread_s_beginning_is_read_from_the_cache -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_a_thread_s_beginning_is_read_from_the_cache() {
        use crate::conversation_engine::{ConversationEngine, ConversationTurn, CACHE_CUT};
        let key = std::env::var("ANTHROPIC_API_KEY").expect("ANTHROPIC_API_KEY");
        let model = std::env::var("ANTHROPIC_MODEL").unwrap_or_else(|_| crate::llm::DEFAULT_ANTHROPIC_MODEL.to_string());
        // A different thread every run, so the first request cannot find an earlier run's entry.
        let run = chrono::Utc::now().timestamp_millis();
        let turns: Vec<ConversationTurn> = (0..44).map(|i| ConversationTurn {
            role: if i % 2 == 0 { "user".into() } else { "assistant".into() },
            content: match i {
                0 => format!("Note {run}: my favourite bakery is in Millbrook and it sells rye bread with caraway."),
                _ if i % 2 == 0 => format!("Item {i}: I walked {} minutes today and read chapter {} of the book about canals and the people who dug them.", 20 + i, i / 2),
                _ => format!("That is {} minutes of walking and one more chapter. The canal book sounds like steady going; chapter {} is where the locks come in, if I have the order right.", 19 + i, (i + 1) / 2),
            },
        }).collect();
        let engine = ConversationEngine::new();
        let pieces = |n: usize, q: &str| -> Vec<String> {
            engine.build_prompt_marked(q, Some(&turns[..n]), None, true, Some("Sam")).split(CACHE_CUT).map(|s| s.to_string()).collect()
        };
        let mut seen = Vec::new();
        for (n, q) in [(32, "Which town is my favourite bakery in?"), (34, "And what does that bakery sell?"), (42, "Which town was the bakery in, again?")] {
            let p = pieces(n, q);
            let r = send_pieces_streaming(&key, &model, &p, Some(120), |_| {}).await.expect("a reply");
            let u = r.usage.clone().expect("counts");
            println!("LIVE {model} · {n} messages in {} pieces · in {} full price, {} written, {} read · out {} · names the town: {}",
                p.len(), u.input_tokens, u.cache_write_tokens, u.cache_read_tokens, u.output_tokens, r.content.contains("Millbrook"));
            seen.push((u, r.content));
        }
        assert!(seen[0].0.cache_write_tokens > 0, "the first request writes the beginning");
        assert!(seen[1].0.cache_read_tokens >= seen[0].0.cache_write_tokens, "the second reads what the first wrote");
        assert_eq!(seen[1].0.cache_write_tokens, 0, "and writes nothing: the same three full pieces");
        assert!(seen[2].0.cache_read_tokens >= seen[1].0.cache_read_tokens && seen[2].0.cache_write_tokens > 0, "a new full piece is written behind the old ones, which are read");
        assert!(seen[0].1.contains("Millbrook") && seen[2].1.contains("Millbrook"), "the first message of the thread is in sight");
    }

    /// The marks Anthropic's cache needs: on the instructions and on the last full piece of
    /// the thread, never on the last block, which is new with every question.
    #[test]
    fn the_instructions_and_the_last_full_piece_are_marked_for_the_cache() {
        let marked = |pieces: &[&str]| -> Vec<bool> {
            let v = cached_content(&pieces.iter().map(|p| p.to_string()).collect::<Vec<_>>());
            v.as_array().unwrap().iter().map(|b| {
                assert_eq!(b["type"], "text");
                if !b["cache_control"].is_null() { assert_eq!(b["cache_control"]["type"], "ephemeral"); }
                !b["cache_control"].is_null()
            }).collect()
        };
        assert_eq!(marked(&["instructions", "piece 1", "piece 2", "the rest and the question"]), vec![true, false, true, false]);
        assert_eq!(marked(&["instructions", "piece 1", "the question"]), vec![true, true, false]);
        // A thread shorter than one piece: the instructions alone.
        assert_eq!(marked(&["instructions", "the question"]), vec![true, false]);
        // An empty piece is not sent: the API refuses an empty text block.
        assert_eq!(marked(&["instructions", "", " \n", "the question"]), vec![true, false]);
        assert_eq!(marked(&["all of it"]), vec![false]);
        // Never more than two marks, of the four a request may carry.
        let many: Vec<String> = (0..30).map(|i| format!("piece {i}")).collect();
        let v = cached_content(&many);
        assert_eq!(v.as_array().unwrap().iter().filter(|b| !b["cache_control"].is_null()).count(), 2);
        assert_eq!(v[29]["text"], "piece 29");
        assert!(v[29]["cache_control"].is_null() && !v[28]["cache_control"].is_null() && !v[0]["cache_control"].is_null());
    }

    #[test]
    fn effort_goes_to_the_models_that_take_it() {
        for m in ["claude-sonnet-5", "claude-opus-5", "claude-opus-4-8", "claude-opus-4-5-20251101", "claude-sonnet-4-6", "claude-fable-5", "claude-haiku-5-5"] {
            assert!(supports_effort(m), "{m}");
        }
        for m in ["claude-opus-4-1-20250805", "claude-sonnet-4-5-20250929", "claude-haiku-4-5-20251001", "gpt-5.5", ""] {
            assert!(!supports_effort(m), "{m}");
        }
        assert_eq!(effort_config("claude-opus-4-1-20250805"), None);
        assert_eq!(effort_config("claude-sonnet-5").unwrap()["effort"], "low");
    }

    #[test]
    fn a_stream_that_only_thought_is_an_error_and_a_short_answer_is_not() {
        assert!(starved_of_text("", Some("max_tokens"), 4096).is_err());
        assert!(starved_of_text("  \n", Some("max_tokens"), 4096).is_err());
        assert!(starved_of_text("", Some("end_turn"), 4096).is_ok());
        assert!(starved_of_text("Yes.", Some("max_tokens"), 4096).is_ok());
        assert!(starved_of_text("", None, 4096).is_ok());
    }

    #[test]
    fn error_event_in_stream_parses() {
        let e: AnthropicSSEEvent = serde_json::from_str(
            r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
        ).unwrap();
        assert_eq!(e.event_type, "error");
        let err = e.error.unwrap();
        assert_eq!(err.error_type.as_deref(), Some("overloaded_error"));
        assert_eq!(err.message.as_deref(), Some("Overloaded"));
        assert!(is_retryable(&LLMError::APIError("overloaded_error: Overloaded".into())));
        assert!(is_retryable(&LLMError::APIError("Status 529 Overloaded".into())));
        assert!(!is_retryable(&LLMError::APIError("invalid_request_error: bad".into())));
    }

    /// A response mixing a thinking block with a text block must parse, and only the
    /// text must survive. Guards the ensemble Phase 1 failure documented above.
    #[test]
    fn response_with_non_text_block_parses() {
        let body = r#"{
            "id": "msg_123",
            "model": "claude-opus-5",
            "content": [
                {"type": "thinking", "thinking": "considering the question"},
                {"type": "text", "text": "Here is the answer."}
            ],
            "usage": {"input_tokens": 10, "output_tokens": 5}
        }"#;

        let parsed: AnthropicResponse =
            serde_json::from_str(body).expect("response with a thinking block must deserialize");

        let content = parsed
            .content
            .into_iter()
            .filter(|b| b.content_type == "text")
            .map(|b| b.text)
            .collect::<Vec<String>>()
            .join("\n");

        assert_eq!(content, "Here is the answer.");
    }

    /// The ordinary all-text case must keep working unchanged.
    #[test]
    fn response_with_only_text_blocks_parses() {
        let body = r#"{
            "id": "msg_456",
            "model": "claude-opus-5",
            "content": [{"type": "text", "text": "Plain answer."}],
            "usage": {"input_tokens": 3, "output_tokens": 2}
        }"#;
        let parsed: AnthropicResponse = serde_json::from_str(body).unwrap();
        assert_eq!(parsed.content.len(), 1);
        assert_eq!(parsed.content[0].text, "Plain answer.");
    }
}

// ============================================================================
// THE WEB THROUGH ANTHROPIC'S OWN SEARCH TOOL (2026-10-27)
// ============================================================================

/// One request with the `web_search` server tool: the user's query as the instruction,
/// at most `max_searches` searches, Claude's answer with its sources back. Anthropic runs
/// the searches on its own index and bills the user's key per search plus tokens. The
/// page text itself comes back encrypted, so the answer is Claude's, not ours.
pub async fn search_and_answer(api_key: &str, model: &str, query: &str, max_searches: u32, on_token: super::OnToken<'_>) -> Result<super::WebAnswer, LLMError> {
    let query_for_cloud = crate::containment::for_cloud(query);   // Elder mode: numbers kept back
    let query: &str = &query_for_cloud;
    let body = serde_json::json!({
        "model": model,
        "max_tokens": 1500,
        // Streamed (2026-10-28): the answer's words reach the screen as they are written
        // instead of all at once after the searches.
        "stream": true,
        "system": "You answer from web search results. Search for what the user asks, then answer directly and concisely from what you find. Do not narrate the searching or describe your process.",
        "messages": [{"role": "user", "content": format!("Search the web for: {}", query)}],
        // The fetch tool beside the search tool (2026-10-27): Claude can find a page by name
        // and then read it whole, or read an address the user gave. No charge beyond tokens.
        "tools": [
            {"type": "web_search_20250305", "name": "web_search", "max_uses": max_searches},
            {"type": "web_fetch_20250910", "name": "web_fetch", "max_uses": 3, "max_content_tokens": 20000},
        ],
    });
    println!("[Rust Anthropic] Web search through Claude ({}): {}", model, crate::containment::for_log(query));
    let response = reqwest::Client::new()
        .post(ANTHROPIC_API_URL)
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| LLMError::RequestFailed(e.to_string()))?;
    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.map_err(|e| LLMError::RequestFailed(e.to_string()))?;
        return Err(LLMError::APIError(format!("Status {}: {}", status, text)));
    }
    let mut blocks: Vec<serde_json::Value> = Vec::new();
    let mut searches = 0u64;
    let mut usage = Usage::default();
    super::read_sse(response, |ev| {
        if ev["type"].as_str() == Some("message_delta") {
            searches = ev["usage"]["server_tool_use"]["web_search_requests"].as_u64().unwrap_or(searches);
        }
        // The counts stand in the first event's `message.usage` and again, with what the
        // searches added to the input, in the last event's `usage`: the later one wins.
        for u in [&ev["message"]["usage"], &ev["usage"]] {
            let n = |key: &str, into: &mut u32| if let Some(v) = u[key].as_u64() { *into = v as u32; };
            n("input_tokens", &mut usage.input_tokens);
            n("output_tokens", &mut usage.output_tokens);
            n("cache_creation_input_tokens", &mut usage.cache_write_tokens);
            n("cache_read_input_tokens", &mut usage.cache_read_tokens);
        }
        fold_stream_event(&mut blocks, ev, on_token)
    }).await?;
    crate::usage_log::note("anthropic", model, crate::usage_log::Call { usage, searches: searches as u32, reported_usd: None });
    let answer = parse_web_answer(&serde_json::json!({ "content": blocks }))?;
    println!("[Rust Anthropic] ✅ Web answer: {} chars, {} sources, {} searches", answer.answer.len(), answer.sources.len(), searches);
    Ok(answer)
}

/// One streamed event folded into the content blocks a non-streamed response would have
/// held, so `parse_web_answer` reads both the same way. Text deltas also go to `on_token`.
pub fn fold_stream_event(blocks: &mut Vec<serde_json::Value>, ev: &serde_json::Value, on_token: super::OnToken<'_>) -> Result<(), LLMError> {
    match ev["type"].as_str().unwrap_or("") {
        "content_block_start" => {
            let mut b = ev["content_block"].clone();
            if b["type"].as_str() == Some("text") && b["text"].is_null() { b["text"] = serde_json::json!(""); }
            blocks.push(b);
        }
        "content_block_delta" => {
            let idx = ev["index"].as_u64().unwrap_or(0) as usize;
            let d = &ev["delta"];
            if let Some(block) = blocks.get_mut(idx) {
                match d["type"].as_str().unwrap_or("") {
                    "text_delta" => {
                        let t = d["text"].as_str().unwrap_or("");
                        let so_far = block["text"].as_str().unwrap_or("").to_string();
                        block["text"] = serde_json::json!(format!("{}{}", so_far, t));
                        if !t.is_empty() { on_token(t); }
                    }
                    "citations_delta" => {
                        if !block["citations"].is_array() { block["citations"] = serde_json::json!([]); }
                        if let Some(arr) = block["citations"].as_array_mut() { arr.push(d["citation"].clone()); }
                    }
                    _ => {}
                }
            }
        }
        "error" => {
            let msg = ev["error"]["message"].as_str().unwrap_or("the stream reported an error");
            return Err(LLMError::APIError(msg.to_string()));
        }
        _ => {}
    }
    Ok(())
}

/// The answer text and the sources out of a Messages response that used the web search
/// and web fetch tools: text blocks joined, every `web_search_result` and every fetched
/// page once, each citation's text as the snippet of its page.
pub fn parse_web_answer(v: &serde_json::Value) -> Result<super::WebAnswer, LLMError> {
    let mut answer = String::new();
    let mut sources: Vec<super::WebSource> = Vec::new();
    let mut snippets: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for block in v["content"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        match block["type"].as_str().unwrap_or("") {
            "text" => {
                if let Some(t) = block["text"].as_str() { answer.push_str(t); }
                for c in block["citations"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
                    if let (Some(url), Some(cited)) = (c["url"].as_str(), c["cited_text"].as_str()) {
                        snippets.entry(url.to_string()).or_insert_with(|| cited.trim().to_string());
                    }
                }
            }
            "web_fetch_tool_result" => {
                let c = &block["content"];
                if c["type"].as_str() == Some("web_fetch_result") {
                    let url = c["url"].as_str().unwrap_or("").to_string();
                    if !url.is_empty() && !sources.iter().any(|s| s.url == url) {
                        let title = c["content"]["title"].as_str().unwrap_or("").to_string();
                        sources.push(super::WebSource { title, url, snippet: String::new() });
                    }
                }
                // A fetch that failed is not an error for the whole answer: Claude says so in its text.
            }
            "web_search_tool_result" => {
                if let Some(items) = block["content"].as_array() {
                    for item in items {
                        if item["type"].as_str() != Some("web_search_result") { continue; }
                        let url = item["url"].as_str().unwrap_or("").to_string();
                        if url.is_empty() || sources.iter().any(|s| s.url == url) { continue; }
                        sources.push(super::WebSource { title: item["title"].as_str().unwrap_or("").to_string(), url, snippet: String::new() });
                    }
                } else if let Some(code) = block["content"]["error_code"].as_str() {
                    return Err(LLMError::APIError(format!("Anthropic web search: {}", code)));
                }
            }
            _ => {}
        }
    }
    for s in &mut sources {
        if let Some(sn) = snippets.get(&s.url) { s.snippet = sn.clone(); }
    }
    let answer = answer.trim().to_string();
    if answer.is_empty() && sources.is_empty() {
        return Err(LLMError::InvalidResponse("the web search returned neither an answer nor sources".to_string()));
    }
    Ok(super::WebAnswer { answer, sources })
}

#[cfg(test)]
mod web_answer_tests {
    use super::parse_web_answer;

    #[test]
    fn answer_sources_and_snippets_come_out_of_the_response() {
        let v: serde_json::Value = serde_json::json!({
            "content": [
                {"type": "text", "text": "I'll search for that."},
                {"type": "server_tool_use", "id": "s1", "name": "web_search", "input": {"query": "heritage family credit union rutland"}},
                {"type": "web_search_tool_result", "tool_use_id": "s1", "content": [
                    {"type": "web_search_result", "url": "https://www.hfcuvt.com/", "title": "Heritage Family Credit Union", "encrypted_content": "x", "page_age": "2026"},
                    {"type": "web_search_result", "url": "https://www.hfcuvt.com/business", "title": "Business banking", "encrypted_content": "y"},
                    {"type": "web_search_result", "url": "https://www.hfcuvt.com/", "title": "dup", "encrypted_content": "z"}
                ]},
                {"type": "text", "text": "Heritage Family Credit Union is at hfcuvt.com. ", "citations": [
                    {"type": "web_search_result_location", "url": "https://www.hfcuvt.com/", "title": "Heritage Family Credit Union", "encrypted_index": "e", "cited_text": "Heritage Family Credit Union serves Rutland County..."}
                ]},
                {"type": "text", "text": "Its business page lists checking accounts."}
            ],
            "usage": {"server_tool_use": {"web_search_requests": 1}}
        });
        let a = parse_web_answer(&v).unwrap();
        assert_eq!(a.answer, "I'll search for that.Heritage Family Credit Union is at hfcuvt.com. Its business page lists checking accounts.");
        assert_eq!(a.sources.len(), 2);
        assert_eq!(a.sources[0].snippet, "Heritage Family Credit Union serves Rutland County...");
        assert_eq!(a.sources[1].title, "Business banking");
    }

    #[test]
    fn a_fetched_page_is_a_source_too() {
        let v = serde_json::json!({"content": [
            {"type": "server_tool_use", "id": "f1", "name": "web_fetch", "input": {"url": "https://containai.ai/"}},
            {"type": "web_fetch_tool_result", "tool_use_id": "f1", "content": {"type": "web_fetch_result", "url": "https://containai.ai/",
                "content": {"type": "document", "source": {"type": "text", "media_type": "text/plain", "data": "Zynkbot..."}, "title": "Contain AI"}, "retrieved_at": "2026-10-27T15:00:00Z"}},
            {"type": "web_fetch_tool_result", "tool_use_id": "f2", "content": {"type": "web_fetch_tool_result_error", "error_code": "url_not_accessible"}},
            {"type": "text", "text": "The site describes Zynkbot. The second page could not be read."}
        ]});
        let a = parse_web_answer(&v).unwrap();
        assert_eq!(a.sources.len(), 1);
        assert_eq!((a.sources[0].title.as_str(), a.sources[0].url.as_str()), ("Contain AI", "https://containai.ai/"));
        assert!(a.answer.starts_with("The site describes"));
    }

    #[test]
    fn a_tool_error_is_an_error_not_an_empty_answer() {
        let v = serde_json::json!({"content": [
            {"type": "web_search_tool_result", "tool_use_id": "s1", "content": {"type": "web_search_tool_result_error", "error_code": "too_many_requests"}}
        ]});
        assert!(parse_web_answer(&v).unwrap_err().to_string().contains("too_many_requests"));
        assert!(parse_web_answer(&serde_json::json!({"content": []})).is_err());
    }
}

#[cfg(test)]
mod web_stream_tests {
    use super::{fold_stream_event, parse_web_answer};
    use std::sync::Mutex;

    #[test]
    fn streamed_events_fold_into_the_same_answer_and_words_go_out_as_they_come() {
        let events = vec![
            serde_json::json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
            serde_json::json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "Let me look. "}}),
            serde_json::json!({"type": "content_block_stop", "index": 0}),
            serde_json::json!({"type": "content_block_start", "index": 1, "content_block": {"type": "server_tool_use", "id": "s1", "name": "web_search", "input": {}}}),
            serde_json::json!({"type": "content_block_delta", "index": 1, "delta": {"type": "input_json_delta", "partial_json": "{\"query\":"}}),
            serde_json::json!({"type": "content_block_start", "index": 2, "content_block": {"type": "web_search_tool_result", "tool_use_id": "s1", "content": [
                {"type": "web_search_result", "url": "https://www.hfcuvt.com/", "title": "Heritage Family Credit Union", "encrypted_content": "x"}]}}),
            serde_json::json!({"type": "content_block_start", "index": 3, "content_block": {"type": "text", "text": ""}}),
            serde_json::json!({"type": "content_block_delta", "index": 3, "delta": {"type": "text_delta", "text": "Heritage is at "}}),
            serde_json::json!({"type": "content_block_delta", "index": 3, "delta": {"type": "citations_delta", "citation": {"type": "web_search_result_location", "url": "https://www.hfcuvt.com/", "cited_text": "Serves Rutland County"}}}),
            serde_json::json!({"type": "content_block_delta", "index": 3, "delta": {"type": "text_delta", "text": "hfcuvt.com."}}),
        ];
        let words = Mutex::new(Vec::<String>::new());
        let on_token = |t: &str| words.lock().unwrap().push(t.to_string());
        let mut blocks = Vec::new();
        for ev in &events { fold_stream_event(&mut blocks, ev, &on_token).unwrap(); }
        assert_eq!(*words.lock().unwrap(), vec!["Let me look. ", "Heritage is at ", "hfcuvt.com."]);
        let a = parse_web_answer(&serde_json::json!({"content": blocks})).unwrap();
        assert_eq!(a.answer, "Let me look. Heritage is at hfcuvt.com.");
        assert_eq!(a.sources.len(), 1);
        assert_eq!(a.sources[0].snippet, "Serves Rutland County");
    }

    #[test]
    fn an_error_event_stops_the_stream() {
        let mut blocks = Vec::new();
        let ev = serde_json::json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}});
        assert!(fold_stream_event(&mut blocks, &ev, &|_| {}).unwrap_err().to_string().contains("Overloaded"));
    }
}

#[cfg(test)]
mod effort_tests {
    use super::supports_effort;
    #[test]
    fn supports_effort_by_model_name() {
        assert!(supports_effort("claude-opus-4-5"));
        assert!(supports_effort("claude-sonnet-4-6"));
        assert!(supports_effort("claude-sonnet-5-5"));
        assert!(supports_effort("claude-haiku-5-5"));
        assert!(supports_effort("claude-fable-5-1"));
        assert!(!supports_effort("claude-sonnet-4-5"));
        assert!(!supports_effort("claude-haiku-4-5"));
        assert!(!supports_effort("claude-3-5-sonnet-20241022"));
        assert!(!supports_effort("claude-3-7-sonnet-20250219"));
        assert!(!supports_effort("claude-3-opus-20240229"));
        assert!(!supports_effort("claude-instant-1.2"));
    }
}
