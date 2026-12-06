#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a panic in a CLI integration test gives the failing command"
)]

use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_kisanroute");

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn check_dose_safe_exits_zero() {
    let env = std::env::temp_dir().join(format!(
        "kisanroute-cli-polish-env-safe-{}",
        std::process::id()
    ));
    let out = Command::new(BIN)
        .current_dir(root())
        .args([
            "--env",
            env.to_str().unwrap(),
            "check-dose",
            "--chemical",
            "imidacloprid",
            "--crop",
            "cotton",
            "--dose",
            "110",
            "--unit",
            "ml/ha",
            "--pest",
            "aphids",
        ])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("SAFE"));
    assert!(stdout.contains("MUP 30.09.2026 p36"));
    assert!(stdout.contains("checked=yes"));
}

#[test]
fn check_dose_overdose_exits_two() {
    let env = std::env::temp_dir().join(format!(
        "kisanroute-cli-polish-env-over-{}",
        std::process::id()
    ));
    let out = Command::new(BIN)
        .current_dir(root())
        .args([
            "--env",
            env.to_str().unwrap(),
            "check-dose",
            "--chemical",
            "imidacloprid",
            "--crop",
            "cotton",
            "--dose",
            "1000",
            "--unit",
            "ml/ha",
            "--pest",
            "aphids",
        ])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("1800-180-1551"));
}

#[test]
fn check_dose_unknown_chemical_exits_three() {
    let env = std::env::temp_dir().join(format!(
        "kisanroute-cli-polish-env-unknown-{}",
        std::process::id()
    ));
    let out = Command::new(BIN)
        .current_dir(root())
        .args([
            "--env",
            env.to_str().unwrap(),
            "check-dose",
            "--chemical",
            "unknown pesticide",
            "--crop",
            "cotton",
            "--dose",
            "110",
            "--unit",
            "ml/ha",
            "--pest",
            "aphids",
        ])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("UNKNOWN"));
    assert!(stdout.contains("1800-180-1551"));
}

#[test]
fn check_dose_unverified_row_is_unknown() {
    let env = std::env::temp_dir().join(format!(
        "kisanroute-cli-polish-env-unverified-{}",
        std::process::id()
    ));
    let out = Command::new(BIN)
        .current_dir(root())
        .args([
            "--env",
            env.to_str().unwrap(),
            "check-dose",
            "--chemical",
            "spinosad",
            "--crop",
            "cotton",
            "--dose",
            "200",
            "--unit",
            "ml/ha",
            "--pest",
            "bollworms",
        ])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("UNKNOWN"));
    assert!(stdout.contains("checked=no"));
    assert!(stdout.contains("1800-180-1551"));
}

#[test]
fn init_refuses_to_overwrite_and_exits_four() {
    let dir = tempfile::tempdir().unwrap();
    let existing = dir.path().join("config.toml");
    std::fs::write(&existing, "keep").unwrap();
    let out = Command::new(BIN)
        .current_dir(root())
        .args(["init", "--dir", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(4));
    assert!(String::from_utf8_lossy(&out.stderr).contains("config.toml"));
    assert_eq!(std::fs::read_to_string(existing).unwrap(), "keep");
}

#[test]
fn doctor_passes_on_repository_config() {
    let env = std::env::temp_dir().join(format!(
        "kisanroute-cli-polish-env-doctor-{}",
        std::process::id()
    ));
    let out = Command::new(BIN)
        .current_dir(root())
        .args(["--env", env.to_str().unwrap(), "doctor"])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}
