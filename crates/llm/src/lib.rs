//! Async model clients for KisanRoute: Groq and DeepSeek chat, a disk cache, per-model
//! rate limits with retries, and a mock for offline runs.
//!
//! Every client implements one trait, [`LlmClient`], so the router never
//! knows whether it is talking to Groq, the cache or the mock.
//!
//! # How the layers stack
//! The app builds one client like this:
//!
//! ```text
//! CachedClient<CircuitBreaker<RateLimited<ProviderRouter<GroqClient, GeminiClient, DeepSeekClient>>>>
//! ```
//!
//! - [`CachedClient`] sits outside, so a cache hit costs ₹0 and also skips
//!   the rate-limit wait.
//! - [`CircuitBreaker`] fails fast (no network) for 30 s once a model has
//!   failed 5 calls in a row, then lets one trial call through.
//! - [`RateLimited`] spaces calls to each model and retries 429, 5xx,
//!   timeouts and dropped connections with exponential backoff.
//! - [`ProviderRouter`] sends each model to its provider (`groq`, `gemini`
//!   or `deepseek`).
//! - [`GroqClient`] / [`GeminiClient`] / [`DeepSeekClient`] make the one HTTP call and measure its
//!   wall-clock time.
//! - [`MockClient`] stands in for all of it when there is no key or network.
//!
//! Voice notes go through [`whisper`] instead: [`SpeechToText`] turns a clip
//! into text (Groq `whisper-large-v3-turbo`, or [`MockTranscriber`] offline),
//! and the text then takes the normal routed path. Photos go through
//! [`vision`] the same way, and [`OpenAiCompatClient`] serves any tier whose
//! provider is an OpenAI-compatible server (Mistral, Gemini's OpenAI endpoint).
//!
//! # Failure modes this crate handles
//! Failures we have seen in hosted LLM APIs, and what happens here:
//!
//! | Failure | What we do |
//! |---|---|
//! | 429 Too Many Requests (free tier: 30 requests/min per model) | pace calls `60_000 / rpm` ms apart; on a 429, wait the larger of the backoff and `Retry-After` |
//! | `Retry-After` of minutes or hours (daily cap spent) | stop at once with [`LlmError::RateLimited`] instead of stalling the run |
//! | 500/502/503 from an overloaded provider | up to 4 attempts, waiting 1 s, 2 s, 4 s (±10% jitter) between them |
//! | Hung connection | connect timeout 10 s, whole-request timeout 60 s, then retry |
//! | `content: null` (a reasoning model spent every token thinking) | return an empty answer, never crash; the confidence step reads it as "no letter" |
//! | Missing `usage` block | fail with [`LlmError::Decode`]: counting 0 tokens would under-report cost |
//! | Paying twice for the same question on a re-run | sha256-keyed disk cache; a re-run costs ₹0 |
//! | Half-written cache file after a crash | write a temp file, then rename (atomic on one file system); a corrupt file is a miss, not an error |
//! | Provider down for minutes | per-model circuit breaker: after 5 failed calls in a row, fail fast with [`LlmError::CircuitOpen`] for 30 s, then one trial call |
//! | API key in logs | key held as `SecretString`, exposed only to set the `Authorization` (Groq, DeepSeek) or `x-goog-api-key` (Gemini, marked sensitive) header |
//!
//! # Token counts
//! `tokens_out` is the provider's `completion_tokens`, which for reasoning
//! models (gpt-oss, qwen3) **includes hidden reasoning tokens**. They are
//! billed as output, so cost must use this number, not the visible answer.
//! For DeepSeek, whose docs do not say whether `completion_tokens` counts
//! reasoning, see [`deepseek::billed_output`].
//! For Gemini, `tokens_out` is `candidatesTokenCount + thoughtsTokenCount`,
//! which means the same thing.
#![warn(missing_docs)]

pub mod breaker;
pub mod cache;
pub mod client;
pub mod compat;
pub mod deepseek;
pub mod error;
pub mod gemini;
pub mod groq;
pub mod limiter;
pub mod mock;
pub mod router;
pub mod types;
mod util;
pub mod vision;
pub mod whisper;

pub use crate::breaker::{CircuitBreaker, CircuitState};
pub use crate::cache::CachedClient;
pub use crate::client::LlmClient;
pub use crate::compat::OpenAiCompatClient;
pub use crate::deepseek::{DEEPSEEK_BASE_URL, DeepSeekClient};
pub use crate::error::LlmError;
pub use crate::gemini::{GEMINI_BASE_URL, GeminiClient};
pub use crate::groq::{GROQ_BASE_URL, GroqClient, list_models};
pub use crate::limiter::RateLimited;
pub use crate::mock::MockClient;
pub use crate::router::{Provider, ProviderRouter};
pub use crate::types::{ChatRequest, ChatResponse, Message};
pub use crate::whisper::{
    AudioClip, AudioFormat, MockTranscriber, SpeechToText, Transcription, WhisperClient,
};
/// The key type every client takes, re-exported so callers need no direct
/// `secrecy` dependency.
pub use secrecy::SecretString;
