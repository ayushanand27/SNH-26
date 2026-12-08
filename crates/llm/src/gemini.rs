//! Google's Gemini API (free tier), native `generateContent` endpoint.
//!
//! One call is `POST {base}/models/{model}:generateContent` with the key in
//! the `x-goog-api-key` header and this body:
//!
//! ```json
//! {"systemInstruction": {"parts": [{"text": "..."}]},
//!  "contents": [{"role": "user",  "parts": [{"text": "..."}]},
//!               {"role": "model", "parts": [{"text": "..."}]}],
//!  "generationConfig": {"temperature": 0.0, "maxOutputTokens": 256, "seed": 7}}
//! ```
//!
//! Message mapping: `system` → `systemInstruction` (several system messages
//! become several parts), `user` → role `user`, `assistant` → role `model`.
//! `seed` is left out when `None`. `reasoning_effort` is **not sent**: Gemini
//! controls thinking with its own `thinkingConfig`, which we leave at the
//! model default.
//!
//! From the reply we join the `text` of every part of `candidates[0]`
//! (skipping parts marked `"thought": true`), and read
//! `usageMetadata.promptTokenCount` and `candidatesTokenCount`.
//!
//! # Token counts
//! For thinking models Gemini reports hidden reasoning separately, as
//! `thoughtsTokenCount`, and bills it as output. So here
//! `tokens_out = candidatesTokenCount + thoughtsTokenCount`, the same meaning
//! `tokens_out` has for Groq (reasoning included).
//!
//! # Rate limits
//! A 429 from Gemini usually carries no `Retry-After` header; the wait is in
//! the JSON body as `error.details[].retryDelay` (e.g. `"37s"`). We read it
//! from there when the header is missing.

use std::time::{Duration, Instant};

use reqwest::header::{HeaderName, HeaderValue};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};

use crate::client::LlmClient;
use crate::error::LlmError;
use crate::groq::{
    CONNECT_TIMEOUT, REQUEST_TIMEOUT, decode_err, map_reqwest, ok_body, request_timeout,
};
use crate::types::{ChatRequest, ChatResponse, Message};

/// Gemini's REST API root.
pub const GEMINI_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";

/// The header Gemini reads the API key from.
const API_KEY_HEADER: &str = "x-goog-api-key";

/// A client for the Gemini `generateContent` API.
///
/// Holds one pooled `reqwest::Client`; make one and share it.
#[derive(Debug)]
pub struct GeminiClient {
    http: reqwest::Client,
    api_key: SecretString,
    base_url: String,
}

impl GeminiClient {
    /// A client for the real API at [`GEMINI_BASE_URL`].
    ///
    /// # Errors
    /// [`LlmError::InvalidConfig`] if the HTTP client can't be built.
    pub fn new(api_key: SecretString) -> Result<Self, LlmError> {
        Self::with_base_url(api_key, GEMINI_BASE_URL.to_string())
    }

    /// A client for another server with the same API, e.g. a test server.
    /// A trailing `/` on `base_url` is removed.
    ///
    /// # Errors
    /// [`LlmError::InvalidConfig`] if `base_url` does not start with
    /// `http://` or `https://`, or the HTTP client can't be built.
    pub fn with_base_url(api_key: SecretString, base_url: String) -> Result<Self, LlmError> {
        let base_url = base_url.trim_end_matches('/').to_string();
        if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
            return Err(LlmError::InvalidConfig(format!(
                "base_url must start with http:// or https://, got {base_url:?}"
            )));
        }
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(request_timeout(REQUEST_TIMEOUT))
            .user_agent(concat!("kisanroute/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| LlmError::InvalidConfig(format!("could not build HTTP client: {e}")))?;
        Ok(Self {
            http,
            api_key,
            base_url,
        })
    }

    /// The API root this client talks to.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The key as a header value marked sensitive, so it is never printed.
    fn key_header(&self) -> Result<HeaderValue, LlmError> {
        let mut v = HeaderValue::from_str(self.api_key.expose_secret()).map_err(|_| {
            LlmError::InvalidConfig("GEMINI_API_KEY has characters not allowed in a header".into())
        })?;
        v.set_sensitive(true);
        Ok(v)
    }
}

impl LlmClient for GeminiClient {
    /// Send one `generateContent` request and time it.
    ///
    /// # Errors
    /// - [`LlmError::InvalidConfig`] for a model id that is not a plain name,
    ///   a message role other than system/user/assistant, or no user or
    ///   assistant message at all.
    /// - [`LlmError::Http`] for any non-2xx status (`retry_after` from the
    ///   header, else from the body's `retryDelay`).
    /// - [`LlmError::Timeout`] / [`LlmError::Transport`] for network trouble.
    /// - [`LlmError::Decode`] if the JSON has no `usageMetadata`, or the prompt
    ///   was blocked (`promptFeedback.blockReason`) so there is no candidate.
    async fn chat(&self, req: &ChatRequest) -> Result<ChatResponse, LlmError> {
        let url = format!(
            "{}/models/{}:generateContent",
            self.base_url,
            model_path(&req.model)?
        );
        let body = wire_request(req)?;
        let key = self.key_header()?;
        let start = Instant::now();
        let resp = self
            .http
            .post(&url)
            .header(HeaderName::from_static(API_KEY_HEADER), key)
            .json(&body)
            .send()
            .await
            .map_err(map_reqwest)?;
        let text = ok_body(resp).await.map_err(with_body_retry_delay)?;
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        let out = parse_response(&text, ms)?;
        tracing::debug!(
            model = %req.model,
            tokens_in = out.tokens_in,
            tokens_out = out.tokens_out,
            ms,
            "gemini chat done"
        );
        Ok(out)
    }
}

/// The model id for the URL path: a leading `models/` is dropped, and only
/// letters, digits, `.`, `-` and `_` are allowed so a model id can never
/// change the path or query.
pub(crate) fn model_path(model: &str) -> Result<&str, LlmError> {
    let name = model.strip_prefix("models/").unwrap_or(model);
    let ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if ok {
        Ok(name)
    } else {
        Err(LlmError::InvalidConfig(format!(
            "Gemini model id {model:?} must be letters, digits, '.', '-' or '_'"
        )))
    }
}

/// Build the wire body from a [`ChatRequest`].
pub(crate) fn wire_request(req: &ChatRequest) -> Result<WireRequest<'_>, LlmError> {
    let mut system = Vec::new();
    let mut contents = Vec::new();
    for Message { role, content } in &req.messages {
        let part = WirePart { text: content };
        match role.as_str() {
            "system" => system.push(part),
            "user" => contents.push(WireContent {
                role: Some("user"),
                parts: vec![part],
            }),
            "assistant" => contents.push(WireContent {
                role: Some("model"),
                parts: vec![part],
            }),
            other => {
                return Err(LlmError::InvalidConfig(format!(
                    "Gemini has no message role {other:?}; use system, user or assistant"
                )));
            }
        }
    }
    if contents.is_empty() {
        return Err(LlmError::InvalidConfig(
            "Gemini needs at least one user or assistant message".into(),
        ));
    }
    let system_instruction = (!system.is_empty()).then_some(WireContent {
        role: None,
        parts: system,
    });
    Ok(WireRequest {
        system_instruction,
        contents,
        generation_config: WireGenConfig {
            temperature: req.temperature,
            max_output_tokens: req.max_tokens,
            seed: req.seed.map(gemini_seed),
        },
    })
}

/// Gemini's `seed` is a 32-bit signed integer, so a `u64` seed is folded
/// into `0..=i32::MAX` (`seed mod 2^31`). Seeds below 2^31 pass unchanged.
pub(crate) fn gemini_seed(seed: u64) -> i32 {
    i32::try_from(seed % (1u64 << 31)).unwrap_or(0)
}

/// Read a 2xx body into a [`ChatResponse`].
pub(crate) fn parse_response(text: &str, ms: f64) -> Result<ChatResponse, LlmError> {
    let parsed: WireResponse = serde_json::from_str(text).map_err(|e| decode_err(&e, text))?;
    let usage = parsed.usage_metadata.ok_or_else(|| {
        LlmError::Decode("response has no usageMetadata, so its cost is unknown".into())
    })?;
    let Some(candidate) = parsed.candidates.into_iter().next() else {
        let reason = parsed
            .prompt_feedback
            .and_then(|f| f.block_reason)
            .unwrap_or_else(|| "no reason given".into());
        return Err(LlmError::Decode(format!(
            "response has no candidates (prompt blocked: {reason})"
        )));
    };
    // No content (e.g. every token spent thinking) → empty answer, like Groq's null.
    let content = candidate
        .content
        .map(|c| {
            c.parts
                .into_iter()
                .filter(|p| !p.thought)
                .filter_map(|p| p.text)
                .collect::<String>()
        })
        .unwrap_or_default();
    Ok(ChatResponse {
        content,
        tokens_in: usage.prompt_token_count,
        tokens_out: usage
            .candidates_token_count
            .saturating_add(usage.thoughts_token_count),
        ms,
        tokens_reasoning: Some(usage.thoughts_token_count),
        cached: false,
    })
}

/// If an HTTP error has no `Retry-After` header, use the body's `retryDelay`.
fn with_body_retry_delay(err: LlmError) -> LlmError {
    match err {
        LlmError::Http {
            status,
            body,
            retry_after: None,
        } => {
            let retry_after = body_retry_delay(&body);
            LlmError::Http {
                status,
                body,
                retry_after,
            }
        }
        other => other,
    }
}

/// `error.details[].retryDelay` from a Gemini error body, e.g. `"37s"` or `"1.5s"`.
pub(crate) fn body_retry_delay(body: &str) -> Option<Duration> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v.get("error")?
        .get("details")?
        .as_array()?
        .iter()
        .find_map(|d| d.get("retryDelay")?.as_str())
        .and_then(|s| s.trim().strip_suffix('s'))
        .and_then(|n| n.parse::<f64>().ok())
        .and_then(|secs| Duration::try_from_secs_f64(secs).ok())
}

/// The request body.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireRequest<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    system_instruction: Option<WireContent<'a>>,
    contents: Vec<WireContent<'a>>,
    generation_config: WireGenConfig,
}

#[derive(Serialize)]
struct WireContent<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<&'static str>,
    parts: Vec<WirePart<'a>>,
}

#[derive(Serialize)]
struct WirePart<'a> {
    text: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WireGenConfig {
    temperature: f32,
    max_output_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    seed: Option<i32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireResponse {
    #[serde(default)]
    candidates: Vec<WireCandidate>,
    usage_metadata: Option<WireUsage>,
    prompt_feedback: Option<WireFeedback>,
}

#[derive(Deserialize)]
struct WireCandidate {
    content: Option<WireOutContent>,
}

#[derive(Deserialize)]
struct WireOutContent {
    #[serde(default)]
    parts: Vec<WireOutPart>,
}

#[derive(Deserialize)]
struct WireOutPart {
    text: Option<String>,
    #[serde(default)]
    thought: bool,
}

/// Counts are omitted by Gemini when zero, so each defaults to 0.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireUsage {
    #[serde(default)]
    prompt_token_count: u64,
    #[serde(default)]
    candidates_token_count: u64,
    #[serde(default)]
    thoughts_token_count: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireFeedback {
    block_reason: Option<String>,
}

#[cfg(test)]
#[path = "gemini_tests.rs"]
mod tests;
