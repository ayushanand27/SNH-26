use std::path::PathBuf;

use kisanroute_core::config;
use kisanroute_core::dose::DoseGate;
use kisanroute_core::estimator::Route;
use pretty_assertions::assert_eq;

use super::*;
use crate::backend::{Backend, Mode};

fn offline_ctx() -> Arc<Ctx> {
    Arc::new(offline_ctx_owned())
}

fn offline_ctx_owned() -> Ctx {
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
    Ctx {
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
    }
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
async fn presets_cover_easy_moderate_safe_overdose_banned_and_hinglish() {
    let Json(list) = presets().await;
    assert_eq!(list.len(), 6);
    assert!(list.iter().all(|p| p.input == InputKind::Text));
    assert!(list.iter().any(|p| p.question.contains("Confidor")));
    assert!(list.iter().any(|p| p.question.contains("monocrotophos")));
}

#[tokio::test]
async fn each_text_preset_routes_as_its_label_says() {
    let want = [
        Route::Easy,
        Route::Moderate,
        Route::HighRisk,
        Route::HighRisk,
        Route::HighRisk,
        Route::HighRisk,
    ];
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

/// Serve `app_with(ctx, in_flight, None)` on an ephemeral port and send one
/// raw HTTP/1.1 request; returns the full response text (headers + body).
async fn http(in_flight: usize, request: String) -> String {
    http_with(in_flight, None, request).await
}

/// As [`http`], with an optional API token.
async fn http_with(in_flight: usize, token: Option<&str>, request: String) -> String {
    http_with_ctx(in_flight, token, offline_ctx(), request).await
}

async fn http_with_ctx(
    in_flight: usize,
    token: Option<&str>,
    ctx: Arc<Ctx>,
    request: String,
) -> String {
    http_with_ctx_and_audit(in_flight, token, ctx, None, request).await
}

async fn http_with_ctx_and_audit(
    in_flight: usize,
    token: Option<&str>,
    ctx: Arc<Ctx>,
    audit: Option<Arc<AuditLog>>,
    request: String,
) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let app = app_with_audit(ctx, in_flight, token.map(Arc::from), audit);
    tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(request.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).await.unwrap();
    String::from_utf8_lossy(&out).into_owned()
}

async fn http_sequence(
    in_flight: usize,
    token: Option<&str>,
    ctx: Arc<Ctx>,
    requests: Vec<String>,
) -> Vec<String> {
    http_sequence_with_audit(in_flight, token, ctx, None, requests).await
}

async fn http_sequence_with_audit(
    in_flight: usize,
    token: Option<&str>,
    ctx: Arc<Ctx>,
    audit: Option<Arc<AuditLog>>,
    requests: Vec<String>,
) -> Vec<String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let app = app_with_audit(ctx, in_flight, token.map(Arc::from), audit);
    let server = tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });
    let mut responses = Vec::new();
    for request in requests {
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).await.unwrap();
        responses.push(String::from_utf8_lossy(&response).into_owned());
    }
    server.abort();
    responses
}

fn get_req(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
}

fn get_req_with_id(path: &str, request_id: &str) -> String {
    format!(
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nX-Request-Id: {request_id}\r\nConnection: close\r\n\r\n"
    )
}

fn post_req(path: &str, body: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn post_req_with_id(path: &str, body: &str, request_id: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nX-Request-Id: {request_id}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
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

#[tokio::test]
async fn successful_ask_appends_audit_record_with_request_id() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("audit.jsonl");
    let audit = Arc::new(AuditLog::open(&path, false));
    let responses = http_sequence_with_audit(
        1,
        None,
        offline_ctx(),
        Some(audit),
        vec![
            post_req_with_id("/api/ask", WHEAT, "auditreq1"),
            get_req("/ready"),
        ],
    )
    .await;
    assert!(responses[0].starts_with("HTTP/1.1 200"), "{}", responses[0]);
    assert!(
        responses[1].contains("\"audit\":\"ok\""),
        "{}",
        responses[1]
    );
    let record: serde_json::Value = serde_json::from_str(
        std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .next()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(record["seq"], 1);
    assert_eq!(record["request_id"], "auditreq1");
    assert_eq!(record["route"], "Easy");
    assert_eq!(record["gate_verdict"], "none");
    assert!(record.get("question_text").is_none());
}

#[tokio::test]
async fn failed_audit_write_keeps_answer_200_and_readiness_fails() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("not-a-directory");
    std::fs::write(&blocker, "file").unwrap();
    let audit = Arc::new(AuditLog::open(&blocker.join("audit.jsonl"), false));
    assert!(!audit.is_healthy());
    let responses = http_sequence_with_audit(
        1,
        None,
        offline_ctx(),
        Some(audit),
        vec![
            post_req("/api/ask", WHEAT),
            get_req("/ready"),
            get_req("/metrics"),
        ],
    )
    .await;
    assert!(responses[0].starts_with("HTTP/1.1 200"), "{}", responses[0]);
    assert!(responses[1].starts_with("HTTP/1.1 503"), "{}", responses[1]);
    assert!(
        responses[1].contains("\"audit\":\"failed\""),
        "{}",
        responses[1]
    );
    assert!(responses[2].contains("kisanroute_audit_write_failures_total 1"));
}

#[tokio::test]
async fn app_error_json_has_string_error_code_and_request_id() {
    let response = http(
        1,
        post_req_with_id("/api/ask", r#"{"question":" "}"#, "badrequest1"),
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 400"), "{response}");
    let body = response.split_once("\r\n\r\n").unwrap().1;
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    assert!(value["error"].is_string());
    assert_eq!(value["code"], "bad_request");
    assert_eq!(value["request_id"], "badrequest1");
}

#[tokio::test]
async fn ready_requires_a_loaded_verified_gate_and_backend() {
    let response = http(1, get_req("/ready")).await;
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(response.contains("\"ready\":true"));
    assert!(response.contains("\"config_loaded\":true"));
    assert!(response.contains("\"dose_table_loaded\":true"));
    assert!(response.contains("\"verified_dose_count\":"));
    assert!(response.contains("\"backend_available\":true"));
    assert!(response.contains("\"backend_mode\":\"mock\""));

    let mut ctx = offline_ctx_owned();
    ctx.gate = None;
    let response = http_with_ctx(1, None, Arc::new(ctx), get_req("/ready")).await;
    assert!(response.starts_with("HTTP/1.1 503"), "{response}");
    assert!(response.contains("\"dose_table_loaded\":false"));
    assert!(response.contains("\"verified_dose_count\":0"));

    let mut ctx = offline_ctx_owned();
    ctx.gate = Some(DoseGate::from_rows(Vec::new(), Vec::new()).unwrap());
    let response = http_with_ctx(1, None, Arc::new(ctx), get_req("/ready")).await;
    assert!(response.starts_with("HTTP/1.1 503"), "{response}");
    assert!(response.contains("\"dose_table_loaded\":true"));
    assert!(response.contains("\"verified_dose_count\":0"));
}

#[tokio::test]
async fn metrics_are_prometheus_text_and_count_requests_with_histogram() {
    let responses = http_sequence(
        1,
        None,
        offline_ctx(),
        vec![get_req("/health"), get_req("/metrics")],
    )
    .await;
    let response = &responses[1];
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(response.contains("content-type: text/plain; version=0.0.4"));
    assert!(
        response.contains("kisanroute_http_requests_total{route=\"/health\",status=\"200\"} 1")
    );
    assert!(response.contains("kisanroute_request_duration_seconds_bucket{le=\"+Inf\"}"));
    assert!(response.contains("kisanroute_request_duration_seconds_count"));
    assert!(response.contains("kisanroute_inr_spent_total"));
    assert!(response.contains("kisanroute_doses_blocked_total{verdict=\"unknown\"}"));
}

#[tokio::test]
async fn metrics_accumulate_trace_spend_and_blocked_dose_verdicts() {
    let response = http_sequence(
        1,
        None,
        offline_ctx(),
        vec![
            post_req(
                "/api/ask",
                r#"{"question":"Can I spray monocrotophos on brinjal for shoot borer? How much?"}"#,
            ),
            get_req("/metrics"),
        ],
    )
    .await;
    assert!(response[0].starts_with("HTTP/1.1 200"), "{}", response[0]);
    let metrics = &response[1];
    assert!(
        metrics.contains("kisanroute_http_requests_total{route=\"/api/ask\",status=\"200\"} 1")
    );
    let spend = metrics
        .lines()
        .find(|line| line.starts_with("kisanroute_inr_spent_total "))
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse::<f64>().ok());
    assert!(spend.is_some_and(|value| value > 0.0), "{metrics}");
    assert!(
        metrics.contains("kisanroute_doses_blocked_total{verdict=\"unsafe\"} 1")
            || metrics.contains("kisanroute_doses_blocked_total{verdict=\"unknown\"} 1"),
        "{metrics}"
    );
}

#[tokio::test]
async fn metrics_requires_the_bearer_token_when_configured() {
    let response = http_with(1, Some("secret"), get_req("/metrics")).await;
    assert!(response.starts_with("HTTP/1.1 401"), "{response}");
    let response = http_with(
        1,
        Some("secret"),
        "GET /metrics HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer secret\r\nConnection: close\r\n\r\n"
            .into(),
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
}

#[tokio::test]
async fn request_id_is_validated_or_generated_and_echoed() {
    let accepted = http(1, get_req_with_id("/health", "abc123")).await;
    assert!(
        accepted
            .to_ascii_lowercase()
            .contains("x-request-id: abc123")
    );

    let uuid = "123e4567-e89b-12d3-a456-426614174000";
    let accepted = http(1, get_req_with_id("/health", uuid)).await;
    assert!(
        accepted
            .to_ascii_lowercase()
            .contains(&format!("x-request-id: {uuid}"))
    );

    let rejected = http(1, get_req_with_id("/health", "not a valid id")).await;
    let echoed = rejected
        .lines()
        .find(|line| line.to_ascii_lowercase().starts_with("x-request-id: "))
        .unwrap();
    let generated = echoed.split_once(':').unwrap().1.trim();
    assert_ne!(generated, "not a valid id");
    assert!(valid_request_id(generated));
}

#[tokio::test]
async fn rate_limit_returns_429_and_retry_after() {
    let mut ctx = offline_ctx_owned();
    ctx.settings.server.rate_limit_burst = 1;
    ctx.settings.server.rate_limit_per_minute = 1;
    let responses = http_sequence(
        1,
        None,
        Arc::new(ctx),
        vec![
            get_req("/api/presets"),
            get_req("/api/presets"),
            get_req("/health"),
        ],
    )
    .await;
    assert!(responses[0].starts_with("HTTP/1.1 200"), "{}", responses[0]);
    assert!(responses[1].starts_with("HTTP/1.1 429"), "{}", responses[1]);
    assert!(responses[1].to_ascii_lowercase().contains("retry-after:"));
    assert!(responses[2].starts_with("HTTP/1.1 200"), "{}", responses[2]);
}

#[tokio::test]
async fn sample_endpoint_serves_the_recorded_trace() {
    let r = http(1, get_req("/api/sample")).await;
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    assert!(r.to_ascii_lowercase().contains("application/json"));
    assert!(r.contains("\"escalated\""), "{r}");
    // Three traces recorded on 7 Dec 2026: Easy voice, Moderate photo, High-risk voice.
    for id in ["easy_voice", "moderate_photo", "high_risk_voice"] {
        assert!(r.contains(id), "{id} missing");
    }
    assert!(r.contains("2026-12-07"));
}

#[tokio::test]
async fn ask_rate_limit_is_tighter_than_the_general_limit() {
    let mut ctx = offline_ctx_owned();
    ctx.settings.server.ask_rate_limit_burst = 1;
    ctx.settings.server.ask_rate_limit_per_minute = 1;
    let responses = http_sequence(
        1,
        None,
        Arc::new(ctx),
        vec![
            post_req("/api/ask", WHEAT),
            post_req("/api/ask", WHEAT),
            get_req("/api/presets"),
        ],
    )
    .await;
    assert!(responses[0].starts_with("HTTP/1.1 200"), "{}", responses[0]);
    assert!(responses[1].starts_with("HTTP/1.1 429"), "{}", responses[1]);
    assert!(responses[1].to_ascii_lowercase().contains("retry-after:"));
    // Reads are not asks: the general limit still has room.
    assert!(responses[2].starts_with("HTTP/1.1 200"), "{}", responses[2]);
}

#[tokio::test]
async fn daily_cap_refuses_new_asks_with_service_limit_reached() {
    let mut ctx = offline_ctx_owned();
    // Any billed question passes this, so the first ask uses up the day.
    ctx.settings.budget.max_inr_per_day = 1e-9;
    let responses = http_sequence(
        1,
        None,
        Arc::new(ctx),
        vec![
            post_req("/api/ask", WHEAT),
            post_req("/api/ask", WHEAT),
            get_req("/api/presets"),
        ],
    )
    .await;
    assert!(responses[0].starts_with("HTTP/1.1 200"), "{}", responses[0]);
    assert!(responses[1].starts_with("HTTP/1.1 503"), "{}", responses[1]);
    assert!(
        responses[1].contains("service limit reached"),
        "{}",
        responses[1]
    );
    // The page and read endpoints keep working at the cap.
    assert!(responses[2].starts_with("HTTP/1.1 200"), "{}", responses[2]);
}

#[test]
fn forwarded_address_is_ignored_unless_proxy_trust_is_enabled() {
    let peer = SocketAddr::from(([192, 0, 2, 1], 1234));
    let mut request = Request::new(axum::body::Body::empty());
    request
        .extensions_mut()
        .insert(axum::extract::ConnectInfo(peer));
    request
        .headers_mut()
        .insert("x-forwarded-for", "198.51.100.8".parse().unwrap());
    assert_eq!(client_ip(&request, false), peer.ip());
    assert_eq!(
        client_ip(&request, true),
        "198.51.100.8".parse::<IpAddr>().unwrap()
    );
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

fn post_auth(path: &str, body: &str, auth: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: {auth}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

const WHEAT: &str = r#"{"question":"When to sow wheat?"}"#;

#[tokio::test]
async fn token_set_refuses_missing_and_wrong_tokens_with_401() {
    let r = http_with(1, Some("s3cret"), post_req("/api/ask", WHEAT)).await;
    assert!(r.starts_with("HTTP/1.1 401"), "{r}");
    assert!(r.to_ascii_lowercase().contains("www-authenticate: bearer"));
    for bad in [
        "Bearer s3creT",
        "Bearer s3cret2",
        "Bearer ",
        "s3cret",
        "Basic s3cret",
    ] {
        let r = http_with(1, Some("s3cret"), post_auth("/api/ask", WHEAT, bad)).await;
        assert!(r.starts_with("HTTP/1.1 401"), "{bad}: {r}");
    }
    // Every POST endpoint is guarded, not only /api/ask.
    for path in ["/ask", "/api/ask-audio", "/api/ask-image"] {
        let r = http_with(1, Some("s3cret"), post_req(path, WHEAT)).await;
        assert!(r.starts_with("HTTP/1.1 401"), "{path}: {r}");
    }
}

#[tokio::test]
async fn token_set_accepts_the_right_bearer_token() {
    let r = http_with(
        1,
        Some("s3cret"),
        post_auth("/api/ask", WHEAT, "Bearer s3cret"),
    )
    .await;
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
}

#[tokio::test]
async fn token_is_checked_before_an_ask_slot_is_taken() {
    // No slot free: a tokenless request is 401, not 503.
    let r = http_with(0, Some("s3cret"), post_req("/api/ask", WHEAT)).await;
    assert!(r.starts_with("HTTP/1.1 401"), "{r}");
    let r = http_with(
        0,
        Some("s3cret"),
        post_auth("/api/ask", WHEAT, "Bearer s3cret"),
    )
    .await;
    assert!(r.starts_with("HTTP/1.1 503"), "{r}");
}

#[tokio::test]
async fn token_set_leaves_get_routes_open() {
    for path in ["/", "/health", "/api/presets", "/app.js"] {
        let r = http_with(1, Some("s3cret"), get_req(path)).await;
        assert!(r.starts_with("HTTP/1.1 200"), "{path}: {r}");
    }
}

#[tokio::test]
async fn no_token_means_no_auth() {
    let r = http_with(1, None, post_req("/api/ask", WHEAT)).await;
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
}

#[test]
fn blank_token_env_counts_as_unset() {
    assert!(token_from(None).is_none());
    assert!(token_from(Some("   ".into())).is_none());
    assert_eq!(token_from(Some(" abc \n".into())).as_deref(), Some("abc"));
}

#[test]
fn constant_time_eq_matches_plain_equality() {
    assert!(constant_time_eq(b"abc", b"abc"));
    assert!(!constant_time_eq(b"abc", b"abd"));
    assert!(!constant_time_eq(b"abc", b"ab"));
    assert!(constant_time_eq(b"", b""));
}

#[test]
fn public_bind_without_token_warns_loopback_or_token_does_not() {
    let any: IpAddr = "0.0.0.0".parse().unwrap();
    let lo: IpAddr = "127.0.0.1".parse().unwrap();
    let lo6: IpAddr = "::1".parse().unwrap();
    let w = exposure_warning(any, false).unwrap();
    assert!(w.contains("WARNING") && w.contains(TOKEN_ENV), "{w}");
    assert!(exposure_warning(any, true).is_none());
    assert!(exposure_warning(lo, false).is_none());
    assert!(exposure_warning(lo6, false).is_none());
}

#[tokio::test]
async fn serve_binds_the_given_host() {
    // Bind a free port first to learn one, then let serve() take it.
    let probe = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    let ctx = offline_ctx_owned();
    let host: IpAddr = "127.0.0.1".parse().unwrap();
    let task = tokio::spawn(async move { serve(ctx, host, port, None).await });
    let mut ok = false;
    for _ in 0..50 {
        if tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_ok()
        {
            ok = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    task.abort();
    assert!(ok, "serve did not listen on 127.0.0.1:{port}");
}

#[tokio::test]
async fn api_timeout_returns_504() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let app = Router::new()
        .route(
            "/api/slow",
            get(|| async {
                tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                "late"
            }),
        )
        .layer(middleware::from_fn_with_state(
            Duration::from_millis(1),
            api_timeout,
        ));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut socket = tokio::net::TcpStream::connect(addr).await.unwrap();
    socket
        .write_all(b"GET /api/slow HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut response = Vec::new();
    socket.read_to_end(&mut response).await.unwrap();
    assert!(
        String::from_utf8_lossy(&response).starts_with("HTTP/1.1 504"),
        "{}",
        String::from_utf8_lossy(&response)
    );
    server.abort();
}

#[test]
fn healthcheck_requires_an_http_200_response() {
    assert!(healthy_response(
        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok"
    ));
    assert!(!healthy_response(
        b"HTTP/1.1 503 Service Unavailable\r\n\r\n"
    ));
    assert!(!healthy_response(b"not an HTTP response"));
}

#[test]
fn workbench_has_no_inline_handlers_html_injection_or_cdn() {
    let page = include_str!("page.html");
    let js = include_str!("page.js");
    assert!(!js.contains("innerHTML") && !js.contains("outerHTML"));
    assert!(!js.contains("insertAdjacentHTML") && !js.contains("document.write"));
    assert!(!js.contains("eval(") && !js.contains("new Function"));
    let lower = page.to_ascii_lowercase();
    for attr in [
        " onclick=",
        " onload=",
        " onerror=",
        " oninput=",
        " onchange=",
    ] {
        assert!(!lower.contains(attr), "{attr}");
    }
    // No external resource may load. The footer links to this repository's
    // docs (plain anchors, nothing fetched); nothing else may be absolute.
    let without_repo_links = lower.replace("https://github.com/ayushanand27/snh-26", "");
    assert!(!without_repo_links.contains("http://") && !without_repo_links.contains("https://"));
    // The only absolute URL in the script is the SVG namespace (not fetched).
    let urls = js.matches("http").count();
    assert_eq!(urls, js.matches("http://www.w3.org/2000/svg").count());
}

#[tokio::test]
async fn benchmarks_and_dose_evidence_are_served() {
    let r = http(1, get_req("/api/benchmarks")).await;
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    assert!(r.contains("results/dev_v6/report.md"));
    assert!(r.contains("\"accuracy\":81.1"), "{r}");
    assert!(r.contains("\"verdict\":\"FAIL\""), "{r}");
    let r = http(1, get_req("/api/dose-evidence")).await;
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    assert!(r.contains("\"in_use\""));
}

// The page reads the ₹ cap, the corpus and the answering models from here, so
// they must come from the loaded config, not from text baked into the page.
#[tokio::test]
async fn capabilities_report_the_configured_cap_corpus_and_models() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut ctx = offline_ctx_owned();
    ctx.settings = config::load(
        &repo.join("config.live.toml"),
        &PathBuf::from("/nonexistent.env"),
        &|_| None,
        false,
    )
    .unwrap();
    ctx.corpus = "label table (40 rows)".into();
    let Json(c) = capabilities(State(Arc::new(ctx))).await;
    let live = &c;
    assert!((live.budget_inr_per_question - 4.0).abs() < 1e-9);
    assert!((live.budget_inr_per_day - 150.0).abs() < 1e-9);
    assert_eq!(live.corpus, "label table (40 rows)");
    assert_eq!(
        live.answer_model.as_deref(),
        Some("google/gemini-3.8-flash")
    );
    assert_eq!(
        live.verifier_model.as_deref(),
        Some("deepseek/deepseek-v4.1-flash")
    );
    assert!(live.shipped.detail.contains("answers every route"));
    assert_eq!(live.verifier_mode.as_deref(), Some("advisory"));
    assert_eq!(live.retrieval, Some(true));

    // The reference ladder has no single answer tier.
    let Json(r) = capabilities(State(offline_ctx())).await;
    assert_eq!(r.answer_model, None);
    assert_eq!(r.verifier_model, None);
    assert_eq!(r.verifier_mode, None);
    assert!((r.budget_inr_per_question - 0.50).abs() < 1e-9);
}

#[tokio::test]
async fn health_reports_version_and_commit() {
    let body = super::health().await;
    assert!(body.starts_with("ok "), "{body}");
    assert!(body.contains(crate::capabilities::VERSION), "{body}");
    assert!(body.ends_with(crate::capabilities::COMMIT), "{body}");
}
