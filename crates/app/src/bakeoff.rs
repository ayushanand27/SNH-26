//! `bakeoff`: score routing policies against fixed pipelines from a replay
//! file, with no API calls.
//!
//! `replay` stores, for every question of a frozen split, one T1 answer, one
//! T3 answer and one verifier call on T3's answer (all on the same retrieved
//! passages). Every policy below is a choice of which of those stored calls a
//! question would have used, so all of them are scored on exactly the same
//! model outputs and the comparison is fair.
//!
//! # Legs (what one route does)
//! - `T1`: the small model answers.
//! - `T3`: the large model answers.
//! - `T3+verify`: T3 answers, then the verifier reviews it. If the verifier
//!   does not say "A) yes, acceptable", the farmer is sent to the Kisan Call
//!   Centre instead (an abstention). Calls run one after another, so latency
//!   is the sum.
//! - `agree`: T1 and T3 answer in parallel; T3's answer is shown only if
//!   both pick the same option, else abstain. Latency is the slower call.
//!
//! A fixed pipeline uses one leg for every question. A routed policy picks
//! the leg from the estimator's route label (`easy` / `moderate` /
//! `high_risk`) stored in the split.
//!
//! - `vote3` (needs a second opinion `DS`, another model family): T1 and T3
//!   in parallel; if they agree show T3. Otherwise ask DS on the same
//!   passages and show the letter DS sides with; if DS matches neither,
//!   abstain. DS is only paid for on disagreements.
//! - `tiebreak`: as `vote3`, but when DS matches neither, show T3 (never
//!   abstains; the accuracy-first cascade).
//! - `T3=DS`: T3 and DS in parallel; show T3 only if both pick the same
//!   option, else abstain (cross-family agreement on every question).
//!
//! The `calibrated` policy (see [`Calibrated`]) is not a fixed leg: it
//! turns the vote pattern into a probability fitted on a *dev* split and
//! answers, escalates to DS, or abstains by expected value.
//!
//! # Metrics
//! ```text
//! accuracy      = right / graded            (abstain counts as not right)
//! wrong rate    = wrong / graded            (a wrong answer reached the farmer)
//! abstain rate  = abstained / graded
//! INR / 1,000   = Σ cost of every call the policy used / n × 1,000   (all n)
//! mean, p95 ms  = over all n questions
//! ```
//! Only MCQ rows (BhashaBench-Krishi) have a gradable gold letter. KCC rows
//! are free text: they count for cost and latency, not for accuracy.
//!
//! Cost uses the tier prices in `config.toml`, converted at `usd_to_inr`.
//!
//! # Worked example
//! One MCQ, gold `B`. T1 says `B` (₹0.006, 500 ms), T3 says `C` (₹0.012,
//! 600 ms), the verifier says `A` (₹0.004, 400 ms).
//! - `T1`: right, ₹0.006, 500 ms.
//! - `T3`: wrong, ₹0.012, 600 ms.
//! - `T3+verify`: verifier accepted C, so wrong, ₹0.016, 1,000 ms.
//! - `agree`: B ≠ C, abstain, ₹0.018, 600 ms.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::Context as _;
use kisanroute_core::Settings;
use kisanroute_core::confidence::parse_letter;
use kisanroute_core::cost::{cost_usd, percentile};
use kisanroute_core::data::read_jsonl;
use kisanroute_core::eval::{SplitMix64, bootstrap_ci};
use kisanroute_core::route_split::SplitRow;
use serde::Serialize;

use crate::calibrated::{Calibrated, has_second, missing_note, tau};
use crate::replay::{ReplayCall, ReplayRow};

/// What one route does. See the module docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Leg {
    /// Small model only.
    T1,
    /// Large model only.
    T3,
    /// Large model, then the verifier; abstain unless it accepts.
    T3Verify,
    /// Small and large in parallel; abstain unless they agree.
    Agree,
    /// T1 ‖ T3; on disagreement DS breaks the tie, abstain if it can't.
    Vote3,
    /// As `Vote3`, but show T3 when DS matches neither.
    Tiebreak,
    /// T3 ‖ DS; abstain unless they agree.
    CrossAgree,
}

impl Leg {
    /// Every leg, for the search.
    pub const ALL: [Leg; 4] = [Leg::T1, Leg::T3, Leg::T3Verify, Leg::Agree];

    /// Legs that need the second-opinion (`DS`) call in the replay.
    pub const CROSS: [Leg; 3] = [Leg::Vote3, Leg::Tiebreak, Leg::CrossAgree];

    /// Short name for tables.
    pub fn label(self) -> &'static str {
        match self {
            Leg::T1 => "T1",
            Leg::T3 => "T3",
            Leg::T3Verify => "T3+verify",
            Leg::Agree => "agree",
            Leg::Vote3 => "vote3",
            Leg::Tiebreak => "tiebreak",
            Leg::CrossAgree => "T3=DS",
        }
    }
}

/// A policy: one leg per route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Policy {
    /// Leg for `easy`.
    pub easy: Leg,
    /// Leg for `moderate` (and any unknown route label).
    pub moderate: Leg,
    /// Leg for `high_risk`.
    pub high_risk: Leg,
}

impl Policy {
    /// The same leg for every route: a fixed pipeline.
    pub fn fixed(leg: Leg) -> Self {
        Policy {
            easy: leg,
            moderate: leg,
            high_risk: leg,
        }
    }

    /// A counterfactual router scored offline: small model for easy, large
    /// model for moderate, large model plus verifier for high-risk.
    ///
    /// This is NOT exactly the live router: `plan_for` runs Moderate as T1
    /// plus an evidence check (with a T3 escalation reserve), not T3. The
    /// replay has no evidence-check leg, so this policy stands in for it.
    /// Report rows keep the name `routed T1 / T3 / T3+verify`.
    pub fn counterfactual() -> Self {
        Policy {
            easy: Leg::T1,
            moderate: Leg::T3,
            high_risk: Leg::T3Verify,
        }
    }

    /// The policy picked on `dev_v1` (1 Dec 2026) by the rule in [`pick`]:
    /// verified large model for easy, large model alone for moderate, small
    /// and large must agree for high-risk. Fixed before test_v1 was scored.
    ///
    /// The estimator routes on *risk* (dose and chemical words), not on how
    /// hard a question is, so "easy" MCQs are not the easiest ones: on dev,
    /// T1 got only 59 % of them right. That is why the pick verifies them.
    pub fn tuned() -> Self {
        Policy {
            easy: Leg::T3Verify,
            moderate: Leg::T3,
            high_risk: Leg::Agree,
        }
    }

    /// `fixed T3` or `routed T1 / T3 / T3+verify`.
    pub fn name(&self) -> String {
        if self.easy == self.moderate && self.moderate == self.high_risk {
            format!("fixed {}", self.easy.label())
        } else {
            format!(
                "routed {} / {} / {}",
                self.easy.label(),
                self.moderate.label(),
                self.high_risk.label()
            )
        }
    }

    fn leg_for(&self, route: &str) -> Leg {
        match route {
            "easy" => self.easy,
            "high_risk" => self.high_risk,
            _ => self.moderate,
        }
    }
}

/// What a policy showed the farmer for one question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// An option letter (or `None` if the reply had no parsable letter).
    Answer(Option<char>),
    /// Sent to the Kisan Call Centre instead.
    Abstain,
}

/// One stored call reduced to what scoring needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Call {
    /// Letter parsed from the reply.
    pub letter: Option<char>,
    /// INR of this call.
    pub inr: f64,
    /// Wall-clock ms.
    pub ms: f64,
}

/// One question ready for scoring.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Question id.
    pub id: String,
    /// `easy`, `moderate` or `high_risk`.
    pub route: String,
    /// Gold letter for MCQ rows; `None` for KCC free-text rows.
    pub gold: Option<char>,
    /// T1 answer.
    pub t1: Call,
    /// T3 answer.
    pub t3: Call,
    /// Verifier on T3's answer (`A` = acceptable).
    pub verify: Call,
    /// Independent answer from the second-opinion tier (role
    /// [`SECOND_ROLE`]), if the replay recorded one.
    pub ds: Option<Call>,
}

/// Replay role of the second opinion (`replay --extra DS`).
pub const SECOND_ROLE: &str = "answer_ds";

/// T1 and T3 gave the same parsed letter.
fn small_large_agree(it: &Item) -> bool {
    it.t1.letter.is_some() && it.t1.letter == it.t3.letter
}

/// After DS is asked on a T1/T3 disagreement: the letter DS sides with.
fn ds_sides(it: &Item, ds: &Call) -> Option<char> {
    ds.letter
        .filter(|l| Some(*l) == it.t3.letter || Some(*l) == it.t1.letter)
}

/// Run one leg on one item: what was shown, INR, ms.
pub fn run_leg(leg: Leg, it: &Item) -> (Shown, f64, f64) {
    match leg {
        Leg::T1 => (Shown::Answer(it.t1.letter), it.t1.inr, it.t1.ms),
        Leg::T3 => (Shown::Answer(it.t3.letter), it.t3.inr, it.t3.ms),
        Leg::T3Verify => {
            let shown = if it.verify.letter == Some('A') {
                Shown::Answer(it.t3.letter)
            } else {
                Shown::Abstain
            };
            (shown, it.t3.inr + it.verify.inr, it.t3.ms + it.verify.ms)
        }
        Leg::Agree => {
            let shown = if small_large_agree(it) {
                Shown::Answer(it.t3.letter)
            } else {
                Shown::Abstain
            };
            (shown, it.t1.inr + it.t3.inr, it.t1.ms.max(it.t3.ms))
        }
        Leg::Vote3 | Leg::Tiebreak => {
            let (inr, ms) = (it.t1.inr + it.t3.inr, it.t1.ms.max(it.t3.ms));
            if small_large_agree(it) {
                return (Shown::Answer(it.t3.letter), inr, ms);
            }
            let Some(ds) = it.ds else {
                return (Shown::Abstain, inr, ms);
            };
            let shown = match (ds_sides(it, &ds), leg) {
                (Some(l), _) => Shown::Answer(Some(l)),
                (None, Leg::Tiebreak) => Shown::Answer(it.t3.letter),
                (None, _) => Shown::Abstain,
            };
            (shown, inr + ds.inr, ms + ds.ms)
        }
        Leg::CrossAgree => match it.ds {
            Some(ds) => {
                let shown = if it.t3.letter.is_some() && it.t3.letter == ds.letter {
                    Shown::Answer(it.t3.letter)
                } else {
                    Shown::Abstain
                };
                (shown, it.t3.inr + ds.inr, it.t3.ms.max(ds.ms))
            }
            None => (Shown::Abstain, it.t3.inr, it.t3.ms),
        },
    }
}

/// Scores of one policy on one set of items.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Score {
    /// Policy name.
    pub policy: String,
    /// All questions (cost and latency are over these).
    pub n: usize,
    /// Questions with a gold letter (accuracy is over these).
    pub graded: usize,
    /// right / graded.
    pub accuracy: f64,
    /// 95 % bootstrap interval of accuracy.
    pub accuracy_ci: (f64, f64),
    /// wrong / graded.
    pub wrong_rate: f64,
    /// abstained / graded.
    pub abstain_rate: f64,
    /// INR per 1,000 questions.
    pub inr_per_1000: f64,
    /// Mean latency, ms.
    pub mean_ms: f64,
    /// 95th percentile latency, ms.
    pub p95_ms: f64,
}

/// Score `policy` on `items`. `seed` fixes the bootstrap.
pub fn score(policy: &Policy, items: &[Item], seed: u64) -> Score {
    score_by(&policy.name(), items, seed, |it| {
        run_leg(policy.leg_for(&it.route), it)
    })
}

/// Score any decision rule `run` (what it shows, INR, ms per item) under `name`.
pub fn score_by(
    name: &str,
    items: &[Item],
    seed: u64,
    run: impl Fn(&Item) -> (Shown, f64, f64),
) -> Score {
    let mut correct = Vec::new();
    let (mut wrong, mut abstain, mut inr) = (0usize, 0usize, 0.0);
    let mut ms = Vec::with_capacity(items.len());
    for it in items {
        let (shown, i, m) = run(it);
        inr += i;
        ms.push(m);
        if let Some(g) = it.gold {
            match shown {
                Shown::Answer(l) if l == Some(g) => correct.push(true),
                Shown::Answer(_) => {
                    wrong += 1;
                    correct.push(false);
                }
                Shown::Abstain => {
                    abstain += 1;
                    correct.push(false);
                }
            }
        }
    }
    let n = items.len();
    let graded = correct.len();
    let share = |k: usize| {
        if graded == 0 {
            0.0
        } else {
            k as f64 / graded as f64
        }
    };
    Score {
        policy: name.to_string(),
        n,
        graded,
        accuracy: share(correct.iter().filter(|c| **c).count()),
        accuracy_ci: bootstrap_ci(&correct, kisanroute_core::eval::BOOTSTRAP_ITERS, seed),
        wrong_rate: share(wrong),
        abstain_rate: share(abstain),
        inr_per_1000: if n == 0 { 0.0 } else { inr / n as f64 * 1000.0 },
        mean_ms: if n == 0 {
            0.0
        } else {
            ms.iter().sum::<f64>() / n as f64
        },
        p95_ms: percentile(&ms, 95.0),
    }
}

pub(crate) fn call(settings: &Settings, c: &ReplayCall) -> anyhow::Result<Call> {
    let usd = cost_usd(settings, &c.model, c.tokens_in, c.tokens_out)?;
    Ok(Call {
        letter: parse_letter(&c.text),
        inr: usd * settings.usd_to_inr,
        ms: c.ms,
    })
}

/// Join replay rows with their split rows. Rows missing a call are skipped
/// and counted in the second value.
///
/// # Errors
/// Fails if a call's model has no tier in `config.toml`.
pub fn items(
    settings: &Settings,
    split: &[SplitRow],
    replay: &[ReplayRow],
) -> anyhow::Result<(Vec<Item>, usize)> {
    let gold: HashMap<&str, &SplitRow> = split.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut out = Vec::new();
    let mut skipped = 0;
    for r in replay {
        let role = |name: &str| r.calls.iter().find(|c| c.role == name);
        let ds = role(SECOND_ROLE).map(|c| call(settings, c)).transpose()?;
        let (Some(t1), Some(t3), Some(v), Some(s)) = (
            role("answer_t1"),
            role("answer_t3"),
            role("verify"),
            gold.get(r.id.as_str()),
        ) else {
            skipped += 1;
            continue;
        };
        let g = if s.source == "bbk" {
            s.gold.chars().next()
        } else {
            None
        };
        out.push(Item {
            id: r.id.clone(),
            route: r.route.clone(),
            gold: g,
            t1: call(settings, t1)?,
            t3: call(settings, t3)?,
            verify: call(settings, v)?,
            ds,
        });
    }
    Ok((out, skipped))
}

/// The policies every report shows: four fixed pipelines, the counterfactual
/// router ([`Policy::counterfactual`]) and the dev-tuned router.
pub fn report_policies() -> Vec<Policy> {
    let mut v: Vec<Policy> = Leg::ALL.into_iter().map(Policy::fixed).collect();
    v.push(Policy::counterfactual());
    v.push(Policy::tuned());
    v
}

/// The selection rule, stated before test was scored: among the 64 routed
/// policies, the highest `accuracy − 3 × wrong rate` whose cost per 1,000
/// questions is not above the fixed T3+verify pipeline's. Ties keep the
/// first in [`search`] order.
pub fn pick(items: &[Item], seed: u64) -> Option<Score> {
    let cap = score(&Policy::fixed(Leg::T3Verify), items, seed).inr_per_1000;
    search(items, seed)
        .into_iter()
        .map(|(_, s)| s)
        .find(|s| s.inr_per_1000 <= cap)
}

/// Resamples for the paired bootstrap against fixed T3.
pub const PAIRED_ITERS: usize = 2000;

/// A policy against fixed T3 on the same questions, with 95 % paired
/// bootstrap intervals.
///
/// ```text
/// repeat iters times:
///     draw n question indexes with replacement (the same draw for both policies)
///     cost ratio = Σ INR(policy) / Σ INR(fixed T3)          over the draw
///     acc delta  = (right(policy) − right(fixed T3)) / graded × 100   over the draw's MCQs
/// interval = 2.5th and 97.5th percentiles of those values
/// ```
///
/// Pairing (one draw for both) removes the question-to-question spread that
/// both policies share, so the interval is about the *difference*. A draw
/// with zero T3 cost or no graded question is skipped for that statistic.
/// The point values are over all questions, not resampled.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PairedCi {
    /// Policy name.
    pub policy: String,
    /// Σ INR(policy) / Σ INR(fixed T3) over all questions.
    pub cost_ratio: f64,
    /// 95 % interval of the cost ratio.
    pub cost_ratio_ci: (f64, f64),
    /// Accuracy minus fixed T3's, in points.
    pub acc_delta_pts: f64,
    /// 95 % interval of the accuracy delta, in points.
    pub acc_delta_ci: (f64, f64),
}

impl PairedCi {
    /// `significantly cheaper` if the whole cost interval is below 1,
    /// `significantly dearer` if above 1, else `no significant cost gain`.
    pub fn cost_verdict(&self) -> &'static str {
        if self.cost_ratio_ci.1 < 1.0 {
            "significantly cheaper"
        } else if self.cost_ratio_ci.0 > 1.0 {
            "significantly dearer"
        } else {
            "no significant cost gain"
        }
    }

    /// `significantly more accurate` / `significantly less accurate` if the
    /// delta interval excludes 0, else `no significant accuracy difference`.
    pub fn accuracy_verdict(&self) -> &'static str {
        if self.acc_delta_ci.0 > 0.0 {
            "significantly more accurate"
        } else if self.acc_delta_ci.1 < 0.0 {
            "significantly less accurate"
        } else {
            "no significant accuracy difference"
        }
    }
}

/// What one policy did on one question, as the paired bootstrap needs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outcome {
    /// INR spent on the question.
    pub inr: f64,
    /// `Some(true)` if a graded MCQ was answered right, `Some(false)` if
    /// wrong or abstained, `None` for an ungraded (KCC) question.
    pub right: Option<bool>,
}

/// The [`Outcome`] of `policy` on every item, in order.
pub fn outcomes(policy: &Policy, items: &[Item]) -> Vec<Outcome> {
    outcomes_by(items, |it| run_leg(policy.leg_for(&it.route), it))
}

/// The [`Outcome`] of any decision rule `run` on every item, in order.
pub fn outcomes_by(items: &[Item], run: impl Fn(&Item) -> (Shown, f64, f64)) -> Vec<Outcome> {
    items
        .iter()
        .map(|it| {
            let (shown, inr, _) = run(it);
            Outcome {
                inr,
                right: it
                    .gold
                    .map(|g| matches!(shown, Shown::Answer(Some(l)) if l == g)),
            }
        })
        .collect()
}

/// Paired bootstrap of `policy` against fixed T3 on `items`. See [`PairedCi`].
pub fn paired_vs_t3(policy: &Policy, items: &[Item], iters: usize, seed: u64) -> PairedCi {
    paired(
        &policy.name(),
        &outcomes(policy, items),
        &outcomes(&Policy::fixed(Leg::T3), items),
        iters,
        seed,
    )
}

/// Paired bootstrap of outcomes `p` against baseline outcomes `b` (same
/// questions, same order). See [`PairedCi`]; `b` plays the part of fixed T3.
pub fn paired(name: &str, p: &[Outcome], b: &[Outcome], iters: usize, seed: u64) -> PairedCi {
    let stats = |idx: &mut dyn Iterator<Item = usize>| -> (Option<f64>, Option<f64>) {
        let (mut cp, mut cb, mut graded, mut diff) = (0.0, 0.0, 0usize, 0i64);
        for i in idx {
            if let (Some(op), Some(ob)) = (p.get(i), b.get(i)) {
                cp += op.inr;
                cb += ob.inr;
                if let (Some(rp), Some(rb)) = (op.right, ob.right) {
                    graded += 1;
                    diff += i64::from(rp) - i64::from(rb);
                }
            }
        }
        let ratio = (cb > 0.0).then(|| cp / cb);
        let delta = (graded > 0).then(|| diff as f64 / graded as f64 * 100.0);
        (ratio, delta)
    };
    let n = p.len().min(b.len());
    let (ratio, delta) = stats(&mut (0..n));
    let (mut ratios, mut deltas) = (Vec::new(), Vec::new());
    if n > 0 {
        let mut rng = SplitMix64::new(seed);
        for _ in 0..iters {
            let draw: Vec<usize> = (0..n).map(|_| rng.below(n)).collect();
            let (r, d) = stats(&mut draw.into_iter());
            ratios.extend(r);
            deltas.extend(d);
        }
    }
    let ci = |v: &[f64], point: f64| {
        if v.is_empty() {
            (point, point)
        } else {
            (percentile(v, 2.5), percentile(v, 97.5))
        }
    };
    let cost_ratio = ratio.unwrap_or(1.0);
    let acc_delta_pts = delta.unwrap_or(0.0);
    PairedCi {
        policy: name.to_string(),
        cost_ratio,
        cost_ratio_ci: ci(&ratios, cost_ratio),
        acc_delta_pts,
        acc_delta_ci: ci(&deltas, acc_delta_pts),
    }
}

/// One markdown row for a [`PairedCi`] (the header is in [`paired_table`]).
pub fn paired_row(c: &PairedCi) -> String {
    format!(
        "| {} | {:.3} ({:.3}–{:.3}) | {} | {:+.1} ({:+.1} to {:+.1}) | {} |",
        c.policy,
        c.cost_ratio,
        c.cost_ratio_ci.0,
        c.cost_ratio_ci.1,
        c.cost_verdict(),
        c.acc_delta_pts,
        c.acc_delta_ci.0,
        c.acc_delta_ci.1,
        c.accuracy_verdict()
    )
}

/// Header of the paired table.
pub const PAIRED_HEADER: &str = "| policy | cost ratio (95% CI) | cost verdict | accuracy delta, pts (95% CI) | accuracy verdict |\n|---|---|---|---|---|\n";

/// Markdown table of [`paired_vs_t3`] for every report policy except fixed T3.
pub fn paired_table(items: &[Item], seed: u64) -> String {
    let mut s = format!(
        "### Paired bootstrap vs fixed T3 ({PAIRED_ITERS} resamples, seed {seed})\n\n{PAIRED_HEADER}"
    );
    for p in report_policies()
        .iter()
        .filter(|p| **p != Policy::fixed(Leg::T3))
    {
        let _ = writeln!(
            s,
            "{}",
            paired_row(&paired_vs_t3(p, items, PAIRED_ITERS, seed))
        );
    }
    s
}

fn pct_change(new: f64, old: f64) -> f64 {
    if old == 0.0 {
        0.0
    } else {
        (new - old) / old * 100.0
    }
}

fn table(rows: &[Score]) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |"
    );
    let _ = writeln!(s, "|---|---|---|---|---|---|---|");
    for r in rows {
        let _ = writeln!(
            s,
            "| {} | {:.1}% ({:.1}–{:.1}) | {:.1}% | {:.1}% | {:.2} | {:.0} | {:.0} |",
            r.policy,
            r.accuracy * 100.0,
            r.accuracy_ci.0 * 100.0,
            r.accuracy_ci.1 * 100.0,
            r.wrong_rate * 100.0,
            r.abstain_rate * 100.0,
            r.inr_per_1000,
            r.mean_ms,
            r.p95_ms
        );
    }
    s
}

/// The full markdown report for one split.
pub fn report(items: &[Item], seed: u64, label: &str) -> String {
    let rows: Vec<Score> = report_policies()
        .iter()
        .map(|p| score(p, items, seed))
        .collect();
    let mut s = String::new();
    let graded = items.iter().filter(|i| i.gold.is_some()).count();
    let _ = writeln!(
        s,
        "## {label}: {} questions ({graded} graded MCQ, {} KCC free text)\n",
        items.len(),
        items.len() - graded
    );
    s.push_str(&table(&rows));
    if let Some(full) = rows.iter().find(|r| r.policy == "fixed T3+verify") {
        s.push('\n');
        for a in rows.iter().filter(|r| r.policy.starts_with("routed")) {
            let _ = writeln!(
                s,
                "- {} vs fixed T3+verify: cost {:+.1}%, mean latency {:+.1}%, p95 {:+.1}%, \
                 accuracy {:+.1} pts, wrong answers {:+.1} pts, abstentions {:+.1} pts.",
                a.policy,
                pct_change(a.inr_per_1000, full.inr_per_1000),
                pct_change(a.mean_ms, full.mean_ms),
                pct_change(a.p95_ms, full.p95_ms),
                (a.accuracy - full.accuracy) * 100.0,
                (a.wrong_rate - full.wrong_rate) * 100.0,
                (a.abstain_rate - full.abstain_rate) * 100.0
            );
        }
    }
    s.push('\n');
    s.push_str(&paired_table(items, seed));
    let _ = writeln!(s, "\n### By route\n");
    for route in ["easy", "moderate", "high_risk"] {
        let sub: Vec<Item> = items.iter().filter(|i| i.route == route).cloned().collect();
        let r: Vec<Score> = [
            Policy::counterfactual(),
            Policy::tuned(),
            Policy::fixed(Leg::T3Verify),
        ]
        .iter()
        .map(|p| score(p, &sub, seed))
        .collect();
        let _ = writeln!(s, "**{route}** ({} questions)\n", sub.len());
        s.push_str(&table(&r));
        s.push('\n');
    }
    s
}

/// The cross-family section: fixed baselines next to the `vote3`,
/// `tiebreak`, `T3=DS` and `calibrated` policies, with selective accuracy,
/// a cost-accuracy Pareto front, paired CIs vs fixed T3, by route, and the
/// calibrated policy's risk-coverage dial.
///
/// `cal` is fitted on a dev split by the caller; `fit_label` names it. When
/// it was fitted on these same items the section says "in-sample".
pub fn cross_report(items: &[Item], seed: u64, cal: &Calibrated, fit_label: &str) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "\n## Cross-family policies (second opinion `DS`)\n");
    let _ = writeln!(s, "Calibrated cells fitted on: {fit_label}\n");
    s.push_str(&cal.table());
    let mut rows: Vec<Score> = [Leg::T1, Leg::T3, Leg::T3Verify, Leg::Agree]
        .into_iter()
        .chain(Leg::CROSS)
        .map(|l| score(&Policy::fixed(l), items, seed))
        .collect();
    rows.push(score(&Policy::counterfactual(), items, seed));
    rows.push(score_by("calibrated", items, seed, |it| cal.run(it)));
    s.push('\n');
    s.push_str(&table(&rows));
    let (e, n) = cal.ece_on(items);
    let _ = writeln!(
        s,
        "\ncalibrated: ECE {e:.3} over its {n} shown answers (10 bins).\n"
    );
    let _ = writeln!(
        s,
        "### Selective accuracy and Pareto front (INR vs accuracy)\n"
    );
    let _ = writeln!(
        s,
        "| policy | coverage | accuracy when answering | on Pareto front |\n|---|---|---|---|"
    );
    let pts: Vec<(f64, f64)> = rows.iter().map(|r| (r.inr_per_1000, r.accuracy)).collect();
    let front = kisanroute_core::eval::pareto_front(&pts);
    for (i, r) in rows.iter().enumerate() {
        let cov = 1.0 - r.abstain_rate;
        let sel = if cov > 0.0 { r.accuracy / cov } else { 0.0 };
        let _ = writeln!(
            s,
            "| {} | {:.1}% | {:.1}% | {} |",
            r.policy,
            cov * 100.0,
            sel * 100.0,
            if front.contains(&i) { "yes" } else { "no" }
        );
    }
    // PAIRED_HEADER ends in a newline: `write!`, so no blank line splits the table.
    let _ = write!(
        s,
        "\n### Paired bootstrap vs fixed T3 ({PAIRED_ITERS} resamples, seed {seed})\n\n{PAIRED_HEADER}"
    );
    let base = outcomes(&Policy::fixed(Leg::T3), items);
    for l in Leg::CROSS {
        let p = Policy::fixed(l);
        let _ = writeln!(
            s,
            "{}",
            paired_row(&paired(
                &p.name(),
                &outcomes(&p, items),
                &base,
                PAIRED_ITERS,
                seed
            ))
        );
    }
    let cal_out = outcomes_by(items, |it| cal.run(it));
    let _ = writeln!(
        s,
        "{}",
        paired_row(&paired("calibrated", &cal_out, &base, PAIRED_ITERS, seed))
    );
    let _ = writeln!(s, "\n### By route\n");
    for route in ["easy", "moderate", "high_risk"] {
        let sub: Vec<Item> = items.iter().filter(|i| i.route == route).cloned().collect();
        let r = vec![
            score(&Policy::fixed(Leg::T3), &sub, seed),
            score(&Policy::fixed(Leg::Tiebreak), &sub, seed),
            score_by("calibrated", &sub, seed, |it| cal.run(it)),
        ];
        let _ = writeln!(
            s,
            "**{route}** ({} questions, τ = {:.2})\n",
            sub.len(),
            tau(route)
        );
        s.push_str(&table(&r));
        s.push('\n');
    }
    let _ = writeln!(
        s,
        "### Risk-coverage dial (calibrated, one τ for every route)\n\n\
         | τ | coverage | accuracy when answering | wrong | INR / 1,000 q |\n|---|---|---|---|---|"
    );
    for step in 0..=9u8 {
        let t = 0.5 + f64::from(step) * 0.05;
        let r = score_by("dial", items, seed, |it| {
            let (sh, i, m, _) = cal.run_with(it, |_| t);
            (sh, i, m)
        });
        let cov = 1.0 - r.abstain_rate;
        let sel = if cov > 0.0 { r.accuracy / cov } else { 0.0 };
        let _ = writeln!(
            s,
            "| {t:.2} | {:.1}% | {:.1}% | {:.1}% | {:.2} |",
            cov * 100.0,
            sel * 100.0,
            r.wrong_rate * 100.0,
            r.inr_per_1000
        );
    }
    s
}

/// Every one of the 64 routed policies, ranked by
/// `utility = accuracy − 3 × wrong rate` (a wrong answer is taken to cost a
/// farmer three times what a referral to the call centre costs). Meant for
/// the dev split only; the winner is then checked once on test.
pub fn search(items: &[Item], seed: u64) -> Vec<(f64, Score)> {
    let mut v = Vec::new();
    for e in Leg::ALL {
        for m in Leg::ALL {
            for h in Leg::ALL {
                let sc = score(
                    &Policy {
                        easy: e,
                        moderate: m,
                        high_risk: h,
                    },
                    items,
                    seed,
                );
                v.push((sc.accuracy - 3.0 * sc.wrong_rate, sc));
            }
        }
    }
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v
}

/// Read a split and its replay and join them into items.
///
/// # Errors
/// Fails if a file can't be read or a model has no tier.
pub fn load(
    settings: &Settings,
    split: &Path,
    replay: &Path,
) -> anyhow::Result<(Vec<Item>, usize)> {
    let split_rows: Vec<SplitRow> =
        read_jsonl(split).with_context(|| format!("reading {}", split.display()))?;
    let replay_rows: Vec<ReplayRow> =
        read_jsonl(replay).with_context(|| format!("reading {}", replay.display()))?;
    items(settings, &split_rows, &replay_rows)
}

/// CLI entry: read the split and replay, print the report, optionally the
/// search, and write the scores as JSON next to the replay.
///
/// # Errors
/// Fails if a file can't be read or a model has no tier.
pub fn run(
    settings: &Settings,
    split: &Path,
    replay: &Path,
    top: usize,
    fit: Option<(&Path, &Path)>,
) -> anyhow::Result<()> {
    let (items, skipped) = load(settings, split, replay)?;
    let label = split
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("split");
    println!("{}", report(&items, settings.seed, label));
    if has_second(&items) {
        let (cal, fit_label) = match fit {
            Some((fs, fr)) => {
                if std::fs::canonicalize(fs).ok() == std::fs::canonicalize(split).ok() {
                    anyhow::bail!("--fit-split must not be the split being scored");
                }
                let (dev, _) = load(settings, fs, fr)?;
                (
                    Calibrated::fit(&dev),
                    format!("{} (held out)", fs.display()),
                )
            }
            None => (
                Calibrated::fit(&items),
                format!("{label} itself (in-sample: dev use only)"),
            ),
        };
        println!("{}", cross_report(&items, settings.seed, &cal, &fit_label));
    } else {
        println!("{}", missing_note());
    }
    if skipped > 0 {
        println!("({skipped} replay rows skipped: a call or the split row was missing)");
    }
    if top > 0 {
        println!("\n### Search over all 64 routed policies (utility = accuracy − 3 × wrong)\n");
        let found = search(&items, settings.seed);
        let rows: Vec<Score> = found.iter().take(top).map(|(_, s)| s.clone()).collect();
        print!("{}", table(&rows));
        if let Some(p) = pick(&items, settings.seed) {
            println!(
                "\nPick (best utility at or below fixed T3+verify cost): {}",
                p.policy
            );
        }
    }
    let scores: Vec<Score> = report_policies()
        .iter()
        .map(|p| score(p, &items, settings.seed))
        .collect();
    let out = replay.with_extension("scores.json");
    std::fs::write(&out, serde_json::to_string_pretty(&scores)?)
        .with_context(|| format!("writing {}", out.display()))?;
    eprintln!("wrote {}", out.display());
    Ok(())
}

#[cfg(test)]
#[path = "bakeoff_tests.rs"]
mod tests;
