use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use pretty_assertions::assert_eq;

use super::*;
use crate::mock::MockClient;
use crate::types::Message;

fn req(q: &str) -> ChatRequest {
    ChatRequest::new("m", vec![Message::user(q)], 16, 0.0)
}

/// A mock that counts calls and answers with the question text.
fn counting() -> (MockClient, Arc<AtomicU32>) {
    let calls = Arc::new(AtomicU32::new(0));
    let c = Arc::clone(&calls);
    let mock = MockClient::new(move |r| {
        c.fetch_add(1, Ordering::SeqCst);
        ChatResponse {
            content: r.last_user_text().to_string(),
            tokens_in: 5,
            tokens_out: 7,
            ms: 321.0,
            tokens_reasoning: None,
            cached: false,
        }
    });
    (mock, calls)
}

#[tokio::test]
async fn second_call_is_a_hit_with_original_ms() {
    let dir = tempfile::tempdir().unwrap();
    let (mock, calls) = counting();
    let cc = CachedClient::new(mock, dir.path().join("cache"));

    let first = cc.chat(&req("wheat")).await.unwrap();
    let second = cc.chat(&req("wheat")).await.unwrap();

    assert!(!first.cached);
    assert!(second.cached);
    assert_eq!(second.content, "wheat");
    assert!((second.ms - 321.0).abs() < 1e-9);
    assert_eq!((second.tokens_in, second.tokens_out), (5, 7));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn different_requests_get_different_files() {
    let dir = tempfile::tempdir().unwrap();
    let (mock, calls) = counting();
    let cc = CachedClient::new(mock, dir.path().to_path_buf());
    cc.chat(&req("wheat")).await.unwrap();
    cc.chat(&req("rice")).await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(cc.path_for(&req("wheat")).exists());
    assert!(cc.path_for(&req("rice")).exists());
}

#[tokio::test]
async fn no_temp_files_are_left_behind() {
    let dir = tempfile::tempdir().unwrap();
    let (mock, _) = counting();
    let cc = CachedClient::new(mock, dir.path().to_path_buf());
    cc.chat(&req("wheat")).await.unwrap();
    let names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec![format!("{}.json", req("wheat").cache_key())]);
}

#[tokio::test]
async fn corrupt_file_is_a_miss_and_gets_repaired() {
    let dir = tempfile::tempdir().unwrap();
    let (mock, calls) = counting();
    let cc = CachedClient::new(mock, dir.path().to_path_buf());
    std::fs::write(cc.path_for(&req("wheat")), "{ not json").unwrap();

    let first = cc.chat(&req("wheat")).await.unwrap();
    assert!(!first.cached);
    let second = cc.chat(&req("wheat")).await.unwrap();
    assert!(second.cached);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn inner_errors_are_not_cached() {
    let dir = tempfile::tempdir().unwrap();
    let mock = MockClient::from_fn(|_| Err(LlmError::Timeout));
    let cc = CachedClient::new(mock, dir.path().to_path_buf());
    assert!(matches!(cc.chat(&req("q")).await, Err(LlmError::Timeout)));
    assert!(!cc.path_for(&req("q")).exists());
}

#[tokio::test]
async fn cache_file_holds_request_and_response() {
    let dir = tempfile::tempdir().unwrap();
    let (mock, _) = counting();
    let cc = CachedClient::new(mock, dir.path().to_path_buf());
    cc.chat(&req("wheat")).await.unwrap();
    let text = std::fs::read_to_string(cc.path_for(&req("wheat"))).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["request"]["model"], "m");
    assert_eq!(v["response"]["content"], "wheat");
}
