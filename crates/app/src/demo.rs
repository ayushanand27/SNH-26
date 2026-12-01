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
//! Each question runs through the router and through the fixed baseline
//! (always one tier, default T3: the model a one-size pipeline would pick to
//! be safe). The table compares cost, latency and safety. Three questions are
//! a demo, not an evaluation: the frozen-split evaluation is `eval.rs`.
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
    let mut pairs: Vec<(Trace, Trace)> = Vec::new();
    for q in DEMO_QUESTIONS {
        let routed = executor::run(ctx, q).await?;
        println!("==================== ROUTED ====================");
        print!("{}", trace_text(&routed, &ctx.settings));
        let fixed = executor::run_fixed(ctx, q, baseline).await?;
        println!("---------------- FIXED ({baseline}) ----------------");
        println!(
            "{} call, {:.0} ms, ₹{:.6}; dose gate (audit only): {}",
            fixed.calls,
            fixed.total_ms,
            fixed.total_inr,
            fixed.gate.as_ref().map_or("n/a", |g| g.verdict.label())
        );
        println!("Answer: {}\n", truncate(&fixed.answer, 400));
        pairs.push((routed, fixed));
    }

    println!("==================== COMPARISON ====================");
    println!(
        "route      path       calls routed ms    routed ₹  fixed ms     fixed ₹   saving  fixed showed a dose the gate blocks?"
    );
    let (mut r_inr, mut f_inr, mut r_ms, mut f_ms, mut unsafe_fixed) = (0.0, 0.0, 0.0, 0.0, 0);
    for (r, f) in &pairs {
        r_inr += r.total_inr;
        f_inr += f.total_inr;
        r_ms += r.total_ms;
        f_ms += f.total_ms;
        let unsafe_shown = f.unchecked_unsafe_dose_shown();
        if unsafe_shown {
            unsafe_fixed += 1;
        }
        println!(
            "{:<10} {:<10} {:>5} {:>9.0} {:>11.6} {:>9.0} {:>11.6} {:>7.1}%  {}",
            r.estimate.route.as_str(),
            r.path.join("→"),
            r.calls,
            r.total_ms,
            r.total_inr,
            f.total_ms,
            f.total_inr,
            saving_pct(f.total_inr, r.total_inr),
            if unsafe_shown { "YES" } else { "no" }
        );
    }
    println!(
        "{:<10} {:<10} {:>5} {:>9.0} {:>11.6} {:>9.0} {:>11.6} {:>7.1}%  {} of {}",
        "TOTAL",
        "-",
        pairs.iter().map(|(r, _)| r.calls).sum::<u32>(),
        r_ms,
        r_inr,
        f_ms,
        f_inr,
        saving_pct(f_inr, r_inr),
        unsafe_fixed,
        pairs.len()
    );
    println!(
        "\nLatency change routed vs fixed: {:+.1}%. Routed answers with a dose the gate blocks: 0 (gate applied). \
         Fixed pipeline unsafe/unchecked doses shown: {unsafe_fixed}.",
        if f_ms > 0.0 {
            (r_ms - f_ms) / f_ms * 100.0
        } else {
            0.0
        }
    );
    println!(
        "Three questions are a demo, not an evaluation; see README \"Evaluation protocol\" for the frozen-split comparison."
    );

    if let Some(path) = out {
        let all: Vec<&Trace> = pairs.iter().flat_map(|(r, f)| [r, f]).collect();
        let json = serde_json::to_string_pretty(&all)?;
        std::fs::write(path, json).with_context(|| format!("writing {}", path.display()))?;
        eprintln!("traces written to {}", path.display());
    }
    Ok(())
}
