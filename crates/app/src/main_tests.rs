use std::path::PathBuf;

use super::*;

fn repo_data() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

/// A temp data dir holding copies of the real tables, minus `skip`, with
/// `bad` (file name, contents) written over one of them.
fn data_dir(name: &str, skip: Option<&str>, bad: Option<(&str, &str)>) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kisanroute-gate-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["dose_table.csv", "aliases.csv", "banned.csv"] {
        if Some(f) != skip {
            std::fs::copy(repo_data().join(f), dir.join(f)).unwrap();
        }
    }
    if let Some((f, body)) = bad {
        std::fs::write(dir.join(f), body).unwrap();
    }
    dir
}

#[test]
fn real_tables_load_when_required() {
    let g = load_gate(&repo_data(), true).unwrap();
    assert!(g.is_some());
}

#[test]
fn missing_tables_fail_closed_at_startup_for_ask_and_serve() {
    for f in ["dose_table.csv", "aliases.csv", "banned.csv"] {
        let dir = data_dir(&format!("missing-{f}"), Some(f), None);
        let err = load_gate(&dir, true).unwrap_err();
        assert!(
            format!("{err:#}").contains("refusing to start"),
            "{f}: {err:#}"
        );
    }
}

#[test]
fn malformed_tables_fail_closed_at_startup() {
    let dir = data_dir(
        "malformed-dose",
        None,
        Some(("dose_table.csv", "not,a,dose\ntable\n")),
    );
    assert!(load_gate(&dir, true).is_err());
    let dir = data_dir(
        "malformed-banned",
        None,
        Some(("banned.csv", "foo,bar\nx,y\n")),
    );
    assert!(load_gate(&dir, true).is_err());
}

#[test]
fn tools_and_evals_still_run_without_a_gate() {
    let dir = data_dir("tools", Some("dose_table.csv"), None);
    assert!(load_gate(&dir, false).unwrap().is_none());
}

#[test]
fn only_ask_and_serve_require_the_safety_tables() {
    let parse = |args: &[&str]| Cli::try_parse_from(args).unwrap().cmd;
    assert!(needs_safety_tables(&parse(&["kisanroute", "ask", "q"])));
    assert!(needs_safety_tables(&parse(&["kisanroute", "serve"])));
    assert!(!needs_safety_tables(&parse(&["kisanroute", "smoke"])));
}
