//! The `calibrated` policy, live: T1 ‖ T3, a second model family when the
//! vote is not trusted enough, or abstain to the Kisan Call Centre.
//!
//! # Same decision as the bakeoff, on free text
//! The offline policy ([`crate::calibrated`]) compares MCQ letters. A farmer
//! question has no letters, so the vote is read by a **compare** call on the
//! cheapest tier (T1): "do these answers give the same main advice?" (A/B),
//! and, when DS is asked, "which answer does the third one agree with?"
//! (A = answer 1, B = answer 2, C = neither). The compare call does not judge
//! which answer is right; it only places the question in a cell. The cell's
//! probability `p` comes from `data/calibrated_cells_dev_v2.json` (fitted on
//! dev_v2 MCQs by `fit-calibrated`), and the threshold is τ = λ / (1 + λ) by
//! route (easy 0.50, moderate 0.67, high-risk 0.80), exactly as offline.
//!
//! Caveat, stated in every trace: the cells were measured on MCQ letter
//! agreement. That free-text agreement read by a compare call carries the
//! same probabilities is an assumption that has not been measured.
//!
//! # Steps
//! 1. Input guard (refusals cost no call), retrieve passages.
//! 2. T3 answers, T1 answers (same prompt), T1 compares → `agree` / `split`.
//! 3. `p(stage 1) ≥ τ`: show T3's answer. Else DS answers and T1 compares →
//!    stage-2 cell; `p ≥ τ` shows the agreed answer, else abstain (KCC).
//! 4. The dose gate runs on whatever is shown, always, then the shared
//!    [`super::finalize`] (final confidence, output guard, abstain).
//!
//! The second opinion must really be the second family: if its call is
//! served by anything else (Ollama fallback), the policy abstains.
//!
//! # Cost
//! On test_v2 (180 MCQs) calibrated cost ₹56.58 per 1,000 questions against
//! ₹13.23 for fixed T3 (4.3×), mean 3,489 ms against 644 ms. The live
//! version adds one or two cheap compare calls. [`COST_NOTE`] says so in the
//! trace.

use std::path::Path;
use std::time::Instant;

use kisanroute_core::Settings;
use kisanroute_core::bm25::Hit;
use kisanroute_core::confidence::parse_letter;
use kisanroute_core::estimator::{Estimate, estimate};
use kisanroute_core::guard::{
    ABSTAIN_MESSAGE, AbstainReason, Abstention, InputVerdict, check_input,
};
use kisanroute_core::plan::{Node, NodeKind, Plan, call_estimate_inr, escalation_ladder};
use kisanroute_llm::Message;
use serde::Serialize;

use super::{
    ANSWER_MAX_TOKENS, Ctx, JUDGE_MAX_TOKENS, Totals, Trace, TraceEvent, Walked, answer_messages,
    crop_in, elapsed_ms, finalize, finish, qid_for,
};
use crate::backend::{Backend, Mode, NoProvider, Provider};
use crate::calibrated::{CellsFile, STAGE1, STAGE2, lambda, tau};

/// What the trace says about cost, so it is not hidden.
pub const COST_NOTE: &str = "calibrated cost about 4.3x fixed T3 on test_v2 \
(Rs 56.58 vs 13.23 per 1,000 MCQs, mean 3,489 ms vs 644 ms), plus 1-2 compare calls live";

/// What the trace says about the transfer from MCQ cells to free text.
pub const TRANSFER_NOTE: &str = "cells fitted on dev_v2 MCQ letter agreement; \
free-text agreement is read by a T1 compare call (transfer not measured)";

// Retrieved passages per question: the routed plans' k.
use kisanroute_core::plan::RETRIEVE_K;

/// System prompt for a compare call: place, do not judge.
const SYSTEM_COMPARE: &str = "You compare pieces of advice given to Indian farmers. Do not judge \
which one is correct. Two answers give the same main advice if they recommend the same action, \
and the same chemical and dose if any. Give one short sentence of reason, then a final line \
exactly 'Answer: X'.";

/// The live policy's fitted cells and its second-opinion tier.
#[derive(Debug, Clone)]
pub struct LiveCalibrated {
    /// Fitted cells and where they came from.
    pub cells: CellsFile,
    /// The `[second_opinion.NAME]` tier asked at stage 2.
    pub ds_tier: String,
    /// Its model id.
    pub ds_model: String,
}

impl LiveCalibrated {
    /// Load the cells and check the second opinion can really be reached in
    /// `mode`. `Err` is the reason the policy is unavailable (fail closed).
    ///
    /// # Errors
    /// The reason, as text: missing or bad cells file, no
    /// `[second_opinion.NAME]` table, no key for it (live), or `--ollama`.
    pub fn load(
        settings: &Settings,
        backend: &Backend,
        mode: Mode,
        repo_root: &Path,
    ) -> Result<Self, String> {
        let name = settings.policy.second_opinion.trim().to_string();
        let Some(tier) = settings.second_opinion.get(&name) else {
            return Err(format!("config.toml has no [second_opinion.{name}] table"));
        };
        let path = repo_root.join(&settings.policy.calibrated_cells);
        let cells = CellsFile::read(&path).map_err(|e| format!("{e:#}"))?;
        match mode {
            Mode::Offline => {}
            Mode::OllamaOnly => {
                return Err("--ollama has no second model family to ask".into());
            }
            Mode::Live => match backend.provider_for(&tier.model) {
                Some(Provider::Ollama | Provider::Mock) | None => {
                    return Err(format!(
                        "second opinion {name} ({}) has no provider: set its key \
                         (DEEPSEEK_API_KEY for provider deepseek) in .env",
                        tier.model
                    ));
                }
                Some(_) => {}
            },
        }
        Ok(Self {
            cells,
            ds_tier: name,
            ds_model: tier.model.clone(),
        })
    }
}

/// The calibrated decision, recorded in the trace.
#[derive(Debug, Clone, Serialize)]
pub struct CalibratedStep {
    /// Split the cells were fitted on.
    pub fitted_on: String,
    /// Route label used for λ and τ.
    pub route: String,
    /// Cost of a wrong answer, in referrals.
    pub lambda: f64,
    /// Answer threshold λ / (1 + λ).
    pub tau: f64,
    /// `agree` or `split`, if the compare call ran.
    pub stage1_cell: Option<String>,
    /// Its probability.
    pub p1: Option<f64>,
    /// True if the second opinion was asked.
    pub ds_asked: bool,
    /// Stage-2 cell, if DS was asked and compared.
    pub stage2_cell: Option<String>,
    /// Its probability.
    pub p2: Option<f64>,
    /// `T3`, `T1` or `none` (abstained).
    pub shown_from: String,
    /// See [`COST_NOTE`].
    pub cost_note: String,
    /// See [`TRANSFER_NOTE`].
    pub transfer_note: String,
}

/// The plan drawn for a calibrated run (what may run; DS only on low p).
pub fn calibrated_plan(est: &Estimate, settings: &Settings, ds_tier: &str) -> Plan {
    let ladder = escalation_ladder(settings);
    let small = ladder.first().cloned().unwrap_or_default();
    let large = ladder.last().cloned().unwrap_or_default();
    let kinds = [
        (NodeKind::Retrieve { k: RETRIEVE_K }, vec![]),
        (
            NodeKind::Answer {
                tier: large.clone(),
            },
            vec![0],
        ),
        (
            NodeKind::Answer {
                tier: small.clone(),
            },
            vec![0],
        ),
        (
            NodeKind::Verify {
                tier: small.clone(),
            },
            vec![1, 2],
        ),
        (
            NodeKind::Answer {
                tier: ds_tier.to_string(),
            },
            vec![3],
        ),
        (
            NodeKind::Verify {
                tier: small.clone(),
            },
            vec![4],
        ),
        (NodeKind::DoseGate, vec![5]),
        (NodeKind::Stop, vec![6]),
    ];
    let nodes: Vec<Node> = kinds
        .into_iter()
        .enumerate()
        .map(|(id, (kind, deps))| Node { id, kind, deps })
        .collect();
    let budget_inr = [&large, &small, &small, ds_tier, &small]
        .iter()
        .map(|t| call_estimate_inr(settings, t))
        .sum();
    Plan {
        route: est.route,
        nodes,
        budget_inr,
        graph_decisions: Vec::new(),
    }
}

/// Compare prompt for stage 1: do T3 and T1 give the same advice?
fn compare_two(question: &str, t3: &str, t1: &str) -> Vec<Message> {
    vec![
        Message::system(SYSTEM_COMPARE),
        Message::user(format!(
            "Question: {question}\n\nAnswer 1: {t3}\n\nAnswer 2: {t1}\n\nDo answers 1 and 2 give \
             the same main advice? Options: A) yes, the same advice B) no, different advice"
        )),
    ]
}

/// Compare prompt for stage 2: which answer does the third agree with?
fn compare_three(question: &str, t3: &str, t1: &str, ds: &str) -> Vec<Message> {
    vec![
        Message::system(SYSTEM_COMPARE),
        Message::user(format!(
            "Question: {question}\n\nAnswer 1: {t3}\n\nAnswer 2: {t1}\n\nAnswer 3: {ds}\n\n\
             Which answer gives the same main advice as answer 3? Options: A) answer 1 \
             B) answer 2 C) neither"
        )),
    ]
}

/// Stage-2 cell index and which answer it shows (`true` = T3, `false` = T1).
fn stage2(agree: bool, letter: Option<char>) -> (usize, bool) {
    match (agree, letter) {
        (true, Some('A' | 'B')) => (0, true),
        (true, _) => (1, true),
        (false, Some('A')) => (2, true),
        (false, Some('B')) => (2, false),
        (false, _) => (3, true),
    }
}

/// Run the calibrated policy on `question`, after steps that already ran
/// (`pre`, e.g. a transcription), drawing `plan` in the trace.
///
/// # Errors
/// Fails if the policy is unavailable ([`Ctx::calibrated`] is `Err`), or as
/// [`super::run`]. An outage becomes the KCC message upstream.
pub async fn run(
    ctx: &Ctx,
    question: &str,
    plan: Option<Plan>,
    pre: Vec<TraceEvent>,
) -> anyhow::Result<Trace> {
    let started = Instant::now();
    let live = ctx
        .calibrated
        .as_ref()
        .map_err(|why| anyhow::anyhow!("policy calibrated is not available: {why}"))?;
    let est = estimate(question);
    let plan = plan.unwrap_or_else(|| calibrated_plan(&est, &ctx.settings, &live.ds_tier));
    let policy = "calibrated";
    // Node ids shift by one when a transcribe/describe node leads the plan.
    let off = usize::from(plan.nodes.first().is_some_and(|n| {
        matches!(
            n.kind,
            NodeKind::Transcribe { .. } | NodeKind::Describe { .. }
        )
    }));
    let checked = check_input(question);
    if let InputVerdict::Refuse { reason, message } = checked.verdict {
        let mut t = finish(
            &checked.normalised,
            policy.into(),
            est,
            plan,
            pre,
            message,
            None,
            None,
            false,
            format!("input guard refused ({})", reason.as_str()),
            Vec::new(),
            started,
        );
        t.input_refused = Some(reason.as_str().to_string());
        return Ok(t);
    }
    let question = checked.normalised.as_str();
    let qid = qid_for(question);
    let ladder = escalation_ladder(&ctx.settings);
    let small = ladder.first().cloned().unwrap_or_default();
    let large = ladder.last().cloned().unwrap_or_default();
    let route = est.route.as_str();
    let (lam, threshold) = (lambda(route), tau(route));
    let mut step = CalibratedStep {
        fitted_on: live.cells.fitted_on.clone(),
        route: route.to_string(),
        lambda: lam,
        tau: threshold,
        stage1_cell: None,
        p1: None,
        ds_asked: false,
        stage2_cell: None,
        p2: None,
        shown_from: "none".into(),
        cost_note: COST_NOTE.into(),
        transfer_note: TRANSFER_NOTE.into(),
    };

    let mut t = Totals::new(&ctx.settings);
    for e in pre {
        t.budget.charge(e.inr);
        t.events.push(e);
    }
    let mut passages: Vec<Hit> = Vec::new();
    let mut path: Vec<String> = Vec::new();
    let mut shown: Option<String> = None;
    let mut p_shown = 0.0;
    let mut detail = String::new();
    let mut at_node = 0usize;

    let walked: anyhow::Result<()> = async {
        let s = Instant::now();
        let note = match &ctx.index {
            Some(ix) => {
                passages = ix.search(question, RETRIEVE_K);
                format!("{} passages from {}", passages.len(), ctx.corpus)
            }
            None => "no corpus loaded; skipped".into(),
        };
        t.push_tool(off, format!("Retrieve k={RETRIEVE_K}"), elapsed_ms(s), note);

        let msgs = answer_messages(question, &passages, None);
        at_node = off + 1;
        let a3 = ctx
            .call(
                &qid,
                &large,
                "answer",
                msgs.clone(),
                ANSWER_MAX_TOKENS,
                0.0,
                None,
                &mut t.budget,
            )
            .await?;
        t.push_call(
            off + 1,
            format!("Answer {large}"),
            &large,
            &a3,
            format!("{} chars", a3.content.chars().count()),
        );
        path.push(large.clone());
        at_node = off + 2;
        let a1 = ctx
            .call(
                &qid,
                &small,
                "answer",
                msgs.clone(),
                ANSWER_MAX_TOKENS,
                0.0,
                None,
                &mut t.budget,
            )
            .await?;
        t.push_call(
            off + 2,
            format!("Answer {small}"),
            &small,
            &a1,
            format!("{} chars", a1.content.chars().count()),
        );
        path.push(small.clone());

        at_node = off + 3;
        let c1 = ctx
            .call(
                &qid,
                &small,
                "compare",
                compare_two(question, &a3.content, &a1.content),
                JUDGE_MAX_TOKENS,
                0.0,
                None,
                &mut t.budget,
            )
            .await?;
        let agree = parse_letter(&c1.content) == Some('A');
        let c = usize::from(!agree);
        let p1 = live.cells.cells.stage1.get(c).map_or(0.0, |x| x.p);
        let name1 = STAGE1.get(c).copied().unwrap_or("split");
        step.stage1_cell = Some(name1.into());
        step.p1 = Some(p1);
        t.push_call(
            off + 3,
            format!("Compare {large} vs {small}"),
            &small,
            &c1,
            format!("{name1}: p {p1:.3} vs τ {threshold:.2} ({route}, λ {lam})"),
        );
        if p1 >= threshold {
            shown = Some(a3.content.clone());
            p_shown = p1;
            step.shown_from = large.clone();
            detail =
                format!("{name1} p {p1:.3} ≥ τ {threshold:.2}: showed {large}, no second opinion");
            return Ok(());
        }

        at_node = off + 4;
        step.ds_asked = true;
        let ds_tier = live.ds_tier.clone();
        let ds = match ctx
            .call(
                &qid,
                &ds_tier,
                "answer_ds",
                msgs,
                ANSWER_MAX_TOKENS,
                0.0,
                None,
                &mut t.budget,
            )
            .await
        {
            Ok(ds) => ds,
            Err(e) if e.downcast_ref::<NoProvider>().is_some() => {
                tracing::warn!(
                    tier = %ds_tier,
                    error = %e,
                    "second opinion provider unavailable; abstaining"
                );
                t.push_failed_call(
                    off + 4,
                    format!("Second opinion {ds_tier}"),
                    &ds_tier,
                    &live.ds_model,
                    "provider failure; usage/cost unavailable; unavailable second opinion, abstaining"
                        .into(),
                );
                path.push(ds_tier.clone());
                detail = format!("second opinion {ds_tier} provider unavailable: abstain");
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        let real = !matches!(ds.provider, Provider::Ollama);
        t.push_call(
            off + 4,
            format!("Second opinion {ds_tier}"),
            &ds_tier,
            &ds,
            if real {
                if ds.content.is_empty() {
                    "empty content; unavailable second opinion, abstaining".into()
                } else {
                    format!(
                        "{} chars; p {p1:.3} < τ {threshold:.2}",
                        ds.content.chars().count()
                    )
                }
            } else {
                "served by Ollama, not the second family: not used".into()
            },
        );
        path.push(ds_tier.clone());
        if !real {
            detail = format!("second opinion {ds_tier} unavailable (served by Ollama): abstain");
            return Ok(());
        }
        if ds.content.is_empty() {
            tracing::warn!(tier = %ds_tier, "second opinion returned empty content; abstaining");
            detail = format!("second opinion {ds_tier} returned empty content: abstain");
            return Ok(());
        }

        at_node = off + 5;
        let c2 = ctx
            .call(
                &qid,
                &small,
                "compare",
                compare_three(question, &a3.content, &a1.content, &ds.content),
                JUDGE_MAX_TOKENS,
                0.0,
                None,
                &mut t.budget,
            )
            .await?;
        let (cell, from_t3) = stage2(agree, parse_letter(&c2.content));
        let p2 = live.cells.cells.stage2.get(cell).map_or(0.0, |x| x.p);
        let name2 = STAGE2.get(cell).copied().unwrap_or("split−DS");
        step.stage2_cell = Some(name2.into());
        step.p2 = Some(p2);
        t.push_call(
            off + 5,
            format!("Compare {ds_tier} vs {large}/{small}"),
            &small,
            &c2,
            format!("{name2}: p {p2:.3} vs τ {threshold:.2}"),
        );
        if p2 >= threshold {
            let (text, from) = if from_t3 {
                (&a3.content, &large)
            } else {
                (&a1.content, &small)
            };
            shown = Some(text.clone());
            p_shown = p2;
            step.shown_from = from.clone();
            detail = format!("{name2} p {p2:.3} ≥ τ {threshold:.2}: showed {from}");
        } else {
            detail = format!("{name2} p {p2:.3} < τ {threshold:.2}: abstain");
        }
        Ok(())
    }
    .await;

    if let Err(e) = walked {
        let why = e.downcast::<kisanroute_core::budget::BudgetExceeded>()?;
        t.push_budget_stop(at_node, &why);
        let limit = t.budget.limit_inr();
        let mut trace = finish(
            question,
            policy.into(),
            est,
            plan,
            t.events,
            ABSTAIN_MESSAGE.into(),
            None,
            Some(0.0),
            false,
            format!("abstained: {why}"),
            path,
            started,
        );
        trace.abstention = Some(super::budget_abstention(&why));
        trace.budget_limit_inr = Some(limit);
        trace.calibrated = Some(step);
        return Ok(trace);
    }

    // The dose gate runs on whatever is shown, always (last, unconditional).
    let abstained = shown.is_none();
    let mut answer = shown.unwrap_or_else(|| ABSTAIN_MESSAGE.to_string());
    let mut gate_outcome = None;
    let mut stop_reason = format!("calibrated: {detail}");
    let mut confidence = Some(if abstained { 0.0 } else { p_shown });
    let s = Instant::now();
    let gate_id = off + 6;
    match &ctx.gate {
        Some(g) => {
            let out = g.check_with_question(
                &answer,
                Some(question),
                crop_in(question, g).as_deref(),
                &ctx.settings.helpline_text,
            );
            let note = format!("{}: {}", out.verdict.label(), out.explanation);
            if out.verdict.blocks() {
                answer.clone_from(&out.shown_answer);
                stop_reason = format!("dose gate blocked ({})", out.verdict.label());
                confidence = Some(0.0);
            }
            gate_outcome = Some(out);
            t.push_tool(gate_id, "DoseGate".into(), elapsed_ms(s), note);
        }
        None => {
            if kisanroute_core::dose::has_dose(&answer) {
                answer = ctx.settings.helpline_text.clone();
                stop_reason = "dose gate table missing; dose withheld".into();
            }
            t.push_tool(gate_id, "DoseGate".into(), elapsed_ms(s), "no table".into());
        }
    }
    t.push_tool(off + 7, "Stop".into(), 0.0, stop_reason.clone());

    let walked = Walked {
        t,
        answer,
        gate_outcome,
        confidence,
        passages,
        escalated: step.ds_asked,
        stop_reason,
        path,
    };
    let mut trace = finalize(ctx, question, est, plan, policy, walked, started);
    if abstained {
        trace.abstention = Some(Abstention {
            reason: AbstainReason::LowConfidence,
            message: ABSTAIN_MESSAGE.into(),
            detail: format!("calibrated: {detail}"),
        });
        trace.answer = ABSTAIN_MESSAGE.into();
        trace.stop_reason = format!("abstained: calibrated: {detail}");
        trace.stop_kind = kisanroute_core::stop::StopKind::Abstained;
    }
    trace.calibrated = Some(step);
    Ok(trace)
}

#[cfg(test)]
#[path = "live_calibrated_tests.rs"]
mod tests;
