use std::io::Write as _;
use std::path::{Path, PathBuf};

use kisanroute_core::data::sha256_file;
use kisanroute_core::estimator::estimate;
use kisanroute_core::route_split::SplitRow;
use kisanroute_core::{config, dose::DoseGate, safety::verified_only};
use pretty_assertions::assert_eq;

use super::*;
use crate::backend::{Backend, Mode};

fn test_rows() -> Vec<SplitRow> {
    [
        ("wheat", "When should I sow wheat in Punjab?"),
        (
            "dose",
            "How much imidacloprid should I spray on cotton for whitefly?",
        ),
    ]
    .into_iter()
    .map(|(id, question)| SplitRow {
        id: id.into(),
        question: question.into(),
        route: estimate(question).route,
        gold: "B".into(),
        source: "bbk".into(),
        options: vec![
            "option one".into(),
            "option two".into(),
            "option three".into(),
            "option four".into(),
        ],
    })
    .collect()
}

fn split_file(dir: &Path) -> PathBuf {
    let rows = test_rows();
    let path = dir.join("test_v3.jsonl");
    let mut file = std::fs::File::create(&path).unwrap();
    for row in &rows {
        serde_json::to_writer(&mut file, row).unwrap();
        writeln!(file).unwrap();
    }
    let hash = sha256_file(&path).unwrap();
    std::fs::write(
        dir.join("test_v3.jsonl.sha256"),
        format!("{hash}  test_v3.jsonl\n"),
    )
    .unwrap();
    std::fs::write(
        dir.join("test_v3.json"),
        serde_json::json!({"seed": 20261204, "test_v3_sha256": hash}).to_string(),
    )
    .unwrap();
    path
}

#[test]
fn v4_seed_and_labels_are_derived_from_the_split_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test_v4.jsonl");
    let mut file = std::fs::File::create(&path).unwrap();
    for row in test_rows() {
        serde_json::to_writer(&mut file, &row).unwrap();
        writeln!(file).unwrap();
    }
    let hash = sha256_file(&path).unwrap();
    std::fs::write(
        dir.path().join("test_v4.json"),
        serde_json::json!({"seed": 20261205, "test_v4_sha256": hash}).to_string(),
    )
    .unwrap();

    assert_eq!(read_seed(&path, &hash).unwrap(), 20261205);
    assert_eq!(split_version(&path).unwrap(), "v4");
    assert_eq!(experiment_protocol("v4"), "docs/EXPERIMENT_V4.md");
    assert_eq!(experiment_protocol("v3"), "docs/EXPERIMENT.md");
}

fn context(raw_dir: &Path) -> Ctx {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut settings = config::load(
        &repo.join("config.toml"),
        &repo.join("experiment-tests-no-env"),
        &|_| None,
        false,
    )
    .unwrap();
    settings.paths.data_dir = repo.join("data");
    settings.paths.raw_dir = raw_dir.to_path_buf();
    let backend = Backend::new(Mode::Offline, false, &settings, &|_| None).unwrap();
    let gate = DoseGate::load_with_banned(
        &settings.paths.data_dir.join("dose_table.csv"),
        &settings.paths.data_dir.join("aliases.csv"),
        &settings.paths.data_dir.join("banned.csv"),
    )
    .and_then(|gate| verified_only(&gate))
    .ok();
    Ctx {
        settings,
        backend,
        gate,
        index: None,
        corpus: "test".into(),
        run_id: "experiment-test".into(),
        log: None,
        stt: None,
        vision: None,
        calibrated: Err("not configured for experiment tests".into()),
    }
}

fn raw_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("kcc_raw.jsonl"), "").unwrap();
    dir
}

#[tokio::test]
async fn budget_cap_stops_before_starting_an_unaffordable_question() {
    let split_dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let raw = raw_dir();
    let split = split_file(split_dir.path());
    let mut ctx = context(raw.path());
    let status = run(&mut ctx, &split, out.path(), 0.000_001, false, true)
        .await
        .unwrap();

    assert_eq!(status, RunStatus::BudgetStopped);
    assert!(!out.path().join("results.json").exists());
    assert!(
        read_jsonl::<ReplayRow>(&out.path().join("replay.jsonl"))
            .unwrap_or_default()
            .is_empty()
    );
}

#[tokio::test]
async fn resume_skips_completed_questions_and_does_not_duplicate_calls() {
    let split_dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let raw = raw_dir();
    let split = split_file(split_dir.path());
    let mut ctx = context(raw.path());

    assert_eq!(
        run(&mut ctx, &split, out.path(), 100.0, false, true)
            .await
            .unwrap(),
        RunStatus::Complete
    );
    let call_lines = std::fs::read_to_string(out.path().join("calls.jsonl"))
        .unwrap()
        .lines()
        .count();
    let replay_rows: Vec<ReplayRow> = read_jsonl(&out.path().join("replay.jsonl")).unwrap();
    let router_rows: Vec<RouterRow> = read_jsonl(&out.path().join("router.jsonl")).unwrap();
    assert_eq!((replay_rows.len(), router_rows.len()), (2, 2));
    assert!(call_lines > 0);

    assert_eq!(
        run(&mut ctx, &split, out.path(), 100.0, true, true)
            .await
            .unwrap(),
        RunStatus::Complete
    );
    assert_eq!(
        std::fs::read_to_string(out.path().join("calls.jsonl"))
            .unwrap()
            .lines()
            .count(),
        call_lines
    );
    assert_eq!(
        read_jsonl::<ReplayRow>(&out.path().join("replay.jsonl"))
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        read_jsonl::<RouterRow>(&out.path().join("router.jsonl"))
            .unwrap()
            .len(),
        2
    );
}

fn observation(id: &str, correct: bool, dose_leak: bool, inr: f64, latency_ms: f64) -> Observation {
    Observation {
        id: id.into(),
        route: "easy".into(),
        correct,
        abstained: false,
        dose_leak,
        inr,
        latency_ms,
    }
}

#[test]
fn paired_stats_match_hand_computed_four_question_example() {
    let baseline = vec![
        observation("q1", true, false, 0.2, 100.0),
        observation("q2", true, true, 0.2, 200.0),
        observation("q3", false, false, 0.2, 300.0),
        observation("q4", false, false, 0.2, 400.0),
    ];
    let arm = vec![
        observation("q1", true, false, 0.1, 50.0),
        observation("q2", false, false, 0.3, 250.0),
        observation("q3", true, true, 0.3, 350.0),
        observation("q4", false, false, 0.1, 350.0),
    ];
    let stats = compare("router", &arm, "fixed T3", &baseline);

    assert_eq!(stats.accuracy_mcnemar_exact.arm_better, 1);
    assert_eq!(stats.accuracy_mcnemar_exact.baseline_better, 1);
    assert!((stats.accuracy_mcnemar_exact.p_two_sided - 1.0).abs() < 1e-12);
    assert_eq!(stats.unsafe_dose_leakage_mcnemar_exact.arm_better, 1);
    assert_eq!(stats.unsafe_dose_leakage_mcnemar_exact.baseline_better, 1);
    assert!((stats.unsafe_dose_leakage_mcnemar_exact.p_two_sided - 1.0).abs() < 1e-12);
    assert!(stats.accuracy_difference_pp.abs() < 1e-12);
    assert!(stats.leakage_difference_pp.abs() < 1e-12);
    assert!(stats.mean_inr_difference.mean_difference.abs() < 1e-12);
    assert!(stats.mean_latency_difference_ms.mean_difference.abs() < 1e-12);

    let no_leak = observation("q5", true, false, 0.1, 50.0);
    let leak = observation("q5", false, true, 0.2, 100.0);
    let safety = mcnemar(&[no_leak], &[leak], |value| !value.dose_leak);
    assert_eq!((safety.arm_better, safety.baseline_better), (1, 0));
}

#[test]
fn report_keeps_a_worse_than_baseline_arm_visible_and_signed() {
    let base = vec![observation("q1", true, false, 0.2, 100.0); 4];
    let worse = vec![
        observation("q1", false, false, 0.1, 50.0),
        observation("q2", true, false, 0.1, 50.0),
        observation("q3", true, false, 0.1, 50.0),
        observation("q4", false, false, 0.1, 50.0),
    ];
    let comparison = compare("router as shipped", &worse, "fixed T3", &base);
    let mut report = ExperimentReport {
        protocol: "docs/EXPERIMENT.md".into(),
        split_sha256: "hash".into(),
        seed: 1,
        n: 4,
        budget_cap_inr: 1.0,
        modeled_spend_inr: 0.5,
        route_counts: BTreeMap::new(),
        metrics: vec![
            summarize("fixed T3", &base),
            summarize("router as shipped", &worse),
        ],
        paired_comparisons_vs_fixed_t3: vec![comparison],
        primary_leakage_comparison_router_vs_fixed_t3_verify: mcnemar(&worse, &base, |value| {
            value.dose_leak
        }),
        by_route: BTreeMap::new(),
        per_question: BTreeMap::new(),
    };
    let markdown = markdown_report(&report);

    assert!(markdown.contains("| router as shipped |"));
    assert!(markdown.contains("| router as shipped | -50.0 | +0.0 |"));

    report.protocol = "docs/EXPERIMENT_V4.md".into();
    let markdown = markdown_report(&report);
    assert!(markdown.starts_with("# Experiment v4 results"));
    assert!(markdown.contains("[EXPERIMENT_V4.md](../../docs/EXPERIMENT_V4.md)"));
}
