use std::time::Duration;

use pretty_assertions::assert_eq;

use super::*;

#[test]
fn retry_after_reads_whole_and_fractional_seconds() {
    assert_eq!(parse_retry_after("7"), Some(Duration::from_secs(7)));
    assert_eq!(parse_retry_after("1.5"), Some(Duration::from_millis(1500)));
    assert_eq!(parse_retry_after("0"), Some(Duration::ZERO));
}

#[test]
fn retry_after_rejects_dates_and_nonsense() {
    assert_eq!(parse_retry_after("Wed, 21 Oct 2026 07:28:00 GMT"), None);
    assert_eq!(parse_retry_after("-3"), None);
    assert_eq!(parse_retry_after("NaN"), None);
    assert_eq!(parse_retry_after(""), None);
}

#[test]
fn truncate_never_splits_a_character() {
    // "कि" is 6 bytes in UTF-8; cutting at 4 must back off to 3.
    let s = "कि";
    assert_eq!(truncate(s, 4), "क");
    assert_eq!(truncate("abc", 10), "abc");
    assert_eq!(truncate("abcdef", 3), "abc");
}

#[test]
fn base_url_must_be_http() {
    let err = GroqClient::with_base_url(SecretString::from("k"), "ftp://x".into()).unwrap_err();
    assert!(matches!(err, LlmError::InvalidConfig(_)));
}

#[test]
fn trailing_slash_is_removed() {
    let c = GroqClient::with_base_url(SecretString::from("k"), "http://h/v1/".into()).unwrap();
    assert_eq!(c.base_url(), "http://h/v1");
}

#[test]
fn debug_output_hides_the_key() {
    let c = GroqClient::new(SecretString::from("gsk_supersecret")).unwrap();
    let shown = format!("{c:?}");
    assert!(!shown.contains("gsk_supersecret"), "{shown}");
}

#[test]
fn wire_body_leaves_out_unset_options() {
    let req = ChatRequest::new("m", vec![Message::user("q")], 64, 0.0);
    let body = WireRequest {
        model: &req.model,
        messages: &req.messages,
        max_completion_tokens: req.max_tokens,
        temperature: req.temperature,
        seed: req.seed,
        reasoning_effort: req.reasoning_effort.as_deref(),
    };
    let v = serde_json::to_value(&body).unwrap();
    assert_eq!(
        v,
        serde_json::json!({
            "model": "m",
            "messages": [{"role": "user", "content": "q"}],
            "max_completion_tokens": 64,
            "temperature": 0.0
        })
    );
}
