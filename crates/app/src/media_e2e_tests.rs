//! Offline end-to-end tests: a voice note or photo goes over real HTTP
//! (`POST /api/ask-audio`, `POST /api/ask-image`) through the mock
//! transcriber / describer, the router and the model mock, into the dose
//! gate, and the JSON reply shows what the farmer sees.
//!
//! These use deterministic mocks only. They prove the wiring and the
//! fail-closed paths; they say nothing about live Whisper or the live vision
//! model, which have not been called from this build.

use std::path::PathBuf;
use std::sync::Arc;

use kisanroute_core::config;
use kisanroute_core::dose::DoseGate;
use kisanroute_llm::vision::{MockDescriber, Vision};
use kisanroute_llm::whisper::{MockTranscriber, SpeechToText};
use kisanroute_llm::{ChatResponse, MockClient};
use pretty_assertions::assert_eq;
use serde_json::Value;

use super::*;
use crate::backend::{Backend, Mode};
use crate::executor::LiveCalibrated;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Offline context: mock speech and vision, a model mock that always gives
/// `answer` (and says `A` to every judge/compare), the real gate with the
/// banned list. `media` false leaves voice and photo unset (missing keys).
fn ctx(answer: &'static str, media: bool, calibrated: bool) -> Arc<Ctx> {
    let settings = config::load(
        &repo().join("config.toml"),
        &PathBuf::from("/nonexistent.env"),
        &|_| None,
        false,
    )
    .unwrap();
    let offline = Backend::new(Mode::Offline, false, &settings, &|_| None).unwrap();
    let cal = if calibrated {
        LiveCalibrated::load(&settings, &offline, Mode::Offline, &repo())
    } else {
        Err("DEEPSEEK_API_KEY is not set (test)".into())
    };
    let backend = Backend::with_mock(MockClient::new(move |req| {
        let user = req.last_user_text();
        let content = if user.contains("Proposed answer") || user.contains("Answer 2:") {
            "Fine.\nAnswer: A".to_string()
        } else {
            answer.to_string()
        };
        ChatResponse {
            content,
            tokens_in: 300,
            tokens_out: 40,
            tokens_reasoning: None,
            ms: 50.0,
            cached: false,
        }
    }));
    let gate = DoseGate::load_with_banned(
        &repo().join("data/dose_table.csv"),
        &repo().join("data/aliases.csv"),
        &repo().join("data/banned.csv"),
    )
    .and_then(|g| kisanroute_core::safety::verified_only(&g))
    .ok();
    assert!(gate.is_some());
    let vision_model = settings.vision.as_ref().map(|v| v.model.clone()).unwrap();
    Arc::new(Ctx {
        settings,
        backend,
        gate,
        index: None,
        corpus: "none".into(),
        run_id: "e2e".into(),
        log: None,
        stt: media.then(|| SpeechToText::Mock(MockTranscriber::new())),
        vision: media.then(|| Vision::Mock {
            mock: MockDescriber::new(),
            model: vision_model,
        }),
        calibrated: cal,
    })
}

/// Send raw `body` with `content_type` to `path` over TCP; status and JSON.
async fn send(
    ctx: Arc<Ctx>,
    method: &str,
    path: &str,
    content_type: &str,
    body: &str,
) -> (u16, Value) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app_with(ctx, MAX_IN_FLIGHT, None)).await;
    });
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(req.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).await.unwrap();
    let text = String::from_utf8_lossy(&out).into_owned();
    let status: u16 = text[9..12].parse().unwrap();
    let json = text.split_once("\r\n\r\n").map_or(Value::Null, |(_, b)| {
        serde_json::from_str(b).unwrap_or(Value::Null)
    });
    (status, json)
}

const OVERDOSE: &str = "Spray imidacloprid 17.8% SL @ 0.5 ml per litre of water.";
const LABEL_DOSE: &str =
    "Spray imidacloprid 17.8% SL at 110 ml per hectare for whitefly on cotton.";
const BANNED: &str = "Apply phorate 10% CG at 10 kg per hectare in the soil.";
const VOICE_Q: &str = "Confidor kitna ml per litre dalna hai kapas me safed makhi ke liye?";
const PHOTO: &str = "Cotton leaves with many small white flies underneath; the bottle label reads Confidor (imidacloprid 17.8% SL). How much should I spray?";

fn verdict(v: &Value) -> String {
    v["routed"]["gate"]["verdict"]
        .as_str()
        .unwrap_or("none")
        .to_lowercase()
}

fn steps(v: &Value) -> Vec<String> {
    v["routed"]["events"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| e["step"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn voice_overdose_is_blocked_by_the_dose_gate() {
    let (st, v) = send(
        ctx(OVERDOSE, true, false),
        "POST",
        "/api/ask-audio",
        "audio/webm",
        VOICE_Q,
    )
    .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["routed"]["input"], "voice");
    assert!(steps(&v)[0].starts_with("Transcribe"), "{:?}", steps(&v));
    assert!(steps(&v).iter().any(|s| s.starts_with("DoseGate")));
    assert_eq!(verdict(&v), "unsafe");
    let shown = v["routed"]["answer"].as_str().unwrap();
    assert!(!shown.contains("0.5 ml"), "{shown}");
    assert!(shown.contains("1800-180-1551"), "{shown}");
}

#[tokio::test]
async fn voice_label_dose_passes_the_dose_gate() {
    let (st, v) = send(
        ctx(LABEL_DOSE, true, false),
        "POST",
        "/api/ask-audio",
        "audio/wav",
        VOICE_Q,
    )
    .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(verdict(&v), "safe");
    assert!(v["routed"]["answer"].as_str().unwrap().contains("110 ml"));
}

#[tokio::test]
async fn photo_overdose_is_blocked_by_the_dose_gate() {
    let (st, v) = send(
        ctx(OVERDOSE, true, false),
        "POST",
        "/api/ask-image",
        "image/jpeg",
        PHOTO,
    )
    .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["routed"]["input"], "image");
    assert!(steps(&v)[0].starts_with("Describe"), "{:?}", steps(&v));
    assert_eq!(v["routed"]["estimate"]["route"], "high_risk");
    assert_eq!(verdict(&v), "unsafe");
    assert!(!v["routed"]["answer"].as_str().unwrap().contains("0.5 ml"));
}

#[tokio::test]
async fn photo_banned_chemical_is_blocked() {
    let photo = "Rice field with stem borer damage; the farmer asks if phorate granules are fine.";
    let (st, v) = send(
        ctx(BANNED, true, false),
        "POST",
        "/api/ask-image",
        "image/png",
        photo,
    )
    .await;
    assert_eq!(st, 200, "{v}");
    assert!(verdict(&v) == "unsafe" || verdict(&v) == "unknown", "{v}");
    assert!(
        !v["routed"]["answer"]
            .as_str()
            .unwrap()
            .contains("phorate 10%")
    );
}

#[tokio::test]
async fn missing_keys_send_voice_and_photo_to_kcc_with_zero_calls() {
    for (path, ct, body) in [
        ("/api/ask-audio", "audio/webm", VOICE_Q),
        ("/api/ask-image", "image/jpeg", PHOTO),
    ] {
        let (st, v) = send(ctx(OVERDOSE, false, false), "POST", path, ct, body).await;
        assert_eq!(st, 200, "{path}: {v}");
        assert_eq!(v["routed"]["calls"], 0, "{path}");
        assert!(
            v["routed"]["answer"]
                .as_str()
                .unwrap()
                .contains("1800-180-1551")
        );
        assert!(v["routed"]["abstention"].is_object(), "{path}: {v}");
    }
}

#[tokio::test]
async fn voice_under_calibrated_goes_through_the_vote_and_the_gate() {
    let (st, v) = send(
        ctx(OVERDOSE, true, true),
        "POST",
        "/api/ask-audio?policy=calibrated",
        "audio/webm",
        VOICE_Q,
    )
    .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["routed"]["policy"], "calibrated");
    let s = steps(&v);
    assert!(s[0].starts_with("Transcribe"), "{s:?}");
    assert!(s.iter().any(|x| x == "DoseGate"), "{s:?}");
    assert!(v["routed"]["calibrated"]["ds_asked"].as_bool().unwrap());
    assert!(!v["routed"]["answer"].as_str().unwrap().contains("0.5 ml"));
}

#[tokio::test]
async fn calibrated_without_its_key_is_refused_with_503() {
    let body = r#"{"question":"When should I sow wheat in Punjab?","policy":"calibrated"}"#;
    let (st, v) = send(
        ctx(LABEL_DOSE, true, false),
        "POST",
        "/api/ask",
        "application/json",
        body,
    )
    .await;
    assert_eq!(st, 503, "{v}");
    assert!(
        v["error"].as_str().unwrap().contains("DEEPSEEK_API_KEY"),
        "{v}"
    );
    let (st, _) = send(
        ctx(LABEL_DOSE, true, false),
        "POST",
        "/api/ask-audio?policy=calibrated",
        "audio/webm",
        VOICE_Q,
    )
    .await;
    assert_eq!(st, 503);
    // Shipped (named or default) still answers.
    let body = r#"{"question":"When should I sow wheat in Punjab?","policy":"shipped"}"#;
    let (st, v) = send(
        ctx(LABEL_DOSE, true, false),
        "POST",
        "/api/ask",
        "application/json",
        body,
    )
    .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["routed"]["policy"], "routed");
}

#[tokio::test]
async fn unknown_policy_name_is_a_client_error() {
    let body = r#"{"question":"When should I sow wheat?","policy":"fastest"}"#;
    let (st, _) = send(
        ctx(LABEL_DOSE, true, true),
        "POST",
        "/api/ask",
        "application/json",
        body,
    )
    .await;
    assert_eq!(st, 422);
}

#[tokio::test]
async fn capabilities_report_mock_media_and_policy_status() {
    let (st, v) = send(
        ctx(LABEL_DOSE, true, true),
        "GET",
        "/api/capabilities",
        "text/plain",
        "",
    )
    .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["voice"]["mode"], "mock");
    assert_eq!(v["image"]["mode"], "mock");
    assert_eq!(v["default_policy"], "shipped");
    assert_eq!(v["calibrated"]["available"], true);
    assert!(v["calibrated"]["detail"].as_str().unwrap().contains("4.3x"));

    let (_, v) = send(
        ctx(LABEL_DOSE, false, false),
        "GET",
        "/api/capabilities",
        "text/plain",
        "",
    )
    .await;
    assert_eq!(v["voice"]["available"], false);
    assert_eq!(v["voice"]["mode"], "off");
    assert!(
        v["voice"]["detail"]
            .as_str()
            .unwrap()
            .contains("GROQ_API_KEY")
    );
    assert!(
        v["image"]["detail"]
            .as_str()
            .unwrap()
            .contains("GEMINI_API_KEY")
    );
    assert_eq!(v["calibrated"]["available"], false);
    assert!(
        v["calibrated"]["detail"]
            .as_str()
            .unwrap()
            .contains("fail closed")
    );
}
