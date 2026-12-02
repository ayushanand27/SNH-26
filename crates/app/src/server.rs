//! A thin axum server for the demo page.
//!
//! - `GET /` serves a one-page form.
//! - `POST /ask` with `{"question": "..."}` returns the full trace as JSON.
//! - `GET /health` returns `ok`.
//!
//! Handlers only parse and serialise; the work is [`executor::run`].
//! Ctrl-C shuts the server down gracefully.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use kisanroute_core::needs::InputKind;
use serde::Deserialize;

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
    status: StatusCode,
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

async fn ask(
    State(ctx): State<Arc<Ctx>>,
    Json(body): Json<AskBody>,
) -> Result<Json<executor::Trace>, AppError> {
    let q = body.question.trim();
    let empty_ok = body.input != InputKind::Text;
    if (q.is_empty() && !empty_ok) || q.chars().count() > 1000 {
        return Err(AppError {
            status: StatusCode::BAD_REQUEST,
            message: "question must be 1 to 1000 characters".into(),
        });
    }
    executor::run_input(&ctx, q, body.input)
        .await
        .map(Json)
        .map_err(|e| AppError {
            status: StatusCode::BAD_GATEWAY,
            message: e.to_string(),
        })
}

const PAGE: &str = include_str!("page.html");

/// Build the router.
pub fn app(ctx: Arc<Ctx>) -> Router {
    Router::new()
        .route("/", get(|| async { Html(PAGE) }))
        .route("/health", get(|| async { "ok" }))
        .route("/ask", post(ask))
        .with_state(ctx)
}

/// Serve on `127.0.0.1:port` until Ctrl-C.
///
/// # Errors
/// Fails if the port cannot be bound.
pub async fn serve(ctx: Ctx, port: u16) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    eprintln!("KisanRoute on http://127.0.0.1:{port}");
    axum::serve(listener, app(Arc::new(ctx)))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
