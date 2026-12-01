//! Gemini client and the full live stack against a local fake server
//! (wiremock): request shape, parsing, errors, routing, breaker, cache.
#![expect(
    clippy::unwrap_used,
    reason = "a panic in a test helper is the failure message we want"
)]

use std::collections::HashMap;
use std::time::Duration;

use kisanroute_llm::{
    CachedClient, ChatRequest, CircuitBreaker, CircuitState, GeminiClient, GroqClient, LlmClient,
    LlmError, Message, ProviderRouter, RateLimited,
};
use pretty_assertions::assert_eq;
use secrecy::SecretString;
use serde_json::json;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const GEM: &str = "gemini-2.5-flash";

fn gemini(server: &MockServer) -> GeminiClient {
    GeminiClient::with_base_url(SecretString::from("test-gem-key"), server.uri()).unwrap()
}

fn groq(server: &MockServer) -> GroqClient {
    GroqClient::with_base_url(SecretString::from("test-groq-key"), server.uri()).unwrap()
}

fn req(model: &str) -> ChatRequest {
    ChatRequest::new(
        model,
        vec![
            Message::system("Answer with one letter."),
            Message::user("Which crop is sown in rabi?"),
        ],
        256,
        0.0,
    )
    .with_seed(7)
}

fn gem_ok(text: &str) -> serde_json::Value {
    json!({
        "candidates": [{"content": {"role": "model", "parts": [{"text": text}]}, "finishReason": "STOP"}],
        "usageMetadata": {"promptTokenCount": 30, "candidatesTokenCount": 4, "thoughtsTokenCount": 20, "totalTokenCount": 54},
        "modelVersion": GEM
    })
}

fn groq_ok(text: &str) -> serde_json::Value {
    json!({
        "choices": [{"index": 0, "message": {"role": "assistant", "content": text}}],
        "usage": {"prompt_tokens": 42, "completion_tokens": 128}
    })
}

#[tokio::test]
async fn gemini_happy_path_sends_the_documented_shape() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!("/models/{GEM}:generateContent")))
        .and(header("x-goog-api-key", "test-gem-key"))
        .and(body_partial_json(json!({
            "systemInstruction": {"parts": [{"text": "Answer with one letter."}]},
            "contents": [{"role": "user", "parts": [{"text": "Which crop is sown in rabi?"}]}],
            "generationConfig": {"temperature": 0.0, "maxOutputTokens": 256, "seed": 7}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(gem_ok("Answer: B")))
        .expect(1)
        .mount(&server)
        .await;
    let r = gemini(&server).chat(&req(GEM)).await.unwrap();
    assert_eq!(r.content, "Answer: B");
    assert_eq!((r.tokens_in, r.tokens_out), (30, 24));
    assert!(!r.cached);
}

#[tokio::test]
async fn gemini_429_reads_retry_delay_from_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429).set_body_json(json!({
            "error": {"code": 429, "status": "RESOURCE_EXHAUSTED", "message": "quota",
                      "details": [{"@type": "type.googleapis.com/google.rpc.RetryInfo", "retryDelay": "12s"}]}
        })))
        .mount(&server)
        .await;
    let err = gemini(&server).chat(&req(GEM)).await.unwrap_err();
    match err {
        LlmError::Http {
            status,
            retry_after,
            ..
        } => {
            assert_eq!(status, 429);
            assert_eq!(retry_after, Some(Duration::from_secs(12)));
        }
        other => panic!("expected Http, got {other:?}"),
    }
}

#[tokio::test]
async fn gemini_header_retry_after_wins_over_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(503)
                .insert_header("retry-after", "2")
                .set_body_string(r#"{"error":{"details":[{"retryDelay":"50s"}]}}"#),
        )
        .mount(&server)
        .await;
    let err = gemini(&server).chat(&req(GEM)).await.unwrap_err();
    assert_eq!(err.retry_after(), Some(Duration::from_secs(2)));
}

#[tokio::test]
async fn gemini_errors_never_contain_the_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400).set_body_string("API key not valid"))
        .mount(&server)
        .await;
    let err = gemini(&server).chat(&req(GEM)).await.unwrap_err();
    assert!(!format!("{err} {err:?}").contains("test-gem-key"));
}

#[tokio::test]
async fn bad_model_id_never_reaches_the_network() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(gem_ok("x")))
        .expect(0)
        .mount(&server)
        .await;
    let err = gemini(&server).chat(&req("../x")).await.unwrap_err();
    assert!(matches!(err, LlmError::InvalidConfig(_)), "{err:?}");
}

/// The app's stack: cache → breaker → limiter → router → {groq, gemini}.
#[tokio::test]
async fn full_stack_routes_mixed_tiers_and_caches() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(groq_ok("Answer: A")))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/models/{GEM}:generateContent")))
        .respond_with(ResponseTemplate::new(200).set_body_json(gem_ok("Answer: C")))
        .expect(1)
        .mount(&server)
        .await;
    let router = ProviderRouter::new(
        [("openai/gpt-oss-20b", "groq"), (GEM, "gemini")],
        Some(groq(&server)),
        Some(gemini(&server)),
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let stack = CachedClient::new(
        CircuitBreaker::new(RateLimited::new(router, HashMap::new())),
        dir.path().to_path_buf(),
    );
    let a = stack.chat(&req("openai/gpt-oss-20b")).await.unwrap();
    let c = stack.chat(&req(GEM)).await.unwrap();
    assert_eq!(
        (a.content.as_str(), c.content.as_str()),
        ("Answer: A", "Answer: C")
    );
    // Second round: both from the cache, no HTTP (expect(1) above).
    assert!(stack.chat(&req("openai/gpt-oss-20b")).await.unwrap().cached);
    assert!(stack.chat(&req(GEM)).await.unwrap().cached);
}

#[tokio::test]
async fn full_stack_breaker_opens_on_a_dead_provider_and_spares_the_other() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!("/models/{GEM}:generateContent")))
        .respond_with(ResponseTemplate::new(503).set_body_string("overloaded"))
        // 2 breaker calls × 2 attempts each; the 3rd call fails fast.
        .expect(4)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(groq_ok("Answer: A")))
        .mount(&server)
        .await;
    let router = ProviderRouter::new(
        [("openai/gpt-oss-20b", "groq"), (GEM, "gemini")],
        Some(groq(&server)),
        Some(gemini(&server)),
    )
    .unwrap();
    let stack = CircuitBreaker::new(
        RateLimited::new(router, HashMap::new())
            .with_max_attempts(2)
            .with_backoff(Duration::from_millis(1)),
    )
    .with_failure_threshold(2)
    .with_cooldown(Duration::from_secs(60));
    for _ in 0..2 {
        let e = stack.chat(&req(GEM)).await.unwrap_err();
        assert!(matches!(e, LlmError::Http { status: 503, .. }), "{e:?}");
    }
    assert_eq!(stack.state(GEM), CircuitState::Open);
    let e = stack.chat(&req(GEM)).await.unwrap_err();
    assert!(matches!(e, LlmError::CircuitOpen { .. }), "{e:?}");
    assert_eq!(
        stack
            .chat(&req("openai/gpt-oss-20b"))
            .await
            .unwrap()
            .content,
        "Answer: A"
    );
}
