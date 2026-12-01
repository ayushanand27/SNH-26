//! Async model clients for KisanRoute: Groq chat, a disk cache, per-model
//! rate limits with retries, and a mock for offline runs.
//!
//! Every client implements one trait, [`LlmClient`], so the router never
//! knows whether it is talking to Groq, the cache or the mock.
//!
//! # How the layers stack
//! The app builds one client like this:
//!
//! ```text
//! CachedClient<RateLimited<GroqClient>>
//! ```
//!
//! - [`CachedClient`] sits outside, so a cache hit costs ₹0 and also skips
//!   the rate-limit wait.
//! - [`RateLimited`] spaces calls to each model and retries 429, 5xx,
//!   timeouts and dropped connections with exponential backoff.
//! - [`GroqClient`] makes the one HTTP call and measures its wall-clock time.
//! - [`MockClient`] stands in for all of it when there is no key or network.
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
//! | API key in logs | key held as `SecretString`, exposed only to set the `Authorization` header |
//!
//! # Token counts
//! `tokens_out` is the provider's `completion_tokens`, which for reasoning
//! models (gpt-oss, qwen3) **includes hidden reasoning tokens**. They are
//! billed as output, so cost must use this number, not the visible answer.
#![warn(missing_docs)]

pub mod cache;
pub mod client;
pub mod error;
pub mod groq;
pub mod limiter;
pub mod mock;
pub mod types;
mod util;

pub use crate::cache::CachedClient;
pub use crate::client::LlmClient;
pub use crate::error::LlmError;
pub use crate::groq::{GROQ_BASE_URL, GroqClient, list_models};
pub use crate::limiter::RateLimited;
pub use crate::mock::MockClient;
pub use crate::types::{ChatRequest, ChatResponse, Message};
