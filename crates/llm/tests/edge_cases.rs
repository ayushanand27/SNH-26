//! Edge cases for the model clients (AGENTS.md rule 5): concurrent access to
//! the cache and the limiter, timeouts, dropped connections, huge and garbled
//! bodies, and 429s without `Retry-After`.
//!
//! Public API only. A test that shows a real bug is `#[ignore = "BUG: ..."]`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a panic in a test helper is the failure message we want"
)]

use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use kisanroute_llm::{
    CachedClient, ChatRequest, ChatResponse, GroqClient, LlmClient, LlmError, Message, MockClient,
    RateLimited,
};
use pretty_assertions::assert_eq;
use secrecy::SecretString;
use serde_json::json;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

fn req(text: &str) -> ChatRequest {
    ChatRequest::new("test/model-20b", vec![Message::user(text)], 64, 0.0).with_seed(1)
}

fn resp(content: &str, ms: f64) -> ChatResponse {
    ChatResponse {
        content: content.to_string(),
        tokens_in: 10,
        tokens_out: 20,
        ms,
        tokens_reasoning: None,
        cached: false,
    }
}

fn groq(uri: &str) -> GroqClient {
    GroqClient::with_base_url(SecretString::from("test-key"), uri.to_string()).unwrap()
}

fn ok_body(content: &str) -> serde_json::Value {
    json!({
        "choices": [{"index": 0, "message": {"role": "assistant", "content": content}}],
        "usage": {"prompt_tokens": 5, "completion_tokens": 7}
    })
}

/// Every file in `dir` that is not a finished cache entry.
fn stray_files(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.ends_with(".json") || n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default()
}

// --- CachedClient under concurrent access ------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cached_client_same_request_from_10_tasks_is_consistent() {
    let dir = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicU32::new(0));
    let c = Arc::clone(&calls);
    // 30 ms real sleep so all ten tasks miss the cache together and race the write.
    let mock = MockClient::new(move |r| {
        c.fetch_add(1, Ordering::SeqCst);
        resp(&format!("answer to {}", r.last_user_text()), 30.0)
    })
    .with_sleep(true);
    let client = Arc::new(CachedClient::new(mock, dir.path().to_path_buf()));

    let handles: Vec<_> = (0..10)
        .map(|_| {
            let client = Arc::clone(&client);
            tokio::spawn(async move { client.chat(&req("same question")).await })
        })
        .collect();
    for h in handles {
        let r = h.await.unwrap().unwrap();
        assert_eq!(r.content, "answer to same question");
        assert_eq!((r.tokens_in, r.tokens_out), (10, 20));
    }
    let n = calls.load(Ordering::SeqCst);
    assert!((1..=10).contains(&n), "inner called {n} times");

    // Exactly one finished file, valid JSON, no temp files left behind.
    let path = client.path_for(&req("same question"));
    let text = std::fs::read_to_string(&path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["response"]["content"], "answer to same question");
    assert!(
        stray_files(dir.path()).is_empty(),
        "{:?}",
        stray_files(dir.path())
    );

    // And the next call is a hit that skips the inner client.
    let before = calls.load(Ordering::SeqCst);
    let hit = client.chat(&req("same question")).await.unwrap();
    assert!(hit.cached);
    assert_eq!(calls.load(Ordering::SeqCst), before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cached_client_join_of_10_futures_on_one_task() {
    let dir = tempfile::tempdir().unwrap();
    let client = CachedClient::new(
        MockClient::new(|r| resp(r.last_user_text(), 1.0)),
        dir.path().to_path_buf(),
    );
    let r = req("join me");
    let results = futures_join10(&client, &r).await;
    for x in results {
        assert_eq!(x.unwrap().content, "join me");
    }
    assert!(client.path_for(&r).exists());
}

async fn futures_join10<C: LlmClient>(
    c: &C,
    r: &ChatRequest,
) -> [Result<ChatResponse, LlmError>; 10] {
    let (a, b, cc, d, e) = tokio::join!(c.chat(r), c.chat(r), c.chat(r), c.chat(r), c.chat(r));
    let (f, g, h, i, j) = tokio::join!(c.chat(r), c.chat(r), c.chat(r), c.chat(r), c.chat(r));
    [a, b, cc, d, e, f, g, h, i, j]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cached_client_many_distinct_requests_in_parallel() {
    let dir = tempfile::tempdir().unwrap();
    let client = Arc::new(CachedClient::new(
        MockClient::new(|r| resp(r.last_user_text(), 1.0)),
        dir.path().to_path_buf(),
    ));
    let handles: Vec<_> = (0..64)
        .map(|i| {
            let client = Arc::clone(&client);
            tokio::spawn(async move { client.chat(&req(&format!("q{i}"))).await })
        })
        .collect();
    for (i, h) in handles.into_iter().enumerate() {
        assert_eq!(h.await.unwrap().unwrap().content, format!("q{i}"));
    }
    let files = std::fs::read_dir(dir.path()).unwrap().count();
    assert_eq!(files, 64);
}

#[tokio::test]
async fn cached_client_inner_error_is_not_cached() {
    let dir = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicU32::new(0));
    let c = Arc::clone(&calls);
    let client = CachedClient::new(
        MockClient::from_fn(move |_| {
            c.fetch_add(1, Ordering::SeqCst);
            Err(LlmError::Timeout)
        }),
        dir.path().to_path_buf(),
    );
    assert!(matches!(
        client.chat(&req("x")).await,
        Err(LlmError::Timeout)
    ));
    assert!(matches!(
        client.chat(&req("x")).await,
        Err(LlmError::Timeout)
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(!client.path_for(&req("x")).exists());
}

#[tokio::test]
async fn cached_client_garbage_cache_file_is_a_miss() {
    let dir = tempfile::tempdir().unwrap();
    let client = CachedClient::new(
        MockClient::new(|_| resp("fresh", 1.0)),
        dir.path().to_path_buf(),
    );
    let r = req("corrupt me");
    for junk in [&b""[..], b"{", b"\xff\xfe\x00garbage", b"{\"response\": 7}"] {
        std::fs::write(client.path_for(&r), junk).unwrap();
        let got = client.chat(&r).await.unwrap();
        assert_eq!(got.content, "fresh");
        assert!(!got.cached);
    }
}

#[tokio::test]
async fn cached_client_unwritable_dir_still_returns_the_answer() {
    let dir = tempfile::tempdir().unwrap();
    // A file where the cache folder should be: create_dir_all and write fail.
    let blocker = dir.path().join("cache");
    std::fs::write(&blocker, "not a dir").unwrap();
    let client = CachedClient::new(MockClient::new(|_| resp("paid for", 1.0)), blocker);
    let got = client.chat(&req("q")).await.unwrap();
    assert_eq!(got.content, "paid for");
}

#[tokio::test]
async fn cached_client_huge_answer_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let big = "धान 🌾 ".repeat(200_000);
    let b = big.clone();
    let client = CachedClient::new(
        MockClient::new(move |_| resp(&b, 1.0)),
        dir.path().to_path_buf(),
    );
    let first = client.chat(&req("big")).await.unwrap();
    let second = client.chat(&req("big")).await.unwrap();
    assert!(second.cached);
    assert_eq!(first.content.len(), big.len());
    assert!(second.content == big);
}

// --- RateLimited under concurrent access -------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rate_limited_paces_many_concurrent_tasks() {
    // 1,200 rpm → one call every 50 ms per model.
    let gap = Duration::from_millis(50);
    let stamps = Arc::new(Mutex::new(Vec::<Instant>::new()));
    let s = Arc::clone(&stamps);
    let mock = MockClient::new(move |r| {
        s.lock().unwrap().push(Instant::now());
        resp(r.last_user_text(), 1.0)
    });
    let limiter = Arc::new(RateLimited::new(
        mock,
        HashMap::from([("test/model-20b".to_string(), 1_200)]),
    ));
    assert_eq!(limiter.gap_for("test/model-20b"), Some(gap));

    let start = Instant::now();
    let handles: Vec<_> = (0..12)
        .map(|i| {
            let l = Arc::clone(&limiter);
            tokio::spawn(async move { l.chat(&req(&format!("q{i}"))).await })
        })
        .collect();
    for h in handles {
        h.await.unwrap().unwrap();
    }
    let elapsed = start.elapsed();

    let mut t = stamps.lock().unwrap().clone();
    t.sort();
    assert_eq!(t.len(), 12);
    // 12 calls need 11 gaps: at least 550 ms in all.
    assert!(
        elapsed >= gap * 11 - Duration::from_millis(5),
        "{elapsed:?}"
    );
    // No two calls closer than the gap. The limiter hands out slots exactly
    // `gap` apart; these stamps are taken when each task next runs, so a task
    // woken late after its slot makes the following gap look short. Windows
    // timers wake up to ~15 ms late, hence 15 ms of slack.
    for w in t.windows(2) {
        let d = w[1] - w[0];
        assert!(d + Duration::from_millis(15) >= gap, "calls {d:?} apart");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rate_limited_models_are_paced_independently() {
    let limiter = Arc::new(RateLimited::new(
        MockClient::new(|r| resp(r.last_user_text(), 1.0)),
        HashMap::from([("slow".to_string(), 60)]), // one per second
    ));
    // The unpaced model must not queue behind the paced one.
    let l = Arc::clone(&limiter);
    let slow = tokio::spawn(async move {
        for i in 0..2 {
            let r = ChatRequest::new("slow", vec![Message::user(format!("s{i}"))], 8, 0.0);
            l.chat(&r).await.unwrap();
        }
    });
    tokio::time::sleep(Duration::from_millis(20)).await;
    let start = Instant::now();
    for i in 0..20 {
        let r = ChatRequest::new("fast", vec![Message::user(format!("f{i}"))], 8, 0.0);
        limiter.chat(&r).await.unwrap();
    }
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "{:?}",
        start.elapsed()
    );
    slow.await.unwrap();
}

#[tokio::test]
async fn rate_limited_zero_rpm_and_unknown_model_are_not_paced() {
    let limiter = RateLimited::new(
        MockClient::new(|_| resp("ok", 1.0)),
        HashMap::from([("zero".to_string(), 0)]),
    );
    assert_eq!(limiter.gap_for("zero"), None);
    assert_eq!(limiter.gap_for("never-heard-of-it"), None);
    let start = Instant::now();
    for i in 0..50 {
        let r = ChatRequest::new("zero", vec![Message::user(format!("{i}"))], 8, 0.0);
        limiter.chat(&r).await.unwrap();
    }
    assert!(start.elapsed() < Duration::from_millis(500));
}

// --- timeouts, refused and dropped connections ---------------------------------

#[test]
fn timeout_and_transport_errors_are_retryable() {
    assert!(LlmError::Timeout.is_retryable());
    assert!(LlmError::Transport("connection refused".into()).is_retryable());
    assert!(!LlmError::Decode("bad".into()).is_retryable());
    assert_eq!(LlmError::Timeout.retry_after(), None);
    assert_eq!(LlmError::Timeout.status(), None);
}

#[tokio::test]
async fn rate_limited_retries_timeouts_then_succeeds() {
    let calls = Arc::new(AtomicU32::new(0));
    let c = Arc::clone(&calls);
    let mock = MockClient::from_fn(move |_| {
        if c.fetch_add(1, Ordering::SeqCst) < 2 {
            Err(LlmError::Timeout)
        } else {
            Ok(resp("third time lucky", 1.0))
        }
    });
    let limiter = RateLimited::new(mock, HashMap::new()).with_backoff(Duration::from_millis(2));
    let r = limiter.chat(&req("q")).await.unwrap();
    assert_eq!(r.content, "third time lucky");
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn rate_limited_gives_up_on_timeout_after_max_attempts() {
    let calls = Arc::new(AtomicU32::new(0));
    let c = Arc::clone(&calls);
    let limiter = RateLimited::new(
        MockClient::from_fn(move |_| {
            c.fetch_add(1, Ordering::SeqCst);
            Err(LlmError::Timeout)
        }),
        HashMap::new(),
    )
    .with_backoff(Duration::from_millis(1))
    .with_max_attempts(3);
    assert!(matches!(
        limiter.chat(&req("q")).await,
        Err(LlmError::Timeout)
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn rate_limited_zero_attempts_still_tries_once() {
    let calls = Arc::new(AtomicU32::new(0));
    let c = Arc::clone(&calls);
    let limiter = RateLimited::new(
        MockClient::from_fn(move |_| {
            c.fetch_add(1, Ordering::SeqCst);
            Err(LlmError::Transport("reset".into()))
        }),
        HashMap::new(),
    )
    .with_max_attempts(0);
    assert!(limiter.chat(&req("q")).await.is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn rate_limited_does_not_retry_decode_errors() {
    let calls = Arc::new(AtomicU32::new(0));
    let c = Arc::clone(&calls);
    let limiter = RateLimited::new(
        MockClient::from_fn(move |_| {
            c.fetch_add(1, Ordering::SeqCst);
            Err(LlmError::Decode("garbled".into()))
        }),
        HashMap::new(),
    )
    .with_backoff(Duration::from_millis(1));
    assert!(matches!(
        limiter.chat(&req("q")).await,
        Err(LlmError::Decode(_))
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

/// A port with nothing listening on it.
fn closed_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
    // listener dropped here, port closed
}

#[tokio::test]
async fn connection_refused_is_a_retryable_transport_error() {
    let port = closed_port();
    let c = groq(&format!("http://127.0.0.1:{port}"));
    let err = c.chat(&req("q")).await.unwrap_err();
    assert!(matches!(err, LlmError::Transport(_)), "{err:?}");
    assert!(err.is_retryable());
    assert!(!err.to_string().contains("test-key"));

    let limited = RateLimited::new(c, HashMap::new())
        .with_backoff(Duration::from_millis(1))
        .with_max_attempts(3);
    let err = limited.chat(&req("q")).await.unwrap_err();
    assert!(matches!(err, LlmError::Transport(_)), "{err:?}");
}

/// A one-shot raw TCP server: reads the request, writes `reply`, closes.
fn raw_server(reply: &'static [u8], connections: usize) -> (u16, std::thread::JoinHandle<()>) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let h = std::thread::spawn(move || {
        for _ in 0..connections {
            let Ok((mut s, _)) = l.accept() else { return };
            let _ = s.set_read_timeout(Some(Duration::from_millis(200)));
            let mut buf = [0u8; 8192];
            let _ = s.read(&mut buf);
            let _ = s.write_all(reply);
            let _ = s.flush();
        }
    });
    (port, h)
}

#[tokio::test]
async fn connection_closed_before_reply_is_retryable() {
    let (port, h) = raw_server(b"", 1);
    let err = groq(&format!("http://127.0.0.1:{port}"))
        .chat(&req("q"))
        .await
        .unwrap_err();
    assert!(err.is_retryable(), "{err:?}");
    h.join().unwrap();
}

#[tokio::test]
async fn connection_dropped_mid_body_is_an_error_not_a_panic() {
    // Promises 1,000 bytes, sends 20, hangs up.
    let (port, h) = raw_server(
        b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 1000\r\n\r\n{\"choices\": [{\"mes",
        1,
    );
    let err = groq(&format!("http://127.0.0.1:{port}"))
        .chat(&req("q"))
        .await
        .unwrap_err();
    assert!(
        matches!(err, LlmError::Transport(_) | LlmError::Decode(_)),
        "{err:?}"
    );
    h.join().unwrap();
}

#[tokio::test]
async fn garbage_status_line_is_an_error() {
    let (port, h) = raw_server(b"NOT HTTP AT ALL\r\n\r\n", 1);
    let err = groq(&format!("http://127.0.0.1:{port}"))
        .chat(&req("q"))
        .await
        .unwrap_err();
    assert!(
        matches!(err, LlmError::Transport(_) | LlmError::Decode(_)),
        "{err:?}"
    );
    h.join().unwrap();
}

#[test]
fn base_url_without_scheme_is_invalid_config() {
    for bad in ["", "api.groq.com", "ftp://x", "  http://x"] {
        let r = GroqClient::with_base_url(SecretString::from("k"), bad.to_string());
        assert!(matches!(r, Err(LlmError::InvalidConfig(_))), "{bad:?}");
    }
}

// --- huge and garbled bodies -----------------------------------------------------

#[tokio::test]
async fn huge_response_body_parses() {
    let server = MockServer::start().await;
    let big = "x".repeat(5 * 1024 * 1024);
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_body(&big)))
        .mount(&server)
        .await;
    let r = groq(&server.uri()).chat(&req("q")).await.unwrap();
    assert_eq!(r.content.len(), big.len());
}

#[tokio::test]
async fn huge_error_body_is_cut() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400).set_body_string("é".repeat(1_000_000)))
        .mount(&server)
        .await;
    let err = groq(&server.uri()).chat(&req("q")).await.unwrap_err();
    match err {
        LlmError::Http { status, body, .. } => {
            assert_eq!(status, 400);
            assert!(body.len() <= 2_000, "{} bytes kept", body.len());
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn non_utf8_and_garbled_json_are_decode_errors() {
    let bodies: Vec<Vec<u8>> = vec![
        vec![0xff, 0xfe, 0xfd, 0x00, 0x80],
        b"\xff{\"choices\": []}".to_vec(),
        b"".to_vec(),
        b"{".to_vec(),
        b"{\"choices\": [{\"message\": {\"content\": \"hi\"}}], \"usage\": {\"prompt_tokens\": \"many\"".to_vec(),
        b"<html>502 Bad Gateway</html>".to_vec(),
        b"null".to_vec(),
        b"[]".to_vec(),
        b"{\"choices\": [], \"usage\": {\"prompt_tokens\": 1, \"completion_tokens\": 1}}".to_vec(),
        b"{\"choices\": [{\"message\": {}}]}".to_vec(),
        b"{\"choices\": [{\"message\": {\"content\": 42}}], \"usage\": {\"prompt_tokens\": 1, \"completion_tokens\": 1}}".to_vec(),
        b"{\"choices\": [{\"message\": {\"content\": \"x\"}}], \"usage\": {\"prompt_tokens\": -1, \"completion_tokens\": 1}}".to_vec(),
    ];
    for body in bodies {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "application/json")
                    .set_body_bytes(body.clone()),
            )
            .mount(&server)
            .await;
        let err = groq(&server.uri()).chat(&req("q")).await.unwrap_err();
        assert!(
            matches!(err, LlmError::Decode(_)),
            "{:?} → {err:?}",
            String::from_utf8_lossy(&body)
        );
        assert!(!err.is_retryable());
    }
}

#[tokio::test]
async fn invalid_utf8_inside_a_json_string_does_not_panic() {
    let server = MockServer::start().await;
    let mut body = br#"{"choices":[{"message":{"content":"ok "#.to_vec();
    body.extend_from_slice(&[0xc3, 0x28, 0xff]);
    body.extend_from_slice(br#""}}],"usage":{"prompt_tokens":1,"completion_tokens":1}}"#);
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
        .mount(&server)
        .await;
    // Either replaced with U+FFFD and accepted, or a Decode error; never a panic.
    match groq(&server.uri()).chat(&req("q")).await {
        Ok(r) => assert!(r.content.starts_with("ok ")),
        Err(e) => assert!(matches!(e, LlmError::Decode(_)), "{e:?}"),
    }
}

// --- 429 without Retry-After -----------------------------------------------------

#[tokio::test]
async fn status_429_without_retry_after_has_none() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429).set_body_string("slow down"))
        .mount(&server)
        .await;
    let err = groq(&server.uri()).chat(&req("q")).await.unwrap_err();
    assert_eq!(err.status(), Some(429));
    assert_eq!(err.retry_after(), None);
    assert!(err.is_retryable());
}

#[tokio::test]
async fn status_429_with_unreadable_retry_after_has_none() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "Wed, 21 Oct 2026 07:28:00 GMT"),
        )
        .mount(&server)
        .await;
    let err = groq(&server.uri()).chat(&req("q")).await.unwrap_err();
    assert_eq!(err.retry_after(), None);
}

#[tokio::test]
async fn limiter_on_429_without_retry_after_backs_off_then_rate_limited() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429))
        .expect(3)
        .mount(&server)
        .await;
    let limiter = RateLimited::new(groq(&server.uri()), HashMap::new())
        .with_backoff(Duration::from_millis(2))
        .with_max_attempts(3);
    let err = limiter.chat(&req("q")).await.unwrap_err();
    match err {
        LlmError::RateLimited {
            attempts,
            retry_after,
            ref model,
        } => {
            assert_eq!(attempts, 3);
            assert_eq!(retry_after, None);
            assert_eq!(model, "test/model-20b");
        }
        other => panic!("{other:?}"),
    }
    assert!(!err.is_retryable());
}

#[tokio::test]
async fn limiter_on_huge_retry_after_stops_at_once() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "86400"))
        .expect(1)
        .mount(&server)
        .await;
    let limiter = RateLimited::new(groq(&server.uri()), HashMap::new())
        .with_backoff(Duration::from_millis(1));
    let start = Instant::now();
    let err = limiter.chat(&req("q")).await.unwrap_err();
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(
        matches!(err, LlmError::RateLimited { attempts: 1, .. }),
        "{err:?}"
    );
}

// --- odd requests -------------------------------------------------------------------

#[tokio::test]
async fn empty_and_huge_requests_reach_the_server() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_body("fine")))
        .expect(3)
        .mount(&server)
        .await;
    let c = groq(&server.uri());
    let empty = ChatRequest::new("m", vec![], 0, 0.0);
    assert_eq!(c.chat(&empty).await.unwrap().content, "fine");
    let blank = ChatRequest::new("", vec![Message::user("")], 1, f32::MAX);
    assert_eq!(c.chat(&blank).await.unwrap().content, "fine");
    let huge = req(&"गेहूं\u{0}🌾".repeat(100_000));
    assert_eq!(c.chat(&huge).await.unwrap().content, "fine");
}

#[test]
fn cache_key_is_stable_for_odd_requests() {
    let nan = ChatRequest::new("m", vec![Message::user("x")], 1, f32::NAN);
    assert_eq!(nan.cache_key().len(), 64);
    assert_eq!(nan.cache_key(), nan.cache_key());
    let empty = ChatRequest::new("", vec![], 0, 0.0);
    assert_eq!(empty.cache_key().len(), 64);
    assert_eq!(empty.last_user_text(), "");
}

#[test]
fn client_debug_output_never_contains_the_key() {
    use secrecy::SecretString;
    let key = "gsk_THIS_IS_A_TEST_KEY_123";
    let groq = kisanroute_llm::GroqClient::new(SecretString::from(key)).unwrap();
    let gem = kisanroute_llm::GeminiClient::new(SecretString::from(key)).unwrap();
    let ds = kisanroute_llm::DeepSeekClient::new(SecretString::from(key)).unwrap();
    for dbg in [format!("{groq:?}"), format!("{gem:?}"), format!("{ds:?}")] {
        assert!(!dbg.contains(key), "{dbg}");
    }
}
