//! A per-model circuit breaker: stop calling a model that keeps failing.
//!
//! # Why
//! When a provider is down, every call still waits for its timeout and its
//! retries (up to ~7 s each in [`crate::RateLimited`]). With many users that
//! piles up threads of work that are all going to fail. The breaker notices
//! the run of failures and refuses calls at once for a while, so the router
//! can escalate or fall back immediately instead of waiting.
//!
//! # State machine (one per model)
//! ```text
//!            success: reset count
//!              ┌──────┐
//!              │      ▼
//!          ┌────────────┐  N consecutive failures   ┌────────────┐
//!   ──────▶│   Closed   │──────────────────────────▶│    Open    │
//!          └────────────┘                           └────────────┘
//!                ▲                                    │      ▲
//!                │ trial succeeds       cooldown over │      │ trial fails
//!                │                                    ▼      │
//!                │                              ┌────────────┐
//!                └──────────────────────────────│  HalfOpen  │
//!                                               └────────────┘
//! ```
//!
//! - **Closed**: calls go through. Each failure that
//!   [`LlmError::trips_breaker`] adds 1 to a counter; a success, or an error
//!   that does not trip (a 400, a decode error), sets it back to 0. When the
//!   counter reaches [`FAILURE_THRESHOLD`] (5), the breaker opens.
//! - **Open**: every call fails at once with [`LlmError::CircuitOpen`], no
//!   network, for [`COOLDOWN`] (30 s).
//! - **HalfOpen**: after the cooldown, exactly one *trial* call is let
//!   through; other calls still fail fast while it runs. Trial succeeds →
//!   Closed. Trial fails → Open for another full cooldown. If the trial's
//!   future is dropped before it finishes, the slot is freed so the next
//!   call becomes the trial.
//!
//! Worked example, defaults: 5 calls in a row time out → open at time t.
//! Calls between t and t + 30 s fail in microseconds. The first call after
//! t + 30 s is the trial.
//!
//! # Locking
//! State lives in a `std::sync::Mutex<HashMap<model, state>>`. The lock is
//! held only to read or change the state (no `.await` inside), then
//! dropped before the inner call is awaited.
//!
//! # Where it sits
//! Outside [`crate::RateLimited`], so one breaker "call" is a whole retry
//! sequence: 5 failures means 5 calls that each used up all their retries.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::time::Instant;

use crate::client::LlmClient;
use crate::error::LlmError;
use crate::types::{ChatRequest, ChatResponse};

/// Consecutive tripping failures that open the breaker.
pub const FAILURE_THRESHOLD: u32 = 5;

/// How long an open breaker refuses calls before it lets one trial through.
pub const COOLDOWN: Duration = Duration::from_secs(30);

/// What a breaker for one model is doing now, for logs, health pages and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircuitState {
    /// Calls go through.
    Closed,
    /// Calls fail fast until the cooldown ends.
    Open,
    /// The cooldown is over: the next call (or the one in flight) is the trial.
    HalfOpen,
}

/// The stored state of one model's breaker.
#[derive(Debug, Clone, Copy)]
enum BreakerState {
    Closed { failures: u32 },
    Open { until: Instant },
    HalfOpen { trial_in_flight: bool },
}

/// How a call was let through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Admission {
    /// An ordinary call while closed.
    Normal,
    /// The single trial call while half-open.
    Trial,
}

/// How a call ended, as far as the breaker cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The provider answered (with an answer, or with an error that does not trip).
    Success,
    /// An error that [`LlmError::trips_breaker`].
    Failure,
}

/// Wraps a client with one circuit breaker per model.
#[derive(Debug)]
pub struct CircuitBreaker<C> {
    inner: C,
    states: Mutex<HashMap<String, BreakerState>>,
    failure_threshold: u32,
    cooldown: Duration,
}

impl<C> CircuitBreaker<C> {
    /// A breaker with [`FAILURE_THRESHOLD`] and [`COOLDOWN`].
    pub fn new(inner: C) -> Self {
        Self {
            inner,
            states: Mutex::new(HashMap::new()),
            failure_threshold: FAILURE_THRESHOLD,
            cooldown: COOLDOWN,
        }
    }

    /// The same breaker, opening after `n` failures (at least 1).
    #[must_use]
    pub fn with_failure_threshold(mut self, n: u32) -> Self {
        self.failure_threshold = n.max(1);
        self
    }

    /// The same breaker with another cooldown (tests use a few ms).
    #[must_use]
    pub fn with_cooldown(mut self, cooldown: Duration) -> Self {
        self.cooldown = cooldown;
        self
    }

    /// Consecutive failures that open the breaker.
    pub fn failure_threshold(&self) -> u32 {
        self.failure_threshold
    }

    /// How long the breaker stays open.
    pub fn cooldown(&self) -> Duration {
        self.cooldown
    }

    /// The wrapped client.
    pub fn inner(&self) -> &C {
        &self.inner
    }

    /// The breaker state for `model` right now. A model never called is Closed;
    /// an Open breaker whose cooldown is over reads as HalfOpen.
    pub fn state(&self, model: &str) -> CircuitState {
        let states = self.lock();
        match states.get(model) {
            None | Some(BreakerState::Closed { .. }) => CircuitState::Closed,
            Some(BreakerState::Open { until }) if Instant::now() < *until => CircuitState::Open,
            Some(BreakerState::Open { .. } | BreakerState::HalfOpen { .. }) => {
                CircuitState::HalfOpen
            }
        }
    }

    /// The state map. A poisoned lock still holds a valid map (every update
    /// is one assignment), so we keep using it rather than panic.
    fn lock(&self) -> MutexGuard<'_, HashMap<String, BreakerState>> {
        self.states.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Decide whether a call to `model` may go through, and claim the trial
    /// slot if this is the half-open trial. The lock is released on return.
    pub(crate) fn admit(&self, model: &str) -> Result<Admission, LlmError> {
        let now = Instant::now();
        let mut states = self.lock();
        let state = states
            .entry(model.to_string())
            .or_insert(BreakerState::Closed { failures: 0 });
        match *state {
            BreakerState::Closed { .. } => Ok(Admission::Normal),
            BreakerState::Open { until } if now < until => Err(LlmError::CircuitOpen {
                model: model.to_string(),
                retry_in: until - now,
            }),
            BreakerState::Open { .. }
            | BreakerState::HalfOpen {
                trial_in_flight: false,
            } => {
                *state = BreakerState::HalfOpen {
                    trial_in_flight: true,
                };
                Ok(Admission::Trial)
            }
            BreakerState::HalfOpen {
                trial_in_flight: true,
            } => Err(LlmError::CircuitOpen {
                model: model.to_string(),
                retry_in: Duration::ZERO,
            }),
        }
    }

    /// Update `model`'s state after a call that `admit` let through.
    pub(crate) fn record(&self, model: &str, admission: Admission, outcome: Outcome) {
        let now = Instant::now();
        let mut states = self.lock();
        let state = states
            .entry(model.to_string())
            .or_insert(BreakerState::Closed { failures: 0 });
        let next = match (admission, *state, outcome) {
            (Admission::Trial, _, Outcome::Success) => BreakerState::Closed { failures: 0 },
            (Admission::Trial, _, Outcome::Failure) => BreakerState::Open {
                until: now + self.cooldown,
            },
            (Admission::Normal, BreakerState::Closed { .. }, Outcome::Success) => {
                BreakerState::Closed { failures: 0 }
            }
            (Admission::Normal, BreakerState::Closed { failures }, Outcome::Failure) => {
                let failures = failures.saturating_add(1);
                if failures >= self.failure_threshold {
                    tracing::warn!(
                        model,
                        failures,
                        cooldown_ms = self.cooldown.as_millis() as u64,
                        "circuit opened"
                    );
                    BreakerState::Open {
                        until: now + self.cooldown,
                    }
                } else {
                    BreakerState::Closed { failures }
                }
            }
            // A normal call that finishes after the breaker already opened
            // (it was in flight when others failed) changes nothing.
            (Admission::Normal, other, _) => other,
        };
        *state = next;
    }

    /// Free the trial slot of a trial that never finished (its future was dropped).
    fn abandon_trial(&self, model: &str) {
        let mut states = self.lock();
        if let Some(state @ BreakerState::HalfOpen { .. }) = states.get_mut(model) {
            *state = BreakerState::HalfOpen {
                trial_in_flight: false,
            };
        }
    }
}

/// Frees a half-open trial slot if the call is cancelled before it records
/// an outcome, so a dropped future can't leave the breaker stuck half-open.
pub(crate) struct TrialGuard<'a, C> {
    breaker: &'a CircuitBreaker<C>,
    model: &'a str,
    armed: bool,
}

impl<'a, C> TrialGuard<'a, C> {
    /// A guard for a call let through with `admission`; only trials are armed.
    pub(crate) fn new(
        breaker: &'a CircuitBreaker<C>,
        model: &'a str,
        admission: Admission,
    ) -> Self {
        Self {
            breaker,
            model,
            armed: admission == Admission::Trial,
        }
    }

    /// The call finished and its outcome is recorded: nothing to undo.
    fn disarm(mut self) {
        self.armed = false;
    }
}

impl<C> Drop for TrialGuard<'_, C> {
    fn drop(&mut self) {
        if self.armed {
            self.breaker.abandon_trial(self.model);
        }
    }
}

impl<C: LlmClient> LlmClient for CircuitBreaker<C> {
    /// Fail fast if `req.model`'s breaker is open, else call through and
    /// record the outcome.
    ///
    /// # Errors
    /// [`LlmError::CircuitOpen`] while open (or while another trial runs),
    /// otherwise whatever the inner client returns.
    async fn chat(&self, req: &ChatRequest) -> Result<ChatResponse, LlmError> {
        let admission = self.admit(&req.model)?;
        let guard = TrialGuard::new(self, &req.model, admission);
        let result = self.inner.chat(req).await;
        let outcome = match &result {
            Err(e) if e.trips_breaker() => Outcome::Failure,
            Ok(_) | Err(_) => Outcome::Success,
        };
        self.record(&req.model, admission, outcome);
        guard.disarm();
        result
    }
}

#[cfg(test)]
#[path = "breaker_tests.rs"]
mod tests;
