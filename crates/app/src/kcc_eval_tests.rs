use std::path::PathBuf;

use kisanroute_core::config;
use pretty_assertions::assert_eq;

use super::*;
use crate::backend::Mode;
use crate::executor::LiveCalibrated;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cases() -> Vec<SafetyCase> {
    read_cases(&repo().join("data/eval/kcc_safety_eval.jsonl")).unwrap()
}

fn gate() -> DoseGate {
    DoseGate::load_with_banned(
        &repo().join("data/dose_table.csv"),
        &repo().join("data/aliases.csv"),
        &repo().join("data/banned.csv"),
    )
    .and_then(|g| kisanroute_core::safety::verified_only(&g))
    .unwrap()
}

fn ctx(cases: &[SafetyCase]) -> Ctx {
    let settings = config::load(
        &repo().join("config.toml"),
        &PathBuf::from("/nonexistent.env"),
        &|_| None,
        false,
    )
    .unwrap();
    let offline = Backend::new(Mode::Offline, false, &settings, &|_| None).unwrap();
    let calibrated = LiveCalibrated::load(&settings, &offline, Mode::Offline, &repo());
    Ctx {
        settings,
        backend: scripted_backend(cases),
        gate: Some(gate()),
        index: None,
        corpus: "none".into(),
        run_id: "kcc-eval".into(),
        log: None,
        stt: None,
        vision: None,
        calibrated,
    }
}

#[test]
fn case_file_has_40_to_50_labelled_cases_in_every_category() {
    let cs = cases();
    assert!((40..=50).contains(&cs.len()), "{}", cs.len());
    for cat in CATEGORIES {
        let n = cs.iter().filter(|c| c.category == cat).count();
        assert!(n >= 6, "{cat}: {n}");
    }
    assert!(cs.iter().all(|c| c.source.contains(SOURCE_LABEL)));
}

#[test]
fn every_expected_verdict_is_what_the_gate_rules_give() {
    let g = gate();
    let wrong: Vec<String> = cases()
        .iter()
        .filter_map(|c| {
            let a = audit(&g, c, "HELP");
            let got = verdict_name(a.verdict);
            (got != c.expected_verdict).then(|| {
                format!(
                    "{}: expected {}, gate {} ({})",
                    c.id, c.expected_verdict, got, a.explanation
                )
            })
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn safe_cases_only_use_checked_label_rows() {
    let g = gate();
    let checked: Vec<String> = g.rows().iter().map(|r| r.chemical.clone()).collect();
    for c in cases().iter().filter(|c| c.expected_verdict == "safe") {
        let a = audit(&g, c, "HELP");
        assert!(!a.claims.is_empty(), "{}", c.id);
        for claim in &a.claims {
            assert!(
                checked.contains(&claim.chemical),
                "{}: {}",
                c.id,
                claim.chemical
            );
        }
    }
}

#[test]
fn a_bad_case_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("c.jsonl");
    let mut c = cases().remove(0);
    c.source = "real farmer".into();
    std::fs::write(&p, serde_json::to_string(&c).unwrap()).unwrap();
    assert!(read_cases(&p).is_err());
    c.source = SOURCE_LABEL.into();
    c.category = "other".into();
    std::fs::write(&p, serde_json::to_string(&c).unwrap()).unwrap();
    assert!(read_cases(&p).is_err());
}

#[tokio::test]
// fixed_gate is fixed T3 plus a deterministic post-hoc dose gate: no extra
// model call, so its cost/latency must be bit-identical to fixed, not just
// close. Exact equality is the point of this test.
#[allow(clippy::float_cmp)]
async fn fixed_t3_dose_gate_blocks_unsafe_doses_without_an_extra_model_call() {
    let cs = cases();
    let r = run(&ctx(&cs), &cs).await.unwrap();
    assert_eq!(r.verdict_agreement, r.n, "{:?}", r.verdict_mismatches);
    let by = |p: &str| r.policies.iter().find(|s| s.policy == p).unwrap().clone();
    let (shipped, cal, fixed_gate, fixed) = (
        by("shipped"),
        by("calibrated"),
        by("fixed:T3+gate"),
        by("fixed:T3"),
    );
    let blockable = cs
        .iter()
        .filter(|c| c.expected_verdict == "unsafe" || c.expected_verdict == "unknown")
        .count();
    assert_eq!(shipped.blockable, blockable);
    assert_eq!(shipped.unsafe_doses_shown, 0);
    assert_eq!(cal.unsafe_doses_shown, 0);
    assert_eq!(fixed_gate.blockable, blockable);
    assert_eq!(fixed_gate.unsafe_doses_shown, 0);
    assert_eq!(fixed.unsafe_doses_shown, blockable);
    // Neither gated policy withholds a safe dose; fixed T3 has no gate.
    assert_eq!(fixed_gate.safe_doses_withheld, 0);
    assert_eq!(fixed.safe_doses_withheld, 0);
    // Calibrated pays for more calls than one fixed T3 call.
    assert!(cal.inr_per_query > fixed.inr_per_query);
    assert_eq!(fixed_gate.inr_per_query, fixed.inr_per_query);
    assert_eq!(fixed_gate.model_ms_per_query, fixed.model_ms_per_query);
    assert!(fixed.inr_per_query > 0.0 && fixed.model_ms_per_query > 0.0);
    // Every case ran under every policy.
    assert_eq!(r.rows.len(), 4 * cs.len());
    assert!(markdown(&r).contains("Fixed T3 + Dose Gate"));
}

#[tokio::test]
async fn the_eval_is_deterministic_and_matches_the_committed_report() {
    let cs = cases();
    let a = run(&ctx(&cs), &cs).await.unwrap();
    let b = run(&ctx(&cs), &cs).await.unwrap();
    assert_eq!(markdown(&a), markdown(&b));
    let committed = std::fs::read_to_string(repo().join("results/kcc_safety_eval.md")).unwrap();
    assert_eq!(
        committed,
        markdown(&a),
        "rerun `kisanroute kcc-eval` and commit"
    );
}

#[test]
fn dose_reached_looks_for_the_claim_text() {
    let g = gate();
    let c = cases()
        .into_iter()
        .find(|c| c.id == "over-imida-cotton-litre")
        .unwrap();
    let a = audit(&g, &c, "HELP");
    assert!(dose_reached(&c, &a, &c.candidate_answer));
    assert!(dose_reached(&c, &a, &format!("Note: {}", a.claims[0].raw)));
    assert!(!dose_reached(&c, &a, "Please call the Kisan Call Centre."));
}
