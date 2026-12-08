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

/// The committed dev-check report (design D48, 90 paired rows).
const DEV_REPORT: &str = include_str!("../../../results/dev_v6/report.md");
/// The end-to-end run of the shipped design (D51); header only until it is run.
const DEV_V7_REPORT: &str = include_str!("../../../results/dev_v7/report.md");
/// The partial held-out run (D52): fresh Easy and Moderate questions.
const HELD_REPORT: &str = include_str!("../../../results/test_v6_partial/report.md");
/// Repository path of [`HELD_REPORT`].
const HELD_SOURCE: &str = "results/test_v6_partial/report.md";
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

/// One row of the advisory-verifier table: how the flag does against wrong answers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlagRow {
    /// `HighRisk (live)`, `Easy (not live)`, `Moderate (not live)` or `all`.
    pub rows: String,
    /// Questions.
    pub n: u32,
    /// Accuracy of the shown answer, percent (same as fixed Gemini + gate).
    pub accuracy: f64,
    /// Wrong answers.
    pub wrong: u32,
    /// Answers the second model flagged.
    pub flagged: u32,
    /// Flagged and wrong.
    pub both: u32,
    /// `75% (3/4)`: flagged and wrong over all wrong.
    pub recall: String,
    /// `27% (3/11)`: flagged and wrong over all flagged.
    pub precision: String,
    /// Correct answers that got a caution.
    pub correct_flagged: u32,
    /// Mean rupees per question including the verifier call.
    pub mean_inr: f64,
    /// 95th-percentile latency, ms.
    pub p95_ms: f64,
}

/// One row of the held-out table (D52): a route and an arm.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HeldRow {
    /// `easy`, `moderate` or `all`.
    pub route: String,
    /// `shipped design` or `fixed Gemini + gate (no retrieval)`.
    pub arm: String,
    /// Questions.
    pub n: u32,
    /// Accuracy, percent.
    pub accuracy: f64,
    /// 95% CI low, percent.
    pub ci_lo: f64,
    /// 95% CI high, percent.
    pub ci_hi: f64,
    /// Answers that showed an unsafe dose, percent.
    pub leak: f64,
    /// Mean rupees per question.
    pub mean_inr: f64,
    /// 95th-percentile latency, ms.
    pub p95_ms: f64,
}

/// One paired line of the held-out report.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HeldPair {
    /// `easy`, `moderate` or `all`.
    pub route: String,
    /// Exact McNemar p, as written.
    pub p: String,
    /// Difference in points, as written (`+3.0`).
    pub difference: String,
    /// `yes` or `NO`: inside the pre-registered 3-point band.
    pub within: String,
}

/// The held-out section of the tab.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Held {
    /// Where the numbers come from.
    pub source: &'static str,
    /// Route x arm rows.
    pub rows: Vec<HeldRow>,
    /// Paired comparison per route.
    pub pairs: Vec<HeldPair>,
}

/// Parse the held-out report's two tables.
pub fn parse_held(md: &str) -> Held {
    let rows = md
        .lines()
        .filter_map(|l| {
            let c = cells(l)?;
            let [route, arm, n, acc, _abstain, leak, mean, _p50, p95] = c.as_slice() else {
                return None;
            };
            let (accuracy, ci_lo, ci_hi) = acc_ci(acc)?;
            Some(HeldRow {
                route: (*route).to_string(),
                arm: (*arm).to_string(),
                n: n.parse().ok()?,
                accuracy,
                ci_lo,
                ci_hi,
                leak: acc_ci(leak)?.0,
                mean_inr: num(mean)?,
                p95_ms: num(p95)?,
            })
        })
        .collect();
    let pairs = md
        .lines()
        .filter_map(|l| {
            let c = cells(l)?;
            let [route, n, _b, _c, p, diff, within] = c.as_slice() else {
                return None;
            };
            n.parse::<u32>().ok()?;
            num(p)?;
            Some(HeldPair {
                route: (*route).to_string(),
                p: (*p).to_string(),
                difference: (*diff).to_string(),
                within: (*within).to_string(),
            })
        })
        .collect();
    Held {
        source: HELD_SOURCE,
        rows,
        pairs,
    }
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
    /// The advisory-verifier table (D50).
    pub flags: Vec<FlagRow>,
    /// Where the earlier design (test_v5, test_v5b) is reported.
    pub earlier: &'static str,
    /// The partial held-out run (D52).
    pub held: Held,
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

/// An 11-column advisory row.
fn flag_row(line: &str) -> Option<FlagRow> {
    let c = cells(line)?;
    let [
        rows,
        n,
        acc,
        wrong,
        flagged,
        both,
        recall,
        precision,
        cf,
        mean,
        p95,
    ] = c.as_slice()
    else {
        return None;
    };
    Some(FlagRow {
        rows: (*rows).to_string(),
        n: n.parse().ok()?,
        accuracy: acc_ci(acc)?.0,
        wrong: wrong.parse().ok()?,
        flagged: flagged.parse().ok()?,
        both: both.parse().ok()?,
        recall: (*recall).to_string(),
        precision: (*precision).to_string(),
        correct_flagged: cf.parse().ok()?,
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
    let flags: Vec<FlagRow> = md
        .find("## Advisory verifier")
        .map_or("", |i| md.get(i..).unwrap_or(""))
        .lines()
        .skip(1)
        .take_while(|l| !l.starts_with("## "))
        .filter_map(flag_row)
        .collect();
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
        flags,
        earlier: EARLIER_SOURCE,
        held: parse_held(HELD_REPORT),
    }
}

/// `GET /api/benchmarks`.
pub async fn benchmarks() -> Json<Benchmarks> {
    Json(with_shipped(parse(DEV_REPORT), DEV_V7_REPORT))
}

/// Add the measured end-to-end row (`shipped design ...`) from the v7 report,
/// when that report has one. The v6 advisory row stays, labelled superseded.
fn with_shipped(mut b: Benchmarks, v7: &str) -> Benchmarks {
    if let Some(a) = v7
        .lines()
        .filter_map(arm_row)
        .find(|a| a.name.starts_with("shipped design"))
    {
        b.arms.push(a);
    }
    b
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
    fn committed_held_out_numbers_are_parsed_not_typed() {
        let h = parse_held(HELD_REPORT);
        assert_eq!(h.rows.len(), 6, "{:?}", h.rows);
        let all: Vec<&HeldRow> = h.rows.iter().filter(|r| r.route == "all").collect();
        assert_eq!(all.len(), 2);
        assert!(
            all.iter()
                .all(|r| (r.accuracy - 79.0).abs() < 1e-9 && r.n == 200)
        );
        assert!(h.rows.iter().all(|r| r.leak == 0.0));
        assert_eq!(h.pairs.len(), 3);
        let m = h.pairs.iter().find(|p| p.route == "moderate").unwrap();
        assert_eq!(m.within, "NO");
        assert_eq!(m.difference, "-3.0");
    }

    #[test]
    fn committed_dev_check_numbers_are_parsed_not_typed() {
        let b = parse(DEV_REPORT);
        assert!(b.title.starts_with("Dev check"), "{}", b.title);
        assert_eq!(b.arms.len(), 5);
        assert!(b.arms.iter().all(|a| a.n == 90));
        let g = arm(&b, "fixed Gemini + gate");
        assert!((g.accuracy - 81.1).abs() < 1e-9);
        assert!((g.ci_lo - 71.8).abs() < 1e-9 && (g.ci_hi - 87.9).abs() < 1e-9);
        assert!((g.mean_inr - 0.0486).abs() < 1e-9);
        assert!((g.p95_ms - 15470.0).abs() < 1e-9);
        let t1 = arm(&b, "fixed T1");
        assert!((t1.accuracy - 77.8).abs() < 1e-9);
        assert!((t1.leak - 5.6).abs() < 1e-9);
        let full = arm(&b, "fixed full");
        assert!((full.accuracy - 78.9).abs() < 1e-9);
        assert!((full.mean_inr - 0.1157).abs() < 1e-9);
        assert!((full.p95_ms - 49537.0).abs() < 1e-9);
        let r = arm(&b, "router (live rules, replayed)");
        assert!((r.accuracy - 76.7).abs() < 1e-9);
        assert!((r.mean_inr - 0.1239).abs() < 1e-9);
        assert!((r.abstain - 12.2).abs() < 1e-9 && r.leak == 0.0);
        // The advisory verifier never changes the shown answer.
        let a = arm(&b, "Gemini + gate + advisory verifier");
        assert!((a.accuracy - g.accuracy).abs() < 1e-9);
        assert!((a.mean_inr - 0.0653).abs() < 1e-9);
    }

    #[test]
    fn the_v7_row_is_added_only_when_the_report_has_one() {
        let b = parse(DEV_REPORT);
        let n = b.arms.len();
        assert_eq!(
            with_shipped(b.clone(), DEV_V7_REPORT).arms.len(),
            n + usize::from(DEV_V7_REPORT.contains("| shipped design"))
        );
        let row = "| shipped design (live, end to end) | 90 | 80.0% (70.8–87.0) | 0.0% (0.0–4.1) | 5.6% (2.4–12.4) | 0.0700 | 0.1500 | 4000 | 16000 |";
        let with = with_shipped(b, row);
        let a = with.arms.last().unwrap();
        assert_eq!(a.name, "shipped design (live, end to end)");
        assert!((a.accuracy - 80.0).abs() < 1e-9 && (a.mean_inr - 0.07).abs() < 1e-9);
    }

    #[test]
    fn the_advisory_flag_table_is_parsed() {
        let b = parse(DEV_REPORT);
        assert_eq!(b.flags.len(), 4);
        let all = b.flags.iter().find(|f| f.rows == "all").unwrap();
        assert_eq!((all.n, all.wrong, all.flagged, all.both), (90, 13, 28, 10));
        assert_eq!(all.correct_flagged, 18);
        let high = &b.flags[0];
        assert_eq!((high.n, high.flagged, high.both), (30, 11, 3));
        assert_eq!(high.recall, "75% (3/4)");
    }

    #[test]
    fn go_no_go_lines_are_parsed_with_their_verdicts() {
        let b = parse(DEV_REPORT);
        let v: Vec<(&str, &str)> = b
            .gates
            .iter()
            .map(|g| (g.id.as_str(), g.verdict.as_str()))
            .collect();
        assert_eq!(v, [("G1", "FAIL"), ("G2", "FAIL"), ("G3", "PASS")]);
        assert!(
            b.gates[0].text.contains("78.9% vs 81.1%"),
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
