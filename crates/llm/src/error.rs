//! Errors a model call can end in, and which ones are worth retrying.

use std::time::Duration;

/// Why a model call failed.
///
/// Display strings never contain the API key: reqwest does not print request
/// headers, and we never format the key ourselves.
#[derive(Debug, Clone, thiserror::Error)]
pub enum LlmError {
    /// The server answered with a non-2xx status.
    #[error("HTTP {status}: {body}")]
    Http {
        /// HTTP status code, e.g. 429 or 503.
        status: u16,
        /// Response body, cut to 2,000 bytes. Groq puts the reason here.
        body: String,
        /// The `Retry-After` header in seconds, if the server sent one.
        retry_after: Option<Duration>,
    },
    /// The connection or the whole request took longer than its timeout.
    #[error("Request timed out")]
    Timeout,
    /// The request never got a response: DNS, TLS, refused or reset connection.
    #[error("Network error: {0}")]
    Transport(String),
    /// The response arrived but was not the JSON we expected.
    #[error("Could not read the response: {0}")]
    Decode(String),
    /// Still rate-limited after every retry, or told to wait too long to be
    /// worth waiting (usually the daily request or token cap is spent).
    #[error("Rate limited on {model} after {attempts} attempt(s){}", fmt_wait(*.retry_after))]
    RateLimited {
        /// Model that refused the call.
        model: String,
        /// How many attempts were made.
        attempts: u32,
        /// The server's last `Retry-After`, if any.
        retry_after: Option<Duration>,
    },
    /// A setting makes the client unusable, such as a base URL without `http`.
    #[error("Invalid client setting: {0}")]
    InvalidConfig(String),
    /// The circuit breaker for this model is open: recent calls kept failing,
    /// so this one was refused without touching the network.
    #[error("Circuit open for {model}; next trial call in {} ms", .retry_in.as_millis())]
    CircuitOpen {
        /// Model whose breaker is open.
        model: String,
        /// Time left until the breaker lets one trial call through.
        retry_in: Duration,
    },
}

fn fmt_wait(d: Option<Duration>) -> String {
    match d {
        Some(d) => format!("; server asked to wait {} s", d.as_secs()),
        None => String::new(),
    }
}

impl LlmError {
    /// True if the same request might succeed if sent again later.
    ///
    /// Retried: HTTP 408 (request timeout), 429 (rate limit), 498 (Groq's
    /// "flex tier capacity exceeded"), every 5xx, [`LlmError::Timeout`] and
    /// [`LlmError::Transport`]. Not retried: other 4xx (a bad request stays
    /// bad), [`LlmError::Decode`], [`LlmError::RateLimited`] (retries are
    /// already spent), [`LlmError::InvalidConfig`] and
    /// [`LlmError::CircuitOpen`] (the breaker decides when to try again).
    pub fn is_retryable(&self) -> bool {
        match self {
            Self::Http { status, .. } => matches!(status, 408 | 429 | 498 | 500..=599),
            Self::Timeout | Self::Transport(_) => true,
            Self::Decode(_)
            | Self::RateLimited { .. }
            | Self::InvalidConfig(_)
            | Self::CircuitOpen { .. } => false,
        }
    }

    /// True if this failure counts toward opening a circuit breaker.
    ///
    /// Every retryable error counts, and so does [`LlmError::RateLimited`]:
    /// the breaker sits outside the retry layer, so by the time an error
    /// reaches it a 429 has already been turned into `RateLimited`. Bad
    /// requests, decode errors, config errors and an open circuit itself do
    /// not count: the provider answered, or was never called.
    pub fn trips_breaker(&self) -> bool {
        self.is_retryable() || matches!(self, Self::RateLimited { .. })
    }

    /// How long the server asked us to wait, if it said.
    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            Self::Http { retry_after, .. } | Self::RateLimited { retry_after, .. } => *retry_after,
            Self::CircuitOpen { retry_in, .. } => Some(*retry_in),
            Self::Timeout | Self::Transport(_) | Self::Decode(_) | Self::InvalidConfig(_) => None,
        }
    }

    /// The HTTP status, if this error came from one.
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Http { status, .. } => Some(*status),
            Self::RateLimited { .. } => Some(429),
            Self::Timeout
            | Self::Transport(_)
            | Self::Decode(_)
            | Self::InvalidConfig(_)
            | Self::CircuitOpen { .. } => None,
        }
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;
