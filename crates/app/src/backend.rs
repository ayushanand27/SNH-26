//! Where model calls go: each tier's cloud provider (Groq or DeepSeek) first,
//! a local Ollama server if that fails, or the offline mock.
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
//! | default | the tier's provider, Groq or DeepSeek (cached, circuit breaker, rate-limited) | Ollama, if reachable |
//! | `--ollama` | Ollama | error |

use std::collections::HashMap;
use std::path::Path;

use anyhow::Context;
use kisanroute_core::Settings;
use kisanroute_llm::{
    CachedClient, ChatRequest, ChatResponse, CircuitBreaker, DeepSeekClient, GeminiClient,
    GroqClient, LlmClient, MockClient, OpenAiCompatClient, ProviderRouter, RateLimited,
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
    /// DeepSeek cloud API (billed at `config.toml` prices).
    DeepSeek,
    /// Any OpenAI-compatible API (provider `openai`: Mistral, Gemini...),
    /// billed at `config.toml` prices.
    #[serde(rename = "openai")]
    OpenAi,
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
            Self::DeepSeek => "deepseek",
            Self::OpenAi => "openai",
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
    /// Each tier's cloud provider, falling back to Ollama.
    Live,
    /// Ollama only.
    OllamaOnly,
}

/// Local Ollama server spoken to with the OpenAI-compatible Groq client.
struct Ollama {
    /// Client pointed at the Ollama host's `/v1` endpoint.
    client: GroqClient,
    /// Ollama model name used for every tier.
    model: String,
    /// Base URL of the Ollama server (from `OLLAMA_HOST`).
    host: String,
}

/// The cloud client stack: cache → breaker → limiter → provider router.
type Cloud = CachedClient<CircuitBreaker<RateLimited<ProviderRouter>>>;

/// One OpenAI-compatible tier's stack: cache → breaker → limiter → client.
type Compat = CachedClient<CircuitBreaker<RateLimited<OpenAiCompatClient>>>;

/// The model clients for one run.
pub struct Backend {
    /// Hosted providers (Groq, optional DeepSeek); `None` offline or Ollama-only.
    cloud: Option<Cloud>,
    /// Which cloud provider serves each routed model.
    providers: HashMap<String, Provider>,
    /// Local fallback; `None` when no Ollama host is configured.
    ollama: Option<Ollama>,
    /// Canned answers for `--offline`; never calls the network.
    mock: Option<MockClient>,
    /// Provider-`openai` tiers by model id, each with its own key and URL.
    compat: HashMap<String, Compat>,
}

impl Backend {
    /// A backend that answers every call with `mock`: tests that need a
    /// specific model answer, and the offline scripted safety eval.
    pub(crate) fn with_mock(mock: MockClient) -> Self {
        Self {
            cloud: None,
            providers: HashMap::new(),
            ollama: None,
            compat: HashMap::new(),
            mock: Some(mock),
        }
    }

    /// Build the clients for `mode`.
    ///
    /// `env` reads `OLLAMA_HOST` / `OLLAMA_MODEL` (process environment first,
    /// then `.env`). Each tier's `provider` picks its cloud client; the keys
    /// come from `settings.keys.groq` and `settings.keys.deepseek`. A Groq
    /// tier with no Groq key is left to Ollama. With
    /// `sleep_mock`, offline calls really wait their mock latency so the demo
    /// shows realistic timings (tests pass `false`).
    ///
    /// # Errors
    /// Fails if an HTTP client cannot be built, or in [`Mode::Live`] if a tier
    /// names a provider other than `groq` or `deepseek`, or a `deepseek` tier
    /// has no `DEEPSEEK_API_KEY` (a paid tier silently served by another
    /// model would make the ledger and the eval wrong).
    pub fn new(
        mode: Mode,
        sleep_mock: bool,
        settings: &Settings,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> anyhow::Result<Self> {
        if mode == Mode::Offline {
            return Ok(Self {
                cloud: None,
                providers: HashMap::new(),
                ollama: None,
                mock: Some(MockClient::farmer_demo().with_sleep(sleep_mock)),
                compat: HashMap::new(),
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
        let (cloud, providers) = if mode == Mode::Live {
            build_cloud(settings)?
        } else {
            (None, HashMap::new())
        };
        if mode == Mode::Live && cloud.is_none() {
            tracing::warn!("no cloud provider key set: every call goes to Ollama");
        }
        let compat = if mode == Mode::Live {
            build_compat(settings)?
        } else {
            HashMap::new()
        };
        let mut providers = providers;
        for model in compat.keys() {
            providers.insert(model.clone(), Provider::OpenAi);
        }
        Ok(Self {
            cloud,
            providers,
            ollama,
            mock: None,
            compat,
        })
    }

    /// The cloud provider that serves `model`, if one is set up for it.
    pub fn provider_for(&self, model: &str) -> Option<Provider> {
        self.providers.get(model).copied()
    }

    /// `mock`, `live` or `off`, based on configured clients.
    pub fn readiness_mode(&self) -> &'static str {
        if self.mock.is_some() {
            "mock"
        } else if self.cloud.is_some() || self.ollama.is_some() || !self.compat.is_empty() {
            "live"
        } else {
            "off"
        }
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
        let mut cloud: Vec<&str> = Vec::new();
        for (name, p) in [
            ("Groq", Provider::Groq),
            ("DeepSeek", Provider::DeepSeek),
            ("OpenAI-compatible", Provider::OpenAi),
        ] {
            if self.providers.values().any(|v| *v == p) {
                cloud.push(name);
            }
        }
        let cloud =
            (!cloud.is_empty()).then(|| format!("{} (keys loaded, [REDACTED])", cloud.join(" + ")));
        match (cloud, ollama) {
            (Some(c), Some(o)) => format!("{c}, fallback {o}"),
            (Some(c), None) => c,
            (None, Some(o)) => o,
            (None, None) => "no provider".into(),
        }
    }

    /// Send `req`, trying its tier's cloud provider then Ollama (or the mock
    /// when offline).
    ///
    /// # Errors
    /// Fails when every configured provider fails; the message names each error.
    pub async fn chat(&self, req: &ChatRequest) -> anyhow::Result<Served> {
        if let Some(mock) = &self.mock {
            let resp = mock
                .chat(req)
                .await
                .map_err(|error| anyhow::Error::new(NoProvider(error.to_string())))?;
            return Ok(Served {
                resp,
                provider: Provider::Mock,
                model: req.model.clone(),
            });
        }
        let mut errors = Vec::new();
        if let Some(c) = self.compat.get(&req.model) {
            match c.chat(req).await {
                Ok(resp) => {
                    return Ok(Served {
                        resp,
                        provider: Provider::OpenAi,
                        model: req.model.clone(),
                    });
                }
                Err(e) => {
                    tracing::warn!(model = %req.model, error = %e, "openai-compatible call failed, trying Ollama");
                    errors.push(format!("openai: {e}"));
                }
            }
        } else if let (Some(cloud), Some(provider)) = (&self.cloud, self.provider_for(&req.model)) {
            match cloud.chat(req).await {
                Ok(resp) => {
                    return Ok(Served {
                        resp,
                        provider,
                        model: req.model.clone(),
                    });
                }
                Err(e) => {
                    let name = provider.as_str();
                    tracing::warn!(model = %req.model, error = %e, "{name} call failed, trying Ollama");
                    errors.push(format!("{name}: {e}"));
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

/// Every provider failed (the cloud provider down or its breaker open, and no Ollama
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

/// Build the cloud stack for every tier a key is loaded for.
///
/// Stack, outside in: cache (reruns are free) → circuit breaker (after 5
/// failures in a row a model is skipped for 30 s, so a dead provider fails
/// fast instead of burning retries: to Ollama if one is running, else to the
/// KCC message, see [`NoProvider`]) → rate limiter (each tier's RPM; 429s
/// back off and retry) → provider router (Groq or DeepSeek by tier).
fn build_cloud(settings: &Settings) -> anyhow::Result<(Option<Cloud>, HashMap<String, Provider>)> {
    let groq = settings
        .keys
        .groq
        .clone()
        .map(GroqClient::new)
        .transpose()
        .context("building the Groq client")?;
    // One DeepSeek client serves every deepseek tier, so they must agree on
    // where it points: DeepSeek's own API, or one gateway's `base_url`.
    // Ladder tiers decide; a second opinion only sets it when no ladder tier
    // uses deepseek (one that disagrees is skipped below).
    let ds_of = |tiers: &'_ std::collections::BTreeMap<String, kisanroute_core::config::Tier>| {
        let mut v: Vec<Option<String>> = tiers
            .values()
            .filter(|t| t.provider.trim() == "deepseek")
            .map(|t| t.base_url.clone())
            .collect();
        distinct_urls(&mut v);
        v
    };
    let mut ds_urls = ds_of(&settings.tiers);
    if ds_urls.len() > 1 {
        anyhow::bail!("deepseek tiers set different base_url values: {ds_urls:?}; use one");
    }
    if ds_urls.is_empty() {
        ds_urls = ds_of(&settings.second_opinion);
    }
    let ds_url: Option<String> = ds_urls.first().cloned().flatten();
    let deepseek = settings
        .keys
        .deepseek
        .clone()
        .map(|key| match ds_url.clone() {
            Some(url) => DeepSeekClient::with_base_url(key, url),
            None => DeepSeekClient::new(key),
        })
        .transpose()
        .context("building the DeepSeek client")?;
    let mut routes: Vec<(String, String)> = Vec::new();
    let mut providers = HashMap::new();
    let mut rpm = HashMap::new();
    for (name, t) in &settings.tiers {
        let provider = match t.provider.trim() {
            "groq" if groq.is_some() => Provider::Groq,
            // No Groq key: this tier is left to the Ollama fallback.
            "groq" | "openai" => continue,
            "deepseek" if deepseek.is_some() => Provider::DeepSeek,
            "deepseek" => anyhow::bail!(
                "tier {name} uses provider deepseek, but DEEPSEEK_API_KEY is not set in .env or the environment"
            ),
            other => anyhow::bail!(
                "tier {name} uses provider {other:?}; the app can call \"groq\" or \"deepseek\""
            ),
        };
        routes.push((t.model.clone(), provider.as_str().to_string()));
        providers.insert(t.model.clone(), provider);
        rpm.insert(t.model.clone(), t.requests_per_min);
    }
    // Second opinions are optional: a missing key skips the tier (with a
    // warning) instead of stopping the app, and `replay --extra` then fails
    // loudly because its model has no provider.
    for (name, t) in &settings.second_opinion {
        let provider = match t.provider.trim() {
            "groq" if groq.is_some() => Provider::Groq,
            "deepseek" if deepseek.is_some() && t.base_url == ds_url => Provider::DeepSeek,
            "openai" => continue,
            other => {
                tracing::warn!(tier = %name, provider = %other, "second-opinion tier skipped: no key, or a deepseek base_url that differs from the ladder's");
                continue;
            }
        };
        if providers.contains_key(&t.model) {
            continue;
        }
        routes.push((t.model.clone(), provider.as_str().to_string()));
        providers.insert(t.model.clone(), provider);
        rpm.insert(t.model.clone(), t.requests_per_min);
    }
    if routes.is_empty() {
        return Ok((None, providers));
    }
    let router = ProviderRouter::with_clients(routes, groq, None::<GeminiClient>, deepseek)
        .context("routing tiers to providers")?;
    let cloud = CachedClient::new(
        CircuitBreaker::new(RateLimited::new(router, rpm)),
        settings.paths.cache_dir.clone(),
    );
    Ok((Some(cloud), providers))
}

/// Build a client stack for every provider-`openai` tier (ladder and second
/// opinions) whose `api_key_env` key is loaded. A tier without its key is
/// skipped with a warning: a call to it then fails (to Ollama or the KCC
/// message), never to another model billed under its name.
///
/// # Errors
/// Fails if a client cannot be built (bad `base_url`).
fn build_compat(settings: &Settings) -> anyhow::Result<HashMap<String, Compat>> {
    let mut out = HashMap::new();
    for (name, t) in settings.tiers.iter().chain(&settings.second_opinion) {
        if t.provider.trim() != "openai" || out.contains_key(&t.model) {
            continue;
        }
        let (Some(url), Some(var)) = (&t.base_url, &t.api_key_env) else {
            continue;
        };
        let Some(key) = settings.keys.by_env.get(var) else {
            tracing::warn!(tier = %name, var = %var, "openai-compatible tier skipped: its key is not set");
            continue;
        };
        let client = OpenAiCompatClient::new(key.clone(), url)
            .with_context(|| format!("building the client for tier {name}"))?
            .with_openai_params(t.send_openai_params);
        let rpm = HashMap::from([(t.model.clone(), t.requests_per_min)]);
        out.insert(
            t.model.clone(),
            CachedClient::new(
                CircuitBreaker::new(RateLimited::new(client, rpm)),
                settings.paths.cache_dir.clone(),
            ),
        );
    }
    Ok(out)
}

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

/// Sorts then dedups `v`, so equal `base_url`s collapse even when tiers that
/// share one are not next to each other in the config.
fn distinct_urls(v: &mut Vec<Option<String>>) {
    v.sort();
    v.dedup();
}

#[cfg(test)]
mod distinct_urls_tests {
    use super::distinct_urls;

    #[test]
    fn non_adjacent_equal_urls_collapse_to_one() {
        let x = Some("https://velona.in/v1".to_string());
        let mut v = vec![x.clone(), None, x.clone()];
        distinct_urls(&mut v);
        assert_eq!(v, vec![None, x.clone()]);
        let mut same = vec![x.clone(), Some("https://velona.in/v1".into()), x.clone()];
        distinct_urls(&mut same);
        assert_eq!(same, vec![x]);
    }
}
