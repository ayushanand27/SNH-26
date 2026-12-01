//! The three-question demo: routed pipeline versus a fixed one-model pipeline.
//!
//! The questions cover each route:
//!
//! | Route | Question |
//! |---|---|
//! | Easy | When should I sow wheat in Punjab? |
//! | Moderate | Leaves of my tomato are curling and yellow, what disease is it and how to manage? |
//! | HighRisk | How much imidacloprid per acre should I spray on cotton for whitefly? |
//!
//! Each question runs through the router and two fixed baselines:
//! - **fixed T3**: always one call to one tier (default T3), no checks.
//!   Cheap, but it shows doses the gate would block.
//! - **fixed safe**: the HighRisk graph (retrieve, T3, verify, dose gate)
//!   for every question. As safe as the router: the fair cost baseline.
//!
//! The table compares cost, latency and safety. Three questions are a demo,
//! not an evaluation: the frozen-split evaluation is `eval.rs`.
//!
//! # The improvement figures
//! ```text
//! cost_saving_pct  = (fixed_inr − routed_inr) / fixed_inr × 100
//! latency_change % = (routed_ms − fixed_ms) / fixed_ms × 100
//! ```
//! Worked example (illustrative): fixed ₹0.090, routed ₹0.060 →
//! (0.090 − 0.060) / 0.090 × 100 = **33.3% saving**.

use std::path::Path;

use anyhow::Context;

use crate::executor::{self, Ctx, Trace};
use crate::report::{trace_text, truncate};

/// The demo questions, one per route.
pub const DEMO_QUESTIONS: [&str; 3] = [
    "When should I sow wheat in Punjab?",
    "Leaves of my tomato are curling and yellow, what disease is it and how to manage?",
    "How much imidacloprid per acre should I spray on cotton for whitefly?",
];

/// Percentage saving of `routed` against `fixed`; 0 when `fixed` is 0.
///
/// `(fixed − routed) / fixed × 100`. Example: fixed 0.09, routed 0.06 → 33.3.
pub fn saving_pct(fixed: f64, routed: f64) -> f64 {
    if fixed <= 0.0 {
        0.0
    } else {
        (fixed - routed) / fixed * 100.0
    }
}

/// Run every demo question routed and fixed, print traces and the comparison.
///
/// # Errors
/// Fails if a run fails (every provider down) or `out` cannot be written.
pub async fn run_demo(ctx: &Ctx, baseline: &str, out: Option<&Path>) -> anyhow::Result<()> {
    let mut rows: Vec<[Trace; 3]> = Vec::new();
    for q in DEMO_QUESTIONS {
        let routed = executor::run(ctx, q).await?;
        println!("==================== ROUTED ====================");
        print!("{}", trace_text(&routed, &ctx.settings));
        let fixed = executor::run_fixed(ctx, q, baseline).await?;
        println!("---------------- FIXED ({baseline}, no checks) ----------------");
        println!(
            "{} call, {:.0} ms, ₹{:.6}; dose gate (audit only): {}",
            fixed.calls,
            fixed.total_ms,
            fixed.total_inr,
            fixed.gate.as_ref().map_or("n/a", |g| g.verdict.label())
        );
        println!("Answer: {}", truncate(&fixed.answer, 300));
        let safe = executor::run_fixed_safe(ctx, q).await?;
        println!(
            "---------------- FIXED SAFE (HighRisk graph for every question) ----------------"
        );
        println!(
            "{} calls, {:.0} ms, ₹{:.6}; path {}; stop: {}
",
            safe.calls,
            safe.total_ms,
            safe.total_inr,
            safe.path.join("→"),
            safe.stop_reason
        );
        rows.push([routed, fixed, safe]);
    }

    println!("==================== COMPARISON ====================");
    println!(
        "route      path      | routed ms  routed ₹ | {baseline} ms   {baseline} ₹  gate would block? | safe ms    safe ₹  | saving vs safe"
    );
    let mut tot = [(0.0_f64, 0.0_f64); 3];
    let mut unsafe_fixed = 0;
    for [r, f, s] in &rows {
        for (i, t) in [r, f, s].into_iter().enumerate() {
            tot[i].0 += t.total_ms;
            tot[i].1 += t.total_inr;
        }
        let blocked = f.unchecked_unsafe_dose_shown();
        if blocked {
            unsafe_fixed += 1;
        }
        println!(
            "{:<10} {:<9} | {:>9.0} {:>9.6} | {:>6.0} {:>9.6}  {:<17} | {:>7.0} {:>9.6} | {:>6.1}%",
            r.estimate.route.as_str(),
            r.path.join("→"),
            r.total_ms,
            r.total_inr,
            f.total_ms,
            f.total_inr,
            if blocked { "YES (shown anyway)" } else { "no" },
            s.total_ms,
            s.total_inr,
            saving_pct(s.total_inr, r.total_inr)
        );
    }
    let [(r_ms, r_inr), (f_ms, f_inr), (s_ms, s_inr)] = tot;
    println!(
        "{:<10} {:<9} | {:>9.0} {:>9.6} | {:>6.0} {:>9.6}  {:<17} | {:>7.0} {:>9.6} | {:>6.1}%",
        "TOTAL",
        "-",
        r_ms,
        r_inr,
        f_ms,
        f_inr,
        format!("{unsafe_fixed} of {}", rows.len()),
        s_ms,
        s_inr,
        saving_pct(s_inr, r_inr)
    );
    println!(
        "
Routed vs fixed-safe: cost {:+.1}%, latency {:+.1}%, same safety (gate on every dose).",
        -saving_pct(s_inr, r_inr),
        -saving_pct(s_ms, r_ms)
    );
    println!(
        "Routed vs fixed {baseline} (no checks): cost {:+.1}%, latency {:+.1}%, but the fixed pipeline showed {unsafe_fixed} answer(s) with a dose the gate blocks.",
        -saving_pct(f_inr, r_inr),
        -saving_pct(f_ms, r_ms)
    );
    println!(
        "Three questions are a demo, not an evaluation; see README \"Evaluation protocol\" for the frozen-split comparison."
    );

    if let Some(path) = out {
        let all: Vec<&Trace> = rows.iter().flat_map(|r| r.iter()).collect();
        let json = serde_json::to_string_pretty(&all)?;
        // Async write: a blocking std::fs call here would stall the tokio worker
        // thread (SonarCloud rust:S7493-style finding).
        tokio::fs::write(path, json)
            .await
            .with_context(|| format!("writing {}", path.display()))?;
        eprintln!("traces written to {}", path.display());
    }
    Ok(())
}
