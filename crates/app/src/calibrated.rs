//! The `calibrated` policy: answer, escalate to a second model family, or
//! abstain, by the expected value of showing an answer.
//!
//! # Why
//! The v1 diagnosis (test_v1, 101 MCQs) found the T1 verifier near random
//! (it accepted 71 % of right and 51 % of wrong T3 answers) and T1/T3 errors
//! strongly correlated (same model family: when T3 was wrong, T1 chose the
//! same wrong letter half the time). So this policy uses only *vote
//! patterns*, adds an independent model family (DS) only when needed, and
//! turns each pattern into a probability measured on a dev split.
//!
//! # Cells and probabilities
//! Stage 1 (T1 ‖ T3, always run): `agree` (same letter) or `split`.
//! Stage 2 (DS asked): `agree+DS` (all three), `agree−DS` (DS differs),
//! `split+DS` (DS sides with T1 or T3; that letter is shown), `split−DS`
//! (DS matches neither; T3 is shown).
//!
//! ```text
//! p(cell) = (right in cell + 1) / (graded in cell + 2)      (fitted on dev only)
//! ```
//!
//! Laplace smoothing keeps an empty cell at 0.5 instead of 0 or 1.
//!
//! # Decision
//! A right answer is worth +1, a wrong one −λ, an abstention (referral to
//! the Kisan Call Centre) 0. Showing an answer with probability p of being
//! right is worth `p − λ(1 − p)`, which is above 0 exactly when
//!
//! ```text
//! p ≥ τ = λ / (1 + λ)
//! ```
//!
//! λ is set by risk class *before* any data is seen, not tuned:
//! easy 1 (τ 0.50), moderate 2 (τ 0.67), high_risk 4 (τ 0.80): a wrong
//! high-risk answer is taken to cost four referrals.
//!
//! - If `p(stage 1 cell) ≥ τ`: show T3 (DS is not paid for).
//! - Else ask DS: if `p(stage 2 cell) ≥ τ` show that cell's letter, else abstain.
//!
//! Worked example: high_risk, T1 = T3 = B, p(agree) = 0.78 < 0.80, so DS is
//! asked; DS says B, p(agree+DS) = 0.86 ≥ 0.80, so B is shown. Had DS said C,
//! p(agree−DS) = 0.45 < 0.80: abstain.
//!
//! The dose gate is a separate deterministic layer in the live executor and
//! is never consulted, overridden or skipped by this policy.

use std::fmt::Write as _;

use kisanroute_core::eval::ece;
use serde::{Deserialize, Serialize};

use crate::bakeoff::{Item, SECOND_ROLE, Shown};

/// Stage-1 cell names, in [`Calibrated::stage1`] order.
pub const STAGE1: [&str; 2] = ["agree", "split"];
/// Stage-2 cell names, in [`Calibrated::stage2`] order.
pub const STAGE2: [&str; 4] = ["agree+DS", "agree−DS", "split+DS", "split−DS"];

/// λ (cost of a wrong answer, in referrals) for a route label.
pub fn lambda(route: &str) -> f64 {
    match route {
        "easy" => 1.0,
        "high_risk" => 4.0,
        _ => 2.0,
    }
}

/// Answer threshold τ = λ / (1 + λ).
pub fn tau(route: &str) -> f64 {
    let l = lambda(route);
    l / (1.0 + l)
}

/// One cell's fitted probability and its support.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    /// Laplace-smoothed P(shown letter is right).
    pub p: f64,
    /// Graded dev questions in the cell.
    pub n: usize,
    /// Of those, how many had the shown letter right.
    pub right: usize,
}

impl Cell {
    fn from_counts(right: usize, n: usize) -> Self {
        Cell {
            p: (right as f64 + 1.0) / (n as f64 + 2.0),
            n,
            right,
        }
    }
}

/// Fitted cell probabilities.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Calibrated {
    /// `agree`, `split`.
    pub stage1: [Cell; 2],
    /// `agree+DS`, `agree−DS`, `split+DS`, `split−DS`.
    pub stage2: [Cell; 4],
}

/// Stage-1 cell index and the letter it shows (T3's).
fn stage1_cell(it: &Item) -> usize {
    usize::from(!(it.t1.letter.is_some() && it.t1.letter == it.t3.letter))
}

/// Stage-2 cell index and the letter it shows, if DS was recorded.
fn stage2_cell(it: &Item) -> Option<(usize, Option<char>)> {
    let ds = it.ds?;
    let agree = stage1_cell(it) == 0;
    Some(if agree {
        if ds.letter.is_some() && ds.letter == it.t3.letter {
            (0, it.t3.letter)
        } else {
            (1, it.t3.letter)
        }
    } else if ds.letter.is_some() && ds.letter == it.t3.letter {
        (2, it.t3.letter)
    } else if ds.letter.is_some() && ds.letter == it.t1.letter {
        (2, it.t1.letter)
    } else {
        (3, it.t3.letter)
    })
}

impl Calibrated {
    /// Fit on graded items (MCQs) of a dev split. Items without a DS call
    /// count for stage 1 only.
    pub fn fit(dev: &[Item]) -> Self {
        let mut s1 = [(0usize, 0usize); 2];
        let mut s2 = [(0usize, 0usize); 4];
        for it in dev {
            let Some(g) = it.gold else { continue };
            let c = stage1_cell(it);
            if let Some(cell) = s1.get_mut(c) {
                cell.1 += 1;
                cell.0 += usize::from(it.t3.letter == Some(g));
            }
            if let Some((c, shown)) = stage2_cell(it)
                && let Some(cell) = s2.get_mut(c)
            {
                cell.1 += 1;
                cell.0 += usize::from(shown == Some(g));
            }
        }
        Calibrated {
            stage1: s1.map(|(r, n)| Cell::from_counts(r, n)),
            stage2: s2.map(|(r, n)| Cell::from_counts(r, n)),
        }
    }

    /// Run the policy on one item with every route's τ scaled by
    /// `tau_of(route)`: what is shown, INR, ms, and the probability of the
    /// last cell reached (the confidence of what was shown).
    pub fn run_with(&self, it: &Item, tau_of: impl Fn(&str) -> f64) -> (Shown, f64, f64, f64) {
        let t = tau_of(&it.route);
        let (mut inr, mut ms) = (it.t1.inr + it.t3.inr, it.t1.ms.max(it.t3.ms));
        let p1 = self.stage1.get(stage1_cell(it)).map_or(0.0, |c| c.p);
        if p1 >= t {
            return (Shown::Answer(it.t3.letter), inr, ms, p1);
        }
        let (Some(ds), Some((c, shown))) = (it.ds, stage2_cell(it)) else {
            return (Shown::Abstain, inr, ms, p1);
        };
        inr += ds.inr;
        ms += ds.ms;
        let p2 = self.stage2.get(c).map_or(0.0, |c| c.p);
        if p2 >= t {
            (Shown::Answer(shown), inr, ms, p2)
        } else {
            (Shown::Abstain, inr, ms, p2)
        }
    }

    /// Run with the risk-class thresholds [`tau`].
    pub fn run(&self, it: &Item) -> (Shown, f64, f64) {
        let (s, i, m, _) = self.run_with(it, tau);
        (s, i, m)
    }

    /// ECE of the shown answers' probabilities on `items` (10 bins).
    pub fn ece_on(&self, items: &[Item]) -> (f64, usize) {
        let (mut conf, mut right) = (Vec::new(), Vec::new());
        for it in items {
            let Some(g) = it.gold else { continue };
            if let (Shown::Answer(l), _, _, p) = self.run_with(it, tau) {
                conf.push(p);
                right.push(l == Some(g));
            }
        }
        (ece(&conf, &right, 10), conf.len())
    }

    /// Markdown table of the fitted cells.
    pub fn table(&self) -> String {
        let mut s =
            String::from("| cell | dev graded | dev right | p (Laplace) |\n|---|---|---|---|\n");
        let rows = STAGE1
            .iter()
            .zip(&self.stage1)
            .chain(STAGE2.iter().zip(&self.stage2));
        for (name, c) in rows {
            let _ = writeln!(s, "| {name} | {} | {} | {:.3} |", c.n, c.right, c.p);
        }
        s
    }
}

/// The fitted cells as stored on disk for the live `calibrated` policy
/// (`data/calibrated_cells_dev_v2.json`, written by `fit-calibrated`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellsFile {
    /// Split the cells were fitted on (a dev split, never a test split).
    pub fitted_on: String,
    /// Replay the cells were fitted from.
    pub replay: String,
    /// Graded items used (MCQs with a gold letter).
    pub graded: usize,
    /// The cells.
    pub cells: Calibrated,
}

impl CellsFile {
    /// Fit on `items` and label the result with its sources.
    pub fn fit(items: &[Item], fitted_on: &str, replay: &str) -> Self {
        CellsFile {
            fitted_on: fitted_on.to_string(),
            replay: replay.to_string(),
            graded: items.iter().filter(|i| i.gold.is_some()).count(),
            cells: Calibrated::fit(items),
        }
    }

    /// Read a cells file and check every probability is in [0, 1].
    ///
    /// # Errors
    /// Fails if the file is missing, not JSON of this shape, or has a
    /// probability outside [0, 1].
    pub fn read(path: &std::path::Path) -> anyhow::Result<Self> {
        use anyhow::Context as _;
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading calibrated cells {}", path.display()))?;
        let f: CellsFile = serde_json::from_str(&text)
            .with_context(|| format!("parsing calibrated cells {}", path.display()))?;
        let ok = f
            .cells
            .stage1
            .iter()
            .chain(&f.cells.stage2)
            .all(|c| c.p.is_finite() && (0.0..=1.0).contains(&c.p));
        if !ok {
            anyhow::bail!("{}: a cell probability is outside [0, 1]", path.display());
        }
        Ok(f)
    }
}

/// True if every item has the second-opinion call.
pub fn has_second(items: &[Item]) -> bool {
    !items.is_empty() && items.iter().all(|i| i.ds.is_some())
}

/// Why a report has no cross-family section.
pub fn missing_note() -> String {
    format!("(no `{SECOND_ROLE}` call in this replay: record one with `replay --extra DS`)")
}

#[cfg(test)]
#[path = "calibrated_tests.rs"]
mod tests;
