//! The model/tool graph (a DAG) that runs for each route.
//!
//! This is the second box of the NeuroRoute pipeline
//! (Input → Estimator → **Model/Tool Graph Generation** → Execution → …).
//!
//! # Why fixed templates, not a graph written by an LLM
//! Letting a planner model write a free-form graph for every question sounds
//! more flexible, but HybridFlow (Dec 2025) reports that 22–24% of planner-made
//! graphs needed repair before they could run. A broken plan costs a model call
//! to make and another to fix, and a safety step (the dose gate) could be
//! dropped by mistake. So the estimator picks one of three fixed, tested
//! templates, and the "generation" step fills in which tier runs where (from
//! [`escalation_ladder`]) and how much money the plan may spend.
//!
//! | Route | Graph |
//! |---|---|
//! | Easy | Answer(cheapest) → SelfCheck(cheapest, 1 vote) → Stop |
//! | Moderate | Retrieve → Answer(cheapest) → SelfCheck(cheapest, 1 vote) → Stop |
//! | HighRisk | Retrieve → Answer(2nd cheapest) → Verify(3rd cheapest, else the cheapest: see [`verifier_tier`]) → DoseGate → Stop |
//!
//! # The budget calculation
//! Before any call is made we do not know the real token counts, so the budget
//! uses a typical call: [`EST_TOKENS_IN`] = 600 prompt tokens (question +
//! retrieved passages + instructions) and [`EST_TOKENS_OUT`] = 400 output tokens
//! (reasoning + answer). For one call on a tier:
//!
//! ```text
//! inr_per_call = (600 × price_in_per_1m + 400 × price_out_per_1m) / 1,000,000 × usd_to_inr
//! ```
//!
//! With today's `config.toml` (₹92.35 per $):
//!
//! ```text
//! T1 gpt-oss-20b:  (600 × 0.075 + 400 × 0.30) / 1e6 = (45 + 120)  / 1e6 = $0.000165 → ₹0.015238
//! T3 gpt-oss-120b: (600 × 0.15  + 400 × 0.60) / 1e6 = (90 + 240)  / 1e6 = $0.000330 → ₹0.030476
//! ```
//!
//! Retrieve (local BM25), DoseGate (table lookup) and Stop make no model call,
//! so they cost ₹0. On top of the planned nodes, every plan keeps a reserve of
//! [`ESCALATION_RESERVE_CALLS`] = 1 call on the next tier up the ladder from the
//! answering tier, so the executor can escalate once without breaking the
//! budget. If there is no tier above, the reserve is one retry on the
//! answering tier itself. The reserve also holds [`RECHECK_CALLS`] = 1 call
//! on the checking tier, so the escalated answer is judged once more: if
//! that judge also says no, the executor abstains and sends the farmer to
//! the Kisan Call Centre instead of showing an unchecked answer.
//!
//! ```text
//! Easy     = Answer T1 + 1 SelfCheck T1 = 0.030476 + reserve T3 0.030476 + recheck T1 0.015238 = ₹0.076189
//! Moderate = Answer T1 + 1 SelfCheck T1 = 0.030476 + reserve T3 0.030476 + recheck T1 0.015238 = ₹0.076189
//! HighRisk = Answer T3 (0.030476) + Verify T1 (0.015238) = 0.045714 + retry T3 0.030476 + recheck T1 0.015238 = ₹0.091427
//! ```
//!
//! T2 (`qwen/qwen3.8-27b`, ₹0.192088 per call) was dropped from `config.toml`
//! on 1 Dec 2026, so HighRisk now costs about a fifth of its old ₹0.414652 plan.
//!
//! These are planning estimates. The real spend is measured per call in
//! [`crate::cost`], reasoning tokens included.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::config::Settings;
use crate::estimator::{Estimate, Route};

/// Passages fetched by the Retrieve node.
pub const RETRIEVE_K: usize = 5;
/// Judge votes drawn by the Moderate SelfCheck node.
///
/// Was 3 until 1 Dec 2026. In the live demo three T1 votes plus the answer
/// cost more than one T3 call, so routing lost to a fixed T3 pipeline on
/// cost. One vote keeps a check while costing about one extra T1 call.
pub const SELF_CHECK_SAMPLES: u32 = 1;
/// Judge votes on the Easy route: one cheap check, so a confident-sounding
/// wrong fact (e.g. "Punjab wheat is a kharif crop") can still escalate.
pub const EASY_CHECK_SAMPLES: u32 = 1;
/// Prompt tokens assumed per model call when budgeting.
pub const EST_TOKENS_IN: u64 = 600;
/// Output tokens (reasoning included) assumed per model call when budgeting.
pub const EST_TOKENS_OUT: u64 = 400;
/// Judge calls held back to re-check an escalated answer (T1 → T3 → judge → KCC).
pub const RECHECK_CALLS: u32 = 1;
/// Calls on the next tier up held back in every budget for one escalation.
pub const ESCALATION_RESERVE_CALLS: u32 = 1;

/// Why a plan cannot be run in order.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    /// A node lists a dependency id that no node has.
    #[error("node {node} depends on unknown node {dep}")]
    UnknownDep {
        /// The node with the bad dependency.
        node: usize,
        /// The id that does not exist.
        dep: usize,
    },
    /// Two nodes share one id.
    #[error("two nodes have id {0}")]
    DuplicateId(usize),
    /// The dependencies loop, so no order exists. Lists the ids left unplaced.
    #[error("dependency cycle among nodes {0:?}")]
    Cycle(Vec<usize>),
}

/// What one node of the graph does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NodeKind {
    /// Fetch the `k` best passages from the KCC corpus with BM25. No model call.
    Retrieve {
        /// How many passages.
        k: usize,
    },
    /// Ask `tier` for an answer.
    Answer {
        /// Tier name, e.g. `T1`.
        tier: String,
    },
    /// Ask `tier` again `samples` times and vote; low agreement means escalate.
    SelfCheck {
        /// Tier name.
        tier: String,
        /// Extra answers to draw.
        samples: u32,
    },
    /// Ask a different model (`tier`) whether it agrees with the answer.
    Verify {
        /// Tier name, ideally another model family than the answering tier.
        tier: String,
    },
    /// Check any pesticide dose in the answer against the label table. No model call.
    DoseGate,
    /// End of the graph: return the answer.
    Stop,
}

impl NodeKind {
    /// Short label for traces and the Mermaid chart, e.g. `"SelfCheck T1 ×3"`.
    pub fn label(&self) -> String {
        match self {
            Self::Retrieve { k } => format!("Retrieve k={k}"),
            Self::Answer { tier } => format!("Answer {tier}"),
            Self::SelfCheck { tier, samples } => format!("SelfCheck {tier} ×{samples}"),
            Self::Verify { tier } => format!("Verify {tier}"),
            Self::DoseGate => "DoseGate".to_string(),
            Self::Stop => "Stop".to_string(),
        }
    }

    /// Tier this node calls and how many calls, or `None` if it calls no model.
    pub fn model_calls(&self) -> Option<(&str, u32)> {
        match self {
            Self::Answer { tier } | Self::Verify { tier } => Some((tier.as_str(), 1)),
            Self::SelfCheck { tier, samples } => Some((tier.as_str(), *samples)),
            Self::Retrieve { .. } | Self::DoseGate | Self::Stop => None,
        }
    }
}

/// One step of the graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    /// Unique id within the plan.
    pub id: usize,
    /// What the step does.
    pub kind: NodeKind,
    /// Ids that must finish before this one starts.
    pub deps: Vec<usize>,
}

/// The graph for one question, plus the money it may spend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// The route that picked this template.
    pub route: Route,
    /// Steps, in template order.
    pub nodes: Vec<Node>,
    /// Planned spend in rupees, escalation reserve included. See the module docs.
    pub budget_inr: f64,
}

/// Tier names sorted cheapest first by `price_in + price_out` (USD per 1M).
///
/// Ties are broken by tier name, so the order never depends on map order.
/// With today's `config.toml`: T1 = 0.075 + 0.30 = 0.375, T3 = 0.15 + 0.60 =
/// 0.75, so the ladder is **T1, T3**.
///
/// Summing the two prices weighs input and output equally. Our calls are
/// roughly 600 in / 400 out, so this ranks tiers the same way as the full
/// per-call cost does for every tier in `config.toml`.
pub fn escalation_ladder(settings: &Settings) -> Vec<String> {
    let mut tiers: Vec<(&String, f64)> = settings
        .tiers
        .iter()
        .map(|(name, t)| (name, t.price_in_per_1m_usd + t.price_out_per_1m_usd))
        .collect();
    tiers.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(b.0)));
    tiers.into_iter().map(|(name, _)| name.clone()).collect()
}

/// Rupees for one typical call (600 in, 400 out) on `tier`; 0.0 if the tier is unknown.
///
/// Worked example, T1: (600 × 0.075 + 400 × 0.30) / 1,000,000 = $0.000165,
/// × 92.35 = **₹0.015238**.
pub fn call_estimate_inr(settings: &Settings, tier: &str) -> f64 {
    settings.tiers.get(tier).map_or(0.0, |t| {
        // u64 → f64 is exact for these small constants.
        let usd = (EST_TOKENS_IN as f64 * t.price_in_per_1m_usd
            + EST_TOKENS_OUT as f64 * t.price_out_per_1m_usd)
            / 1_000_000.0;
        usd * settings.usd_to_inr
    })
}

/// Build the graph for a question from its estimate.
///
/// Tiers come from [`escalation_ladder`]: "cheapest" is `ladder[0]`, "2nd
/// cheapest" is `ladder[1]`, and the HighRisk verifier comes from
/// [`verifier_tier`] (today T1 checks the T3 answer). With fewer tiers the plan
/// reuses the most expensive one that exists. With no tiers at all, tier names
/// are empty and the executor will reject them; [`Settings::validate`] already
/// forbids that.
///
/// See the module docs for the templates and the budget calculation.
///
/// # Examples
/// ```no_run
/// # use kisanroute_core::{estimator::estimate, plan::plan_for, Settings};
/// # fn demo(settings: &Settings) {
/// let plan = plan_for(&estimate("What is the sowing time for wheat in Punjab?"), settings);
/// assert_eq!(plan.nodes.len(), 3); // Answer → SelfCheck → Stop
/// # }
/// ```
pub fn plan_for(est: &Estimate, settings: &Settings) -> Plan {
    let ladder = escalation_ladder(settings);
    let tier_at = |i: usize| -> String {
        ladder
            .get(i)
            .or_else(|| ladder.last())
            .cloned()
            .unwrap_or_default()
    };

    let (kinds, answer_rung): (Vec<NodeKind>, usize) = match est.route {
        Route::Easy => (
            vec![
                NodeKind::Answer { tier: tier_at(0) },
                NodeKind::SelfCheck {
                    tier: tier_at(0),
                    samples: EASY_CHECK_SAMPLES,
                },
                NodeKind::Stop,
            ],
            0,
        ),
        Route::Moderate => (
            vec![
                NodeKind::Retrieve { k: RETRIEVE_K },
                NodeKind::Answer { tier: tier_at(0) },
                NodeKind::SelfCheck {
                    tier: tier_at(0),
                    samples: SELF_CHECK_SAMPLES,
                },
                NodeKind::Stop,
            ],
            0,
        ),
        Route::HighRisk => (
            vec![
                NodeKind::Retrieve { k: RETRIEVE_K },
                NodeKind::Answer { tier: tier_at(1) },
                NodeKind::Verify {
                    tier: verifier_tier(&ladder),
                },
                NodeKind::DoseGate,
                NodeKind::Stop,
            ],
            1,
        ),
    };

    // Every template is a chain: node i depends on node i − 1.
    let nodes: Vec<Node> = kinds
        .into_iter()
        .enumerate()
        .map(|(id, kind)| Node {
            id,
            kind,
            deps: if id == 0 { Vec::new() } else { vec![id - 1] },
        })
        .collect();

    let planned: f64 = nodes
        .iter()
        .filter_map(|n| n.kind.model_calls())
        .map(|(tier, calls)| f64::from(calls) * call_estimate_inr(settings, tier))
        .sum();
    // Reserve: one call on the rung above the answering tier; at the top of
    // the ladder, one retry on the answering tier itself.
    let reserve_tier = ladder
        .get(answer_rung + 1)
        .or_else(|| ladder.get(answer_rung))
        .or_else(|| ladder.last());
    let reserve = reserve_tier.map_or(0.0, |t| {
        f64::from(ESCALATION_RESERVE_CALLS) * call_estimate_inr(settings, t)
    });
    // Re-check: one more judge call on the tier of the plan's check node.
    let recheck = nodes
        .iter()
        .find_map(|n| match &n.kind {
            NodeKind::SelfCheck { tier, .. } | NodeKind::Verify { tier } => Some(tier.as_str()),
            _ => None,
        })
        .map_or(0.0, |t| {
            f64::from(RECHECK_CALLS) * call_estimate_inr(settings, t)
        });

    Plan {
        route: est.route,
        nodes,
        budget_inr: planned + reserve + recheck,
    }
}

/// The tier that checks a HighRisk answer.
///
/// `ladder[2]` when three or more tiers exist (a different, dearer model).
/// With two tiers (today: T1, T3, since T2 was dropped) the answer comes from
/// `ladder[1]`, so the cheaper `ladder[0]` checks it: a second model reading
/// the answer is still a second opinion, and the dose gate runs after it
/// whatever it says. With one tier, that tier checks itself.
pub fn verifier_tier(ladder: &[String]) -> String {
    ladder
        .get(2)
        .or_else(|| ladder.first())
        .cloned()
        .unwrap_or_default()
}

impl Plan {
    /// Node ids in an order where every node comes after all its dependencies.
    ///
    /// Uses Kahn's algorithm: count each node's unmet dependencies; start with
    /// the nodes that have none; each time a node is placed, lower the count of
    /// the nodes that wait on it and add any that reach zero. Ready nodes are
    /// taken smallest id first, so the order is always the same. If some nodes
    /// are never placed, they wait on each other: a cycle.
    ///
    /// Worked example: nodes 0 (no deps), 1 (deps 0), 2 (deps 0), 3 (deps 1, 2).
    /// Counts 0:0, 1:1, 2:1, 3:2. Place 0 → counts 1:0, 2:0. Place 1 → 3:1.
    /// Place 2 → 3:0. Place 3. Order **[0, 1, 2, 3]**.
    ///
    /// # Errors
    /// - [`PlanError::DuplicateId`] if two nodes share an id.
    /// - [`PlanError::UnknownDep`] if a dependency names no node.
    /// - [`PlanError::Cycle`] if the dependencies loop.
    pub fn topo_order(&self) -> Result<Vec<usize>, PlanError> {
        let mut pending: BTreeMap<usize, usize> = BTreeMap::new();
        for n in &self.nodes {
            if pending.insert(n.id, 0).is_some() {
                return Err(PlanError::DuplicateId(n.id));
            }
        }
        let mut waiters: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for n in &self.nodes {
            for &dep in &n.deps {
                if !pending.contains_key(&dep) {
                    return Err(PlanError::UnknownDep { node: n.id, dep });
                }
                waiters.entry(dep).or_default().push(n.id);
                if let Some(c) = pending.get_mut(&n.id) {
                    *c += 1;
                }
            }
        }

        let mut ready: BTreeSet<usize> = pending
            .iter()
            .filter(|(_, c)| **c == 0)
            .map(|(id, _)| *id)
            .collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(id) = ready.pop_first() {
            order.push(id);
            for w in waiters.get(&id).map(Vec::as_slice).unwrap_or_default() {
                if let Some(c) = pending.get_mut(w) {
                    *c -= 1;
                    if *c == 0 {
                        ready.insert(*w);
                    }
                }
            }
        }

        if order.len() == pending.len() {
            Ok(order)
        } else {
            let placed: BTreeSet<usize> = order.into_iter().collect();
            let left = pending
                .keys()
                .filter(|id| !placed.contains(id))
                .copied()
                .collect();
            Err(PlanError::Cycle(left))
        }
    }

    /// The graph as a Mermaid flowchart (left to right) for the web UI.
    ///
    /// One line per node (`n1["Answer T1"]`), then one line per edge
    /// (`n0 --> n1`). Labels never contain `"`, so no escaping is needed.
    ///
    /// ```text
    /// graph LR
    ///   n0["Answer T1"]
    ///   n1["Stop"]
    ///   n0 --> n1
    /// ```
    pub fn mermaid(&self) -> String {
        let mut out = String::from("graph LR\n");
        for n in &self.nodes {
            // Writing to a String cannot fail.
            let _ = writeln!(out, "  n{}[\"{}\"]", n.id, n.kind.label());
        }
        for n in &self.nodes {
            for dep in &n.deps {
                let _ = writeln!(out, "  n{dep} --> n{}", n.id);
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
