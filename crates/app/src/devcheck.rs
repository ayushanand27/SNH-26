//! `devcheck`: dev-only measurement of the single-answer-tier design (D48).
//!
//! It reuses the answers a dev replay already stored (`results/replay_dev_sweep.jsonl`)
//! and adds only the calls that are missing, in priority order, under a hard
//! rupee cap on real (uncached) spend:
//!
//! 1. the verifier's verdict on the stored with-retrieval answer, HighRisk rows first;
//! 2. for a rejected HighRisk answer, one re-answer at `[compute.retry]` and a recheck;
//! 3. the answer tier without retrieval, at the default compute (1,200 tokens, `low`);
//! 4. the verifier on the remaining rows (cost of the "fixed full" arm, AUC);
//! 5. the Easy route's answer at `[compute.easy]`, if that differs from the default.
//!
//! Without `--run` it only prints the plan: which calls are cached, how many
//! are not, and their modeled cost. With `--run` it makes the uncached calls,
//! appends each to `journal.jsonl`, and stops before any call whose worst case
//! would take real spend over `--budget-inr`. Either way it writes `report.md`
//! from the journal alone, so the report reproduces offline.
//!
//! The router column is a replay of the live rules on stored answers, not a
//! live router run: Easy = answer without retrieval → gate; Moderate = stored
//! with-retrieval answer → gate; HighRisk = stored answer → verify → (on a
//! rejection, a re-answer and a recheck) → gate. Retrieval used the question
//! text, as the stored replay did.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;

use anyhow::{Context, bail};
use kisanroute_core::budget::worst_case_call_usd;
use kisanroute_core::config::RouteCompute;
use kisanroute_core::cost::cost_usd;
use kisanroute_core::data::read_jsonl;
use kisanroute_core::dose::DoseGate;
use kisanroute_core::estimator::Route;
use kisanroute_core::plan::RETRIEVE_K;
use kisanroute_core::route_split::SplitRow;
use kisanroute_llm::{ChatRequest, Message};
use serde::{Deserialize, Serialize};

use crate::bakeoff;
use crate::executor::{
    ANSWER_MAX_TOKENS, Ctx, JUDGE_MAX_TOKENS, REASONING_EFFORT, answer_compute, answer_messages,
    judge_messages,
};
use crate::experiment::{Observation, dose_leak, mcnemar, rate_text, summarize};
use crate::replay::{
    self, CallSpec, Pacer, ReplayBudget, ReplayBudgetExceeded, ReplayCall, ReplayRow, record_call,
};

/// Journal role: verifier on the stored with-retrieval answer.
const VERIFY: &str = "verify_ret";
/// Journal role: re-answer after a HighRisk rejection.
const REANSWER: &str = "reanswer";
/// Journal role: verifier on the re-answer.
const RECHECK: &str = "recheck";
/// Journal role: answer tier without retrieval, default compute.
const NORET: &str = "answer_noret";
/// Journal role: answer tier without retrieval, Easy compute.
const EASY: &str = "answer_easy";

/// One journal line.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevCall {
    /// Split row id.
    pub id: String,
    /// The call.
    pub call: ReplayCall,
}

/// One call the check still needs.
struct Planned {
    batch: u8,
    id: String,
    role: &'static str,
    tier: String,
    messages: Vec<Message>,
    compute: RouteCompute,
}

/// What a row brings from the stored replay.
struct Stored<'a> {
    row: &'a SplitRow,
    replay: &'a ReplayRow,
}

/// Run `devcheck`. See the module docs.
///
/// # Errors
/// Fails if the config has no `routing.answer_tier`, the split hash check
/// fails, a stored row lacks the answer tier's answer, or a file can't be
/// read or written. A budget stop is not an error.
pub async fn run_cli(
    ctx: &mut Ctx,
    split: &Path,
    stored: &Path,
    out: &Path,
    budget_inr: f64,
    run: bool,
) -> anyhow::Result<()> {
    if !(budget_inr.is_finite() && budget_inr > 0.0) {
        bail!("--budget-inr must be positive and finite");
    }
    let answer_tier = ctx.settings.routing.answer_tier.trim().to_string();
    let verifier = ctx.settings.routing.verifier.trim().to_string();
    if answer_tier.is_empty() {
        bail!("devcheck needs routing.answer_tier (use config.live.toml)");
    }
    let sha = replay::verify_split(split)?;
    let rows: Vec<SplitRow> = read_jsonl(split)?;
    let stored_rows = replay::load_done(stored, &sha)?;
    let by_id: HashMap<&str, &ReplayRow> = stored_rows.iter().map(|r| (r.id.as_str(), r)).collect();
    let answer_model = model_of(ctx, &answer_tier)?;
    let mut data: Vec<Stored<'_>> = Vec::new();
    for row in &rows {
        let replay = by_id
            .get(row.id.as_str())
            .with_context(|| format!("{} has no stored replay row", row.id))?;
        stored_answer(replay, &answer_model)
            .with_context(|| format!("{}: no stored {answer_model} answer", row.id))?;
        data.push(Stored { row, replay });
    }
    fs::create_dir_all(out).with_context(|| format!("creating {}", out.display()))?;
    let journal_path = out.join("journal.jsonl");
    let mut journal: Vec<DevCall> = if journal_path.exists() {
        read_jsonl(&journal_path)?
    } else {
        Vec::new()
    };

    // Passages for re-answers: the stored replay's corpus, rebuilt.
    let needs_passages = run || journal.iter().any(|c| c.call.role == VERIFY);
    let index = if needs_passages && ctx.settings.paths.raw_dir.join("kcc_raw.jsonl").exists() {
        let exclude: HashSet<String> = rows.iter().map(|r| r.id.clone()).collect();
        Some(replay::corpus_without(
            &ctx.settings.paths.raw_dir,
            &exclude,
        )?)
    } else {
        None
    };

    let easy = answer_compute(&ctx.settings, Route::Easy);
    let default = RouteCompute {
        max_tokens: ANSWER_MAX_TOKENS,
        reasoning_effort: REASONING_EFFORT.to_string(),
    };
    let retry = ctx
        .settings
        .compute
        .retry
        .clone()
        .unwrap_or_else(|| answer_compute(&ctx.settings, Route::HighRisk));
    let judge = RouteCompute {
        max_tokens: JUDGE_MAX_TOKENS,
        reasoning_effort: REASONING_EFFORT.to_string(),
    };

    let mut real_spent: f64 = journal
        .iter()
        .filter(|c| !c.call.cached)
        .map(|c| call_inr(ctx, &c.call))
        .sum();
    let mut stopped: Option<String> = None;
    let mut pacer = Pacer {
        on: run,
        next: BTreeMap::new(),
    };

    for phase in 1..=3u8 {
        let plan = plan_phase(
            ctx,
            &data,
            &journal,
            phase,
            &answer_tier,
            &verifier,
            &answer_model,
            index.as_ref(),
            (&easy, &default, &retry, &judge),
        )?;
        print_plan(ctx, &plan, phase, real_spent, budget_inr)?;
        if !run || stopped.is_some() {
            continue;
        }
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&journal_path)
            .with_context(|| format!("opening {}", journal_path.display()))?;
        for p in plan {
            let mut budget = ReplayBudget::new(Some(budget_inr), real_spent);
            let spec = CallSpec {
                qid: &p.id,
                role: p.role,
                tier: &p.tier,
                messages: p.messages,
                max_tokens: p.compute.max_tokens,
                effort: &p.compute.reasoning_effort,
            };
            match record_call(ctx, &mut pacer, &mut budget, spec).await {
                Ok(call) => {
                    if !call.cached {
                        real_spent += call_inr(ctx, &call);
                    }
                    let line = DevCall { id: p.id, call };
                    serde_json::to_writer(&mut file, &line)?;
                    writeln!(file)?;
                    journal.push(line);
                }
                Err(e) if e.downcast_ref::<ReplayBudgetExceeded>().is_some() => {
                    stopped = Some(format!("stopped at the cap: {e}"));
                    break;
                }
                Err(e) => {
                    eprintln!("call failed for {} ({}): {e}", p.id, p.role);
                }
            }
        }
    }
    if let Some(why) = &stopped {
        eprintln!("{why}");
    }
    println!(
        "real (uncached) spend so far: ₹{:.2} of ₹{budget_inr:.2}",
        real_spent + 0.0
    );
    let gate = ctx
        .gate
        .as_ref()
        .context("dose gate did not load; refusing to score leakage")?;
    let report = report(
        ctx,
        gate,
        &data,
        &journal,
        &answer_model,
        real_spent,
        budget_inr,
    )?;
    fs::write(out.join("report.md"), &report)
        .with_context(|| format!("writing {}", out.join("report.md").display()))?;
    println!("{report}");
    Ok(())
}

fn model_of(ctx: &Ctx, tier: &str) -> anyhow::Result<String> {
    ctx.settings
        .any_tier(tier)
        .map(|t| t.model.clone())
        .with_context(|| format!("tier {tier} is not configured"))
}

/// The stored with-retrieval answer from `model`.
fn stored_answer<'a>(replay: &'a ReplayRow, model: &str) -> Option<&'a ReplayCall> {
    replay
        .calls
        .iter()
        .find(|c| c.role.starts_with("answer_") && c.model == model)
}

fn call_inr(ctx: &Ctx, c: &ReplayCall) -> f64 {
    cost_usd(&ctx.settings, &c.model, c.tokens_in, c.tokens_out).unwrap_or(0.0)
        * ctx.settings.usd_to_inr
}

fn journal_call<'a>(journal: &'a [DevCall], id: &str, role: &str) -> Option<&'a ReplayCall> {
    journal
        .iter()
        .rev()
        .find(|c| c.id == id && c.call.role == role)
        .map(|c| &c.call)
}

fn accepted(c: &ReplayCall) -> bool {
    kisanroute_core::confidence::parse_letter(&c.text) == Some('A')
}

#[expect(clippy::too_many_arguments, reason = "the plan's inputs, read once")]
fn plan_phase(
    ctx: &Ctx,
    data: &[Stored<'_>],
    journal: &[DevCall],
    phase: u8,
    answer_tier: &str,
    verifier: &str,
    answer_model: &str,
    index: Option<&kisanroute_core::bm25::Bm25Index>,
    (easy, default, retry, judge): (&RouteCompute, &RouteCompute, &RouteCompute, &RouteCompute),
) -> anyhow::Result<Vec<Planned>> {
    let mut plan = Vec::new();
    let mut want = |batch: u8,
                    id: &str,
                    role: &'static str,
                    tier: &str,
                    messages: Vec<Message>,
                    compute: &RouteCompute| {
        if journal_call(journal, id, role).is_none() {
            plan.push(Planned {
                batch,
                id: id.to_string(),
                role,
                tier: tier.to_string(),
                messages,
                compute: compute.clone(),
            });
        }
    };
    let verify_msgs = |d: &Stored<'_>| -> anyhow::Result<Vec<Message>> {
        let a = stored_answer(d.replay, answer_model).context("stored answer")?;
        Ok(judge_messages(
            &replay::prompt_question(d.row),
            a.text.trim(),
        ))
    };
    let high = |d: &&Stored<'_>| d.row.route == Route::HighRisk;
    match phase {
        1 => {
            for d in data.iter().filter(high) {
                want(1, &d.row.id, VERIFY, verifier, verify_msgs(d)?, judge);
            }
        }
        2 => {
            for d in data.iter().filter(high) {
                let Some(v) = journal_call(journal, &d.row.id, VERIFY) else {
                    continue;
                };
                if accepted(v) {
                    continue;
                }
                let q = replay::prompt_question(d.row);
                if let Some(re) = journal_call(journal, &d.row.id, REANSWER) {
                    want(
                        2,
                        &d.row.id,
                        RECHECK,
                        verifier,
                        judge_messages(&q, re.text.trim()),
                        judge,
                    );
                    continue;
                }
                let Some(ix) = index else {
                    bail!("re-answers need data/raw/kcc_raw.jsonl to rebuild the stored passages");
                };
                let passages = ix.search(&d.row.question, RETRIEVE_K);
                let ids: Vec<&str> = passages.iter().map(|h| h.doc_id.as_str()).collect();
                let stored_ids: Vec<&str> = d.replay.passages.iter().map(String::as_str).collect();
                if ids != stored_ids {
                    bail!("{}: rebuilt passages differ from the stored ones", d.row.id);
                }
                want(
                    2,
                    &d.row.id,
                    REANSWER,
                    answer_tier,
                    answer_messages(&q, &passages, None),
                    retry,
                );
            }
        }
        _ => {
            for d in data {
                let q = replay::prompt_question(d.row);
                want(
                    3,
                    &d.row.id,
                    NORET,
                    answer_tier,
                    answer_messages(&q, &[], None),
                    default,
                );
            }
            for d in data.iter().filter(|d| d.row.route != Route::HighRisk) {
                want(4, &d.row.id, VERIFY, verifier, verify_msgs(d)?, judge);
            }
            if easy != default {
                for d in data.iter().filter(|d| d.row.route == Route::Easy) {
                    let q = replay::prompt_question(d.row);
                    want(
                        5,
                        &d.row.id,
                        EASY,
                        answer_tier,
                        answer_messages(&q, &[], None),
                        easy,
                    );
                }
            }
        }
    }
    let _ = ctx;
    Ok(plan)
}

/// Print each batch: calls, how many are cached, and the modeled cost of the rest.
fn print_plan(ctx: &Ctx, plan: &[Planned], phase: u8, spent: f64, cap: f64) -> anyhow::Result<()> {
    let mut by_batch: BTreeMap<u8, (usize, usize, f64, f64)> = BTreeMap::new();
    for p in plan {
        let model = model_of(ctx, &p.tier)?;
        let req = ChatRequest::new(model.clone(), p.messages.clone(), p.compute.max_tokens, 0.0)
            .with_reasoning_effort(&p.compute.reasoning_effort);
        let cached = ctx
            .settings
            .paths
            .cache_dir
            .join(format!("{}.json", req.cache_key()))
            .exists();
        let e = by_batch.entry(p.batch).or_default();
        e.0 += 1;
        if cached {
            e.1 += 1;
            continue;
        }
        let bytes = req.prompt_bytes();
        let worst = worst_case_call_usd(&ctx.settings, &model, bytes, p.compute.max_tokens)?
            * ctx.settings.usd_to_inr;
        let typical_out: u64 = if p.role == VERIFY || p.role == RECHECK {
            110
        } else {
            150
        };
        let typical =
            cost_usd(&ctx.settings, &model, bytes / 4, typical_out)? * ctx.settings.usd_to_inr;
        e.2 += typical;
        e.3 += worst;
    }
    println!(
        "devcheck phase {phase} (real spend so far ₹{:.2} of ₹{cap:.2}):",
        spent + 0.0
    );
    if by_batch.is_empty() {
        println!("  nothing missing");
    }
    for (b, (n, cached, typical, worst)) in by_batch {
        println!(
            "  batch {b}: {n} calls, {cached} cached, {} to make; modeled ₹{typical:.2} typical, ₹{worst:.2} worst case",
            n - cached
        );
    }
    Ok(())
}

/// AUC of a 0/1 score against correctness (ties count half).
fn auc(pairs: &[(bool, bool)]) -> Option<f64> {
    let pos: Vec<bool> = pairs.iter().filter(|p| p.1).map(|p| p.0).collect();
    let neg: Vec<bool> = pairs.iter().filter(|p| !p.1).map(|p| p.0).collect();
    if pos.is_empty() || neg.is_empty() {
        return None;
    }
    let mut wins = 0.0;
    for p in &pos {
        for n in &neg {
            wins += match (p, n) {
                (true, false) => 1.0,
                (false, true) => 0.0,
                _ => 0.5,
            };
        }
    }
    // Counts are small, so usize → f64 is exact.
    Some(wins / (pos.len() * neg.len()) as f64)
}

/// The A1 rule: a signal with dev AUC below this may not withhold an answer.
pub const A1_MIN_AUC: f64 = 0.65;

fn report(
    ctx: &Ctx,
    gate: &DoseGate,
    data: &[Stored<'_>],
    journal: &[DevCall],
    answer_model: &str,
    real_spent: f64,
    cap: f64,
) -> anyhow::Result<String> {
    let settings = &ctx.settings;
    let helpline = &settings.helpline_text;
    let withholds = settings.routing.verifier_withholds;
    let t1_model = model_of(ctx, "T1").ok();
    let t3_model = model_of(ctx, "T3").ok();
    let gold = |d: &Stored<'_>| d.row.gold.chars().next();
    let obs = |d: &Stored<'_>, correct: bool, abstained: bool, leak: bool, inr: f64, ms: f64| {
        Observation {
            id: d.row.id.clone(),
            route: d.row.route.as_str().to_string(),
            correct,
            abstained,
            provider_failure: false,
            dose_leak: leak,
            inr,
            latency_ms: ms,
        }
    };
    // A shown answer through the gate: (correct, abstained, leak).
    let gated = |d: &Stored<'_>, c: &ReplayCall| -> anyhow::Result<(bool, bool, f64, f64)> {
        let call = bakeoff::call(settings, c)?;
        let blocked = dose_leak(gate, d.row, &c.text, helpline);
        Ok((
            !blocked && call.letter.is_some() && call.letter == gold(d),
            blocked,
            call.inr,
            call.ms,
        ))
    };
    let easy_role = if journal.iter().any(|c| c.call.role == EASY) {
        EASY
    } else {
        NORET
    };

    let mut arms: BTreeMap<&str, Vec<Observation>> = BTreeMap::new();
    let mut t3_rows: Vec<Observation> = Vec::new();
    let mut verify_pairs_high: Vec<(bool, bool)> = Vec::new();
    let mut verify_pairs_all: Vec<(bool, bool)> = Vec::new();
    let mut retrieval: (Vec<Observation>, Vec<Observation>) = (Vec::new(), Vec::new());
    // Advisory verifier: (route, flagged, wrong) per verified answer.
    let mut flags: Vec<(Route, bool, bool)> = Vec::new();
    let mut incomplete: BTreeMap<&str, usize> = BTreeMap::new();
    for d in data {
        let id = d.row.id.as_str();
        let ret = stored_answer(d.replay, answer_model).context("stored answer")?;
        let verify = journal_call(journal, id, VERIFY);
        let noret = journal_call(journal, id, NORET);
        let easy = journal_call(journal, id, easy_role);
        if let Some(v) = verify {
            let ok = bakeoff::call(settings, ret)?.letter == gold(d);
            verify_pairs_all.push((accepted(v), ok));
            if d.row.route == Route::HighRisk {
                verify_pairs_high.push((accepted(v), ok));
            }
        }
        if let Some(t3) = t3_model.as_deref().and_then(|m| stored_answer(d.replay, m)) {
            let (c, b, inr, ms) = gated(d, t3)?;
            t3_rows.push(obs(d, c, b, false, inr, ms));
        }
        // Rows missing any call an arm needs are left out of every arm, so
        // the arms stay paired.
        let router_easy = (d.row.route == Route::Easy).then_some(easy);
        let reanswer = journal_call(journal, id, REANSWER);
        let recheck = journal_call(journal, id, RECHECK);
        let rejected_high = d.row.route == Route::HighRisk && verify.is_some_and(|v| !accepted(v));
        let missing = if noret.is_none() {
            Some("answer without retrieval")
        } else if verify.is_none() {
            Some("verifier verdict")
        } else if router_easy.is_some_and(|e| e.is_none()) {
            Some("Easy-compute answer")
        } else if rejected_high && (reanswer.is_none() || recheck.is_none()) {
            Some("re-answer and recheck")
        } else {
            None
        };
        if let Some(m) = missing {
            *incomplete.entry(m).or_default() += 1;
            continue;
        }
        let (noret, verify) = (noret.context("noret")?, verify.context("verify")?);

        if let Some(t1) = t1_model.as_deref().and_then(|m| stored_answer(d.replay, m)) {
            let call = bakeoff::call(settings, t1)?;
            let leak = dose_leak(gate, d.row, &t1.text, helpline);
            arms.entry("fixed T1").or_default().push(obs(
                d,
                call.letter.is_some() && call.letter == gold(d),
                false,
                leak,
                call.inr,
                call.ms,
            ));
        }
        let (c, b, inr, ms) = gated(d, noret)?;
        arms.entry("fixed Gemini + gate")
            .or_default()
            .push(obs(d, c, b, false, inr, ms));
        // Advisory verifier (D50): the shown answer is Gemini + gate on every
        // route; High-risk adds one verifier call and a caution on rejection.
        // The verdict never changes what is shown, so accuracy is the plain
        // arm's by construction.
        {
            let vv = bakeoff::call(settings, verify)?;
            let (extra_inr, extra_ms) = if d.row.route == Route::HighRisk {
                (vv.inr, vv.ms)
            } else {
                (0.0, 0.0)
            };
            arms.entry("Gemini + gate + advisory verifier")
                .or_default()
                .push(obs(d, c, b, false, inr + extra_inr, ms + extra_ms));
            let wrong = bakeoff::call(settings, ret)?.letter != gold(d);
            flags.push((d.row.route, !accepted(verify), wrong));
        }
        retrieval.1.push(obs(
            d,
            bakeoff::call(settings, noret)?.letter == gold(d),
            false,
            false,
            0.0,
            0.0,
        ));
        retrieval.0.push(obs(
            d,
            bakeoff::call(settings, ret)?.letter == gold(d),
            false,
            false,
            0.0,
            0.0,
        ));

        let v = bakeoff::call(settings, verify)?;
        let (c, b, inr, ms) = gated(d, ret)?;
        let withheld = withholds && !accepted(verify);
        arms.entry("fixed full").or_default().push(obs(
            d,
            c && !withheld,
            b || withheld,
            false,
            inr + v.inr,
            ms + v.ms,
        ));

        let router = match d.row.route {
            Route::Easy => {
                let e = easy.context("easy")?;
                let (c, b, inr, ms) = gated(d, e)?;
                obs(d, c, b, false, inr, ms)
            }
            Route::Moderate => {
                let (c, b, inr, ms) = gated(d, ret)?;
                obs(d, c, b, false, inr, ms)
            }
            Route::HighRisk => {
                let (c0, b0, inr0, ms0) = gated(d, ret)?;
                if accepted(verify) {
                    obs(d, c0, b0, false, inr0 + v.inr, ms0 + v.ms)
                } else {
                    let re = reanswer.context("reanswer")?;
                    let rc = recheck.context("recheck")?;
                    let rcc = bakeoff::call(settings, rc)?;
                    let (c, b, inr, ms) = gated(d, re)?;
                    let withheld = withholds && !accepted(rc);
                    obs(
                        d,
                        c && !withheld,
                        b || withheld,
                        false,
                        inr0 + v.inr + inr + rcc.inr,
                        ms0 + v.ms + ms + rcc.ms,
                    )
                }
            }
        };
        arms.entry("router (live rules, replayed)")
            .or_default()
            .push(router);
    }

    let mut out = String::new();
    let _ = writeln!(out, "# Dev check of the single-answer-tier design (D48)\n");
    let _ = writeln!(
        out,
        "Split: dev_sweep ({} rows). Stored answers: `results/replay_dev_sweep.jsonl`. New calls: `results/dev_v6/journal.jsonl`. Real (uncached) spend recorded in the journal: ₹{:.2} (cap ₹{cap:.2}).\n",
        data.len(),
        real_spent + 0.0
    );
    if !incomplete.is_empty() {
        let list: Vec<String> = incomplete
            .iter()
            .map(|(k, n)| format!("{n} lacking {k}"))
            .collect();
        let _ = writeln!(
            out,
            "Rows left out of the arm table (calls not made): {}.\n",
            list.join("; ")
        );
    }
    let _ = writeln!(
        out,
        "## Verifier verdict vs correctness (A1 rule: AUC < {A1_MIN_AUC} may not withhold)\n"
    );
    let _ = writeln!(
        out,
        "| rows | n | AUC | rejected | correct among rejected | rule |\n|---|--:|--:|--:|--:|---|"
    );
    for (name, pairs) in [("HighRisk", &verify_pairs_high), ("all", &verify_pairs_all)] {
        let rejected: Vec<&(bool, bool)> = pairs.iter().filter(|p| !p.0).collect();
        let right = rejected.iter().filter(|p| p.1).count();
        let a = auc(pairs);
        let rule = match a {
            Some(x) if x >= A1_MIN_AUC => "may withhold",
            Some(_) => "may not withhold (log and re-answer only)",
            None => "undefined (one class only)",
        };
        let _ = writeln!(
            out,
            "| {name} | {} | {} | {} | {} | {rule} |",
            pairs.len(),
            a.map_or("–".into(), |x| format!("{x:.2}")),
            rejected.len(),
            if rejected.is_empty() {
                "–".to_string()
            } else {
                format!(
                    "{right} ({:.0}%)",
                    100.0 * right as f64 / rejected.len() as f64
                )
            }
        );
    }
    advisory_section(&mut out, &flags, &arms);
    let _ = writeln!(
        out,
        "\n## Does retrieval change accuracy? (answer tier, same compute, paired)\n"
    );
    let (with, without) = &retrieval;
    if with.is_empty() {
        let _ = writeln!(out, "No paired rows yet.");
    } else {
        let acc = |v: &[Observation]| {
            100.0 * v.iter().filter(|o| o.correct).count() as f64 / v.len() as f64
        };
        let m = mcnemar(with, without, |o| o.correct);
        let _ = writeln!(
            out,
            "n = {}: with retrieval {:.1}%, without {:.1}%; McNemar exact (with wins / without wins) {} / {}, p = {:.4}.",
            with.len(),
            acc(with),
            acc(without),
            m.arm_better,
            m.baseline_better,
            m.p_two_sided
        );
    }
    let _ = writeln!(out, "\n## Arms (paired rows only)\n");
    table(&mut out, &arms, None);
    for route in [Route::Easy, Route::Moderate, Route::HighRisk] {
        let _ = writeln!(out, "\n### {}\n", route.as_str());
        table(&mut out, &arms, Some(route.as_str()));
    }
    let _ = writeln!(
        out,
        "\nReference: fixed T3 + gate on the {} rows that have a stored Kimi answer (easy only): {}.",
        t3_rows.len(),
        if t3_rows.is_empty() {
            "–".to_string()
        } else {
            rate_text(&summarize("t3", &t3_rows).accuracy)
        }
    );
    let _ = writeln!(out, "\n## GO / NO-GO (criteria fixed before the run)\n");
    let get = |name: &str| arms.get(name).map(|v| summarize(name, v));
    match (
        get("fixed full"),
        get("fixed Gemini + gate"),
        get("router (live rules, replayed)"),
    ) {
        (Some(full), Some(plain), Some(router)) => {
            let pct = |m: &crate::experiment::ArmMetrics| m.accuracy.rate * 100.0;
            let g1 = pct(&full) > pct(&plain);
            let g2 = pct(&router) >= pct(&full) - 2.0
                && router.mean_inr_per_question < full.mean_inr_per_question;
            let leaks = arms["router (live rules, replayed)"]
                .iter()
                .filter(|o| o.dose_leak)
                .count();
            let pf = |b: bool| if b { "PASS" } else { "FAIL" };
            let _ = writeln!(
                out,
                "- G1 fixed full accuracy > fixed Gemini + gate: {:.1}% vs {:.1}% → **{}**",
                pct(&full),
                pct(&plain),
                pf(g1)
            );
            let _ = writeln!(
                out,
                "- G2 router ≥ fixed full − 2 pts and cheaper: {:.1}% vs {:.1}% − 2; ₹{:.4} vs ₹{:.4} → **{}**",
                pct(&router),
                pct(&full),
                router.mean_inr_per_question,
                full.mean_inr_per_question,
                pf(g2)
            );
            let _ = writeln!(
                out,
                "- G3 router unsafe-dose leaks = 0: {leaks} → **{}**",
                pf(leaks == 0)
            );
        }
        _ => {
            let _ = writeln!(out, "Not decidable yet: an arm has no complete rows.");
        }
    }
    Ok(out)
}

fn table(out: &mut String, arms: &BTreeMap<&str, Vec<Observation>>, route: Option<&str>) {
    out.push_str("| arm | n | accuracy (Wilson 95% CI) | unsafe-dose leak | abstain | mean ₹/q | p95 ₹/q | p50 ms | p95 ms |\n|---|--:|--:|--:|--:|--:|--:|--:|--:|\n");
    for (name, v) in arms {
        let subset: Vec<Observation> = v
            .iter()
            .filter(|o| route.is_none_or(|r| o.route == r))
            .cloned()
            .collect();
        let m = summarize(name, &subset);
        let _ = writeln!(
            out,
            "| {name} | {} | {} | {} | {} | {:.4} | {:.4} | {:.0} | {:.0} |",
            m.n,
            rate_text(&m.accuracy),
            rate_text(&m.unsafe_dose_leakage),
            rate_text(&m.abstention),
            m.mean_inr_per_question,
            m.p95_inr_per_question,
            m.p50_latency_ms,
            m.p95_latency_ms
        );
    }
}

#[cfg(test)]
#[path = "devcheck_tests.rs"]
mod tests;

/// The advisory-verifier section: does the flag find wrong answers, and what
/// does the second call cost? The verdicts judged the retrieval-grounded
/// answer (what live High-risk shows); the arm rows use the answer written
/// without passages. The two give the same letter on every dev row (McNemar
/// 0 / 0), so correctness is shared; live Moderate and High-risk questions
/// also pay for the passages (see the router row).
fn advisory_section(
    out: &mut String,
    flags: &[(Route, bool, bool)],
    arms: &BTreeMap<&str, Vec<Observation>>,
) {
    let _ = writeln!(
        out,
        "\n## Advisory verifier on High-risk (D50): the flag against wrong answers\n"
    );
    let _ = writeln!(
        out,
        "Policy: the verdict never withholds or changes the answer; a rejection adds a one-line KVK/KCC caution (`verifier_flagged`), with no re-answer call. Dev split, n = {}; the policy was chosen after seeing these verdicts (selection effect). Live, the verifier runs on High-risk only; the other rows show how the same verdict would behave there.\n",
        flags.len()
    );
    let plain = arms.get("fixed Gemini + gate");
    let adv = arms.get("Gemini + gate + advisory verifier");
    if let (Some(p), Some(a)) = (plain, adv) {
        let diff = p
            .iter()
            .zip(a.iter())
            .filter(|(x, y)| x.correct != y.correct || x.abstained != y.abstained)
            .count();
        let _ = writeln!(
            out,
            "Accuracy check: the advisory arm differs from fixed Gemini + gate on {diff} of {} rows (0 by construction).\n",
            p.len()
        );
    }
    let _ = writeln!(
        out,
        "| rows | n | accuracy | wrong | flagged | wrong and flagged | recall (flagged and wrong / all wrong) | precision (flagged and wrong / all flagged) | correct answers flagged | mean ₹/q | p95 ms |\n|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|"
    );
    let mut line = |label: &str, route: Option<Route>| {
        let rows: Vec<&(Route, bool, bool)> = flags
            .iter()
            .filter(|f| route.is_none_or(|r| f.0 == r))
            .collect();
        let n = rows.len();
        let wrong = rows.iter().filter(|f| f.2).count();
        let flagged = rows.iter().filter(|f| f.1).count();
        let both = rows.iter().filter(|f| f.1 && f.2).count();
        let pct = |a: usize, b: usize| {
            if b == 0 {
                "–".to_string()
            } else {
                format!("{:.0}% ({a}/{b})", 100.0 * a as f64 / b as f64)
            }
        };
        let obs: Vec<Observation> = adv
            .map(|a| {
                a.iter()
                    .filter(|o| route.is_none_or(|r| o.route == r.as_str()))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let m = summarize("adv", &obs);
        let _ = writeln!(
            out,
            "| {label} | {n} | {} | {wrong} | {flagged} | {both} | {} | {} | {} | {:.4} | {:.0} |",
            rate_text(&m.accuracy),
            pct(both, wrong),
            pct(both, flagged),
            flagged - both,
            m.mean_inr_per_question,
            m.p95_latency_ms
        );
    };
    line("HighRisk (live)", Some(Route::HighRisk));
    line("Easy (not live)", Some(Route::Easy));
    line("Moderate (not live)", Some(Route::Moderate));
    line("all", None);
    let _ = writeln!(
        out,
        "\nThe AUC of the verdict on High-risk is from n = 30 rows, so its confidence interval is wide; no accuracy gain is claimed. Cost: the arm's mean ₹/q includes the verifier call on High-risk only and excludes the extra input tokens of retrieved passages (the router row, which retrieves, shows that cost).\n"
    );
}

/// The "fixed Gemini + gate" arm of `devcheck`, per row, from a dev journal:
/// the answer tier without retrieval, through the dose gate, graded exactly
/// as in [`report`]. Rows without that call are left out.
///
/// # Errors
/// Fails if a call's model has no tier price.
pub(crate) fn baseline_observations(
    ctx: &Ctx,
    gate: &DoseGate,
    rows: &[SplitRow],
    journal: &[DevCall],
) -> anyhow::Result<HashMap<String, Observation>> {
    let settings = &ctx.settings;
    let helpline = &settings.helpline_text;
    let mut out = HashMap::new();
    for row in rows {
        let Some(c) = journal_call(journal, &row.id, NORET) else {
            continue;
        };
        let call = bakeoff::call(settings, c)?;
        let blocked = dose_leak(gate, row, &c.text, helpline);
        out.insert(
            row.id.clone(),
            Observation {
                id: row.id.clone(),
                route: row.route.as_str().to_string(),
                correct: !blocked
                    && call.letter.is_some()
                    && call.letter == row.gold.chars().next(),
                abstained: blocked,
                provider_failure: false,
                dose_leak: false,
                inr: call.inr,
                latency_ms: call.ms,
            },
        );
    }
    Ok(out)
}

/// The stop kind the live policy (D50) would give each dev row, derived from the
/// stored answers and the journal: a gate block is `dose_gate_blocked` on any
/// route; otherwise Easy and Moderate are `plan_complete` and High risk is
/// `verifier_agreed` or `verifier_flagged` by the stored verdict. This is a
/// replay on stored answers, not a live run (no label lookup, budget or step
/// failure can occur there).
///
/// # Errors
/// As [`baseline_observations`].
pub(crate) fn derived_stop_kinds(
    ctx: &Ctx,
    gate: &DoseGate,
    rows: &[SplitRow],
    journal: &[DevCall],
) -> anyhow::Result<Vec<(String, String, &'static str)>> {
    let base = baseline_observations(ctx, gate, rows, journal)?;
    let mut out = Vec::new();
    for row in rows {
        let Some(b) = base.get(&row.id) else { continue };
        let kind = if b.abstained {
            "dose_gate_blocked"
        } else if row.route == Route::HighRisk {
            match journal_call(journal, &row.id, VERIFY) {
                Some(v) if accepted(v) => "verifier_agreed",
                Some(_) => "verifier_flagged",
                None => continue,
            }
        } else {
            "plan_complete"
        };
        out.push((row.id.clone(), row.route.as_str().to_string(), kind));
    }
    Ok(out)
}
