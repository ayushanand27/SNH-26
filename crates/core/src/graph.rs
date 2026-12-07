//! Budget-feasible graph composition.
//!
//! [`plan_for`] picks one of three templates from the route. [`compose`] goes
//! one step further: it lists the legal graphs for the question, from a closed
//! set of node types we already test, throws out any that break a hard rule,
//! and keeps the first one whose worst-case spend fits the per-question cap.
//! No model writes the graph, so none can forget the dose gate.
//!
//! # Hard rules (a graph that breaks one is never chosen)
//! 1. The last node is the only [`NodeKind::Stop`].
//! 2. A HighRisk question, or one that names a chemical or a dose, has a
//!    [`NodeKind::DoseGate`] before `Stop`.
//! 3. A verifier is never the answering tier.
//! 4. Dependencies form a DAG.
//! 5. The worst case of every model call the graph must make fits the cap.
//!
//! # Candidates, best first
//! Only with `routing.graph_fallback = true` (off by default, on in
//! `config.live.toml`); otherwise the route template is the only candidate.
//! The template for the route, then, for HighRisk only, the same graph
//! without the verifier answered by each cheaper tier in turn
//! (`Retrieve → Answer(tier) → DoseGate → Stop`). With the live ₹4 cap the
//! template always fits, so nothing changes. With a tight cap (v5 used ₹0.50)
//! the question is answered by the strongest tier that fits, instead of
//! being refused after the strongest tier was skipped.
//!
//! If no candidate fits, the cheapest one is returned and the executor's
//! per-call check hands the farmer to the Kisan Call Centre, as before.
//!
//! # Worked example
//! Live ladder T1 DeepSeek, T2 Gemini, T3 Kimi; prompt bound 4,000 bytes;
//! answer cap 1,200 tokens. Kimi ($2 in / $10 out per 1M): (4,000 × 2 +
//! 1,200 × 10) / 1,000,000 = $0.020 = ₹1.85. Gemini verifier ($0.5 / $3,
//! 600 tokens): (4,000 × 0.5 + 600 × 3) / 1,000,000 = $0.0038 = ₹0.35.
//! Full HighRisk floor ₹2.20, so it fits ₹4 and not ₹0.50. A Gemini answer
//! alone is ₹0.52, so at ₹0.50 the plan becomes
//! `Retrieve → Answer(T1) → DoseGate → Stop` (₹0.24); at ₹2.00 it is
//! `Retrieve → Answer(T2) → DoseGate → Stop`.

use crate::budget::worst_case_call_usd;
use crate::config::Settings;
use crate::estimator::{Estimate, Features, Route};
use crate::plan::{GraphDecision, NodeKind, Plan, assemble, escalation_ladder, plan_for};

/// Prompt size, in bytes, assumed when pricing a call at plan time. The
/// executor still checks the real prompt before every call.
pub const PLAN_PROMPT_BYTES: u64 = 4_000;
/// Output cap assumed for an answer call (matches the executor).
pub const PLAN_ANSWER_TOKENS: u32 = 1_200;
/// Output cap assumed for a verifier call (matches the executor).
pub const PLAN_JUDGE_TOKENS: u32 = 600;

/// A chosen graph and the reasons behind the choice.
#[derive(Debug, Clone, PartialEq)]
pub struct Composition {
    /// The graph to run.
    pub plan: Plan,
    /// One line per decision, in the order made.
    pub decisions: Vec<String>,
}

/// Worst-case rupees of the model calls `plan` must make; infinite if a tier is unknown.
pub fn floor_inr(settings: &Settings, plan: &Plan) -> f64 {
    let mut total = 0.0;
    for n in &plan.nodes {
        let Some((tier, calls)) = n.kind.model_calls() else {
            continue;
        };
        let tokens = if matches!(n.kind, NodeKind::Verify { .. }) {
            PLAN_JUDGE_TOKENS
        } else {
            PLAN_ANSWER_TOKENS
        };
        let Some(t) = settings.any_tier(tier) else {
            return f64::INFINITY;
        };
        match worst_case_call_usd(settings, &t.model, PLAN_PROMPT_BYTES, tokens) {
            Ok(usd) => total += f64::from(calls) * usd * settings.usd_to_inr,
            Err(_) => return f64::INFINITY,
        }
    }
    total
}

/// Check the hard rules; `Err` names the first one broken.
pub fn validate(est: &Estimate, plan: &Plan) -> Result<(), String> {
    let last = plan.nodes.last().map(|n| &n.kind);
    let stops = plan
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::Stop))
        .count();
    if stops != 1 || !matches!(last, Some(NodeKind::Stop)) {
        return Err("graph must end in exactly one Stop".into());
    }
    let gate_at = plan
        .nodes
        .iter()
        .position(|n| matches!(n.kind, NodeKind::DoseGate));
    let needs_gate = est.route == Route::HighRisk || est.features.dose_or_chemical;
    if needs_gate && gate_at.is_none() {
        return Err("dose gate missing from a graph that needs it".into());
    }
    let answer = plan.nodes.iter().find_map(|n| match &n.kind {
        NodeKind::Answer { tier } => Some(tier.as_str()),
        _ => None,
    });
    let self_verified = plan
        .nodes
        .iter()
        .any(|n| matches!(&n.kind, NodeKind::Verify { tier } if Some(tier.as_str()) == answer));
    if self_verified {
        return Err("verifier is the answering tier".into());
    }
    plan.topo_order()
        .map(|_| ())
        .map_err(|e| format!("not a DAG: {e}"))
}

/// Compose the graph for a question: legal, within the cap, strongest first.
pub fn compose(est: &Estimate, settings: &Settings) -> Composition {
    let cap = settings.budget.max_inr_per_question;
    let ladder = escalation_ladder(settings);
    let base = plan_for(est, settings);

    let mut candidates: Vec<(String, Plan)> = vec![("route template".to_string(), base.clone())];
    if settings.routing.graph_fallback && est.route == Route::HighRisk && ladder.len() >= 2 {
        for rung in (0..ladder.len() - 1).rev() {
            let kinds = vec![
                NodeKind::Retrieve {
                    k: settings.routing.retrieve_k,
                },
                NodeKind::Answer {
                    tier: ladder[rung].clone(),
                },
                NodeKind::DoseGate,
                NodeKind::Stop,
            ];
            let plan = assemble(est.route, settings, &ladder, kinds, rung);
            if plan.nodes != base.nodes {
                candidates.push((
                    format!("answer on {} + dose gate, no verifier", ladder[rung]),
                    plan,
                ));
            }
        }
    }

    let mut decisions = vec![format!(
        "route {} (score {:.2}); cap ₹{:.2} per question",
        est.route, est.score, cap
    )];
    let mut cheapest: Option<(f64, usize)> = None;
    for (i, (label, plan)) in candidates.iter().enumerate() {
        if let Err(why) = validate(est, plan) {
            decisions.push(format!("rejected {label}: {why}"));
            continue;
        }
        let floor = floor_inr(settings, plan);
        if floor <= cap {
            decisions.push(format!("chose {label}: worst case ₹{floor:.2} fits"));
            return Composition {
                plan: plan.clone(),
                decisions,
            };
        }
        decisions.push(format!(
            "skipped {label}: worst case ₹{floor:.2} is over the cap"
        ));
        if cheapest.is_none_or(|(c, _)| floor < c) {
            cheapest = Some((floor, i));
        }
    }
    let pick = cheapest.map_or(0, |(_, i)| i);
    decisions.push(
        "no graph fits the cap: cheapest kept; the per-call check will hand off to KCC".into(),
    );
    Composition {
        plan: candidates[pick].1.clone(),
        decisions,
    }
}

/// [`compose`], with the reasons stored on the plan so the JSON trace and the
/// web page show why each node is in the graph or was left out.
pub fn decide(est: &Estimate, settings: &Settings) -> Plan {
    let c = compose(est, settings);
    let mut plan = c.plan;
    plan.graph_decisions = explain(est, settings, &plan, &c.decisions);
    plan
}

fn has(plan: &Plan, f: impl Fn(&NodeKind) -> bool) -> bool {
    plan.nodes.iter().any(|n| f(&n.kind))
}

fn explain(
    est: &Estimate,
    settings: &Settings,
    plan: &Plan,
    composer: &[String],
) -> Vec<GraphDecision> {
    let f = &est.features;
    let mut out: Vec<GraphDecision> = Vec::new();
    let mut put = |node: &str, included: bool, reason: &str| {
        out.push(GraphDecision {
            node: node.to_string(),
            included,
            reason: reason.to_string(),
        });
    };
    for n in &plan.nodes {
        let why = match &n.kind {
            NodeKind::Retrieve { .. } => "ground the answer in KCC passages",
            NodeKind::Answer { .. } => "tier chosen by route and by what the cap allows",
            NodeKind::SelfCheck { .. } => "vote across samples; low agreement escalates",
            NodeKind::Verify { .. } => "a different model checks a high-risk answer",
            NodeKind::EvidenceCheck => "check the passages support the answer",
            NodeKind::DoseGate if f.dose_or_chemical => {
                "a chemical or dose is named: no dose is shown unless a checked label row allows it"
            }
            NodeKind::DoseGate if est.route == Route::HighRisk => {
                "high-risk route: the gate always runs before Stop"
            }
            NodeKind::DoseGate => {
                "the gate runs on every route: an answer may volunteer a dose the question did not ask for"
            }
            NodeKind::Stop => "end; return the answer or hand off to KCC",
            NodeKind::Transcribe { .. } | NodeKind::Describe { .. } => continue,
        };
        put(&n.kind.label(), true, why);
    }
    if !has(plan, |k| matches!(k, NodeKind::Retrieve { .. })) {
        let why = if est.route == Route::Easy {
            "easy question: no passages needed"
        } else {
            "dropped to fit the cap"
        };
        put("Retrieve", false, why);
    }
    if !has(plan, |k| matches!(k, NodeKind::Verify { .. })) {
        let why = if est.route == Route::HighRisk {
            "cap too tight for a second model; the dose gate still runs"
        } else {
            "not a high-risk question"
        };
        put("Verify", false, why);
    }
    if !has(plan, |k| matches!(k, NodeKind::EvidenceCheck)) {
        let why = if !settings.routing.answer_tier.trim().is_empty() {
            "evidence overlap does not separate right from wrong on dev (docs/EVIDENCE_SIGNAL.md)"
        } else if has(plan, |k| matches!(k, NodeKind::Retrieve { .. })) {
            "a second model checks this route instead"
        } else {
            "nothing retrieved, so no passages to check"
        };
        put("EvidenceCheck", false, why);
    }
    if !has(plan, |k| matches!(k, NodeKind::DoseGate)) {
        put("DoseGate", false, "no chemical or dose in the question");
    }
    for line in composer.iter().skip(1) {
        let included = line.starts_with("chose");
        put("graph", included, line);
    }
    out
}

/// A route whose template cannot fit the per-question cap even once.
#[derive(Debug, Clone, PartialEq)]
pub struct Infeasible {
    /// The route.
    pub route: Route,
    /// Worst-case cost of its template ([`floor_inr`]).
    pub floor_inr: f64,
    /// `budget.max_inr_per_question`.
    pub cap_inr: f64,
}

impl std::fmt::Display for Infeasible {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} template needs up to ₹{:.2} but max_inr_per_question is ₹{:.2}",
            self.route.as_str(),
            self.floor_inr,
            self.cap_inr
        )
    }
}

/// Routes whose template's worst case exceeds the per-question cap. Such a
/// config would refuse or cut short every question on that route, as test_v5
/// run 1 did at ₹0.50 (HighRisk floor ₹2.20). Empty means every template fits.
pub fn infeasible_templates(settings: &Settings) -> Vec<Infeasible> {
    let cap = settings.budget.max_inr_per_question;
    [Route::Easy, Route::Moderate, Route::HighRisk]
        .into_iter()
        .filter_map(|route| {
            let est = Estimate {
                features: Features {
                    words: 0,
                    has_devanagari: false,
                    dose_or_chemical: route == Route::HighRisk,
                    multi_part: false,
                    numeric: false,
                    domain_terms: 0,
                },
                score: 0.0,
                route,
                reasons: Vec::new(),
            };
            let floor = floor_inr(settings, &plan_for(&est, settings));
            (floor > cap).then_some(Infeasible {
                route,
                floor_inr: floor,
                cap_inr: cap,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "graph_tests.rs"]
mod tests;
