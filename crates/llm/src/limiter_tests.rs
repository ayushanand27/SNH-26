use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use pretty_assertions::assert_eq;

use super::*;
use crate::mock::MockClient;
use crate::types::Message;

fn req(model: &str) -> ChatRequest {
    ChatRequest::new(model, vec![Message::user("q")], 16, 0.0)
}

fn ok() -> ChatResponse {
    ChatResponse {
        content: "ok".into(),
        tokens_in: 1,
        tokens_out: 1,
        ms: 0.0,
        tokens_reasoning: None,
        cached: false,
    }
}

fn http(status: u16, retry_after: Option<Duration>) -> LlmError {
    LlmError::Http {
        status,
        body: String::new(),
        retry_after,
    }
}

/// A client that returns `errors[i]` on call `i`, then succeeds.
fn scripted(errors: Vec<LlmError>) -> (MockClient, Arc<AtomicU32>) {
    let calls = Arc::new(AtomicU32::new(0));
    let c = Arc::clone(&calls);
    let mock = MockClient::from_fn(move |_| {
        let i = c.fetch_add(1, Ordering::SeqCst) as usize;
        match errors.get(i) {
            Some(e) => Err(e.clone()),
            None => Ok(ok()),
        }
    });
    (mock, calls)
}

#[test]
fn thirty_rpm_is_one_call_every_two_seconds() {
    assert_eq!(min_gap(30), Duration::from_millis(2000));
    assert_eq!(min_gap(60), Duration::from_millis(1000));
    assert_eq!(min_gap(600), Duration::from_millis(100));
}

#[test]
fn backoff_doubles_with_ten_percent_jitter() {
    let base = Duration::from_secs(1);
    for (attempt, centre) in [(1u32, 1.0f64), (2, 2.0), (3, 4.0)] {
        let d = backoff_delay(base, attempt, "salt").as_secs_f64();
        assert!(
            d >= centre * 0.9 && d < centre * 1.1,
            "attempt {attempt}: {d}"
        );
    }
}

#[test]
fn backoff_is_repeatable_for_the_same_salt() {
    let base = Duration::from_secs(1);
    assert_eq!(backoff_delay(base, 2, "a"), backoff_delay(base, 2, "a"));
}

#[test]
fn unlisted_and_zero_rpm_models_are_not_paced() {
    let rl = RateLimited::new(MockClient::new(|_| ok()), HashMap::from([("z".into(), 0)]));
    assert_eq!(rl.gap_for("z"), None);
    assert_eq!(rl.gap_for("other"), None);
}

#[tokio::test]
async fn sequential_calls_are_spaced_by_the_gap() {
    // 600 rpm → 100 ms gap; three calls need at least 200 ms.
    let rl = RateLimited::new(
        MockClient::new(|_| ok()),
        HashMap::from([("m".into(), 600)]),
    );
    let start = Instant::now();
    for _ in 0..3 {
        rl.chat(&req("m")).await.unwrap();
    }
    assert!(
        start.elapsed() >= Duration::from_millis(195),
        "{:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn concurrent_calls_are_spaced_by_the_gap() {
    let rl = RateLimited::new(
        MockClient::new(|_| ok()),
        HashMap::from([("m".into(), 600)]),
    );
    let start = Instant::now();
    let r = req("m");
    let (a, b, c) = tokio::join!(rl.chat(&r), rl.chat(&r), rl.chat(&r));
    a.unwrap();
    b.unwrap();
    c.unwrap();
    assert!(
        start.elapsed() >= Duration::from_millis(195),
        "{:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn different_models_do_not_wait_for_each_other() {
    // 1 rpm would mean a 60 s gap, but each model's first call goes at once.
    let rl = RateLimited::new(
        MockClient::new(|_| ok()),
        HashMap::from([("a".into(), 1), ("b".into(), 1)]),
    );
    let start = Instant::now();
    rl.chat(&req("a")).await.unwrap();
    rl.chat(&req("b")).await.unwrap();
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[tokio::test]
async fn server_errors_are_retried_until_success() {
    let (mock, calls) = scripted(vec![http(500, None), http(503, None)]);
    let rl = RateLimited::new(mock, HashMap::new()).with_backoff(Duration::from_millis(2));
    assert_eq!(rl.chat(&req("m")).await.unwrap(), ok());
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn bad_requests_are_not_retried() {
    let (mock, calls) = scripted(vec![http(400, None)]);
    let rl = RateLimited::new(mock, HashMap::new()).with_backoff(Duration::from_millis(2));
    let err = rl.chat(&req("m")).await.unwrap_err();
    assert!(matches!(err, LlmError::Http { status: 400, .. }));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn four_429s_become_rate_limited() {
    let (mock, calls) = scripted(vec![http(429, None); 4]);
    let rl = RateLimited::new(mock, HashMap::new()).with_backoff(Duration::from_millis(2));
    let err = rl.chat(&req("m")).await.unwrap_err();
    assert!(
        matches!(err, LlmError::RateLimited { attempts: 4, ref model, .. } if model == "m"),
        "{err:?}"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn a_very_long_retry_after_stops_at_once() {
    let (mock, calls) = scripted(vec![http(429, Some(Duration::from_secs(3600)))]);
    let rl = RateLimited::new(mock, HashMap::new()).with_backoff(Duration::from_millis(2));
    let start = Instant::now();
    let err = rl.chat(&req("m")).await.unwrap_err();
    assert!(matches!(err, LlmError::RateLimited { attempts: 1, .. }));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[tokio::test]
async fn timeouts_are_retried() {
    let (mock, calls) = scripted(vec![LlmError::Timeout, LlmError::Transport("reset".into())]);
    let rl = RateLimited::new(mock, HashMap::new()).with_backoff(Duration::from_millis(2));
    rl.chat(&req("m")).await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn one_attempt_means_no_retry() {
    let (mock, calls) = scripted(vec![http(500, None)]);
    let rl = RateLimited::new(mock, HashMap::new()).with_max_attempts(1);
    assert!(rl.chat(&req("m")).await.is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
