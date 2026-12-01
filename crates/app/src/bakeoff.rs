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
use kisanroute_core::eval::bootstrap_ci;
use kisanroute_core::route_split::SplitRow;
use serde::Serialize;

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
}

impl Leg {
    /// Every leg, for the search.
    pub const ALL: [Leg; 4] = [Leg::T1, Leg::T3, Leg::T3Verify, Leg::Agree];

    /// Short name for tables.
    pub fn label(self) -> &'static str {
        match self {
            Leg::T1 => "T1",
            Leg::T3 => "T3",
            Leg::T3Verify => "T3+verify",
            Leg::Agree => "agree",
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

    /// The router KisanRoute ships: small model for easy, large model for
    /// moderate, large model plus verifier for high-risk.
    pub fn shipped() -> Self {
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
            let shown = if it.t1.letter.is_some() && it.t1.letter == it.t3.letter {
                Shown::Answer(it.t3.letter)
            } else {
                Shown::Abstain
            };
            (shown, it.t1.inr + it.t3.inr, it.t1.ms.max(it.t3.ms))
        }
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
    let mut correct = Vec::new();
    let (mut wrong, mut abstain, mut inr) = (0usize, 0usize, 0.0);
    let mut ms = Vec::with_capacity(items.len());
    for it in items {
        let (shown, i, m) = run_leg(policy.leg_for(&it.route), it);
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
        policy: policy.name(),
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

fn call(settings: &Settings, c: &ReplayCall) -> anyhow::Result<Call> {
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
        });
    }
    Ok((out, skipped))
}

/// The policies every report shows: four fixed pipelines, the shipped
/// router and the dev-tuned router.
pub fn report_policies() -> Vec<Policy> {
    let mut v: Vec<Policy> = Leg::ALL.into_iter().map(Policy::fixed).collect();
    v.push(Policy::shipped());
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
    let _ = writeln!(s, "\n### By route\n");
    for route in ["easy", "moderate", "high_risk"] {
        let sub: Vec<Item> = items.iter().filter(|i| i.route == route).cloned().collect();
        let r: Vec<Score> = [
            Policy::shipped(),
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

/// CLI entry: read the split and replay, print the report, optionally the
/// search, and write the scores as JSON next to the replay.
///
/// # Errors
/// Fails if a file can't be read or a model has no tier.
pub fn run(settings: &Settings, split: &Path, replay: &Path, top: usize) -> anyhow::Result<()> {
    let split_rows: Vec<SplitRow> =
        read_jsonl(split).with_context(|| format!("reading {}", split.display()))?;
    let replay_rows: Vec<ReplayRow> =
        read_jsonl(replay).with_context(|| format!("reading {}", replay.display()))?;
    let (items, skipped) = items(settings, &split_rows, &replay_rows)?;
    let label = split
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("split");
    println!("{}", report(&items, settings.seed, label));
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
