//! Where model calls go: Groq first, a local Ollama server if Groq fails,
//! or the offline mock.
//!
//! # Why a fallback
//! The Groq free tier caps each model at 30 requests/min and 1,000/day. When
//! a demo hits the cap (or the venue Wi-Fi drops), [`Backend::chat`] retries
//! the same request on Ollama (`OLLAMA_HOST`, default
//! `http://localhost:11434`) with `OLLAMA_MODEL` (default `gpt-oss:20b`).
//! Ollama speaks the same OpenAI-style `/v1/chat/completions` API, so the same
//! [`GroqClient`] code talks to it with a dummy key. A local call costs ₹0 in
//! the ledger, and the trace says which provider answered.
//!
//! | Mode | First try | On failure |
//! |---|---|---|
//! | `--offline` | [`MockClient::farmer_demo`] | never fails |
//! | default | Groq (cached, circuit breaker, rate-limited) | Ollama, if reachable |
//! | `--ollama` | Ollama | error |

use std::collections::HashMap;
use std::path::Path;

use anyhow::Context;
use kisanroute_core::Settings;
use kisanroute_llm::{
    CachedClient, ChatRequest, ChatResponse, CircuitBreaker, GroqClient, LlmClient, MockClient,
    RateLimited,
};
use secrecy::SecretString;
use serde::Serialize;

/// Default Ollama address when `OLLAMA_HOST` is not set.
pub const DEFAULT_OLLAMA_HOST: &str = "http://localhost:11434";
/// Default Ollama model when `OLLAMA_MODEL` is not set.
pub const DEFAULT_OLLAMA_MODEL: &str = "gpt-oss:20b";

/// Which service answered a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    /// Groq cloud API (billed at `config.toml` prices).
    Groq,
    /// Local Ollama server (₹0).
    Ollama,
    /// Offline canned answers (₹0 billed, but priced as Groq in the ledger so
    /// the demo still shows what the route would cost).
    Mock,
}

impl Provider {
    /// Lowercase name for tables.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Groq => "groq",
            Self::Ollama => "ollama",
            Self::Mock => "mock",
        }
    }
}

/// One answered call and who answered it.
#[derive(Debug, Clone)]
pub struct Served {
    /// The model's reply with tokens and time.
    pub resp: ChatResponse,
    /// Which service answered.
    pub provider: Provider,
    /// The model id that actually ran (the Ollama model on fallback).
    pub model: String,
}

/// How the program should reach models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Canned mock answers, no network.
    Offline,
    /// Groq, falling back to Ollama.
    Live,
    /// Ollama only.
    OllamaOnly,
}

struct Ollama {
    client: GroqClient,
    model: String,
    host: String,
}

/// The model clients for one run.
pub struct Backend {
    groq: Option<CachedClient<CircuitBreaker<RateLimited<GroqClient>>>>,
    ollama: Option<Ollama>,
    mock: Option<MockClient>,
}

impl Backend {
    /// A backend that answers every call with `mock`, for tests that need a
    /// specific model answer.
    #[cfg(test)]
    pub(crate) fn with_mock(mock: MockClient) -> Self {
        Self {
            groq: None,
            ollama: None,
            mock: Some(mock),
        }
    }

    /// Build the clients for `mode`.
    ///
    /// `env` reads `OLLAMA_HOST` / `OLLAMA_MODEL` (process environment first,
    /// then `.env`). The Groq key comes from `settings.keys.groq`. With
    /// `sleep_mock`, offline calls really wait their mock latency so the demo
    /// shows realistic timings (tests pass `false`).
    ///
    /// # Errors
    /// Fails if `mode` is [`Mode::Live`] and there is no Groq key and no
    /// Ollama could be set up, or if an HTTP client cannot be built.
    pub fn new(
        mode: Mode,
        sleep_mock: bool,
        settings: &Settings,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> anyhow::Result<Self> {
        if mode == Mode::Offline {
            return Ok(Self {
                groq: None,
                ollama: None,
                mock: Some(MockClient::farmer_demo().with_sleep(sleep_mock)),
            });
        }
        let ollama = {
            let host = env("OLLAMA_HOST")
                .filter(|h| !h.trim().is_empty())
                .unwrap_or_else(|| DEFAULT_OLLAMA_HOST.to_string());
            let host = if host.starts_with("http") {
                host
            } else {
                format!("http://{host}")
            };
            let model = env("OLLAMA_MODEL")
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| DEFAULT_OLLAMA_MODEL.to_string());
            let base = format!("{}/v1", host.trim_end_matches('/'));
            let client = GroqClient::with_base_url(SecretString::from("ollama"), base)
                .context("building the Ollama client")?;
            Some(Ollama {
                client,
                model,
                host,
            })
        };
        let groq = match (mode, settings.keys.groq.clone()) {
            (Mode::Live, Some(key)) => {
                let rpm: HashMap<String, u32> = settings
                    .tiers
                    .values()
                    .map(|t| (t.model.clone(), t.requests_per_min))
                    .collect();
                let client = GroqClient::new(key).context("building the Groq client")?;
                // Stack, outside in: cache (reruns are free) → circuit breaker
                // (after 5 failures in a row a model is skipped for 30 s, so a
                // dead provider fails fast instead of burning retries: to
                // Ollama if one is running, else to the KCC message, see
                // NoProvider) → rate limiter (free-tier RPM) → Groq.
                Some(CachedClient::new(
                    CircuitBreaker::new(RateLimited::new(client, rpm)),
                    settings.paths.cache_dir.clone(),
                ))
            }
            _ => None,
        };
        if mode == Mode::Live && groq.is_none() {
            tracing::warn!("GROQ_API_KEY not set: every call goes to Ollama");
        }
        Ok(Self {
            groq,
            ollama,
            mock: None,
        })
    }

    /// One line describing the providers in use, with no secrets.
    pub fn describe(&self) -> String {
        if self.mock.is_some() {
            return "offline mock (canned answers, no network)".into();
        }
        let ollama = self
            .ollama
            .as_ref()
            .map(|o| format!("Ollama {} at {}", o.model, o.host));
        match (&self.groq, ollama) {
            (Some(_), Some(o)) => format!("Groq (key loaded, [REDACTED]), fallback {o}"),
            (Some(_), None) => "Groq (key loaded, [REDACTED])".into(),
            (None, Some(o)) => o,
            (None, None) => "no provider".into(),
        }
    }

    /// Send `req`, trying Groq then Ollama (or the mock when offline).
    ///
    /// # Errors
    /// Fails when every configured provider fails; the message names each error.
    pub async fn chat(&self, req: &ChatRequest) -> anyhow::Result<Served> {
        if let Some(mock) = &self.mock {
            let resp = mock.chat(req).await?;
            return Ok(Served {
                resp,
                provider: Provider::Mock,
                model: req.model.clone(),
            });
        }
        let mut errors = Vec::new();
        if let Some(groq) = &self.groq {
            match groq.chat(req).await {
                Ok(resp) => {
                    return Ok(Served {
                        resp,
                        provider: Provider::Groq,
                        model: req.model.clone(),
                    });
                }
                Err(e) => {
                    tracing::warn!(model = %req.model, error = %e, "Groq call failed, trying Ollama");
                    errors.push(format!("groq: {e}"));
                }
            }
        }
        if let Some(o) = &self.ollama {
            let mut local = req.clone();
            local.model.clone_from(&o.model);
            local.reasoning_effort = None;
            local.seed = req.seed;
            match o.client.chat(&local).await {
                Ok(resp) => {
                    return Ok(Served {
                        resp,
                        provider: Provider::Ollama,
                        model: o.model.clone(),
                    });
                }
                Err(e) => errors.push(format!("ollama ({}): {e}", o.host)),
            }
        }
        Err(anyhow::Error::new(NoProvider(errors.join("; "))))
    }
}

/// Every provider failed (Groq down or its breaker open, and no Ollama
/// running). The executor turns this into the Kisan Call Centre message
/// rather than an error page.
///
/// Why not fall back to the offline mock: the mock returns canned demo
/// answers. In live mode a canned answer would reach a farmer as if it were
/// real advice, and it would count as a real answer in the eval. Saying "we
/// can't answer right now, call KCC" is the safe failure.
#[derive(Debug)]
pub struct NoProvider(pub String);

impl std::fmt::Display for NoProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "every provider failed: {}", self.0)
    }
}

impl std::error::Error for NoProvider {}

/// Read a variable from the process environment, else from the `.env` file.
///
/// Only used for non-secret settings such as `OLLAMA_HOST`.
pub fn env_or_dotenv(env_path: &Path) -> impl Fn(&str) -> Option<String> {
    let file: HashMap<String, String> = dotenvy::from_path_iter(env_path)
        .map(|it| it.filter_map(Result::ok).collect())
        .unwrap_or_default();
    move |name: &str| {
        std::env::var(name)
            .ok()
            .filter(|v| !v.is_empty())
            .or_else(|| file.get(name).filter(|v| !v.is_empty()).cloned())
    }
}
