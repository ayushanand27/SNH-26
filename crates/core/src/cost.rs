//! What each model call costs, a log of every call, and per-tier summaries.
//!
//! # The cost formula
//! Providers bill input and output tokens at different prices per million:
//!
//! ```text
//! usd = (tokens_in × price_in_per_1m + tokens_out × price_out_per_1m) / 1,000,000
//! inr = usd × usd_to_inr
//! ```
//!
//! Worked example, T1 (gpt-oss-20b, $0.075 in / $0.30 out), 1,000 tokens in and
//! 500 out: 1,000 × 0.075 = 75, 500 × 0.30 = 150, (75 + 150) / 1,000,000 =
//! **$0.000225**, × 92.35 = **₹0.02078**.
//!
//! `tokens_out` must be the provider's own count, which includes hidden
//! reasoning tokens. Counting only the visible answer would under-report cost.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::config::Settings;

/// Why a cost could not be worked out or a log could not be used.
#[derive(Debug, thiserror::Error)]
pub enum CostError {
    /// No tier in `config.toml` lists this model, so we have no price for it.
    #[error("No price in config.toml for model {0:?}")]
    UnknownModel(String),
    /// The call log could not be opened, written or read.
    #[error("Call log {path}: {message}")]
    Log {
        /// The log file.
        path: PathBuf,
        /// What went wrong.
        message: String,
    },
}

/// USD cost of one call with `tokens_in` prompt tokens and `tokens_out` output tokens.
///
/// See the module docs for the formula and a worked example.
///
/// # Errors
/// Returns [`CostError::UnknownModel`] if no tier serves `model`.
pub fn cost_usd(
    settings: &Settings,
    model: &str,
    tokens_in: u64,
    tokens_out: u64,
) -> Result<f64, CostError> {
    let tier = settings
        .tier_for_model(model)
        .ok_or_else(|| CostError::UnknownModel(model.to_string()))?;
    // u64 → f64 is exact for any token count below 2^53.
    let usd = (tokens_in as f64 * tier.price_in_per_1m_usd
        + tokens_out as f64 * tier.price_out_per_1m_usd)
        / 1_000_000.0;
    Ok(usd)
}

/// The `q`-th percentile of `values` (0–100), or 0.0 for an empty list.
///
/// Uses linear interpolation, the same rule as NumPy's default:
///
/// ```text
/// sort the values, rank = q / 100 × (n − 1)
/// lo = floor(rank), hi = ceil(rank)
/// result = v[lo] + (v[hi] − v[lo]) × (rank − lo)
/// ```
///
/// Worked example, values 1..=20, q = 95: rank = 0.95 × 19 = 18.05, so lo = 18
/// (value 19), hi = 19 (value 20), result = 19 + (20 − 19) × 0.05 = **19.05**.
///
/// # Examples
/// ```
/// let v: Vec<f64> = (1..=20).map(f64::from).collect();
/// let p95 = kisanroute_core::cost::percentile(&v, 95.0);
/// assert!((p95 - 19.05).abs() < 1e-9);
/// ```
pub fn percentile(values: &[f64], q: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    let rank = (q / 100.0).clamp(0.0, 1.0) * (v.len() - 1) as f64;
    // rank is in 0..=len-1, so both indexes are in bounds.
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    match (v.get(lo), v.get(hi)) {
        // a + (b - a) * f is kept for finite gaps so committed p95 figures
        // stay bit-identical; `b - a` overflows for [-MAX, MAX] (use the
        // weighted mean), and inf - inf is NaN when lo == hi (return a).
        (Some(a), Some(_)) if lo == hi => *a,
        (Some(a), Some(b)) => {
            let f = rank - lo as f64;
            let gap = b - a;
            if gap.is_finite() {
                a + gap * f
            } else {
                a * (1.0 - f) + b * f
            }
        }
        _ => 0.0,
    }
}

/// What the caller knows about a call before prices are applied.
#[derive(Debug, Clone)]
pub struct CallMeta {
    /// Which run this call belongs to (one eval run, one demo session).
    pub run_id: String,
    /// Question id.
    pub qid: String,
    /// Tier name, e.g. `T1`.
    pub tier: String,
    /// Model id.
    pub model: String,
    /// Which DAG node made the call, e.g. `answer` or `self_check`.
    pub node: String,
    /// Prompt tokens, as the provider reported them.
    pub tokens_in: u64,
    /// Output tokens (reasoning included), as the provider reported them.
    pub tokens_out: u64,
    /// Wall-clock milliseconds for the call.
    pub ms: f64,
    /// True if the answer came from our disk cache and no money was spent.
    pub cached: bool,
}

/// One line of the call log: a call plus its cost in USD and INR.
///
/// A cached call keeps the cost it would have had, so eval tables show what a
/// route really costs; `cached` says no money was spent this time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallRecord {
    /// See [`CallMeta::run_id`].
    pub run_id: String,
    /// See [`CallMeta::qid`].
    pub qid: String,
    /// See [`CallMeta::tier`].
    pub tier: String,
    /// See [`CallMeta::model`].
    pub model: String,
    /// See [`CallMeta::node`].
    pub node: String,
    /// See [`CallMeta::tokens_in`].
    pub tokens_in: u64,
    /// See [`CallMeta::tokens_out`].
    pub tokens_out: u64,
    /// See [`CallMeta::ms`].
    pub ms: f64,
    /// Cost in US dollars, from [`cost_usd`].
    pub usd: f64,
    /// Cost in rupees: `usd × usd_to_inr`.
    pub inr: f64,
    /// See [`CallMeta::cached`].
    pub cached: bool,
    /// Unix time in seconds when the record was made.
    pub ts: f64,
}

impl CallRecord {
    /// Price a call and stamp it with the current time.
    ///
    /// # Errors
    /// Returns [`CostError::UnknownModel`] if the model has no price.
    pub fn new(settings: &Settings, meta: CallMeta) -> Result<Self, CostError> {
        let usd = cost_usd(settings, &meta.model, meta.tokens_in, meta.tokens_out)?;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        Ok(Self {
            run_id: meta.run_id,
            qid: meta.qid,
            tier: meta.tier,
            model: meta.model,
            node: meta.node,
            tokens_in: meta.tokens_in,
            tokens_out: meta.tokens_out,
            ms: meta.ms,
            usd,
            inr: usd * settings.usd_to_inr,
            cached: meta.cached,
            ts,
        })
    }
}

/// Appends one JSON line per call to a file (JSONL).
///
/// Takes `&mut self`, so only one writer at a time. The async layer wraps it
/// in a lock when several tasks share it.
#[derive(Debug)]
pub struct CallLog {
    path: PathBuf,
    file: File,
}

impl CallLog {
    /// Open (or create) the log for appending, creating parent folders.
    ///
    /// # Errors
    /// Returns [`CostError::Log`] if the folder or file can't be created.
    pub fn open(path: &Path) -> Result<Self, CostError> {
        let err = |e: std::io::Error| log_err(path, &e);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(err)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(err)?;
        Ok(Self {
            path: path.to_path_buf(),
            file,
        })
    }

    /// Write one record as one line.
    ///
    /// # Errors
    /// Returns [`CostError::Log`] if the write fails.
    pub fn append(&mut self, record: &CallRecord) -> Result<(), CostError> {
        let mut line = serde_json::to_string(record).map_err(|e| log_err(&self.path, &e))?;
        line.push('\n');
        // One write call, so two handles on the same file cannot split a record
        // between them (`writeln!` issues the text and the newline separately).
        self.file
            .write_all(line.as_bytes())
            .map_err(|e| log_err(&self.path, &e))
    }
}

/// Read every record back. A missing file means no records yet.
///
/// # Errors
/// Returns [`CostError::Log`] if the file can't be read or a line isn't a record.
pub fn read_records(path: &Path) -> Result<Vec<CallRecord>, CostError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let file = File::open(path).map_err(|e| log_err(path, &e))?;
    let mut out = Vec::new();
    for line in BufReader::new(file).lines() {
        let line = line.map_err(|e| log_err(path, &e))?;
        if line.trim().is_empty() {
            continue;
        }
        out.push(serde_json::from_str(&line).map_err(|e| log_err(path, &e))?);
    }
    Ok(out)
}

fn log_err(path: &Path, e: &dyn std::fmt::Display) -> CostError {
    CostError::Log {
        path: path.to_path_buf(),
        message: e.to_string(),
    }
}

/// Per-tier totals for the results table.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TierSummary {
    /// Number of calls.
    pub calls: usize,
    /// How many of those came from the cache.
    pub cached_calls: usize,
    /// Number of different questions.
    pub questions: usize,
    /// Sum of `inr` over all calls.
    pub total_inr: f64,
    /// `total_inr / questions × 1000`: the headline cost figure.
    pub inr_per_1000_questions: f64,
    /// Median latency in ms.
    pub p50_ms: f64,
    /// 95th-percentile latency in ms: 1 call in 20 is slower than this.
    pub p95_ms: f64,
}

/// Group records by tier (sorted by tier name) and total them.
///
/// INR per 1,000 questions divides by *questions*, not calls, because one
/// question can need several calls (self-check samples, escalation).
pub fn summarise(records: &[CallRecord]) -> BTreeMap<String, TierSummary> {
    let mut by_tier: BTreeMap<&str, Vec<&CallRecord>> = BTreeMap::new();
    for r in records {
        by_tier.entry(r.tier.as_str()).or_default().push(r);
    }
    by_tier
        .into_iter()
        .map(|(tier, rs)| {
            let total_inr: f64 = rs.iter().map(|r| r.inr).sum();
            let questions = rs
                .iter()
                .map(|r| r.qid.as_str())
                .collect::<BTreeSet<_>>()
                .len();
            let ms: Vec<f64> = rs.iter().map(|r| r.ms).collect();
            let per_1000 = if questions == 0 {
                0.0
            } else {
                total_inr / questions as f64 * 1000.0
            };
            let summary = TierSummary {
                calls: rs.len(),
                cached_calls: rs.iter().filter(|r| r.cached).count(),
                questions,
                total_inr,
                inr_per_1000_questions: per_1000,
                p50_ms: percentile(&ms, 50.0),
                p95_ms: percentile(&ms, 95.0),
            };
            (tier.to_string(), summary)
        })
        .collect()
}

#[cfg(test)]
#[path = "cost_tests.rs"]
mod tests;
