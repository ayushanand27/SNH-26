//! Groq client against a local fake server (wiremock): request shape,
//! response parsing, errors, retries through `RateLimited`, and the cache.
#![expect(
    clippy::unwrap_used,
    reason = "a panic in a test helper is the failure message we want"
)]

use std::collections::HashMap;
use std::time::{Duration, Instant};

use kisanroute_llm::{
    CachedClient, ChatRequest, GroqClient, LlmClient, LlmError, Message, RateLimited, list_models,
};
use pretty_assertions::assert_eq;
use secrecy::SecretString;
use serde_json::json;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, Respond, ResponseTemplate};

fn client(server: &MockServer) -> GroqClient {
    GroqClient::with_base_url(SecretString::from("test-key"), server.uri()).unwrap()
}

fn req() -> ChatRequest {
    ChatRequest::new(
        "openai/gpt-oss-20b",
        vec![Message::user("Which crop is sown in rabi?")],
        256,
        0.0,
    )
    .with_seed(7)
    .with_reasoning_effort("low")
}

fn ok_body(content: serde_json::Value) -> serde_json::Value {
    json!({
        "id": "chatcmpl-1",
        "object": "chat.completion",
        "model": "openai/gpt-oss-20b",
        "choices": [{"index": 0, "message": {"role": "assistant", "content": content}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 42, "completion_tokens": 128, "total_tokens": 170}
    })
}

#[tokio::test]
async fn happy_path_parses_content_and_usage() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(header("authorization", "Bearer test-key"))
        .and(body_partial_json(json!({
            "model": "openai/gpt-oss-20b",
            "max_completion_tokens": 256,
            "seed": 7,
            "reasoning_effort": "low",
            "messages": [{"role": "user", "content": "Which crop is sown in rabi?"}]
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_body(json!("Answer: B"))))
        .expect(1)
        .mount(&server)
        .await;

    let r = client(&server).chat(&req()).await.unwrap();
    assert_eq!(r.content, "Answer: B");
    assert_eq!(r.tokens_in, 42);
    assert_eq!(r.tokens_out, 128);
    assert!(r.ms >= 0.0);
    assert!(!r.cached);
    // No completion_tokens_details in the body: reasoning is unknown, not 0.
    assert_eq!(r.tokens_reasoning, None);
}

#[tokio::test]
async fn reasoning_tokens_are_read_from_usage_details() {
    let server = MockServer::start().await;
    let mut body = ok_body(json!("Answer: B"));
    body["usage"]["completion_tokens_details"] = json!({"reasoning_tokens": 77});
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(&server)
        .await;
    let r = client(&server).chat(&req()).await.unwrap();
    assert_eq!(r.tokens_out, 128);
    assert_eq!(r.tokens_reasoning, Some(77));
}

#[tokio::test]
async fn null_content_becomes_an_empty_answer() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_body(json!(null))))
        .mount(&server)
        .await;
    let r = client(&server).chat(&req()).await.unwrap();
    assert_eq!(r.content, "");
    assert_eq!(r.tokens_out, 128);
}

#[tokio::test]
async fn missing_usage_is_a_decode_error() {
    let server = MockServer::start().await;
    let mut body = ok_body(json!("Answer: A"));
    body.as_object_mut().unwrap().remove("usage");
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(&server)
        .await;
    let err = client(&server).chat(&req()).await.unwrap_err();
    assert!(matches!(err, LlmError::Decode(_)), "{err:?}");
}

#[tokio::test]
async fn non_json_body_is_a_decode_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>gateway</html>"))
        .mount(&server)
        .await;
    let err = client(&server).chat(&req()).await.unwrap_err();
    assert!(matches!(err, LlmError::Decode(_)), "{err:?}");
}

#[tokio::test]
async fn status_429_carries_retry_after() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "3")
                .set_body_string("{\"error\":{\"message\":\"Rate limit reached\"}}"),
        )
        .mount(&server)
        .await;
    let err = client(&server).chat(&req()).await.unwrap_err();
    match err {
        LlmError::Http {
            status,
            body,
            retry_after,
        } => {
            assert_eq!(status, 429);
            assert!(body.contains("Rate limit"));
            assert_eq!(retry_after, Some(Duration::from_secs(3)));
        }
        other => panic!("expected Http, got {other:?}"),
    }
}

#[tokio::test]
async fn error_text_never_contains_the_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401).set_body_string("invalid api key"))
        .mount(&server)
        .await;
    let err = client(&server).chat(&req()).await.unwrap_err();
    assert!(!format!("{err} {err:?}").contains("test-key"));
}

/// Answers 429 (Retry-After: 1) the first time, then 200.
struct FirstRateLimited(std::sync::atomic::AtomicU32);

impl Respond for FirstRateLimited {
    fn respond(&self, _: &wiremock::Request) -> ResponseTemplate {
        let n = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if n == 0 {
            ResponseTemplate::new(429).insert_header("retry-after", "1")
        } else {
            ResponseTemplate::new(200).set_body_json(ok_body(json!("Answer: C")))
        }
    }
}

#[tokio::test]
async fn rate_limited_retries_429_after_the_retry_after_wait() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(FirstRateLimited(std::sync::atomic::AtomicU32::new(0)))
        .expect(2)
        .mount(&server)
        .await;
    let rl =
        RateLimited::new(client(&server), HashMap::new()).with_backoff(Duration::from_millis(5));
    let start = Instant::now();
    let r = rl.chat(&req()).await.unwrap();
    assert_eq!(r.content, "Answer: C");
    // Backoff is ~5 ms, so the ≥1 s wait can only come from Retry-After.
    assert!(
        start.elapsed() >= Duration::from_millis(990),
        "{:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn server_error_fails_after_four_attempts() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500).set_body_string("overloaded"))
        .expect(4)
        .mount(&server)
        .await;
    let rl =
        RateLimited::new(client(&server), HashMap::new()).with_backoff(Duration::from_millis(2));
    let err = rl.chat(&req()).await.unwrap_err();
    assert!(matches!(err, LlmError::Http { status: 500, .. }), "{err:?}");
}

#[tokio::test]
async fn cache_hit_makes_no_second_http_call() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_body(json!("Answer: D"))))
        .expect(1)
        .mount(&server)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let cc = CachedClient::new(
        RateLimited::new(client(&server), HashMap::new()),
        dir.path().to_path_buf(),
    );
    let first = cc.chat(&req()).await.unwrap();
    let second = cc.chat(&req()).await.unwrap();
    assert!(!first.cached);
    assert!(second.cached);
    assert_eq!(second.content, "Answer: D");
    assert_eq!((second.tokens_in, second.tokens_out), (42, 128));
    assert!((second.ms - first.ms).abs() < 1e-9);
}

#[tokio::test]
async fn list_models_returns_sorted_ids() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/models"))
        .and(header("authorization", "Bearer test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "object": "list",
            "data": [{"id": "openai/gpt-oss-20b"}, {"id": "openai/gpt-oss-120b"}, {"id": "qwen/qwen3.8-27b"}]
        })))
        .mount(&server)
        .await;
    let ids = list_models(SecretString::from("test-key"), &server.uri())
        .await
        .unwrap();
    assert_eq!(
        ids,
        vec![
            "openai/gpt-oss-120b",
            "openai/gpt-oss-20b",
            "qwen/qwen3.8-27b"
        ]
    );
}

#[tokio::test]
async fn unreachable_server_is_a_transport_error() {
    // Port 9 (discard) on localhost is almost never listening.
    let c =
        GroqClient::with_base_url(SecretString::from("k"), "http://127.0.0.1:9".into()).unwrap();
    let err = c.chat(&req()).await.unwrap_err();
    assert!(
        matches!(err, LlmError::Transport(_) | LlmError::Timeout),
        "{err:?}"
    );
}
