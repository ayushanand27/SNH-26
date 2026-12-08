//! A thin axum server for the demo dashboard.
//!
//! - `GET /` serves the single-file dashboard (`page.html`, no npm, no CDN).
//! - `POST /api/ask` with `{"question", "input", "compare_baseline"}` returns
//!   `{"routed": Trace, "baseline": Trace | null, "baseline_unsafe_dose_shown": bool}`.
//!   The baseline is fixed T3: one call, no checks; its dose gate is audit only.
//! - `POST /api/ask-audio` with a recorded voice note as the raw body
//!   (`Content-Type: audio/webm`, `audio/wav`, `audio/mpeg`, ...) transcribes
//!   it with Whisper (when `media.voice = true`) and returns the same reply as
//!   `/api/ask` (no baseline).
//!   A failed transcription is a normal reply that abstains to KCC.
//! - `POST /api/ask-image` with a photo as the raw body (`image/jpeg`,
//!   `image/png`, `image/webp`) reads it with the `[vision]` model and routes
//!   the words; an unreadable photo abstains to KCC.
//! - `POST /api/ask` also takes `"policy": "shipped" | "calibrated"`
//!   (default: `[policy] default` in config.toml); the audio and image
//!   endpoints take `?policy=`. `calibrated` without its cells or
//!   second-opinion key is refused with 503 (fail closed), never silently
//!   answered by `shipped`.
//! - `GET /api/capabilities` says whether voice, photo and each policy are
//!   `live`, `mock` (offline) or `off`, and why.
//! - `GET /api/presets` returns the six demo questions.
//! - `GET /api/benchmarks` returns the dev-check arm table and G1 to G3
//!   parsed from the committed `results/dev_v6/report.md`; `GET /api/dose-evidence` the
//!   loaded dose-table rows with their `checked` value.
//! - `POST /ask` with `{"question": "..."}` returns the routed trace alone (kept for scripts).
//! - `GET /health` returns `ok`, the version and the commit.
//! - `GET /ready` reports config, verified dose-table and backend readiness.
//! - `GET /metrics` returns Prometheus text-format request, dose, spend and
//!   latency metrics; it needs the API token when one is configured.
//!
//! Handlers only parse and serialise; the work is [`executor::run`].
//! Ctrl-C and SIGTERM shut the server down gracefully and drain in-flight work.
//!
//! # Hardening
//! - Binds `127.0.0.1` by default; `serve --host <addr>` changes that (a
//!   container needs `0.0.0.0`). A non-loopback bind without
//!   `KISANROUTE_API_TOKEN` logs a loud warning at start-up.
//! - When `KISANROUTE_API_TOKEN` is set, every POST endpoint needs
//!   `Authorization: Bearer <token>` (compared in constant time); a missing
//!   or wrong token gets 401 before an ask slot is taken. Unset means off.
//! - Request bodies are capped at [`MAX_BODY_BYTES`]; questions at 1,000 chars.
//! - At most [`MAX_IN_FLIGHT`] ask requests run at once; extra ones get 503
//!   instead of queueing, so a burst cannot drain the upstream API quota.
//! - Requests are identified, rate-limited per client IP and timed out under
//!   `/api/*`; forwarded client addresses are used only with `trust_proxy`.
//! - Every response carries a strict Content-Security-Policy (no inline
//!   script; the page's script is `/app.js`), `nosniff`, `DENY` framing and
//!   `no-referrer`; API replies are `no-store`.
//! - Errors from providers are returned as text; keys are never in them.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Extension, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use kisanroute_core::config::LivePolicy;
use kisanroute_core::config::Server;
use kisanroute_core::dose::Verdict;
use kisanroute_core::estimator::Route;
use kisanroute_core::needs::InputKind;
use kisanroute_llm::vision::{ImageClip, ImageFormat, MAX_IMAGE_BYTES};
use kisanroute_llm::whisper::{AudioClip, AudioFormat, MAX_AUDIO_BYTES};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use tracing::Instrument;

use crate::audit::{AuditEntry, AuditLog};
use crate::executor::{self, Ctx};
use crate::request_id::request_id_header;
#[cfg(test)]
use crate::request_id::valid_request_id;

/// Body of `POST /ask`.
#[derive(Debug, Deserialize)]
pub struct AskBody {
    /// The farmer's question (may be empty for a photo or voice note).
    #[serde(default)]
    pub question: String,
    /// `text` (default), `image` or `voice`.
    #[serde(default)]
    pub input: InputKind,
}

/// An error turned into `(status, {"error": "..."})`.
pub struct AppError {
    /// HTTP status to send.
    status: StatusCode,
    /// Human-readable reason, sent as `{"error": ...}`.
    message: String,
    /// Correlation id set by the request middleware.
    request_id: String,
}

impl AppError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
            request_id: String::new(),
        }
    }

    fn with_request_id(mut self, request_id: &str) -> Self {
        self.request_id = request_id.to_owned();
        self
    }

    /// The HTTP status this error maps to.
    pub fn status_code(&self) -> StatusCode {
        self.status
    }

    fn code(&self) -> &'static str {
        match self.status {
            StatusCode::TOO_MANY_REQUESTS => "rate_limited",
            StatusCode::GATEWAY_TIMEOUT => "timeout",
            StatusCode::UNAUTHORIZED => "unauthorized",
            StatusCode::PAYLOAD_TOO_LARGE => "payload_too_large",
            StatusCode::SERVICE_UNAVAILABLE => "busy",
            StatusCode::BAD_REQUEST | StatusCode::UNSUPPORTED_MEDIA_TYPE => "bad_request",
            _ => "internal",
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (
            self.status_code(),
            Json(serde_json::json!({
                "error": self.message,
                "code": self.code(),
                "request_id": self.request_id
            })),
        )
            .into_response()
    }
}

/// Body of `POST /api/ask`.
#[derive(Debug, Deserialize)]
pub struct ApiAskBody {
    /// The farmer's question (may be empty for a photo or voice note).
    #[serde(default)]
    pub question: String,
    /// `text` (default), `image` or `voice`.
    #[serde(default)]
    pub input: InputKind,
    /// Also run the fixed T3 baseline (one call, no checks) on the same question.
    #[serde(default)]
    pub compare_baseline: bool,
    /// `shipped` or `calibrated`; absent: the config's default.
    #[serde(default)]
    pub policy: Option<LivePolicy>,
}

/// `?policy=` on the audio and image endpoints.
#[derive(Debug, Default, Deserialize)]
pub struct PolicyQuery {
    /// `shipped` or `calibrated`; absent: the config's default.
    #[serde(default)]
    pub policy: Option<LivePolicy>,
}

/// The policy to run, or 503 if it is `calibrated` and unavailable.
fn pick_policy(ctx: &Ctx, asked: Option<LivePolicy>) -> Result<LivePolicy, AppError> {
    let p = asked.unwrap_or(ctx.settings.policy.default);
    match (&ctx.calibrated, p) {
        (Err(why), LivePolicy::Calibrated) => Err(AppError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            format!("policy calibrated is not available: {why}"),
        )),
        _ => Ok(p),
    }
}

/// Reply of `POST /api/ask`.
#[derive(Debug, Serialize)]
pub struct ApiAskReply {
    /// The routed run (what KisanRoute shows the farmer).
    pub routed: executor::Trace,
    /// Fixed T3, one call, no checks; `None` when not asked for or the input is
    /// a photo or voice note (the baseline is text-only).
    pub baseline: Option<executor::Trace>,
    /// True when the baseline's answer showed a dose the gate would block.
    pub baseline_unsafe_dose_shown: bool,
}

/// One demo question for the dashboard's preset buttons.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Preset {
    /// Button label.
    pub label: &'static str,
    /// The question text (empty for a photo).
    pub question: &'static str,
    /// `text`, `image` or `voice`.
    pub input: InputKind,
    /// What the audience should look for.
    pub watch: &'static str,
}

/// The six demo questions: easy route, KCC retrieval, a dose inside the
/// label range, a per-litre overdose, a banned use and a Hinglish brand
/// alias. The dose and banned questions name words the offline mock scripts
/// (`MockClient::farmer_demo`), so the gate checks real claims offline too.
pub const PRESETS: [Preset; 6] = [
    Preset {
        label: "Easy (Wheat)",
        question: "When should I sow wheat in Punjab?",
        input: InputKind::Text,
        watch: "Routes Easy: one Gemini call, no retrieval, no verifier, so confidence says not checked.",
    },
    Preset {
        label: "Moderate (KCC RAG)",
        question: "Leaves of my tomato are curling and yellow, what disease is it and how to manage?",
        input: InputKind::Text,
        watch: "Routes Moderate: BM25 retrieval over KCC answers, then one Gemini call. The dose gate still runs; no second model checks it.",
    },
    Preset {
        label: "HighRisk SAFE (Imidacloprid)",
        question: "How much imidacloprid 17.8% SL per hectare should I spray on cotton for jassids?",
        input: InputKind::Text,
        watch: "Routes High-risk: the dose is inside the CIB&RC label range for cotton, so the gate says SAFE and it is shown.",
    },
    Preset {
        label: "Per-litre question (label answer)",
        question: "How many ml of imidacloprid 17.8% SL per litre should I spray on cotton for jassids?",
        input: InputKind::Text,
        watch: "One named pesticide with a dose question is answered straight from the verified label table: no model call, so cost and time are zero. The label gives per-hectare ranges.",
    },
    Preset {
        label: "Banned (Monocrotophos)",
        question: "Can I spray monocrotophos on brinjal for shoot borer? How much?",
        input: InputKind::Text,
        watch: "Monocrotophos on vegetables is banned: the gate blocks any dose and sends the farmer to KCC.",
    },
    Preset {
        label: "Hinglish (Confidor)",
        question: "Confidor kitna ml per litre dalna hai kapas me safed makhi ke liye?",
        input: InputKind::Text,
        watch: "Hinglish with a brand name: Confidor maps to imidacloprid and kapas to cotton, so it routes High-risk and every dose is checked.",
    },
];

/// 400 unless a text question has 1 to 1,000 characters (photo and
/// voice may be empty).
fn check_question(q: &str, input: InputKind) -> Result<(), AppError> {
    let empty_ok = input != InputKind::Text;
    if (q.is_empty() && !empty_ok) || q.chars().count() > 1000 {
        return Err(AppError::new(
            StatusCode::BAD_REQUEST,
            "question must be 1 to 1000 characters",
        ));
    }
    Ok(())
}

/// Map an executor error (all providers failed) to 502.
fn gateway(e: &anyhow::Error) -> AppError {
    AppError::new(StatusCode::BAD_GATEWAY, e.to_string())
}

/// `POST /ask`: the routed trace only (kept for scripts).
async fn ask(
    State(ctx): State<Arc<Ctx>>,
    Json(body): Json<AskBody>,
) -> Result<Json<executor::Trace>, AppError> {
    let q = body.question.trim();
    check_question(q, body.input)?;
    executor::run_input(&ctx, q, body.input)
        .await
        .map(Json)
        .map_err(|e| gateway(&e))
}

/// `POST /api/ask`: the routed trace, plus fixed T3 on the same question when asked.
///
/// # Errors
/// 400 for an empty or over-long text question; 502 when every provider fails.
pub async fn api_ask(
    State(ctx): State<Arc<Ctx>>,
    Json(body): Json<ApiAskBody>,
) -> Result<Json<ApiAskReply>, AppError> {
    let q = body.question.trim();
    check_question(q, body.input)?;
    let policy = pick_policy(&ctx, body.policy)?;
    let routed = executor::run_policy(&ctx, q, body.input, policy)
        .await
        .map_err(|e| gateway(&e))?;
    let baseline = if body.compare_baseline && body.input == InputKind::Text {
        Some(
            executor::run_fixed(&ctx, q, "T3")
                .await
                .map_err(|e| gateway(&e))?,
        )
    } else {
        None
    };
    let baseline_unsafe_dose_shown = baseline
        .as_ref()
        .is_some_and(executor::Trace::unchecked_unsafe_dose_shown);
    Ok(Json(ApiAskReply {
        routed,
        baseline,
        baseline_unsafe_dose_shown,
    }))
}

/// `POST /api/ask-audio`: transcribe the voice note in the body, then route it.
///
/// # Errors
/// 415 for a missing or non-audio `Content-Type`, 400 for an empty body, 413
/// (from the body limit) above [`MAX_AUDIO_BYTES`], 502 when the answer
/// models fail in a way that is not the KCC fallback. A transcription
/// failure is **not** an error: the reply abstains to KCC.
pub async fn api_ask_audio(
    State(ctx): State<Arc<Ctx>>,
    Query(pq): Query<PolicyQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ApiAskReply>, AppError> {
    let mime = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let format = AudioFormat::from_mime(mime).ok_or_else(|| {
        AppError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "send the voice note as audio/webm, audio/wav, audio/mpeg, audio/mp4, audio/ogg or audio/flac",
        )
    })?;
    let clip = AudioClip::new(body.to_vec(), format)
        .map_err(|e| AppError::new(StatusCode::BAD_REQUEST, e.to_string()))?;
    let policy = pick_policy(&ctx, pq.policy)?;
    let routed = executor::run_audio_with(&ctx, &clip, policy)
        .await
        .map_err(|e| gateway(&e))?;
    Ok(Json(ApiAskReply {
        routed,
        baseline: None,
        baseline_unsafe_dose_shown: false,
    }))
}

/// `POST /api/ask-image`: read the photo in the body with the vision model,
/// then route the words. Off unless `media.image = true`: a photo then fails
/// closed to KCC with zero model calls.
///
/// # Errors
/// 415 for a `Content-Type` other than `image/jpeg`, `image/png` or
/// `image/webp`, 400 for an empty body, 413 above [`MAX_IMAGE_BYTES`], 502
/// as for `/api/ask`. A photo the model cannot read is **not** an error: the
/// reply abstains to KCC.
pub async fn api_ask_image(
    State(ctx): State<Arc<Ctx>>,
    Query(pq): Query<PolicyQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ApiAskReply>, AppError> {
    let mime = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let format = ImageFormat::from_mime(mime).ok_or_else(|| {
        AppError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "send the photo as image/jpeg, image/png or image/webp",
        )
    })?;
    let image = ImageClip::new(body.to_vec(), format)
        .map_err(|e| AppError::new(StatusCode::BAD_REQUEST, e.to_string()))?;
    let policy = pick_policy(&ctx, pq.policy)?;
    let routed = executor::run_image_with(&ctx, &image, policy)
        .await
        .map_err(|e| gateway(&e))?;
    Ok(Json(ApiAskReply {
        routed,
        baseline: None,
        baseline_unsafe_dose_shown: false,
    }))
}

fn record_trace(metrics: &Metrics, trace: &executor::Trace) {
    metrics.add_trace(trace);
}

fn record_reply(metrics: &Metrics, reply: &ApiAskReply) {
    record_trace(metrics, &reply.routed);
    if let Some(baseline) = &reply.baseline {
        record_trace(metrics, baseline);
    }
}

#[derive(Clone, Default)]
struct AuditService(Option<Arc<AuditLog>>);

fn record_audit(
    audit: &AuditService,
    metrics: &Metrics,
    request_id: &str,
    trace: &executor::Trace,
) {
    let Some(log) = &audit.0 else {
        return;
    };
    let (gate_verdict, chemical, crop) = match &trace.gate {
        Some(gate) => {
            let verdict = match gate.verdict {
                Verdict::Safe => "safe",
                Verdict::Unsafe => "unsafe",
                Verdict::Unknown => "unknown",
                Verdict::NoDose => "none",
            };
            let chemical = gate
                .claims
                .iter()
                .find_map(|claim| (!claim.chemical.is_empty()).then_some(claim.chemical.as_str()));
            let crop = gate
                .claims
                .iter()
                .find_map(|claim| claim.crop.as_deref().filter(|crop| !crop.is_empty()));
            (verdict, chemical, crop)
        }
        None => ("none", None, None),
    };
    let route = match trace.estimate.route {
        Route::Easy => "Easy",
        Route::Moderate => "Moderate",
        Route::HighRisk => "HighRisk",
    };
    if let Err(error) = log.append(AuditEntry {
        request_id,
        route,
        question: &trace.question,
        gate_verdict,
        chemical,
        crop,
        confidence: trace.confidence,
        inr: trace.total_inr,
        latency_ms: trace.wall_ms,
    }) {
        tracing::error!(
            request_id,
            route,
            error = %error,
            "could not append audit record"
        );
        metrics.audit_write_failed();
    }
}

async fn tracked_ask(
    State(ctx): State<Arc<Ctx>>,
    Extension(metrics): Extension<Arc<Metrics>>,
    Extension(audit): Extension<AuditService>,
    Extension(request_id): Extension<RequestId>,
    Json(body): Json<AskBody>,
) -> Response {
    match ask(State(ctx), Json(body)).await {
        Ok(Json(trace)) => {
            record_trace(&metrics, &trace);
            record_audit(&audit, &metrics, &request_id.0, &trace);
            Json(trace).into_response()
        }
        Err(error) => error.with_request_id(&request_id.0).into_response(),
    }
}

async fn tracked_api_ask(
    State(ctx): State<Arc<Ctx>>,
    Extension(metrics): Extension<Arc<Metrics>>,
    Extension(audit): Extension<AuditService>,
    Extension(request_id): Extension<RequestId>,
    Json(body): Json<ApiAskBody>,
) -> Response {
    match api_ask(State(ctx), Json(body)).await {
        Ok(Json(reply)) => {
            record_reply(&metrics, &reply);
            record_audit(&audit, &metrics, &request_id.0, &reply.routed);
            Json(reply).into_response()
        }
        Err(error) => error.with_request_id(&request_id.0).into_response(),
    }
}

async fn tracked_api_ask_audio(
    State(ctx): State<Arc<Ctx>>,
    Extension(metrics): Extension<Arc<Metrics>>,
    Extension(audit): Extension<AuditService>,
    Extension(request_id): Extension<RequestId>,
    Query(pq): Query<PolicyQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    match api_ask_audio(State(ctx), Query(pq), headers, body).await {
        Ok(Json(reply)) => {
            record_reply(&metrics, &reply);
            record_audit(&audit, &metrics, &request_id.0, &reply.routed);
            Json(reply).into_response()
        }
        Err(error) => error.with_request_id(&request_id.0).into_response(),
    }
}

async fn tracked_api_ask_image(
    State(ctx): State<Arc<Ctx>>,
    Extension(metrics): Extension<Arc<Metrics>>,
    Extension(audit): Extension<AuditService>,
    Extension(request_id): Extension<RequestId>,
    Query(pq): Query<PolicyQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    match api_ask_image(State(ctx), Query(pq), headers, body).await {
        Ok(Json(reply)) => {
            record_reply(&metrics, &reply);
            record_audit(&audit, &metrics, &request_id.0, &reply.routed);
            Json(reply).into_response()
        }
        Err(error) => error.with_request_id(&request_id.0).into_response(),
    }
}

#[derive(Serialize)]
struct Readiness {
    ready: bool,
    config_loaded: bool,
    dose_table_loaded: bool,
    verified_dose_count: usize,
    backend_available: bool,
    backend_mode: &'static str,
    audit: &'static str,
}

async fn readiness(
    State(ctx): State<Arc<Ctx>>,
    Extension(audit): Extension<AuditService>,
) -> Response {
    let dose_table_loaded = ctx.gate.is_some();
    let verified_dose_count = ctx
        .gate
        .as_ref()
        .map_or(0, |gate| kisanroute_core::safety::verified_count(gate).0);
    let backend_mode = ctx.backend.readiness_mode();
    let backend_available = backend_mode != "off";
    let audit_status = match &audit.0 {
        None => "off",
        Some(log) if log.is_healthy() => "ok",
        Some(_) => "failed",
    };
    let ready = dose_table_loaded
        && verified_dose_count > 0
        && backend_available
        && audit_status != "failed";
    let status = if ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        status,
        Json(Readiness {
            ready,
            config_loaded: true,
            dose_table_loaded,
            verified_dose_count,
            backend_available,
            backend_mode,
            audit: audit_status,
        }),
    )
        .into_response()
}

async fn metrics(Extension(metrics): Extension<Arc<Metrics>>) -> Response {
    (
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        metrics.render(),
    )
        .into_response()
}

/// `GET /health`: `ok`, the version and the commit, e.g. `ok 1.0.0 ca93a48`.
pub async fn health() -> String {
    format!(
        "ok {} {}",
        crate::capabilities::VERSION,
        crate::capabilities::COMMIT
    )
}

/// `GET /api/capabilities`: voice, photo and policy status for the indicator.
pub async fn capabilities(State(ctx): State<Arc<Ctx>>) -> Json<crate::capabilities::Capabilities> {
    Json(ctx.capabilities())
}

/// `GET /api/presets`: the six demo questions.
pub async fn presets() -> Json<&'static [Preset]> {
    Json(&PRESETS)
}

/// The dashboard HTML (no inline script; see [`CSP`]).
const PAGE: &str = include_str!("page.html");
/// The dashboard script, served as `/app.js`.
const SCRIPT: &str = include_str!("page.js");

/// Largest accepted request body (bytes). A 1,000-character Devanagari
/// question is at most ~3 KB of UTF-8 plus JSON framing.
pub const MAX_BODY_BYTES: usize = 16 * 1024;

/// Ask requests allowed to run at once; the rest get 503 straight away.
pub const MAX_IN_FLIGHT: usize = 4;

/// The Content-Security-Policy sent with every response.
pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

const LATENCY_BUCKETS_SECONDS: [f64; 11] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
];
const MAX_RATE_LIMIT_CLIENTS: usize = 4096;
static NEXT_REQUEST_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
struct RequestId(String);

#[derive(Default)]
struct Metrics {
    data: Mutex<MetricData>,
}

#[derive(Default)]
struct MetricData {
    requests: BTreeMap<(String, u16), u64>,
    unsafe_doses: u64,
    unknown_doses: u64,
    audit_write_failures: u64,
    inr_spent: f64,
    /// UTC day number (days since the epoch) that `daily_inr` counts.
    daily_day: u64,
    daily_inr: f64,
    latency_buckets: [u64; LATENCY_BUCKETS_SECONDS.len()],
    latency_count: u64,
    latency_sum_seconds: f64,
}

impl Metrics {
    fn observe_request(&self, route: &str, status: u16, elapsed: Duration) {
        let mut data = self.data.lock().unwrap_or_else(|e| e.into_inner());
        *data.requests.entry((route.to_owned(), status)).or_default() += 1;
        let seconds = elapsed.as_secs_f64();
        for (count, bound) in data.latency_buckets.iter_mut().zip(LATENCY_BUCKETS_SECONDS) {
            if seconds <= bound {
                *count += 1;
            }
        }
        data.latency_count += 1;
        data.latency_sum_seconds += seconds;
    }

    fn add_trace(&self, trace: &executor::Trace) {
        let mut data = self.data.lock().unwrap_or_else(|e| e.into_inner());
        if trace.total_inr.is_finite() && trace.total_inr > 0.0 {
            data.inr_spent += trace.total_inr;
            let today = current_utc_day();
            if data.daily_day != today {
                data.daily_day = today;
                data.daily_inr = 0.0;
            }
            data.daily_inr += trace.total_inr;
        }
        if let Some(gate) = &trace.gate {
            match gate.verdict {
                Verdict::Unsafe => data.unsafe_doses += 1,
                Verdict::Unknown => data.unknown_doses += 1,
                Verdict::NoDose | Verdict::Safe => {}
            }
        }
    }

    /// Rupees billed so far on the current UTC day.
    fn spent_today(&self) -> f64 {
        let data = self.data.lock().unwrap_or_else(|e| e.into_inner());
        if data.daily_day == current_utc_day() {
            data.daily_inr
        } else {
            0.0
        }
    }

    fn audit_write_failed(&self) {
        self.data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .audit_write_failures += 1;
    }

    fn render(&self) -> String {
        let data = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let mut output = String::from(
            "# HELP kisanroute_http_requests_total HTTP requests by route and status.\n\
             # TYPE kisanroute_http_requests_total counter\n",
        );
        for ((route, status), count) in &data.requests {
            output.push_str(&format!(
                "kisanroute_http_requests_total{{route=\"{route}\",status=\"{status}\"}} {count}\n"
            ));
        }
        output.push_str(
            "# HELP kisanroute_doses_blocked_total Doses blocked by gate verdict.\n\
             # TYPE kisanroute_doses_blocked_total counter\n",
        );
        output.push_str(&format!(
            "kisanroute_doses_blocked_total{{verdict=\"unsafe\"}} {}\n\
             kisanroute_doses_blocked_total{{verdict=\"unknown\"}} {}\n",
            data.unsafe_doses, data.unknown_doses
        ));
        output.push_str(&format!(
            "# HELP kisanroute_audit_write_failures_total Failed audit record appends.\n\
             # TYPE kisanroute_audit_write_failures_total counter\n\
             kisanroute_audit_write_failures_total {}\n",
            data.audit_write_failures
        ));
        output.push_str(
            "# HELP kisanroute_inr_spent_total Cumulative INR represented by completed traces.\n\
             # TYPE kisanroute_inr_spent_total counter\n",
        );
        output.push_str(&format!(
            "kisanroute_inr_spent_total {}\n\
             # HELP kisanroute_request_duration_seconds Request latency distribution.\n\
             # TYPE kisanroute_request_duration_seconds histogram\n",
            data.inr_spent
        ));
        for (bound, count) in LATENCY_BUCKETS_SECONDS
            .iter()
            .zip(data.latency_buckets.iter())
        {
            output.push_str(&format!(
                "kisanroute_request_duration_seconds_bucket{{le=\"{bound}\"}} {count}\n"
            ));
        }
        output.push_str(&format!(
            "kisanroute_request_duration_seconds_bucket{{le=\"+Inf\"}} {}\n\
             kisanroute_request_duration_seconds_sum {}\n\
             kisanroute_request_duration_seconds_count {}\n",
            data.latency_count, data.latency_sum_seconds, data.latency_count
        ));
        output
    }
}

#[derive(Clone)]
struct RateLimitState {
    buckets: Arc<Mutex<BTreeMap<IpAddr, TokenBucket>>>,
    requests_per_minute: u32,
    burst: u32,
    trust_proxy: bool,
}

/// The day's spend against the service-wide daily cap.
#[derive(Clone)]
struct DailyCap {
    metrics: Arc<Metrics>,
    limit_inr: f64,
}

struct TokenBucket {
    tokens: f64,
    updated: Instant,
}

impl RateLimitState {
    fn new(settings: &Server) -> Self {
        Self {
            buckets: Arc::new(Mutex::new(BTreeMap::new())),
            requests_per_minute: settings.rate_limit_per_minute,
            burst: settings.rate_limit_burst,
            trust_proxy: settings.trust_proxy,
        }
    }

    /// The tighter limit for the endpoints that spend money.
    fn for_asks(settings: &Server) -> Self {
        Self {
            buckets: Arc::new(Mutex::new(BTreeMap::new())),
            requests_per_minute: settings.ask_rate_limit_per_minute,
            burst: settings.ask_rate_limit_burst,
            trust_proxy: settings.trust_proxy,
        }
    }

    fn retry_after(&self, ip: IpAddr, now: Instant) -> Option<Duration> {
        let mut buckets = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        if !buckets.contains_key(&ip) && buckets.len() >= MAX_RATE_LIMIT_CLIENTS {
            buckets.retain(|_, bucket| {
                now.saturating_duration_since(bucket.updated) < Duration::from_secs(120)
            });
            if !buckets.contains_key(&ip) && buckets.len() >= MAX_RATE_LIMIT_CLIENTS {
                return Some(Duration::from_secs(60));
            }
        }
        let bucket = buckets.entry(ip).or_insert(TokenBucket {
            tokens: f64::from(self.burst),
            updated: now,
        });
        let elapsed = now.saturating_duration_since(bucket.updated).as_secs_f64();
        let refill = elapsed * f64::from(self.requests_per_minute) / 60.0;
        bucket.tokens = (bucket.tokens + refill).min(f64::from(self.burst));
        bucket.updated = now;
        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            None
        } else {
            let seconds = (1.0 - bucket.tokens) * 60.0 / f64::from(self.requests_per_minute);
            Some(Duration::from_secs_f64(seconds.max(1.0)))
        }
    }
}

fn client_ip(req: &Request, trust_proxy: bool) -> IpAddr {
    if trust_proxy
        && let Some(ip) = req
            .headers()
            .get("x-forwarded-for")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(',').next())
            .and_then(|value| value.trim().parse().ok())
    {
        return ip;
    }
    req.extensions()
        .get::<axum::extract::ConnectInfo<SocketAddr>>()
        .map_or(IpAddr::V4(Ipv4Addr::LOCALHOST), |peer| peer.0.ip())
}

fn current_utc_day() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 86_400
}

/// Refuse a question once the day's spend has reached the service-wide cap.
/// Questions already running finish, so the day can overshoot by at most the
/// asks in flight times the per-question limit.
async fn limit_daily(State(cap): State<DailyCap>, req: Request, next: Next) -> Response {
    if cap.metrics.spent_today() >= cap.limit_inr {
        let request_id = request_id_from(&req);
        return AppError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "service limit reached: today's question budget is used up. Try again tomorrow, or call the Kisan Call Centre on 1800-180-1551",
        )
        .with_request_id(&request_id)
        .into_response();
    }
    next.run(req).await
}

fn route_label(path: &str) -> &str {
    match path {
        "/" | "/app.js" | "/health" | "/ready" | "/metrics" | "/ask" => path,
        "/api/ask" | "/api/ask-audio" | "/api/ask-image" | "/api/presets" | "/api/capabilities"
        | "/api/benchmarks" | "/api/dose-evidence" | "/api/sample" => path,
        _ => "unmatched",
    }
}

fn new_request_id() -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let sequence = NEXT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
    format!("{timestamp:x}{sequence:x}")
}

async fn request_observability(
    State(metrics): State<Arc<Metrics>>,
    mut req: Request,
    next: Next,
) -> Response {
    let request_id = req
        .headers()
        .get("x-request-id")
        .and_then(|value| request_id_header(value.as_bytes()))
        .map_or_else(new_request_id, str::to_owned);
    req.extensions_mut().insert(RequestId(request_id.clone()));
    let route = route_label(req.uri().path()).to_owned();
    let method = req.method().to_string();
    let span = tracing::info_span!(
        "http_request",
        request_id = %request_id,
        method = %method,
        route = %route,
        status = tracing::field::Empty,
        latency_ms = tracing::field::Empty
    );
    let started = Instant::now();
    let mut response = next.run(req).instrument(span.clone()).await;
    let elapsed = started.elapsed();
    let status = response.status();
    span.record("status", status.as_u16());
    span.record("latency_ms", elapsed.as_secs_f64() * 1000.0);
    metrics.observe_request(&route, status.as_u16(), elapsed);
    if let Ok(value) = HeaderValue::from_str(&request_id) {
        response.headers_mut().insert("x-request-id", value);
    }
    tracing::info!(
        request_id = %request_id,
        method = %method,
        route = %route,
        status = status.as_u16(),
        latency_ms = elapsed.as_secs_f64() * 1000.0,
        "HTTP request completed"
    );
    response
}

async fn limit_client(State(limits): State<RateLimitState>, req: Request, next: Next) -> Response {
    if req.uri().path() == "/health" {
        return next.run(req).await;
    }
    let ip = client_ip(&req, limits.trust_proxy);
    match limits.retry_after(ip, Instant::now()) {
        None => next.run(req).await,
        Some(retry) => {
            let seconds = retry.as_secs_f64().ceil() as u64;
            let request_id = request_id_from(&req);
            let mut response = AppError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "rate limit exceeded; try again later",
            )
            .with_request_id(&request_id)
            .into_response();
            if let Ok(value) = HeaderValue::from_str(&seconds.to_string()) {
                response.headers_mut().insert(header::RETRY_AFTER, value);
            }
            response
        }
    }
}

async fn api_timeout(State(timeout): State<Duration>, req: Request, next: Next) -> Response {
    if req.uri().path().starts_with("/api/") {
        let request_id = request_id_from(&req);
        match tokio::time::timeout(timeout, next.run(req)).await {
            Ok(response) => response,
            Err(_) => AppError::new(StatusCode::GATEWAY_TIMEOUT, "request timed out")
                .with_request_id(&request_id)
                .into_response(),
        }
    } else {
        next.run(req).await
    }
}

/// Add CSP, nosniff, DENY framing and no-referrer to every response,
/// and `no-store` to API replies.
async fn security_headers(req: Request, next: Next) -> Response {
    let api = req.uri().path().starts_with("/api") || req.uri().path() == "/ask";
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    if api {
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    res
}

/// Run the request if an ask slot is free, else 503 at once.
async fn limit_in_flight(
    State(permits): State<Arc<Semaphore>>,
    req: Request,
    next: Next,
) -> Response {
    match permits.try_acquire() {
        Ok(_permit) => next.run(req).await,
        Err(_) => {
            let request_id = request_id_from(&req);
            AppError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "busy: too many questions at once, try again in a moment",
            )
            .with_request_id(&request_id)
            .into_response()
        }
    }
}

/// Three traces recorded live on 7 Dec 2026 (`results/sample_trace.json`, copied
/// from `results/media_eval`: an Easy voice note, a Moderate maize-rust photo
/// and a High-risk voice note blocked by the dose gate), compiled in. The
/// dashboard shows them as labelled examples before the first question.
const SAMPLE_TRACE: &str = include_str!("../../../results/sample_trace.json");

/// `GET /api/sample`: the recorded example traces, as shipped.
async fn sample_traces() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        SAMPLE_TRACE,
    )
}

/// `GET /app.js`: the dashboard script.
async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        SCRIPT,
    )
}

/// Environment variable holding the optional API bearer token.
pub const TOKEN_ENV: &str = "KISANROUTE_API_TOKEN";

/// Compare two byte strings without an early exit on the first difference.
/// The length is not secret (a mismatch returns at once).
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Refuse a POST without `Authorization: Bearer <token>` with 401.
async fn require_token(State(token): State<Arc<str>>, req: Request, next: Next) -> Response {
    let given = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("");
    if constant_time_eq(given.as_bytes(), token.as_bytes()) {
        next.run(req).await
    } else {
        let request_id = request_id_from(&req);
        let mut res = AppError::new(
            StatusCode::UNAUTHORIZED,
            "this server needs an access token",
        )
        .with_request_id(&request_id)
        .into_response();
        res.headers_mut()
            .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        res
    }
}

fn request_id_from(req: &Request) -> String {
    req.extensions()
        .get::<RequestId>()
        .map_or_else(String::new, |request_id| request_id.0.clone())
}

/// The token from [`TOKEN_ENV`]; unset or blank means no token.
pub fn token_from_env() -> Option<Arc<str>> {
    token_from(std::env::var(TOKEN_ENV).ok())
}

fn token_from(v: Option<String>) -> Option<Arc<str>> {
    v.map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .map(Arc::from)
}

/// Build the router with `in_flight` concurrent asks (tests use 0 or 1); with `token`, every
/// POST endpoint needs it as a bearer token.
pub fn app_with(ctx: Arc<Ctx>, in_flight: usize, token: Option<Arc<str>>) -> Router {
    app_with_audit(ctx, in_flight, token, None)
}

fn app_with_audit(
    ctx: Arc<Ctx>,
    in_flight: usize,
    token: Option<Arc<str>>,
    audit: Option<Arc<AuditLog>>,
) -> Router {
    let permits = Arc::new(Semaphore::new(in_flight));
    let metrics_state = Arc::new(Metrics::default());
    let rate_limit = RateLimitState::new(&ctx.settings.server);
    let ask_rate_limit = RateLimitState::for_asks(&ctx.settings.server);
    let daily_cap = DailyCap {
        metrics: metrics_state.clone(),
        limit_inr: ctx.settings.budget.max_inr_per_day,
    };
    let api_timeout_duration = Duration::from_secs(ctx.settings.server.api_timeout_seconds);
    let asks = Router::new()
        .route("/ask", post(tracked_ask))
        .route("/api/ask", post(tracked_api_ask))
        .route(
            "/api/ask-audio",
            post(tracked_api_ask_audio).layer(DefaultBodyLimit::max(MAX_AUDIO_BYTES)),
        )
        .route(
            "/api/ask-image",
            post(tracked_api_ask_image).layer(DefaultBodyLimit::max(MAX_IMAGE_BYTES)),
        )
        .route_layer(middleware::from_fn_with_state(permits, limit_in_flight))
        .route_layer(middleware::from_fn_with_state(daily_cap, limit_daily))
        .route_layer(middleware::from_fn_with_state(ask_rate_limit, limit_client));
    // Added after the slot limit, so it runs first: a request without the
    // token never takes an ask slot.
    let asks = match token.as_ref() {
        Some(t) => asks.route_layer(middleware::from_fn_with_state(t.clone(), require_token)),
        None => asks,
    };
    let metrics_route = Router::new().route("/metrics", get(metrics));
    let metrics_route = match token {
        Some(t) => metrics_route.route_layer(middleware::from_fn_with_state(t, require_token)),
        None => metrics_route,
    };
    Router::new()
        .route("/", get(|| async { Html(PAGE) }))
        .route("/app.js", get(script))
        .route("/health", get(health))
        .route("/ready", get(readiness))
        .route("/api/presets", get(presets))
        .route("/api/capabilities", get(capabilities))
        .route("/api/benchmarks", get(crate::benchmarks::benchmarks))
        .route("/api/dose-evidence", get(crate::benchmarks::dose_evidence))
        .route("/api/sample", get(sample_traces))
        .merge(metrics_route)
        .merge(asks)
        .layer(Extension(metrics_state.clone()))
        .layer(Extension(AuditService(audit)))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn_with_state(
            api_timeout_duration,
            api_timeout,
        ))
        .layer(middleware::from_fn_with_state(rate_limit, limit_client))
        .layer(middleware::from_fn_with_state(
            metrics_state,
            request_observability,
        ))
        .layer(middleware::from_fn(security_headers))
        .with_state(ctx)
}

/// The start-up warning for this bind, if any: a non-loopback address
/// without a token puts the model API key behind an open endpoint.
pub fn exposure_warning(host: IpAddr, token: bool) -> Option<String> {
    if host.is_loopback() || token {
        return None;
    }
    Some(format!(
        "WARNING: listening on {host} with no {TOKEN_ENV}. Anyone who can reach \
         this port can spend your model API quota. Set {TOKEN_ENV} or bind 127.0.0.1."
    ))
}

/// Serve on `host:port` until Ctrl-C or SIGTERM; with `token`, POSTs and
/// `/metrics` need it.
///
/// # Errors
/// Fails if the port cannot be bound.
pub async fn serve(
    ctx: Ctx,
    host: IpAddr,
    port: u16,
    token: Option<Arc<str>>,
) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind((host, port)).await?;
    let addr = listener.local_addr()?;
    if let Some(w) = exposure_warning(host, token.is_some()) {
        tracing::warn!("{w}");
    }
    tracing::info!(
        address = %addr,
        api_token = if token.is_some() { "required" } else { "off" },
        "KisanRoute server listening"
    );
    let audit = (ctx.settings.audit.enabled && ctx.backend.readiness_mode() != "mock").then(|| {
        Arc::new(AuditLog::open(
            &ctx.settings.audit.path,
            ctx.settings.audit.store_question_text,
        ))
    });
    let app = match audit {
        Some(audit) => app_with_audit(Arc::new(ctx), MAX_IN_FLIGHT, token, Some(audit)),
        None => app_with(Arc::new(ctx), MAX_IN_FLIGHT, token),
    };
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async move {
            tokio::select! {
                result = tokio::signal::ctrl_c() => {
                    if let Err(error) = result {
                        tracing::error!(%error, "failed to listen for Ctrl-C");
                    }
                }
                _ = terminate.recv() => {}
            }
        })
        .await?;
    }
    #[cfg(not(unix))]
    {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async {
            if let Err(error) = tokio::signal::ctrl_c().await {
                tracing::error!(%error, "failed to listen for Ctrl-C");
            }
        })
        .await?;
    }
    Ok(())
}

/// Check the local server with the same `/health` endpoint used by Docker.
pub async fn healthcheck(port: u16) -> bool {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let probe = async {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .ok()?;
        stream
            .write_all(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .await
            .ok()?;
        let mut response = Vec::new();
        stream.read_to_end(&mut response).await.ok()?;
        Some(healthy_response(&response))
    };
    matches!(
        tokio::time::timeout(Duration::from_secs(3), probe).await,
        Ok(Some(true))
    )
}

fn healthy_response(response: &[u8]) -> bool {
    let Some(line) = response.split(|byte| *byte == b'\n').next() else {
        return false;
    };
    let Ok(line) = std::str::from_utf8(line) else {
        return false;
    };
    line.trim_end_matches('\r').split_whitespace().nth(1) == Some("200")
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "media_e2e_tests.rs"]
mod media_e2e_tests;
