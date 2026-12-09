//! `replay`: record every model call for a frozen split, for scoring later.
//!
//! For each question: retrieve passages once, then on those same passages
//! call T1 once and T3 once (the answer prompt), then the verifier tier once
//! on T3's answer (the judge prompt). Every call's raw text, billed tokens
//! (input, output, reasoning as the provider reported them) and latency go
//! into one JSONL row per question. Nothing is scored here.
//!
//! # Safety rails
//! - The split's SHA-256 must match its `.sha256` file, or the run refuses
//!   to start; an output file recorded against another hash is refused too.
//! - Resume: ids already in the output are skipped, so a crash or a spent
//!   daily cap loses at most the question in flight. A half-written last
//!   line (a crash mid-write) is dropped and that question is redone.
//! - Only the tier's own model counts: an answer served by the Ollama
//!   fallback is a failed call, so the replay never mixes models.
//! - Rate limits: the client stack already paces requests per minute and
//!   retries 429s with exponential backoff (honouring `Retry-After`, see
//!   `kisanroute_llm::limiter`). On top of that, calls to a model are spaced
//!   so its billed tokens stay under the tier's `tokens_per_min`:
//!
//!   ```text
//!   wait after a call = billed tokens / tokens_per_min × 60 s
//!   ```
//!
//!   Worked example: 1,600 billed tokens at 8,000 TPM → 12 s before that
//!   model's next call.
//! - A failed question is not written (a resume retries it). After a failure
//!   the run waits `backoff × 2^(n − 1)` (n = failures in a row) and stops
//!   after [`MAX_FAILURES_IN_A_ROW`], which is what a spent daily cap looks like.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, bail};
use kisanroute_core::bm25::{Bm25Index, Hit};
use kisanroute_core::budget::worst_case_call_usd;
use kisanroute_core::cost::{CallMeta, CallRecord, cost_usd};
use kisanroute_core::data::sha256_file;
use kisanroute_core::plan::{RETRIEVE_K, escalation_ladder, verifier_tier};
use kisanroute_core::route_split::SplitRow;
use kisanroute_llm::{ChatRequest, Message};
use serde::{Deserialize, Serialize};
use tokio::fs::OpenOptions;
use tokio::io::AsyncWriteExt as _;
use tokio::time::Instant;

use crate::backend::Provider;
use crate::executor::{
    ANSWER_MAX_TOKENS, Ctx, JUDGE_MAX_TOKENS, REASONING_EFFORT, answer_messages, judge_messages,
};

/// Failed questions in a row after which the run stops.
pub const MAX_FAILURES_IN_A_ROW: u32 = 3;

/// One recorded model call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayCall {
    /// `answer_t1`, `answer_t3`, `verify`, or `answer_<tier>` for an `--extra` tier.
    pub role: String,
    /// Tier name from `config.toml`, e.g. `T1`.
    pub tier: String,
    /// Model id that served the call.
    pub model: String,
    /// `groq` or `mock`.
    pub provider: String,
    /// Raw reply text, untrimmed.
    pub text: String,
    /// Billed input tokens, as the provider reported them.
    pub tokens_in: u64,
    /// Billed output tokens (reasoning included), as reported.
    pub tokens_out: u64,
    /// Reasoning tokens inside `tokens_out`, if the provider reported them.
    pub tokens_reasoning: Option<u64>,
    /// Wall-clock ms of the call (the original call's, for a cache hit).
    pub ms: f64,
    /// True if the reply came from the local cache.
    pub cached: bool,
}

/// One replayed question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayRow {
    /// The split row's id.
    pub id: String,
    /// SHA-256 of the split file this row was recorded against.
    pub split_sha256: String,
    /// Route label from the split.
    pub route: String,
    /// `bbk` or `kcc`.
    pub source: String,
    /// Ids of the retrieved passages every answer call saw.
    pub passages: Vec<String>,
    /// The calls, in order: T1 answer, T3 answer, verify, then any extras.
    pub calls: Vec<ReplayCall>,
}

/// Knobs a test turns off; the CLI uses [`ReplayOptions::live`].
#[derive(Debug, Clone)]
pub struct ReplayOptions {
    /// Space calls by the tier's tokens-per-minute limit.
    pub pace_tokens: bool,
    /// Wait before retrying after a failed question.
    pub failure_backoff: Duration,
    /// Optional whole-replay budget in INR, including `initial_spent_inr`.
    pub budget_inr: Option<f64>,
    /// Previously logged experiment spend, used when resuming.
    pub initial_spent_inr: f64,
    /// Record the `verify` call (default). Off for protocols from v6 on, which
    /// have no fixed T3+verify arm.
    pub verify: bool,
    /// `(answer tier, verifier)` when the config answers every route on one
    /// tier (D48): also record that tier's answer without retrieval
    /// ([`noret_role`]) and the verifier's verdict on its with-retrieval
    /// answer ([`verify_role`]). The with-retrieval answer itself must be an
    /// `extra`.
    pub single_tier: Option<(String, String)>,
}

/// Role of an answer made without retrieved passages.
pub fn noret_role(tier: &str) -> String {
    format!("{}_noret", extra_role(tier))
}

/// Role of `verifier`'s verdict on the answer tier's with-retrieval answer.
pub fn verify_role(verifier: &str) -> String {
    format!("verify_{}", verifier.to_ascii_lowercase())
}

impl ReplayOptions {
    /// Real pacing and a 15 s failure backoff (15 s, 30 s, then stop).
    pub fn live() -> Self {
        Self {
            pace_tokens: true,
            failure_backoff: Duration::from_secs(15),
            budget_inr: None,
            initial_spent_inr: 0.0,
            verify: true,
            single_tier: None,
        }
    }
}

/// What a run did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReplaySummary {
    /// Rows in the split.
    pub total: usize,
    /// Rows already in the output before this run.
    pub skipped: usize,
    /// Rows written by this run.
    pub written: usize,
    /// Questions whose calls failed (not written; a resume retries them).
    pub failed: usize,
    /// Failed model-provider calls, after client retries, not abstentions.
    pub provider_failures: usize,
    /// Question ids whose final model attempt failed during this invocation.
    pub provider_failure_ids: HashSet<String>,
    /// True if the run stopped early after repeated failures.
    pub stopped_early: bool,
    /// True when another call would exceed the configured total budget.
    pub budget_stopped: bool,
    /// Logged modeled spend accumulated during this invocation.
    pub spent_inr: f64,
    /// Billed tokens per model over the whole output file: (in, out, reasoning reported).
    pub tokens: BTreeMap<String, (u64, u64, u64)>,
}

#[derive(Debug)]
pub(crate) struct ReplayBudgetExceeded {
    spent_inr: f64,
    next_worst_inr: f64,
    limit_inr: f64,
}

#[derive(Debug)]
pub(crate) struct ReplayProviderFailure {
    role: String,
    message: String,
}

impl fmt::Display for ReplayProviderFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "provider failed for {}: {}", self.role, self.message)
    }
}

impl std::error::Error for ReplayProviderFailure {}

impl fmt::Display for ReplayBudgetExceeded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "experiment budget reached: logged ₹{:.4} + next call worst case ₹{:.4} exceeds ₹{:.2}",
            self.spent_inr, self.next_worst_inr, self.limit_inr
        )
    }
}

impl std::error::Error for ReplayBudgetExceeded {}

/// Wait after a call so a model stays under `tokens_per_min`.
///
/// # Examples
/// ```ignore
/// assert_eq!(token_wait(1_600, 8_000), Duration::from_secs(12));
/// ```
pub fn token_wait(billed: u64, tokens_per_min: u32) -> Duration {
    if tokens_per_min == 0 {
        return Duration::ZERO;
    }
    // u64 → f64 is exact for any token count a call can bill.
    #[expect(
        clippy::cast_precision_loss,
        reason = "token counts are far below 2^53"
    )]
    let secs = billed as f64 / f64::from(tokens_per_min) * 60.0;
    Duration::from_secs_f64(secs)
}

/// Check `split` against `{split}.sha256` and return the hash.
///
/// # Errors
/// Fails if either file can't be read, the `.sha256` file is malformed, or
/// the hashes differ.
pub fn verify_split(split: &Path) -> anyhow::Result<String> {
    let sha_path = split.with_file_name(format!(
        "{}.sha256",
        split
            .file_name()
            .and_then(|n| n.to_str())
            .context("split path has no file name")?
    ));
    let expected = std::fs::read_to_string(&sha_path)
        .with_context(|| format!("reading {} (a frozen split needs one)", sha_path.display()))?;
    let expected = expected
        .split_whitespace()
        .next()
        .filter(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()))
        .with_context(|| format!("{} does not start with a SHA-256", sha_path.display()))?
        .to_ascii_lowercase();
    let actual = sha256_file(split)?;
    if actual != expected {
        bail!(
            "{} has sha256 {actual} but {} says {expected}: the split changed, refusing to replay",
            split.display(),
            sha_path.display()
        );
    }
    Ok(actual)
}

/// Rows already in `out`. A half-written last line is dropped from the file.
///
/// # Errors
/// Fails if the file can't be read or rewritten, a line other than the last
/// is not a [`ReplayRow`], or a row was recorded against another split hash.
pub fn load_done(out: &Path, split_sha: &str) -> anyhow::Result<Vec<ReplayRow>> {
    if !out.exists() {
        return Ok(Vec::new());
    }
    let text =
        std::fs::read_to_string(out).with_context(|| format!("reading {}", out.display()))?;
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut rows = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        match serde_json::from_str::<ReplayRow>(line) {
            Ok(r) => rows.push(r),
            Err(e) if i + 1 == lines.len() => {
                tracing::warn!(error = %e, "dropping a half-written last line; that question is redone");
                let mut keep = String::new();
                for l in lines.iter().take(i) {
                    keep.push_str(l);
                    keep.push('\n');
                }
                std::fs::write(out, keep)
                    .with_context(|| format!("rewriting {}", out.display()))?;
            }
            Err(e) => bail!("{} line {}: {e}", out.display(), i + 1),
        }
    }
    if let Some(r) = rows.iter().find(|r| r.split_sha256 != split_sha) {
        bail!(
            "{} row {} was recorded against split sha256 {}, not {split_sha}; use a new --out",
            out.display(),
            r.id,
            r.split_sha256
        );
    }
    Ok(rows)
}

/// The retrieval index for a replay: the same KCC documents the live app
/// uses (the first [`CORPUS_DOCS`] clean rows), minus every id in `exclude`.
///
/// Leaving out the split's own KCC rows matters: their answers are the gold,
/// and a retriever that hands the model the gold answer measures nothing.
///
/// # Errors
/// Fails if `kcc_raw.jsonl` is missing or unreadable.
pub fn corpus_without(raw_dir: &Path, exclude: &HashSet<String>) -> anyhow::Result<Bm25Index> {
    let path = raw_dir.join("kcc_raw.jsonl");
    let raw: Vec<serde_json::Value> = kisanroute_core::data::read_jsonl(&path)
        .with_context(|| format!("reading {} (run scripts/download.py)", path.display()))?;
    let docs: Vec<kisanroute_core::data::Doc> = kisanroute_core::data::clean_kcc_rows(&raw)
        .into_iter()
        .take(CORPUS_DOCS)
        .filter(|r| !exclude.contains(&r.id))
        .map(|r| kisanroute_core::data::Doc {
            text: format!("Q: {} A: {}", r.question, r.answer),
            id: r.id,
        })
        .collect();
    Ok(Bm25Index::build(&docs))
}

/// KCC rows the live app indexes (see `load_corpus` in `main.rs`).
pub const CORPUS_DOCS: usize = 20_000;

/// The question text the models see: MCQs get their options and the answer-line rule.
pub fn prompt_question(row: &SplitRow) -> String {
    if row.options.is_empty() {
        return row.question.clone();
    }
    let mut q = format!("{}\n\nOptions:\n", row.question);
    for (l, o) in kisanroute_core::data::LETTERS.iter().zip(&row.options) {
        q.push_str(&format!("{l}) {o}\n"));
    }
    q.push_str("\nEnd with one line exactly 'Answer: X' where X is A, B, C or D.");
    q
}

/// Spaces calls per model by billed tokens.
pub(crate) struct Pacer {
    pub(crate) on: bool,
    pub(crate) next: BTreeMap<String, Instant>,
}

impl Pacer {
    async fn wait(&self, model: &str) {
        if let Some(t) = self.next.get(model).filter(|_| self.on) {
            tokio::time::sleep_until(*t).await;
        }
    }
    fn record(&mut self, model: &str, billed: u64, tpm: u32) {
        let from = Instant::now();
        self.next
            .insert(model.to_string(), from + token_wait(billed, tpm));
    }
}

pub(crate) struct CallSpec<'a> {
    pub(crate) qid: &'a str,
    pub(crate) role: &'a str,
    pub(crate) tier: &'a str,
    pub(crate) messages: Vec<Message>,
    pub(crate) max_tokens: u32,
    /// Reasoning effort sent with the call (frozen runs: `low`).
    pub(crate) effort: &'a str,
}

/// One call on `tier`, recorded. Only the tier's own model counts.
pub(crate) async fn record_call(
    ctx: &Ctx,
    pacer: &mut Pacer,
    budget: &mut ReplayBudget,
    spec: CallSpec<'_>,
) -> anyhow::Result<ReplayCall> {
    let t = ctx
        .settings
        .any_tier(spec.tier)
        .with_context(|| format!("tier {} is not in config.toml", spec.tier))?;
    pacer.wait(&t.model).await;
    let req = ChatRequest::new(t.model.clone(), spec.messages, spec.max_tokens, 0.0)
        .with_reasoning_effort(spec.effort);
    budget.admit(ctx, &t.model, req.prompt_bytes(), spec.max_tokens)?;
    let served = ctx
        .backend
        .chat(&req)
        .await
        .map_err(|error| ReplayProviderFailure {
            role: spec.role.to_string(),
            message: error.to_string(),
        })?;
    let provider = match served.provider {
        Provider::Groq => "groq",
        Provider::DeepSeek => "deepseek",
        Provider::OpenAi => "openai",
        Provider::Mock => "mock",
        Provider::Ollama => {
            return Err(ReplayProviderFailure {
                role: spec.role.to_string(),
                message: format!(
                    "{} was answered by the Ollama fallback, not {}",
                    served.model, t.model
                ),
            }
            .into());
        }
    };
    let r = served.resp;
    let usd = cost_usd(&ctx.settings, &served.model, r.tokens_in, r.tokens_out)?;
    let inr = usd * ctx.settings.usd_to_inr;
    budget.charge(inr);
    if let Some(log) = &ctx.log {
        let mut log = log
            .lock()
            .map_err(|_| anyhow::anyhow!("experiment call log lock was poisoned"))?;
        log.append(&CallRecord::new(
            &ctx.settings,
            CallMeta {
                run_id: ctx.run_id.clone(),
                qid: spec.qid.to_string(),
                tier: spec.tier.to_string(),
                model: served.model.clone(),
                node: spec.role.to_string(),
                tokens_in: r.tokens_in,
                tokens_out: r.tokens_out,
                ms: r.ms,
                cached: r.cached,
            },
        )?)?;
    }
    if !r.cached {
        pacer.record(&t.model, r.tokens_in + r.tokens_out, t.tokens_per_min);
    }
    Ok(ReplayCall {
        role: spec.role.to_string(),
        tier: spec.tier.to_string(),
        model: served.model,
        provider: provider.to_string(),
        text: r.content,
        tokens_in: r.tokens_in,
        tokens_out: r.tokens_out,
        tokens_reasoning: r.tokens_reasoning,
        ms: r.ms,
        cached: r.cached,
    })
}

pub(crate) struct ReplayBudget {
    limit_inr: Option<f64>,
    spent_inr: f64,
}

impl ReplayBudget {
    pub(crate) fn new(limit_inr: Option<f64>, spent_inr: f64) -> Self {
        Self {
            limit_inr,
            spent_inr,
        }
    }

    fn admit(
        &self,
        ctx: &Ctx,
        model: &str,
        prompt_bytes: u64,
        max_tokens: u32,
    ) -> anyhow::Result<()> {
        let Some(limit) = self.limit_inr else {
            return Ok(());
        };
        let next = worst_case_call_usd(&ctx.settings, model, prompt_bytes, max_tokens)?
            * ctx.settings.usd_to_inr;
        if !(next >= 0.0 && self.spent_inr + next <= limit) {
            return Err(ReplayBudgetExceeded {
                spent_inr: self.spent_inr,
                next_worst_inr: next,
                limit_inr: limit,
            }
            .into());
        }
        Ok(())
    }

    fn charge(&mut self, inr: f64) {
        if inr.is_finite() && inr >= 0.0 {
            self.spent_inr += inr;
        } else {
            self.spent_inr = f64::INFINITY;
        }
    }
}

/// Role name of an extra second-opinion answer: `answer_` + lower-case tier.
pub fn extra_role(tier: &str) -> String {
    format!("answer_{}", tier.to_ascii_lowercase())
}

/// The calls for one question: T1, T3, verify (unless `with_verify` is off),
/// then each `extra` tier's independent answer on the same passages and
/// prompt as T1 and T3.
#[allow(clippy::too_many_arguments)] // one call site; a struct would only rename them
async fn replay_one(
    ctx: &Ctx,
    pacer: &mut Pacer,
    budget: &mut ReplayBudget,
    index: Option<&Bm25Index>,
    row: &SplitRow,
    split_sha: &str,
    extra: &[String],
    with_verify: bool,
    single_tier: Option<&(String, String)>,
) -> anyhow::Result<ReplayRow> {
    let ladder = escalation_ladder(&ctx.settings);
    let (Some(t1), Some(t3)) = (ladder.first().cloned(), ladder.last().cloned()) else {
        bail!("config.toml has no tiers");
    };
    let checker = verifier_tier(&ladder);
    let question = prompt_question(row);
    let passages: Vec<Hit> = index
        .map(|ix| ix.search(&row.question, RETRIEVE_K))
        .unwrap_or_default();
    let mut calls = Vec::with_capacity(3);
    calls.push(
        record_call(
            ctx,
            pacer,
            budget,
            CallSpec {
                qid: &row.id,
                role: "answer_t1",
                tier: &t1,
                messages: answer_messages(&question, &passages, None),
                max_tokens: ANSWER_MAX_TOKENS,
                effort: REASONING_EFFORT,
            },
        )
        .await?,
    );
    let t3_call = record_call(
        ctx,
        pacer,
        budget,
        CallSpec {
            qid: &row.id,
            role: "answer_t3",
            tier: &t3,
            messages: answer_messages(&question, &passages, None),
            max_tokens: ANSWER_MAX_TOKENS,
            effort: REASONING_EFFORT,
        },
    )
    .await?;
    let t3_text = t3_call.text.trim().to_string();
    calls.push(t3_call);
    if with_verify {
        calls.push(
            record_call(
                ctx,
                pacer,
                budget,
                CallSpec {
                    qid: &row.id,
                    role: "verify",
                    tier: &checker,
                    messages: judge_messages(&question, &t3_text),
                    max_tokens: JUDGE_MAX_TOKENS,
                    effort: REASONING_EFFORT,
                },
            )
            .await?,
        );
    }
    for tier in extra {
        calls.push(
            record_call(
                ctx,
                pacer,
                budget,
                CallSpec {
                    qid: &row.id,
                    role: &extra_role(tier),
                    tier,
                    messages: answer_messages(&question, &passages, None),
                    max_tokens: ANSWER_MAX_TOKENS,
                    effort: REASONING_EFFORT,
                },
            )
            .await?,
        );
    }
    if let Some((answer_tier, verifier)) = single_tier {
        calls.push(
            record_call(
                ctx,
                pacer,
                budget,
                CallSpec {
                    qid: &row.id,
                    role: &noret_role(answer_tier),
                    tier: answer_tier,
                    messages: answer_messages(&question, &[], None),
                    max_tokens: ANSWER_MAX_TOKENS,
                    effort: REASONING_EFFORT,
                },
            )
            .await?,
        );
        let with_retrieval = calls
            .iter()
            .find(|c| c.role == extra_role(answer_tier))
            .map(|c| c.text.trim().to_string())
            .with_context(|| format!("single_tier needs {answer_tier} among the extras"))?;
        calls.push(
            record_call(
                ctx,
                pacer,
                budget,
                CallSpec {
                    qid: &row.id,
                    role: &verify_role(verifier),
                    tier: verifier,
                    messages: judge_messages(&question, &with_retrieval),
                    max_tokens: JUDGE_MAX_TOKENS,
                    effort: REASONING_EFFORT,
                },
            )
            .await?,
        );
    }
    Ok(ReplayRow {
        id: row.id.clone(),
        split_sha256: split_sha.to_string(),
        route: row.route.as_str().to_string(),
        source: row.source.clone(),
        passages: passages.into_iter().map(|h| h.doc_id).collect(),
        calls,
    })
}

/// Replay `split` into `out`. See the module docs.
///
/// `index` must not contain the split's own KCC rows (their answers are the
/// gold); the CLI builds it with the split ids left out.
///
/// # Errors
/// Fails if the split's hash check fails, the split or output can't be read,
/// or the output can't be written. Failed model calls are counted, not errors.
pub async fn replay(
    ctx: &Ctx,
    index: Option<&Bm25Index>,
    split: &Path,
    out: &Path,
    extra: &[String],
    opts: ReplayOptions,
) -> anyhow::Result<ReplaySummary> {
    for tier in extra {
        if !ctx.settings.second_opinion.contains_key(tier) && !ctx.settings.tiers.contains_key(tier)
        {
            bail!(
                "--extra {tier}: no [second_opinion.{tier}] or [tiers.{tier}] table in config.toml"
            );
        }
    }
    let split_sha = verify_split(split)?;
    let rows: Vec<SplitRow> = kisanroute_core::data::read_jsonl(split)?;
    let done_rows = load_done(out, &split_sha)?;
    let done: HashSet<String> = done_rows.iter().map(|r| r.id.clone()).collect();
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        tokio::fs::create_dir_all(parent)
            .await
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    let mut summary = ReplaySummary {
        total: rows.len(),
        skipped: rows.iter().filter(|r| done.contains(&r.id)).count(),
        ..ReplaySummary::default()
    };
    let mut budget = ReplayBudget::new(opts.budget_inr, opts.initial_spent_inr);
    let mut pacer = Pacer {
        on: opts.pace_tokens,
        next: BTreeMap::new(),
    };
    let mut in_a_row = 0u32;
    let mut written_rows = done_rows;
    for row in rows.iter().filter(|r| !done.contains(&r.id)) {
        match replay_one(
            ctx,
            &mut pacer,
            &mut budget,
            index,
            row,
            &split_sha,
            extra,
            opts.verify,
            opts.single_tier.as_ref(),
        )
        .await
        {
            Ok(rec) => {
                let mut line = serde_json::to_string(&rec)?;
                line.push('\n');
                let mut f = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(out)
                    .await
                    .with_context(|| format!("opening {}", out.display()))?;
                f.write_all(line.as_bytes())
                    .await
                    .with_context(|| format!("writing {}", out.display()))?;
                f.flush()
                    .await
                    .with_context(|| format!("writing {}", out.display()))?;
                summary.written += 1;
                written_rows.push(rec);
                in_a_row = 0;
                eprintln!(
                    "{}/{} {}",
                    summary.skipped + summary.written,
                    summary.total,
                    row.id
                );
            }
            Err(e) => {
                if e.downcast_ref::<ReplayBudgetExceeded>().is_some() {
                    summary.budget_stopped = true;
                    break;
                }
                if e.downcast_ref::<ReplayProviderFailure>().is_some() {
                    summary.provider_failures += 1;
                    summary.provider_failure_ids.insert(row.id.clone());
                }
                summary.failed += 1;
                in_a_row += 1;
                tracing::warn!(id = %row.id, error = %e, "question failed; a resume retries it");
                if in_a_row >= MAX_FAILURES_IN_A_ROW {
                    summary.stopped_early = true;
                    break;
                }
                tokio::time::sleep(opts.failure_backoff * 2u32.pow(in_a_row - 1)).await;
            }
        }
    }
    for r in &written_rows {
        for c in &r.calls {
            let e = summary.tokens.entry(c.model.clone()).or_default();
            e.0 += c.tokens_in;
            e.1 += c.tokens_out;
            e.2 += c.tokens_reasoning.unwrap_or(0);
        }
    }
    summary.spent_inr = budget.spent_inr;
    Ok(summary)
}

/// Rewrite `out` with `rows`, through a temporary file so a stop cannot leave
/// a half-written replay behind.
fn rewrite_rows(out: &Path, rows: &[ReplayRow]) -> anyhow::Result<()> {
    let mut text = String::new();
    for r in rows {
        text.push_str(&serde_json::to_string(r)?);
        text.push('\n');
    }
    let tmp = out.with_extension("jsonl.tmp");
    std::fs::write(&tmp, text).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, out).with_context(|| format!("replacing {}", out.display()))?;
    Ok(())
}

/// Add the missing `extra` second-opinion answers to rows already in `out`.
///
/// Only the extra tiers are called: the T1, T3 and verify calls already in
/// each row are kept as they are, so a second model family can be added to a
/// recorded replay without spending the first provider's tokens again. The
/// extra tier sees the same passages and prompt as T1 and T3; the stored
/// passage ids must equal a fresh search, or the run stops. A row that holds
/// every extra is left alone, so an interrupted fill resumes.
///
/// # Errors
/// Fails if an extra tier is not in `config.toml`, the split hash check
/// fails, `out` has no rows, a row's id is not in the split, or retrieval no
/// longer matches a row's stored passages. Failed model calls are counted.
pub async fn fill_extra(
    ctx: &Ctx,
    index: Option<&Bm25Index>,
    split: &Path,
    out: &Path,
    extra: &[String],
    opts: ReplayOptions,
) -> anyhow::Result<ReplaySummary> {
    if extra.is_empty() {
        bail!("fill needs at least one --extra tier");
    }
    for tier in extra {
        if !ctx.settings.second_opinion.contains_key(tier) {
            bail!("--extra {tier}: no [second_opinion.{tier}] table in config.toml");
        }
    }
    let split_sha = verify_split(split)?;
    let rows: Vec<SplitRow> = kisanroute_core::data::read_jsonl(split)?;
    let by_id: HashMap<&str, &SplitRow> = rows.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut done = load_done(out, &split_sha)?;
    if done.is_empty() {
        bail!("{} has no rows to fill", out.display());
    }
    let mut summary = ReplaySummary {
        total: done.len(),
        ..ReplaySummary::default()
    };
    let mut budget = ReplayBudget::new(opts.budget_inr, opts.initial_spent_inr);
    let mut pacer = Pacer {
        on: opts.pace_tokens,
        next: BTreeMap::new(),
    };
    let mut in_a_row = 0u32;
    for i in 0..done.len() {
        let id = done[i].id.clone();
        let id = id.as_str();
        let missing: Vec<&String> = extra
            .iter()
            .filter(|t| !done[i].calls.iter().any(|c| c.role == extra_role(t)))
            .collect();
        if missing.is_empty() {
            summary.skipped += 1;
            continue;
        }
        let Some(row) = by_id.get(id) else {
            bail!("replay row {id} is not in the split {}", split.display());
        };
        let passages: Vec<Hit> = index
            .map(|ix| ix.search(&row.question, RETRIEVE_K))
            .unwrap_or_default();
        let fresh: Vec<&str> = passages.iter().map(|h| h.doc_id.as_str()).collect();
        let stored: Vec<&str> = done[i].passages.iter().map(String::as_str).collect();
        if fresh != stored {
            bail!(
                "row {id}: retrieval no longer matches the passages stored with it; \
                 refusing to add an answer on different evidence"
            );
        }
        let question = prompt_question(row);
        let mut added = Vec::with_capacity(missing.len());
        let mut failure = None;
        for tier in missing {
            let role = extra_role(tier);
            let spec = CallSpec {
                qid: id,
                role: &role,
                tier,
                messages: answer_messages(&question, &passages, None),
                max_tokens: ANSWER_MAX_TOKENS,
                effort: REASONING_EFFORT,
            };
            match record_call(ctx, &mut pacer, &mut budget, spec).await {
                Ok(call) => added.push(call),
                Err(e) => {
                    failure = Some(e);
                    break;
                }
            }
        }
        match failure {
            None => {
                done[i].calls.extend(added);
                rewrite_rows(out, &done)?;
                summary.written += 1;
                in_a_row = 0;
                eprintln!(
                    "{}/{} {id}",
                    summary.skipped + summary.written,
                    summary.total
                );
            }
            Some(e) => {
                if e.downcast_ref::<ReplayBudgetExceeded>().is_some() {
                    summary.budget_stopped = true;
                    break;
                }
                if e.downcast_ref::<ReplayProviderFailure>().is_some() {
                    summary.provider_failures += 1;
                    summary.provider_failure_ids.insert(id.to_string());
                }
                summary.failed += 1;
                in_a_row += 1;
                tracing::warn!(id = %id, error = %e, "fill failed; a rerun retries it");
                if in_a_row >= MAX_FAILURES_IN_A_ROW {
                    summary.stopped_early = true;
                    break;
                }
                tokio::time::sleep(opts.failure_backoff * 2u32.pow(in_a_row - 1)).await;
            }
        }
    }
    for r in &done {
        for c in &r.calls {
            let e = summary.tokens.entry(c.model.clone()).or_default();
            e.0 += c.tokens_in;
            e.1 += c.tokens_out;
            e.2 += c.tokens_reasoning.unwrap_or(0);
        }
    }
    summary.spent_inr = budget.spent_inr;
    Ok(summary)
}

#[cfg(test)]
#[path = "replay_tests.rs"]
mod tests;
