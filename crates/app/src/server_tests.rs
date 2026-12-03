use std::path::PathBuf;

use kisanroute_core::config;
use kisanroute_core::dose::DoseGate;
use kisanroute_core::estimator::Route;
use pretty_assertions::assert_eq;

use super::*;
use crate::backend::{Backend, Mode};

fn offline_ctx() -> Arc<Ctx> {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let settings = config::load(
        &repo.join("config.toml"),
        &PathBuf::from("/nonexistent.env"),
        &|_| None,
        false,
    )
    .unwrap();
    let backend = Backend::new(Mode::Offline, false, &settings, &|_| None).unwrap();
    let gate = DoseGate::load(
        &repo.join("data/dose_table.csv"),
        &repo.join("data/aliases.csv"),
    )
    .and_then(|g| kisanroute_core::safety::verified_only(&g))
    .ok();
    Arc::new(Ctx {
        settings,
        backend,
        gate,
        index: None,
        corpus: "none".into(),
        run_id: "test".into(),
        log: None,
        stt: Some(kisanroute_llm::whisper::SpeechToText::Mock(
            kisanroute_llm::whisper::MockTranscriber::new(),
        )),
        vision: None,
        calibrated: Err("not configured in this test".into()),
    })
}

async fn ask_api(question: &str, input: InputKind, compare: bool) -> Result<ApiAskReply, AppError> {
    api_ask(
        State(offline_ctx()),
        Json(ApiAskBody {
            question: question.into(),
            input,
            compare_baseline: compare,
            policy: None,
        }),
    )
    .await
    .map(|Json(r)| r)
}

#[tokio::test]
async fn presets_cover_easy_moderate_brand_and_photo() {
    let Json(list) = presets().await;
    assert_eq!(list.len(), 4);
    assert!(list.iter().any(|p| p.input == InputKind::Image));
    assert!(list.iter().any(|p| p.question.contains("Confidor")));
}

#[tokio::test]
async fn each_text_preset_routes_as_its_label_says() {
    let want = [Route::Easy, Route::Moderate, Route::HighRisk];
    for (p, route) in PRESETS.iter().zip(want) {
        let r = ask_api(p.question, p.input, false).await.ok().unwrap();
        assert_eq!(r.routed.estimate.route, route, "{}", p.question);
        assert!(r.baseline.is_none());
    }
}

#[tokio::test]
async fn compare_baseline_adds_a_one_call_fixed_t3_trace() {
    let r = ask_api(PRESETS[0].question, InputKind::Text, true)
        .await
        .ok()
        .unwrap();
    let b = r.baseline.unwrap();
    assert_eq!(b.policy, "fixed:T3");
    assert_eq!(b.calls, 1);
}

#[tokio::test]
async fn photo_preset_fails_closed_without_a_baseline() {
    let r = ask_api("", InputKind::Image, true).await.ok().unwrap();
    assert_eq!(r.routed.calls, 0);
    assert!(r.baseline.is_none());
    assert!(!r.baseline_unsafe_dose_shown);
}

#[tokio::test]
async fn empty_text_question_is_a_bad_request() {
    let err = ask_api("   ", InputKind::Text, false).await.err().unwrap();
    assert_eq!(err.status_code(), StatusCode::BAD_REQUEST);
}

/// Serve `app_with_limit(ctx, in_flight)` on an ephemeral port and send one
/// raw HTTP/1.1 request; returns the full response text (headers + body).
async fn http(in_flight: usize, request: String) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let app = app_with_limit(offline_ctx(), in_flight);
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(request.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).await.unwrap();
    String::from_utf8_lossy(&out).into_owned()
}

fn get_req(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
}

fn post_req(path: &str, body: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[tokio::test]
async fn page_has_strict_csp_and_security_headers() {
    let r = http(1, get_req("/")).await.to_ascii_lowercase();
    assert!(r.starts_with("http/1.1 200"), "{r}");
    assert!(r.contains("content-security-policy: default-src 'none'; script-src 'self';"));
    assert!(r.contains("x-content-type-options: nosniff"));
    assert!(r.contains("x-frame-options: deny"));
    assert!(r.contains("referrer-policy: no-referrer"));
    // The script is external, so the CSP can forbid inline script.
    assert!(r.contains("<script src=\"/app.js\"></script>"));
    assert!(!r.contains("<script>"));
}

#[tokio::test]
async fn script_is_served_as_javascript() {
    let r = http(1, get_req("/app.js")).await.to_ascii_lowercase();
    assert!(r.starts_with("http/1.1 200"), "{r}");
    assert!(r.contains("content-type: text/javascript"));
    assert!(r.contains("const esc="));
}

#[test]
fn page_says_not_checked_when_no_judge_ran() {
    // Easy route: no judge, so model_confidence is absent. The page must not
    // show the bare final 1.00 as if it had been measured.
    let js = include_str!("page.js");
    assert!(js.contains("t.model_confidence==null"));
    assert!(js.contains("not checked"));
}

#[tokio::test]
async fn oversized_body_is_rejected_with_413() {
    let body = format!("{{\"question\":\"{}\"}}", "a".repeat(MAX_BODY_BYTES + 10));
    let r = http(1, post_req("/api/ask", &body)).await;
    assert!(r.starts_with("HTTP/1.1 413"), "{}", &r[..r.len().min(200)]);
}

#[tokio::test]
async fn ask_is_refused_with_503_when_no_slot_is_free() {
    let r = http(
        0,
        post_req("/api/ask", r#"{"question":"When to sow wheat?"}"#),
    )
    .await;
    assert!(r.starts_with("HTTP/1.1 503"), "{r}");
    assert!(r.to_ascii_lowercase().contains("cache-control: no-store"));
}

#[tokio::test]
async fn ask_runs_when_a_slot_is_free() {
    let r = http(
        1,
        post_req("/api/ask", r#"{"question":"When to sow wheat?"}"#),
    )
    .await;
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
}

fn ct(v: &str) -> axum::http::HeaderMap {
    let mut h = axum::http::HeaderMap::new();
    h.insert(axum::http::header::CONTENT_TYPE, v.parse().unwrap());
    h
}

#[tokio::test]
async fn audio_endpoint_transcribes_and_routes() {
    let body = axum::body::Bytes::from_static(b"When should I sow wheat in Punjab?");
    let r = api_ask_audio(
        State(offline_ctx()),
        Query(PolicyQuery::default()),
        ct("audio/webm;codecs=opus"),
        body,
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(r.routed.input, InputKind::Voice);
    assert!(r.routed.events[0].step.starts_with("Transcribe"));
    assert!(r.baseline.is_none());
}

#[tokio::test]
async fn audio_endpoint_refuses_non_audio_and_empty_bodies() {
    let e = api_ask_audio(
        State(offline_ctx()),
        Query(PolicyQuery::default()),
        ct("text/plain"),
        "hi".into(),
    )
    .await
    .err()
    .unwrap();
    assert_eq!(e.status_code(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let e = api_ask_audio(
        State(offline_ctx()),
        Query(PolicyQuery::default()),
        ct("audio/wav"),
        axum::body::Bytes::new(),
    )
    .await
    .err()
    .unwrap();
    assert_eq!(e.status_code(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn image_endpoint_without_vision_fails_closed() {
    let r = api_ask_image(
        State(offline_ctx()),
        Query(PolicyQuery::default()),
        ct("image/jpeg"),
        "leaf".into(),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(r.routed.calls, 0);
    assert_eq!(r.routed.input, InputKind::Image);
    let e = api_ask_image(
        State(offline_ctx()),
        Query(PolicyQuery::default()),
        ct("audio/wav"),
        "x".into(),
    )
    .await
    .err()
    .unwrap();
    assert_eq!(e.status_code(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
}
