use pretty_assertions::assert_eq;

use super::*;
use crate::types::Message;

#[test]
fn base_url_must_be_http_and_loses_its_trailing_slash() {
    let err = DeepSeekClient::with_base_url(SecretString::from("k"), "ftp://x".into()).unwrap_err();
    assert!(matches!(err, LlmError::InvalidConfig(_)));
    let c = DeepSeekClient::with_base_url(SecretString::from("k"), "http://h/".into()).unwrap();
    assert_eq!(c.base_url(), "http://h");
    assert_eq!(
        DeepSeekClient::new(SecretString::from("k"))
            .unwrap()
            .base_url(),
        DEEPSEEK_BASE_URL
    );
}

#[test]
fn debug_output_hides_the_key() {
    let c = DeepSeekClient::new(SecretString::from("sk-supersecret")).unwrap();
    assert!(!format!("{c:?}").contains("sk-supersecret"));
}

#[test]
fn wire_body_omits_seed_and_disables_reasoning() {
    let req = ChatRequest::new("deepseek-v4-pro", vec![Message::user("q")], 64, 0.0).with_seed(9);
    let v = serde_json::to_value(WireRequest::from(&req)).unwrap();
    assert_eq!(
        v,
        serde_json::json!({
            "model": "deepseek-v4-pro",
            "messages": [{"role": "user", "content": "q"}],
            "max_tokens": 64,
            "temperature": 0.0,
            "reasoning_effort": "none",
            "stream": false
        })
    );
    let v = serde_json::to_value(WireRequest::from(&req.with_reasoning_effort("high"))).unwrap();
    assert_eq!(v["reasoning_effort"], "none");
}

#[test]
fn extracts_visible_content_and_rejects_empty_or_whitespace_content() {
    assert_eq!(
        visible_content(WireMessage {
            content: Some("  Answer: B  ".into()),
        })
        .unwrap(),
        "  Answer: B  "
    );
    for content in [None, Some(String::new()), Some(" \n\t".into())] {
        let err = visible_content(WireMessage { content }).unwrap_err();
        assert!(matches!(err, LlmError::Decode(_)), "{err:?}");
        assert!(err.to_string().contains("empty assistant content"));
    }
}

#[test]
fn billed_output_never_drops_below_reasoning() {
    // completion includes reasoning (the usual OpenAI-style count).
    assert_eq!(billed_output(150, Some(120)), 150);
    assert_eq!(billed_output(150, None), 150);
    assert_eq!(billed_output(120, Some(120)), 120);
    // completion cannot include reasoning: bill both.
    assert_eq!(billed_output(30, Some(120)), 150);
    assert_eq!(billed_output(u64::MAX, Some(u64::MAX)), u64::MAX);
}
