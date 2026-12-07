//! The dashboard's "Benchmarks & Proofs" data, read from committed files.
//!
//! - `GET /api/benchmarks`: the dev-check arm table and its GO / NO-GO
//!   lines, parsed from `results/dev_v6/report.md` as compiled into the
//!   binary. Nothing is typed in by hand: if the file changes, the table
//!   changes. The earlier test_v5/v5b design is linked, not plotted.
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

/// The committed dev-check report (design D48, 34 paired rows).
const DEV_REPORT: &str = include_str!("../../../results/dev_v6/report.md");
/// Repository path of [`DEV_REPORT`], shown as the table's source.
const DEV_SOURCE: &str = "results/dev_v6/report.md";
/// Where the earlier design's numbers are, shown as one line under the table.
const EARLIER_SOURCE: &str = "docs/RESULTS.md";

/// One arm of the dev check (all rows paired, so the arms compare like for like).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Arm {
    /// Arm name as written in the report (`fixed full`, `router (live rules, replayed)`, ...).
    pub name: String,
    /// Paired questions.
    pub n: u32,
    /// Accuracy, percent.
    pub accuracy: f64,
    /// 95% CI low, percent.
    pub ci_lo: f64,
    /// 95% CI high, percent.
    pub ci_hi: f64,
    /// Answers that showed an unsafe dose, percent.
    pub leak: f64,
    /// Questions withheld, percent.
    pub abstain: f64,
    /// Mean rupees per question.
    pub mean_inr: f64,
    /// 95th-percentile latency, ms.
    pub p95_ms: f64,
}

/// One GO / NO-GO line (`G1`, `G2`, `G3`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Gate {
    /// `G1`, `G2` or `G3`.
    pub id: String,
    /// The criterion and the numbers, as written in the report.
    pub text: String,
    /// `PASS` or `FAIL`.
    pub verdict: String,
}

/// Everything the Benchmarks tab shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Benchmarks {
    /// Where the numbers come from.
    pub source: &'static str,
    /// The report's title line.
    pub title: String,
    /// The arm table, all-routes rows only.
    pub arms: Vec<Arm>,
    /// The three GO / NO-GO lines.
    pub gates: Vec<Gate>,
    /// Where the earlier design (test_v5, test_v5b) is reported.
    pub earlier: &'static str,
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

/// A 9-column arm row (`arm | n | accuracy (CI) | leak (CI) | abstain (CI) | mean ₹ | p95 ₹ | p50 ms | p95 ms`).
fn arm_row(line: &str) -> Option<Arm> {
    let c = cells(line)?;
    let [name, n, acc, leak, abstain, mean, _p95_inr, _p50, p95] = c.as_slice() else {
        return None;
    };
    let (accuracy, ci_lo, ci_hi) = acc_ci(acc)?;
    Some(Arm {
        name: (*name).to_string(),
        n: n.parse().ok()?,
        accuracy,
        ci_lo,
        ci_hi,
        leak: acc_ci(leak)?.0,
        abstain: acc_ci(abstain)?.0,
        mean_inr: num(mean)?,
        p95_ms: num(p95)?,
    })
}

/// Parse the dev-check report: the first table under `## Arms`, and the
/// `- G1 ...` lines under the GO / NO-GO heading.
pub fn parse(md: &str) -> Benchmarks {
    let title = md
        .lines()
        .find_map(|l| l.strip_prefix("# "))
        .unwrap_or("")
        .to_string();
    let arms_text = md.find("## Arms").map_or("", |i| md.get(i..).unwrap_or(""));
    let mut arms: Vec<Arm> = Vec::new();
    let mut in_table = false;
    for line in arms_text.lines().skip(1) {
        match arm_row(line) {
            Some(a) => {
                in_table = true;
                arms.push(a);
            }
            None if in_table && cells(line).is_none() => break,
            None => {}
        }
    }
    let gates = md
        .lines()
        .filter_map(|l| {
            let rest = l.strip_prefix("- G")?;
            let (digit, text) = rest.split_once(' ')?;
            let verdict = if text.contains("**PASS**") {
                "PASS"
            } else if text.contains("**FAIL**") {
                "FAIL"
            } else {
                return None;
            };
            let text = text.split("→").next().unwrap_or("").trim().to_string();
            Some(Gate {
                id: format!("G{digit}"),
                text,
                verdict: verdict.to_string(),
            })
        })
        .collect();
    Benchmarks {
        source: DEV_SOURCE,
        title,
        arms,
        gates,
        earlier: EARLIER_SOURCE,
    }
}

/// `GET /api/benchmarks`.
pub async fn benchmarks() -> Json<Benchmarks> {
    Json(parse(DEV_REPORT))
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

    fn arm<'a>(b: &'a Benchmarks, name: &str) -> &'a Arm {
        b.arms
            .iter()
            .find(|a| a.name == name)
            .unwrap_or_else(|| panic!("no arm {name}"))
    }

    #[test]
    fn committed_dev_check_numbers_are_parsed_not_typed() {
        let b = parse(DEV_REPORT);
        assert!(b.title.starts_with("Dev check"), "{}", b.title);
        assert_eq!(b.arms.len(), 4);
        assert!(b.arms.iter().all(|a| a.n == 34));
        let g = arm(&b, "fixed Gemini + gate");
        assert!((g.accuracy - 85.3).abs() < 1e-9);
        assert!((g.ci_lo - 69.9).abs() < 1e-9 && (g.ci_hi - 93.6).abs() < 1e-9);
        assert!((g.mean_inr - 0.0406).abs() < 1e-9);
        assert!((g.p95_ms - 16790.0).abs() < 1e-9);
        let t1 = arm(&b, "fixed T1");
        assert!((t1.accuracy - 94.1).abs() < 1e-9);
        assert!((t1.leak - 11.8).abs() < 1e-9);
        let full = arm(&b, "fixed full");
        assert!((full.accuracy - 79.4).abs() < 1e-9);
        assert!((full.mean_inr - 0.1010).abs() < 1e-9);
        assert!((full.p95_ms - 50419.0).abs() < 1e-9);
        let r = arm(&b, "router (live rules, replayed)");
        assert!((r.accuracy - 79.4).abs() < 1e-9);
        assert!((r.mean_inr - 0.0743).abs() < 1e-9);
        assert!((r.abstain - 17.6).abs() < 1e-9 && r.leak == 0.0);
    }

    #[test]
    fn go_no_go_lines_are_parsed_with_their_verdicts() {
        let b = parse(DEV_REPORT);
        let v: Vec<(&str, &str)> = b
            .gates
            .iter()
            .map(|g| (g.id.as_str(), g.verdict.as_str()))
            .collect();
        assert_eq!(v, [("G1", "FAIL"), ("G2", "PASS"), ("G3", "PASS")]);
        assert!(
            b.gates[0].text.contains("79.4% vs 85.3%"),
            "{:?}",
            b.gates[0]
        );
    }

    #[test]
    fn garbage_parses_to_empty() {
        let b = parse("no tables here");
        assert!(b.arms.is_empty());
        assert!(b.gates.is_empty());
    }
}
