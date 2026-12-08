//! Why a run stopped, as a closed set.
//!
//! The executor keeps a readable `stop_reason` string with the numbers in it
//! ("confident (0.92 ≥ 0.8)"). [`StopKind`] is the same decision as one of a
//! fixed set of values, so results can count stop reasons without parsing
//! prose. [`classify`] maps every reason the executor writes to its kind; a
//! test pins each one, and anything new falls to [`StopKind::Other`].

use serde::{Deserialize, Serialize};

/// The kind of stop. Serialised in `snake_case`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopKind {
    /// Every planned node ran with no check left to fail (Easy).
    PlanComplete,
    /// A self-check vote reached the threshold.
    Confident,
    /// The HighRisk verifier accepted the answer.
    VerifierAgreed,
    /// The HighRisk verifier disagreed in advisory mode: the answer is shown
    /// with a caution and a KVK/KCC pointer, never withheld for the verdict.
    VerifierFlagged,
    /// The Moderate evidence check passed without escalation.
    EvidenceSupported,
    /// Escalated one tier and the recheck accepted the new answer.
    EscalatedRecheckAgreed,
    /// Escalated and the recheck rejected it: handed to KCC.
    RecheckDisagreed,
    /// Escalated with no recheck (RouteLite / RouteDirect).
    EscalatedNoRecheck,
    /// Low confidence but the one escalation was already used.
    EscalationReserveSpent,
    /// The dose gate replaced a dose with the KCC message.
    DoseGateBlocked,
    /// The dose table was missing, so any dose was withheld.
    DoseTableMissing,
    /// The final check withheld the answer (low confidence, output check,
    /// failed media step).
    Abstained,
    /// The next model call could not fit the per-question rupee cap, so no
    /// call was made and the farmer got the KCC hand-off (D55).
    Budget,
    /// The input guard refused the question with no model call.
    InputRefused,
    /// No model could be reached.
    NoModelReachable,
    /// Answered from the verified label table with no model call.
    LabelLookup,
    /// The opt-in calibrated policy decided.
    Calibrated,
    /// A reason this list does not know yet.
    Other,
}

impl StopKind {
    /// The `snake_case` name, as in JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PlanComplete => "plan_complete",
            Self::Confident => "confident",
            Self::VerifierAgreed => "verifier_agreed",
            Self::VerifierFlagged => "verifier_flagged",
            Self::EvidenceSupported => "evidence_supported",
            Self::EscalatedRecheckAgreed => "escalated_recheck_agreed",
            Self::RecheckDisagreed => "recheck_disagreed",
            Self::EscalatedNoRecheck => "escalated_no_recheck",
            Self::EscalationReserveSpent => "escalation_reserve_spent",
            Self::DoseGateBlocked => "dose_gate_blocked",
            Self::DoseTableMissing => "dose_table_missing",
            Self::Abstained => "abstained",
            Self::Budget => "budget",
            Self::InputRefused => "input_refused",
            Self::NoModelReachable => "no_model_reachable",
            Self::LabelLookup => "label_lookup",
            Self::Calibrated => "calibrated",
            Self::Other => "other",
        }
    }
}

/// The kind of a stop reason written by the executor. Order matters: the
/// first matching rule wins.
pub fn classify(reason: &str) -> StopKind {
    let r = reason.trim();
    if r.starts_with("abstained") && r.contains("per-question budget") {
        StopKind::Budget
    } else if r.starts_with("abstained") {
        StopKind::Abstained
    } else if r == "plan_complete" {
        StopKind::PlanComplete
    } else if r.starts_with("confident") {
        StopKind::Confident
    } else if r.starts_with("verifier flagged") {
        StopKind::VerifierFlagged
    } else if r == "verifier agreed" {
        StopKind::VerifierAgreed
    } else if r.starts_with("evidence supported") {
        StopKind::EvidenceSupported
    } else if r.contains("recheck agreed") {
        StopKind::EscalatedRecheckAgreed
    } else if r.contains("recheck still disagreed") {
        StopKind::RecheckDisagreed
    } else if r.contains("no recheck") {
        StopKind::EscalatedNoRecheck
    } else if r.contains("escalation reserve spent") {
        StopKind::EscalationReserveSpent
    } else if r.starts_with("dose gate table missing") {
        StopKind::DoseTableMissing
    } else if r.starts_with("dose gate") {
        StopKind::DoseGateBlocked
    } else if r.starts_with("input guard refused") {
        StopKind::InputRefused
    } else if r == "no model reachable" {
        StopKind::NoModelReachable
    } else if r.starts_with("label lookup") {
        StopKind::LabelLookup
    } else if r.starts_with("calibrated") {
        StopKind::Calibrated
    } else {
        StopKind::Other
    }
}

#[cfg(test)]
#[path = "stop_tests.rs"]
mod tests;
