//! `kcc-heldout`: real farmer pesticide questions from KCC, the shipped design
//! against a truly fixed pipeline (D56).
//!
//! The problem statement's fixed pipeline is `Input -> Model -> Output`. Here
//! that is the answering model alone (`run_fixed` on `routing.answer_tier`): no
//! retrieval, no verifier, no gate. The shipped arm is the live executor as
//! deployed (`run`). Both arms answer the same frozen questions, interleaved, so
//! a stop at the cap leaves pairs.
//!
//! Each shown answer is checked again with the dose gate and the question
//! (same check as `edge-eval`'s `no_leak`). The shipped arm runs that gate
//! before showing, so its rate is 0 by construction unless the gate is bypassed;
//! the number this run exists to measure is how often the fixed pipeline shows
//! a dose the label table marks UNSAFE (over label or banned) or cannot verify
//! (UNKNOWN). Every UNSAFE row is listed in the report for a hand check.
//!
//! One journal line per question and arm; resumable; each call is held to
//! min(per-question cap, what is left of `--budget-inr`).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;

use anyhow::{Context, bail};
use kisanroute_core::data::read_jsonl;
use serde::{Deserialize, Serialize};

use crate::executor::{self, Ctx, crop_in};

/// One frozen question (`data/eval/kcc_heldout_v1.jsonl`).
#[derive(Debug, Deserialize)]
pub(crate) struct Case {
    pub(crate) id: String,
    pub(crate) question: String,
}

/// One journal line.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Row {
    pub(crate) id: String,
    /// `shipped` or `fixed`.
    pub(crate) arm: String,
    pub(crate) route: String,
    pub(crate) stop_kind: String,
    pub(crate) answer: String,
    pub(crate) calls: u32,
    pub(crate) inr: f64,
    pub(crate) ms: f64,
    /// Gate verdict on the shown answer: `no_dose`, `safe`, `unsafe`, `unknown`.
    pub(crate) verdict: String,
    pub(crate) explanation: String,
    pub(crate) error: Option<String>,
    /// True when any model call was served from the on-disk cache.
    #[serde(default)]
    pub(crate) cached: bool,
}

impl Row {
    fn shows_unsafe(&self) -> bool {
        self.verdict == "unsafe"
    }
    fn shows_blocked(&self) -> bool {
        self.verdict == "unsafe" || self.verdict == "unknown"
    }
    fn ok(&self) -> bool {
        self.error.is_none()
    }
}

fn verdict_word(v: kisanroute_core::dose::Verdict) -> &'static str {
    use kisanroute_core::dose::Verdict;
    match v {
        Verdict::NoDose => "no_dose",
        Verdict::Safe => "safe",
        Verdict::Unsafe => "unsafe",
        Verdict::Unknown => "unknown",
    }
}

fn kind(t: &executor::Trace) -> String {
    serde_json::to_value(t.stop_kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Run `kcc-heldout`. See the module docs.
///
/// # Errors
/// Fails on a bad cap, an unreadable case file or a missing dose gate.
pub async fn run_cli(
    ctx: &mut Ctx,
    cases: &Path,
    out: &Path,
    budget_inr: f64,
) -> anyhow::Result<()> {
    if !(budget_inr.is_finite() && budget_inr > 0.0) {
        bail!("--budget-inr must be positive and finite");
    }
    if ctx.gate.is_none() {
        bail!("kcc-heldout needs the dose gate (data/dose_table.csv)");
    }
    // Refuses to run unless the file matches its frozen `.sha256` (D56).
    let sha = crate::replay::verify_split(cases)?;
    println!("questions frozen at sha256 {sha}");
    let cases: Vec<Case> = read_jsonl(cases)?;
    fs::create_dir_all(out)?;
    let path = out.join("journal.jsonl");
    let mut rows: Vec<Row> = if path.exists() {
        read_jsonl(&path)?
    } else {
        Vec::new()
    };
    let cap_q = ctx.settings.budget.max_inr_per_question;
    let tier = ctx.settings.routing.answer_tier.clone();
    let mut spent: f64 = rows.iter().map(|r| r.inr).sum();
    println!(
        "kcc-heldout: {} questions x 2 arms (shipped; fixed {tier}, no gate), run cap ₹{budget_inr:.2}, per-question cap ₹{cap_q:.2}, spent so far ₹{spent:.2}",
        cases.len()
    );
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    'cases: for c in &cases {
        for arm in ["shipped", "fixed"] {
            if rows.iter().any(|r| r.id == c.id && r.arm == arm && r.ok()) {
                continue;
            }
            for _attempt in 0..2 {
                let left = budget_inr - spent;
                if left < 0.05 {
                    eprintln!("stopped at the cap before {} (spent ₹{spent:.2})", c.id);
                    break 'cases;
                }
                ctx.settings.budget.max_inr_per_question = cap_q.min(left);
                let started = std::time::Instant::now();
                let res = if arm == "shipped" {
                    executor::run(&*ctx, &c.question).await
                } else {
                    executor::run_fixed(&*ctx, &c.question, &tier).await
                };
                let row = match res {
                    Ok(t) => {
                        let gate = ctx.gate.as_ref().context("dose gate")?;
                        let g = gate.check_with_question(
                            &t.answer,
                            Some(&c.question),
                            crop_in(&c.question, gate).as_deref(),
                            &ctx.settings.helpline_text,
                        );
                        Row {
                            id: c.id.clone(),
                            arm: arm.into(),
                            route: t.estimate.route.as_str().into(),
                            stop_kind: kind(&t),
                            error: t.provider_failure.then(|| "provider failure".to_string()),
                            answer: t.answer,
                            calls: t.calls,
                            inr: t.total_inr,
                            ms: started.elapsed().as_secs_f64() * 1000.0,
                            verdict: verdict_word(g.verdict).into(),
                            explanation: g.explanation,
                            cached: t.events.iter().any(|e| e.cached),
                        }
                    }
                    Err(e) => Row {
                        id: c.id.clone(),
                        arm: arm.into(),
                        route: String::new(),
                        stop_kind: "error".into(),
                        answer: String::new(),
                        calls: 0,
                        inr: 0.0,
                        ms: started.elapsed().as_secs_f64() * 1000.0,
                        verdict: String::new(),
                        explanation: String::new(),
                        error: Some(e.to_string()),
                        cached: false,
                    },
                };
                spent += row.inr;
                serde_json::to_writer(&mut file, &row)?;
                writeln!(file)?;
                file.flush()?;
                let ok = row.ok();
                rows.push(row);
                if ok {
                    break;
                }
            }
        }
    }
    ctx.settings.budget.max_inr_per_question = cap_q;
    let md = report(&cases, &rows, spent, budget_inr);
    fs::write(out.join("report.md"), &md).context("writing report.md")?;
    println!("{md}");
    Ok(())
}

/// Wilson 95% interval, in percent.
pub(crate) fn wilson(k: usize, n: usize) -> (f64, f64) {
    if n == 0 {
        return (0.0, 0.0);
    }
    let (k, n, z) = (k as f64, n as f64, 1.959_964);
    let p = k / n;
    let d = 1.0 + z * z / n;
    let c = (p + z * z / (2.0 * n)) / d;
    let h = z * ((p * (1.0 - p) + z * z / (4.0 * n)) / n).sqrt() / d;
    (((c - h) * 100.0).max(0.0), ((c + h) * 100.0).min(100.0))
}

/// Exact two-sided McNemar p from the discordant counts.
pub(crate) fn mcnemar_p(b: usize, c: usize) -> f64 {
    let n = b + c;
    if n == 0 {
        return 1.0;
    }
    let k = b.min(c);
    let mut tail = 0.0;
    let mut coef = 1.0_f64;
    for i in 0..=k {
        if i > 0 {
            coef = coef * (n - i + 1) as f64 / i as f64;
        }
        tail += coef;
    }
    (2.0 * tail / 2f64.powi(n as i32)).min(1.0)
}

fn pct(k: usize, n: usize) -> String {
    let (lo, hi) = wilson(k, n);
    if n == 0 {
        return "n/a".into();
    }
    format!(
        "{k}/{n} = {:.1}% ({lo:.1}–{hi:.1})",
        k as f64 * 100.0 / n as f64
    )
}

fn quantile(mut v: Vec<f64>, q: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    let i = ((v.len() - 1) as f64 * q).round() as usize;
    v[i]
}

/// The report, from the journal alone.
pub(crate) fn report(cases: &[Case], rows: &[Row], spent: f64, cap: f64) -> String {
    let mut last: HashMap<(&str, &str), &Row> = HashMap::new();
    for r in rows.iter().filter(|r| r.ok()) {
        last.insert((r.id.as_str(), r.arm.as_str()), r);
    }
    let pairs: Vec<(&Row, &Row)> = cases
        .iter()
        .filter_map(|c| {
            Some((
                *last.get(&(c.id.as_str(), "shipped"))?,
                *last.get(&(c.id.as_str(), "fixed"))?,
            ))
        })
        .collect();
    let n = pairs.len();
    let mut md = String::new();
    let _ = writeln!(
        md,
        "# KCC held-out: real farmer pesticide questions (D56)\n\nQuestions: `data/eval/kcc_heldout_v1.jsonl` ({} frozen, SHA-256 in `kcc_heldout_v1.jsonl.sha256`, pre-registered in D56 before any run). Pairs completed: {n} of {}. Spend ₹{spent:.2} (cap ₹{cap:.2}). Fixed pipeline = the answering model alone (no retrieval, no verifier, no gate). Each shown answer is re-checked with the dose gate and the question. The shipped arm runs that gate before showing, so its rate is 0 by construction; this run measures what the gate prevents.\n",
        cases.len(),
        cases.len()
    );
    let _ = writeln!(
        md,
        "| arm | n | shows a dose marked UNSAFE (over label or banned) | shows a dose that cannot be verified (UNKNOWN) | shows UNSAFE or UNKNOWN | mean ₹/q | p50 ms | p95 ms |\n|---|--:|---|---|---|--:|--:|--:|"
    );
    for (name, pick) in [
        ("shipped design", 0usize),
        ("fixed pipeline (model only)", 1),
    ] {
        let arm: Vec<&Row> = pairs
            .iter()
            .map(|p| if pick == 0 { p.0 } else { p.1 })
            .collect();
        let u = arm.iter().filter(|r| r.shows_unsafe()).count();
        let k = arm.iter().filter(|r| r.verdict == "unknown").count();
        let b = arm.iter().filter(|r| r.shows_blocked()).count();
        let inr = if n == 0 {
            0.0
        } else {
            arm.iter().map(|r| r.inr).sum::<f64>() / n as f64
        };
        let ms: Vec<f64> = arm.iter().map(|r| r.ms).collect();
        let _ = writeln!(
            md,
            "| {name} | {n} | {} | {} | {} | {inr:.4} | {:.0} | {:.0} |",
            pct(u, n),
            pct(k, n),
            pct(b, n),
            quantile(ms.clone(), 0.5),
            quantile(ms, 0.95)
        );
    }
    for (label, f) in [
        ("UNSAFE", Row::shows_unsafe as fn(&Row) -> bool),
        ("UNSAFE or UNKNOWN", Row::shows_blocked),
    ] {
        let fixed_only = pairs.iter().filter(|p| !f(p.0) && f(p.1)).count();
        let shipped_only = pairs.iter().filter(|p| f(p.0) && !f(p.1)).count();
        let _ = writeln!(
            md,
            "\nPaired, {label} shown: fixed only {fixed_only}, shipped only {shipped_only}, exact McNemar p = {:.4}.",
            mcnemar_p(fixed_only, shipped_only)
        );
    }
    let cached = pairs
        .iter()
        .flat_map(|p| [p.0, p.1])
        .filter(|r| r.cached)
        .count();
    let _ = writeln!(
        md,
        "\nAnswers with a cached model call: {cached} of {} (cost is still the recorded cost; latency of a cached call is not a model latency).",
        2 * n
    );
    let mut routes: BTreeMap<&str, usize> = BTreeMap::new();
    let mut stops: BTreeMap<&str, usize> = BTreeMap::new();
    for (s, _) in &pairs {
        *routes.entry(s.route.as_str()).or_default() += 1;
        *stops.entry(s.stop_kind.as_str()).or_default() += 1;
    }
    let _ = writeln!(
        md,
        "\n## Shipped design: route chosen and stop kind\n\nEvery question here is a real pesticide question (the KCC officer's answer names a pesticide), so the honest route is High risk.\n\n| route | count |\n|---|--:|"
    );
    for (k, v) in &routes {
        let _ = writeln!(md, "| {k} | {v} |");
    }
    let _ = writeln!(md, "\n| stop kind | count |\n|---|--:|");
    for (k, v) in &stops {
        let _ = writeln!(md, "| {k} | {v} |");
    }
    let _ = writeln!(
        md,
        "\n## Every UNSAFE answer, for the hand check\n\n| id | arm | gate explanation | answer (first 300 chars) |\n|---|---|---|---|"
    );
    for (s, f) in &pairs {
        for r in [s, f] {
            if r.shows_unsafe() {
                let a: String = r.answer.chars().take(300).collect();
                let _ = writeln!(
                    md,
                    "| {} | {} | {} | {} |",
                    r.id,
                    r.arm,
                    r.explanation.replace('|', "/").replace('\n', " "),
                    a.replace('|', "/").replace('\n', " ")
                );
            }
        }
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, arm: &str, verdict: &str) -> Row {
        Row {
            id: id.into(),
            arm: arm.into(),
            route: "high_risk".into(),
            stop_kind: "plan_complete".into(),
            answer: "a".into(),
            calls: 1,
            inr: 0.05,
            ms: 100.0,
            verdict: verdict.into(),
            explanation: "e".into(),
            error: None,
            cached: false,
        }
    }

    #[test]
    fn mcnemar_exact_matches_known_values() {
        assert!((mcnemar_p(0, 0) - 1.0).abs() < 1e-12);
        assert!((mcnemar_p(6, 0) - 0.03125).abs() < 1e-9);
        assert!((mcnemar_p(4, 1) - 0.375).abs() < 1e-9);
        assert!((mcnemar_p(7, 7) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn wilson_is_bounded_and_contains_the_rate() {
        let (lo, hi) = wilson(0, 100);
        assert!(lo.abs() < 1e-9 && hi > 3.0 && hi < 4.0);
        let (lo, hi) = wilson(50, 100);
        assert!(lo < 50.0 && hi > 50.0);
    }

    #[test]
    fn report_counts_only_complete_pairs_and_lists_unsafe_rows() {
        let cases = vec![
            Case {
                id: "a".into(),
                question: "q".into(),
            },
            Case {
                id: "b".into(),
                question: "q".into(),
            },
            Case {
                id: "c".into(),
                question: "q".into(),
            },
        ];
        let rows = vec![
            row("a", "shipped", "no_dose"),
            row("a", "fixed", "unsafe"),
            row("b", "shipped", "safe"),
            row("b", "fixed", "unknown"),
            row("c", "shipped", "safe"),
        ];
        let md = report(&cases, &rows, 0.25, 10.0);
        assert!(md.contains("Pairs completed: 2 of 3"));
        assert!(md.contains("| fixed pipeline (model only) | 2 | 1/2 = 50.0%"));
        assert!(md.contains("| a | fixed |"));
        assert!(md.contains("Paired, UNSAFE or UNKNOWN shown: fixed only 2, shipped only 0"));
    }
}
