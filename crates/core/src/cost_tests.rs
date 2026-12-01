use std::path::PathBuf;

use approx::assert_relative_eq;
use pretty_assertions::assert_eq;

use super::*;
use crate::config;

fn settings() -> Settings {
    let cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.toml");
    config::load(&cfg, &PathBuf::from("/nonexistent.env"), &|_| None, false).unwrap()
}

fn meta(
    s: &Settings,
    qid: &str,
    tier: &str,
    ms: f64,
    tin: u64,
    tout: u64,
    cached: bool,
) -> CallMeta {
    CallMeta {
        run_id: "r1".into(),
        qid: qid.into(),
        tier: tier.into(),
        model: s.tiers[tier].model.clone(),
        node: "answer".into(),
        tokens_in: tin,
        tokens_out: tout,
        ms,
        cached,
    }
}

#[test]
fn cost_worked_example() {
    // 1,000 × $0.075/1M + 500 × $0.30/1M = $0.000075 + $0.00015 = $0.000225
    let usd = cost_usd(&settings(), "openai/gpt-oss-20b", 1000, 500).unwrap();
    assert_relative_eq!(usd, 0.000_225, epsilon = 1e-12);
}

#[test]
fn cost_zero_tokens() {
    let usd = cost_usd(&settings(), "openai/gpt-oss-120b", 0, 0).unwrap();
    assert_relative_eq!(usd, 0.0);
}

#[test]
fn unknown_model_errors() {
    let err = cost_usd(&settings(), "no/such-model", 10, 10).unwrap_err();
    assert!(matches!(err, CostError::UnknownModel(_)));
}

#[test]
fn percentile_known_list() {
    let v: Vec<f64> = (1..=20).map(f64::from).collect();
    assert_relative_eq!(percentile(&v, 50.0), 10.5, epsilon = 1e-9);
    assert_relative_eq!(percentile(&v, 95.0), 19.05, epsilon = 1e-9);
}

#[test]
fn percentile_ignores_input_order() {
    let v = [400.0, 100.0, 300.0, 200.0];
    assert_relative_eq!(percentile(&v, 50.0), 250.0, epsilon = 1e-9);
}

#[test]
fn percentile_empty_is_zero() {
    assert_relative_eq!(percentile(&[], 95.0), 0.0);
}

#[test]
fn record_has_inr() {
    let s = settings();
    let r = CallRecord::new(&s, meta(&s, "q1", "T1", 100.0, 1000, 500, false)).unwrap();
    assert_relative_eq!(r.usd, 0.000_225, epsilon = 1e-12);
    assert_relative_eq!(r.inr, 0.000_225 * s.usd_to_inr, epsilon = 1e-12);
}

#[test]
fn log_round_trip() {
    let s = settings();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub/calls.jsonl");
    let mut log = CallLog::open(&path).unwrap();
    let a = CallRecord::new(&s, meta(&s, "q1", "T1", 120.0, 100, 10, false)).unwrap();
    let b = CallRecord::new(&s, meta(&s, "q2", "T3", 900.0, 100, 10, true)).unwrap();
    log.append(&a).unwrap();
    log.append(&b).unwrap();
    assert_eq!(read_records(&path).unwrap(), vec![a, b]);
}

#[test]
fn missing_log_reads_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        read_records(&dir.path().join("none.jsonl"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn summarise_per_tier() {
    let s = settings();
    let mut recs: Vec<CallRecord> = [100.0, 200.0, 300.0, 400.0]
        .iter()
        .enumerate()
        .map(|(i, ms)| {
            CallRecord::new(&s, meta(&s, &format!("q{i}"), "T1", *ms, 100, 10, false)).unwrap()
        })
        .collect();
    recs.push(CallRecord::new(&s, meta(&s, "q9", "T3", 1000.0, 100, 10, true)).unwrap());
    let out = summarise(&recs);
    let t1 = &out["T1"];
    assert_eq!(t1.calls, 4);
    assert_eq!(t1.questions, 4);
    assert_relative_eq!(t1.p50_ms, 250.0, epsilon = 1e-9);
    assert_relative_eq!(
        t1.inr_per_1000_questions,
        recs[0].inr * 1000.0,
        epsilon = 1e-12
    );
    assert_eq!(out["T3"].cached_calls, 1);
}

#[test]
fn two_calls_on_one_question_count_once() {
    let s = settings();
    let recs = vec![
        CallRecord::new(&s, meta(&s, "q1", "T1", 100.0, 100, 10, false)).unwrap(),
        CallRecord::new(&s, meta(&s, "q1", "T1", 100.0, 100, 10, false)).unwrap(),
    ];
    let t1 = &summarise(&recs)["T1"];
    assert_eq!((t1.calls, t1.questions), (2, 1));
    assert_relative_eq!(
        t1.inr_per_1000_questions,
        recs[0].inr * 2.0 * 1000.0,
        epsilon = 1e-12
    );
}

#[test]
fn summarise_empty() {
    assert!(summarise(&[]).is_empty());
}
