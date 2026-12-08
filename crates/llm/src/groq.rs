//! Groq's OpenAI-compatible chat API over HTTPS.
//!
//! One call is one `POST {base}/chat/completions` with this body:
//!
//! ```json
//! {"model": "...", "messages": [...], "max_completion_tokens": 256,
//!  "temperature": 0.0, "seed": 7, "reasoning_effort": "low"}
//! ```
//!
//! `seed` and `reasoning_effort` are left out when `None`. From the reply we
//! read `choices[0].message.content` (may be `null` → empty string) and
//! `usage.prompt_tokens` / `usage.completion_tokens`.

use std::time::{Duration, Instant};

use reqwest::header::{HeaderMap, RETRY_AFTER};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};

use crate::client::LlmClient;
use crate::error::LlmError;
use crate::types::{ChatRequest, ChatResponse, Message};

/// Groq's OpenAI-compatible API root.
pub const GROQ_BASE_URL: &str = "https://api.groq.com/openai/v1";

/// Longest wait to open a TCP + TLS connection.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Longest wait for a whole request, from sending to the last body byte.
/// Reasoning models at high effort can take tens of seconds.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// Environment variable that overrides the per-request timeout, in seconds
/// (the `dev-shipped` run sets 30, decision D5). Unset or invalid: the defaults.
pub const TIMEOUT_ENV: &str = "KISANROUTE_REQUEST_TIMEOUT_SECS";

/// The request timeout in force: [`TIMEOUT_ENV`] if set to a positive whole
/// number of seconds, else `default`.
#[must_use]
pub fn request_timeout(default: Duration) -> Duration {
    std::env::var(TIMEOUT_ENV)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|s| *s > 0)
        .map_or(default, Duration::from_secs)
}

/// Error bodies are cut to this many bytes so one bad reply can't flood logs.
pub(crate) const MAX_ERROR_BODY: usize = 2_000;

/// A client for Groq's chat API.
///
/// Holds one `reqwest::Client`, which keeps a pool of open connections; make
/// one `GroqClient` and share it (it is cheap to put in an `Arc`).
#[derive(Debug)]
pub struct GroqClient {
    http: reqwest::Client,
    api_key: SecretString,
    base_url: String,
}

impl GroqClient {
    /// A client for the real Groq API at [`GROQ_BASE_URL`].
    ///
    /// # Errors
    /// [`LlmError::InvalidConfig`] if the HTTP client can't be built (e.g. the
    /// TLS roots can't be loaded).
    pub fn new(api_key: SecretString) -> Result<Self, LlmError> {
        Self::with_base_url(api_key, GROQ_BASE_URL.to_string())
    }

    /// A client for any OpenAI-compatible server, e.g. a test server.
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

    /// Ids of every model the key can use, sorted. Used by the smoke test.
    ///
    /// # Errors
    /// [`LlmError::Http`] for a non-2xx reply (401 means a bad key),
    /// [`LlmError::Timeout`] / [`LlmError::Transport`] for network trouble,
    /// [`LlmError::Decode`] if the reply has no `data[].id` list.
    pub async fn list_models(&self) -> Result<Vec<String>, LlmError> {
        let url = format!("{}/models", self.base_url);
        let resp = self
            .http
            .get(&url)
            .bearer_auth(self.api_key.expose_secret())
            .send()
            .await
            .map_err(map_reqwest)?;
        let text = ok_body(resp).await?;
        let parsed: WireModels = serde_json::from_str(&text).map_err(|e| decode_err(&e, &text))?;
        let mut ids: Vec<String> = parsed.data.into_iter().map(|m| m.id).collect();
        ids.sort();
        Ok(ids)
    }
}

impl LlmClient for GroqClient {
    /// Send one chat completion request and time it.
    ///
    /// `ms` covers sending the request and reading the whole reply, measured
    /// with a monotonic clock ([`Instant`]).
    ///
    /// # Errors
    /// - [`LlmError::Http`] for any non-2xx status, with `retry_after` read
    ///   from the `Retry-After` header (in seconds) when present.
    /// - [`LlmError::Timeout`] if the connect (10 s) or request (60 s) timeout hits.
    /// - [`LlmError::Transport`] for other network failures.
    /// - [`LlmError::Decode`] if the JSON has no `choices[0]` or no `usage`.
    async fn chat(&self, req: &ChatRequest) -> Result<ChatResponse, LlmError> {
        let url = format!("{}/chat/completions", self.base_url);
        let body = WireRequest {
            model: &req.model,
            messages: &req.messages,
            max_completion_tokens: req.max_tokens,
            temperature: req.temperature,
            seed: req.seed,
            reasoning_effort: req.reasoning_effort.as_deref(),
        };
        let start = Instant::now();
        // bearer_auth marks the header as sensitive, so reqwest won't print it.
        let resp = self
            .http
            .post(&url)
            .bearer_auth(self.api_key.expose_secret())
            .json(&body)
            .send()
            .await
            .map_err(map_reqwest)?;
        let text = ok_body(resp).await?;
        let ms = start.elapsed().as_secs_f64() * 1000.0;

        let parsed: WireResponse =
            serde_json::from_str(&text).map_err(|e| decode_err(&e, &text))?;
        let content = parsed
            .choices
            .into_iter()
            .next()
            .ok_or_else(|| LlmError::Decode("response has no choices".into()))?
            .message
            .content
            .unwrap_or_default();
        let usage = parsed.usage.ok_or_else(|| {
            LlmError::Decode("response has no usage block, so its cost is unknown".into())
        })?;
        tracing::debug!(
            model = %req.model,
            tokens_in = usage.prompt_tokens,
            tokens_out = usage.completion_tokens,
            ms,
            "groq chat done"
        );
        Ok(ChatResponse {
            content,
            tokens_in: usage.prompt_tokens,
            tokens_out: usage.completion_tokens,
            ms,
            tokens_reasoning: usage
                .completion_tokens_details
                .and_then(|d| d.reasoning_tokens),
            cached: false,
        })
    }
}

/// List the models a key can use, without keeping a client around.
///
/// # Errors
/// As [`GroqClient::with_base_url`] and [`GroqClient::list_models`].
pub async fn list_models(api_key: SecretString, base_url: &str) -> Result<Vec<String>, LlmError> {
    GroqClient::with_base_url(api_key, base_url.to_string())?
        .list_models()
        .await
}

/// Read a `Retry-After` value given in seconds, like `"7"` or `"1.5"`.
///
/// The HTTP-date form (`"Wed, 21 Oct 2026 07:28:00 GMT"`) is not parsed and
/// gives `None`; Groq sends seconds. Negative, NaN or huge values give `None`.
///
/// # Examples
/// ```
/// use std::time::Duration;
/// use kisanroute_llm::groq::parse_retry_after;
/// assert_eq!(parse_retry_after(" 7 "), Some(Duration::from_secs(7)));
/// assert_eq!(parse_retry_after("soon"), None);
/// ```
pub fn parse_retry_after(value: &str) -> Option<Duration> {
    let secs: f64 = value.trim().parse().ok()?;
    Duration::try_from_secs_f64(secs).ok()
}

fn retry_after_header(headers: &HeaderMap) -> Option<Duration> {
    headers
        .get(RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(parse_retry_after)
}

/// The body text of a 2xx reply, or [`LlmError::Http`] for any other status.
pub(crate) async fn ok_body(resp: reqwest::Response) -> Result<String, LlmError> {
    let status = resp.status();
    let retry_after = retry_after_header(resp.headers());
    let text = resp.text().await.map_err(map_reqwest)?;
    if status.is_success() {
        return Ok(text);
    }
    Err(LlmError::Http {
        status: status.as_u16(),
        body: truncate(&text, MAX_ERROR_BODY).to_string(),
        retry_after,
    })
}

pub(crate) fn map_reqwest(e: reqwest::Error) -> LlmError {
    if e.is_timeout() {
        LlmError::Timeout
    } else if e.is_decode() {
        LlmError::Decode(e.to_string())
    } else {
        LlmError::Transport(e.to_string())
    }
}

pub(crate) fn decode_err(e: &serde_json::Error, body: &str) -> LlmError {
    LlmError::Decode(format!("{e}; body starts: {}", truncate(body, 200)))
}

/// The first `max` bytes of `s`, cut back to a character boundary.
pub(crate) fn truncate(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let end = (0..=max)
        .rev()
        .find(|&i| s.is_char_boundary(i))
        .unwrap_or(0);
    s.get(..end).unwrap_or("")
}

#[derive(Serialize)]
struct WireRequest<'a> {
    model: &'a str,
    messages: &'a [Message],
    max_completion_tokens: u32,
    temperature: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    seed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<&'a str>,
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

/// `completion_tokens` includes reasoning tokens for gpt-oss and qwen3.
#[derive(Deserialize)]
struct WireUsage {
    prompt_tokens: u64,
    completion_tokens: u64,
    /// `{"reasoning_tokens": n}` on reasoning models; absent on others.
    #[serde(default)]
    completion_tokens_details: Option<WireCompletionDetails>,
}

#[derive(Deserialize)]
struct WireCompletionDetails {
    #[serde(default)]
    reasoning_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct WireModels {
    data: Vec<WireModel>,
}

#[derive(Deserialize)]
struct WireModel {
    id: String,
}

#[cfg(test)]
#[path = "groq_tests.rs"]
mod tests;
