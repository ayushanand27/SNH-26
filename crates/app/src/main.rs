//! KisanRoute command line.
//!
//! - `ask "<question>" [--offline | --ollama] [--json]`: run the routed
//!   pipeline (estimate → plan → execute → confidence → escalate/stop) on one
//!   question and print the route, every step, latency and cost.
//! - `demo [--offline | --ollama] [--baseline T3]`: three questions (easy,
//!   moderate, high-risk) through the router and through a fixed one-model
//!   pipeline, then a comparison table.
//! - `eval [--mcq --split test]`: the free-form case set (default) or the
//!   BhashaBench-Krishi replay, routed against fixed pipelines.
//! - `smoke`: one live call per tier to check the key and model ids; with
//!   `--offline`, deterministic end-to-end assertions instead (see `smoke.rs`).
//! - `serve [--host 127.0.0.1] [--port 8080] [--offline | --ollama]`: the dashboard (`GET /`),
//!   `POST /api/ask` (routed + optional fixed T3), `GET /api/presets`,
//!   `GET /health`, `GET /ready`, `GET /metrics`, and `POST /ask`.
//! - `healthcheck [--port 8080]`: check the local server's `GET /health`.
//! - `prep`, `run-tiers --split dev|test`: build the MCQ split and store
//!   every tier's answers for `eval --mcq`.
//!
//! Logs go to stderr (`RUST_LOG=kisanroute=debug`); stdout holds the report.
//! Keys are read from the environment or `.env` and are never printed.

mod audit;
mod backend;
mod bakeoff;
mod benchmarks;
mod calibrated;
mod capabilities;
mod demo;
mod executor;
mod freeform;
mod kcc_eval;
mod mcq;
mod replay;
mod report;
mod server;
mod smoke;
mod split;
mod tune;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::Context;
use clap::{Parser, Subcommand};
use kisanroute_core::bm25::Bm25Index;
use kisanroute_core::config::{self, process_env};
use kisanroute_core::cost::CallLog;
use kisanroute_core::data::{Doc, KccRow, clean_kcc_rows, read_jsonl};
use kisanroute_core::dose::DoseGate;
use kisanroute_core::safety::{verified_count, verified_only};
use kisanroute_llm::OpenAiCompatClient;
use kisanroute_llm::vision::{ImageClip, ImageFormat, MockDescriber, Vision};
use kisanroute_llm::whisper::{
    AudioClip, AudioFormat, MockTranscriber, SpeechToText, WhisperClient,
};
use tracing_subscriber::EnvFilter;

use crate::backend::{Backend, Mode, env_or_dotenv};
use crate::executor::Ctx;

/// KisanRoute: a cost-aware, safety-gated router for farmer questions.
#[derive(Debug, Parser)]
#[command(name = "kisanroute", version, about)]
struct Cli {
    /// Path to config.toml.
    #[arg(long, global = true, default_value = "config.toml")]
    config: PathBuf,
    /// Path to the .env file with GROQ_API_KEY (and DEEPSEEK_API_KEY for a deepseek tier).
    #[arg(long, global = true, default_value = ".env")]
    env: PathBuf,
    /// Use canned mock answers: no key, no network.
    #[arg(long, global = true, conflicts_with = "ollama")]
    offline: bool,
    /// Skip Groq and use the local Ollama server only.
    #[arg(long, global = true)]
    ollama: bool,
    /// The subcommand to run.
    #[command(subcommand)]
    cmd: Cmd,
}

/// KisanRoute subcommands (see the module docs).
#[derive(Debug, Subcommand)]
enum Cmd {
    /// Route one question and print the trace.
    Ask {
        /// The farmer's question.
        question: String,
        /// Print the full trace as JSON instead of the table.
        #[arg(long)]
        json: bool,
        /// How the question arrived: text, image or voice. Image abstains to
        /// KCC (no vision model); voice without `--audio` abstains too.
        #[arg(long, default_value = "text")]
        input: kisanroute_core::needs::InputKind,
        /// A recorded voice note (wav, mp3, m4a, ogg, webm, flac) to
        /// transcribe with Whisper and route; the question text is ignored.
        #[arg(long, conflicts_with = "image")]
        audio: Option<PathBuf>,
        /// A photo (jpg, png, webp) for the `[vision]` model to read and
        /// route; needs `media.image = true`.
        #[arg(long)]
        image: Option<PathBuf>,
        /// `shipped` (routed Groq ladder) or `calibrated` (T1 ‖ T3 vote, DS
        /// second opinion, abstain); default: `[policy] default` in config.toml.
        #[arg(long)]
        policy: Option<kisanroute_core::config::LivePolicy>,
    },
    /// Run the easy / moderate / high-risk demo against a fixed pipeline.
    Demo {
        /// Tier the fixed baseline pipeline always uses.
        #[arg(long, default_value = "T3")]
        baseline: String,
        /// Also write every trace as JSON to this file.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Compare routed with fixed pipelines (free-form cases, or `--mcq`).
    Eval {
        /// Replay stored MCQ outputs instead of running the free-form cases.
        #[arg(long)]
        mcq: bool,
        /// MCQ split to replay.
        #[arg(long, default_value = "test")]
        split: String,
        /// Free-form case file.
        #[arg(long, default_value = "data/eval/freeform_cases.jsonl")]
        cases: PathBuf,
        /// Tier of the one-call fixed baseline.
        #[arg(long, default_value = "T3")]
        baseline: String,
        /// Where to write the results JSON.
        #[arg(long, default_value = "results/freeform_eval.json")]
        out: PathBuf,
    },
    /// One short live call per tier (key and model ids); with `--offline`,
    /// deterministic assertions on routing, ₹ ledger, confidence and the dose gate.
    Smoke,
    /// Serve the dashboard, `POST /api/ask`, `GET /api/presets` and `POST /ask`.
    Serve {
        /// Address to bind. Keep 127.0.0.1 for a local demo; a container
        /// needs 0.0.0.0 (set KISANROUTE_API_TOKEN when it is public).
        #[arg(long, default_value = "127.0.0.1")]
        host: std::net::IpAddr,
        /// Port to listen on.
        #[arg(long, default_value_t = 8080)]
        port: u16,
    },
    /// Check `GET /health` on 127.0.0.1.
    Healthcheck {
        /// Port the server listens on.
        #[arg(long, default_value_t = 8080)]
        port: u16,
    },
    /// Inspect the tamper-evident answer audit log.
    Audit {
        #[command(subcommand)]
        command: AuditCommand,
    },
    /// Build the frozen MCQ dev/test split from `data/raw/bbk_raw.jsonl`.
    Prep {
        /// Dev questions per difficulty level.
        #[arg(long, default_value_t = 10)]
        dev: usize,
        /// Test questions per difficulty level.
        #[arg(long, default_value_t = 20)]
        test: usize,
    },
    /// Freeze the route-stratified test_v1 (200) and dev_v1 (100) splits
    /// from the raw BhashaBench-Krishi and KCC downloads.
    MakeSplit {
        /// Test questions, shared across easy / moderate / high-risk.
        #[arg(long, default_value_t = kisanroute_core::route_split::TEST_V1_SIZE)]
        test: usize,
        /// Dev questions, disjoint from test.
        #[arg(long, default_value_t = kisanroute_core::route_split::DEV_V1_SIZE)]
        dev: usize,
        /// Seed for the hash order; defaults to `seed` in config.toml.
        #[arg(long)]
        seed: Option<u64>,
        /// Replace an existing split even if its contents would change.
        #[arg(long)]
        force: bool,
    },
    /// Freeze fresh MCQ-only test_v2 / dev_v2 splits that leave out every v1 row.
    MakeSplitV2 {
        /// Test MCQs per route.
        #[arg(long, default_value_t = split::TEST_V2_PER_ROUTE)]
        test_per_route: usize,
        /// Dev MCQs per route.
        #[arg(long, default_value_t = split::DEV_V2_PER_ROUTE)]
        dev_per_route: usize,
        /// Seed for the hash order; defaults to `seed` in config.toml.
        #[arg(long)]
        seed: Option<u64>,
        /// Replace an existing v2 split even if its contents would change.
        #[arg(long)]
        force: bool,
    },
    /// Record T1, T3 and verify calls for every question of a frozen split.
    Replay {
        /// Split file; its `.sha256` must sit beside it and match.
        #[arg(long)]
        split: PathBuf,
        /// Output JSONL; existing ids are skipped (resume).
        #[arg(long)]
        out: PathBuf,
        /// Also record an independent answer from this `[second_opinion.X]`
        /// tier (repeatable), stored as role `answer_x`.
        #[arg(long = "extra")]
        extra: Vec<String>,
    },
    /// Score fixed pipelines against the router from a replay file (no API calls).
    Bakeoff {
        /// Split file the replay was recorded on.
        #[arg(long)]
        split: PathBuf,
        /// Replay JSONL from `replay`.
        #[arg(long)]
        replay: PathBuf,
        /// Also print the top N of all 64 routed policies (use on dev only).
        #[arg(long, default_value_t = 0)]
        search: usize,
        /// Dev split to fit the calibrated policy on (never the split being scored).
        #[arg(long, requires = "fit_replay")]
        fit_split: Option<PathBuf>,
        /// Replay recorded on `--fit-split`.
        #[arg(long, requires = "fit_split")]
        fit_replay: Option<PathBuf>,
    },
    /// Offline scripted safety eval on the KCC-style cases: unsafe doses
    /// shown, INR and ms per query for shipped, calibrated and fixed T3.
    KccEval {
        /// Case file.
        #[arg(long, default_value = "data/eval/kcc_safety_eval.jsonl")]
        cases: PathBuf,
        /// JSON report (a Markdown copy is written next to it).
        #[arg(long, default_value = "results/kcc_safety_eval.json")]
        out: PathBuf,
    },
    /// Fit the live `calibrated` policy's cells on a dev split's replay
    /// (offline, deterministic) and write them as JSON.
    FitCalibrated {
        /// Dev split; a test split is refused.
        #[arg(long, default_value = "data/splits/dev_v2.jsonl")]
        split: PathBuf,
        /// Replay recorded on that split with `--extra DS`.
        #[arg(long, default_value = "results/replay_dev_v2.jsonl")]
        replay: PathBuf,
        /// Where to write the cells.
        #[arg(long, default_value = "data/calibrated_cells_dev_v2.json")]
        out: PathBuf,
    },
    /// Grid-search router knobs on dev_v1 from a replay (offline) and write config.tuned.toml.
    Tune {
        /// Dev split; test_v1 is refused.
        #[arg(long, default_value = "data/splits/dev_v1.jsonl")]
        split: PathBuf,
        /// Replay JSONL recorded on that split.
        #[arg(long, default_value = "results/replay_dev_v1.jsonl")]
        replay: PathBuf,
        /// Where to write the tuned config (config.toml is never touched).
        #[arg(long, default_value = "config.tuned.toml")]
        out: PathBuf,
    },
    /// Score a tuned config once on a held-out split from its replay (offline).
    TuneEval {
        /// Tuned config from `tune`.
        #[arg(long, default_value = "config.tuned.toml")]
        tuned: PathBuf,
        /// Held-out split.
        #[arg(long, default_value = "data/splits/test_v1.jsonl")]
        split: PathBuf,
        /// Replay JSONL recorded on that split.
        #[arg(long, default_value = "results/replay_test_v1.jsonl")]
        replay: PathBuf,
        /// Report to write; refuses to overwrite.
        #[arg(long, default_value = "results/tuned_test_v1.md")]
        report: PathBuf,
    },
    /// Ask every tier every question in a split and store the answers.
    RunTiers {
        /// `dev` or `test`.
        #[arg(long, default_value = "dev")]
        split: String,
        /// Only the first N questions (to stay inside the free tier).
        #[arg(long)]
        limit: Option<usize>,
    },
}

#[derive(Debug, Subcommand)]
enum AuditCommand {
    /// Verify every record and hash link in the JSONL log.
    Verify {
        /// Audit JSONL file (default: results/audit.jsonl).
        #[arg(long)]
        path: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let json_logs = matches!(
        std::env::var("KISANROUTE_LOG_FORMAT").as_deref(),
        Ok("json")
    );
    if json_logs {
        tracing_subscriber::fmt()
            .json()
            .with_env_filter(
                EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| EnvFilter::new("kisanroute=info")),
            )
            .with_writer(std::io::stderr)
            .init();
    } else {
        tracing_subscriber::fmt()
            .with_env_filter(
                EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| EnvFilter::new("kisanroute=info")),
            )
            .with_writer(std::io::stderr)
            .init();
    }

    let cli = Cli::parse();
    if let Cmd::Audit {
        command: AuditCommand::Verify { path },
    } = &cli.cmd
    {
        let path = path
            .as_deref()
            .unwrap_or_else(|| Path::new("results/audit.jsonl"));
        match audit::verify(path) {
            Ok(records) => println!("OK {records} records"),
            Err(error) => {
                eprintln!("BAD seq {}: {}", error.seq, error.reason);
                std::process::exit(4);
            }
        }
        return Ok(());
    }
    if let Cmd::Healthcheck { port } = &cli.cmd {
        if server::healthcheck(*port).await {
            return Ok(());
        }
        anyhow::bail!("health check failed on 127.0.0.1:{port}");
    }
    let mode = if cli.offline {
        Mode::Offline
    } else if cli.ollama {
        Mode::OllamaOnly
    } else {
        Mode::Live
    };
    let mut ctx = build_ctx(&cli.config, &cli.env, mode, needs_safety_tables(&cli.cmd))?;
    tracing::info!(providers = %ctx.backend.describe(), "providers configured");
    tracing::info!(capabilities = %ctx.capabilities().summary(), "instance capabilities");
    // Fail closed before any call: a farmer-facing command that would run
    // `calibrated` (asked for, or the config default) without its cells or
    // second-opinion key refuses to start.
    let wants_calibrated = match &cli.cmd {
        Cmd::Ask { policy, .. } => policy.unwrap_or(ctx.settings.policy.default),
        Cmd::Serve { .. } => ctx.settings.policy.default,
        _ => kisanroute_core::config::LivePolicy::Shipped,
    } == kisanroute_core::config::LivePolicy::Calibrated;
    if wants_calibrated && let Err(why) = &ctx.calibrated {
        anyhow::bail!("policy calibrated is not available: {why}");
    }

    match cli.cmd {
        Cmd::Ask {
            question,
            json,
            input,
            audio,
            image,
            policy,
        } => {
            let policy = policy.unwrap_or(ctx.settings.policy.default);
            let trace = match (audio, image) {
                (Some(path), _) => {
                    executor::run_audio_with(&ctx, &read_clip(&path)?, policy).await?
                }
                (None, Some(path)) => {
                    executor::run_image_with(&ctx, &read_image(&path)?, policy).await?
                }
                (None, None) => executor::run_policy(&ctx, &question, input, policy).await?,
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&trace)?);
            } else {
                print!("{}", report::trace_text(&trace, &ctx.settings));
            }
        }
        Cmd::Demo { baseline, out } => {
            demo::run_demo(&ctx, &baseline, out.as_deref()).await?;
        }
        Cmd::Eval {
            mcq,
            split,
            cases,
            baseline,
            out,
        } => {
            if mcq {
                mcq::eval(&ctx, &split)?;
            } else {
                freeform::run_eval(&ctx, &cases, &baseline, Some(&out)).await?;
            }
        }
        Cmd::Smoke if mode == Mode::Offline => {
            let c = smoke::run_offline(&ctx).await?;
            println!("{} of {} checks passed", c.total - c.failed.len(), c.total);
            if !c.failed.is_empty() {
                anyhow::bail!("{} smoke check(s) failed", c.failed.len());
            }
        }
        Cmd::Smoke => smoke(&ctx).await?,
        Cmd::Serve { host, port } => {
            server::serve(ctx, host, port, server::token_from_env()).await?;
        }
        Cmd::Healthcheck { .. } => {}
        Cmd::Audit { .. } => unreachable!("audit verification is handled before context loading"),
        Cmd::Prep { dev, test } => mcq::prep(&ctx, dev, test)?,
        Cmd::MakeSplit {
            test,
            dev,
            seed,
            force,
        } => split::make_split(
            &ctx.settings.paths.raw_dir,
            &ctx.settings.paths.splits_dir,
            test,
            dev,
            seed.unwrap_or(ctx.settings.seed),
            force,
        )?,
        Cmd::MakeSplitV2 {
            test_per_route,
            dev_per_route,
            seed,
            force,
        } => split::make_split_v2(
            &ctx.settings.paths.raw_dir,
            &ctx.settings.paths.splits_dir,
            test_per_route,
            dev_per_route,
            seed.unwrap_or(ctx.settings.seed),
            force,
        )?,
        Cmd::Replay { split, out, extra } => run_replay(&ctx, &split, &out, &extra).await?,
        Cmd::Bakeoff {
            split,
            replay,
            search,
            fit_split,
            fit_replay,
        } => bakeoff::run(
            &ctx.settings,
            &split,
            &replay,
            search,
            fit_split.as_deref().zip(fit_replay.as_deref()),
        )?,
        Cmd::KccEval { cases, out } => {
            // Scripted, offline and deterministic: no network, no call log,
            // no retrieval corpus (so prompts, tokens and INR never drift).
            let cs = kcc_eval::read_cases(&cases)?;
            ctx.backend = kcc_eval::scripted_backend(&cs);
            ctx.log = None;
            ctx.index = None;
            let root = cli
                .config
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            ctx.calibrated =
                executor::LiveCalibrated::load(&ctx.settings, &ctx.backend, Mode::Offline, root);
            kcc_eval::run_cli(&ctx, &cs, &out).await?;
        }
        Cmd::FitCalibrated { split, replay, out } => {
            fit_calibrated(&ctx.settings, &split, &replay, &out)?;
        }
        Cmd::Tune { split, replay, out } => tune::run(&ctx.settings, &split, &replay, &out)?,
        Cmd::TuneEval {
            tuned,
            split,
            replay,
            report,
        } => tune::run_eval(&ctx.settings, &tuned, &split, &replay, &report)?,
        Cmd::RunTiers { split, limit } => mcq::run_tiers(&ctx, &split, limit).await?,
    }
    Ok(())
}

/// `fit-calibrated`: fit the cells on a dev replay and write them as JSON.
///
/// # Errors
/// Fails on a test split, unreadable files, or a replay without DS calls.
fn fit_calibrated(
    settings: &kisanroute_core::Settings,
    split: &Path,
    replay: &Path,
    out: &Path,
) -> anyhow::Result<()> {
    let name = split.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name.starts_with("test") {
        anyhow::bail!(
            "{}: fit on a dev split, never a test split",
            split.display()
        );
    }
    let (items, skipped) = bakeoff::load(settings, split, replay)?;
    if !calibrated::has_second(&items) {
        anyhow::bail!("{}", calibrated::missing_note());
    }
    let file = calibrated::CellsFile::fit(
        &items,
        &split.display().to_string().replace('\\', "/"),
        &replay.display().to_string().replace('\\', "/"),
    );
    let mut text = serde_json::to_string_pretty(&file)?;
    text.push('\n');
    std::fs::write(out, text).with_context(|| format!("writing {}", out.display()))?;
    println!(
        "{} graded items ({skipped} skipped), cells written to {}\n\n{}",
        file.graded,
        out.display(),
        file.cells.table()
    );
    Ok(())
}

/// One tiny call per tier; prints model, provider, tokens and ms.
async fn smoke(ctx: &Ctx) -> anyhow::Result<()> {
    let mut failed = 0;
    for (name, tier) in &ctx.settings.tiers {
        let req = kisanroute_llm::ChatRequest::new(
            tier.model.clone(),
            vec![kisanroute_llm::Message::user(
                "Reply with the single word OK.",
            )],
            200,
            0.0,
        )
        .with_reasoning_effort(executor::REASONING_EFFORT);
        match ctx.backend.chat(&req).await {
            Ok(s) => println!(
                "{name} {:<24} via {:<6} {:>4} in {:>4} out {:>6.0} ms  {:?}",
                s.model,
                s.provider.as_str(),
                s.resp.tokens_in,
                s.resp.tokens_out,
                s.resp.ms,
                report::truncate(&s.resp.content, 40)
            ),
            Err(e) => {
                failed += 1;
                println!("{name} {} FAILED: {e}", tier.model);
            }
        }
    }
    if failed > 0 {
        anyhow::bail!("{failed} tier(s) failed");
    }
    Ok(())
}

/// Read a voice note from disk; its format comes from the file extension.
fn read_clip(path: &Path) -> anyhow::Result<AudioClip> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let format = AudioFormat::from_extension(ext).with_context(|| {
        format!(
            "{}: use a wav, mp3, m4a, ogg, webm or flac file",
            path.display()
        )
    })?;
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    AudioClip::new(bytes, format).with_context(|| path.display().to_string())
}

/// Read a photo from disk; its format comes from the file extension.
fn read_image(path: &Path) -> anyhow::Result<ImageClip> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let format = ImageFormat::from_extension(ext)
        .with_context(|| format!("{}: use a jpg, png or webp file", path.display()))?;
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    ImageClip::new(bytes, format).with_context(|| path.display().to_string())
}

/// Commands that answer a farmer. They must not start without the dose
/// table and the banned list: no gate means no safety check at all.
fn needs_safety_tables(cmd: &Cmd) -> bool {
    matches!(
        cmd,
        Cmd::Ask { .. } | Cmd::Serve { .. } | Cmd::KccEval { .. }
    )
}

/// Load the verified-only dose gate from `data`.
///
/// With `required` (the farmer-facing `ask` and `serve`) a missing or
/// malformed `dose_table.csv`, `aliases.csv` or `banned.csv` is a start-up
/// error: fail closed. Otherwise (offline evals, tools) it is a warning and
/// `None`, so doses are withheld.
///
/// # Errors
/// When `required` and any of the three tables fails to load.
fn load_gate(data: &Path, required: bool) -> anyhow::Result<Option<DoseGate>> {
    let table = data.join("dose_table.csv");
    let aliases = data.join("aliases.csv");
    let loaded = if required {
        DoseGate::load_with_banned(&table, &aliases, &data.join("banned.csv"))
    } else {
        DoseGate::load(&table, &aliases)
    }
    .and_then(|g| {
        let (ok, all) = verified_count(&g);
        tracing::info!(
            verified = ok,
            rows = all,
            "dose table: only verified rows are used"
        );
        verified_only(&g)
    });
    match loaded {
        Ok(g) => Ok(Some(g)),
        Err(e) if required => Err(anyhow::Error::new(e)).with_context(|| {
            format!(
                "safety tables in {} did not load (dose_table.csv, aliases.csv, banned.csv); refusing to start",
                data.display()
            )
        }),
        Err(e) => {
            tracing::warn!(error = %e, "dose gate table not loaded; doses will be withheld");
            Ok(None)
        }
    }
}

/// Load settings, the model backend, the dose gate and the retrieval corpus.
fn build_ctx(
    config_path: &Path,
    env_path: &Path,
    mode: Mode,
    require_gate: bool,
) -> anyhow::Result<Ctx> {
    // Keys are checked here, not in config::load, because only GROQ_API_KEY
    // is needed for `ask`, and not at all offline or with Ollama.
    let settings = config::load(config_path, env_path, &process_env, false)
        .with_context(|| format!("loading {}", config_path.display()))?;
    let backend = Backend::new(mode, true, &settings, &env_or_dotenv(env_path))?;
    // Voice notes: Groq Whisper live (same key as the Groq tiers), the mock
    // offline, none with Ollama only (voice then fails closed to KCC).
    let stt = match mode {
        _ if !settings.media.voice => None,
        Mode::Offline => Some(SpeechToText::Mock(MockTranscriber::new())),
        Mode::Live => settings
            .keys
            .groq
            .clone()
            .map(WhisperClient::new)
            .transpose()
            .context("building the Whisper client")?
            .map(SpeechToText::Groq),
        Mode::OllamaOnly => None,
    };
    // Photos: the [vision] model live (its own key), the mock offline, none
    // with Ollama only or when media.image is off (photos fail closed).
    let vision = match (&settings.vision, mode) {
        _ if !settings.media.image => None,
        (Some(v), Mode::Offline) => Some(Vision::Mock {
            mock: MockDescriber::new(),
            model: v.model.clone(),
        }),
        (Some(v), Mode::Live) => {
            let key = v
                .api_key_env
                .as_ref()
                .and_then(|name| settings.keys.by_env.get(name));
            match (key, &v.base_url) {
                (Some(k), Some(url)) => Some(Vision::Live {
                    client: OpenAiCompatClient::new(k.clone(), url)
                        .context("building the vision client")?,
                    model: v.model.clone(),
                }),
                _ => {
                    tracing::warn!(
                        "media.image is on but the vision key is not set: photos fail closed"
                    );
                    None
                }
            }
        }
        _ => None,
    };

    let data = &settings.paths.data_dir;
    // Default-deny: the gate (and the corpus built from it) only knows rows
    // that cite the label page they were read from. See core::safety.
    let gate = load_gate(data, require_gate)?;

    let (index, corpus) = load_corpus(&settings.paths.raw_dir, gate.as_ref());
    let log = if mode == Mode::Offline {
        None
    } else {
        match CallLog::open(&settings.paths.calls_log) {
            Ok(l) => Some(Mutex::new(l)),
            Err(e) => {
                tracing::warn!(error = %e, "call log not opened");
                None
            }
        }
    };
    let run_id = format!(
        "cli-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    );
    // The live calibrated policy: its cells (relative to the config's
    // folder) and a reachable second opinion, or why not.
    let root = config_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let calibrated = executor::LiveCalibrated::load(&settings, &backend, mode, root);
    Ok(Ctx {
        settings,
        backend,
        gate,
        index,
        corpus,
        run_id,
        log,
        stt,
        vision,
        calibrated,
    })
}

/// `replay`: exclude both frozen splits' ids (and this split's) from the
/// corpus, run, and print the summary.
async fn run_replay(
    ctx: &executor::Ctx,
    split: &Path,
    out: &Path,
    extra: &[String],
) -> anyhow::Result<()> {
    let mut exclude = std::collections::HashSet::new();
    let dir = &ctx.settings.paths.splits_dir;
    for p in [
        split.to_path_buf(),
        dir.join("test_v1.jsonl"),
        dir.join("dev_v1.jsonl"),
        dir.join("test_v2.jsonl"),
        dir.join("dev_v2.jsonl"),
    ] {
        if p.exists() {
            let rows: Vec<kisanroute_core::route_split::SplitRow> = read_jsonl(&p)?;
            exclude.extend(rows.into_iter().map(|r| r.id));
        }
    }
    let index = replay::corpus_without(&ctx.settings.paths.raw_dir, &exclude)?;
    let s = replay::replay(
        ctx,
        Some(&index),
        split,
        out,
        extra,
        replay::ReplayOptions::live(),
    )
    .await?;
    println!(
        "{}: {} rows in split, {} already done, {} written now, {} failed{}",
        out.display(),
        s.total,
        s.skipped,
        s.written,
        s.failed,
        if s.stopped_early {
            " (stopped after repeated failures; rerun to resume)"
        } else {
            ""
        }
    );
    for (model, (tin, tout, treason)) in &s.tokens {
        println!("{model}: {tin} in, {tout} out (of which {treason} reasoning reported)");
    }
    Ok(())
}

/// The KCC corpus if `data/raw/kcc_raw.jsonl` exists, else the label table rows.
///
/// The label table is tiny (one document per chemical × crop row) but it is
/// the source the dose gate trusts, so a HighRisk answer is grounded in the
/// same numbers it will be checked against.
fn load_corpus(raw_dir: &Path, gate: Option<&DoseGate>) -> (Option<Bm25Index>, String) {
    let kcc = raw_dir.join("kcc_raw.jsonl");
    if kcc.exists() {
        match read_jsonl::<serde_json::Value>(&kcc) {
            Ok(raw) => {
                let rows: Vec<KccRow> = clean_kcc_rows(&raw);
                let docs: Vec<Doc> = rows
                    .iter()
                    .take(20_000)
                    .map(|r| Doc {
                        id: r.id.clone(),
                        text: format!("Q: {} A: {}", r.question, r.answer),
                    })
                    .collect();
                if !docs.is_empty() {
                    let n = docs.len();
                    return (
                        Some(Bm25Index::build(&docs)),
                        format!("KCC corpus ({n} docs)"),
                    );
                }
            }
            Err(e) => tracing::warn!(error = %e, "KCC corpus not read"),
        }
    }
    let Some(g) = gate else {
        return (None, "none".into());
    };
    let docs: Vec<Doc> = g
        .rows()
        .iter()
        .enumerate()
        .map(|(i, r)| Doc {
            id: format!("label-{i}"),
            text: format!(
                "Label use: {} {} on {} against {}: {}-{} {} of formulation{}; pre-harvest interval {} days.",
                r.chemical,
                r.formulation,
                r.crop,
                r.pest,
                r.dose_min,
                r.dose_max,
                r.dose_unit,
                match (r.water_l_min, r.water_l_max) {
                    (Some(a), Some(b)) => format!(" in {a}-{b} L water per ha"),
                    _ => String::new(),
                },
                r.waiting_days
                    .map_or_else(|| "not given".to_string(), |d| d.to_string()),
            ),
        })
        .collect();
    let n = docs.len();
    (
        Some(Bm25Index::build(&docs)),
        format!("label table ({n} rows)"),
    )
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
