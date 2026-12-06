//! Plain-text rendering of traces for the terminal.

use std::fmt::Write as _;

use kisanroute_core::Settings;

use crate::executor::Trace;

/// `yes` / `no` for report tables.
fn yn(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

/// The full trace of one question as a readable report.
///
/// Shows the estimate (score, route, reasons), what the question needs, the plan and its budget, one
/// line per executed step with tier, provider, tokens, ms and INR, the dose
/// gate verdict, the stop reason and the answer shown to the farmer.
pub fn trace_text(t: &Trace, settings: &Settings) -> String {
    let mut s = String::new();
    // Writing to a String cannot fail, so results are ignored below.
    let _ = writeln!(s, "Question : {}", t.question);
    let _ = writeln!(
        s,
        "Route    : {} (score {:.2})",
        t.estimate.route, t.estimate.score
    );
    for r in &t.estimate.reasons {
        let _ = writeln!(s, "           - {r}");
    }
    let n = &t.needs;
    let _ = writeln!(
        s,
        "Needs    : input {}, vision {}, audio {}, retrieval {}, tool {}, verify {}, budget ₹{:.2}, max steps {}",
        t.input.as_str(),
        yn(n.vision),
        yn(n.audio),
        yn(n.retrieval),
        yn(n.tool),
        yn(n.verify),
        n.budget_inr,
        n.max_steps
    );
    let plan: Vec<String> = t.plan.nodes.iter().map(|n| n.kind.label()).collect();
    let _ = writeln!(
        s,
        "Plan     : {}  (budget ₹{:.6})",
        plan.join(" → "),
        t.plan.budget_inr
    );
    for d in kisanroute_core::plan::graph_decisions(&t.estimate, &t.plan) {
        let _ = writeln!(s, "           - {d}");
    }
    // How the graph was chosen under the cap (only when this trace ran the composed graph).
    let composed = kisanroute_core::graph::compose(&t.estimate, settings);
    let kinds = |p: &kisanroute_core::plan::Plan| -> Vec<kisanroute_core::plan::NodeKind> {
        p.nodes
            .iter()
            .map(|n| n.kind.clone())
            .filter(|k| {
                !matches!(
                    k,
                    kisanroute_core::plan::NodeKind::Transcribe { .. }
                        | kisanroute_core::plan::NodeKind::Describe { .. }
                )
            })
            .collect()
    };
    if kinds(&composed.plan) == kinds(&t.plan) {
        for d in composed.decisions.iter().skip(1) {
            let _ = writeln!(s, "           - graph: {d}");
        }
    }
    let _ = writeln!(s);
    let _ = writeln!(
        s,
        "  {:<28} {:<5} {:<7} {:>6} {:>6} {:>8} {:>10}  note",
        "step", "tier", "via", "in", "out", "ms", "INR"
    );
    for e in &t.events {
        let via = match e.provider {
            Some(p) if e.cached => format!("{}*", p.as_str()),
            Some(p) => p.as_str().to_string(),
            None => "tool".into(),
        };
        let _ = writeln!(
            s,
            "  {:<28} {:<5} {:<7} {:>6} {:>6} {:>8.0} {:>10.6}  {}",
            e.step,
            e.tier.as_deref().unwrap_or("-"),
            via,
            e.tokens_in,
            e.tokens_out,
            e.ms,
            e.inr,
            truncate(&e.note, 70)
        );
    }
    let _ = writeln!(s);
    if let Some(c) = t.confidence {
        let _ = writeln!(s, "Confidence : {c:.2}");
    }
    if let Some(g) = &t.gate {
        let _ = writeln!(s, "Dose gate  : {}", g.verdict.label());
    }
    let _ = writeln!(
        s,
        "Path       : {}{}",
        t.path.join(" → "),
        if t.escalated { "  (escalated)" } else { "" }
    );
    let _ = writeln!(s, "Stop       : {}", t.stop_reason);
    if let Some(c) = &t.calibrated {
        let _ = writeln!(
            s,
            "Calibrated : {} (λ {}, τ {:.2}), cells from {}, shown from {}\n             cost: {}\n             note: {}",
            c.route, c.lambda, c.tau, c.fitted_on, c.shown_from, c.cost_note, c.transfer_note
        );
    }
    let _ = writeln!(
        s,
        "Totals     : {} model calls, {:.0} ms, ₹{:.6} (at ₹{} per $, {})",
        t.calls, t.total_ms, t.total_inr, settings.usd_to_inr, settings.usd_to_inr_date
    );
    let _ = writeln!(s);
    let _ = writeln!(s, "Answer:\n{}", t.answer);
    if t.events.iter().any(|e| e.cached) {
        let _ = writeln!(
            s,
            "\n* answer came from the disk cache (₹0 spent now; cost shown is the original call)"
        );
    }
    s
}

/// Cut `text` to `max` characters on one line.
pub fn truncate(text: &str, max: usize) -> String {
    let one_line = text.replace('\n', " ");
    if one_line.chars().count() <= max {
        one_line
    } else {
        let cut: String = one_line.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}
