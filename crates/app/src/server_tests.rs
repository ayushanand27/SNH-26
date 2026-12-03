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
    })
}

async fn ask_api(question: &str, input: InputKind, compare: bool) -> Result<ApiAskReply, AppError> {
    api_ask(
        State(offline_ctx()),
        Json(ApiAskBody {
            question: question.into(),
            input,
            compare_baseline: compare,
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
