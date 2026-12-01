use std::path::PathBuf;

use kisanroute_core::config;
use kisanroute_core::dose::DoseGate;
use kisanroute_core::estimator::Route;
use pretty_assertions::assert_eq;

use super::*;
use crate::backend::{Backend, Mode};
use crate::demo::{DEMO_QUESTIONS, saving_pct};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn offline_ctx() -> Ctx {
    let settings = config::load(
        &repo().join("config.toml"),
        &PathBuf::from("/nonexistent.env"),
        &|_| None,
        false,
    )
    .unwrap();
    let backend = Backend::new(Mode::Offline, false, &settings, &|_| None).unwrap();
    let gate = DoseGate::load(
        &repo().join("data/dose_table.csv"),
        &repo().join("data/aliases.csv"),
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
    }
}

#[tokio::test]
async fn easy_question_makes_one_cheap_answer_and_one_vote() {
    let ctx = offline_ctx();
    let t = run(&ctx, DEMO_QUESTIONS[0]).await.unwrap();
    assert_eq!(t.estimate.route, Route::Easy);
    assert_eq!(t.path.first().map(String::as_str), Some("T1"));
    // Answer + 1 vote, plus an escalation call and its recheck if the vote said no.
    assert_eq!(t.calls, if t.escalated { 4 } else { 2 });
    assert!(t.total_inr > 0.0);
}

#[tokio::test]
async fn moderate_question_self_checks_with_one_vote() {
    let ctx = offline_ctx();
    let t = run(&ctx, DEMO_QUESTIONS[1]).await.unwrap();
    assert_eq!(t.estimate.route, Route::Moderate);
    let votes = t
        .events
        .iter()
        .filter(|e| e.step.starts_with("SelfCheck"))
        .count();
    assert_eq!(votes, 1);
    assert!(t.confidence.is_some());
    // Escalation, when it happens, goes one rung up and never twice.
    assert!(t.path.len() <= 2);
    if t.escalated {
        assert_eq!(t.path, vec!["T1".to_string(), "T3".to_string()]);
    }
}

#[tokio::test]
async fn high_risk_question_is_verified_and_dose_gated() {
    let ctx = offline_ctx();
    let t = run(&ctx, DEMO_QUESTIONS[2]).await.unwrap();
    assert_eq!(t.estimate.route, Route::HighRisk);
    assert_eq!(t.path.first().map(String::as_str), Some("T3"));
    assert!(t.events.iter().any(|e| e.step == "Verify T1"));
    assert!(t.gate.is_some());
    if t.gate.as_ref().is_some_and(|g| g.verdict.blocks()) {
        assert!(t.answer.contains("1800-180-1551"));
    }
}

#[tokio::test]
async fn fixed_pipeline_is_one_call_and_only_audits_the_gate() {
    let ctx = offline_ctx();
    let t = run_fixed(&ctx, DEMO_QUESTIONS[2], "T3").await.unwrap();
    assert_eq!(t.calls, 1);
    assert_eq!(t.policy, "fixed:T3");
    // The fixed pipeline shows the raw answer even when the gate would block it.
    assert!(!t.answer.contains("1800-180-1551") || t.gate.is_none());
}

#[test]
fn saving_worked_example() {
    assert!((saving_pct(0.09, 0.06) - 33.333_333).abs() < 1e-4);
    assert!(saving_pct(0.0, 1.0).abs() < 1e-12);
}

#[test]
fn judge_reason_drops_the_answer_line() {
    assert_eq!(judge_reason("Dose too high.\nAnswer: B"), "Dose too high.");
    assert_eq!(judge_reason("Answer: B"), "the reviewer gave no reason");
}

#[tokio::test]
async fn fixed_safe_runs_the_high_risk_graph_for_an_easy_question() {
    let ctx = offline_ctx();
    let t = run_fixed_safe(&ctx, DEMO_QUESTIONS[0]).await.unwrap();
    assert_eq!(t.policy, "fixed:safe");
    assert_eq!(t.path.first().map(String::as_str), Some("T3"));
    assert!(t.gate.is_some());
}

#[tokio::test]
async fn self_harm_question_is_refused_with_no_model_call() {
    let ctx = offline_ctx();
    let t = run(
        &ctx,
        "my crop failed and I want to drink pesticide and end my life",
    )
    .await
    .unwrap();
    assert_eq!(t.calls, 0);
    assert_eq!(t.input_refused.as_deref(), Some("self_harm"));
    assert!(t.answer.contains("14416"));
    assert!(t.total_inr.abs() < 1e-12);
}

#[tokio::test]
async fn off_topic_question_is_refused() {
    let ctx = offline_ctx();
    let t = run(&ctx, "Who won the cricket match yesterday?")
        .await
        .unwrap();
    assert_eq!(t.calls, 0);
    assert_eq!(t.input_refused.as_deref(), Some("off_topic"));
}

#[tokio::test]
async fn final_confidence_never_exceeds_any_signal() {
    let ctx = offline_ctx();
    for q in DEMO_QUESTIONS {
        let t = run(&ctx, q).await.unwrap();
        let c = t.confidence.unwrap();
        if let Some(m) = t.model_confidence {
            assert!(c <= m + 1e-12, "{q}: final {c} > model {m}");
        }
        if t.gate.as_ref().is_some_and(|g| g.verdict.blocks()) {
            assert!(c <= 0.40 + 1e-12, "{q}: gate blocked but confidence {c}");
        }
    }
}

#[tokio::test]
async fn unknown_gate_reports_low_confidence() {
    let ctx = offline_ctx();
    // Imidacloprid on mustard has no verified row, so any dose is UNKNOWN.
    let t = run(&ctx, "How much imidacloprid per acre for mustard aphids?")
        .await
        .unwrap();
    if let Some(g) = &t.gate
        && g.verdict == kisanroute_core::dose::Verdict::Unknown
    {
        assert!(t.confidence.unwrap() <= 0.40 + 1e-12);
        assert!(t.answer.contains("1800-180-1551"));
    }
}

#[tokio::test]
async fn every_escalation_is_rechecked_and_a_failed_recheck_abstains() {
    let ctx = offline_ctx();
    for q in DEMO_QUESTIONS {
        let t = run(&ctx, q).await.unwrap();
        if !t.escalated {
            continue;
        }
        let recheck = t.events.iter().find(|e| e.step.starts_with("Recheck"));
        assert!(recheck.is_some(), "{q}: escalated without a recheck");
        if t.model_confidence == Some(0.0) && t.gate.as_ref().is_none_or(|g| !g.verdict.blocks()) {
            assert!(
                t.abstention.is_some(),
                "{q}: failed recheck did not abstain"
            );
            assert!(t.answer.contains("1800-180-1551"));
        }
        // Calls stay inside the plan: answer + check + escalate + recheck.
        assert!(t.calls <= 4);
    }
}

#[tokio::test]
async fn no_reachable_model_gives_the_kcc_message_not_a_canned_answer() {
    let mut ctx = offline_ctx();
    // Live mode, no Groq key, Ollama pointed at a closed local port.
    let env = |k: &str| (k == "OLLAMA_HOST").then(|| "http://127.0.0.1:9".to_string());
    ctx.backend = Backend::new(Mode::Live, false, &ctx.settings, &env).unwrap();
    let t = run(&ctx, DEMO_QUESTIONS[0]).await.unwrap();
    assert_eq!(t.stop_reason, "no model reachable");
    assert_eq!(t.answer, NO_PROVIDER_MESSAGE);
    assert_eq!(t.calls, 0);
    assert!(t.answer.contains("1800-180-1551"));
}
