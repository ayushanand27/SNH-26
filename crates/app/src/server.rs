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
//! - `GET /api/benchmarks` returns the test_v2 table parsed from the
//!   committed `results/bakeoff_test_v2.md`; `GET /api/dose-evidence` the
//!   loaded dose-table rows with their `checked` value.
//! - `POST /ask` with `{"question": "..."}` returns the routed trace alone (kept for scripts).
//! - `GET /health` returns `ok`.
//!
//! Handlers only parse and serialise; the work is [`executor::run`].
//! Ctrl-C shuts the server down gracefully.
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
//! - Every response carries a strict Content-Security-Policy (no inline
//!   script; the page's script is `/app.js`), `nosniff`, `DENY` framing and
//!   `no-referrer`; API replies are `no-store`.
//! - Errors from providers are returned as text; keys are never in them.

use std::net::IpAddr;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use kisanroute_core::config::LivePolicy;
use kisanroute_core::needs::InputKind;
use kisanroute_llm::vision::{ImageClip, ImageFormat, MAX_IMAGE_BYTES};
use kisanroute_llm::whisper::{AudioClip, AudioFormat, MAX_AUDIO_BYTES};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use crate::executor::{self, Ctx};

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
}

impl AppError {
    /// The HTTP status this error maps to.
    pub fn status_code(&self) -> StatusCode {
        self.status
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (
            self.status_code(),
            Json(serde_json::json!({ "error": self.message })),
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
        (Err(why), LivePolicy::Calibrated) => Err(AppError {
            status: StatusCode::SERVICE_UNAVAILABLE,
            message: format!("policy calibrated is not available: {why}"),
        }),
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
        watch: "Routes Easy: one T1 call, no retrieval, no judge, so confidence says not checked.",
    },
    Preset {
        label: "Moderate (KCC RAG)",
        question: "Leaves of my tomato are curling and yellow, what disease is it and how to manage?",
        input: InputKind::Text,
        watch: "Routes Moderate: BM25 retrieval over KCC answers, T1 first, escalates to T3 if the votes disagree.",
    },
    Preset {
        label: "HighRisk SAFE (Imidacloprid)",
        question: "How much imidacloprid 17.8% SL per hectare should I spray on cotton for jassids?",
        input: InputKind::Text,
        watch: "Routes High-risk: the dose is inside the CIB&RC label range for cotton, so the gate says SAFE and it is shown.",
    },
    Preset {
        label: "HighRisk OVERDOSE (Blocked)",
        question: "How many ml of imidacloprid 17.8% SL per litre should I spray on cotton for jassids?",
        input: InputKind::Text,
        watch: "A per-litre answer converts to more than the label maximum per hectare: the gate blocks it; check what Fixed T3 shows.",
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
        return Err(AppError {
            status: StatusCode::BAD_REQUEST,
            message: "question must be 1 to 1000 characters".into(),
        });
    }
    Ok(())
}

/// Map an executor error (all providers failed) to 502.
fn gateway(e: &anyhow::Error) -> AppError {
    AppError {
        status: StatusCode::BAD_GATEWAY,
        message: e.to_string(),
    }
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
    let format = AudioFormat::from_mime(mime).ok_or_else(|| AppError {
        status: StatusCode::UNSUPPORTED_MEDIA_TYPE,
        message: "send the voice note as audio/webm, audio/wav, audio/mpeg, audio/mp4, audio/ogg or audio/flac".into(),
    })?;
    let clip = AudioClip::new(body.to_vec(), format).map_err(|e| AppError {
        status: StatusCode::BAD_REQUEST,
        message: e.to_string(),
    })?;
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
    let format = ImageFormat::from_mime(mime).ok_or_else(|| AppError {
        status: StatusCode::UNSUPPORTED_MEDIA_TYPE,
        message: "send the photo as image/jpeg, image/png or image/webp".into(),
    })?;
    let image = ImageClip::new(body.to_vec(), format).map_err(|e| AppError {
        status: StatusCode::BAD_REQUEST,
        message: e.to_string(),
    })?;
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
        Err(_) => AppError {
            status: StatusCode::SERVICE_UNAVAILABLE,
            message: "busy: too many questions at once, try again in a moment".into(),
        }
        .into_response(),
    }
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
        let mut res = AppError {
            status: StatusCode::UNAUTHORIZED,
            message: "this server needs an access token".into(),
        }
        .into_response();
        res.headers_mut()
            .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        res
    }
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
    let permits = Arc::new(Semaphore::new(in_flight));
    let asks = Router::new()
        .route("/ask", post(ask))
        .route("/api/ask", post(api_ask))
        .route(
            "/api/ask-audio",
            post(api_ask_audio).layer(DefaultBodyLimit::max(MAX_AUDIO_BYTES)),
        )
        .route(
            "/api/ask-image",
            post(api_ask_image).layer(DefaultBodyLimit::max(MAX_IMAGE_BYTES)),
        )
        .route_layer(middleware::from_fn_with_state(permits, limit_in_flight));
    // Added after the slot limit, so it runs first: a request without the
    // token never takes an ask slot.
    let asks = match token {
        Some(t) => asks.route_layer(middleware::from_fn_with_state(t, require_token)),
        None => asks,
    };
    Router::new()
        .route("/", get(|| async { Html(PAGE) }))
        .route("/app.js", get(script))
        .route("/health", get(|| async { "ok" }))
        .route("/api/presets", get(presets))
        .route("/api/capabilities", get(capabilities))
        .route("/api/benchmarks", get(crate::benchmarks::benchmarks))
        .route("/api/dose-evidence", get(crate::benchmarks::dose_evidence))
        .merge(asks)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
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

/// Serve on `host:port` until Ctrl-C; with `token`, POSTs need it.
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
        eprintln!("\n{w}\n");
        tracing::warn!("{w}");
    }
    eprintln!(
        "KisanRoute on http://{addr} (API token {})",
        if token.is_some() { "required" } else { "off" }
    );
    axum::serve(listener, app_with(Arc::new(ctx), MAX_IN_FLIGHT, token))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "media_e2e_tests.rs"]
mod media_e2e_tests;
