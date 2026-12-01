//! Send each model to its provider, so tiers can mix Groq, Gemini and DeepSeek.
//!
//! The app builds a `model → provider` map from `config.toml` (each tier has
//! `provider` and `model`) and a [`ProviderRouter`] holding one client per
//! provider. `chat` looks up `req.model` and calls that provider's client.
//!
//! All checks happen when the router is built, so a bad config fails at
//! start-up, not on the hundredth question:
//! - a provider name other than `groq`, `gemini` or `deepseek`,
//! - a model mapped to a provider whose client was not given (e.g. a gemini
//!   tier but no `GEMINI_API_KEY`),
//! - the same model mapped to two different providers.
//!
//! A request for a model that is not in the map fails with
//! [`LlmError::InvalidConfig`].

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

use crate::client::LlmClient;
use crate::deepseek::DeepSeekClient;
use crate::error::LlmError;
use crate::gemini::GeminiClient;
use crate::groq::GroqClient;
use crate::types::{ChatRequest, ChatResponse};

/// A model API provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Provider {
    /// Groq's OpenAI-compatible API ([`GroqClient`]).
    Groq,
    /// Google's Gemini API ([`GeminiClient`]).
    Gemini,
    /// DeepSeek's OpenAI-compatible API ([`DeepSeekClient`]).
    DeepSeek,
}

impl Provider {
    /// The name used in `config.toml`: `groq`, `gemini` or `deepseek`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Groq => "groq",
            Self::Gemini => "gemini",
            Self::DeepSeek => "deepseek",
        }
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Provider {
    type Err = LlmError;

    /// `groq`, `gemini` or `deepseek`, exactly (surrounding spaces ignored).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "groq" => Ok(Self::Groq),
            "gemini" => Ok(Self::Gemini),
            "deepseek" => Ok(Self::DeepSeek),
            other => Err(LlmError::InvalidConfig(format!(
                "unknown provider {other:?}; use \"groq\", \"gemini\" or \"deepseek\""
            ))),
        }
    }
}

/// Dispatches each request to the client of its model's provider.
///
/// Generic so tests can put mocks in place of the real clients; the app uses
/// the defaults, `ProviderRouter<GroqClient, GeminiClient, DeepSeekClient>`.
#[derive(Debug)]
pub struct ProviderRouter<G = GroqClient, M = GeminiClient, D = DeepSeekClient> {
    groq: Option<G>,
    gemini: Option<M>,
    deepseek: Option<D>,
    routes: HashMap<String, Provider>,
}

impl<G, M> ProviderRouter<G, M, DeepSeekClient> {
    /// Build a router with Groq and Gemini clients only, from
    /// `(model, provider name)` pairs. A `deepseek` route is refused; use
    /// [`ProviderRouter::with_clients`] for that.
    ///
    /// # Errors
    /// As [`ProviderRouter::with_clients`].
    pub fn new<I, S, P>(routes: I, groq: Option<G>, gemini: Option<M>) -> Result<Self, LlmError>
    where
        I: IntoIterator<Item = (S, P)>,
        S: Into<String>,
        P: AsRef<str>,
    {
        Self::with_clients(routes, groq, gemini, None)
    }
}

impl<G, M, D> ProviderRouter<G, M, D> {
    /// Build a router from `(model, provider name)` pairs and one optional
    /// client per provider.
    ///
    /// # Errors
    /// [`LlmError::InvalidConfig`] if a provider name is unknown, a model is
    /// mapped to two providers, or a used provider has no client.
    pub fn with_clients<I, S, P>(
        routes: I,
        groq: Option<G>,
        gemini: Option<M>,
        deepseek: Option<D>,
    ) -> Result<Self, LlmError>
    where
        I: IntoIterator<Item = (S, P)>,
        S: Into<String>,
        P: AsRef<str>,
    {
        let mut map: HashMap<String, Provider> = HashMap::new();
        for (model, provider) in routes {
            let model = model.into();
            let provider: Provider = provider.as_ref().parse()?;
            let has_client = match provider {
                Provider::Groq => groq.is_some(),
                Provider::Gemini => gemini.is_some(),
                Provider::DeepSeek => deepseek.is_some(),
            };
            if !has_client {
                return Err(LlmError::InvalidConfig(format!(
                    "model {model} uses provider {provider}, but no {provider} client was set up"
                )));
            }
            if let Some(prev) = map.get(&model).filter(|p| **p != provider) {
                return Err(LlmError::InvalidConfig(format!(
                    "model {model} is mapped to both {prev} and {provider}"
                )));
            }
            map.insert(model, provider);
        }
        Ok(Self {
            groq,
            gemini,
            deepseek,
            routes: map,
        })
    }

    /// The provider that serves `model`, if it is mapped.
    pub fn provider_for(&self, model: &str) -> Option<Provider> {
        self.routes.get(model).copied()
    }

    /// The Groq client, if one was given.
    pub fn groq(&self) -> Option<&G> {
        self.groq.as_ref()
    }

    /// The Gemini client, if one was given.
    pub fn gemini(&self) -> Option<&M> {
        self.gemini.as_ref()
    }

    /// The DeepSeek client, if one was given.
    pub fn deepseek(&self) -> Option<&D> {
        self.deepseek.as_ref()
    }
}

impl<G: LlmClient, M: LlmClient, D: LlmClient> LlmClient for ProviderRouter<G, M, D> {
    /// Call the client of `req.model`'s provider.
    ///
    /// # Errors
    /// [`LlmError::InvalidConfig`] if `req.model` is not mapped (or, which
    /// `new` rules out, its provider has no client); otherwise whatever that
    /// client returns.
    async fn chat(&self, req: &ChatRequest) -> Result<ChatResponse, LlmError> {
        let provider = self.provider_for(&req.model).ok_or_else(|| {
            LlmError::InvalidConfig(format!(
                "model {} is not in any tier, so it has no provider",
                req.model
            ))
        })?;
        let missing = || {
            LlmError::InvalidConfig(format!(
                "model {} uses provider {provider}, but no {provider} client was set up",
                req.model
            ))
        };
        match provider {
            Provider::Groq => self.groq.as_ref().ok_or_else(missing)?.chat(req).await,
            Provider::Gemini => self.gemini.as_ref().ok_or_else(missing)?.chat(req).await,
            Provider::DeepSeek => self.deepseek.as_ref().ok_or_else(missing)?.chat(req).await,
        }
    }
}

#[cfg(test)]
#[path = "router_tests.rs"]
mod tests;
