//! The BhashaBench-Krishi MCQ pipeline: `prep`, `run-tiers` and `eval --mcq`.
//!
//! 1. `prep` reads `data/raw/bbk_raw.jsonl` (from `scripts/download.py`),
//!    normalises each row to an [`Mcq`], and writes a stratified, frozen
//!    dev/test split to `data/splits/`. It prints the test file's sha256.
//! 2. `run-tiers` asks every tier every question once (T1 also draws
//!    [`MCQ_T1_SAMPLES`] − 1 extra samples for the agreement vote) and stores
//!    one [`TierOutput`] per call in `results/tier_outputs_<split>.jsonl`.
//!    Re-running skips calls already stored, so a run cut short by the daily
//!    cap can resume the next day.
//! 3. `eval --mcq` replays every policy on the stored outputs with
//!    [`kisanroute_core::eval::simulate`], so the comparison costs nothing
//!    extra and every policy sees the same answers (the RouterBench method).
//!
//! # Free-tier sizing
//! Defaults are 10 dev and 20 test questions per level (60 test questions).
//! At about 450 tokens per call: T1 = 60 × 3 samples × 450 ≈ 81,000 tokens,
//! T3 = 60 × 450 = 27,000 tokens, both under 200,000 tokens/day per model.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::PathBuf;

use anyhow::{Context, bail};
use kisanroute_core::confidence::parse_letter;
use kisanroute_core::data::{
    LETTERS, Mcq, McqFields, normalise_mcq, read_jsonl, sha256_file, stratified_split, write_jsonl,
};
use kisanroute_core::estimator::estimate;
use kisanroute_core::eval::{Policy, TierOutput, compare_to_fixed, simulate};
use kisanroute_core::plan::escalation_ladder;
use kisanroute_llm::{ChatRequest, Message};
use tokio::fs::OpenOptions;
use tokio::io::AsyncWriteExt as _;

use crate::executor::{CONFIDENCE_THRESHOLD, Ctx, REASONING_EFFORT};

/// T1 samples per MCQ (sample 0 at temperature 0, the rest at 0.7).
pub const MCQ_T1_SAMPLES: u32 = 3;
/// Output-token cap for an MCQ answer (reasoning included).
pub const MCQ_MAX_TOKENS: u32 = 700;

/// Path of the frozen MCQ split file `split`.
fn split_path(ctx: &Ctx, split: &str) -> PathBuf {
    ctx.settings.paths.splits_dir.join(format!("{split}.jsonl"))
}

/// Path of the stored per-tier outputs for `split`.
fn outputs_path(ctx: &Ctx, split: &str) -> PathBuf {
    ctx.settings
        .paths
        .results_dir
        .join(format!("tier_outputs_{split}.jsonl"))
}

/// Normalise the raw download and write the frozen dev/test split.
///
/// # Errors
/// Fails if `data/raw/bbk_raw.jsonl` is missing (run `scripts/download.py`),
/// a level has too few questions, or a file cannot be written.
pub fn prep(ctx: &Ctx, dev_per_level: usize, test_per_level: usize) -> anyhow::Result<()> {
    let raw_path = ctx.settings.paths.raw_dir.join("bbk_raw.jsonl");
    if !raw_path.exists() {
        bail!(
            "{} not found: run `python scripts/download.py` first (BhashaBench-Krishi is gated; accept its terms on Hugging Face)",
            raw_path.display()
        );
    }
    let raw: Vec<serde_json::Value> = read_jsonl(&raw_path)?;
    let fields = McqFields::default();
    let rows: Vec<Mcq> = raw
        .iter()
        .filter_map(|v| normalise_mcq(v, &fields))
        .collect();
    println!("{} raw rows, {} clean MCQs", raw.len(), rows.len());
    let split = stratified_split(&rows, dev_per_level, test_per_level, ctx.settings.seed)?;
    let dir = &ctx.settings.paths.splits_dir;
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let (dev, test) = (dir.join("dev.jsonl"), dir.join("test.jsonl"));
    write_jsonl(&dev, &split.dev)?;
    write_jsonl(&test, &split.test)?;
    println!(
        "dev {} → {}\ntest {} → {}\ntest sha256 {}",
        split.dev.len(),
        dev.display(),
        split.test.len(),
        test.display(),
        sha256_file(&test)?
    );
    Ok(())
}

/// Chat messages asking for one option letter.
fn mcq_messages(q: &Mcq) -> Vec<Message> {
    let mut user = format!("{}\n\nOptions:\n", q.question);
    for (l, o) in LETTERS.iter().zip(&q.options) {
        let _ = writeln!(user, "{l}) {o}");
    }
    user.push_str("\nEnd with one line exactly 'Answer: X' where X is A, B, C or D.");
    vec![
        Message::system("You are an expert in Indian agriculture answering an exam question."),
        Message::user(user),
    ]
}

/// Ask every tier every question in `split`, appending to the outputs file.
///
/// # Errors
/// Fails if the split is missing (run `prep`), or the outputs file cannot be
/// written. A failed model call stops the run; stored calls are kept.
pub async fn run_tiers(ctx: &Ctx, split: &str, limit: Option<usize>) -> anyhow::Result<()> {
    let qs: Vec<Mcq> = read_jsonl(&split_path(ctx, split))
        .with_context(|| format!("reading the {split} split (run `prep` first)"))?;
    let out = outputs_path(ctx, split);
    let done: BTreeSet<(String, String, u32)> = if out.exists() {
        read_jsonl::<TierOutput>(&out)?
            .into_iter()
            .map(|o| (o.qid, o.tier, o.sample))
            .collect()
    } else {
        BTreeSet::new()
    };
    if let Some(parent) = out.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&out)
        .await
        .with_context(|| format!("opening {}", out.display()))?;
    let ladder = escalation_ladder(&ctx.settings);
    let n = limit.unwrap_or(qs.len()).min(qs.len());
    let mut made = 0u32;
    for (i, q) in qs.iter().take(n).enumerate() {
        for tier in &ladder {
            let samples = if ladder.first() == Some(tier) {
                MCQ_T1_SAMPLES
            } else {
                1
            };
            for s in 0..samples {
                if done.contains(&(q.id.clone(), tier.clone(), s)) {
                    continue;
                }
                let model = ctx
                    .settings
                    .tiers
                    .get(tier)
                    .map(|t| t.model.clone())
                    .with_context(|| format!("tier {tier} missing"))?;
                let temp = if s == 0 { 0.0 } else { 0.7 };
                let req = ChatRequest::new(model.clone(), mcq_messages(q), MCQ_MAX_TOKENS, temp)
                    .with_reasoning_effort(REASONING_EFFORT)
                    .with_seed(ctx.settings.seed + u64::from(s));
                let served = ctx.backend.chat(&req).await?;
                let r = served.resp;
                let usd = kisanroute_core::cost::cost_usd(
                    &ctx.settings,
                    &model,
                    r.tokens_in,
                    r.tokens_out,
                )?;
                let row = TierOutput {
                    qid: q.id.clone(),
                    tier: tier.clone(),
                    sample: s,
                    letter: parse_letter(&r.content),
                    tokens_in: r.tokens_in,
                    tokens_out: r.tokens_out,
                    ms: r.ms,
                    inr: usd * ctx.settings.usd_to_inr,
                };
                let mut line = serde_json::to_string(&row)?;
                line.push('\n');
                file.write_all(line.as_bytes()).await?;
                file.flush().await?;
                made += 1;
            }
        }
        eprintln!("[{}/{n}] {}", i + 1, q.id);
    }
    println!("{made} new calls stored in {}", out.display());
    Ok(())
}

/// Replay every policy on the stored outputs and print the table.
///
/// # Errors
/// Fails if the split or the outputs file is missing.
pub fn eval(ctx: &Ctx, split: &str) -> anyhow::Result<()> {
    let qs: Vec<Mcq> = read_jsonl(&split_path(ctx, split))
        .with_context(|| format!("reading the {split} split (run `prep` first)"))?;
    let outputs: Vec<TierOutput> = read_jsonl(&outputs_path(ctx, split))
        .with_context(|| format!("reading stored outputs (run `run-tiers --split {split}`)"))?;
    let gold: HashMap<String, char> = qs.iter().map(|q| (q.id.clone(), q.answer)).collect();
    let routes: HashMap<String, String> = qs
        .iter()
        .map(|q| {
            (
                q.id.clone(),
                estimate(&q.question).route.as_str().to_string(),
            )
        })
        .collect();
    let ladder = escalation_ladder(&ctx.settings);
    let cheap = ladder.first().cloned().unwrap_or_default();
    let strong = ladder.last().cloned().unwrap_or_default();
    let seed = ctx.settings.seed;
    let policies = [
        Policy::Always(cheap.clone()),
        Policy::Always(strong.clone()),
        Policy::Cascade {
            ladder: ladder.clone(),
            threshold: CONFIDENCE_THRESHOLD,
        },
        Policy::Routed {
            easy: cheap.clone(),
            moderate: cheap,
            high_risk: strong,
            routes,
            threshold: CONFIDENCE_THRESHOLD,
            ladder: ladder.clone(),
        },
        Policy::Oracle { ladder },
    ];
    let rows: Vec<_> = policies
        .iter()
        .map(|p| simulate(p, &outputs, &gold, seed))
        .collect();
    println!(
        "policy                     n  accuracy (95% CI)       ₹/1000 q  mean ms  p95 ms  escal."
    );
    for m in &rows {
        println!(
            "{:<24} {:>4}  {:>5.1}% ({:>5.1}–{:>5.1})  {:>9.3}  {:>7.0}  {:>6.0}  {:>5.0}%",
            m.name,
            m.n,
            m.accuracy * 100.0,
            m.ci_low * 100.0,
            m.ci_high * 100.0,
            m.inr_per_1000,
            m.mean_ms,
            m.p95_ms,
            m.escalation_rate * 100.0
        );
    }
    if let Some(routed) = rows.iter().find(|m| m.name.starts_with("routed")) {
        for fixed in rows.iter().filter(|m| m.name.starts_with("always")) {
            let i = compare_to_fixed(routed, fixed);
            println!(
                "routed vs {:<10}: cost saving {:+.1}%, accuracy {:+.1} pp, mean latency {:+.1}%",
                fixed.name, i.cost_saving_pct, i.accuracy_delta_pts, i.latency_delta_pct
            );
        }
    }
    let out = ctx
        .settings
        .paths
        .results_dir
        .join(format!("mcq_eval_{split}.json"));
    std::fs::write(&out, serde_json::to_string_pretty(&rows)?)
        .with_context(|| format!("writing {}", out.display()))?;
    println!("written to {}", out.display());
    Ok(())
}
