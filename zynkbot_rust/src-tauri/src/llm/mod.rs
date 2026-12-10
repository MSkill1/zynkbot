// LLM integration module
// This module handles communication with various LLM providers

pub mod anthropic;
pub mod openai;
pub mod xai;  // xAI (Grok) API - OpenAI-compatible
pub mod mistral;  // Mistral: its own web search through the Conversations API (2026-10-27)
pub mod local_embeddings;

// On-device GGUF inference on every platform, Android included (2026-10-22, branch
// local-model). The Android stub that returned "Local models not supported on Android"
// from every call lived here from 2026-09 until then.
pub mod local_models;

// pub mod whisper;    // TEMPORARILY DISABLED: Conflicts with llama-cpp-2 (GGML symbols)

use serde::{Deserialize, Serialize};

/// Common message format for all LLM providers
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct Message {
    pub role: String,
    pub content: String,
}

/// Image attachment for vision-capable models
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageAttachment {
    pub base64: String,
    pub mime_type: String,
}

/// Common response format from LLMs
#[derive(Debug, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct LLMResponse {
    pub content: String,
    pub model: String,
    pub usage: Option<Usage>,
}

/// Token usage information, as the provider reports it.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct Usage {
    /// Input tokens billed at the full price: what was written to or read from the
    /// provider's prompt cache is counted in the two fields below, not here (2026-12-09).
    pub input_tokens: u32,
    pub output_tokens: u32,
    /// Input tokens the provider read from its prompt cache, billed at a fraction.
    #[serde(default)]
    pub cache_read_tokens: u32,
    /// Input tokens written to the provider's prompt cache (Anthropic bills them at 1.25x).
    #[serde(default)]
    pub cache_write_tokens: u32,
}

/// Error type for LLM operations
#[derive(Debug)]
#[allow(dead_code)]
pub enum LLMError {
    RequestFailed(String),
    InvalidResponse(String),
    APIError(String),
}

impl std::fmt::Display for LLMError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            LLMError::RequestFailed(msg) => write!(f, "Request failed: {}", msg),
            LLMError::InvalidResponse(msg) => write!(f, "Invalid response: {}", msg),
            LLMError::APIError(msg) => write!(f, "API error: {}", msg),
        }
    }
}

impl std::error::Error for LLMError {}

/// A page a provider's own web search drew on (2026-10-27).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct WebSource {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

/// What a provider's own web search tool returned: the model's answer and its sources.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WebAnswer {
    pub answer: String,
    pub sources: Vec<WebSource>,
}

/// Where a provider's web answer is sent word by word while it is written (2026-10-28).
pub type OnToken<'a> = &'a (dyn Fn(&str) + Send + Sync);

/// Reads a server-sent-events response and hands every `data:` line that holds JSON to
/// `on_event`, as it arrives. The three web search endpoints stream the same way.
pub async fn read_sse(
    response: reqwest::Response,
    mut on_event: impl FnMut(&serde_json::Value) -> Result<(), LLMError>,
) -> Result<(), LLMError> {
    use futures::StreamExt;
    let mut stream = response.bytes_stream();
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| LLMError::RequestFailed(e.to_string()))?;
        buf.extend_from_slice(&chunk);
        while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buf.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&line);
            let Some(data) = line.trim().strip_prefix("data:") else { continue };
            let data = data.trim();
            if data.is_empty() || data == "[DONE]" { continue; }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(data) {
                on_event(&v)?;
            }
        }
    }
    Ok(())
}

/// The cloud model each provider starts with when none was chosen (Matt, 2026-12-10: "the
/// default should always be the newest models"). One place: the monthly check
/// (~/Documents/Zynk_related/model_check) says when a newer one is offered, and after a
/// measuring round the name is changed here and in APIKeyModal.jsx, which a test below
/// holds to these. A choice a person saved is never changed by this.
pub const DEFAULT_ANTHROPIC_MODEL: &str = "claude-sonnet-5-5";
pub const DEFAULT_OPENAI_MODEL: &str = "gpt-6.2-sol";
pub const DEFAULT_XAI_MODEL: &str = "grok-4.7";

#[cfg(test)]
mod default_model_tests {
    /// The page where a key is saved offers the same defaults the core falls back to, and
    /// each default is in that page's own list.
    #[test]
    fn the_key_page_and_the_core_start_with_the_same_models() {
        let page = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../src/components/APIKeyModal.jsx")).expect("APIKeyModal.jsx");
        for (key, model) in [("ANTHROPIC_API_KEY", super::DEFAULT_ANTHROPIC_MODEL), ("OPENAI_API_KEY", super::DEFAULT_OPENAI_MODEL), ("XAI_API_KEY", super::DEFAULT_XAI_MODEL)] {
            let from = page.find(&format!("key: \"{key}\"")).unwrap_or_else(|| panic!("{key} is not on the page"));
            let block = &page[from..];
            let end = block.find("defaultModel:").expect("a default");
            let default_line = block[end..].lines().next().unwrap();
            assert!(default_line.contains(&format!("\"{model}\"")), "{key}: the page says {default_line}, the core {model}");
            assert!(block[..end].contains(&format!("id: \"{model}\"")), "{key}: {model} is not in the page's list");
        }
    }
}
