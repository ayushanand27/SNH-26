//! DeepSeek client against a local fake server (wiremock): request shape,
//! usage parsing, fail-closed errors, 429 backoff through `RateLimited`, and
//! routing a DeepSeek tier through the app's full client stack.
#![expect(
    clippy::unwrap_used,
    reason = "a panic in a test helper is the failure message we want"
)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use kisanroute_llm::{
    CachedClient, ChatRequest, CircuitBreaker, DeepSeekClient, GroqClient, LlmClient, LlmError,
    Message, MockClient, Provider, ProviderRouter, RateLimited,
};
use pretty_assertions::assert_eq;
use secrecy::SecretString;
use serde_json::json;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, Respond, ResponseTemplate};

const PRO: &str = "deepseek-v4-pro";

fn client(server: &MockServer) -> DeepSeekClient {
    DeepSeekClient::with_base_url(SecretString::from("ds-test-key"), server.uri()).unwrap()
}

fn req() -> ChatRequest {
    ChatRequest::new(
        PRO,
        vec![
            Message::system("Answer briefly."),
            Message::user("Which crop is sown in rabi?"),
        ],
        512,
        0.0,
    )
    .with_seed(7)
    .with_reasoning_effort("low")
}

/// A reply shaped like the example on DeepSeek's create-chat-completion page.
fn ok_body(content: serde_json::Value) -> serde_json::Value {
    json!({
        "id": "ds-1",
        "object": "chat.completion",
        "model": PRO,
        "choices": [{
            "index": 0,
            "message": {"role": "assistant", "content": content, "reasoning_content": "thinking..."},
            "finish_reason": "stop"
        }],
        "usage": {
            "prompt_tokens": 40,
            "completion_tokens": 150,
            "total_tokens": 190,
            "prompt_tokens_details": {"cached_tokens": 32},
            "prompt_cache_hit_tokens": 32,
            "prompt_cache_miss_tokens": 8,
            "completion_tokens_details": {"reasoning_tokens": 120}
        }
    })
}

#[tokio::test]
async fn sends_only_documented_fields_and_reads_usage() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(header("authorization", "Bearer ds-test-key"))
        .and(body_partial_json(json!({
            "model": PRO,
            "max_tokens": 512,
            "temperature": 0.0,
            "reasoning_effort": "none",
            "stream": false,
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_body(json!("Answer: B"))))
        .expect(1)
        .mount(&server)
        .await;

    let r = client(&server).chat(&req()).await.unwrap();
    assert_eq!(r.content, "Answer: B");
    // Read straight from usage, never estimated.
    assert_eq!(r.tokens_in, 40);
    assert_eq!(r.tokens_out, 150);
    assert_eq!(r.tokens_reasoning, Some(120));
    assert!(!r.cached);

    // `seed` and `max_completion_tokens` are not in DeepSeek's request schema.
    let sent: serde_json::Value = server.received_requests().await.unwrap()[0]
        .body_json()
        .unwrap();
    assert!(sent.get("seed").is_none(), "{sent}");
    assert!(sent.get("max_completion_tokens").is_none(), "{sent}");
}

#[tokio::test]
async fn missing_reasoning_details_is_unknown_not_zero() {
    let server = MockServer::start().await;
    let mut body = ok_body(json!("Answer: A"));
    body["usage"]
        .as_object_mut()
        .unwrap()
        .remove("completion_tokens_details");
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(&server)
        .await;
    let r = client(&server).chat(&req()).await.unwrap();
    assert_eq!(r.tokens_out, 150);
    assert_eq!(r.tokens_reasoning, None);
}

#[tokio::test]
async fn reasoning_above_completion_bills_both() {
    // The docs do not say whether completion_tokens includes reasoning tokens.
    // If the counts show it cannot (reasoning > completion), bill the sum so
    // cost is never under-reported.
    let server = MockServer::start().await;
    let mut body = ok_body(json!("Answer: A"));
    body["usage"]["completion_tokens"] = json!(30);
    body["usage"]["completion_tokens_details"] = json!({"reasoning_tokens": 120});
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(&server)
        .await;
    let r = client(&server).chat(&req()).await.unwrap();
    assert_eq!(r.tokens_out, 150);
    assert_eq!(r.tokens_reasoning, Some(120));
}

#[tokio::test]
async fn null_and_whitespace_content_fail_as_empty_completions() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_body(json!(null))))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_body(json!(" \n\t"))))
        .mount(&server)
        .await;
    for _ in 0..2 {
        let err = client(&server).chat(&req()).await.unwrap_err();
        assert!(matches!(err, LlmError::Decode(_)), "{err:?}");
        assert!(err.to_string().contains("empty assistant content"));
    }
}

#[tokio::test]
async fn keep_alive_blank_lines_before_the_json_are_tolerated() {
    // Under load DeepSeek sends empty lines on a non-streaming request until
    // inference starts.
    let server = MockServer::start().await;
    let text = format!("\n\n\n{}", ok_body(json!("Answer: D")));
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "application/json")
                .set_body_string(text),
        )
        .mount(&server)
        .await;
    let r = client(&server).chat(&req()).await.unwrap();
    assert_eq!(r.content, "Answer: D");
}

#[tokio::test]
async fn missing_usage_fails_closed() {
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
async fn empty_choices_and_html_fail_closed() {
    let server = MockServer::start().await;
    let mut body = ok_body(json!("x"));
    body["choices"] = json!([]);
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>gateway</html>"))
        .mount(&server)
        .await;
    let c = client(&server);
    for _ in 0..2 {
        let err = c.chat(&req()).await.unwrap_err();
        assert!(matches!(err, LlmError::Decode(_)), "{err:?}");
    }
}

#[tokio::test]
async fn insufficient_balance_402_is_not_retried() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(402)
                .set_body_string("{\"error\":{\"message\":\"Insufficient Balance\"}}"),
        )
        .expect(1)
        .mount(&server)
        .await;
    let rl =
        RateLimited::new(client(&server), HashMap::new()).with_backoff(Duration::from_millis(1));
    let err = rl.chat(&req()).await.unwrap_err();
    assert!(matches!(err, LlmError::Http { status: 402, .. }), "{err:?}");
    assert!(!err.is_retryable());
}

#[tokio::test]
async fn error_text_never_contains_the_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401).set_body_string("Authentication Fails"))
        .mount(&server)
        .await;
    let err = client(&server).chat(&req()).await.unwrap_err();
    assert!(!format!("{err} {err:?}").contains("ds-test-key"));
    assert!(!format!("{:?}", client(&server)).contains("ds-test-key"));
}

/// Answers 429 `first` times, then 200.
struct RateLimitedFirst {
    seen: AtomicU32,
    first: u32,
}

impl Respond for RateLimitedFirst {
    fn respond(&self, _: &wiremock::Request) -> ResponseTemplate {
        if self.seen.fetch_add(1, Ordering::SeqCst) < self.first {
            // DeepSeek does not document a Retry-After header; send none.
            ResponseTemplate::new(429).set_body_string("Rate Limit Reached")
        } else {
            ResponseTemplate::new(200).set_body_json(ok_body(json!("Answer: C")))
        }
    }
}

#[tokio::test]
async fn status_429_backs_off_and_retries() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(RateLimitedFirst {
            seen: AtomicU32::new(0),
            first: 2,
        })
        .expect(3)
        .mount(&server)
        .await;
    let rl =
        RateLimited::new(client(&server), HashMap::new()).with_backoff(Duration::from_millis(20));
    let start = Instant::now();
    let r = rl.chat(&req()).await.unwrap();
    assert_eq!(r.content, "Answer: C");
    // Waits of about 20 ms then 40 ms (±10% jitter): at least 54 ms in all.
    assert!(
        start.elapsed() >= Duration::from_millis(54),
        "{:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn persistent_429_ends_in_an_error_not_an_answer() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429).set_body_string("Rate Limit Reached"))
        .expect(3)
        .mount(&server)
        .await;
    let rl = RateLimited::new(client(&server), HashMap::new())
        .with_max_attempts(3)
        .with_backoff(Duration::from_millis(1));
    let err = rl.chat(&req()).await.unwrap_err();
    assert_eq!(err.status(), Some(429), "{err:?}");
}

#[tokio::test]
async fn server_overload_503_is_retried() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(503).set_body_string("Server Overloaded"))
        .expect(2)
        .mount(&server)
        .await;
    let rl = RateLimited::new(client(&server), HashMap::new())
        .with_max_attempts(2)
        .with_backoff(Duration::from_millis(1));
    let err = rl.chat(&req()).await.unwrap_err();
    assert!(matches!(err, LlmError::Http { status: 503, .. }), "{err:?}");
}

/// The app's stack with T1 on Groq and T3 on DeepSeek, as config would set it.
#[tokio::test]
async fn deepseek_serves_t3_through_the_full_stack() {
    let groq_server = MockServer::start().await;
    let ds_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"content": "Answer: A"}}],
            "usage": {"prompt_tokens": 5, "completion_tokens": 6}
        })))
        .expect(1)
        .mount(&groq_server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(body_partial_json(json!({"model": PRO, "max_tokens": 512})))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_body(json!("Answer: B"))))
        .expect(1)
        .mount(&ds_server)
        .await;
    let groq = GroqClient::with_base_url(SecretString::from("g"), groq_server.uri()).unwrap();
    let router = ProviderRouter::with_clients(
        [("openai/gpt-oss-20b", "groq"), (PRO, "deepseek")],
        Some(groq),
        None::<MockClient>,
        Some(client(&ds_server)),
    )
    .unwrap();
    assert_eq!(router.provider_for(PRO), Some(Provider::DeepSeek));
    let dir = tempfile::tempdir().unwrap();
    let stack = CachedClient::new(
        CircuitBreaker::new(RateLimited::new(router, HashMap::new())),
        dir.path().to_path_buf(),
    );
    let mut t1 = req();
    t1.model = "openai/gpt-oss-20b".into();
    assert_eq!(stack.chat(&t1).await.unwrap().content, "Answer: A");
    let t3 = stack.chat(&req()).await.unwrap();
    assert_eq!(t3.content, "Answer: B");
    assert_eq!((t3.tokens_in, t3.tokens_out), (40, 150));
    // A rerun comes from the cache: no second DeepSeek call (expect(1)).
    assert!(stack.chat(&req()).await.unwrap().cached);
}
