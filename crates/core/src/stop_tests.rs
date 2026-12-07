use pretty_assertions::assert_eq;

use super::*;

/// Every reason string the executor writes (see `crates/app/src/executor.rs`
/// and `live_calibrated.rs`), with its kind.
#[test]
fn every_executor_reason_has_its_kind() {
    let cases = [
        ("plan_complete", StopKind::PlanComplete),
        ("confident (0.92 ≥ 0.8)", StopKind::Confident),
        ("verifier agreed", StopKind::VerifierAgreed),
        (
            "verifier flagged: a second model disagreed (advisory, answer kept)",
            StopKind::VerifierFlagged,
        ),
        ("evidence supported (0.41)", StopKind::EvidenceSupported),
        (
            "escalated to T2 after low confidence (0.36); recheck agreed",
            StopKind::EscalatedRecheckAgreed,
        ),
        (
            "escalated to T2; recheck still disagreed, handing off to KCC",
            StopKind::RecheckDisagreed,
        ),
        (
            "escalated to T3 after low confidence (0.20); no recheck (lite)",
            StopKind::EscalatedNoRecheck,
        ),
        (
            "low confidence (0.20) and escalation reserve spent",
            StopKind::EscalationReserveSpent,
        ),
        ("dose gate blocked (UNKNOWN)", StopKind::DoseGateBlocked),
        (
            "dose gate (safety net) blocked (UNSAFE)",
            StopKind::DoseGateBlocked,
        ),
        (
            "dose gate table missing; dose withheld",
            StopKind::DoseTableMissing,
        ),
        ("abstained: confidence 0.05 < 0.50", StopKind::Abstained),
        (
            "abstained: calibrated: cell 0.31 < 0.50",
            StopKind::Abstained,
        ),
        ("input guard refused (off_topic)", StopKind::InputRefused),
        ("no model reachable", StopKind::NoModelReachable),
        (
            "label lookup (verified table, no model call)",
            StopKind::LabelLookup,
        ),
        ("calibrated: T1 and T3 agree", StopKind::Calibrated),
        ("something new", StopKind::Other),
    ];
    for (reason, kind) in cases {
        assert_eq!(classify(reason), kind, "{reason}");
    }
}

#[test]
fn kinds_serialise_as_their_snake_case_name() {
    for k in [
        StopKind::PlanComplete,
        StopKind::RecheckDisagreed,
        StopKind::Other,
    ] {
        assert_eq!(
            serde_json::to_string(&k).unwrap(),
            format!("\"{}\"", k.as_str())
        );
    }
}
