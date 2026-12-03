//! `kisanroute --offline smoke`: deterministic end-to-end assertions.
//!
//! Runs the four dashboard presets through the real executor with the mock
//! backend (no key, no network) and checks the invariants a judge can see on
//! the page: the route each question takes, that rupee totals equal the sum
//! of the per-step ledger, that confidence stays in `[0, 1]` and is capped
//! when the dose gate blocks, that a blocked dose never reaches the farmer,
//! and that photo input abstains with zero model calls. It also feeds the
//! dose gate two fixed answers and expects a 10x overdose on a human-verified
//! row to be UNSAFE and an unregistered pest to be UNKNOWN.
//!
//! Every check prints one `ok` / `FAIL` line; the command fails if any check
//! fails. Live mode (`smoke` without `--offline`) instead makes one short
//! call per tier to check keys and model ids (see `main.rs`).

use kisanroute_core::dose::Verdict;
use kisanroute_core::estimator::Route;
use kisanroute_core::needs::InputKind;
use kisanroute_core::safety::UNKNOWN_GATE_CONFIDENCE;

use crate::executor::{self, Ctx, Trace};
use crate::server::PRESETS;

/// Rupee totals and ledger sums may differ only by float rounding (₹).
const INR_EPS: f64 = 1e-9;

/// Collects pass/fail lines.
#[derive(Debug, Default)]
pub struct Checks {
    /// Names of the checks that failed.
    pub failed: Vec<String>,
    /// Number of checks run.
    pub total: usize,
}

impl Checks {
    /// Record one check and print its line.
    pub fn check(&mut self, name: &str, ok: bool, detail: &str) {
        self.total += 1;
        if ok {
            println!("ok    {name}");
        } else {
            println!("FAIL  {name}: {detail}");
            self.failed.push(name.to_string());
        }
    }
}

/// The ledger invariants every trace must satisfy (₹, ms, confidence).
pub fn check_ledger(c: &mut Checks, label: &str, t: &Trace) {
    let sum: f64 = t.events.iter().map(|e| e.inr).sum();
    c.check(
        &format!("{label}: total ₹ equals the sum of step ₹"),
        (t.total_inr - sum).abs() <= INR_EPS,
        &format!("total {} vs sum {sum}", t.total_inr),
    );
    let finite = t
        .events
        .iter()
        .all(|e| e.inr.is_finite() && e.inr >= 0.0 && e.ms.is_finite() && e.ms >= 0.0);
    c.check(
        &format!("{label}: every step has finite, non-negative ₹ and ms"),
        finite,
        "a step has NaN, inf or a negative value",
    );
    let calls: u32 = t.events.iter().map(|e| e.calls).sum();
    c.check(
        &format!("{label}: call count equals the sum of step calls"),
        calls == t.calls,
        &format!("trace {} vs steps {calls}", t.calls),
    );
    if let Some(limit) = t.budget_limit_inr {
        c.check(
            &format!("{label}: spend within the per-question budget"),
            t.total_inr <= limit + INR_EPS,
            &format!("₹{} > ₹{limit}", t.total_inr),
        );
    }
    if let Some(conf) = t.confidence {
        c.check(
            &format!("{label}: confidence in [0, 1]"),
            conf.is_finite() && (0.0..=1.0).contains(&conf),
            &format!("{conf}"),
        );
    }
}

/// Dose-gate invariants: a blocking verdict caps confidence and hides the dose.
pub fn check_gate(c: &mut Checks, label: &str, t: &Trace) {
    let Some(g) = &t.gate else {
        c.check(&format!("{label}: dose gate ran"), false, "no gate outcome");
        return;
    };
    c.check(&format!("{label}: dose gate ran"), true, "");
    if matches!(g.verdict, Verdict::Unknown | Verdict::Unsafe) {
        let capped = t
            .confidence
            .is_some_and(|x| x <= UNKNOWN_GATE_CONFIDENCE + f64::EPSILON);
        c.check(
            &format!("{label}: blocked dose caps confidence at 0.40"),
            capped,
            &format!("{:?}", t.confidence),
        );
        let hidden = g
            .claims
            .iter()
            .all(|cl| cl.raw.is_empty() || !t.answer.contains(&cl.raw));
        c.check(
            &format!("{label}: blocked dose text is not shown"),
            hidden,
            &t.answer,
        );
    }
}

/// Run every offline assertion; returns the checks for the caller to report.
///
/// # Errors
/// Fails only if the executor itself errors (it should not with the mock
/// backend); assertion failures are recorded in [`Checks`], not returned.
pub async fn run_offline(ctx: &Ctx) -> anyhow::Result<Checks> {
    let mut c = Checks::default();
    let expected = [
        Route::Easy,
        Route::Moderate,
        Route::HighRisk,
        Route::HighRisk,
        Route::HighRisk,
        Route::HighRisk,
    ];
    // Gate verdict each preset must reach with the scripted mock answers
    // (None: no fixed expectation).
    let verdicts = [
        None,
        None,
        Some(Verdict::Safe),
        Some(Verdict::Unsafe),
        Some(Verdict::Unsafe),
        None,
    ];
    for ((p, route), want_v) in PRESETS.iter().zip(expected).zip(verdicts) {
        let t = executor::run_input(ctx, p.question, p.input).await?;
        let label = p.label;
        check_ledger(&mut c, label, &t);
        c.check(
            &format!("{label}: routes {route:?}"),
            t.estimate.route == route,
            &format!("got {:?}", t.estimate.route),
        );
        if route_is(&t, Route::HighRisk) {
            check_gate(&mut c, label, &t);
        }
        if let Some(v) = want_v {
            let got = t.gate.as_ref().map(|g| g.verdict);
            c.check(
                &format!("{label}: gate says {v:?}"),
                got == Some(v),
                &format!("got {got:?}"),
            );
        }
    }
    // A photo with no vision answer fails closed: zero calls, KCC referral.
    let photo = executor::run_input(ctx, "", InputKind::Image).await?;
    check_ledger(&mut c, "photo", &photo);
    c.check(
        "photo: abstains with zero model calls",
        photo.calls == 0 && photo.abstention.is_some(),
        &format!("calls {}, abstention {:?}", photo.calls, photo.abstention),
    );
    // Fixed T3 on the dose question: same ledger rules apply.
    let dose_q = PRESETS[5].question;
    let base = executor::run_fixed(ctx, dose_q, "T3").await?;
    check_ledger(&mut c, "fixed T3 baseline", &base);
    if let Some(gate) = &ctx.gate {
        // The overdose check uses a human-verified row (imidacloprid 17.8% SL
        // on cotton, MUP p36, checked=yes), so it must be UNSAFE exactly:
        // UNKNOWN here would mean the verified row was not found.
        let verified = gate
            .rows()
            .iter()
            .any(|r| r.chemical == "imidacloprid" && r.crop == "cotton" && r.checked == "yes");
        c.check(
            "gate: verified imidacloprid/cotton row loaded",
            verified,
            "no checked=yes imidacloprid/cotton row in the verified gate",
        );
        for (label, answer, want) in [
            (
                "gate: 10x imidacloprid overdose on cotton (verified row) is UNSAFE",
                "Spray imidacloprid 17.8% SL at 1100 ml per hectare on cotton for aphids.",
                Verdict::Unsafe,
            ),
            (
                "gate: unregistered pest is blocked (UNKNOWN)",
                "Spray imidacloprid 17.8% SL at 110 ml per hectare on cotton for bollworm.",
                Verdict::Unknown,
            ),
        ] {
            let out = gate.check(answer, Some("cotton"), &ctx.settings.helpline_text);
            c.check(label, out.verdict == want, &out.explanation);
        }
    } else {
        c.check("gate: dose table loaded", false, "no dose table");
    }
    Ok(c)
}

/// True if the trace's estimator chose route `r`.
fn route_is(t: &Trace, r: Route) -> bool {
    t.estimate.route == r
}

#[cfg(test)]
#[path = "smoke_tests.rs"]
mod tests;
