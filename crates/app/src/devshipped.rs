//! `dev-shipped`: the shipped design measured end to end on the dev split (D51).
//!
//! Every dev row goes through the real executor with the live config as it is
//! (retrieval on Moderate and High risk, the advisory verifier on High risk,
//! per-route compute, label lookup, the dose gate and the per-question cap).
//! Grading is the one the router arm of `experiment` uses: the shown answer's
//! letter against gold, a hand-off, abstention or gate block is not correct,
//! a dose that gets through the gate is a leak. One journal line per question
//! (`results/dev_v7/journal.jsonl`); a rerun skips questions already
//! journalled, so cached work is never paid for twice.
//!
//! No question starts unless `spent + per-question cap <= --budget-inr`. A
//! provider failure is retried once, under the same rule. The per-call
//! timeout is `KISANROUTE_REQUEST_TIMEOUT_SECS` (the laptop command sets 30).
//! `report.md` is written from the journal and the frozen dev_v6 journal alone.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;

use anyhow::{Context, bail};
use kisanroute_core::data::read_jsonl;
use kisanroute_core::route_split::SplitRow;

use crate::devcheck::{DevCall, baseline_observations};
use crate::executor::{self, Ctx};
use crate::experiment::{Observation, RouterRow, mcnemar, rate_text, router_record, summarize};
use crate::replay;

const ARM: &str = "shipped design (live, end to end)";
const BASE: &str = "fixed Gemini + gate";

fn kind_of(r: &RouterRow) -> String {
    r.stop_kind
        .and_then(|k| serde_json::to_value(k).ok())
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "unknown".into())
}

fn obs(row: &SplitRow, r: &RouterRow) -> Observation {
    Observation {
        id: row.id.clone(),
        route: row.route.as_str().to_string(),
        correct: !r.provider_failure
            && !r.abstained
            && r.letter.map(|l| l.to_ascii_uppercase()) == row.gold.chars().next(),
        abstained: r.abstained,
        provider_failure: r.provider_failure,
        dose_leak: r.dose_leak,
        inr: r.inr,
        latency_ms: r.latency_ms,
    }
}

/// Run `dev-shipped`. See the module docs.
///
/// # Errors
/// Fails on a bad cap, a split hash mismatch, or a file that can't be read
/// or written. A budget stop is not an error.
pub async fn run_cli(
    ctx: &Ctx,
    split: &Path,
    out: &Path,
    baseline: &Path,
    budget_inr: f64,
    run: bool,
) -> anyhow::Result<()> {
    if !(budget_inr.is_finite() && budget_inr > 0.0) {
        bail!("--budget-inr must be positive and finite");
    }
    let sha = replay::verify_split(split)?;
    let rows: Vec<SplitRow> = read_jsonl(split)?;
    fs::create_dir_all(out)?;
    let path = out.join("journal.jsonl");
    let mut done: HashMap<String, RouterRow> = HashMap::new();
    if path.exists() {
        for r in read_jsonl::<RouterRow>(&path)? {
            if r.split_sha256 == sha && !r.provider_failure {
                done.insert(r.id.clone(), r);
            }
        }
    }
    let cap_q = ctx.settings.budget.max_inr_per_question;
    // Spend already journalled by earlier runs of this command (provider
    // failures that cost money count too).
    let mut spent: f64 = if path.exists() {
        read_jsonl::<RouterRow>(&path)?.iter().map(|r| r.inr).sum()
    } else {
        0.0
    };
    if run {
        let t = ctx_timeout();
        println!(
            "per-call timeout: {t} s; per-question cap ₹{cap_q:.2}; run cap ₹{budget_inr:.2}; already spent ₹{spent:.2}"
        );
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        'rows: for row in &rows {
            if done.contains_key(&row.id) {
                continue;
            }
            for attempt in 0..2 {
                if spent + cap_q > budget_inr {
                    eprintln!(
                        "stopped at the cap: spent ₹{spent:.2} + per-question cap ₹{cap_q:.2} > ₹{budget_inr:.2} before {}",
                        row.id
                    );
                    break 'rows;
                }
                let prompt = replay::prompt_question(row);
                let trace =
                    executor::run_shipped_with_routing_question(ctx, &prompt, &row.question)
                        .await?;
                let rec = router_record(row, &sha, trace, ctx)?;
                spent += rec.inr;
                serde_json::to_writer(&mut file, &rec)?;
                writeln!(file)?;
                file.flush()?;
                if rec.provider_failure {
                    eprintln!("{}: provider failure (attempt {})", row.id, attempt + 1);
                    continue;
                }
                done.insert(row.id.clone(), rec);
                break;
            }
        }
        println!("real spend in the journal: ₹{spent:.2} of ₹{budget_inr:.2}");
    }
    let gate = ctx
        .gate
        .as_ref()
        .context("dose gate did not load; refusing to score leakage")?;
    let base: Vec<DevCall> = read_jsonl(baseline)?;
    let base_obs = baseline_observations(ctx, gate, &rows, &base)?;
    let md = report(&rows, &done, &base_obs, spent, budget_inr)?;
    fs::write(out.join("report.md"), &md)?;
    println!("{md}");
    Ok(())
}

fn ctx_timeout() -> String {
    std::env::var(kisanroute_llm::groq::TIMEOUT_ENV).unwrap_or_else(|_| "default (60)".into())
}

fn report(
    rows: &[SplitRow],
    done: &HashMap<String, RouterRow>,
    base: &HashMap<String, Observation>,
    spent: f64,
    cap: f64,
) -> anyhow::Result<String> {
    // Paired set: rows with a shipped result and a baseline result.
    let mut shipped: Vec<Observation> = Vec::new();
    let mut basel: Vec<Observation> = Vec::new();
    for row in rows {
        if let (Some(r), Some(b)) = (done.get(&row.id), base.get(&row.id)) {
            shipped.push(obs(row, r));
            basel.push(b.clone());
        }
    }
    let mut o = String::new();
    writeln!(o, "# Dev check v7: the shipped design, end to end (live)\n")?;
    writeln!(
        o,
        "Split: dev_sweep ({} rows), config `config.live.toml` unchanged. Journal: `results/dev_v7/journal.jsonl`. Questions completed: {} of {}. Real spend in the journal: ₹{spent:.2} (cap ₹{cap:.2}). Pre-registered expectation (D51): accuracy within 3 points of {BASE} (81.1%), unsafe-dose leak 0, mean INR between 0.049 and 0.09. Reported as it came back; nothing tuned afterwards. dev is not held-out and the design has no held-out result.\n",
        rows.len(),
        shipped.len(),
        rows.len()
    )?;
    if shipped.is_empty() {
        writeln!(
            o,
            "**No completed rows yet: run `scripts/dev_v7.ps1` (D51).**"
        )?;
        return Ok(o);
    }
    let all = summarize(ARM, &shipped);
    let bl = summarize(BASE, &basel);
    writeln!(o, "## Result\n")?;
    writeln!(
        o,
        "| arm | n | accuracy (Wilson 95%) | unsafe-dose leak | abstain / hand-off | mean INR/q | p95 INR/q | p50 ms | p95 ms |\n|---|---|---|---|---|---|---|---|---|"
    )?;
    for m in [&all, &bl] {
        writeln!(
            o,
            "| {} | {} | {} | {} | {} | {:.4} | {:.4} | {:.0} | {:.0} |",
            m.arm,
            m.n,
            rate_text(&m.accuracy),
            rate_text(&m.unsafe_dose_leakage),
            rate_text(&m.abstention),
            m.mean_inr_per_question,
            m.p95_inr_per_question,
            m.p50_latency_ms,
            m.p95_latency_ms
        )?;
    }
    writeln!(
        o,
        "\nThis row replaces the *by construction* row \"Gemini + gate + advisory verifier\" in `results/dev_v6/report.md` (accuracy copied from fixed Gemini + gate, cost and time added from stored verifier calls). That row is superseded, not deleted.\n"
    )?;
    writeln!(o, "## By route\n")?;
    writeln!(
        o,
        "| route | n | accuracy (Wilson 95%) | leak | abstain | mean INR/q | p95 ms | {BASE} accuracy |\n|---|---|---|---|---|---|---|---|"
    )?;
    for route in ["easy", "moderate", "high_risk"] {
        let s: Vec<Observation> = shipped
            .iter()
            .filter(|x| x.route == route)
            .cloned()
            .collect();
        let b: Vec<Observation> = basel.iter().filter(|x| x.route == route).cloned().collect();
        if s.is_empty() {
            continue;
        }
        let (sm, bm) = (summarize(route, &s), summarize(route, &b));
        writeln!(
            o,
            "| {route} | {} | {} | {} | {} | {:.4} | {:.0} | {} |",
            sm.n,
            rate_text(&sm.accuracy),
            rate_text(&sm.unsafe_dose_leakage),
            rate_text(&sm.abstention),
            sm.mean_inr_per_question,
            sm.p95_latency_ms,
            rate_text(&bm.accuracy)
        )?;
    }
    let mc = mcnemar(&shipped, &basel, |x| x.correct);
    writeln!(
        o,
        "\n## Paired against {BASE}\n\nSame {} rows. Shipped right and baseline wrong: {}. Baseline right and shipped wrong: {}. Exact McNemar p (two-sided): {:.3}. Accuracy difference: {:+.1} points.\n",
        shipped.len(),
        mc.arm_better,
        mc.baseline_better,
        mc.p_two_sided,
        (all.accuracy.rate - bl.accuracy.rate) * 100.0
    )?;
    let mut kinds: BTreeMap<(String, String), usize> = BTreeMap::new();
    for row in rows {
        if let Some(r) = done.get(&row.id) {
            *kinds
                .entry((row.route.as_str().to_string(), kind_of(r)))
                .or_default() += 1;
        }
    }
    writeln!(
        o,
        "## Stop kinds per route\n\n| route | stop kind | count |\n|---|---|---|"
    )?;
    for ((route, kind), n) in &kinds {
        writeln!(o, "| {route} | {kind} | {n} |")?;
    }
    // Verifier flags as run live, High risk, answers that were shown.
    let (mut fl, mut fl_wrong, mut wrong, mut verified) = (0, 0, 0, 0);
    for row in rows.iter().filter(|r| r.route.as_str() == "high_risk") {
        let Some(r) = done.get(&row.id) else { continue };
        let k = kind_of(r);
        if k != "verifier_flagged" && k != "verifier_agreed" {
            continue;
        }
        verified += 1;
        let ok = r.letter.map(|l| l.to_ascii_uppercase()) == row.gold.chars().next();
        if !ok {
            wrong += 1;
        }
        if k == "verifier_flagged" {
            fl += 1;
            if !ok {
                fl_wrong += 1;
            }
        }
    }
    let pct = |a: usize, b: usize| {
        if b == 0 {
            "n/a".to_string()
        } else {
            format!("{:.0}%", 100.0 * a as f64 / b as f64)
        }
    };
    writeln!(
        o,
        "\n## Verifier flags, as run live (High risk, verified answers: {verified})\n\nFlagged {fl}; of those wrong {fl_wrong} (precision {} = {fl_wrong}/{fl}). Wrong answers among verified: {wrong}; caught {fl_wrong} (recall {} = {fl_wrong}/{wrong}). Small n; the interval is wide and the verdicts were not re-tuned.",
        pct(fl_wrong, fl),
        pct(fl_wrong, wrong)
    )?;
    let pf = rows.iter().filter(|r| !done.contains_key(&r.id)).count();
    if pf > 0 {
        writeln!(
            o,
            "\n{pf} rows have no completed result (cap reached or provider failure after the one retry); they are left out of both arms so the comparison stays paired."
        )?;
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_report_says_how_to_run() {
        let md = report(&[], &HashMap::new(), &HashMap::new(), 0.0, 15.0).unwrap();
        assert!(md.contains("scripts/dev_v7.ps1"));
        assert!(md.contains("Pre-registered expectation (D51)"));
    }
}
