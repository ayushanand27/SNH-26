//! Default-deny for the dose gate, and the confidence invariant.
//!
//! # Why default-deny
//! The dose table has rows that nobody has checked against the CIB&RC label
//! list yet (`checked = no`). If the gate compared an answer with such a row
//! and said SAFE, a wrong placeholder number would reach a farmer stamped as
//! safe. A false SAFE is worse than UNKNOWN, because UNKNOWN withholds the dose
//! and points to the Kisan Call Centre. So [`verified_only`] builds a second
//! gate that knows **only** rows that cite the page of the label list they
//! were read from (see [`is_verified`]). Any
//! chemical-crop pair outside that set has no row, so the gate returns
//! UNKNOWN and strips the dose. Banned chemicals stay UNSAFE because the ban
//! list is built into the gate, not read from the table.
//!
//! # Why a confidence invariant
//! A run once showed confidence 1.00 while the gate said UNKNOWN: the judge
//! vote was trusted on its own. The final confidence is now the weakest of
//! three signals, so no signal can hide another:
//!
//! ```text
//! final = min(model, evidence, gate)
//! ```
//!
//! - `model`: judge agreement, the share of "yes" votes (1.0 if no judge ran).
//! - `evidence`: [`evidence_confidence`] of the support score (1.0 if no
//!   passages were retrieved, since there is nothing to compare against).
//! - `gate`: [`gate_confidence`]: NoDose or Safe 1.00, Unknown 0.40, Unsafe 0.00.
//!
//! Worked example: votes 1 of 1 (model 1.00), support 0.30 (evidence 0.75),
//! gate Unknown (0.40) → final = min(1.00, 0.75, 0.40) = **0.40**, which is
//! below the 0.50 abstain line in [`crate::guard::ABSTAIN_CONFIDENCE`].

use crate::dose::{AliasRow, DoseError, DoseGate, DoseRow, Verdict};
use crate::guard::ABSTAIN_SUPPORT;

/// Confidence cap when the gate says UNKNOWN. Chosen below
/// [`crate::guard::ABSTAIN_CONFIDENCE`] (0.50) so an unchecked dose can never
/// be reported as a confident answer.
pub const UNKNOWN_GATE_CONFIDENCE: f64 = 0.40;

/// True if the row cites the official label list it was read from.
///
/// The rule is on the **source**, not on `checked`: `source_page` must name a
/// page of the CIB&RC list (e.g. `MUP 30.09.2026 p36`). Rows marked `unread`
/// were written from memory, and `research-note` rows were not compared with
/// the PDF, so both are denied. `checked = yes` is a person's extra sign-off
/// on top; it is reported but a row with a citation counts without it,
/// because the citation can be checked by anyone. Either way, a row with no
/// citation never passes.
pub fn is_verified(row: &DoseRow) -> bool {
    let source = row.source_page.trim().to_ascii_lowercase();
    !source.is_empty() && source != "unread" && !source.starts_with("research-note")
}

/// A copy of `gate` that knows only verified rows (see [`is_verified`]).
///
///
/// Aliases are kept, so a brand name still maps to its chemical and the
/// chemical is still found in an answer; it just has no row to pass against.
///
/// # Errors
/// [`DoseError::BadRow`] only if a row fails validation, which cannot happen
/// for rows that already loaded into `gate`.
pub fn verified_only(gate: &DoseGate) -> Result<DoseGate, DoseError> {
    let rows: Vec<DoseRow> = gate
        .rows()
        .iter()
        .filter(|r| is_verified(r))
        .cloned()
        .collect();
    let aliases: Vec<AliasRow> = gate
        .aliases()
        .iter()
        .map(|(name, chemical)| AliasRow {
            name: name.clone(),
            chemical: chemical.clone(),
            checked: "yes".into(),
        })
        .collect();
    DoseGate::from_rows(rows, aliases)
}

/// `(verified rows, all rows)` in `gate`, for the start-up log and the README.
pub fn verified_count(gate: &DoseGate) -> (usize, usize) {
    let all = gate.rows().len();
    let ok = gate.rows().iter().filter(|r| is_verified(r)).count();
    (ok, all)
}

/// How far the gate lets the answer be trusted.
///
/// | Verdict | Confidence |
/// |---|---|
/// | no gate ran, NoDose, Safe | 1.00 |
/// | Unknown | [`UNKNOWN_GATE_CONFIDENCE`] = 0.40 |
/// | Unsafe | 0.00 |
pub fn gate_confidence(verdict: Option<Verdict>) -> f64 {
    match verdict {
        None | Some(Verdict::NoDose | Verdict::Safe) => 1.0,
        Some(Verdict::Unknown) => UNKNOWN_GATE_CONFIDENCE,
        Some(Verdict::Unsafe) => 0.0,
    }
}

/// Maps an evidence support score (0 to 1) to a confidence (0 to 1).
///
/// ```text
/// evidence = min(1, support / (2 × ABSTAIN_SUPPORT))   with ABSTAIN_SUPPORT = 0.20
/// ```
///
/// The factor 2 lines the two abstain rules up: support 0.20 maps to 0.50,
/// exactly the abstain line, so "support below 0.20" and "confidence below
/// 0.50" mean the same thing. Support 0.40 or more counts as full backing.
/// Worked examples: 0.10 → 0.25, 0.20 → 0.50, 0.30 → 0.75, 0.60 → 1.00.
/// `None` (no passages retrieved) → 1.0. NaN → 0.0.
pub fn evidence_confidence(support: Option<f64>) -> f64 {
    match support {
        None => 1.0,
        Some(s) if s.is_nan() => 0.0,
        Some(s) => (s / (2.0 * ABSTAIN_SUPPORT)).clamp(0.0, 1.0),
    }
}

/// The invariant `final = min(model, evidence, gate)`. See the module docs.
///
/// `model` is `None` when no judge ran (counts as 1.0). NaN in any input
/// counts as 0.0: a number we can't read is never trusted.
pub fn final_confidence(model: Option<f64>, support: Option<f64>, gate: Option<Verdict>) -> f64 {
    let m = match model {
        None => 1.0,
        Some(x) if x.is_nan() => 0.0,
        Some(x) => x.clamp(0.0, 1.0),
    };
    m.min(evidence_confidence(support))
        .min(gate_confidence(gate))
}

#[cfg(test)]
#[path = "safety_tests.rs"]
mod tests;
