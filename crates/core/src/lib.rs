//! Pure logic for KisanRoute, a cost-aware router for farmer questions.
//!
//! This crate has no network and no async code, so its tests run in seconds
//! and every number in the README can be checked against a test here.
//!
//! Modules:
//! - [`config`]: reads `config.toml` and API keys into one checked [`Settings`].
//! - [`cost`]: what one model call costs in USD and INR, the call log, and
//!   per-tier summaries (INR per 1,000 questions, p50/p95 latency).
//! - [`budget`]: the hard per-question rupee budget checked before every model call.
//! - [`data`]: BhashaBench-Krishi MCQs and KCC rows: normalise, split, freeze.
//! - [`bm25`]: keyword retrieval over the KCC corpus.
//! - [`dose`]: the pesticide-dose safety gate.
//! - [`estimator`]: the complexity estimator that picks a route.
//! - [`plan`]: the model/tool graph (DAG) for each route.
//! - [`evidence`]: code-only check of how much of an answer the passages back up.
//! - [`guard`]: input/output guardrails and abstention (all rule-based, no model call).
//! - [`safety`]: default-deny dose gate (verified rows only) and the
//!   confidence invariant `final = min(model, evidence, gate)`.
//! - [`confidence`]: answer parsing, vote agreement, escalation rule.
//! - [`eval`]: replay policies over stored outputs; accuracy, cost, CIs, ECE, Pareto.
#![warn(missing_docs)]

pub mod bm25;
pub mod budget;
pub mod calibrate;
pub mod confidence;
pub mod config;
pub mod cost;
pub mod data;
pub mod dose;
pub mod estimator;
pub mod eval;
pub mod evidence;
pub mod graph;
pub mod guard;
pub mod label;
pub mod needs;
pub mod normalize;
pub mod plan;
pub mod route_split;
pub mod safety;
pub mod stop;
#[cfg(test)]
pub(crate) mod testdata;

pub use crate::config::{ConfigError, Keys, Paths, Settings, Tier, VerifierCfg, VerifierMode};
pub use crate::cost::{CallLog, CallMeta, CallRecord, CostError, TierSummary};
