//! Groq Whisper over HTTP, against a local mock server.
#![expect(
    clippy::unwrap_used,
    reason = "a panic in a test helper is the failure message we want"
)]

use kisanroute_llm::whisper::{AudioClip, AudioFormat, SpeechToText, WhisperClient};
use kisanroute_llm::{LlmError, SecretString};
use serde_json::json;
use wiremock::matchers::{header, header_regex, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn client(server: &MockServer) -> SpeechToText {
    SpeechToText::Groq(
        WhisperClient::with_base_url(SecretString::from("gsk-test"), server.uri()).unwrap(),
    )
}

fn clip() -> AudioClip {
    AudioClip::new(b"RIFF....WAVEfmt fake".to_vec(), AudioFormat::Wav).unwrap()
}

#[tokio::test]
async fn transcribes_and_reads_duration_and_language() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/audio/transcriptions"))
        .and(header("authorization", "Bearer gsk-test"))
        .and(header_regex(
            "content-type",
            "^multipart/form-data; boundary=.+",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "text": "  gehun kab boye  ",
            "language": "hindi",
            "duration": 4.2
        })))
        .expect(1)
        .mount(&server)
        .await;
    let t = client(&server).transcribe(&clip()).await.unwrap();
    assert_eq!(t.text, "gehun kab boye");
    assert_eq!(t.language.as_deref(), Some("hindi"));
    assert!((t.duration_secs - 4.2).abs() < 1e-9);
    assert_eq!(t.model, "whisper-large-v3-turbo");
    // 4.2 s is billed as the 10 s minimum.
    assert!((t.cost_usd() - 10.0 / 3600.0 * 0.04).abs() < 1e-12);
}

#[tokio::test]
async fn missing_duration_fails_closed() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"text": "hi"})))
        .mount(&server)
        .await;
    let err = client(&server).transcribe(&clip()).await.unwrap_err();
    assert!(matches!(err, LlmError::Decode(_)), "{err}");
}

#[tokio::test]
async fn http_error_is_returned_without_the_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400).set_body_string("bad audio"))
        .mount(&server)
        .await;
    let err = client(&server).transcribe(&clip()).await.unwrap_err();
    assert_eq!(err.status(), Some(400));
    assert!(!err.to_string().contains("gsk-test"));
}
