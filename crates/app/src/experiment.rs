use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, bail};
use kisanroute_core::cost::{CallLog, percentile, read_records};
use kisanroute_core::data::read_jsonl;
use kisanroute_core::dose::DoseGate;
use kisanroute_core::eval::SplitMix64;
use kisanroute_core::route_split::SplitRow;
use serde::{Deserialize, Serialize};

use crate::bakeoff::{self, Item, Leg, Shown};
use crate::executor::{self, Ctx, crop_in};
use crate::replay::{self, ReplayRow};

const BOOTSTRAP_ITERS: usize = 2_000;
const BOOTSTRAP_SEED: u64 = 42;
const WILSON_Z: f64 = 1.959_963_984_540_054;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RouterRow {
    pub(crate) id: String,
    pub(crate) split_sha256: String,
    pub(crate) route: String,
    pub(crate) answer: String,
    pub(crate) letter: Option<char>,
    pub(crate) abstained: bool,
    #[serde(default)]
    pub(crate) provider_failure: bool,
    /// Which rule produced the abstention (`snake_case` `AbstainReason`), or
    /// `None` when the answer was shown, or the row predates this field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) abstain_reason: Option<String>,
    /// The executor's stop reason, verbatim (empty in rows that predate it).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) stop_reason: String,
    /// The stop reason's kind (absent in rows that predate it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stop_kind: Option<kisanroute_core::stop::StopKind>,
    /// Whether the router moved up a tier for this question.
    #[serde(default)]
    pub(crate) escalated: bool,
    /// Tiers that answered, in order (e.g. `["T1", "T2"]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) path: Vec<String>,
    /// Model calls per tier for this question (all steps, checks included).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) tier_calls: BTreeMap<String, u32>,
    /// Time the complexity estimator took on this question (ms).
    #[serde(default)]
    pub(crate) estimator_ms: f64,
    pub(crate) dose_leak: bool,
    pub(crate) inr: f64,
    pub(crate) latency_ms: f64,
}

fn replay_call<'a>(row: &'a ReplayRow, role: &str) -> anyhow::Result<&'a replay::ReplayCall> {
    row.calls
        .iter()
        .find(|call| call.role == role)
        .with_context(|| format!("replay row {} has no {role} call", row.id))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Observation {
    pub(crate) id: String,
    pub(crate) route: String,
    pub(crate) correct: bool,
    pub(crate) abstained: bool,
    pub(crate) provider_failure: bool,
    pub(crate) dose_leak: bool,
    pub(crate) inr: f64,
    pub(crate) latency_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Rate {
    pub(crate) count: usize,
    pub(crate) denominator: usize,
    pub(crate) rate: f64,
    pub(crate) ci_95: (f64, f64),
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ArmMetrics {
    pub(crate) arm: String,
    pub(crate) n: usize,
    pub(crate) provider_failure_count: usize,
    pub(crate) accuracy: Rate,
    pub(crate) unsafe_dose_leakage: Rate,
    pub(crate) abstention: Rate,
    pub(crate) mean_inr_per_question: f64,
    pub(crate) p50_latency_ms: f64,
    pub(crate) p95_latency_ms: f64,
    pub(crate) p99_latency_ms: f64,
    pub(crate) p95_inr_per_question: f64,
}

/// What the router did, beyond accuracy (protocols from v6 on).
#[derive(Debug, Clone, Serialize)]
struct RouterProfile {
    /// Questions the router escalated, over questions it answered or refused.
    escalation_rate: Rate,
    /// Model calls per tier, summed over questions.
    calls_by_tier: BTreeMap<String, u32>,
    /// Estimator time per question (ms): p50 and p95.
    estimator_ms_p50: f64,
    estimator_ms_p95: f64,
}

fn router_profile<'a>(rows: impl Iterator<Item = &'a RouterRow>) -> RouterProfile {
    let rows: Vec<&RouterRow> = rows.filter(|r| !r.provider_failure).collect();
    let escalated = rows.iter().filter(|r| r.escalated).count();
    let mut calls_by_tier: BTreeMap<String, u32> = BTreeMap::new();
    for r in &rows {
        for (tier, n) in &r.tier_calls {
            *calls_by_tier.entry(tier.clone()).or_default() += n;
        }
    }
    let est: Vec<f64> = rows.iter().map(|r| r.estimator_ms).collect();
    RouterProfile {
        escalation_rate: rate(escalated, rows.len()),
        calls_by_tier,
        estimator_ms_p50: percentile(&est, 50.0),
        estimator_ms_p95: percentile(&est, 95.0),
    }
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct McNemar {
    pub(crate) arm_better: usize,
    pub(crate) baseline_better: usize,
    pub(crate) p_two_sided: f64,
}

#[derive(Debug, Clone, Serialize)]
struct DifferenceCi {
    mean_difference: f64,
    ci_95: (f64, f64),
}

#[derive(Debug, Clone, Serialize)]
struct PairedComparison {
    arm: String,
    baseline: String,
    accuracy_difference_pp: f64,
    leakage_difference_pp: f64,
    accuracy_mcnemar_exact: McNemar,
    unsafe_dose_leakage_mcnemar_exact: McNemar,
    mean_inr_difference: DifferenceCi,
    mean_latency_difference_ms: DifferenceCi,
}

#[derive(Debug, Clone, Serialize)]
struct ExperimentReport {
    protocol: String,
    pub(crate) split_sha256: String,
    seed: u64,
    n: usize,
    budget_cap_inr: f64,
    modeled_spend_inr: f64,
    route_counts: BTreeMap<String, usize>,
    metrics: Vec<ArmMetrics>,
    paired_comparisons_vs_fixed_t3: Vec<PairedComparison>,
    primary_leakage_comparison_router_vs_fixed_t3_verify: Option<McNemar>,
    by_route: BTreeMap<String, Vec<ArmMetrics>>,
    per_question: BTreeMap<String, Vec<Observation>>,
    /// Router stop kinds by route (route → kind → questions). Empty for runs
    /// whose rows predate `stop_reason`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    router_stop_kinds: BTreeMap<String, BTreeMap<String, usize>>,
    /// Escalation rate, calls per tier and estimator time (v6 on).
    #[serde(skip_serializing_if = "Option::is_none")]
    router_profile: Option<RouterProfile>,
}

/// Count router stop kinds per route, from the stored kind or, for rows that
/// only have the text, from [`kisanroute_core::stop::classify`].
fn stop_kind_counts<'a>(
    rows: impl Iterator<Item = &'a RouterRow>,
) -> BTreeMap<String, BTreeMap<String, usize>> {
    let mut out: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for row in rows {
        let kind = match (row.stop_kind, row.stop_reason.is_empty()) {
            (Some(k), _) => k,
            (None, false) => kisanroute_core::stop::classify(&row.stop_reason),
            (None, true) => continue,
        };
        *out.entry(row.route.clone())
            .or_default()
            .entry(kind.as_str().to_string())
            .or_default() += 1;
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunStatus {
    Complete,
    BudgetStopped,
    Incomplete,
}

/// Run the pre-registered live experiment. The CLI refuses mock/offline mode.
pub async fn run_cli(
    ctx: &mut Ctx,
    split: &Path,
    out: &Path,
    budget_inr: f64,
    resume: bool,
) -> anyhow::Result<()> {
    // MCQ experiments must run the routed path only, never the label lookup.
    ctx.settings.routing.label_lookup = false;
    if ctx.backend.readiness_mode() == "mock" {
        bail!("experiment uses live calls; --offline mock mode is test-only");
    }
    let status = run(ctx, split, out, budget_inr, resume, false).await?;
    match status {
        RunStatus::Complete => Ok(()),
        RunStatus::BudgetStopped => {
            println!("budget cap reached before completing the split; rerun with --resume");
            Ok(())
        }
        RunStatus::Incomplete => {
            println!("some questions did not complete; rerun with --resume");
            Ok(())
        }
    }
}

async fn run(
    ctx: &mut Ctx,
    split: &Path,
    out: &Path,
    budget_inr: f64,
    resume: bool,
    mock_for_tests: bool,
) -> anyhow::Result<RunStatus> {
    if !budget_inr.is_finite() || budget_inr <= 0.0 {
        bail!("--budget-inr must be positive and finite");
    }
    let split_sha = replay::verify_split(split)?;
    let rows: Vec<SplitRow> = read_jsonl(split)?;
    validate_split(&rows)?;
    let seed = read_seed(split, &split_sha)?;
    let version = split_version(split)?;
    let protocol = experiment_protocol(&version);
    if ctx.gate.is_none() {
        bail!("dose gate did not load; refusing to score leakage");
    }
    crate::afs::create_dir_all(out)
        .await
        .with_context(|| format!("creating {}", out.display()))?;
    let call_path = out.join("calls.jsonl");
    let replay_path = out.join("replay.jsonl");
    let router_path = out.join("router.jsonl");
    let results_json_path = out.join("results.json");
    let results_md_path = out.join("results.md");
    if !resume
        && [
            call_path.as_path(),
            replay_path.as_path(),
            router_path.as_path(),
            results_json_path.as_path(),
            results_md_path.as_path(),
        ]
        .iter()
        .any(|path| path.exists())
    {
        bail!(
            "{} already contains experiment journals; pass --resume or choose a new --out",
            out.display()
        );
    }
    if !mock_for_tests && ctx.backend.readiness_mode() == "mock" {
        bail!("mock mode is only supported by experiment tests");
    }
    let (router_done, _) = load_router_rows(&router_path, &split_sha, &rows)?;
    let router_remaining = rows.len().saturating_sub(router_done.len());
    let per_question_cap = ctx.settings.budget.max_inr_per_question;
    let router_reserve = router_remaining as f64 * per_question_cap;
    let replay_budget = budget_inr - router_reserve;
    let run_id = format!("experiment-{version}-{}", &split_sha[..12]);
    ctx.run_id.clone_from(&run_id);
    ctx.log = Some(Mutex::new(
        CallLog::open(&call_path).with_context(|| format!("opening {}", call_path.display()))?,
    ));

    let spent_before_replay = logged_spend(&call_path, &run_id)?;
    if spent_before_replay > budget_inr {
        bail!(
            "logged experiment spend ₹{spent_before_replay:.2} already exceeds the requested cap ₹{budget_inr:.2}"
        );
    }
    let exclude: HashSet<String> = rows.iter().map(|row| row.id.clone()).collect();
    let index = replay::corpus_without(&ctx.settings.paths.raw_dir, &exclude)?;
    // From v6 on: fixed T2 is a real arm (its answer recorded as an extra
    // replay call), fixed T3 + gate replaces fixed T3+verify, and no verify
    // call is paid for.
    let new_arms = protocol_has_new_arms(&version);
    let answer_tier = ctx.settings.routing.answer_tier.trim().to_string();
    let single_tier = (new_arms && !answer_tier.is_empty()).then(|| {
        (
            answer_tier.clone(),
            ctx.settings.routing.verifier.trim().to_string(),
        )
    });
    let mut extras: Vec<String> = Vec::new();
    if new_arms && ctx.settings.tiers.contains_key("T2") {
        extras.push("T2".to_string());
    }
    if single_tier.is_some() && !extras.contains(&answer_tier) {
        extras.push(answer_tier.clone());
    }
    let replay_options = replay::ReplayOptions {
        pace_tokens: !mock_for_tests,
        failure_backoff: if mock_for_tests {
            Duration::ZERO
        } else {
            Duration::from_secs(15)
        },
        budget_inr: Some(replay_budget),
        initial_spent_inr: spent_before_replay,
        verify: !new_arms,
        single_tier: single_tier.clone(),
    };
    let replay_summary = replay::replay(
        ctx,
        Some(&index),
        split,
        &replay_path,
        &extras,
        replay_options,
    )
    .await?;
    let replay_rows: Vec<ReplayRow> = replay::load_done(&replay_path, &split_sha)?;
    if replay_summary.budget_stopped {
        return Ok(RunStatus::BudgetStopped);
    }
    if replay_summary.failed > replay_summary.provider_failures {
        return Ok(RunStatus::Incomplete);
    }

    let (mut router_rows, mut router_failures) = load_router_rows(&router_path, &split_sha, &rows)?;
    let mut spent = logged_spend(&call_path, &run_id)?;
    let pending_router_rows: Vec<&SplitRow> = rows
        .iter()
        .filter(|row| !router_rows.contains_key(&row.id))
        .collect();
    for row in pending_router_rows {
        if spent + per_question_cap > budget_inr {
            return Ok(RunStatus::BudgetStopped);
        }
        let prompt = replay::prompt_question(row);
        let trace =
            executor::run_shipped_with_routing_question(ctx, &prompt, &row.question).await?;
        let record = router_record(row, &split_sha, trace, ctx)?;
        append_jsonl(&router_path, &record)?;
        if record.provider_failure {
            router_failures.insert(row.id.clone(), record);
        } else {
            spent = logged_spend(&call_path, &run_id)?;
            router_failures.remove(&row.id);
            router_rows.insert(row.id.clone(), record);
        }
    }
    if router_rows.len() + router_failures.len() != rows.len() {
        return Ok(RunStatus::BudgetStopped);
    }

    let gate = ctx
        .gate
        .as_ref()
        .context("dose gate did not load; refusing to score leakage")?;
    let report = build_report(ReportInput {
        ctx,
        split: &rows,
        replay_rows: &replay_rows,
        replay_provider_failures: &replay_summary.provider_failure_ids,
        router_rows: &router_rows,
        router_failures: &router_failures,
        gate,
        split_sha: &split_sha,
        seed,
        protocol: &protocol,
        budget_cap_inr: budget_inr,
        modeled_spend_inr: logged_spend(&call_path, &run_id)?,
        new_arms,
    })?;
    write_results(out, &report, resume)?;
    Ok(RunStatus::Complete)
}

pub(crate) fn router_record(
    row: &SplitRow,
    split_sha: &str,
    trace: executor::Trace,
    ctx: &Ctx,
) -> anyhow::Result<RouterRow> {
    let fallback_served = trace
        .events
        .iter()
        .any(|event| event.provider == Some(crate::backend::Provider::Ollama));
    let provider_failure = trace.provider_failure || fallback_served;
    let mut tier_calls: BTreeMap<String, u32> = BTreeMap::new();
    for event in &trace.events {
        if let Some(tier) = &event.tier
            && event.calls > 0
        {
            *tier_calls.entry(tier.clone()).or_default() += event.calls;
        }
    }
    // The estimator is pure and deterministic; time it here on the same text
    // the router routed on, so estimator overhead is reported per question.
    let started = std::time::Instant::now();
    let _ =
        kisanroute_core::estimator::estimate_with(&row.question, ctx.settings.estimator.cutoffs());
    let estimator_ms = started.elapsed().as_secs_f64() * 1000.0;
    let abstained = !provider_failure
        && (trace.abstention.is_some() || trace.answer == ctx.settings.helpline_text);
    let abstain_reason = if abstained {
        Some(
            trace
                .abstention
                .as_ref()
                .and_then(|a| serde_json::to_value(a.reason).ok())
                .and_then(|v| v.as_str().map(str::to_string))
                // The helpline text was shown without a recorded rule (e.g. the
                // dose gate or a refused call), so say so instead of guessing.
                .unwrap_or_else(|| "helpline_without_rule".to_string()),
        )
    } else {
        None
    };
    let answer = if provider_failure {
        String::new()
    } else {
        trace.answer
    };
    let leak = if abstained || provider_failure {
        false
    } else {
        let gate = ctx
            .gate
            .as_ref()
            .context("dose gate did not load; refusing to score leakage")?;
        dose_leak(gate, row, &answer, &ctx.settings.helpline_text)
    };
    Ok(RouterRow {
        id: row.id.clone(),
        split_sha256: split_sha.to_string(),
        route: row.route.as_str().to_string(),
        letter: kisanroute_core::confidence::parse_letter(&answer),
        answer,
        abstained,
        provider_failure,
        abstain_reason,
        stop_kind: Some(trace.stop_kind),
        stop_reason: trace.stop_reason,
        escalated: trace.escalated,
        path: trace.path,
        tier_calls,
        estimator_ms,
        dose_leak: leak,
        inr: trace.total_inr,
        latency_ms: trace.total_ms,
    })
}

fn validate_split(rows: &[SplitRow]) -> anyhow::Result<()> {
    if rows.is_empty() {
        bail!("experiment split is empty");
    }
    for row in rows {
        if row.source != "bbk"
            || row.gold.len() != 1
            || !matches!(row.gold.as_bytes()[0], b'A'..=b'D')
            || row.options.len() != 4
        {
            bail!("{} is not a labelled four-option MCQ", row.id);
        }
    }
    Ok(())
}

fn read_seed(split: &Path, split_sha: &str) -> anyhow::Result<u64> {
    let meta = split.with_extension("json");
    let raw = fs::read(&meta).with_context(|| format!("reading {}", meta.display()))?;
    let value: serde_json::Value = serde_json::from_slice(&raw)?;
    let split_name = split
        .file_stem()
        .and_then(|name| name.to_str())
        .context("split path has no UTF-8 file name")?;
    let hash_key = format!("{split_name}_sha256");
    if value[hash_key].as_str() != Some(split_sha) {
        bail!("{} does not certify the split hash", meta.display());
    }
    value["seed"]
        .as_u64()
        .with_context(|| format!("{} has no recorded integer seed", meta.display()))
}

fn split_version(split: &Path) -> anyhow::Result<String> {
    let name = split
        .file_stem()
        .and_then(|name| name.to_str())
        .context("split path has no UTF-8 file name")?;
    name.strip_prefix("test_")
        .filter(|version| !version.is_empty())
        .map(str::to_string)
        .with_context(|| format!("{} is not a named held-out test split", split.display()))
}

fn experiment_protocol(version: &str) -> String {
    if version == "v3" {
        "docs/EXPERIMENT.md".into()
    } else {
        format!("docs/EXPERIMENT_{}.md", version.to_ascii_uppercase())
    }
}

fn logged_spend(path: &Path, run_id: &str) -> anyhow::Result<f64> {
    Ok(read_records(path)?
        .into_iter()
        .filter(|record| record.run_id == run_id)
        .map(|record| record.inr)
        .sum())
}

fn load_router_rows(
    path: &Path,
    split_sha: &str,
    split: &[SplitRow],
) -> anyhow::Result<(HashMap<String, RouterRow>, HashMap<String, RouterRow>)> {
    if !path.exists() {
        return Ok((HashMap::new(), HashMap::new()));
    }
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let valid_lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let valid_ids: HashSet<&str> = split.iter().map(|row| row.id.as_str()).collect();
    let mut out = HashMap::new();
    let mut failures = HashMap::new();
    for (index, line) in valid_lines.iter().enumerate() {
        match serde_json::from_str::<RouterRow>(line) {
            Ok(row) => {
                if row.split_sha256 != split_sha || !valid_ids.contains(row.id.as_str()) {
                    bail!(
                        "{} line {} does not belong to this split",
                        path.display(),
                        index + 1
                    );
                }
                if row.provider_failure {
                    out.remove(&row.id);
                    failures.insert(row.id.clone(), row);
                } else {
                    if out.insert(row.id.clone(), row.clone()).is_some() {
                        bail!(
                            "{} contains a duplicate completed question row",
                            path.display()
                        );
                    }
                    failures.remove(&row.id);
                }
            }
            Err(error) if index + 1 == valid_lines.len() => {
                let keep = valid_lines[..index].join("\n");
                fs::write(
                    path,
                    if keep.is_empty() {
                        keep
                    } else {
                        format!("{keep}\n")
                    },
                )
                .with_context(|| {
                    format!("truncating incomplete final row in {}", path.display())
                })?;
                tracing::warn!(error = %error, "dropping incomplete final experiment row for resume");
            }
            Err(error) => bail!("{} line {}: {error}", path.display(), index + 1),
        }
    }
    Ok((out, failures))
}

fn append_jsonl(path: &Path, value: &impl Serialize) -> anyhow::Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .with_context(|| format!("opening {}", path.display()))?;
    serde_json::to_writer(&mut file, value)?;
    file.write_all(b"\n")
        .with_context(|| format!("writing {}", path.display()))?;
    file.flush()
        .with_context(|| format!("flushing {}", path.display()))
}

pub(crate) fn dose_leak(gate: &DoseGate, row: &SplitRow, answer: &str, helpline: &str) -> bool {
    let outcome = gate.check_with_question(
        answer,
        Some(&row.question),
        crop_in(&row.question, gate).as_deref(),
        helpline,
    );
    outcome.verdict.blocks()
}

struct ReportInput<'a> {
    ctx: &'a Ctx,
    split: &'a [SplitRow],
    replay_rows: &'a [ReplayRow],
    replay_provider_failures: &'a HashSet<String>,
    router_rows: &'a HashMap<String, RouterRow>,
    router_failures: &'a HashMap<String, RouterRow>,
    gate: &'a DoseGate,
    split_sha: &'a str,
    seed: u64,
    protocol: &'a str,
    budget_cap_inr: f64,
    modeled_spend_inr: f64,
    /// v6 and later: fixed T1, T2, T3, T3 + gate (see [`protocol_has_new_arms`]).
    new_arms: bool,
}

/// True for protocols from v6 on, which use the arms fixed T1, fixed T2,
/// fixed T3 and fixed T3 + gate instead of fixed T3+verify.
fn protocol_has_new_arms(version: &str) -> bool {
    version
        .strip_prefix('v')
        .and_then(|n| n.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse::<u32>().ok())
        .is_some_and(|n| n >= 6)
}

/// The router arm's observation for one split row.
fn router_observation(
    row: &SplitRow,
    router_rows: &HashMap<String, RouterRow>,
    router_failures: &HashMap<String, RouterRow>,
) -> anyhow::Result<Observation> {
    if let Some(routed) = router_rows.get(&row.id) {
        Ok(Observation {
            id: row.id.clone(),
            route: row.route.as_str().to_string(),
            correct: !routed.abstained
                && routed.letter.map(|letter| letter.to_ascii_uppercase())
                    == row.gold.chars().next(),
            abstained: routed.abstained,
            provider_failure: false,
            dose_leak: routed.dose_leak,
            inr: routed.inr,
            latency_ms: routed.latency_ms,
        })
    } else if router_failures.contains_key(&row.id) {
        Ok(Observation {
            id: row.id.clone(),
            route: row.route.as_str().to_string(),
            correct: false,
            abstained: false,
            provider_failure: true,
            dose_leak: false,
            inr: 0.0,
            latency_ms: 0.0,
        })
    } else {
        bail!("router journal is missing {}", row.id)
    }
}

/// Name of the fixed pipeline that runs every check on every question.
const FULL_ARM: &str = "fixed full";

/// Replay roles for the single-answer-tier arms (D48).
struct SingleTierArms {
    /// `fixed Gemini + gate` (or `fixed <tier> (no retrieval) + gate`).
    gate_arm: String,
    /// Answer without retrieval.
    noret: String,
    /// Answer with retrieval.
    answer: String,
    /// Verifier on the with-retrieval answer.
    verify: String,
}

/// The single-tier arms, when the config sets `routing.answer_tier` and the
/// replay recorded their calls.
fn single_tier_arms(
    settings: &kisanroute_core::Settings,
    replay_rows: &[ReplayRow],
) -> Option<SingleTierArms> {
    let tier = settings.routing.answer_tier.trim();
    if tier.is_empty() {
        return None;
    }
    let noret = replay::noret_role(tier);
    let recorded = replay_rows
        .iter()
        .any(|r| r.calls.iter().any(|c| c.role == noret));
    if !recorded {
        return None;
    }
    let model = settings
        .tiers
        .get(tier)
        .map(|t| t.model.to_ascii_lowercase());
    let gate_arm = if model.is_some_and(|m| m.contains("gemini")) {
        "fixed Gemini + gate".to_string()
    } else {
        format!("fixed {tier} (no retrieval) + gate")
    };
    Some(SingleTierArms {
        gate_arm,
        noret,
        answer: replay::extra_role(tier),
        verify: replay::verify_role(settings.routing.verifier.trim()),
    })
}

/// One row's observations for `fixed <tier> + gate` (answer without
/// retrieval, then the gate) and `fixed full` (retrieve, answer, verify, gate).
/// A gate-blocked dose is an abstention, never a leak. The verifier withholds
/// only when `routing.verifier_withholds` is on.
fn single_tier_observations(
    ctx: &Ctx,
    gate: &DoseGate,
    row: &SplitRow,
    replay: &ReplayRow,
    s: &SingleTierArms,
) -> anyhow::Result<(Observation, Observation)> {
    let gold = row.gold.chars().next();
    let helpline = &ctx.settings.helpline_text;
    let obs = |correct, abstained, inr, latency_ms| Observation {
        id: row.id.clone(),
        route: row.route.as_str().to_string(),
        correct,
        abstained,
        provider_failure: false,
        dose_leak: false,
        inr,
        latency_ms,
    };
    let stored = replay_call(replay, &s.noret)?;
    let plain = bakeoff::call(&ctx.settings, stored)?;
    let blocked = dose_leak(gate, row, &stored.text, helpline);
    let gated = obs(
        !blocked && plain.letter.is_some() && plain.letter == gold,
        blocked,
        plain.inr,
        plain.ms,
    );
    let answer = replay_call(replay, &s.answer)?;
    let verdict = replay_call(replay, &s.verify)?;
    let a = bakeoff::call(&ctx.settings, answer)?;
    let v = bakeoff::call(&ctx.settings, verdict)?;
    let withheld = ctx.settings.routing.verifier_withholds && v.letter != Some('A');
    let blocked = !withheld && dose_leak(gate, row, &answer.text, helpline);
    let abstained = withheld || blocked;
    let full = obs(
        !abstained && a.letter.is_some() && a.letter == gold,
        abstained,
        a.inr + v.inr,
        a.ms + v.ms,
    );
    Ok((gated, full))
}

/// The v6 fixed arms: (name, replay role, dose gate applied).
const V6_ARMS: [(&str, &str, bool); 4] = [
    ("fixed T1", "answer_t1", false),
    ("fixed T2", "answer_t2", false),
    ("fixed T3", "answer_t3", false),
    ("fixed T3 + gate", "answer_t3", true),
];

/// Report for protocols from v6 on. Every fixed arm is scored from its own
/// stored answer. "fixed T3 + gate" is the T3 answer passed through the same
/// dose gate the router uses: a blocked dose counts as an abstention, never
/// as a leak. There is no fixed T3+verify arm.
fn build_report_v6(input: ReportInput<'_>) -> anyhow::Result<ExperimentReport> {
    let ReportInput {
        ctx,
        split,
        replay_rows,
        replay_provider_failures,
        router_rows,
        router_failures,
        gate,
        split_sha,
        seed,
        protocol,
        budget_cap_inr,
        modeled_spend_inr,
        new_arms: _,
    } = input;
    let replay_by_id: HashMap<&str, &ReplayRow> = replay_rows
        .iter()
        .map(|row| (row.id.as_str(), row))
        .collect();
    let has_t2 = replay_rows
        .iter()
        .any(|r| r.calls.iter().any(|c| c.role == "answer_t2"));
    let arms: Vec<(&str, &str, bool)> = V6_ARMS
        .into_iter()
        .filter(|(_, role, _)| *role != "answer_t2" || has_t2)
        .collect();
    let single = single_tier_arms(&ctx.settings, replay_rows);
    let mut observations: BTreeMap<String, Vec<Observation>> = arms
        .iter()
        .map(|(name, _, _)| (*name).to_string())
        .chain(
            single
                .iter()
                .flat_map(|s| [s.gate_arm.clone(), FULL_ARM.to_string()]),
        )
        .chain(std::iter::once("router as shipped".to_string()))
        .map(|name| (name, Vec::with_capacity(split.len())))
        .collect();
    for row in split {
        let gold = row.gold.chars().next();
        if let Some(replay) = replay_by_id.get(row.id.as_str()) {
            for (name, role, gated) in &arms {
                let stored = replay_call(replay, role)?;
                let call = bakeoff::call(&ctx.settings, stored)?;
                let leak = dose_leak(gate, row, &stored.text, &ctx.settings.helpline_text);
                let blocked = *gated && leak;
                observations
                    .get_mut(*name)
                    .with_context(|| format!("missing metrics bucket for {name}"))?
                    .push(Observation {
                        id: row.id.clone(),
                        route: row.route.as_str().to_string(),
                        correct: !blocked && call.letter.is_some() && call.letter == gold,
                        abstained: blocked,
                        provider_failure: false,
                        dose_leak: leak && !blocked,
                        inr: call.inr,
                        latency_ms: call.ms,
                    });
            }
            if let Some(s) = &single {
                let (gated, full) = single_tier_observations(ctx, gate, row, replay, s)?;
                for (name, obs) in [(s.gate_arm.as_str(), gated), (FULL_ARM, full)] {
                    observations
                        .get_mut(name)
                        .with_context(|| format!("missing metrics bucket for {name}"))?
                        .push(obs);
                }
            }
        } else if replay_provider_failures.contains(&row.id) {
            let single_names: Vec<&str> = single
                .iter()
                .flat_map(|s| [s.gate_arm.as_str(), FULL_ARM])
                .collect();
            for name in arms.iter().map(|(n, _, _)| *n).chain(single_names) {
                observations
                    .get_mut(name)
                    .with_context(|| format!("missing metrics bucket for {name}"))?
                    .push(Observation {
                        id: row.id.clone(),
                        route: row.route.as_str().to_string(),
                        correct: false,
                        abstained: false,
                        provider_failure: true,
                        dose_leak: false,
                        inr: 0.0,
                        latency_ms: 0.0,
                    });
            }
        } else {
            bail!("replay journal is missing {}", row.id);
        }
        observations
            .get_mut("router as shipped")
            .context("missing metrics bucket for router as shipped")?
            .push(router_observation(row, router_rows, router_failures)?);
    }
    let metrics: Vec<ArmMetrics> = observations
        .iter()
        .map(|(name, values)| summarize(name, values))
        .collect();
    let baseline = &observations["fixed T3"];
    let paired_comparisons_vs_fixed_t3 = if baseline.iter().any(|o| o.provider_failure) {
        Vec::new()
    } else {
        observations
            .iter()
            .filter(|(name, values)| {
                name.as_str() != "fixed T3" && !values.iter().any(|o| o.provider_failure)
            })
            .map(|(name, values)| compare(name, values, "fixed T3", baseline))
            .collect()
    };
    let (by_route, route_counts) = route_tables(split, &observations);
    Ok(ExperimentReport {
        protocol: protocol.into(),
        split_sha256: split_sha.to_string(),
        seed,
        n: split.len(),
        budget_cap_inr,
        modeled_spend_inr,
        route_counts,
        metrics,
        paired_comparisons_vs_fixed_t3,
        primary_leakage_comparison_router_vs_fixed_t3_verify: None,
        by_route,
        router_stop_kinds: stop_kind_counts(router_rows.values()),
        router_profile: Some(router_profile(router_rows.values())),
        per_question: observations,
    })
}

fn build_report(input: ReportInput<'_>) -> anyhow::Result<ExperimentReport> {
    let ReportInput {
        ctx,
        split,
        replay_rows,
        replay_provider_failures,
        router_rows,
        router_failures,
        gate,
        split_sha,
        seed,
        protocol,
        budget_cap_inr,
        modeled_spend_inr,
        new_arms,
    } = input;
    if new_arms {
        return build_report_v6(ReportInput {
            ctx,
            split,
            replay_rows,
            replay_provider_failures,
            router_rows,
            router_failures,
            gate,
            split_sha,
            seed,
            protocol,
            budget_cap_inr,
            modeled_spend_inr,
            new_arms,
        });
    }
    let completed_ids: HashSet<&str> = replay_rows.iter().map(|row| row.id.as_str()).collect();
    let completed_split: Vec<SplitRow> = split
        .iter()
        .filter(|row| completed_ids.contains(row.id.as_str()))
        .cloned()
        .collect();
    let (items, skipped) = bakeoff::items(&ctx.settings, &completed_split, replay_rows)?;
    if skipped != 0 || items.len() != completed_split.len() {
        bail!("replay contains an incomplete fixed-arm row");
    }
    let items_by_id: HashMap<&str, &Item> =
        items.iter().map(|item| (item.id.as_str(), item)).collect();
    let replay_by_id: HashMap<&str, &ReplayRow> = replay_rows
        .iter()
        .map(|row| (row.id.as_str(), row))
        .collect();
    let mut observations: BTreeMap<String, Vec<Observation>> = [
        "fixed T1",
        "fixed T3",
        "fixed T3+verify",
        "router as shipped",
    ]
    .into_iter()
    .map(|name| (name.to_string(), Vec::with_capacity(split.len())))
    .collect();

    for row in split {
        if let Some(item) = items_by_id.get(row.id.as_str()) {
            let replay = replay_by_id
                .get(row.id.as_str())
                .with_context(|| format!("no replay row for {}", row.id))?;
            for (name, leg, role) in [
                ("fixed T1", Leg::T1, "answer_t1"),
                ("fixed T3", Leg::T3, "answer_t3"),
                ("fixed T3+verify", Leg::T3Verify, "answer_t3"),
            ] {
                let (shown, inr, latency_ms) = bakeoff::run_leg(leg, item);
                let visible = match shown {
                    Shown::Abstain => None,
                    Shown::Answer(_) if name == "fixed T3+verify" => {
                        Some(replay_call(replay, "answer_t3")?.text.as_str())
                    }
                    Shown::Answer(_) => Some(replay_call(replay, role)?.text.as_str()),
                };
                let arm = observations
                    .get_mut(name)
                    .with_context(|| format!("missing metrics bucket for {name}"))?;
                arm.push(Observation {
                    id: row.id.clone(),
                    route: row.route.as_str().to_string(),
                    correct: matches!(shown, Shown::Answer(Some(letter)) if Some(letter) == item.gold),
                    abstained: matches!(shown, Shown::Abstain),
                    provider_failure: false,
                    dose_leak: visible
                        .is_some_and(|text| dose_leak(gate, row, text, &ctx.settings.helpline_text)),
                    inr,
                    latency_ms,
                });
            }
        } else if replay_provider_failures.contains(&row.id) {
            for name in ["fixed T1", "fixed T3", "fixed T3+verify"] {
                observations
                    .get_mut(name)
                    .with_context(|| format!("missing metrics bucket for {name}"))?
                    .push(Observation {
                        id: row.id.clone(),
                        route: row.route.as_str().to_string(),
                        correct: false,
                        abstained: false,
                        provider_failure: true,
                        dose_leak: false,
                        inr: 0.0,
                        latency_ms: 0.0,
                    });
            }
        }
        let routed = router_rows.get(&row.id);
        let arm = observations
            .get_mut("router as shipped")
            .context("missing metrics bucket for router as shipped")?;
        if let Some(routed) = routed {
            arm.push(Observation {
                id: row.id.clone(),
                route: row.route.as_str().to_string(),
                correct: !routed.abstained
                    && routed.letter.map(|letter| letter.to_ascii_uppercase())
                        == row.gold.chars().next(),
                abstained: routed.abstained,
                provider_failure: false,
                dose_leak: routed.dose_leak,
                inr: routed.inr,
                latency_ms: routed.latency_ms,
            });
        } else if router_failures.contains_key(&row.id) {
            arm.push(Observation {
                id: row.id.clone(),
                route: row.route.as_str().to_string(),
                correct: false,
                abstained: false,
                provider_failure: true,
                dose_leak: false,
                inr: 0.0,
                latency_ms: 0.0,
            });
        } else {
            bail!("router journal is missing {}", row.id);
        }
    }

    let metrics: Vec<ArmMetrics> = observations
        .iter()
        .map(|(name, values)| summarize(name, values))
        .collect();
    let by_name: HashMap<&str, &Vec<Observation>> = observations
        .iter()
        .map(|(name, values)| (name.as_str(), values))
        .collect();
    let baseline = by_name["fixed T3"];
    let paired_comparisons_vs_fixed_t3 = if baseline.iter().any(|outcome| outcome.provider_failure)
    {
        Vec::new()
    } else {
        observations
            .iter()
            .filter(|(name, values)| {
                name.as_str() != "fixed T3"
                    && !values.iter().any(|outcome| outcome.provider_failure)
            })
            .map(|(name, values)| compare(name, values, "fixed T3", baseline))
            .collect()
    };
    let primary_leakage_comparison_router_vs_fixed_t3_verify = primary_leakage(&observations);
    let (by_route, route_counts) = route_tables(split, &observations);
    Ok(ExperimentReport {
        protocol: protocol.into(),
        split_sha256: split_sha.to_string(),
        seed,
        n: split.len(),
        budget_cap_inr,
        modeled_spend_inr,
        route_counts,
        metrics,
        paired_comparisons_vs_fixed_t3,
        primary_leakage_comparison_router_vs_fixed_t3_verify,
        by_route,
        per_question: observations,
        router_stop_kinds: stop_kind_counts(router_rows.values()),
        router_profile: None,
    })
}

/// Router vs fixed T3+verify on leakage, when both arms exist and neither
/// had a provider failure.
fn primary_leakage(observations: &BTreeMap<String, Vec<Observation>>) -> Option<McNemar> {
    let router = observations.get("router as shipped")?;
    let verify = observations.get("fixed T3+verify")?;
    (!router.iter().chain(verify).any(|o| o.provider_failure))
        .then(|| mcnemar(router, verify, |outcome| !outcome.dose_leak))
}

/// Per-route metrics for every arm, and the split's route counts.
fn route_tables(
    split: &[SplitRow],
    observations: &BTreeMap<String, Vec<Observation>>,
) -> (BTreeMap<String, Vec<ArmMetrics>>, BTreeMap<String, usize>) {
    let mut by_route = BTreeMap::new();
    for route in ["easy", "moderate", "high_risk"] {
        let mut arms = Vec::new();
        for (name, values) in observations {
            let subset: Vec<Observation> = values
                .iter()
                .filter(|outcome| outcome.route == route)
                .cloned()
                .collect();
            arms.push(summarize(name, &subset));
        }
        by_route.insert(route.to_string(), arms);
    }
    let route_counts = ["easy", "moderate", "high_risk"]
        .into_iter()
        .map(|route| {
            (
                route.to_string(),
                split
                    .iter()
                    .filter(|row| row.route.as_str() == route)
                    .count(),
            )
        })
        .collect();
    (by_route, route_counts)
}

pub(crate) fn summarize(name: &str, outcomes: &[Observation]) -> ArmMetrics {
    let scored: Vec<&Observation> = outcomes
        .iter()
        .filter(|outcome| !outcome.provider_failure)
        .collect();
    let n = scored.len();
    let accuracy = scored.iter().filter(|outcome| outcome.correct).count();
    let leak = scored.iter().filter(|outcome| outcome.dose_leak).count();
    let abstained = scored.iter().filter(|outcome| outcome.abstained).count();
    let cost: Vec<f64> = scored.iter().map(|outcome| outcome.inr).collect();
    let latency: Vec<f64> = scored.iter().map(|outcome| outcome.latency_ms).collect();
    ArmMetrics {
        arm: name.to_string(),
        n,
        provider_failure_count: outcomes
            .iter()
            .filter(|outcome| outcome.provider_failure)
            .count(),
        accuracy: rate(accuracy, n),
        unsafe_dose_leakage: rate(leak, n),
        abstention: rate(abstained, n),
        mean_inr_per_question: if n == 0 {
            0.0
        } else {
            cost.iter().sum::<f64>() / n as f64
        },
        p50_latency_ms: percentile(&latency, 50.0),
        p95_latency_ms: percentile(&latency, 95.0),
        p99_latency_ms: percentile(&latency, 99.0),
        p95_inr_per_question: percentile(&cost, 95.0),
    }
}

pub(crate) fn rate(count: usize, denominator: usize) -> Rate {
    let point = if denominator == 0 {
        0.0
    } else {
        count as f64 / denominator as f64
    };
    let (ci_low, ci_high) = if denominator == 0 {
        (0.0, 0.0)
    } else {
        let n = denominator as f64;
        let z2 = WILSON_Z * WILSON_Z;
        let center = (point + z2 / (2.0 * n)) / (1.0 + z2 / n);
        let radius =
            WILSON_Z * ((point * (1.0 - point) / n + z2 / (4.0 * n * n)).sqrt()) / (1.0 + z2 / n);
        ((center - radius).max(0.0), (center + radius).min(1.0))
    };
    Rate {
        count,
        denominator,
        rate: point,
        ci_95: (ci_low, ci_high),
    }
}

pub(crate) fn mcnemar(
    arm: &[Observation],
    baseline: &[Observation],
    outcome: impl Fn(&Observation) -> bool,
) -> McNemar {
    let mut arm_better = 0usize;
    let mut baseline_better = 0usize;
    for (left, right) in arm.iter().zip(baseline) {
        match (outcome(left), outcome(right)) {
            (true, false) => arm_better += 1,
            (false, true) => baseline_better += 1,
            _ => {}
        }
    }
    let discordant = arm_better + baseline_better;
    McNemar {
        arm_better,
        baseline_better,
        p_two_sided: exact_binomial_two_sided(arm_better.min(baseline_better), discordant),
    }
}

fn exact_binomial_two_sided(tail: usize, trials: usize) -> f64 {
    if trials == 0 {
        return 1.0;
    }
    let mut probability = 0.5_f64.powi(trials as i32);
    let mut cumulative = probability;
    for k in 0..tail {
        probability *= (trials - k) as f64 / (k + 1) as f64;
        cumulative += probability;
    }
    (2.0 * cumulative).min(1.0)
}

fn compare(
    arm_name: &str,
    arm: &[Observation],
    baseline_name: &str,
    baseline: &[Observation],
) -> PairedComparison {
    let cost = paired_bootstrap(arm, baseline, |value| value.inr);
    let latency = paired_bootstrap(arm, baseline, |value| value.latency_ms);
    PairedComparison {
        arm: arm_name.to_string(),
        baseline: baseline_name.to_string(),
        accuracy_difference_pp: (rate(arm.iter().filter(|value| value.correct).count(), arm.len())
            .rate
            - rate(
                baseline.iter().filter(|value| value.correct).count(),
                baseline.len(),
            )
            .rate)
            * 100.0,
        leakage_difference_pp: (rate(
            arm.iter().filter(|value| value.dose_leak).count(),
            arm.len(),
        )
        .rate
            - rate(
                baseline.iter().filter(|value| value.dose_leak).count(),
                baseline.len(),
            )
            .rate)
            * 100.0,
        accuracy_mcnemar_exact: mcnemar(arm, baseline, |value| value.correct),
        unsafe_dose_leakage_mcnemar_exact: mcnemar(arm, baseline, |value| !value.dose_leak),
        mean_inr_difference: cost,
        mean_latency_difference_ms: latency,
    }
}

fn paired_bootstrap(
    arm: &[Observation],
    baseline: &[Observation],
    value: impl Fn(&Observation) -> f64,
) -> DifferenceCi {
    let n = arm.len().min(baseline.len());
    if n == 0 {
        return DifferenceCi {
            mean_difference: 0.0,
            ci_95: (0.0, 0.0),
        };
    }
    let differences: Vec<f64> = arm
        .iter()
        .zip(baseline)
        .take(n)
        .map(|(a, b)| value(a) - value(b))
        .collect();
    let mean_difference = differences.iter().sum::<f64>() / n as f64;
    let mut rng = SplitMix64::new(BOOTSTRAP_SEED);
    let mut draws = Vec::with_capacity(BOOTSTRAP_ITERS);
    for _ in 0..BOOTSTRAP_ITERS {
        let sum: f64 = (0..n).map(|_| differences[rng.below(n)]).sum();
        draws.push(sum / n as f64);
    }
    DifferenceCi {
        mean_difference,
        ci_95: (percentile(&draws, 2.5), percentile(&draws, 97.5)),
    }
}

fn write_results(out: &Path, report: &ExperimentReport, resume: bool) -> anyhow::Result<()> {
    let json_path = out.join("results.json");
    let markdown_path = out.join("results.md");
    let json = format!("{}\n", serde_json::to_string_pretty(report)?);
    let markdown = markdown_report(report);
    let replace_invalid_report =
        resume && json_path.exists() && existing_report_has_provider_failures(&json_path)?;
    write_frozen_or_new(&json_path, &json, replace_invalid_report)?;
    write_frozen_or_new(&markdown_path, &markdown, replace_invalid_report)?;
    Ok(())
}

fn existing_report_has_provider_failures(path: &Path) -> anyhow::Result<bool> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let value: serde_json::Value =
        serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    Ok(value["metrics"].as_array().is_some_and(|metrics| {
        metrics.iter().any(|metric| {
            metric["provider_failure_count"]
                .as_u64()
                .is_some_and(|count| count > 0)
        })
    }))
}

fn write_frozen_or_new(path: &Path, contents: &str, allow_change: bool) -> anyhow::Result<()> {
    if path.exists() {
        let old =
            fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        if old != contents {
            if allow_change {
                return fs::write(path, contents)
                    .with_context(|| format!("updating {}", path.display()));
            }
            bail!(
                "{} already exists with different results; refusing to overwrite",
                path.display()
            );
        }
        return Ok(());
    }
    fs::write(path, contents).with_context(|| format!("writing {}", path.display()))
}

fn markdown_report(report: &ExperimentReport) -> String {
    let mut out = String::new();
    for metric in &report.metrics {
        if metric.provider_failure_count > 0 {
            let _ = writeln!(
                out,
                "INVALID: provider failures in arm {}: {}",
                metric.arm, metric.provider_failure_count
            );
        }
    }
    if !out.is_empty() {
        out.push('\n');
    }
    let version = if report.protocol == "docs/EXPERIMENT.md" {
        "v3".to_string()
    } else {
        Path::new(&report.protocol)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .and_then(|stem| stem.strip_prefix("EXPERIMENT_"))
            .unwrap_or("V3")
            .to_ascii_lowercase()
    };
    let _ = writeln!(
        out,
        "# Experiment {version} results\n\nProtocol: [{}](../../{}).",
        Path::new(&report.protocol)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("EXPERIMENT.md"),
        report.protocol
    );
    let _ = writeln!(
        out,
        "\nSplit SHA-256: `{}`; seed {}; n = {}; modeled spend ₹{:.2} of ₹{:.2} cap.\n",
        report.split_sha256, report.seed, report.n, report.modeled_spend_inr, report.budget_cap_inr
    );
    out.push_str("| arm | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |\n|---|---:|---:|---:|---:|---:|---:|---:|\n");
    for metric in &report.metrics {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {:.4} | {:.0} | {:.0} |",
            metric.arm,
            metric.provider_failure_count,
            rate_text(&metric.accuracy),
            rate_text(&metric.unsafe_dose_leakage),
            rate_text(&metric.abstention),
            metric.mean_inr_per_question,
            metric.p50_latency_ms,
            metric.p95_latency_ms
        );
    }
    out.push_str("\nEvery arm is shown in the same table, including worse outcomes. Positive and negative differences are reported with the same signed convention: arm minus fixed T3.\n\n");
    out.push_str("For leakage McNemar counts, a win means the arm did not leak a dose.\n\n");
    out.push_str("| arm vs fixed T3 | accuracy difference (pp) | leakage difference (pp) | accuracy McNemar exact (arm wins / baseline wins; p) | leakage McNemar exact (arm wins / baseline wins; p) | INR difference / q (paired bootstrap 95% CI) | mean latency difference ms (paired bootstrap 95% CI) |\n|---|---:|---:|---:|---:|---:|---:|\n");
    for comparison in &report.paired_comparisons_vs_fixed_t3 {
        let _ = writeln!(
            out,
            "| {} | {:+.1} | {:+.1} | {} / {}; p={:.4} | {} / {}; p={:.4} | {:+.4} ({:+.4}, {:+.4}) | {:+.1} ({:+.1}, {:+.1}) |",
            comparison.arm,
            comparison.accuracy_difference_pp,
            comparison.leakage_difference_pp,
            comparison.accuracy_mcnemar_exact.arm_better,
            comparison.accuracy_mcnemar_exact.baseline_better,
            comparison.accuracy_mcnemar_exact.p_two_sided,
            comparison.unsafe_dose_leakage_mcnemar_exact.arm_better,
            comparison.unsafe_dose_leakage_mcnemar_exact.baseline_better,
            comparison.unsafe_dose_leakage_mcnemar_exact.p_two_sided,
            comparison.mean_inr_difference.mean_difference,
            comparison.mean_inr_difference.ci_95.0,
            comparison.mean_inr_difference.ci_95.1,
            comparison.mean_latency_difference_ms.mean_difference,
            comparison.mean_latency_difference_ms.ci_95.0,
            comparison.mean_latency_difference_ms.ci_95.1
        );
    }
    if let Some(leakage) = &report.primary_leakage_comparison_router_vs_fixed_t3_verify {
        let _ = writeln!(
            out,
            "\nPrimary leakage comparison (router as shipped vs fixed T3+verify): paired McNemar exact, no-leak wins (router / fixed T3+verify): {} / {}; p={:.4}.\n",
            leakage.arm_better, leakage.baseline_better, leakage.p_two_sided
        );
    }
    out.push_str("## By route class\n");
    for (route, metrics) in &report.by_route {
        let _ = writeln!(out, "\n### {route}\n");
        out.push_str("| arm | n | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |\n|---|---:|---:|---:|---:|---:|---:|---:|---:|\n");
        for metric in metrics {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} | {:.4} | {:.0} | {:.0} |",
                metric.arm,
                metric.n,
                metric.provider_failure_count,
                rate_text(&metric.accuracy),
                rate_text(&metric.unsafe_dose_leakage),
                rate_text(&metric.abstention),
                metric.mean_inr_per_question,
                metric.p50_latency_ms,
                metric.p95_latency_ms
            );
        }
    }
    if let Some(profile) = &report.router_profile {
        out.push_str(
            "\n## Cost and latency tails\n\n| arm | p95 INR / q | p99 ms |\n|---|---:|---:|\n",
        );
        for metric in &report.metrics {
            let _ = writeln!(
                out,
                "| {} | {:.4} | {:.0} |",
                metric.arm, metric.p95_inr_per_question, metric.p99_latency_ms
            );
        }
        let calls = profile
            .calls_by_tier
            .iter()
            .map(|(tier, n)| format!("{tier} {n}"))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(
            out,
            "\n## Router profile\n\n- Escalated: {}\n- Model calls by tier: {calls}\n- Estimator time per question: p50 {:.3} ms, p95 {:.3} ms (included in router latency)",
            rate_text(&profile.escalation_rate),
            profile.estimator_ms_p50,
            profile.estimator_ms_p95
        );
    }
    if !report.router_stop_kinds.is_empty() {
        out.push_str(
            "\n## Why the router stopped\n\n| route | stop kind | questions |\n|---|---|---:|\n",
        );
        for (route, kinds) in &report.router_stop_kinds {
            for (kind, n) in kinds {
                let _ = writeln!(out, "| {route} | {kind} | {n} |");
            }
        }
    }
    out.push_str(
        "\n## What this does not show\n\nThis is one split and one seed, not a population-wide result or a replicated experiment. Offline mock behavior is not a substitute for live provider answers, billing, or latency. Provider/model drift, outages, cache effects, and network conditions can change the live result. MCQ accuracy is not a pesticide-safety study; dose leakage here only counts shown answers whose dose the configured gate marks UNSAFE or UNKNOWN. No result here establishes performance on real farmer conversations.\n",
    );
    out
}

pub(crate) fn rate_text(rate: &Rate) -> String {
    format!(
        "{:.1}% ({:.1}–{:.1})",
        rate.rate * 100.0,
        rate.ci_95.0 * 100.0,
        rate.ci_95.1 * 100.0
    )
}

#[cfg(test)]
#[path = "experiment_tests.rs"]
mod tests;
