use std::io::Write as _;

use kisanroute_core::route_split::{DEV_V1_SIZE, TEST_V1_SIZE};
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
