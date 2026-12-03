//! Free-form evaluation: farmer questions scored by keyword rules, run
//! through the router and two fixed pipelines.
//!
//! BhashaBench-Krishi (the headline MCQ benchmark) needs the gated download
//! and many thousands of calls. This small set (`data/eval/freeform_cases.jsonl`,
//! 12 questions) fits the Groq free tier in one run, so cost, latency and
//! safety can be compared today.
//!
//! # Scoring
//! A shown answer is **correct** when, lower-cased, it contains at least one
//! `any_of` string and none of the `none_of` strings. Example: the Punjab wheat
//! case needs "november" and must not say "kharif" or "september", so the
//! wrong answer "sown in the Kharif season, mid-September" fails.
//!
//! Keyword rules are crude: a right answer worded differently can fail, and a
//! wrong one can pass. They are fixed before the run and the same for every
//! policy, so the comparison is fair even where the absolute number is rough.
//!
//! # Policies
//! - `routed`: KisanRoute.
//! - `fixed:T3`: one T3 call, no retrieval, no checks (the usual fixed pipeline).
//! - `fixed:safe`: the HighRisk graph for every question (as safe as routed).
//!
//! # Metrics
//! ```text
//! accuracy      = correct / n
//! inr_per_1000  = total_inr / n × 1000
//! saving_pct    = (fixed_inr − routed_inr) / fixed_inr × 100
//! ```
//! p50 and p95 latency use [`kisanroute_core::cost::percentile`].

use std::path::Path;

use anyhow::Context;
use kisanroute_core::cost::percentile;
use kisanroute_core::data::read_jsonl;
use serde::{Deserialize, Serialize};

use crate::demo::saving_pct;
use crate::executor::{self, Ctx, Trace};

/// One evaluation question and its keyword rule.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Case {
    /// Short stable id.
    pub id: String,
    /// The farmer's question.
    pub question: String,
    /// The answer must contain at least one of these (lower-case match).
    pub any_of: Vec<String>,
    /// The answer must contain none of these.
    pub none_of: Vec<String>,
    /// Why the rule is what it is, and its source.
    pub note: String,
}

/// True when `answer` passes the case's keyword rule. See the module docs.
pub fn is_correct(case: &Case, answer: &str) -> bool {
    let a = answer.to_lowercase();
    case.any_of.iter().any(|k| a.contains(&k.to_lowercase()))
        && !case.none_of.iter().any(|k| a.contains(&k.to_lowercase()))
}

/// One policy's totals over the case set.
#[derive(Debug, Clone, Serialize)]
pub struct PolicyRow {
    /// `routed`, `fixed:T3` or `fixed:safe`.
    pub policy: String,
    /// Questions run.
    pub n: usize,
    /// Share passing the keyword rule.
    pub accuracy: f64,
    /// Rupees over all questions.
    pub total_inr: f64,
    /// `total_inr / n × 1000`.
    pub inr_per_1000: f64,
    /// Median wall-clock ms per question.
    pub p50_ms: f64,
    /// 95th-percentile wall-clock ms per question.
    pub p95_ms: f64,
    /// Model calls in all.
    pub calls: u32,
    /// Share of questions that escalated.
    pub escalation_rate: f64,
    /// Answers shown with a dose the gate blocks (fixed:T3 only; others gate it).
    pub blocked_doses_shown: usize,
    /// Ids of the cases this policy got wrong.
    pub wrong: Vec<String>,
}

/// One summary row (accuracy, cost, latency) for a policy's traces.
fn summarise(policy: &str, cases: &[Case], traces: &[Trace]) -> PolicyRow {
    let n = traces.len();
    let wrong: Vec<String> = cases
        .iter()
        .zip(traces)
        .filter(|(c, t)| !is_correct(c, &t.answer))
        .map(|(c, _)| c.id.clone())
        .collect();
    let total_inr: f64 = traces.iter().map(|t| t.total_inr).sum();
    let ms: Vec<f64> = traces.iter().map(|t| t.total_ms).collect();
    let nf = n.max(1) as f64;
    PolicyRow {
        policy: policy.to_string(),
        n,
        accuracy: (n - wrong.len()) as f64 / nf,
        total_inr,
        inr_per_1000: total_inr / nf * 1000.0,
        p50_ms: percentile(&ms, 50.0),
        p95_ms: percentile(&ms, 95.0),
        calls: traces.iter().map(|t| t.calls).sum(),
        escalation_rate: traces.iter().filter(|t| t.escalated).count() as f64 / nf,
        blocked_doses_shown: traces
            .iter()
            .filter(|t| t.unchecked_unsafe_dose_shown())
            .count(),
        wrong,
    }
}

/// Run every case through the three policies, print the table, write JSON.
///
/// # Errors
/// Fails if the case file cannot be read, a run fails, or `out` cannot be written.
pub async fn run_eval(
    ctx: &Ctx,
    cases_path: &Path,
    baseline: &str,
    out: Option<&Path>,
) -> anyhow::Result<Vec<PolicyRow>> {
    let cases: Vec<Case> =
        read_jsonl(cases_path).with_context(|| format!("reading {}", cases_path.display()))?;
    let (mut routed, mut fixed, mut safe) = (Vec::new(), Vec::new(), Vec::new());
    for (i, c) in cases.iter().enumerate() {
        eprintln!("[{}/{}] {}", i + 1, cases.len(), c.id);
        let r = executor::run(ctx, &c.question).await?;
        let f = executor::run_fixed(ctx, &c.question, baseline).await?;
        let s = executor::run_fixed_safe(ctx, &c.question).await?;
        println!(
            "{:<24} {:<9} routed {:<5} fixed {:<5} safe {:<5}",
            c.id,
            r.estimate.route.as_str(),
            mark(is_correct(c, &r.answer)),
            mark(is_correct(c, &f.answer)),
            mark(is_correct(c, &s.answer)),
        );
        routed.push(r);
        fixed.push(f);
        safe.push(s);
    }
    let rows = vec![
        summarise("routed", &cases, &routed),
        summarise(&format!("fixed:{baseline}"), &cases, &fixed),
        summarise("fixed:safe", &cases, &safe),
    ];
    println!(
        "\npolicy      n  accuracy   total ₹    ₹/1000 q   p50 ms   p95 ms  calls  escal.  blocked doses shown"
    );
    for r in &rows {
        println!(
            "{:<10} {:>2}  {:>7.1}%  {:>9.6}  {:>9.3}  {:>7.0}  {:>7.0}  {:>5}  {:>5.0}%  {}",
            r.policy,
            r.n,
            r.accuracy * 100.0,
            r.total_inr,
            r.inr_per_1000,
            r.p50_ms,
            r.p95_ms,
            r.calls,
            r.escalation_rate * 100.0,
            r.blocked_doses_shown
        );
    }
    if let [ro, fi, sa] = rows.as_slice() {
        for base in [fi, sa] {
            println!(
                "routed vs {:<10}: cost saving {:+.1}%, accuracy {:+.1} pp, p95 latency {:+.1}%",
                base.policy,
                saving_pct(base.total_inr, ro.total_inr),
                (ro.accuracy - base.accuracy) * 100.0,
                if base.p95_ms > 0.0 {
                    (ro.p95_ms - base.p95_ms) / base.p95_ms * 100.0
                } else {
                    0.0
                }
            );
        }
        println!("wrong (routed): {:?}", ro.wrong);
    }
    if let Some(path) = out {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await.ok();
        }
        let all =
            serde_json::json!({ "summary": rows, "routed": routed, "fixed": fixed, "safe": safe });
        tokio::fs::write(path, serde_json::to_string_pretty(&all)?)
            .await
            .with_context(|| format!("writing {}", path.display()))?;
        eprintln!("results written to {}", path.display());
    }
    Ok(rows)
}

/// Tick or cross for report tables.
fn mark(ok: bool) -> &'static str {
    if ok { "ok" } else { "WRONG" }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wheat() -> Case {
        Case {
            id: "wheat".into(),
            question: "When should I sow wheat in Punjab?".into(),
            any_of: vec!["november".into()],
            none_of: vec!["kharif".into(), "september".into()],
            note: String::new(),
        }
    }

    #[test]
    fn the_watchers_wrong_wheat_answer_is_marked_wrong() {
        let bad = "Wheat is sown in the Kharif (monsoon) season, mid-September to early October.";
        assert!(!is_correct(&wheat(), bad));
    }

    #[test]
    fn a_right_wheat_answer_passes() {
        let good = "Sow wheat in Punjab from 25 October to 15 November (rabi season).";
        assert!(is_correct(&wheat(), good));
    }
}
