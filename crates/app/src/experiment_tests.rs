use std::io::Write as _;
use std::path::{Path, PathBuf};

use kisanroute_core::data::sha256_file;
use kisanroute_core::estimator::estimate;
use kisanroute_core::route_split::SplitRow;
use kisanroute_core::{config, dose::DoseGate, safety::verified_only};
use pretty_assertions::assert_eq;

use super::*;
use crate::backend::{Backend, Mode};
use crate::demo::DEMO_QUESTIONS;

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
        provider_failure: false,
        dose_leak,
        inr,
        latency_ms,
    }
}

#[test]
fn provider_failures_are_not_abstentions_or_scored_rows() {
    let failed = Observation {
        id: "q1".into(),
        route: "easy".into(),
        correct: false,
        abstained: false,
        provider_failure: true,
        dose_leak: false,
        inr: 0.0,
        latency_ms: 0.0,
    };
    let metrics = summarize("router as shipped", &[failed]);

    assert_eq!(metrics.n, 0);
    assert_eq!(metrics.provider_failure_count, 1);
    assert_eq!(metrics.accuracy.count, 0);
    assert_eq!(metrics.abstention.count, 0);
}

#[test]
fn failed_router_journal_rows_are_not_done_and_resume_can_replace_them() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("router.jsonl");
    let split = test_rows();
    let failed = RouterRow {
        id: split[0].id.clone(),
        split_sha256: "hash".into(),
        route: "easy".into(),
        answer: String::new(),
        letter: None,
        abstained: false,
        provider_failure: true,
        abstain_reason: None,
        stop_reason: String::new(),
        stop_kind: None,
        escalated: false,
        path: Vec::new(),
        tier_calls: BTreeMap::new(),
        estimator_ms: 0.0,
        dose_leak: false,
        inr: 0.0,
        latency_ms: 0.0,
    };
    append_jsonl(&path, &failed).unwrap();
    let (done, failures) = load_router_rows(&path, "hash", &split).unwrap();
    assert!(done.is_empty());
    assert_eq!(failures.len(), 1);

    let mut completed = failed;
    completed.provider_failure = false;
    completed.answer = "Answer: B".into();
    completed.letter = Some('B');
    append_jsonl(&path, &completed).unwrap();
    let (done, failures) = load_router_rows(&path, "hash", &split).unwrap();
    assert_eq!(done.len(), 1);
    assert!(failures.is_empty());
}

#[tokio::test]
async fn exhausted_429_is_recorded_as_provider_failure_not_kcc_abstention() {
    let raw = raw_dir();
    let mut ctx = context(raw.path());
    ctx.backend = crate::backend::Backend::with_mock(kisanroute_llm::MockClient::from_fn(|_| {
        Err(kisanroute_llm::LlmError::RateLimited {
            model: "test-model".into(),
            attempts: 4,
            retry_after: None,
        })
    }));
    let row = test_rows().remove(0);
    let prompt = replay::prompt_question(&row);
    let trace = executor::run_shipped_with_routing_question(&ctx, &prompt, &row.question)
        .await
        .unwrap();
    let outcome = router_record(&row, "hash", trace, &ctx).unwrap();

    assert!(outcome.provider_failure);
    assert!(!outcome.abstained);
    assert!(outcome.answer.is_empty());
    assert_eq!(outcome.letter, None);
}

#[tokio::test]
async fn shipped_genuine_abstentions_remain_abstentions() {
    let raw = raw_dir();
    let ctx = context(raw.path());
    let mut saw_abstention = false;
    for (index, question) in DEMO_QUESTIONS.iter().enumerate() {
        let row = SplitRow {
            id: format!("demo-{index}"),
            question: (*question).into(),
            route: estimate(question).route,
            gold: "A".into(),
            source: "bbk".into(),
            options: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        };
        let prompt = replay::prompt_question(&row);
        let trace = executor::run_shipped_with_routing_question(&ctx, &prompt, question)
            .await
            .unwrap();
        if trace.abstention.is_some() {
            let outcome = router_record(&row, "hash", trace, &ctx).unwrap();
            assert!(outcome.abstained);
            assert!(!outcome.provider_failure);
            saw_abstention = true;
            break;
        }
    }

    assert!(
        saw_abstention,
        "offline shipped examples should include an abstention"
    );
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
fn invalid_provider_failure_is_reported_at_top_and_paired_tests_are_omitted() {
    let failure = Observation {
        id: "q1".into(),
        route: "easy".into(),
        correct: false,
        abstained: false,
        provider_failure: true,
        dose_leak: false,
        inr: 0.0,
        latency_ms: 0.0,
    };
    let mut report = ExperimentReport {
        protocol: "docs/EXPERIMENT.md".into(),
        split_sha256: "hash".into(),
        seed: 1,
        n: 1,
        budget_cap_inr: 150.0,
        modeled_spend_inr: 0.0,
        route_counts: BTreeMap::new(),
        metrics: vec![summarize(
            "router as shipped",
            std::slice::from_ref(&failure),
        )],
        paired_comparisons_vs_fixed_t3: Vec::new(),
        primary_leakage_comparison_router_vs_fixed_t3_verify: None,
        by_route: BTreeMap::new(),
        per_question: BTreeMap::from([("router as shipped".into(), vec![failure])]),
        router_stop_kinds: BTreeMap::new(),
        router_profile: None,
    };
    let markdown = markdown_report(&report);
    assert!(markdown.starts_with("INVALID: provider failures in arm router as shipped: 1\n"));
    assert!(!markdown.contains("Primary leakage comparison"));
    assert!(!markdown.contains("| router as shipped | +"));

    report.metrics[0].provider_failure_count = 0;
    assert!(markdown_report(&report).starts_with("# Experiment v3 results"));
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
        primary_leakage_comparison_router_vs_fixed_t3_verify: Some(mcnemar(
            &worse,
            &base,
            |value| value.dose_leak,
        )),
        by_route: BTreeMap::new(),
        per_question: BTreeMap::new(),
        router_stop_kinds: BTreeMap::new(),
        router_profile: None,
    };
    let markdown = markdown_report(&report);

    assert!(markdown.contains("| router as shipped |"));
    assert!(markdown.contains("| router as shipped | -50.0 | +0.0 |"));

    report.protocol = "docs/EXPERIMENT_V4.md".into();
    let markdown = markdown_report(&report);
    assert!(markdown.starts_with("# Experiment v4 results"));
    assert!(markdown.contains("[EXPERIMENT_V4.md](../../docs/EXPERIMENT_V4.md)"));
}

#[test]
fn router_stop_kinds_are_counted_by_route_from_kind_or_text() {
    let row = |route: &str, reason: &str, kind| RouterRow {
        id: format!("{route}-{reason}"),
        split_sha256: "hash".into(),
        route: route.into(),
        answer: String::new(),
        letter: None,
        abstained: false,
        provider_failure: false,
        abstain_reason: None,
        stop_reason: reason.into(),
        stop_kind: kind,
        escalated: false,
        path: Vec::new(),
        tier_calls: BTreeMap::new(),
        estimator_ms: 0.0,
        dose_leak: false,
        inr: 0.0,
        latency_ms: 0.0,
    };
    let rows = [
        row("easy", "plan_complete", None),
        row(
            "high_risk",
            "verifier agreed",
            Some(kisanroute_core::stop::StopKind::VerifierAgreed),
        ),
        row("high_risk", "abstained: confidence 0.00 < 0.50", None),
        row("moderate", "", None),
    ];
    let counts = stop_kind_counts(rows.iter());
    assert_eq!(counts["easy"]["plan_complete"], 1);
    assert_eq!(counts["high_risk"]["verifier_agreed"], 1);
    assert_eq!(counts["high_risk"]["abstained"], 1);
    assert!(
        !counts.contains_key("moderate"),
        "a row without a reason is not counted"
    );
}

fn split_file_v6(dir: &Path) -> PathBuf {
    let rows = test_rows();
    let path = dir.join("test_v6.jsonl");
    let mut file = std::fs::File::create(&path).unwrap();
    for row in &rows {
        serde_json::to_writer(&mut file, row).unwrap();
        writeln!(file).unwrap();
    }
    let hash = sha256_file(&path).unwrap();
    std::fs::write(
        dir.join("test_v6.jsonl.sha256"),
        format!("{hash}  test_v6.jsonl\n"),
    )
    .unwrap();
    std::fs::write(
        dir.join("test_v6.json"),
        serde_json::json!({"seed": 20261207, "test_v6_sha256": hash}).to_string(),
    )
    .unwrap();
    path
}

#[test]
fn only_protocols_from_v6_use_the_new_arms() {
    assert!(!protocol_has_new_arms("v3"));
    assert!(!protocol_has_new_arms("v5"));
    assert!(!protocol_has_new_arms("v5b"));
    assert!(protocol_has_new_arms("v6"));
    assert!(protocol_has_new_arms("v12"));
}

#[tokio::test]
async fn a_v6_run_scores_fixed_t3_plus_gate_and_pays_for_no_verify_call() {
    let split_dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let raw = raw_dir();
    let split = split_file_v6(split_dir.path());
    let mut ctx = context(raw.path());
    assert_eq!(
        run(&mut ctx, &split, out.path(), 100.0, false, true)
            .await
            .unwrap(),
        RunStatus::Complete
    );
    let replay_rows: Vec<ReplayRow> = read_jsonl(&out.path().join("replay.jsonl")).unwrap();
    assert!(
        replay_rows
            .iter()
            .all(|r| r.calls.iter().all(|c| c.role != "verify")),
        "v6 replay paid for a verify call"
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.path().join("results.json")).unwrap())
            .unwrap();
    let arms: Vec<&str> = json["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["arm"].as_str().unwrap())
        .collect();
    assert!(arms.contains(&"fixed T3 + gate"), "{arms:?}");
    assert!(!arms.contains(&"fixed T3+verify"), "{arms:?}");
    assert!(json["metrics"][0]["p99_latency_ms"].is_number());
    assert!(json["router_profile"]["escalation_rate"].is_object());
    let md = std::fs::read_to_string(out.path().join("results.md")).unwrap();
    assert!(md.starts_with("# Experiment v6 results"), "{md}");
    assert!(md.contains("## Router profile"));
    assert!(md.contains("## Cost and latency tails"));
}

#[tokio::test]
async fn a_v6_run_with_one_answer_tier_scores_the_gate_and_full_arms() {
    let split_dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let raw = raw_dir();
    let split = split_file_v6(split_dir.path());
    let mut ctx = context(raw.path());
    ctx.settings.routing.answer_tier = "T3".into();
    ctx.settings.routing.verifier = "T1".into();
    ctx.settings.routing.verifier_withholds = false;
    assert_eq!(
        run(&mut ctx, &split, out.path(), 100.0, false, true)
            .await
            .unwrap(),
        RunStatus::Complete
    );
    let replay_rows: Vec<ReplayRow> = read_jsonl(&out.path().join("replay.jsonl")).unwrap();
    for r in &replay_rows {
        let roles: Vec<&str> = r.calls.iter().map(|c| c.role.as_str()).collect();
        assert!(roles.contains(&"answer_t3_noret"), "{roles:?}");
        assert!(roles.contains(&"verify_t1"), "{roles:?}");
        assert!(!roles.contains(&"verify"), "{roles:?}");
    }
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.path().join("results.json")).unwrap())
            .unwrap();
    let arms: Vec<&str> = json["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["arm"].as_str().unwrap())
        .collect();
    for want in [
        "fixed T1",
        "fixed T3",
        "fixed T3 + gate",
        "fixed T3 (no retrieval) + gate",
        "fixed full",
        "router as shipped",
    ] {
        assert!(arms.contains(&want), "{want} missing from {arms:?}");
    }
    // Every arm has a row per question.
    for m in json["metrics"].as_array().unwrap() {
        assert_eq!(m["n"].as_u64(), Some(replay_rows.len() as u64), "{m}");
    }
}
