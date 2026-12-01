use std::time::Duration;

use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;

fn body_of(req: &ChatRequest) -> serde_json::Value {
    serde_json::to_value(wire_request(req).unwrap()).unwrap()
}

#[test]
fn system_goes_to_system_instruction_and_assistant_becomes_model() {
    let req = ChatRequest::new(
        "gemini-2.5-flash",
        vec![
            Message::system("Be brief."),
            Message::user("q1"),
            Message::assistant("a1"),
            Message::user("q2"),
        ],
        256,
        0.0,
    )
    .with_seed(7)
    .with_reasoning_effort("low");
    assert_eq!(
        body_of(&req),
        json!({
            "systemInstruction": {"parts": [{"text": "Be brief."}]},
            "contents": [
                {"role": "user", "parts": [{"text": "q1"}]},
                {"role": "model", "parts": [{"text": "a1"}]},
                {"role": "user", "parts": [{"text": "q2"}]}
            ],
            "generationConfig": {"temperature": 0.0, "maxOutputTokens": 256, "seed": 7}
        })
    );
}

#[test]
fn unset_seed_and_no_system_are_left_out() {
    let req = ChatRequest::new("m", vec![Message::user("q")], 64, 0.5);
    assert_eq!(
        body_of(&req),
        json!({
            "contents": [{"role": "user", "parts": [{"text": "q"}]}],
            "generationConfig": {"temperature": 0.5, "maxOutputTokens": 64}
        })
    );
}

#[test]
fn two_system_messages_become_two_parts() {
    let req = ChatRequest::new(
        "m",
        vec![
            Message::system("a"),
            Message::system("b"),
            Message::user("q"),
        ],
        8,
        0.0,
    );
    assert_eq!(
        body_of(&req)["systemInstruction"],
        json!({"parts": [{"text": "a"}, {"text": "b"}]})
    );
}

#[test]
fn unknown_role_and_no_conversation_are_config_errors() {
    let bad = ChatRequest::new(
        "m",
        vec![Message {
            role: "tool".into(),
            content: "x".into(),
        }],
        8,
        0.0,
    );
    assert!(matches!(
        wire_request(&bad),
        Err(LlmError::InvalidConfig(_))
    ));
    let only_system = ChatRequest::new("m", vec![Message::system("s")], 8, 0.0);
    assert!(matches!(
        wire_request(&only_system),
        Err(LlmError::InvalidConfig(_))
    ));
    let empty = ChatRequest::new("m", vec![], 8, 0.0);
    assert!(matches!(
        wire_request(&empty),
        Err(LlmError::InvalidConfig(_))
    ));
}

#[test]
fn seed_is_folded_into_i32() {
    assert_eq!(gemini_seed(7), 7);
    assert_eq!(gemini_seed(i32::MAX as u64), i32::MAX);
    assert_eq!(gemini_seed(1u64 << 31), 0);
    assert_eq!(gemini_seed(u64::MAX), i32::MAX);
}

#[test]
fn model_path_strips_prefix_and_rejects_path_tricks() {
    assert_eq!(model_path("gemini-2.5-flash").unwrap(), "gemini-2.5-flash");
    assert_eq!(
        model_path("models/gemini-2.0-flash").unwrap(),
        "gemini-2.0-flash"
    );
    for bad in ["", "models/", "../x", "a/b", "m?key=x", "m:stream", "m n"] {
        assert!(
            matches!(model_path(bad), Err(LlmError::InvalidConfig(_))),
            "{bad}"
        );
    }
}

#[test]
fn response_joins_text_parts_skips_thoughts_and_counts_thinking_as_output() {
    let text = json!({
        "candidates": [{"content": {"role": "model", "parts": [
            {"text": "plan...", "thought": true},
            {"text": "Answer: "},
            {"text": "B"}
        ]}, "finishReason": "STOP"}],
        "usageMetadata": {"promptTokenCount": 40, "candidatesTokenCount": 10,
                          "thoughtsTokenCount": 90, "totalTokenCount": 140}
    })
    .to_string();
    let r = parse_response(&text, 12.5).unwrap();
    assert_eq!(r.content, "Answer: B");
    assert_eq!((r.tokens_in, r.tokens_out), (40, 100));
    assert!((r.ms - 12.5).abs() < 1e-9);
    assert!(!r.cached);
}

#[test]
fn candidate_without_content_is_an_empty_answer() {
    let text = json!({
        "candidates": [{"finishReason": "MAX_TOKENS"}],
        "usageMetadata": {"promptTokenCount": 5, "thoughtsTokenCount": 64}
    })
    .to_string();
    let r = parse_response(&text, 1.0).unwrap();
    assert_eq!(r.content, "");
    assert_eq!((r.tokens_in, r.tokens_out), (5, 64));
}

#[test]
fn blocked_prompt_and_missing_usage_are_decode_errors() {
    let blocked = json!({
        "promptFeedback": {"blockReason": "SAFETY"},
        "usageMetadata": {"promptTokenCount": 5}
    })
    .to_string();
    match parse_response(&blocked, 1.0) {
        Err(LlmError::Decode(m)) => assert!(m.contains("SAFETY"), "{m}"),
        other => panic!("expected Decode, got {other:?}"),
    }
    let no_usage = json!({"candidates": [{"content": {"parts": [{"text": "x"}]}}]}).to_string();
    assert!(matches!(
        parse_response(&no_usage, 1.0),
        Err(LlmError::Decode(_))
    ));
    assert!(matches!(
        parse_response("<html>", 1.0),
        Err(LlmError::Decode(_))
    ));
}

#[test]
fn retry_delay_is_read_from_the_error_body() {
    let body = json!({"error": {"code": 429, "status": "RESOURCE_EXHAUSTED", "details": [
        {"@type": "type.googleapis.com/google.rpc.QuotaFailure"},
        {"@type": "type.googleapis.com/google.rpc.RetryInfo", "retryDelay": "37s"}
    ]}})
    .to_string();
    assert_eq!(body_retry_delay(&body), Some(Duration::from_secs(37)));
    assert_eq!(
        body_retry_delay(r#"{"error":{"details":[{"retryDelay":"1.5s"}]}}"#),
        Some(Duration::from_millis(1500))
    );
    assert_eq!(body_retry_delay("not json"), None);
    assert_eq!(
        body_retry_delay(r#"{"error":{"details":[{"retryDelay":"-1s"}]}}"#),
        None
    );
}

#[test]
fn debug_output_hides_the_key() {
    let c = GeminiClient::new(SecretString::from("AIza_supersecret")).unwrap();
    assert!(!format!("{c:?}").contains("AIza_supersecret"));
}

#[test]
fn base_url_must_be_http() {
    let err = GeminiClient::with_base_url(SecretString::from("k"), "ftp://x".into()).unwrap_err();
    assert!(matches!(err, LlmError::InvalidConfig(_)));
    let c =
        GeminiClient::with_base_url(SecretString::from("k"), "http://h/v1beta/".into()).unwrap();
    assert_eq!(c.base_url(), "http://h/v1beta");
}
