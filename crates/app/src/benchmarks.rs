//! The dashboard's "Benchmarks & Proofs" data, read from committed files.
//!
//! - `GET /api/benchmarks`: the test_v2 cross-family table, the Pareto
//!   flags, the calibrated policy's high-risk row and its ECE, parsed from
//!   `results/bakeoff_test_v2.md` as compiled into the binary. Nothing is
//!   typed in by hand: if the file changes, the chart changes.
//! - `GET /api/dose-evidence`: every row of `dose_table.csv` in the data
//!   directory with its `checked` value and whether the running gate uses
//!   it. The served gate keeps only `checked=yes` rows, so a dose for any
//!   other row has no label to match and fails closed to UNKNOWN.

use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use serde::Serialize;

use kisanroute_core::dose::{DoseGate, DoseRow};

use crate::executor::Ctx;

/// The committed test_v2 bakeoff report.
const BAKEOFF_TEST_V2: &str = include_str!("../../../results/bakeoff_test_v2.md");
/// Repository path of [`BAKEOFF_TEST_V2`], shown as the chart's source.
const BAKEOFF_SOURCE: &str = "results/bakeoff_test_v2.md";

/// One policy row of the cross-family table.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PolicyPoint {
    /// Policy name as written in the report (`fixed T3`, `calibrated`, ...).
    pub name: String,
    /// Accuracy, percent.
    pub accuracy: f64,
    /// 95% CI low, percent.
    pub ci_lo: f64,
    /// 95% CI high, percent.
    pub ci_hi: f64,
    /// Wrong answers, percent.
    pub wrong: f64,
    /// Abstentions, percent.
    pub abstain: f64,
    /// Rupees per 1,000 questions.
    pub inr_per_1k: f64,
    /// Mean latency, ms.
    pub mean_ms: f64,
    /// p95 latency, ms.
    pub p95_ms: f64,
    /// On the INR-vs-accuracy Pareto front, per the report.
    pub pareto: bool,
}

/// Everything the Benchmarks tab plots.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Benchmarks {
    /// Where the numbers come from.
    pub source: &'static str,
    /// The report's first heading, e.g. `test_v2: 180 questions (...)`.
    pub split: String,
    /// Every policy in the cross-family table.
    pub policies: Vec<PolicyPoint>,
    /// The calibrated policy on the high_risk route only.
    pub calibrated_high_risk: Option<PolicyPoint>,
    /// Expected calibration error of the calibrated policy.
    pub calibrated_ece: Option<f64>,
}

/// `61.1%` or `61.1` → 61.1.
fn num(s: &str) -> Option<f64> {
    s.trim().trim_end_matches('%').trim().parse().ok()
}

/// `68.9% (62.2–75.0)` → (68.9, 62.2, 75.0).
fn acc_ci(s: &str) -> Option<(f64, f64, f64)> {
    let (acc, rest) = s.split_once('(')?;
    let (lo, hi) = rest.trim_end_matches(')').split_once('–')?;
    Some((num(acc)?, num(lo)?, num(hi)?))
}

/// The cells of a markdown table row, or `None` for a non-row line.
fn cells(line: &str) -> Option<Vec<&str>> {
    let l = line.trim();
    if !l.starts_with('|') || !l.ends_with('|') || l.len() < 2 {
        return None;
    }
    Some(l[1..l.len() - 1].split('|').map(str::trim).collect())
}

/// A 7-column policy row (`policy | accuracy (CI) | wrong | abstain | INR | mean | p95`).
fn policy_row(line: &str) -> Option<PolicyPoint> {
    let c = cells(line)?;
    let [name, acc, wrong, abstain, inr, mean, p95] = c.as_slice() else {
        return None;
    };
    let (accuracy, ci_lo, ci_hi) = acc_ci(acc)?;
    Some(PolicyPoint {
        name: (*name).to_string(),
        accuracy,
        ci_lo,
        ci_hi,
        wrong: num(wrong)?,
        abstain: num(abstain)?,
        inr_per_1k: num(inr)?,
        mean_ms: num(mean)?,
        p95_ms: num(p95)?,
        pareto: false,
    })
}

/// Parse the bakeoff report.
pub fn parse(md: &str) -> Benchmarks {
    let split = md
        .lines()
        .find_map(|l| l.strip_prefix("## "))
        .unwrap_or("")
        .to_string();
    let cross = md
        .find("## Cross-family policies")
        .map_or("", |i| md.get(i..).unwrap_or(""));
    // The first policy table in the cross-family section.
    let mut policies: Vec<PolicyPoint> = Vec::new();
    let mut in_table = false;
    for line in cross.lines() {
        match policy_row(line) {
            Some(p) => {
                in_table = true;
                policies.push(p);
            }
            None if in_table && cells(line).is_none() => break,
            None => {}
        }
    }
    // Pareto flags: `policy | coverage | accuracy when answering | on Pareto front`.
    if let Some(i) = cross.find("Pareto front (INR vs accuracy)") {
        for line in cross.get(i..).unwrap_or("").lines().skip(1) {
            let Some(c) = cells(line) else {
                if line.trim().is_empty() {
                    continue;
                }
                break;
            };
            if let [name, _, _, front] = c.as_slice()
                && let Some(p) = policies.iter_mut().find(|p| p.name == *name)
            {
                p.pareto = *front == "yes";
            }
        }
    }
    let calibrated_high_risk = cross.find("**high_risk**").and_then(|i| {
        cross
            .get(i..)
            .unwrap_or("")
            .lines()
            .skip(1)
            .take_while(|l| !l.starts_with("**") && !l.starts_with('#'))
            .filter_map(policy_row)
            .find(|p| p.name == "calibrated")
    });
    let calibrated_ece = cross.lines().find_map(|l| {
        let rest = l.strip_prefix("calibrated: ECE ")?;
        num(rest.split_whitespace().next()?)
    });
    Benchmarks {
        source: BAKEOFF_SOURCE,
        split,
        policies,
        calibrated_high_risk,
        calibrated_ece,
    }
}

/// `GET /api/benchmarks`.
pub async fn benchmarks() -> Json<Benchmarks> {
    Json(parse(BAKEOFF_TEST_V2))
}

/// One dose-table row as the page shows it.
#[derive(Debug, Clone, Serialize)]
pub struct EvidenceRow {
    /// Active ingredient.
    pub chemical: String,
    /// Formulation, e.g. `17.8% SL`.
    pub formulation: String,
    /// Crop.
    pub crop: String,
    /// Target pests.
    pub pest: String,
    /// Label dose range per hectare, e.g. `100–125 ml/ha`.
    pub dose: String,
    /// Where the row was read.
    pub source: String,
    /// True only for `checked=yes` (a person compared it with the PDF).
    pub checked: bool,
    /// True when the running gate loaded this row.
    pub in_use: bool,
}

/// Reply of `GET /api/dose-evidence`.
#[derive(Debug, Clone, Serialize)]
pub struct DoseEvidence {
    /// False when no dose gate is loaded (every dose is then UNKNOWN).
    pub loaded: bool,
    /// Rows the running gate uses.
    pub in_use: usize,
    /// Rows as loaded.
    pub rows: Vec<EvidenceRow>,
}

fn same(a: &DoseRow, b: &DoseRow) -> bool {
    a.chemical == b.chemical
        && a.formulation == b.formulation
        && a.crop == b.crop
        && a.pest == b.pest
}

/// `GET /api/dose-evidence`.
pub async fn dose_evidence(State(ctx): State<Arc<Ctx>>) -> Json<DoseEvidence> {
    let used: &[DoseRow] = ctx.gate.as_ref().map_or(&[], |g| g.rows());
    // The full table (all `checked` values), read off the async threads.
    let data = ctx.settings.paths.data_dir.clone();
    let full = tokio::task::spawn_blocking(move || {
        DoseGate::load(&data.join("dose_table.csv"), &data.join("aliases.csv"))
            .map(|g| g.rows().to_vec())
    })
    .await
    .ok()
    .and_then(Result::ok)
    .unwrap_or_else(|| used.to_vec());
    let rows = full
        .iter()
        .map(|r| EvidenceRow {
            chemical: r.chemical.clone(),
            formulation: r.formulation.clone(),
            crop: r.crop.clone(),
            pest: r.pest.clone(),
            dose: format!("{}–{} {}", r.dose_min, r.dose_max, r.dose_unit),
            source: r.source_page.clone(),
            checked: r.checked.trim().eq_ignore_ascii_case("yes"),
            in_use: used.iter().any(|u| same(u, r)),
        })
        .collect();
    Json(DoseEvidence {
        loaded: ctx.gate.is_some(),
        in_use: used.len(),
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point<'a>(b: &'a Benchmarks, name: &str) -> &'a PolicyPoint {
        b.policies
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("no row {name}"))
    }

    #[test]
    fn committed_test_v2_numbers_are_parsed_not_typed() {
        let b = parse(BAKEOFF_TEST_V2);
        assert!(b.split.starts_with("test_v2"));
        assert_eq!(b.policies.len(), 9);
        assert!((point(&b, "fixed T1").accuracy - 61.1).abs() < 1e-9);
        assert!((point(&b, "fixed T3").accuracy - 63.3).abs() < 1e-9);
        assert!((point(&b, "routed T1 / T3 / T3+verify").accuracy - 58.3).abs() < 1e-9);
        let cal = point(&b, "calibrated");
        assert!((cal.accuracy - 68.9).abs() < 1e-9);
        assert!((cal.inr_per_1k - 56.58).abs() < 1e-9);
        let tb = point(&b, "fixed tiebreak");
        assert!((tb.accuracy - 71.1).abs() < 1e-9);
        assert!((tb.inr_per_1k - 42.73).abs() < 1e-9);
        assert!(tb.pareto && point(&b, "fixed T3").pareto && !cal.pareto);
        let hr = b.calibrated_high_risk.as_ref().map(|p| p.wrong);
        assert_eq!(hr, Some(5.0));
        assert_eq!(b.calibrated_ece, Some(0.036));
    }

    #[test]
    fn garbage_parses_to_empty() {
        let b = parse("no tables here");
        assert!(b.policies.is_empty());
        assert!(b.calibrated_high_risk.is_none());
        assert!(b.calibrated_ece.is_none());
    }
}
