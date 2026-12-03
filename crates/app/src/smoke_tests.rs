#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use kisanroute_core::config;
use kisanroute_core::dose::DoseGate;

use super::*;
use crate::backend::{Backend, Mode};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn offline_ctx(with_gate: bool) -> Ctx {
    let settings = config::load(
        &repo().join("config.toml"),
        &PathBuf::from("/nonexistent.env"),
        &|_| None,
        false,
    )
    .unwrap();
    let backend = Backend::new(Mode::Offline, false, &settings, &|_| None).unwrap();
    let gate = with_gate.then(|| {
        DoseGate::load(
            &repo().join("data/dose_table.csv"),
            &repo().join("data/aliases.csv"),
        )
        .and_then(|g| kisanroute_core::safety::verified_only(&g))
        .unwrap()
    });
    Ctx {
        settings,
        backend,
        gate,
        index: None,
        corpus: "none".into(),
        run_id: "smoke-test".into(),
        log: None,
        stt: None,
        vision: None,
        calibrated: Err("not configured in this test".into()),
    }
}

#[tokio::test]
async fn offline_smoke_passes_every_check() {
    let c = run_offline(&offline_ctx(true)).await.unwrap();
    assert!(c.failed.is_empty(), "failed: {:?}", c.failed);
    assert!(c.total >= 20, "only {} checks ran", c.total);
}

#[tokio::test]
async fn offline_smoke_fails_without_a_dose_table() {
    let c = run_offline(&offline_ctx(false)).await.unwrap();
    assert!(!c.failed.is_empty());
}

#[tokio::test]
async fn ledger_check_catches_a_tampered_total() {
    let ctx = offline_ctx(true);
    let mut t = crate::executor::run(&ctx, PRESETS[0].question)
        .await
        .unwrap();
    t.total_inr += 1e-6;
    let mut c = Checks::default();
    check_ledger(&mut c, "tampered", &t);
    assert_eq!(c.failed.len(), 1, "{:?}", c.failed);
}
