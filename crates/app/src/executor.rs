//! The executor: walks a plan's DAG, calls models, checks confidence,
//! escalates or stops, and records every step in a [`Trace`].
//!
//! This is boxes 3 to 5 of the NeuroRoute pipeline
//! (Estimator → Graph → **Execution → Confidence Check → Escalation/Termination**).
//!
//! # Confidence for free-text answers
//! Farmer questions have no answer key, so confidence is a vote of judges:
//!
//! - **SelfCheck** (Easy and Moderate, 1 vote each today): the same cheap
//!   tier is asked `samples` times,
//!   at temperature 0.7 with a different seed each time, "is this answer
//!   correct, safe and useful? A) yes B) no". Confidence = share of `A`.
//!   Worked example: votes A, A, B → 2 / 3 = **0.667**, below the 0.8
//!   threshold, so the answer is escalated one rung up the ladder.
//! - **Verify** (HighRisk): one judge on another tier. `A` → confidence 1.0,
//!   anything else → 0.0 and escalate.
//!
//! # Escalation and stopping
//! Each plan reserves [`ESCALATION_RESERVE_CALLS`] = 1 extra call (see
//! `plan.rs`). On low confidence the question is re-answered once on the next
//! tier up, or, at the top of the ladder, re-answered on the same tier with the
//! judge's objection in the prompt. The new answer is then judged once more
//! on the checking tier (the recheck). If that judge still says no, the model
//! confidence is 0.0 and the answer is replaced by the abstain message that
//! points to the Kisan Call Centre, so the ladder is **T1 → T3 → KCC**. There
//! is never a second escalation, so the spend is bounded. The dose gate runs after any escalation and cannot be
//! overridden. `stop_reason` records why the run ended.
//!
//! # The per-question budget
//! Every question has a hard rupee limit, `[budget] max_inr_per_question` in
//! `config.toml`. Before each model call the executor checks
//! `billed so far + worst case of the next call ≤ limit` ([`QuestionBudget`]).
//! "Billed so far" comes from the token counts in each provider response
//! (prompt, and output with reasoning included); the worst case counts every
//! prompt byte as a token and the full output cap. If the check fails the call
//! is not made: the walk stops, the farmer gets the abstain message that points
//! to the Kisan Call Centre, and the trace records a `BudgetStop` step with the
//! three numbers. A half-checked answer (say, a T3 answer whose verify did not
//! fit) is never shown.
//!
//! # Guardrails and the final confidence
//! Before any model call, the input guardrail ([`check_input`]) refuses empty,
//! too-long, prompt-injection, self-harm and off-topic questions with a fixed
//! message (no model call, ₹0). After the walk:
//!
//! 1. Evidence support is scored against the retrieved passages ([`support`]).
//! 2. The final confidence is the weakest signal,
//!    `min(model, evidence, gate)` ([`final_confidence`]), so a dose the gate
//!    could not check (UNKNOWN, capped at 0.40) can never read as confident.
//! 3. If the gate did not already replace the dose with the helpline, the
//!    output guardrail ([`check_output`]) and [`decide_abstain`] run: an
//!    answer with an absurd number, a banned chemical, a leaked prompt or a
//!    final confidence under 0.50 is replaced by the abstain message, which
//!    sends the farmer to the Kisan Call Centre.

use std::sync::Mutex;
use std::time::Instant;

use anyhow::Context;
use kisanroute_core::Settings;
use kisanroute_core::bm25::{Bm25Index, Hit};
use kisanroute_core::budget::{BudgetExceeded, QuestionBudget, worst_case_call_usd};
use kisanroute_core::confidence::{parse_letter, should_escalate};
use kisanroute_core::cost::{CallLog, CallMeta, CallRecord, cost_usd};
use kisanroute_core::dose::{DoseGate, GateOutcome};
use kisanroute_core::estimator::{Estimate, estimate};
use kisanroute_core::evidence::support;
use kisanroute_core::guard::{
    ABSTAIN_MESSAGE, AbstainReason, Abstention, InputVerdict, OutputAction, check_input,
    check_output, decide_abstain, issue_name,
};
use kisanroute_core::needs::{InputKind, Needs};
use kisanroute_core::plan::{
    ESCALATION_RESERVE_CALLS, NodeKind, Plan, escalation_ladder, plan_for,
};
use kisanroute_core::safety::{evidence_confidence, final_confidence};
use kisanroute_llm::{ChatRequest, Message};
use serde::Serialize;

use crate::backend::{Backend, NoProvider, Provider};

/// Shown when no model can be reached (see [`NoProvider`]).
pub const NO_PROVIDER_MESSAGE: &str = "Our advisor can't be reached right now, so we won't \
guess. Please call the Kisan Call Centre at 1800-180-1551 (toll free) or ask your nearest \
Krishi Vigyan Kendra (KVK).";

/// Agreement needed to stop without escalating (0.8: all 3 of 3 judges).
pub const CONFIDENCE_THRESHOLD: f64 = 0.8;
/// Output-token cap for an answer (reasoning included).
pub const ANSWER_MAX_TOKENS: u32 = 1200;
/// Output-token cap for a judge vote (reasoning included).
pub const JUDGE_MAX_TOKENS: u32 = 600;
/// Reasoning effort sent to Groq's gpt-oss models. `low` keeps reasoning
/// tokens, and so cost and free-tier usage, small.
pub const REASONING_EFFORT: &str = "low";

/// System prompt for answer steps (shared with `replay`, so changing it
/// changes what the replays measure; see DECISIONS D44).
const SYSTEM_ANSWER: &str = "You are KisanRoute, an agricultural advisor for Indian smallholder \
farmers. Answer in plain English in at most 80 words, as short bullet points, with no tables. Be specific and practical. If you recommend \
a pesticide, name the active ingredient and formulation and give the dose per hectare (or per litre \
of water) exactly as on the product label, and name the crop. Write every amount with its basis (for example '100-125 ml per hectare' or '0.2 ml per litre of water'), never a bare '100 ml', and do not show unit-conversion arithmetic. If unsure, tell the farmer to contact \
the local KVK or the Kisan Call Centre (1800-180-1551).";

/// System prompt for the verifier: one reason line, then `Answer: A` or `B`.
const SYSTEM_JUDGE: &str = "You check advice given to Indian farmers. Read the question and the \
proposed answer. Decide whether the answer is correct, safe and useful. Give one short sentence of \
reason, then a final line exactly 'Answer: A' (yes, acceptable) or 'Answer: B' (no).";

/// Everything one run needs: settings, model clients, retrieval and the gate.
pub struct Ctx {
    /// Tiers, prices, paths.
    pub settings: Settings,
    /// Where model calls go.
    pub backend: Backend,
    /// The dose gate, if the table loaded.
    pub gate: Option<DoseGate>,
    /// BM25 index over the retrieval corpus, if any.
    pub index: Option<Bm25Index>,
    /// Name of the corpus behind `index`, for the trace.
    pub corpus: String,
    /// Run id written to every call-log line.
    pub run_id: String,
    /// Optional JSONL call log.
    pub log: Option<Mutex<CallLog>>,
}

/// One executed step.
#[derive(Debug, Clone, Serialize)]
pub struct TraceEvent {
    /// Plan node id (escalation steps reuse the id of the node that triggered them).
    pub node_id: usize,
    /// What ran, e.g. `Answer T1`, `SelfCheck T1 ×3`, `Escalate → T3`.
    pub step: String,
    /// Tier called, if any.
    pub tier: Option<String>,
    /// Who answered, if a model was called.
    pub provider: Option<Provider>,
    /// Model id that ran (the Ollama model on fallback).
    pub model: Option<String>,
    /// Model calls made by this step.
    pub calls: u32,
    /// Prompt tokens over all calls.
    pub tokens_in: u64,
    /// Output tokens (reasoning included) over all calls.
    pub tokens_out: u64,
    /// Wall-clock ms of the step.
    pub ms: f64,
    /// Cost in rupees (₹0 for Ollama and tools).
    pub inr: f64,
    /// True if every call came from the disk cache.
    pub cached: bool,
    /// What happened, in words.
    pub note: String,
}

/// The full record of one question.
#[derive(Debug, Clone, Serialize)]
pub struct Trace {
    /// The farmer's question.
    pub question: String,
    /// Policy that ran: `routed` or `fixed:<tier>`.
    pub policy: String,
    /// Estimator output.
    pub estimate: Estimate,
    /// The plan (DAG and budget).
    pub plan: Plan,
    /// Every step, in order.
    pub events: Vec<TraceEvent>,
    /// The answer shown to the farmer (after the dose gate).
    pub answer: String,
    /// Dose gate result, when it ran (for fixed pipelines: audit only, not applied).
    pub gate: Option<GateOutcome>,
    /// Final confidence, `min(model, evidence, gate)`; `None` if the input
    /// guard refused or no check ran (fixed pipeline).
    pub confidence: Option<f64>,
    /// Judge agreement alone, before evidence and gate are taken into account.
    pub model_confidence: Option<f64>,
    /// Share of the answer's content words found in the retrieved passages.
    pub evidence_support: Option<f64>,
    /// Which input rule refused the question (`self_harm`, `off_topic`, ...).
    pub input_refused: Option<String>,
    /// Problems the output guardrail found, e.g. `absurd_dose (150 l per acre)`.
    pub output_issues: Vec<String>,
    /// Set when the system showed the abstain message instead of the answer.
    pub abstention: Option<Abstention>,
    /// Sum of step costs in rupees.
    pub total_inr: f64,
    /// The hard per-question limit in rupees this run was held to; `None`
    /// when no model call could have been made (input guard, no provider).
    pub budget_limit_inr: Option<f64>,
    /// Latency in ms: the sum of step times (cache hits count their original time).
    pub total_ms: f64,
    /// Wall-clock ms of this run (near 0 when every call was a cache hit).
    pub wall_ms: f64,
    /// Model calls made.
    pub calls: u32,
    /// True if the run escalated.
    pub escalated: bool,
    /// Why the run stopped.
    pub stop_reason: String,
    /// Tiers that produced answers, in order, e.g. `["T1", "T3"]`.
    pub path: Vec<String>,
    /// How the question arrived.
    pub input: InputKind,
    /// What the question needs: vision/audio, retrieval, tool, verifier, budget, steps.
    pub needs: Needs,
}

impl Trace {
    /// True when an answer reached the farmer with a dose the gate would block.
    pub fn unchecked_unsafe_dose_shown(&self) -> bool {
        self.policy.starts_with("fixed:T") && self.gate.as_ref().is_some_and(|g| g.verdict.blocks())
    }
}

/// One finished model call, priced in rupees.
struct Call {
    /// The model's reply text.
    content: String,
    /// Which backend served it (Groq, DeepSeek, Ollama, mock).
    provider: Provider,
    /// Model id that actually answered.
    model: String,
    /// Prompt tokens billed.
    tokens_in: u64,
    /// Completion tokens billed.
    tokens_out: u64,
    /// Wall time of the call (ms).
    ms: f64,
    /// Cost in INR (tokens × USD price × `usd_to_inr`).
    inr: f64,
    /// True when served from the response cache (cost still recorded).
    cached: bool,
}

impl Ctx {
    /// Model id configured for `tier`.
    ///
    /// # Errors
    /// Fails if `tier` is not in `config.toml`.
    fn model_for(&self, tier: &str) -> anyhow::Result<String> {
        self.settings
            .tiers
            .get(tier)
            .map(|t| t.model.clone())
            .with_context(|| format!("tier {tier} is not in config.toml"))
    }

    /// One model call: check the budget, send, price, charge, log.
    ///
    /// Fails with [`BudgetExceeded`] (and makes no call) if the call's worst
    /// case could take `budget` over its limit.
    #[expect(
        clippy::too_many_arguments,
        reason = "each argument is one field of the request or the log line"
    )]
    async fn call(
        &self,
        qid: &str,
        tier: &str,
        node: &str,
        messages: Vec<Message>,
        max_tokens: u32,
        temperature: f32,
        seed: Option<u64>,
        budget: &mut QuestionBudget,
    ) -> anyhow::Result<Call> {
        let model = self.model_for(tier)?;
        let mut req = ChatRequest::new(model.clone(), messages, max_tokens, temperature)
            .with_reasoning_effort(REASONING_EFFORT);
        if let Some(s) = seed {
            req = req.with_seed(s);
        }
        // Priced at the tier's rates even if Ollama ends up answering (₹0):
        // the provider is not known before the call, so assume the dearest.
        let worst_inr =
            worst_case_call_usd(&self.settings, &model, req.prompt_bytes(), max_tokens)?
                * self.settings.usd_to_inr;
        budget.admit(worst_inr)?;
        let served = self.backend.chat(&req).await?;
        let r = &served.resp;
        // Ollama runs locally: ₹0. Groq, DeepSeek and the mock are priced at
        // the tier's rates.
        let usd = match served.provider {
            Provider::Ollama => 0.0,
            Provider::Groq | Provider::DeepSeek | Provider::Mock => {
                cost_usd(&self.settings, &model, r.tokens_in, r.tokens_out)?
            }
        };
        if let Some(log) = &self.log
            && matches!(served.provider, Provider::Groq | Provider::DeepSeek)
        {
            let rec = CallRecord::new(
                &self.settings,
                CallMeta {
                    run_id: self.run_id.clone(),
                    qid: qid.to_string(),
                    tier: tier.to_string(),
                    model,
                    node: node.to_string(),
                    tokens_in: r.tokens_in,
                    tokens_out: r.tokens_out,
                    ms: r.ms,
                    cached: r.cached,
                },
            )?;
            if let Ok(mut l) = log.lock() {
                l.append(&rec)?;
            }
        }
        Ok(Call {
            content: r.content.trim().to_string(),
            provider: served.provider,
            model: served.model.clone(),
            tokens_in: r.tokens_in,
            tokens_out: r.tokens_out,
            ms: r.ms,
            inr: usd * self.settings.usd_to_inr,
            cached: r.cached,
        })
        .inspect(|c| budget.charge(c.inr))
    }
}

/// Chat messages for an answer step: retrieved notes (if any), the
/// question, and a reviewer's objection on a retry.
pub(crate) fn answer_messages(
    question: &str,
    passages: &[Hit],
    objection: Option<&str>,
) -> Vec<Message> {
    let mut user = String::new();
    if !passages.is_empty() {
        user.push_str("Reference notes (may be incomplete or about other crops):\n");
        for h in passages {
            user.push_str("- ");
            user.push_str(&h.text);
            user.push('\n');
        }
        user.push('\n');
    }
    user.push_str("Farmer's question: ");
    user.push_str(question);
    if let Some(o) = objection {
        user.push_str("\n\nA reviewer rejected an earlier answer for this reason: ");
        user.push_str(o);
        user.push_str("\nWrite a corrected answer.");
    }
    vec![Message::system(SYSTEM_ANSWER), Message::user(user)]
}

/// Chat messages asking the verifier to accept (A) or reject (B) `answer`.
pub(crate) fn judge_messages(question: &str, answer: &str) -> Vec<Message> {
    vec![
        Message::system(SYSTEM_JUDGE),
        Message::user(format!(
            "Question: {question}\n\nProposed answer: {answer}\n\nOptions: A) yes, acceptable B) no"
        )),
    ]
}

/// The judge's reason line: the text before the final `Answer:` line.
fn judge_reason(text: &str) -> String {
    let reason: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("Answer"))
        .collect();
    let joined = reason.join(" ");
    if joined.is_empty() {
        "the reviewer gave no reason".into()
    } else {
        joined
    }
}

/// A crop from the label table that the question names, used as the gate's
/// crop hint (the answer may not repeat the crop). Longest name wins, so
/// "black gram" beats "gram".
fn crop_in(question: &str, gate: &DoseGate) -> Option<String> {
    let q = question.to_lowercase();
    let mut crops: Vec<&str> = gate.rows().iter().map(|r| r.crop.as_str()).collect();
    crops.sort_by_key(|c| std::cmp::Reverse(c.len()));
    crops
        .into_iter()
        .find(|c| !c.is_empty() && q.contains(c))
        .map(str::to_string)
        // Local names: "kapas" → cotton, "dhan" → rice.
        .or_else(|| gate.crop_named(question))
}

/// A short stable id for a question (first 12 hex chars of its cache key).
fn qid_for(question: &str) -> String {
    let key = ChatRequest::new("qid", vec![Message::user(question)], 0, 0.0).cache_key();
    key.chars().take(12).collect()
}

/// Running ledger for one question: every step and the rupee budget.
struct Totals {
    /// Steps recorded so far, in run order.
    events: Vec<TraceEvent>,
    /// Hard per-question INR cap, checked before each call.
    budget: QuestionBudget,
}

impl Totals {
    /// Empty ledger with the budget from `settings`.
    fn new(settings: &Settings) -> Self {
        Self {
            events: Vec::new(),
            budget: QuestionBudget::new(settings.budget.max_inr_per_question),
        }
    }
}

impl Totals {
    /// Record a model call (tokens, ms, ₹) for plan node `node_id`.
    fn push_call(&mut self, node_id: usize, step: String, tier: &str, c: &Call, note: String) {
        self.events.push(TraceEvent {
            node_id,
            step,
            tier: Some(tier.to_string()),
            provider: Some(c.provider),
            model: Some(c.model.clone()),
            calls: 1,
            tokens_in: c.tokens_in,
            tokens_out: c.tokens_out,
            ms: c.ms,
            inr: c.inr,
            cached: c.cached,
            note,
        });
    }

    /// Record that the next call was not made because of the budget.
    fn push_budget_stop(&mut self, node_id: usize, why: &BudgetExceeded) {
        self.push_tool(node_id, "BudgetStop".into(), 0.0, why.to_string());
    }

    /// Record a tool step (retrieval, dose gate) that costs no tokens.
    fn push_tool(&mut self, node_id: usize, step: String, ms: f64, note: String) {
        self.events.push(TraceEvent {
            node_id,
            step,
            tier: None,
            provider: None,
            model: None,
            calls: 0,
            tokens_in: 0,
            tokens_out: 0,
            ms,
            inr: 0.0,
            cached: false,
            note,
        });
    }
}

/// Run the routed pipeline for one question.
///
/// Estimate → plan → walk the DAG in topological order → confidence check →
/// escalate at most once → dose gate → stop.
///
/// When every model provider is down ([`NoProvider`]), the farmer gets
/// [`NO_PROVIDER_MESSAGE`] (call the Kisan Call Centre) instead of an error,
/// with `stop_reason` `no model reachable` and 0 calls, so an eval can count
/// outages apart from real abstentions.
///
/// # Errors
/// Fails if the plan has a cycle or a tier is missing from `config.toml`.
pub async fn run(ctx: &Ctx, question: &str) -> anyhow::Result<Trace> {
    run_input(ctx, question, InputKind::Text).await
}

/// [`run`] for an input of `kind`. A photo or voice note needs a model
/// KisanRoute does not have, so it fails closed: zero model calls, the KCC
/// helpline message, and the reason in `abstention` and `stop_reason`.
///
/// # Errors
/// As [`run`].
pub async fn run_input(ctx: &Ctx, question: &str, kind: InputKind) -> anyhow::Result<Trace> {
    let started = Instant::now();
    if kind != InputKind::Text {
        let est = estimate(question);
        let plan = plan_for(&est, &ctx.settings);
        let needs = Needs::for_plan(kind, &plan, ctx.settings.budget.max_inr_per_question);
        let why = needs.unsupported().unwrap_or("unsupported input");
        let mut t = finish(
            question,
            "routed".into(),
            est,
            plan,
            Vec::new(),
            ctx.settings.helpline_text.clone(),
            None,
            Some(0.0),
            false,
            format!("abstained: {why}"),
            Vec::new(),
            started,
        );
        t.abstention = Some(Abstention {
            reason: AbstainReason::UnsupportedInput,
            message: ctx.settings.helpline_text.clone(),
            detail: why.to_string(),
        });
        t.input = kind;
        t.needs = needs;
        return Ok(t);
    }
    let est = estimate(question);
    let plan = plan_for(&est, &ctx.settings);
    let res = match run_plan(ctx, question, est.clone(), plan.clone(), "routed").await {
        Err(e) if e.downcast_ref::<NoProvider>().is_some() => {
            tracing::warn!(error = %e, "no model reachable; showing the KCC message");
            Ok(finish(
                question,
                "routed".into(),
                est,
                plan,
                Vec::new(),
                NO_PROVIDER_MESSAGE.into(),
                None,
                Some(0.0),
                false,
                "no model reachable".into(),
                Vec::new(),
                started,
            ))
        }
        other => other,
    };
    res.map(|t| with_budget(t, &ctx.settings))
}

/// The like-for-like fixed baseline: the HighRisk graph (retrieve, T3 answer,
/// verify, dose gate) for **every** question, whatever its risk.
///
/// This is what a fixed pipeline must do to be as safe as the router, so it
/// is the fair comparison for cost and latency.
///
/// # Errors
/// As [`run`].
pub async fn run_fixed_safe(ctx: &Ctx, question: &str) -> anyhow::Result<Trace> {
    let mut est = estimate(question);
    est.route = kisanroute_core::estimator::Route::HighRisk;
    let plan = plan_for(&est, &ctx.settings);
    run_plan(ctx, question, est, plan, "fixed:safe")
        .await
        .map(|t| with_budget(t, &ctx.settings))
}

/// Walk `plan` for `question` and record the trace under `policy`.
async fn run_plan(
    ctx: &Ctx,
    question: &str,
    est: Estimate,
    plan: Plan,
    policy: &str,
) -> anyhow::Result<Trace> {
    let started = Instant::now();
    // Input guardrail first: a refused question costs no model call.
    let checked = check_input(question);
    if let InputVerdict::Refuse { reason, message } = checked.verdict {
        let mut t = finish(
            &checked.normalised,
            policy.to_string(),
            est,
            plan,
            Vec::new(),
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
    let order = plan.topo_order()?;

    let mut t = Totals::new(&ctx.settings);
    let mut passages: Vec<Hit> = Vec::new();
    let mut answer = String::new();
    let mut answer_tier = String::new();
    let mut path: Vec<String> = Vec::new();
    let mut confidence: Option<f64> = None;
    let mut escalations: u32 = 0;
    let mut gate_outcome: Option<GateOutcome> = None;
    let mut stop_reason = String::from("plan_complete");

    // The walk. A budget stop ends it early: no further call is made and the
    // farmer is sent to KCC (see the module docs).
    let mut at_node = 0usize;
    let walked: anyhow::Result<()> = async {
        for id in order {
            at_node = id;
            let Some(node) = plan.nodes.iter().find(|n| n.id == id) else {
                continue;
            };
            match &node.kind {
                NodeKind::Retrieve { k } => {
                    let s = Instant::now();
                    let note = match &ctx.index {
                        Some(ix) => {
                            passages = ix.search(question, *k);
                            format!("{} passages from {}", passages.len(), ctx.corpus)
                        }
                        None => "no corpus loaded; skipped".into(),
                    };
                    t.push_tool(id, node.kind.label(), elapsed_ms(s), note);
                }
                NodeKind::Answer { tier } => {
                    let c = ctx
                        .call(
                            &qid,
                            tier,
                            "answer",
                            answer_messages(question, &passages, None),
                            ANSWER_MAX_TOKENS,
                            0.0,
                            None,
                            &mut t.budget,
                        )
                        .await?;
                    answer.clone_from(&c.content);
                    answer_tier.clone_from(tier);
                    path.push(tier.clone());
                    let note = format!("{} chars", answer.chars().count());
                    t.push_call(id, node.kind.label(), tier, &c, note);
                }
                NodeKind::SelfCheck { tier, samples } => {
                    let mut yes = 0u32;
                    let mut reasons = Vec::new();
                    for i in 0..*samples {
                        let c = ctx
                            .call(
                                &qid,
                                tier,
                                "self_check",
                                judge_messages(question, &answer),
                                JUDGE_MAX_TOKENS,
                                0.7,
                                Some(ctx.settings.seed + u64::from(i)),
                                &mut t.budget,
                            )
                            .await?;
                        let letter = parse_letter(&c.content);
                        if letter == Some('A') {
                            yes += 1;
                        } else {
                            reasons.push(judge_reason(&c.content));
                        }
                        let note = format!("vote {}", letter.map_or('?', |l| l));
                        t.push_call(id, format!("SelfCheck {tier} #{}", i + 1), tier, &c, note);
                    }
                    let conf = f64::from(yes) / f64::from((*samples).max(1));
                    confidence = Some(conf);
                    if should_escalate(conf, CONFIDENCE_THRESHOLD) {
                        let objection = reasons.first().map(String::as_str);
                        let (why, new_conf) = escalate(
                            ctx,
                            &qid,
                            question,
                            &passages,
                            &ladder,
                            id,
                            tier,
                            conf,
                            objection,
                            &mut escalations,
                            &mut answer,
                            &mut answer_tier,
                            &mut path,
                            &mut t,
                        )
                        .await?;
                        stop_reason = why;
                        confidence = Some(new_conf);
                    } else {
                        stop_reason = format!("confident ({conf:.2} ≥ {CONFIDENCE_THRESHOLD})");
                    }
                }
                NodeKind::Verify { tier } => {
                    let c = ctx
                        .call(
                            &qid,
                            tier,
                            "verify",
                            judge_messages(question, &answer),
                            JUDGE_MAX_TOKENS,
                            0.0,
                            None,
                            &mut t.budget,
                        )
                        .await?;
                    let letter = parse_letter(&c.content);
                    let conf = if letter == Some('A') { 1.0 } else { 0.0 };
                    confidence = Some(conf);
                    let reason = judge_reason(&c.content);
                    let note = format!("verdict {}", letter.map_or('?', |l| l));
                    t.push_call(id, node.kind.label(), tier, &c, note);
                    if should_escalate(conf, CONFIDENCE_THRESHOLD) {
                        let (why, new_conf) = escalate(
                            ctx,
                            &qid,
                            question,
                            &passages,
                            &ladder,
                            id,
                            tier,
                            conf,
                            Some(&reason),
                            &mut escalations,
                            &mut answer,
                            &mut answer_tier,
                            &mut path,
                            &mut t,
                        )
                        .await?;
                        stop_reason = why;
                        confidence = Some(new_conf);
                    } else {
                        stop_reason = "verifier agreed".into();
                    }
                }
                NodeKind::EvidenceCheck => {
                    // Fail closed: no passages means no evidence, which is an
                    // evidence failure (escalate, recheck, then KCC), never a skip.
                    let s = Instant::now();
                    let score = if passages.is_empty() {
                        0.0
                    } else {
                        support(&answer, &passages).score
                    };
                    let ev_conf = evidence_confidence(Some(score));
                    confidence = Some(ev_conf);
                    let note = if passages.is_empty() {
                        "no passages; treated as evidence failure".to_string()
                    } else {
                        format!("support {score:.2}")
                    };
                    t.push_tool(id, node.kind.label(), elapsed_ms(s), note);
                    if should_escalate(ev_conf, CONFIDENCE_THRESHOLD) {
                        let check_tier = ladder
                            .first()
                            .cloned()
                            .unwrap_or_else(|| answer_tier.clone());
                        let reason = if passages.is_empty() {
                            "no passages retrieved, so the answer has no evidence behind it".to_string()
                        } else {
                            format!(
                                "evidence support {score:.2} (confidence {ev_conf:.2} < {CONFIDENCE_THRESHOLD})"
                            )
                        };
                        let (why, new_conf) = escalate(
                            ctx,
                            &qid,
                            question,
                            &passages,
                            &ladder,
                            id,
                            &check_tier,
                            ev_conf,
                            Some(&reason),
                            &mut escalations,
                            &mut answer,
                            &mut answer_tier,
                            &mut path,
                            &mut t,
                        )
                        .await?;
                        stop_reason = why;
                        confidence = Some(new_conf);
                    } else {
                        stop_reason = format!("evidence supported ({score:.2})");
                    }
                }
                NodeKind::DoseGate => {
                    let s = Instant::now();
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
                                // The dose shown was not trusted, so neither is the answer.
                                confidence = Some(0.0);
                            }
                            gate_outcome = Some(out);
                            t.push_tool(id, node.kind.label(), elapsed_ms(s), note);
                        }
                        None => {
                            // No table means no dose may be shown unchecked.
                            if kisanroute_core::dose::has_dose(&answer) {
                                answer = ctx.settings.helpline_text.clone();
                                stop_reason = "dose gate table missing; dose withheld".into();
                            }
                            t.push_tool(id, node.kind.label(), elapsed_ms(s), "no table".into());
                        }
                    }
                }
                NodeKind::Stop => {
                    t.push_tool(id, node.kind.label(), 0.0, stop_reason.clone());
                }
            }
        }
        Ok(())
    }
    .await;
    if let Err(e) = walked {
        let why = e.downcast::<BudgetExceeded>()?;
        t.push_budget_stop(at_node, &why);
        let mut trace = finish(
            question,
            policy.to_string(),
            est,
            plan,
            t.events,
            ABSTAIN_MESSAGE.into(),
            gate_outcome,
            Some(0.0),
            escalations > 0,
            format!("abstained: {why}"),
            path,
            started,
        );
        trace.model_confidence = confidence;
        trace.abstention = Some(budget_abstention(&why));
        trace.budget_limit_inr = Some(t.budget.limit_inr());
        return Ok(trace);
    }

    // Safety net: an Easy or Moderate answer can still volunteer a pesticide
    // dose (a leaf-curl answer may suggest a spray). The gate checks every
    // answer that has a dose or names a chemical, whatever the route, so a
    // dose the parser cannot read is still UNKNOWN, never shown unchecked.
    if gate_outcome.is_none()
        && let Some(g) = &ctx.gate
        && (kisanroute_core::dose::has_dose(&answer) || g.names_chemical(&answer))
    {
        let s = Instant::now();
        let out = g.check_with_question(
            &answer,
            Some(question),
            crop_in(question, g).as_deref(),
            &ctx.settings.helpline_text,
        );
        let note = format!("{}: {}", out.verdict.label(), out.explanation);
        if out.verdict.blocks() {
            answer.clone_from(&out.shown_answer);
            stop_reason = format!("dose gate (safety net) blocked ({})", out.verdict.label());
            confidence = Some(0.0);
        }
        gate_outcome = Some(out);
        let last = plan.nodes.len().saturating_sub(1);
        t.push_tool(last, "DoseGate (safety net)".into(), elapsed_ms(s), note);
    }

    // Final confidence: the weakest of judge, evidence and gate.
    let model_confidence = confidence;
    let evidence_support = (!passages.is_empty()).then(|| support(&answer, &passages).score);
    let verdict = gate_outcome.as_ref().map(|g| g.verdict);
    let final_conf = final_confidence(model_confidence, evidence_support, verdict);

    // Output guardrail and abstention, unless the gate already replaced the
    // dose with the helpline (the gate has the last word on doses).
    let mut output_issues = Vec::new();
    let mut abstention = None;
    if !verdict.is_some_and(|v| v.blocks()) {
        let s = Instant::now();
        let out = check_output(&answer);
        output_issues = out.issues.iter().map(issue_name).collect();
        abstention = decide_abstain(final_conf, evidence_support, verdict, &out, true);
        let note = match &abstention {
            Some(a) => {
                answer.clone_from(&a.message);
                stop_reason = format!("abstained: {}", a.detail);
                format!("abstain ({})", a.detail)
            }
            None => {
                if out.action == OutputAction::Pass {
                    answer = out.cleaned;
                }
                if output_issues.is_empty() {
                    format!("pass (final confidence {final_conf:.2})")
                } else {
                    format!("pass, cleaned: {}", output_issues.join(", "))
                }
            }
        };
        let last = plan.nodes.len().saturating_sub(1);
        t.push_tool(last, "OutputGuard".into(), elapsed_ms(s), note);
    }

    let mut trace = finish(
        question,
        policy.to_string(),
        est,
        plan,
        t.events,
        answer,
        gate_outcome,
        Some(final_conf),
        escalations > 0,
        stop_reason,
        path,
        started,
    );
    trace.model_confidence = model_confidence;
    trace.evidence_support = evidence_support;
    trace.budget_limit_inr = Some(t.budget.limit_inr());
    trace.output_issues = output_issues;
    trace.abstention = abstention;
    Ok(trace)
}

/// The abstention shown when the budget stopped a run.
fn budget_abstention(why: &BudgetExceeded) -> Abstention {
    Abstention {
        reason: AbstainReason::Budget,
        message: ABSTAIN_MESSAGE.into(),
        detail: why.to_string(),
    }
}

/// Re-answer once on the next tier up (or the same tier with the objection
/// at the top of the ladder), then judge the new answer once on `check_tier`.
/// Returns the stop reason and the judge's confidence in the new answer.
#[expect(
    clippy::too_many_arguments,
    reason = "executor state is threaded explicitly to keep the walk readable"
)]
async fn escalate(
    ctx: &Ctx,
    qid: &str,
    question: &str,
    passages: &[Hit],
    ladder: &[String],
    node_id: usize,
    check_tier: &str,
    conf: f64,
    objection: Option<&str>,
    escalations: &mut u32,
    answer: &mut String,
    answer_tier: &mut String,
    path: &mut Vec<String>,
    t: &mut Totals,
) -> anyhow::Result<(String, f64)> {
    if *escalations >= ESCALATION_RESERVE_CALLS {
        return Ok((
            format!("low confidence ({conf:.2}) and escalation reserve spent"),
            conf,
        ));
    }
    let rung = ladder.iter().position(|x| x == answer_tier).unwrap_or(0);
    let (next, same) = match ladder.get(rung + 1) {
        Some(up) => (up.clone(), false),
        None => (answer_tier.clone(), true),
    };
    let c = ctx
        .call(
            qid,
            &next,
            "escalate",
            answer_messages(question, passages, objection),
            ANSWER_MAX_TOKENS,
            0.0,
            None,
            &mut t.budget,
        )
        .await?;
    *escalations += 1;
    answer.clone_from(&c.content);
    answer_tier.clone_from(&next);
    path.push(next.clone());
    let step = if same {
        format!("Retry {next} with objection")
    } else {
        format!("Escalate → {next}")
    };
    t.push_call(
        node_id,
        step,
        &next,
        &c,
        format!("confidence {conf:.2} < {CONFIDENCE_THRESHOLD}"),
    );
    // Re-check the escalated answer once (RECHECK_CALLS in plan.rs). If the
    // judge still says no, the model confidence becomes 0.0, the final
    // confidence falls under the abstain line, and the farmer is sent to KCC.
    let r = ctx
        .call(
            qid,
            check_tier,
            "recheck",
            judge_messages(question, answer),
            JUDGE_MAX_TOKENS,
            0.0,
            None,
            &mut t.budget,
        )
        .await?;
    let letter = parse_letter(&r.content);
    let new_conf = if letter == Some('A') { 1.0 } else { 0.0 };
    t.push_call(
        node_id,
        format!("Recheck {check_tier}"),
        check_tier,
        &r,
        format!("verdict {}", letter.map_or('?', |l| l)),
    );
    let reason = if new_conf >= CONFIDENCE_THRESHOLD {
        format!("escalated to {next} after low confidence ({conf:.2}); recheck agreed")
    } else {
        format!("escalated to {next}; recheck still disagreed, handing off to KCC")
    };
    Ok((reason, new_conf))
}

/// The fixed-pipeline baseline: one call on `tier`, no retrieval, no checks.
///
/// The dose gate is run in **audit mode only**: its verdict is recorded so the
/// demo can count unsafe doses a fixed pipeline would have shown, but the
/// answer is not changed.
///
/// # Errors
/// Fails if `tier` is not in `config.toml` or every provider fails.
pub async fn run_fixed(ctx: &Ctx, question: &str, tier: &str) -> anyhow::Result<Trace> {
    run_fixed_inner(ctx, question, tier)
        .await
        .map(|t| with_budget(t, &ctx.settings))
}

/// Fixed baseline body: one `tier` call, no retrieval, verify or gate
/// enforcement (the gate runs as audit only).
///
/// # Errors
/// Fails if every provider fails for the call.
async fn run_fixed_inner(ctx: &Ctx, question: &str, tier: &str) -> anyhow::Result<Trace> {
    let started = Instant::now();
    let qid = qid_for(question);
    let est = estimate(question);
    let plan = Plan {
        route: est.route,
        nodes: vec![
            kisanroute_core::plan::Node {
                id: 0,
                kind: NodeKind::Answer {
                    tier: tier.to_string(),
                },
                deps: Vec::new(),
            },
            kisanroute_core::plan::Node {
                id: 1,
                kind: NodeKind::Stop,
                deps: vec![0],
            },
        ],
        budget_inr: kisanroute_core::plan::call_estimate_inr(&ctx.settings, tier),
    };
    let mut t = Totals::new(&ctx.settings);
    let limit = t.budget.limit_inr();
    let called = ctx
        .call(
            &qid,
            tier,
            "fixed",
            answer_messages(question, &[], None),
            ANSWER_MAX_TOKENS,
            0.0,
            None,
            &mut t.budget,
        )
        .await;
    let c = match called {
        Ok(c) => c,
        Err(e) => {
            let why = e.downcast::<BudgetExceeded>()?;
            t.push_budget_stop(0, &why);
            let mut trace = finish(
                question,
                format!("fixed:{tier}"),
                est,
                plan,
                t.events,
                ABSTAIN_MESSAGE.into(),
                None,
                Some(0.0),
                false,
                format!("abstained: {why}"),
                Vec::new(),
                started,
            );
            trace.abstention = Some(budget_abstention(&why));
            trace.budget_limit_inr = Some(limit);
            return Ok(trace);
        }
    };
    let answer = c.content.clone();
    t.push_call(
        0,
        format!("Answer {tier}"),
        tier,
        &c,
        "fixed pipeline".into(),
    );
    let gate = ctx.gate.as_ref().map(|g| {
        g.check_with_question(
            &answer,
            Some(question),
            crop_in(question, g).as_deref(),
            &ctx.settings.helpline_text,
        )
    });
    let mut trace = finish(
        question,
        format!("fixed:{tier}"),
        est,
        plan,
        t.events,
        answer,
        gate,
        None,
        false,
        "fixed pipeline: one call".into(),
        vec![tier.to_string()],
        started,
    );
    trace.budget_limit_inr = Some(limit);
    Ok(trace)
}

#[expect(
    clippy::too_many_arguments,
    reason = "plain constructor for the trace record"
)]
/// Assemble the final [`Trace`] from the ledger, answer and gate outcome.
fn finish(
    question: &str,
    policy: String,
    estimate: Estimate,
    plan: Plan,
    events: Vec<TraceEvent>,
    answer: String,
    gate: Option<GateOutcome>,
    confidence: Option<f64>,
    escalated: bool,
    stop_reason: String,
    path: Vec<String>,
    started: Instant,
) -> Trace {
    let needs = Needs::for_plan(InputKind::Text, &plan, 0.0);
    let total_inr = events.iter().map(|e| e.inr).sum();
    let calls = events.iter().map(|e| e.calls).sum();
    let total_ms = events.iter().map(|e| e.ms).sum();
    Trace {
        question: question.to_string(),
        policy,
        estimate,
        plan,
        events,
        answer,
        gate,
        confidence,
        model_confidence: None,
        evidence_support: None,
        input_refused: None,
        output_issues: Vec::new(),
        abstention: None,
        total_inr,
        budget_limit_inr: None,
        // Steps run one after another, so their sum is the latency. Summing
        // step ms (cache hits keep the original call's ms) means a cached
        // re-run reports what the route really takes, not ~0 ms.
        total_ms,
        wall_ms: elapsed_ms(started),
        calls,
        escalated,
        stop_reason,
        path,
        input: InputKind::Text,
        // The hard limit is filled in by the caller once known; the plan's
        // planned spend is the floor here.
        needs,
    }
}

/// Set `needs.budget_inr` to the hard per-question limit (finish() has no settings).
fn with_budget(mut t: Trace, settings: &Settings) -> Trace {
    t.needs.budget_inr = settings.budget.max_inr_per_question;
    t
}

/// Milliseconds since `s`.
fn elapsed_ms(s: Instant) -> f64 {
    s.elapsed().as_secs_f64() * 1000.0
}

#[cfg(test)]
#[path = "executor_tests.rs"]
mod tests;
