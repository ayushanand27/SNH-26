//! DeepSeek's OpenAI-compatible chat API over HTTPS.
//!
//! Facts below are from DeepSeek's API docs (api-docs.deepseek.com), read on
//! 1 Dec 2026: the create-chat-completion, pricing, thinking-mode, rate-limit
//! and error-code pages.
//!
//! One call is one `POST {base}/chat/completions` with this body:
//!
//! ```json
//! {"model": "deepseek-v4-pro", "messages": [...], "max_tokens": 512,
//!  "temperature": 0.0, "reasoning_effort": "low", "stream": false}
//! ```
//!
//! How it differs from [`crate::GroqClient`]:
//! - The output cap is `max_tokens`; DeepSeek's schema has no
//!   `max_completion_tokens`.
//! - `seed` is not in DeepSeek's request schema, so it is never sent. It
//!   still goes into the cache key, so two seeds are two cache entries.
//! - `reasoning_effort` is `none`, `low`, `high` or `max` (`medium` is mapped
//!   to `high` by DeepSeek). This client always sends `none`: reasoning shares
//!   the output-token cap and can otherwise consume it before visible content.
//!   In thinking mode `temperature` has no effect.
//! - Usage gives `prompt_tokens` (= cache hit + cache miss tokens),
//!   `completion_tokens` and `completion_tokens_details.reasoning_tokens`.
//!   The docs do not say whether `completion_tokens` includes the reasoning
//!   tokens; see [`billed_output`] for how we avoid under-counting.
//! - The thinking text comes back as `reasoning_content`; we ignore it and
//!   keep only `content`.
//! - DeepSeek publishes no requests-per-minute cap, only a per-account
//!   concurrency cap; past it the reply is HTTP 429 with no documented
//!   `Retry-After`. Under load a non-streaming reply starts with empty lines
//!   until inference begins (JSON parsing skips them), and the server drops
//!   the connection if inference has not started after 10 minutes.
//! - HTTP 402 means the account balance is spent. It is not retried.

use std::time::{Duration, Instant};

use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};

use crate::client::LlmClient;
use crate::error::LlmError;
use crate::groq::{CONNECT_TIMEOUT, decode_err, map_reqwest, ok_body};
use crate::types::{ChatRequest, ChatResponse, Message};

/// DeepSeek's OpenAI-format API root.
pub const DEEPSEEK_BASE_URL: &str = "https://api.deepseek.com";

/// Longest wait for a whole DeepSeek request. Longer than Groq's 60 s because
/// a loaded server can hold the request (sending blank lines) before inference
/// starts. A timeout is retried by [`crate::RateLimited`].
pub const DEEPSEEK_REQUEST_TIMEOUT: Duration = Duration::from_secs(180);

/// A client for DeepSeek's chat API.
///
/// Holds one `reqwest::Client` (a connection pool); make one and share it.
#[derive(Debug)]
pub struct DeepSeekClient {
    http: reqwest::Client,
    api_key: SecretString,
    base_url: String,
}

impl DeepSeekClient {
    /// A client for the real DeepSeek API at [`DEEPSEEK_BASE_URL`].
    ///
    /// # Errors
    /// [`LlmError::InvalidConfig`] if the HTTP client can't be built.
    pub fn new(api_key: SecretString) -> Result<Self, LlmError> {
        Self::with_base_url(api_key, DEEPSEEK_BASE_URL.to_string())
    }

    /// A client for a DeepSeek-compatible server, e.g. a test server.
    ///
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
            .timeout(crate::groq::request_timeout(DEEPSEEK_REQUEST_TIMEOUT))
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
}

impl LlmClient for DeepSeekClient {
    /// Send one chat completion request and time it.
    ///
    /// # Errors
    /// - [`LlmError::Http`] for any non-2xx status (429 over the concurrency
    ///   cap, 402 balance spent, 401 bad key, 5xx overloaded).
    /// - [`LlmError::Timeout`] / [`LlmError::Transport`] for network trouble.
    /// - [`LlmError::Decode`] if the JSON has no `choices[0]` or no `usage`:
    ///   without usage the cost is unknown, so the call fails closed.
    async fn chat(&self, req: &ChatRequest) -> Result<ChatResponse, LlmError> {
        let url = format!("{}/chat/completions", self.base_url);
        let start = Instant::now();
        let resp = self
            .http
            .post(&url)
            .bearer_auth(self.api_key.expose_secret())
            .json(&WireRequest::from(req))
            .send()
            .await
            .map_err(map_reqwest)?;
        let text = ok_body(resp).await?;
        let ms = start.elapsed().as_secs_f64() * 1000.0;

        let parsed: WireResponse =
            serde_json::from_str(&text).map_err(|e| decode_err(&e, &text))?;
        let message = parsed
            .choices
            .into_iter()
            .next()
            .ok_or_else(|| LlmError::Decode("response has no choices".into()))?
            .message;
        let content = visible_content(message)?;
        let usage = parsed.usage.ok_or_else(|| {
            LlmError::Decode("response has no usage block, so its cost is unknown".into())
        })?;
        let tokens_reasoning = usage
            .completion_tokens_details
            .and_then(|d| d.reasoning_tokens);
        let tokens_out = billed_output(usage.completion_tokens, tokens_reasoning);
        tracing::debug!(
            model = %req.model,
            tokens_in = usage.prompt_tokens,
            tokens_out,
            ms,
            "deepseek chat done"
        );
        Ok(ChatResponse {
            content,
            tokens_in: usage.prompt_tokens,
            tokens_out,
            tokens_reasoning,
            ms,
            cached: false,
        })
    }
}

fn visible_content(message: WireMessage) -> Result<String, LlmError> {
    let content = message.content.unwrap_or_default();
    if content.trim().is_empty() {
        return Err(LlmError::Decode(
            "response has empty assistant content".into(),
        ));
    }
    Ok(content)
}

/// Output tokens to bill, given DeepSeek's `completion_tokens` and
/// `reasoning_tokens`.
///
/// DeepSeek bills "the total number of input and output tokens" at one output
/// price, but its docs do not say whether `completion_tokens` already counts
/// the reasoning tokens. So:
///
/// ```text
/// billed = completion                 if reasoning <= completion (or unknown)
/// billed = completion + reasoning     if reasoning >  completion
/// ```
///
/// The first case is the OpenAI-style count, where reasoning is part of
/// completion. The second can only happen if it is not, and then the sum is
/// what was generated. Either way cost is never under-reported.
///
/// # Examples
/// ```
/// use kisanroute_llm::deepseek::billed_output;
/// assert_eq!(billed_output(150, Some(120)), 150);
/// assert_eq!(billed_output(30, Some(120)), 150);
/// assert_eq!(billed_output(30, None), 30);
/// ```
pub fn billed_output(completion: u64, reasoning: Option<u64>) -> u64 {
    match reasoning {
        Some(r) if r > completion => completion.saturating_add(r),
        _ => completion,
    }
}

#[derive(Serialize)]
struct WireRequest<'a> {
    model: &'a str,
    messages: &'a [Message],
    max_tokens: u32,
    temperature: f32,
    reasoning_effort: &'static str,
    stream: bool,
}

impl<'a> From<&'a ChatRequest> for WireRequest<'a> {
    fn from(req: &'a ChatRequest) -> Self {
        Self {
            model: &req.model,
            messages: &req.messages,
            max_tokens: req.max_tokens,
            temperature: req.temperature,
            reasoning_effort: "none",
            stream: false,
        }
    }
}

#[derive(Deserialize)]
struct WireResponse {
    choices: Vec<WireChoice>,
    usage: Option<WireUsage>,
}

#[derive(Deserialize)]
struct WireChoice {
    message: WireMessage,
}

#[derive(Deserialize)]
struct WireMessage {
    content: Option<String>,
}

#[derive(Deserialize)]
struct WireUsage {
    prompt_tokens: u64,
    completion_tokens: u64,
    #[serde(default)]
    completion_tokens_details: Option<WireCompletionDetails>,
}

#[derive(Deserialize)]
struct WireCompletionDetails {
    #[serde(default)]
    reasoning_tokens: Option<u64>,
}

#[cfg(test)]
#[path = "deepseek_tests.rs"]
mod tests;
