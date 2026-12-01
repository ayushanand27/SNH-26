use pretty_assertions::assert_eq;

use super::*;

fn req() -> ChatRequest {
    ChatRequest::new(
        "openai/gpt-oss-20b",
        vec![
            Message::system("Be brief."),
            Message::user("Best time to sow wheat?"),
        ],
        256,
        0.0,
    )
}

#[test]
fn cache_key_is_stable_and_hex() {
    let k = req().cache_key();
    assert_eq!(k, req().cache_key());
    assert_eq!(k.len(), 64);
    assert!(k.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn every_field_changes_the_cache_key() {
    let base = req().cache_key();
    let mut r = req();
    r.model = "openai/gpt-oss-120b".into();
    assert!(r.cache_key() != base, "model");
    let mut r = req();
    r.messages.push(Message::user("and rice?"));
    assert!(r.cache_key() != base, "messages");
    let mut r = req();
    r.max_tokens = 512;
    assert!(r.cache_key() != base, "max_tokens");
    let mut r = req();
    r.temperature = 0.7;
    assert!(r.cache_key() != base, "temperature");
    assert!(
        req().with_reasoning_effort("low").cache_key() != base,
        "effort"
    );
    assert!(req().with_seed(1).cache_key() != base, "seed");
    assert!(
        req().with_seed(1).cache_key() != req().with_seed(2).cache_key(),
        "two samples"
    );
}

#[test]
fn last_user_text_skips_system_and_assistant() {
    let mut r = req();
    r.messages.push(Message::assistant("Nov"));
    assert_eq!(r.last_user_text(), "Best time to sow wheat?");
    let empty = ChatRequest::new("m", vec![Message::system("s")], 1, 0.0);
    assert_eq!(empty.last_user_text(), "");
}

#[test]
fn response_round_trips_through_json() {
    let r = ChatResponse {
        content: "Answer: B".into(),
        tokens_in: 10,
        tokens_out: 20,
        ms: 123.5,
        tokens_reasoning: None,
        cached: false,
    };
    let back: ChatResponse = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
    assert_eq!(back, r);
}

#[test]
fn prompt_bytes_counts_utf8_bytes_of_roles_and_contents() {
    // "system" 6 + "Be brief." 9 + "user" 4 + "Best time to sow wheat?" 23 = 42.
    assert_eq!(req().prompt_bytes(), 42);
    // Each Devanagari code point is 3 bytes in UTF-8: "user" 4 + 5 × 3 = 19.
    let hi = ChatRequest::new("m", vec![Message::user("गेहूं")], 1, 0.0);
    assert_eq!(hi.prompt_bytes(), 19);
}
