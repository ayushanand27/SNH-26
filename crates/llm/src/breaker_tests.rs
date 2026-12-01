use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use pretty_assertions::assert_eq;

use super::*;
use crate::mock::MockClient;
use crate::types::Message;

const COOL: Duration = Duration::from_millis(40);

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

/// A mock that fails with 503 while `failing` is true, and counts calls.
fn switchable() -> (MockClient, Arc<AtomicBool>, Arc<AtomicU32>) {
    let failing = Arc::new(AtomicBool::new(true));
    let calls = Arc::new(AtomicU32::new(0));
    let (f, c) = (Arc::clone(&failing), Arc::clone(&calls));
    let mock = MockClient::from_fn(move |_| {
        c.fetch_add(1, Ordering::SeqCst);
        if f.load(Ordering::SeqCst) {
            Err(LlmError::Http {
                status: 503,
                body: String::new(),
                retry_after: None,
            })
        } else {
            Ok(ok())
        }
    });
    (mock, failing, calls)
}

fn breaker(inner: MockClient) -> CircuitBreaker<MockClient> {
    CircuitBreaker::new(inner)
        .with_failure_threshold(3)
        .with_cooldown(COOL)
}

#[test]
fn defaults_match_the_documented_values() {
    let b = CircuitBreaker::new(MockClient::farmer_demo());
    assert_eq!(b.failure_threshold(), FAILURE_THRESHOLD);
    assert_eq!(b.cooldown(), COOLDOWN);
    assert_eq!(FAILURE_THRESHOLD, 5);
    assert_eq!(COOLDOWN, Duration::from_secs(30));
}

#[test]
fn threshold_of_zero_is_raised_to_one() {
    let b = CircuitBreaker::new(MockClient::farmer_demo()).with_failure_threshold(0);
    assert_eq!(b.failure_threshold(), 1);
}

#[tokio::test]
async fn opens_after_threshold_consecutive_failures_and_fails_fast() {
    let (mock, _failing, calls) = switchable();
    let b = breaker(mock);
    for _ in 0..3 {
        let e = b.chat(&req("m")).await.unwrap_err();
        assert!(matches!(e, LlmError::Http { status: 503, .. }), "{e:?}");
    }
    assert_eq!(b.state("m"), CircuitState::Open);
    let e = b.chat(&req("m")).await.unwrap_err();
    match e {
        LlmError::CircuitOpen { model, retry_in } => {
            assert_eq!(model, "m");
            assert!(retry_in <= COOL, "{retry_in:?}");
        }
        other => panic!("expected CircuitOpen, got {other:?}"),
    }
    // The fast failure never reached the inner client.
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_success_resets_the_failure_count() {
    let (mock, failing, _calls) = switchable();
    let b = breaker(mock);
    for _ in 0..2 {
        b.chat(&req("m")).await.unwrap_err();
    }
    failing.store(false, Ordering::SeqCst);
    b.chat(&req("m")).await.unwrap();
    failing.store(true, Ordering::SeqCst);
    for _ in 0..2 {
        b.chat(&req("m")).await.unwrap_err();
    }
    assert_eq!(b.state("m"), CircuitState::Closed);
}

#[tokio::test]
async fn non_tripping_errors_do_not_count() {
    let calls = Arc::new(AtomicU32::new(0));
    let c = Arc::clone(&calls);
    let mock = MockClient::from_fn(move |_| {
        c.fetch_add(1, Ordering::SeqCst);
        Err(LlmError::Http {
            status: 400,
            body: String::new(),
            retry_after: None,
        })
    });
    let b = breaker(mock);
    for _ in 0..10 {
        b.chat(&req("m")).await.unwrap_err();
    }
    assert_eq!(b.state("m"), CircuitState::Closed);
    assert_eq!(calls.load(Ordering::SeqCst), 10);
}

#[tokio::test]
async fn half_open_success_closes_the_circuit() {
    let (mock, failing, calls) = switchable();
    let b = breaker(mock);
    for _ in 0..3 {
        b.chat(&req("m")).await.unwrap_err();
    }
    tokio::time::sleep(COOL + Duration::from_millis(10)).await;
    assert_eq!(b.state("m"), CircuitState::HalfOpen);
    failing.store(false, Ordering::SeqCst);
    b.chat(&req("m")).await.unwrap();
    assert_eq!(b.state("m"), CircuitState::Closed);
    b.chat(&req("m")).await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 5);
}

#[tokio::test]
async fn half_open_failure_reopens_for_a_full_cooldown() {
    let (mock, _failing, calls) = switchable();
    let b = breaker(mock);
    for _ in 0..3 {
        b.chat(&req("m")).await.unwrap_err();
    }
    tokio::time::sleep(COOL + Duration::from_millis(10)).await;
    let e = b.chat(&req("m")).await.unwrap_err();
    assert!(matches!(e, LlmError::Http { status: 503, .. }), "{e:?}");
    assert_eq!(b.state("m"), CircuitState::Open);
    let e = b.chat(&req("m")).await.unwrap_err();
    assert!(matches!(e, LlmError::CircuitOpen { .. }), "{e:?}");
    assert_eq!(calls.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn half_open_lets_only_one_trial_through_at_a_time() {
    let calls = Arc::new(AtomicU32::new(0));
    let c = Arc::clone(&calls);
    // Fails 3 times to open, then answers slowly so the trial stays in flight.
    let mock = MockClient::from_fn(move |_| {
        let n = c.fetch_add(1, Ordering::SeqCst);
        if n < 3 {
            Err(LlmError::Timeout)
        } else {
            Ok(ok())
        }
    });
    let b = Arc::new(breaker(mock));
    for _ in 0..3 {
        b.chat(&req("m")).await.unwrap_err();
    }
    tokio::time::sleep(COOL + Duration::from_millis(10)).await;
    // Take the trial slot by hand, then check that a second call is refused.
    assert!(matches!(b.admit("m"), Ok(Admission::Trial)));
    let e = b.chat(&req("m")).await.unwrap_err();
    assert!(matches!(e, LlmError::CircuitOpen { .. }), "{e:?}");
    b.record("m", Admission::Trial, Outcome::Success);
    assert_eq!(b.state("m"), CircuitState::Closed);
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_dropped_trial_frees_the_slot() {
    let (mock, failing, _calls) = switchable();
    let b = breaker(mock);
    for _ in 0..3 {
        b.chat(&req("m")).await.unwrap_err();
    }
    tokio::time::sleep(COOL + Duration::from_millis(10)).await;
    {
        let adm = b.admit("m").unwrap();
        assert_eq!(adm, Admission::Trial);
        let guard = TrialGuard::new(&b, "m", adm);
        // While the trial is in flight, others are refused.
        assert!(matches!(b.admit("m"), Err(LlmError::CircuitOpen { .. })));
        drop(guard);
    }
    failing.store(false, Ordering::SeqCst);
    // The next call gets the trial slot instead of a CircuitOpen.
    b.chat(&req("m")).await.unwrap();
    assert_eq!(b.state("m"), CircuitState::Closed);
}

#[tokio::test]
async fn models_have_separate_breakers() {
    let mock = MockClient::from_fn(|r| {
        if r.model == "bad" {
            Err(LlmError::Transport("reset".into()))
        } else {
            Ok(ok())
        }
    });
    let b = breaker(mock);
    for _ in 0..3 {
        b.chat(&req("bad")).await.unwrap_err();
    }
    assert_eq!(b.state("bad"), CircuitState::Open);
    assert_eq!(b.state("good"), CircuitState::Closed);
    b.chat(&req("good")).await.unwrap();
}

#[tokio::test]
async fn concurrent_failures_open_the_circuit_once() {
    let (mock, _failing, calls) = switchable();
    let b = Arc::new(breaker(mock));
    let mut tasks = Vec::new();
    for _ in 0..20 {
        let b = Arc::clone(&b);
        tasks.push(tokio::spawn(async move { b.chat(&req("m")).await }));
    }
    let mut open = 0;
    for t in tasks {
        if let Err(LlmError::CircuitOpen { .. }) = t.await.unwrap() {
            open += 1;
        }
    }
    assert_eq!(b.state("m"), CircuitState::Open);
    let reached = calls.load(Ordering::SeqCst);
    assert_eq!(reached + open, 20);
    assert!(reached >= 3, "{reached}");
}
