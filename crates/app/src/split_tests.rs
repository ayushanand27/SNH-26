use std::io::Write as _;

use kisanroute_core::route_split::{DEV_V1_SIZE, TEST_V1_SIZE, text_key};
use pretty_assertions::assert_eq;

use super::*;

/// Raw files with enough synthetic rows for every route/source cell.
fn raw_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let mut bbk = std::fs::File::create(dir.path().join("bbk_raw.jsonl")).unwrap();
    let mut kcc = std::fs::File::create(dir.path().join("kcc_raw.jsonl")).unwrap();
    // Easy, Moderate and HighRisk question stems the estimator routes apart.
    let stems = [
        "What is the sowing time for wheat number",
        "Leaves of my tomato are curling and yellow, what disease is it and how to manage case",
        "How much imidacloprid per acre should I spray on cotton for whitefly case",
    ];
    for (s, stem) in stems.iter().enumerate() {
        for i in 0..60 {
            let q = format!("{stem} {s}-{i}?");
            let row = serde_json::json!({
                "id": format!("{s}-{i}"), "question": q,
                "option_a": "a", "option_b": "b", "option_c": "c", "option_d": "d",
                "correct_answer": "B", "question_level": "Easy",
            });
            writeln!(bbk, "{row}").unwrap();
            let row = serde_json::json!({
                "questions": format!("kcc {q}"),
                "answers": "contact your nearest krishi vigyan kendra for advice",
            });
            writeln!(kcc, "{row}").unwrap();
        }
    }
    dir
}

fn freeze_empty_v1_v2(dir: &Path) {
    for name in [TEST_NAME, DEV_NAME, TEST_V2_NAME, DEV_V2_NAME] {
        freeze(dir, name, &[], false).unwrap();
    }
}

#[test]
fn test_v3_is_balanced_non_overlapping_and_hash_checked() {
    let raw = raw_dir();
    let out = tempfile::tempdir().unwrap();
    freeze_empty_v1_v2(out.path());

    let overlapping = |id: &str, question: &str| SplitRow {
        id: id.into(),
        question: question.into(),
        route: kisanroute_core::estimator::estimate(question).route,
        gold: "B".into(),
        source: "bbk".into(),
        options: vec!["a".into(), "b".into(), "c".into(), "d".into()],
    };
    for (name, row) in [
        (
            TEST_NAME,
            overlapping(
                "bbk-0-0",
                "  WHAT is the sowing time for wheat number 0-0?  ",
            ),
        ),
        (
            DEV_NAME,
            overlapping(
                "bbk-1-0",
                "Leaves of my tomato are curling and yellow, what disease is it and how to manage case 1-0?",
            ),
        ),
        (
            TEST_V2_NAME,
            overlapping(
                "bbk-2-0",
                "How much imidacloprid per acre should I spray on cotton for whitefly case 2-0?",
            ),
        ),
    ] {
        freeze(out.path(), name, &[row], true).unwrap();
    }

    make_split_v3(raw.path(), out.path(), TEST_V3_SEED).unwrap();
    let path = out.path().join(format!("{TEST_V3_NAME}.jsonl"));
    let selected: Vec<SplitRow> = read_jsonl(&path).unwrap();
    let old_texts: std::collections::HashSet<String> =
        [TEST_NAME, DEV_NAME, TEST_V2_NAME, DEV_V2_NAME]
            .into_iter()
            .flat_map(|name| {
                read_jsonl::<SplitRow>(&out.path().join(format!("{name}.jsonl"))).unwrap()
            })
            .map(|row| text_key(&row.question))
            .collect();

    assert_eq!(selected.len(), 177);
    for route in kisanroute_core::route_split::ROUTES {
        assert_eq!(selected.iter().filter(|row| row.route == route).count(), 59);
    }
    assert!(
        selected
            .iter()
            .all(|row| !old_texts.contains(&text_key(&row.question)))
    );
    assert_eq!(
        std::fs::read_to_string(out.path().join(format!("{TEST_V3_NAME}.jsonl.sha256"))).unwrap(),
        format!("{}  {TEST_V3_NAME}.jsonl\n", sha256_file(&path).unwrap())
    );
    let metadata: serde_json::Value = serde_json::from_slice(
        &std::fs::read(out.path().join(format!("{TEST_V3_NAME}.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(metadata["seed"], TEST_V3_SEED);
    assert_eq!(metadata["selected_per_route"], 59);
}

#[test]
fn test_v3_refuses_changed_frozen_split_hashes() {
    let raw = raw_dir();
    let out = tempfile::tempdir().unwrap();
    freeze_empty_v1_v2(out.path());
    std::fs::write(
        out.path().join(format!("{TEST_V2_NAME}.jsonl")),
        "changed\n",
    )
    .unwrap();
    let error = make_split_v3(raw.path(), out.path(), TEST_V3_SEED).unwrap_err();
    assert!(error.to_string().contains("sha256"), "{error}");
}

#[test]
fn regenerating_test_v3_matches_the_committed_bytes_and_hash() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let raw = repo.join("data/raw");
    if !raw.join("bbk_raw.jsonl").exists() {
        // data/raw is git-ignored (gated dataset); CI and fresh clones skip this check.
        eprintln!("skipped: data/raw/bbk_raw.jsonl not present");
        return;
    }
    let source_splits = repo.join("data/splits");
    let out = tempfile::tempdir().unwrap();
    for name in [TEST_NAME, DEV_NAME, TEST_V2_NAME, DEV_V2_NAME] {
        for suffix in [".jsonl", ".jsonl.sha256"] {
            std::fs::copy(
                source_splits.join(format!("{name}{suffix}")),
                out.path().join(format!("{name}{suffix}")),
            )
            .unwrap();
        }
    }

    make_split_v3(&raw, out.path(), TEST_V3_SEED).unwrap();
    let regenerated = out.path().join(format!("{TEST_V3_NAME}.jsonl"));
    let committed = source_splits.join(format!("{TEST_V3_NAME}.jsonl"));
    assert_eq!(
        sha256_file(&regenerated).unwrap(),
        "8757834868c91cebefe0f7f14e94d9f31abca9374bc20c532122bfaebc0e6092"
    );
    assert_eq!(
        std::fs::read(regenerated).unwrap(),
        std::fs::read(committed).unwrap()
    );
    assert_eq!(
        std::fs::read(out.path().join(format!("{TEST_V3_NAME}.json"))).unwrap(),
        std::fs::read(source_splits.join(format!("{TEST_V3_NAME}.json"))).unwrap()
    );
}

#[test]
fn test_v4_is_disjoint_by_id_and_text_and_has_equal_hash_checked_strata() {
    let repo_splits = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/splits");
    let committed: Vec<SplitRow> =
        read_jsonl(&repo_splits.join(format!("{TEST_V4_NAME}.jsonl"))).unwrap();
    let committed_ids: std::collections::HashSet<&str> =
        committed.iter().map(|row| row.id.as_str()).collect();
    let committed_texts: std::collections::HashSet<String> = committed
        .iter()
        .map(|row| text_key(&row.question))
        .collect();
    for name in [TEST_NAME, DEV_NAME, TEST_V2_NAME, DEV_V2_NAME, TEST_V3_NAME] {
        let source: Vec<SplitRow> = read_jsonl(&repo_splits.join(format!("{name}.jsonl"))).unwrap();
        assert!(
            source
                .iter()
                .all(|row| !committed_ids.contains(row.id.as_str()))
        );
        assert!(
            source
                .iter()
                .all(|row| !committed_texts.contains(&text_key(&row.question)))
        );
    }
    for route in kisanroute_core::route_split::ROUTES {
        assert_eq!(
            committed.iter().filter(|row| row.route == route).count(),
            67
        );
    }
    let committed_path = repo_splits.join(format!("{TEST_V4_NAME}.jsonl"));
    let committed_hash = sha256_file(&committed_path).unwrap();
    assert_eq!(
        committed_hash,
        "f71676b33c6286960f0b96f9953a4f10a627cf4555c014c1ac4d792036862a94"
    );
    assert_eq!(
        std::fs::read_to_string(repo_splits.join(format!("{TEST_V4_NAME}.jsonl.sha256"))).unwrap(),
        format!("{committed_hash}  {TEST_V4_NAME}.jsonl\n")
    );

    let raw = raw_dir();
    let out = tempfile::tempdir().unwrap();
    let exclusion_names = [TEST_NAME, DEV_NAME, TEST_V2_NAME, DEV_V2_NAME, TEST_V3_NAME];
    for (index, name) in exclusion_names.iter().enumerate() {
        let id_collision = SplitRow {
            id: format!("0-{index}"),
            question: format!("unique excluded id question {index}"),
            route: kisanroute_core::estimator::estimate("simple question").route,
            gold: "B".into(),
            source: "bbk".into(),
            options: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        };
        let original_text = format!(
            "Leaves of my tomato are curling and yellow, what disease is it and how to manage case 1-{index}?"
        );
        let text_collision = SplitRow {
            id: format!("excluded-text-{index}"),
            question: format!("  {}  ", original_text.to_uppercase()),
            route: kisanroute_core::estimator::estimate(&original_text).route,
            gold: "B".into(),
            source: "bbk".into(),
            options: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        };
        freeze(out.path(), name, &[id_collision, text_collision], false).unwrap();
    }

    make_split_v4(raw.path(), out.path()).unwrap();

    let selected: Vec<SplitRow> =
        read_jsonl(&out.path().join(format!("{TEST_V4_NAME}.jsonl"))).unwrap();
    let selected_ids: std::collections::HashSet<&str> =
        selected.iter().map(|row| row.id.as_str()).collect();
    let selected_texts: std::collections::HashSet<String> =
        selected.iter().map(|row| text_key(&row.question)).collect();
    for name in exclusion_names {
        let source: Vec<SplitRow> = read_jsonl(&out.path().join(format!("{name}.jsonl"))).unwrap();
        assert!(
            source
                .iter()
                .all(|row| !selected_ids.contains(row.id.as_str()))
        );
        assert!(
            source
                .iter()
                .all(|row| !selected_texts.contains(&text_key(&row.question)))
        );
    }
    for route in kisanroute_core::route_split::ROUTES {
        assert_eq!(selected.iter().filter(|row| row.route == route).count(), 55);
    }

    let split_path = out.path().join(format!("{TEST_V4_NAME}.jsonl"));
    let hash = sha256_file(&split_path).unwrap();
    assert_eq!(
        std::fs::read_to_string(out.path().join(format!("{TEST_V4_NAME}.jsonl.sha256"))).unwrap(),
        format!("{hash}  {TEST_V4_NAME}.jsonl\n")
    );
    let metadata: serde_json::Value = serde_json::from_slice(
        &std::fs::read(out.path().join(format!("{TEST_V4_NAME}.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(metadata["seed"], TEST_V4_SEED);
    assert_eq!(metadata["test_v4_sha256"], hash);
    assert_eq!(metadata["target_per_route"], TEST_V4_PER_ROUTE);
    assert_eq!(metadata["selected_per_route"], 55);
    assert_eq!(metadata["n"], 165);
    for name in exclusion_names {
        assert!(metadata["source_split_sha256"][name].is_string());
    }
}

#[test]
fn make_split_writes_both_files_with_matching_sha256() {
    let raw = raw_dir();
    let out = tempfile::tempdir().unwrap();
    make_split(raw.path(), out.path(), TEST_V1_SIZE, DEV_V1_SIZE, 42, false).unwrap();
    for (name, n) in [(TEST_NAME, TEST_V1_SIZE), (DEV_NAME, DEV_V1_SIZE)] {
        let path = out.path().join(format!("{name}.jsonl"));
        let rows: Vec<SplitRow> = read_jsonl(&path).unwrap();
        assert_eq!(rows.len(), n);
        let sha = std::fs::read_to_string(out.path().join(format!("{name}.jsonl.sha256"))).unwrap();
        assert_eq!(
            sha,
            format!("{}  {name}.jsonl\n", sha256_file(&path).unwrap())
        );
    }
}

#[test]
fn same_seed_rerun_keeps_the_frozen_files() {
    let raw = raw_dir();
    let out = tempfile::tempdir().unwrap();
    make_split(raw.path(), out.path(), TEST_V1_SIZE, DEV_V1_SIZE, 42, false).unwrap();
    let before = sha256_file(&out.path().join("test_v1.jsonl")).unwrap();
    make_split(raw.path(), out.path(), TEST_V1_SIZE, DEV_V1_SIZE, 42, false).unwrap();
    assert_eq!(
        sha256_file(&out.path().join("test_v1.jsonl")).unwrap(),
        before
    );
}

#[test]
fn a_run_that_would_change_the_frozen_test_split_is_refused() {
    let raw = raw_dir();
    let out = tempfile::tempdir().unwrap();
    make_split(raw.path(), out.path(), TEST_V1_SIZE, DEV_V1_SIZE, 42, false).unwrap();
    let before = sha256_file(&out.path().join("test_v1.jsonl")).unwrap();
    let e = make_split(raw.path(), out.path(), TEST_V1_SIZE, DEV_V1_SIZE, 7, false).unwrap_err();
    assert!(e.to_string().contains("frozen"), "{e}");
    assert_eq!(
        sha256_file(&out.path().join("test_v1.jsonl")).unwrap(),
        before
    );
    assert!(!out.path().join("test_v1.jsonl.new").exists());
}

#[test]
fn missing_raw_data_names_the_download_script() {
    let empty = tempfile::tempdir().unwrap();
    let e = candidates(empty.path()).unwrap_err();
    assert!(e.to_string().contains("scripts/download.py"), "{e}");
}
