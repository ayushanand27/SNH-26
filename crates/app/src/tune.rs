//! `tune`: pick router knobs on `dev_v1` from stored replay calls, offline.
//!
//! No model is called. Every candidate is scored on the same T1, T3 and
//! verifier outputs that `replay` recorded, like [`crate::bakeoff`].
//!
//! # The tuned router
//! ```text
//! points, dose = estimator(question)           (the alias normaliser runs first)
//! route = HighRisk  if dose word or points ≥ high_risk_at
//!         Moderate  if points ≥ easy_below
//!         Easy      otherwise
//!
//! Easy:     T1 answers; shown as is (1 call).
//! Moderate: T1 and T3 answer in parallel; c = P_agree(agree)
//!           if c < escalate_below: the verifier reviews T3's answer; c = P_full((agree + accept) / 2)
//!           if c < abstain_below: abstain to KCC, else show T3's answer.
//! HighRisk: T1 ‖ T3, then always the verifier; abstain unless the verifier
//!           accepts AND P_full ≥ abstain_below (fail closed).
//! ```
//!
//! `agree` is 1 when T1 and T3 parse to the same letter, `accept` is 1 when
//! the verifier says "A) acceptable". `P_agree` and `P_full` are Platt
//! scalings ([`kisanroute_core::calibrate`]) fitted on dev to whether T3's
//! answer was right.
//!
//! # Grid and objective
//! `easy_below` ∈ {0, 10, …, 60} points, `high_risk_at` ∈ {0, 10, …, 100,
//! 120} (with easy_below ≤ high_risk_at), `escalate_below` and
//! `abstain_below` ∈ {0.00, 0.05, …, 1.00}. The dose floor is never tuned.
//! `high_risk_at = 0, abstain_below = 0` is exactly the fixed T3+verify
//! pipeline, so the safe baseline is always a candidate.
//!
//! ```text
//! INR per correct answer = INR spent on graded MCQs / MCQs answered right
//! feasible ⇔ accuracy ≥ accuracy(fixed T3) − 1 pt  AND  wrong rate ≤ wrong rate(fixed T3+verify)
//! pick = feasible config with the lowest INR per correct answer
//! ```
//! If nothing is feasible the pick is, among configs whose wrong rate is not
//! above fixed T3+verify (safety is never traded), the most accurate one
//! (ties: cheaper per correct answer, then grid order), and the file says
//! `feasible = false`. If even that set is empty, nothing is written.
//!
//! The dev split only: `tune` refuses a split whose SHA-256 equals
//! `test_v1`'s. `tune-eval` then scores the written config on another split
//! (test_v1) once, and refuses to overwrite an existing report.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context as _, bail};
use kisanroute_core::Settings;
use kisanroute_core::calibrate::{Platt, fit_platt};
use kisanroute_core::data::{read_jsonl, sha256_file};
use kisanroute_core::estimator::{Route, estimate};
use kisanroute_core::eval::{BOOTSTRAP_ITERS, bootstrap_ci, ece, reliability_bins};
use kisanroute_core::route_split::SplitRow;
use serde::{Deserialize, Serialize};

use crate::bakeoff::{
    self, Item, Leg, Outcome, PAIRED_HEADER, PAIRED_ITERS, Policy, Shown, paired, paired_row,
};
use crate::replay::{ReplayRow, verify_split};

/// The knobs `tune` searches.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Knobs {
    /// Points below this are Easy.
    pub easy_below: u32,
    /// Points at or above this are HighRisk (a dose word always is).
    pub high_risk_at: u32,
    /// Moderate calls the verifier when P_agree is below this.
    pub escalate_below: f64,
    /// Moderate and HighRisk abstain when the final confidence is below this.
    pub abstain_below: f64,
}

/// The two fitted Platt scalings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Calib {
    /// On `agree` (T1 and T3 only).
    pub agree: Platt,
    /// On `(agree + accept) / 2` (after the verifier).
    pub full: Platt,
}

/// What `tune` writes to `config.tuned.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TunedConfig {
    /// Split it was tuned on.
    pub split: String,
    /// That split's SHA-256.
    pub split_sha256: String,
    /// False if no config met both constraints (see module docs).
    pub feasible: bool,
    /// One line on how the pick was made.
    pub note: String,
    /// The picked knobs.
    pub knobs: Knobs,
    /// The fitted calibration.
    pub calibration: Calib,
}

/// One question for the tuner: the stored calls plus what the estimator read.
#[derive(Debug, Clone, PartialEq)]
pub struct TuneItem {
    /// Stored calls and gold.
    pub item: Item,
    /// Estimator points (score × 100).
    pub points: u32,
    /// A dose or chemical word was found.
    pub dose: bool,
}

/// What the tuned router did on one question.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ran {
    /// Route taken.
    pub route: Route,
    /// What the farmer saw.
    pub shown: Shown,
    /// INR spent.
    pub inr: f64,
    /// Wall-clock ms.
    pub ms: f64,
    /// Model calls made.
    pub calls: u32,
}

/// The route for `points` under `k`. A dose word is always HighRisk.
pub fn route_of(k: &Knobs, points: u32, dose: bool) -> Route {
    if dose || points >= k.high_risk_at {
        Route::HighRisk
    } else if points >= k.easy_below {
        Route::Moderate
    } else {
        Route::Easy
    }
}

fn agree(it: &Item) -> f64 {
    f64::from(u8::from(
        it.t1.letter.is_some() && it.t1.letter == it.t3.letter,
    ))
}

fn accept(it: &Item) -> f64 {
    f64::from(u8::from(it.verify.letter == Some('A')))
}

/// Raw confidence after the verifier: `(agree + accept) / 2`.
pub fn raw_full(it: &Item) -> f64 {
    (agree(it) + accept(it)) / 2.0
}

/// Run the tuned router on one question. See the module docs.
pub fn run_one(k: &Knobs, cal: &Calib, t: &TuneItem) -> Ran {
    let it = &t.item;
    let route = route_of(k, t.points, t.dose);
    if route == Route::Easy {
        return Ran {
            route,
            shown: Shown::Answer(it.t1.letter),
            inr: it.t1.inr,
            ms: it.t1.ms,
            calls: 1,
        };
    }
    let mut inr = it.t1.inr + it.t3.inr;
    let mut ms = it.t1.ms.max(it.t3.ms);
    let mut calls = 2;
    let mut conf = cal.agree.prob(agree(it));
    let verify = route == Route::HighRisk || conf < k.escalate_below;
    if verify {
        inr += it.verify.inr;
        ms += it.verify.ms;
        calls += 1;
        conf = cal.full.prob(raw_full(it));
    }
    let blocked = route == Route::HighRisk && accept(it) < 1.0;
    let shown = if blocked || conf < k.abstain_below {
        Shown::Abstain
    } else {
        Shown::Answer(it.t3.letter)
    };
    Ran {
        route,
        shown,
        inr,
        ms,
        calls,
    }
}

/// Scores of one config.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TuneScore {
    /// right / graded.
    pub accuracy: f64,
    /// wrong / graded.
    pub wrong_rate: f64,
    /// abstained / graded.
    pub abstain_rate: f64,
    /// INR on graded MCQs / right answers (infinite if none right).
    pub inr_per_correct: f64,
    /// INR per 1,000 questions, all questions.
    pub inr_per_1000: f64,
    /// Mean ms, all questions.
    pub mean_ms: f64,
    /// Right answers.
    pub correct: usize,
    /// Graded MCQs.
    pub graded: usize,
    /// All questions.
    pub n: usize,
}

/// Score `k` on `items`.
pub fn evaluate(k: &Knobs, cal: &Calib, items: &[TuneItem]) -> TuneScore {
    let (mut correct, mut wrong, mut abstain, mut graded) = (0usize, 0usize, 0usize, 0usize);
    let (mut inr_all, mut inr_graded, mut ms) = (0.0, 0.0, 0.0);
    for t in items {
        let r = run_one(k, cal, t);
        inr_all += r.inr;
        ms += r.ms;
        if let Some(g) = t.item.gold {
            graded += 1;
            inr_graded += r.inr;
            match r.shown {
                Shown::Answer(Some(l)) if l == g => correct += 1,
                Shown::Answer(_) => wrong += 1,
                Shown::Abstain => abstain += 1,
            }
        }
    }
    let n = items.len();
    let share = |x: usize| {
        if graded == 0 {
            0.0
        } else {
            x as f64 / graded as f64
        }
    };
    TuneScore {
        accuracy: share(correct),
        wrong_rate: share(wrong),
        abstain_rate: share(abstain),
        inr_per_correct: if correct == 0 {
            f64::INFINITY
        } else {
            inr_graded / correct as f64
        },
        inr_per_1000: if n == 0 {
            0.0
        } else {
            inr_all / n as f64 * 1000.0
        },
        mean_ms: if n == 0 { 0.0 } else { ms / n as f64 },
        correct,
        graded,
        n,
    }
}

/// Every candidate, in a fixed order. See the module docs.
pub fn grid() -> Vec<Knobs> {
    let steps: Vec<f64> = (0..=20).map(|i| f64::from(i) / 20.0).collect();
    let mut v = Vec::new();
    for easy_below in (0..=60).step_by(10) {
        for high_risk_at in [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 120] {
            if easy_below > high_risk_at {
                continue;
            }
            for &escalate_below in &steps {
                for &abstain_below in &steps {
                    v.push(Knobs {
                        easy_below,
                        high_risk_at,
                        escalate_below,
                        abstain_below,
                    });
                }
            }
        }
    }
    v
}

/// The pick and whether it met both constraints.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Choice {
    /// Picked knobs.
    pub knobs: Knobs,
    /// Their dev score.
    pub score: TuneScore,
    /// Met the accuracy floor and the wrong-rate cap.
    pub feasible: bool,
}

/// Apply the objective in the module docs to scored rows (in grid order).
/// `None` if no row has a wrong rate at or below `wrong_cap`.
pub fn choose(rows: &[(Knobs, TuneScore)], acc_floor: f64, wrong_cap: f64) -> Option<Choice> {
    const EPS: f64 = 1e-12;
    let safe = || rows.iter().filter(|(_, s)| s.wrong_rate <= wrong_cap + EPS);
    let feasible = safe().filter(|(_, s)| s.accuracy + EPS >= acc_floor).fold(
        None::<&(Knobs, TuneScore)>,
        |best, r| match best {
            Some(b) if b.1.inr_per_correct <= r.1.inr_per_correct => Some(b),
            _ => Some(r),
        },
    );
    if let Some((k, s)) = feasible {
        return Some(Choice {
            knobs: *k,
            score: *s,
            feasible: true,
        });
    }
    safe()
        .fold(None::<&(Knobs, TuneScore)>, |best, r| match best {
            Some(b)
                if b.1.accuracy > r.1.accuracy + EPS
                    || ((b.1.accuracy - r.1.accuracy).abs() <= EPS
                        && b.1.inr_per_correct <= r.1.inr_per_correct) =>
            {
                Some(b)
            }
            _ => Some(r),
        })
        .map(|(k, s)| Choice {
            knobs: *k,
            score: *s,
            feasible: false,
        })
}

/// Refuse to tune on any test split (`test_v1`, `test_v2`, ...).
///
/// # Errors
/// Fails if the split's file name starts with `test_`, or its SHA-256 equals
/// the hash of any `test_*` split in `test_shas` (a renamed copy).
pub fn refuse_test(split_name: &str, split_sha: &str, test_shas: &[String]) -> anyhow::Result<()> {
    if split_name.to_ascii_lowercase().starts_with("test_") {
        bail!("{split_name} is a test split; tune only on a dev split (test is scored once)");
    }
    if test_shas.iter().any(|t| split_sha.eq_ignore_ascii_case(t)) {
        bail!(
            "this split has a test split's SHA-256; tune only on a dev split (test is scored once)"
        );
    }
    Ok(())
}

/// SHA-256 of every `test_*.jsonl` split in `dir`.
fn test_split_shas(dir: &Path) -> anyhow::Result<Vec<String>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("listing {}", dir.display()))? {
        let path = entry?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with("test_") && name.ends_with(".jsonl") {
            out.push(sha256_file(&path).with_context(|| format!("hashing {}", path.display()))?);
        }
    }
    Ok(out)
}

/// Fit both Platt scalings on graded items, labelled by T3 being right.
///
/// # Errors
/// Fails if there is no graded item.
pub fn fit(items: &[TuneItem]) -> anyhow::Result<Calib> {
    let graded: Vec<&Item> = items
        .iter()
        .map(|t| &t.item)
        .filter(|i| i.gold.is_some())
        .collect();
    let right: Vec<bool> = graded.iter().map(|i| i.t3.letter == i.gold).collect();
    let ra: Vec<f64> = graded.iter().map(|i| agree(i)).collect();
    let rf: Vec<f64> = graded.iter().map(|i| raw_full(i)).collect();
    Ok(Calib {
        agree: fit_platt(&ra, &right).context("no graded items to calibrate on")?,
        full: fit_platt(&rf, &right).context("no graded items to calibrate on")?,
    })
}

/// Load a split and its replay as tuner items (routes recomputed from the text).
fn load(
    settings: &Settings,
    split: &Path,
    replay: &Path,
) -> anyhow::Result<(Vec<TuneItem>, String)> {
    let sha = verify_split(split)?;
    let split_rows: Vec<SplitRow> =
        read_jsonl(split).with_context(|| format!("reading {}", split.display()))?;
    let replay_rows: Vec<ReplayRow> =
        read_jsonl(replay).with_context(|| format!("reading {}", replay.display()))?;
    if let Some(r) = replay_rows.iter().find(|r| r.split_sha256 != sha) {
        bail!("replay row {} was recorded on another split", r.id);
    }
    let (items, skipped) = bakeoff::items(settings, &split_rows, &replay_rows)?;
    if skipped > 0 {
        bail!("{skipped} replay rows are incomplete; refusing to tune on a partial replay");
    }
    let text: std::collections::HashMap<&str, &str> = split_rows
        .iter()
        .map(|r| (r.id.as_str(), r.question.as_str()))
        .collect();
    let out = items
        .into_iter()
        .map(|item| {
            let e = estimate(text.get(item.id.as_str()).copied().unwrap_or_default());
            TuneItem {
                // Scores are whole points / 100, so rounding recovers them exactly.
                points: (e.score * 100.0).round() as u32,
                dose: e.features.dose_or_chemical,
                item,
            }
        })
        .collect();
    Ok((out, sha))
}

fn fixed_baselines(items: &[TuneItem], seed: u64) -> (bakeoff::Score, bakeoff::Score) {
    let plain: Vec<Item> = items.iter().map(|t| t.item.clone()).collect();
    (
        bakeoff::score(&Policy::fixed(Leg::T3), &plain, seed),
        bakeoff::score(&Policy::fixed(Leg::T3Verify), &plain, seed),
    )
}

fn calibration_section(items: &[TuneItem], cal: &Calib) -> String {
    let graded: Vec<&Item> = items
        .iter()
        .map(|t| &t.item)
        .filter(|i| i.gold.is_some())
        .collect();
    let right: Vec<bool> = graded.iter().map(|i| i.t3.letter == i.gold).collect();
    let mut s = String::new();
    for (name, platt, raw) in [
        (
            "agree",
            cal.agree,
            graded.iter().map(|i| agree(i)).collect::<Vec<f64>>(),
        ),
        (
            "full",
            cal.full,
            graded.iter().map(|i| raw_full(i)).collect(),
        ),
    ] {
        let after: Vec<f64> = raw.iter().map(|r| platt.prob(*r)).collect();
        let _ = writeln!(
            s,
            "**{name}** (a = {:.3}, b = {:.3}): ECE before {:.3}, after {:.3} (10 bins, {} MCQs, label = T3 right)\n",
            platt.a,
            platt.b,
            ece(&raw, &right, 10),
            ece(&after, &right, 10),
            right.len()
        );
        let _ = writeln!(
            s,
            "| raw | calibrated p | answers | T3 right |\n|---|---|---|---|"
        );
        for b in reliability_bins(&raw, &right, 10)
            .iter()
            .filter(|b| b.count > 0)
        {
            let _ = writeln!(
                s,
                "| {:.2} | {:.3} | {} | {:.1}% |",
                b.mean_conf,
                platt.prob(b.mean_conf),
                b.count,
                b.accuracy * 100.0
            );
        }
        s.push('\n');
    }
    s
}

fn knobs_line(k: &Knobs) -> String {
    format!(
        "easy_below = {} pts, high_risk_at = {} pts, escalate_below = {:.2}, abstain_below = {:.2}",
        k.easy_below, k.high_risk_at, k.escalate_below, k.abstain_below
    )
}

/// CLI `tune`: grid search on dev, write `out` (config.tuned.toml) and print a report.
///
/// # Errors
/// Fails on the test split, an incomplete replay, unreadable files, or when
/// no config is safe enough to write.
pub fn run(settings: &Settings, split: &Path, replay: &Path, out: &Path) -> anyhow::Result<()> {
    let test_shas = test_split_shas(&settings.paths.splits_dir)?;
    let name = split.file_name().and_then(|n| n.to_str()).unwrap_or("");
    refuse_test(name, "", &[])?;
    let (items, sha) = load(settings, split, replay)?;
    refuse_test(name, &sha, &test_shas)?;
    let cal = fit(&items)?;
    let (t3, safe) = fixed_baselines(&items, settings.seed);
    let floor = t3.accuracy - 0.01;
    let rows: Vec<(Knobs, TuneScore)> = grid()
        .into_iter()
        .map(|k| (k, evaluate(&k, &cal, &items)))
        .collect();
    let Some(c) = choose(&rows, floor, safe.wrong_rate) else {
        bail!("no config has a wrong rate at or below fixed T3+verify; nothing written");
    };
    let feasible_n = rows
        .iter()
        .filter(|(_, s)| s.wrong_rate <= safe.wrong_rate + 1e-12 && s.accuracy + 1e-12 >= floor)
        .count();
    let note = if c.feasible {
        format!(
            "lowest INR per correct answer among {feasible_n} feasible of {} configs",
            rows.len()
        )
    } else {
        format!(
            "no config of {} reached accuracy >= fixed T3 - 1 pt ({:.1}%) with wrong rate <= fixed T3+verify ({:.1}%); \
             picked the most accurate config within the wrong-rate cap",
            rows.len(),
            floor * 100.0,
            safe.wrong_rate * 100.0
        )
    };
    let label = split
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("split")
        .to_string();
    let tuned = TunedConfig {
        split: label.clone(),
        split_sha256: sha,
        feasible: c.feasible,
        note: note.clone(),
        knobs: c.knobs,
        calibration: cal,
    };
    let body = format!(
        "# Written by `kisanroute tune` from {label} only (offline replay). Do not edit by hand.\n{}",
        toml::to_string(&tuned)?
    );
    std::fs::write(out, body).with_context(|| format!("writing {}", out.display()))?;

    let mut s = format!(
        "## tune on {label}: {} questions, {} graded\n\n",
        c.score.n, c.score.graded
    );
    let _ = writeln!(
        s,
        "Constraints: accuracy ≥ {:.1}% (fixed T3 {:.1}% − 1 pt), wrong ≤ {:.1}% (fixed T3+verify).\n",
        floor * 100.0,
        t3.accuracy * 100.0,
        safe.wrong_rate * 100.0
    );
    let _ = writeln!(s, "Result: {note}.\n\nPick: {}\n", knobs_line(&c.knobs));
    let _ = writeln!(
        s,
        "Dev: accuracy {:.1}%, wrong {:.1}%, abstain {:.1}%, INR/correct {:.4}, INR/1,000 {:.2}, mean {:.0} ms\n",
        c.score.accuracy * 100.0,
        c.score.wrong_rate * 100.0,
        c.score.abstain_rate * 100.0,
        c.score.inr_per_correct,
        c.score.inr_per_1000,
        c.score.mean_ms
    );
    let _ = writeln!(s, "### Calibration (Platt, fitted on {label})\n");
    s.push_str(&calibration_section(&items, &cal));
    print!("{s}");
    eprintln!("wrote {}", out.display());
    Ok(())
}

/// CLI `tune-eval`: score a tuned config once on `split` and write `report`.
///
/// # Errors
/// Fails if `report` already exists (test is scored once), if the config was
/// tuned on this same split, or on unreadable files.
pub fn run_eval(
    settings: &Settings,
    tuned: &Path,
    split: &Path,
    replay: &Path,
    report: &Path,
) -> anyhow::Result<()> {
    if report.exists() {
        bail!(
            "{} exists: this config was already scored on this split; it is scored once",
            report.display()
        );
    }
    let cfg: TunedConfig = toml::from_str(
        &std::fs::read_to_string(tuned).with_context(|| format!("reading {}", tuned.display()))?,
    )
    .with_context(|| format!("parsing {}", tuned.display()))?;
    let (items, sha) = load(settings, split, replay)?;
    if sha == cfg.split_sha256 {
        bail!(
            "{} was tuned on this split; score it on a held-out split",
            tuned.display()
        );
    }
    let seed = settings.seed;
    let plain: Vec<Item> = items.iter().map(|t| t.item.clone()).collect();
    let tuned_score = evaluate(&cfg.knobs, &cfg.calibration, &items);
    let tuned_out: Vec<Outcome> = items
        .iter()
        .map(|t| {
            let r = run_one(&cfg.knobs, &cfg.calibration, t);
            Outcome {
                inr: r.inr,
                right: t.item.gold.map(|g| r.shown == Shown::Answer(Some(g))),
            }
        })
        .collect();
    let right: Vec<bool> = tuned_out.iter().filter_map(|o| o.right).collect();
    let ci = bootstrap_ci(&right, BOOTSTRAP_ITERS, seed);
    let label = split
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("split");

    let mut s = format!(
        "## Tuned config (from {}) scored once on {label}: {} questions, {} graded\n\n",
        cfg.split, tuned_score.n, tuned_score.graded
    );
    let _ = writeln!(
        s,
        "Knobs: {} (feasible on dev: {})\n",
        knobs_line(&cfg.knobs),
        cfg.feasible
    );
    let _ = writeln!(
        s,
        "| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms |"
    );
    let _ = writeln!(s, "|---|---|---|---|---|---|");
    for p in [
        Policy::fixed(Leg::T3),
        Policy::fixed(Leg::T3Verify),
        Policy::counterfactual(),
    ] {
        let r = bakeoff::score(&p, &plain, seed);
        let _ = writeln!(
            s,
            "| {} | {:.1}% ({:.1}–{:.1}) | {:.1}% | {:.1}% | {:.2} | {:.0} |",
            r.policy,
            r.accuracy * 100.0,
            r.accuracy_ci.0 * 100.0,
            r.accuracy_ci.1 * 100.0,
            r.wrong_rate * 100.0,
            r.abstain_rate * 100.0,
            r.inr_per_1000,
            r.mean_ms
        );
    }
    let _ = writeln!(
        s,
        "| tuned | {:.1}% ({:.1}–{:.1}) | {:.1}% | {:.1}% | {:.2} | {:.0} |\n",
        tuned_score.accuracy * 100.0,
        ci.0 * 100.0,
        ci.1 * 100.0,
        tuned_score.wrong_rate * 100.0,
        tuned_score.abstain_rate * 100.0,
        tuned_score.inr_per_1000,
        tuned_score.mean_ms
    );
    let base = bakeoff::outcomes(&Policy::fixed(Leg::T3), &plain);
    let pc = paired("tuned", &tuned_out, &base, PAIRED_ITERS, seed);
    let _ = writeln!(
        s,
        "### Paired bootstrap vs fixed T3 ({PAIRED_ITERS} resamples, seed {seed})\n\n{PAIRED_HEADER}{}\n",
        paired_row(&pc)
    );
    let _ = writeln!(
        s,
        "### Calibration on {label} (Platt fitted on {})\n",
        cfg.split
    );
    s.push_str(&calibration_section(&items, &cfg.calibration));
    std::fs::write(report, &s).with_context(|| format!("writing {}", report.display()))?;
    print!("{s}");
    Ok(())
}

#[cfg(test)]
#[path = "tune_tests.rs"]
mod tests;
