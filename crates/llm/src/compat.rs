//! Any OpenAI-compatible chat server (provider `openai` in `config.toml`):
//! Mistral, Gemini's OpenAI endpoint, or a gateway.
//!
//! The body is the plain OpenAI subset every such server accepts:
//!
//! ```json
//! {"model": "...", "messages": [...], "max_tokens": 256, "temperature": 0.0}
//! ```
//!
//! `seed` and `reasoning_effort` are **not** sent by default: they are Groq /
//! OpenAI extensions, and some servers (Mistral) refuse unknown fields. A tier
//! with `send_openai_params = true` sends them (gpt-oss through a gateway). From the
//! reply we read `choices[0].message.content` (`null` → empty) and `usage`;
//! a reply without `usage` is a [`LlmError::Decode`], because its cost would
//! be unknown.
//!
//! [`OpenAiCompatClient::describe_image`] sends one image as an `image_url`
//! data URI in a multimodal `content` array, the OpenAI vision format that
//! Gemini's OpenAI endpoint accepts.

use std::time::Instant;

use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::client::LlmClient;
use crate::error::LlmError;
use crate::groq::{
    CONNECT_TIMEOUT, REQUEST_TIMEOUT, decode_err, map_reqwest, ok_body, request_timeout,
};
use crate::types::{ChatRequest, ChatResponse, Message};

/// A client for one OpenAI-compatible API root.
#[derive(Debug)]
pub struct OpenAiCompatClient {
    http: reqwest::Client,
    api_key: SecretString,
    base_url: String,
    send_params: bool,
}

impl OpenAiCompatClient {
    /// A client for `base_url` (a trailing `/` is removed), e.g.
    /// `https://api.mistral.ai/v1`.
    ///
    /// # Errors
    /// [`LlmError::InvalidConfig`] if `base_url` does not start with
    /// `http://` or `https://`, or the HTTP client can't be built.
    pub fn new(api_key: SecretString, base_url: &str) -> Result<Self, LlmError> {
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
            send_params: false,
        })
    }

    /// Also send `seed` and `reasoning_effort` (when the request has them),
    /// so a gateway that serves a Groq tier's model is asked the same thing
    /// Groq is. Off by default.
    #[must_use]
    pub fn with_openai_params(mut self, on: bool) -> Self {
        self.send_params = on;
        self
    }

    /// The API root this client talks to.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    async fn post(&self, body: &serde_json::Value) -> Result<(WireResponse, f64), LlmError> {
        let url = format!("{}/chat/completions", self.base_url);
        let start = Instant::now();
        // bearer_auth marks the header as sensitive, so reqwest won't print it.
        let resp = self
            .http
            .post(&url)
            .bearer_auth(self.api_key.expose_secret())
            .json(body)
            .send()
            .await
            .map_err(map_reqwest)?;
        let text = ok_body(resp).await?;
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        let parsed = serde_json::from_str(&text).map_err(|e| decode_err(&e, &text))?;
        Ok((parsed, ms))
    }

    /// Ask `model` to read one image, with `instruction` as the system prompt.
    ///
    /// # Errors
    /// As [`LlmClient::chat`].
    pub async fn describe_image(
        &self,
        model: &str,
        instruction: &str,
        image: &crate::vision::ImageClip,
        max_tokens: u32,
    ) -> Result<ChatResponse, LlmError> {
        let data_uri = format!(
            "data:{};base64,{}",
            image.format().mime(),
            base64(image.bytes())
        );
        let body = json!({
            "model": model,
            "max_tokens": max_tokens,
            "temperature": 0.0,
            "messages": [
                {"role": "system", "content": instruction},
                {"role": "user", "content": [
                    {"type": "text", "text": "Read this farmer's photo."},
                    {"type": "image_url", "image_url": {"url": data_uri}}
                ]}
            ]
        });
        let (parsed, ms) = self.post(&body).await?;
        parsed.into_response(ms)
    }
}

impl LlmClient for OpenAiCompatClient {
    /// One chat completion, timed.
    ///
    /// # Errors
    /// [`LlmError::Http`] for a non-2xx status, [`LlmError::Timeout`] /
    /// [`LlmError::Transport`] for network trouble, [`LlmError::Decode`] if
    /// the reply has no `choices[0]` or no `usage`.
    async fn chat(&self, req: &ChatRequest) -> Result<ChatResponse, LlmError> {
        let body = serde_json::to_value(WireRequest {
            model: &req.model,
            messages: &req.messages,
            max_tokens: req.max_tokens,
            temperature: req.temperature,
            seed: if self.send_params { req.seed } else { None },
            reasoning_effort: if self.send_params {
                req.reasoning_effort.as_deref()
            } else {
                None
            },
        })
        .map_err(|e| LlmError::Decode(format!("could not encode the request: {e}")))?;
        let (parsed, ms) = self.post(&body).await?;
        tracing::debug!(model = %req.model, ms, "openai-compatible chat done");
        parsed.into_response(ms)
    }
}

/// Standard base64 (RFC 4648, with `=` padding).
///
/// # Examples
/// ```
/// use kisanroute_llm::compat::base64;
/// assert_eq!(base64(b"Man"), "TWFu");
/// assert_eq!(base64(b"Ma"), "TWE=");
/// assert_eq!(base64(b""), "");
/// ```
pub fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk.first().copied().unwrap_or(0),
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let sym = |shift: u32| char::from(ABC[((n >> shift) & 63) as usize]);
        out.push(sym(18));
        out.push(sym(12));
        out.push(if chunk.len() > 1 { sym(6) } else { '=' });
        out.push(if chunk.len() > 2 { sym(0) } else { '=' });
    }
    out
}

#[derive(Serialize)]
struct WireRequest<'a> {
    model: &'a str,
    messages: &'a [Message],
    max_tokens: u32,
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

impl WireResponse {
    fn into_response(self, ms: f64) -> Result<ChatResponse, LlmError> {
        let content = self
            .choices
            .into_iter()
            .next()
            .ok_or_else(|| LlmError::Decode("response has no choices".into()))?
            .message
            .content
            .unwrap_or_default();
        let usage = self.usage.ok_or_else(|| {
            LlmError::Decode("response has no usage block, so its cost is unknown".into())
        })?;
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
    completion_tokens_details: Option<WireDetails>,
}

#[derive(Deserialize)]
struct WireDetails {
    #[serde(default)]
    reasoning_tokens: Option<u64>,
}
