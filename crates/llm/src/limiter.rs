//! Per-model pacing and retries with exponential backoff.
//!
//! # Pacing
//! Groq's free tier allows a fixed number of requests per minute per model.
//! Instead of firing calls and eating 429s, we space them evenly:
//!
//! ```text
//! gap_ms = 60_000 / requests_per_min
//! ```
//!
//! Worked example: 30 requests/min → 60,000 / 30 = **2,000 ms**, so one call
//! every 2 s. Ten calls queued at once start at 0 s, 2 s, 4 s, … 18 s.
//!
//! Each caller *reserves* the next free slot under a short lock (no `.await`
//! while holding it), pushes the slot one gap forward for the next caller,
//! then sleeps until its own slot outside the lock. So concurrent tasks are
//! spaced correctly and never block each other while waiting.
//!
//! # Retries
//! A call that fails with a retryable error ([`LlmError::is_retryable`]) is
//! sent again, up to 4 attempts in total. The wait before attempt `n + 1` is
//!
//! ```text
//! backoff(n) = base × 2^(n − 1) × jitter,  jitter in [0.9, 1.1)
//! wait       = max(backoff(n), Retry-After)
//! ```
//!
//! With base 1 s the waits are about **1 s, 2 s, 4 s** (7 s in the worst
//! case before giving up). Jitter spreads retries from parallel tasks so they
//! don't all hit the server in the same millisecond. It comes from a hash of
//! the request and attempt number, so it needs no random-number crate and a
//! re-run waits the same.
//!
//! If the server asks for a wait longer than [`MAX_RETRY_AFTER`], the daily
//! cap is usually spent; we stop at once with [`LlmError::RateLimited`]
//! rather than freeze the run for an hour.

use std::collections::HashMap;
use std::time::Duration;

use tokio::sync::Mutex;
use tokio::time::Instant;

use crate::client::LlmClient;
use crate::error::LlmError;
use crate::types::{ChatRequest, ChatResponse};
use crate::util::{stable_hash, unit_interval};

/// Attempts per call, the first one included.
pub const DEFAULT_MAX_ATTEMPTS: u32 = 4;

/// Backoff before the second attempt; it doubles each time after.
pub const DEFAULT_BACKOFF_BASE: Duration = Duration::from_secs(1);

/// A `Retry-After` longer than this ends the call instead of waiting.
pub const MAX_RETRY_AFTER: Duration = Duration::from_secs(120);

/// Wraps a client with per-model pacing and retries.
#[derive(Debug)]
pub struct RateLimited<C> {
    inner: C,
    gaps: HashMap<String, Duration>,
    next_slot: Mutex<HashMap<String, Instant>>,
    max_attempts: u32,
    backoff_base: Duration,
}

impl<C> RateLimited<C> {
    /// Pace each model to `rpm_by_model[model]` requests per minute.
    ///
    /// A model that is missing from the map, or has 0, is not paced (its
    /// calls are still retried). Uses 4 attempts and a 1 s backoff base.
    pub fn new(inner: C, rpm_by_model: HashMap<String, u32>) -> Self {
        let gaps = rpm_by_model
            .into_iter()
            .filter(|(_, rpm)| *rpm > 0)
            .map(|(model, rpm)| (model, min_gap(rpm)))
            .collect();
        Self {
            inner,
            gaps,
            next_slot: Mutex::new(HashMap::new()),
            max_attempts: DEFAULT_MAX_ATTEMPTS,
            backoff_base: DEFAULT_BACKOFF_BASE,
        }
    }

    /// The same limiter with another backoff base (tests use a few ms).
    #[must_use]
    pub fn with_backoff(mut self, base: Duration) -> Self {
        self.backoff_base = base;
        self
    }

    /// The same limiter with another attempt count (at least 1).
    #[must_use]
    pub fn with_max_attempts(mut self, attempts: u32) -> Self {
        self.max_attempts = attempts.max(1);
        self
    }

    /// The wrapped client.
    pub fn inner(&self) -> &C {
        &self.inner
    }

    /// The minimum gap between two calls to `model`, if it is paced.
    pub fn gap_for(&self, model: &str) -> Option<Duration> {
        self.gaps.get(model).copied()
    }

    /// Wait until `model` may be called again, reserving that slot.
    async fn wait_turn(&self, model: &str) {
        let Some(gap) = self.gap_for(model) else {
            return;
        };
        let my_slot = {
            let mut slots = self.next_slot.lock().await;
            let now = Instant::now();
            let slot = slots
                .get(model)
                .copied()
                .filter(|t| *t > now)
                .unwrap_or(now);
            slots.insert(model.to_string(), slot + gap);
            slot
        };
        tokio::time::sleep_until(my_slot).await;
    }
}

/// `60_000 ms / rpm`: 30 rpm → 2,000 ms.
///
/// # Examples
/// ```
/// use std::time::Duration;
/// use kisanroute_llm::limiter::min_gap;
/// assert_eq!(min_gap(30), Duration::from_millis(2_000));
/// ```
pub fn min_gap(rpm: u32) -> Duration {
    Duration::from_millis(60_000 / u64::from(rpm.max(1)))
}

/// The wait before attempt `attempt + 1`, after `attempt` failures.
///
/// `base × 2^(attempt − 1) × jitter`, where `jitter` is in `[0.9, 1.1)` and
/// comes from a hash of `salt` and `attempt`. `attempt` 0 is treated as 1.
///
/// Worked example, base 1 s, attempt 3: 1 s × 2² = 4 s, times a jitter of
/// e.g. 1.03 → **4.12 s**.
pub fn backoff_delay(base: Duration, attempt: u32, salt: &str) -> Duration {
    let exp = attempt.max(1).saturating_sub(1).min(16);
    let raw = base.saturating_mul(1u32 << exp);
    let jitter = 0.9 + 0.2 * unit_interval(stable_hash(&[salt, &attempt.to_string()]));
    raw.mul_f64(jitter)
}

impl<C: LlmClient> LlmClient for RateLimited<C> {
    /// Pace, call, and retry retryable failures.
    ///
    /// # Errors
    /// - [`LlmError::RateLimited`] if the last attempt got a 429, or the
    ///   server asked for a wait over [`MAX_RETRY_AFTER`].
    /// - Otherwise the last error from the inner client: a non-retryable one
    ///   at once, a retryable one after every attempt failed.
    async fn chat(&self, req: &ChatRequest) -> Result<ChatResponse, LlmError> {
        let salt = req.cache_key();
        let mut attempt = 1;
        loop {
            self.wait_turn(&req.model).await;
            let err = match self.inner.chat(req).await {
                Ok(resp) => return Ok(resp),
                Err(e) => e,
            };
            let told_to_wait = err.retry_after();
            let too_long = told_to_wait.is_some_and(|d| d > MAX_RETRY_AFTER);
            if !err.is_retryable() || attempt >= self.max_attempts || too_long {
                return Err(give_up(err, &req.model, attempt));
            }
            let delay = backoff_delay(self.backoff_base, attempt, &salt)
                .max(told_to_wait.unwrap_or(Duration::ZERO));
            tracing::warn!(
                model = %req.model,
                attempt,
                delay_ms = delay.as_millis() as u64,
                error = %err,
                "model call failed, retrying"
            );
            tokio::time::sleep(delay).await;
            attempt += 1;
        }
    }
}

/// Turn the last error into what the caller sees: a 429 becomes
/// [`LlmError::RateLimited`], anything else is passed through.
fn give_up(err: LlmError, model: &str, attempts: u32) -> LlmError {
    match err {
        LlmError::Http {
            status: 429,
            retry_after,
            ..
        } => LlmError::RateLimited {
            model: model.to_string(),
            attempts,
            retry_after,
        },
        other => other,
    }
}

#[cfg(test)]
#[path = "limiter_tests.rs"]
mod tests;
