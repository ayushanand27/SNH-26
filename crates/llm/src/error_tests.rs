use std::time::Duration;

use pretty_assertions::assert_eq;

use super::*;

fn http(status: u16) -> LlmError {
    LlmError::Http {
        status,
        body: String::new(),
        retry_after: None,
    }
}

#[test]
fn rate_limit_and_server_errors_are_retryable() {
    for s in [408, 429, 498, 500, 502, 503, 504, 599] {
        assert!(http(s).is_retryable(), "status {s}");
    }
    assert!(LlmError::Timeout.is_retryable());
    assert!(LlmError::Transport("reset".into()).is_retryable());
}

#[test]
fn client_errors_and_decode_errors_are_not_retryable() {
    for s in [400, 401, 403, 404, 413, 422] {
        assert!(!http(s).is_retryable(), "status {s}");
    }
    assert!(!LlmError::Decode("x".into()).is_retryable());
    assert!(!LlmError::InvalidConfig("x".into()).is_retryable());
    let rl = LlmError::RateLimited {
        model: "m".into(),
        attempts: 4,
        retry_after: None,
    };
    assert!(!rl.is_retryable());
}

#[test]
fn retry_after_is_read_from_http_errors() {
    let e = LlmError::Http {
        status: 429,
        body: String::new(),
        retry_after: Some(Duration::from_secs(3)),
    };
    assert_eq!(e.retry_after(), Some(Duration::from_secs(3)));
    assert_eq!(LlmError::Timeout.retry_after(), None);
}

#[test]
fn rate_limited_message_names_model_and_wait() {
    let e = LlmError::RateLimited {
        model: "openai/gpt-oss-20b".into(),
        attempts: 4,
        retry_after: Some(Duration::from_secs(7)),
    };
    assert_eq!(
        e.to_string(),
        "Rate limited on openai/gpt-oss-20b after 4 attempt(s); server asked to wait 7 s"
    );
    assert_eq!(e.status(), Some(429));
}

#[test]
fn circuit_open_is_not_retryable_and_reports_its_wait() {
    let e = LlmError::CircuitOpen {
        model: "m".into(),
        retry_in: Duration::from_millis(1500),
    };
    assert!(!e.is_retryable());
    assert!(!e.trips_breaker());
    assert_eq!(e.retry_after(), Some(Duration::from_millis(1500)));
    assert_eq!(e.status(), None);
    assert_eq!(
        e.to_string(),
        "Circuit open for m; next trial call in 1500 ms"
    );
}

#[test]
fn breaker_counts_retryable_errors_and_spent_rate_limits_only() {
    assert!(http(503).trips_breaker());
    assert!(LlmError::Timeout.trips_breaker());
    let rl = LlmError::RateLimited {
        model: "m".into(),
        attempts: 4,
        retry_after: None,
    };
    assert!(rl.trips_breaker());
    assert!(!http(400).trips_breaker());
    assert!(!LlmError::Decode("x".into()).trips_breaker());
    assert!(!LlmError::InvalidConfig("x".into()).trips_breaker());
}
