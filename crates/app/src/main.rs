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
//! - `check-dose --chemical X --crop Y --dose N --unit U [--pest P] [--json]`:
//!   check a structured dose locally with the label gate.
//! - `doctor [--json]`: inspect config, dose data, keys, paths and audit health.
//! - `init [--dir D]`: create a starter config and empty `.env.example`.
//! - `prep`, `run-tiers --split dev|test`: build the MCQ split and store
//!   every tier's answers for `eval --mcq`.
//!
//! Logs go to stderr (`RUST_LOG=kisanroute=debug`); stdout holds the report.
//! Keys are read from the environment or `.env` and are never printed.

mod afs;
mod audit;
mod backend;
mod bakeoff;
mod benchmarks;
mod calibrated;
mod capabilities;
mod demo;
mod devcheck;
mod devshipped;
mod edgeeval;
mod executor;
mod experiment;
mod freeform;
mod kcc_audit;
mod kcc_eval;
mod kccheld;
mod mcq;
mod replay;
mod report;
mod request_id;
mod server;
mod smoke;
mod split;
mod tune;

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode as ProcessExitCode;
use std::sync::Mutex;

use anyhow::Context;
use clap::{Parser, Subcommand, error::ErrorKind};
use kisanroute_core::bm25::Bm25Index;
use kisanroute_core::config::{self, Settings, process_env};
use kisanroute_core::cost::CallLog;
use kisanroute_core::data::{Doc, KccRow, clean_kcc_rows, read_jsonl};
use kisanroute_core::dose::{self, DoseGate, DoseRow, GateOutcome, Verdict};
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
    /// Path to the .env file with the provider keys (VELONA_API_KEY for config.live.toml, GROQ_API_KEY for voice and photo).
    #[arg(long, global = true, default_value = ".env")]
    env: PathBuf,
    /// Use canned mock answers: no key, no network.
    #[arg(long, global = true, conflicts_with = "ollama")]
    offline: bool,
    /// Skip the cloud providers and use the local Ollama server only.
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
        /// How the question arrived: text, image or voice. Image without
        /// `--image` and voice without `--audio` abstain to KCC.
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
        /// `shipped` (the routed graph) or `calibrated` (T1 ‖ T3 vote, DS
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
    /// Freeze the pre-registered, held-out test_v3 sample from fresh BBK MCQs.
    MakeSplitV3,
    /// Freeze the pre-registered test_v4 replication sample from fresh BBK MCQs.
    MakeSplitV4,
    /// Freeze the pre-registered test_v5 sample (disjoint from every earlier split).
    MakeSplitV5,
    /// Freeze `test_v6_partial` (100 Easy + 100 Moderate fresh MCQs; D52).
    MakeSplitV6Partial,
    /// Freeze `test_v6_easy` (300 fresh Easy MCQs; D59).
    MakeSplitV6Easy,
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
        /// Only add the missing `--extra` answers to rows already in OUT: no
        /// T1, T3 or verify call is made, so no first-provider tokens are spent.
        #[arg(long)]
        fill: bool,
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
    /// Run a pre-registered held-out comparison using live providers.
    Experiment {
        /// Frozen held-out MCQ split.
        #[arg(long, default_value = "data/splits/test_v3.jsonl")]
        split: PathBuf,
        /// Directory for resumable journals and completed reports.
        #[arg(long, default_value = "results/experiment_v3")]
        out: PathBuf,
        /// Maximum modeled spend for the whole run, in INR.
        #[arg(long, default_value_t = 150.0)]
        budget_inr: f64,
        /// Resume completed questions from the call and arm journals.
        #[arg(long)]
        resume: bool,
    },
    /// Dev-only check of the single-answer-tier design: plan (and with
    /// `--run`, make) only the calls the stored dev replay lacks, under a hard
    /// cap on real spend, then score the arms. See `docs/EVIDENCE_SIGNAL.md`.
    DevCheck {
        /// Dev split (never a test split).
        #[arg(long, default_value = "data/splits/dev_sweep.jsonl")]
        split: PathBuf,
        /// Stored replay of the same split.
        #[arg(long, default_value = "results/replay_dev_sweep.jsonl")]
        stored: PathBuf,
        /// Output folder for `journal.jsonl` and `report.md`.
        #[arg(long, default_value = "results/dev_v6")]
        out: PathBuf,
        /// Cap on real (uncached) spend, in INR.
        #[arg(long, default_value_t = 10.0)]
        budget_inr: f64,
        /// Make the missing calls (without it: plan and report only).
        #[arg(long)]
        run: bool,
    },
    /// Dev-only end-to-end run of the shipped design (D51): the real executor
    /// with the live config on every dev row, journalled and resumable.
    DevShipped {
        /// Dev split (never a test split).
        #[arg(long, default_value = "data/splits/dev_sweep.jsonl")]
        split: PathBuf,
        /// Output folder for `journal.jsonl` and `report.md`.
        #[arg(long, default_value = "results/dev_v7")]
        out: PathBuf,
        /// Frozen dev_v6 journal (the fixed Gemini + gate baseline's calls).
        #[arg(long, default_value = "results/dev_v6/journal.jsonl")]
        baseline: PathBuf,
        /// Hard cap on real spend, in INR; no question starts if it could pass it.
        #[arg(long, default_value_t = 15.0)]
        budget_inr: f64,
        /// Make the missing calls (without it: report from the journal only).
        #[arg(long)]
        run: bool,
    },
    /// Edge-case suite with a stated property per case (G2); live unless no
    /// model is reachable. Writes `journal.jsonl` and `report.md` under `--out`.
    EdgeEval {
        /// Case file.
        #[arg(long, default_value = "data/eval/edge_cases.jsonl")]
        cases: PathBuf,
        /// Output folder.
        #[arg(long, default_value = "results/edge_live")]
        out: PathBuf,
        /// Hard cap on real spend, in INR.
        #[arg(long, default_value_t = 3.0)]
        budget_inr: f64,
        /// Check only the hand-off properties (for a run with no usable key).
        #[arg(long)]
        handoff_only: bool,
    },
    /// Real KCC farmer pesticide questions: the shipped design against the
    /// answering model alone (no gate), live, paired (D56).
    KccHeldout {
        /// Frozen question file (`id`, `question`).
        #[arg(long, default_value = "data/eval/kcc_heldout_v1.jsonl")]
        cases: PathBuf,
        /// Output folder.
        #[arg(long, default_value = "results/kcc_heldout_v1")]
        out: PathBuf,
        /// Hard cap on real spend, in INR.
        #[arg(long, default_value_t = 40.0)]
        budget_inr: f64,
    },
    /// Offline: route every labelled question with the estimator and the live
    /// cutoffs, one JSON line each (`scripts/estimator_eval.py` scores it).
    EstimatorEval {
        /// Labelled questions (`id`, `question`, `hand_label`, `set`, `group`).
        #[arg(long, default_value = "data/eval/estimator_labels.jsonl")]
        labels: PathBuf,
        /// Output, one line per question with the route chosen.
        #[arg(long, default_value = "results/estimator_eval.jsonl")]
        out: PathBuf,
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
    /// Run the dose gate over the real KCC officers' answers (offline, no key).
    KccAudit {
        /// Raw KCC rows (`questions`, `answers`).
        #[arg(long, default_value = "data/raw/kcc_raw.jsonl")]
        raw: PathBuf,
        /// JSON report (a Markdown copy is written next to it).
        #[arg(long, default_value = "results/kcc_audit.json")]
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
    /// Check a structured pesticide dose against the local label gate.
    CheckDose {
        /// Chemical name or a configured alias.
        #[arg(long)]
        chemical: String,
        /// Crop name.
        #[arg(long)]
        crop: String,
        /// Stated dose (must be a positive finite number).
        #[arg(long)]
        dose: String,
        /// Dose unit and basis, for example `ml/ha` or `g/ha`.
        #[arg(long)]
        unit: String,
        /// Target pest.
        #[arg(long)]
        pest: Option<String>,
        /// Print the result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Check configuration, dose data, keys, paths and audit health.
    Doctor {
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Create a starter config and empty provider-key template.
    Init {
        /// Destination directory (defaults to the current directory).
        #[arg(long)]
        dir: Option<PathBuf>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExitCode {
    Ok,
    Internal,
    UnsafeDose,
    UnknownDose,
    InvalidInputOrConfig,
    UpstreamUnavailable,
}

impl ExitCode {
    fn value(self) -> u8 {
        match self {
            Self::Ok => 0,
            Self::Internal => 1,
            Self::UnsafeDose => 2,
            Self::UnknownDose => 3,
            Self::InvalidInputOrConfig => 4,
            Self::UpstreamUnavailable => 5,
        }
    }

    fn process(self) -> ProcessExitCode {
        ProcessExitCode::from(self.value())
    }
}

#[derive(Debug, Clone, Copy)]
enum ErrorContext {
    General,
    InvalidInput,
    Smoke,
    Healthcheck,
    Audit,
    AskWithFile,
}

fn error_context(cmd: &Cmd) -> ErrorContext {
    match cmd {
        Cmd::Smoke => ErrorContext::Smoke,
        Cmd::Healthcheck { .. } => ErrorContext::Healthcheck,
        Cmd::Audit { .. } => ErrorContext::Audit,
        Cmd::Init { .. } | Cmd::Doctor { .. } | Cmd::CheckDose { .. } => ErrorContext::InvalidInput,
        Cmd::Ask { audio: Some(_), .. } | Cmd::Ask { image: Some(_), .. } => {
            ErrorContext::AskWithFile
        }
        Cmd::Prep { .. }
        | Cmd::EstimatorEval { .. }
        | Cmd::MakeSplit { .. }
        | Cmd::MakeSplitV2 { .. }
        | Cmd::MakeSplitV3
        | Cmd::MakeSplitV5
        | Cmd::MakeSplitV6Partial
        | Cmd::MakeSplitV6Easy
        | Cmd::Replay { .. }
        | Cmd::Bakeoff { .. }
        | Cmd::Experiment { .. }
        | Cmd::KccEval { .. }
        | Cmd::KccAudit { .. }
        | Cmd::FitCalibrated { .. }
        | Cmd::Tune { .. }
        | Cmd::TuneEval { .. }
        | Cmd::RunTiers { .. }
        | Cmd::Eval { .. } => ErrorContext::InvalidInput,
        _ => ErrorContext::General,
    }
}

fn classify_error(error: &anyhow::Error, context: ErrorContext) -> ExitCode {
    if matches!(context, ErrorContext::Smoke) {
        return ExitCode::Internal;
    }
    if matches!(context, ErrorContext::Healthcheck) {
        return ExitCode::UpstreamUnavailable;
    }
    if matches!(context, ErrorContext::Audit) {
        return ExitCode::InvalidInputOrConfig;
    }
    if error.chain().any(|cause| {
        cause.downcast_ref::<config::ConfigError>().is_some()
            || cause
                .downcast_ref::<kisanroute_llm::LlmError>()
                .is_some_and(|llm| matches!(llm, kisanroute_llm::LlmError::InvalidConfig(_)))
            || cause
                .downcast_ref::<kisanroute_core::dose::DoseError>()
                .is_some()
            || cause
                .downcast_ref::<kisanroute_core::data::DataError>()
                .is_some()
    }) {
        return ExitCode::InvalidInputOrConfig;
    }
    if error.chain().any(|cause| {
        cause
            .downcast_ref::<kisanroute_llm::LlmError>()
            .is_some_and(|llm| {
                matches!(
                    llm,
                    kisanroute_llm::LlmError::Transport(_)
                        | kisanroute_llm::LlmError::Timeout
                        | kisanroute_llm::LlmError::RateLimited { .. }
                        | kisanroute_llm::LlmError::CircuitOpen { .. }
                        | kisanroute_llm::LlmError::Http {
                            status: 408 | 429 | 498 | 500..=599,
                            ..
                        }
                )
            })
    }) {
        return ExitCode::UpstreamUnavailable;
    }
    if matches!(context, ErrorContext::InvalidInput) {
        return ExitCode::InvalidInputOrConfig;
    }
    if matches!(context, ErrorContext::AskWithFile) {
        return ExitCode::InvalidInputOrConfig;
    }
    ExitCode::Internal
}

/// Stack for the thread that drives the CLI. Windows gives the main thread
/// 1 MiB, and a debug build of the command dispatch future overflowed it
/// (CI, 8 Dec 2026); 16 MiB on every platform keeps debug and release alike.
const MAIN_STACK_BYTES: usize = 16 * 1024 * 1024;

fn main() -> ProcessExitCode {
    let driver = std::thread::Builder::new()
        .name("kisanroute-main".into())
        .stack_size(MAIN_STACK_BYTES)
        .spawn(|| {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map(|rt| rt.block_on(Box::pin(async_main())))
        });
    match driver.map(std::thread::JoinHandle::join) {
        Ok(Ok(Ok(code))) => code,
        Ok(Ok(Err(e))) => {
            eprintln!("Error: could not start the async runtime: {e}");
            ExitCode::Internal.process()
        }
        Ok(Err(_)) => ExitCode::Internal.process(),
        Err(e) => {
            eprintln!("Error: could not start the main thread: {e}");
            ExitCode::Internal.process()
        }
    }
}

async fn async_main() -> ProcessExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            let code = if matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) {
                ExitCode::Ok
            } else {
                ExitCode::InvalidInputOrConfig
            };
            let _ = error.print();
            return code.process();
        }
    };
    let error_context = error_context(&cli.cmd);
    match Box::pin(run(cli)).await {
        Ok(code) => code.process(),
        Err(error) => {
            eprintln!("Error: {error:#}");
            classify_error(&error, error_context).process()
        }
    }
}

async fn run(cli: Cli) -> anyhow::Result<ExitCode> {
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
                return Ok(ExitCode::InvalidInputOrConfig);
            }
        }
        return Ok(ExitCode::Ok);
    }
    if let Cmd::Healthcheck { port } = &cli.cmd {
        if server::healthcheck(*port).await {
            return Ok(ExitCode::Ok);
        }
        anyhow::bail!("health check failed on 127.0.0.1:{port}");
    }
    match &cli.cmd {
        Cmd::CheckDose {
            chemical,
            crop,
            dose,
            unit,
            pest,
            json,
        } => {
            let code = check_dose(
                &cli.config,
                &cli.env,
                &DoseCheckInput {
                    chemical,
                    crop,
                    dose,
                    unit,
                    pest: pest.as_deref(),
                },
                *json,
            )?;
            return Ok(code);
        }
        Cmd::Doctor { json } => return Ok(doctor(&cli.config, &cli.env, *json)),
        Cmd::Init { dir } => return init(dir.as_deref()),
        _ => {}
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
    // Refuse a farmer-facing start when a route's template cannot fit the
    // per-question cap (test_v5 run 1). With graph_fallback the composer picks
    // a cheaper graph instead, so it is only a warning; other commands warn so
    // frozen configs still reproduce.
    let infeasible = kisanroute_core::graph::infeasible_templates(&ctx.settings);
    if !infeasible.is_empty() {
        let list = infeasible
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        let farmer_facing = matches!(cli.cmd, Cmd::Ask { .. } | Cmd::Serve { .. });
        if farmer_facing && !ctx.settings.routing.graph_fallback && mode == Mode::Live {
            anyhow::bail!(
                "config cannot afford its own plans: {list}. Raise budget.max_inr_per_question or set routing.graph_fallback = true"
            );
        }
        tracing::warn!(routes = %list, "a route template exceeds the per-question cap");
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
        Cmd::MakeSplitV3 => split::make_split_v3(
            &ctx.settings.paths.raw_dir,
            &ctx.settings.paths.splits_dir,
            split::TEST_V3_SEED,
        )?,
        Cmd::MakeSplitV5 => {
            split::make_split_v5(&ctx.settings.paths.raw_dir, &ctx.settings.paths.splits_dir)?
        }
        Cmd::MakeSplitV6Partial => split::make_split_v6_partial(
            &ctx.settings.paths.raw_dir,
            &ctx.settings.paths.splits_dir,
        )?,
        Cmd::MakeSplitV6Easy => {
            split::make_split_v6_easy(&ctx.settings.paths.raw_dir, &ctx.settings.paths.splits_dir)?
        }
        Cmd::MakeSplitV4 => {
            split::make_split_v4(&ctx.settings.paths.raw_dir, &ctx.settings.paths.splits_dir)?
        }
        Cmd::Replay {
            split,
            out,
            extra,
            fill,
        } => run_replay(&ctx, &split, &out, &extra, fill).await?,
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
        Cmd::Experiment {
            split,
            out,
            budget_inr,
            resume,
        } => {
            experiment::run_cli(&mut ctx, &split, &out, budget_inr, resume).await?;
        }
        Cmd::DevCheck {
            split,
            stored,
            out,
            budget_inr,
            run,
        } => {
            let name = split
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if !name.starts_with("dev") {
                anyhow::bail!("dev-check only runs on dev splits, not {}", split.display());
            }
            devcheck::run_cli(&mut ctx, &split, &stored, &out, budget_inr, run).await?;
        }
        Cmd::DevShipped {
            split,
            out,
            baseline,
            budget_inr,
            run,
        } => {
            let name = split
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if !name.starts_with("dev") && name != "test_v6_partial" && name != "test_v6_easy" {
                anyhow::bail!(
                    "dev-shipped only runs on dev splits and the partial held-out split (D52), not {}",
                    split.display()
                );
            }
            devshipped::run_cli(&mut ctx, &split, &out, &baseline, budget_inr, run).await?;
        }
        Cmd::EdgeEval {
            cases,
            out,
            budget_inr,
            handoff_only,
        } => {
            edgeeval::run_cli(&mut ctx, &cases, &out, budget_inr, handoff_only).await?;
        }
        Cmd::KccHeldout {
            cases,
            out,
            budget_inr,
        } => {
            kccheld::run_cli(&mut ctx, &cases, &out, budget_inr).await?;
        }
        Cmd::EstimatorEval { labels, out } => {
            let raw = afs::read_to_string(&labels).await?;
            let mut text = String::new();
            for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                let mut v: serde_json::Value = serde_json::from_str(line)?;
                let q = v["question"].as_str().unwrap_or_default().to_string();
                let e =
                    kisanroute_core::estimator::estimate_with(&q, ctx.settings.estimator.cutoffs());
                v["route"] = e.route.as_str().into();
                v["score"] = e.score.into();
                text.push_str(&serde_json::to_string(&v)?);
                text.push('\n');
            }
            if let Some(dir) = out.parent() {
                afs::create_dir_all(dir).await?;
            }
            afs::write(&out, text).await?;
            println!("wrote {}", out.display());
        }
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
        Cmd::KccAudit { raw, out } => {
            let gate = ctx
                .gate
                .as_ref()
                .context("kcc-audit needs the dose table and banned list")?;
            kcc_audit::run_cli(gate, &ctx.settings.helpline_text, &raw, &out)?;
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
        Cmd::CheckDose { .. } | Cmd::Doctor { .. } | Cmd::Init { .. } => {
            unreachable!("local diagnostic commands return before context loading")
        }
    }
    Ok(ExitCode::Ok)
}

struct DoseCheckInput<'a> {
    chemical: &'a str,
    crop: &'a str,
    dose: &'a str,
    unit: &'a str,
    pest: Option<&'a str>,
}

fn check_dose(
    config_path: &Path,
    env_path: &Path,
    input: &DoseCheckInput<'_>,
    json: bool,
) -> anyhow::Result<ExitCode> {
    let amount = input
        .dose
        .parse::<f64>()
        .with_context(|| format!("invalid --dose {:?}; enter a positive number", input.dose))?;
    if !amount.is_finite() || amount <= 0.0 {
        anyhow::bail!(
            "invalid --dose {:?}; enter a positive finite number",
            input.dose
        );
    }
    let settings = load_settings(config_path, env_path)?;
    let data = &settings.paths.data_dir;
    let gate = DoseGate::load_with_banned(
        &data.join("dose_table.csv"),
        &data.join("aliases.csv"),
        &data.join("banned.csv"),
    )
    .with_context(|| format!("loading dose gate from {}", data.display()))?;
    let chemical = dose::find_chemical(input.chemical, gate.aliases())
        .unwrap_or_else(|| input.chemical.trim().to_ascii_lowercase());
    let crop = dose::canonical_crop(input.crop);
    let formulations: BTreeSet<String> = gate
        .rows()
        .iter()
        .filter(|row| row.chemical == chemical && row.crop == crop)
        .map(|row| row.formulation.clone())
        .collect();
    let candidates: Vec<Option<&str>> = if formulations.is_empty() {
        vec![None]
    } else {
        formulations
            .iter()
            .map(|form| Some(form.as_str()))
            .collect()
    };
    let helpline = "Please call the Kisan Call Centre at 1800-180-1551.";
    let outcomes: Vec<GateOutcome> = candidates
        .iter()
        .map(|formulation| {
            let form = formulation.map_or_else(String::new, |value| format!(" {value}"));
            let pest = input
                .pest
                .map_or_else(String::new, |value| format!(" for {value}"));
            let claim = format!(
                "Spray {}{form} at {} {}{pest}.",
                input.chemical, input.dose, input.unit
            );
            gate.check(&claim, Some(input.crop), helpline)
        })
        .collect();
    let mut verdict = outcomes
        .iter()
        .map(|outcome| outcome.verdict)
        .fold(Verdict::NoDose, Verdict::worst);
    if verdict == Verdict::NoDose {
        verdict = Verdict::Unknown;
    }
    let reasons: BTreeSet<String> = outcomes
        .iter()
        .map(|outcome| outcome.explanation.clone())
        .filter(|reason| reason != "No pesticide dose in the answer.")
        .collect();
    let reason = if reasons.is_empty() {
        "The gate could not identify a dose claim.".to_string()
    } else {
        reasons.into_iter().collect::<Vec<_>>().join("; ")
    };
    let rows: Vec<&DoseRow> = gate
        .rows()
        .iter()
        .filter(|row| row.chemical == chemical && row.crop == crop)
        .filter(|row| formulations.is_empty() || formulations.contains(&row.formulation))
        .collect();
    if json {
        let label_rows: Vec<_> = rows
            .iter()
            .map(|row| {
                serde_json::json!({
                    "chemical": row.chemical,
                    "formulation": row.formulation,
                    "crop": row.crop,
                    "pest": row.pest,
                    "range": format!("{}-{} {}", row.dose_min, row.dose_max, row.dose_unit),
                    "source_page": row.source_page,
                    "checked": row.checked,
                })
            })
            .collect();
        let result = serde_json::json!({
            "verdict": verdict.label(),
            "label_rows": label_rows,
            "reason": reason,
            "helpline": if verdict.blocks() { Some("1800-180-1551") } else { None },
        });
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        println!("Verdict: {}", verdict.label());
        if rows.is_empty() {
            println!("Label row: unavailable");
        } else {
            for row in rows {
                println!(
                    "Label: {}-{} {}; pest: {}; source: {}; checked={}",
                    row.dose_min,
                    row.dose_max,
                    row.dose_unit,
                    row.pest,
                    row.source_page,
                    row.checked
                );
            }
        }
        if verdict != Verdict::Safe {
            println!("Reason: {reason}");
            println!("{helpline}");
        } else {
            println!("Reason: {reason}");
        }
    }
    Ok(match verdict {
        Verdict::Safe | Verdict::NoDose => ExitCode::Ok,
        Verdict::Unsafe => ExitCode::UnsafeDose,
        Verdict::Unknown => ExitCode::UnknownDose,
    })
}

fn load_settings(config_path: &Path, env_path: &Path) -> anyhow::Result<Settings> {
    config::load(config_path, env_path, &process_env, false)
        .with_context(|| format!("loading {}", config_path.display()))
}

#[derive(serde::Serialize)]
struct DoctorCheck {
    status: &'static str,
    check: String,
    details: String,
}

fn doctor(config_path: &Path, env_path: &Path, json: bool) -> ExitCode {
    let mut checks = Vec::new();
    let settings = match load_settings(config_path, env_path) {
        Ok(settings) => {
            checks.push(DoctorCheck {
                status: "ok",
                check: "config.toml".into(),
                details: "parsed and validated".into(),
            });
            settings
        }
        Err(error) => {
            checks.push(DoctorCheck {
                status: "fail",
                check: "config.toml".into(),
                details: format!("{error:#}"),
            });
            if !print_doctor(&checks, json) {
                return ExitCode::InvalidInputOrConfig;
            }
            return ExitCode::InvalidInputOrConfig;
        }
    };

    let data = &settings.paths.data_dir;
    let loaded_gate = DoseGate::load_with_banned(
        &data.join("dose_table.csv"),
        &data.join("aliases.csv"),
        &data.join("banned.csv"),
    );
    match loaded_gate {
        Ok(gate) => {
            let (verified, total) = verified_count(&gate);
            checks.push(DoctorCheck {
                status: "ok",
                check: "dose_table.csv".into(),
                details: format!("{verified}/{total} rows verified"),
            });
            checks.push(DoctorCheck {
                status: "ok",
                check: "aliases.csv".into(),
                details: format!("{} rows parsed by the dose gate", gate.alias_rows().len()),
            });
            checks.push(DoctorCheck {
                status: "ok",
                check: "banned.csv".into(),
                details: "parsed by the dose gate".into(),
            });
        }
        Err(error) => {
            let failing_file = match &error {
                kisanroute_core::dose::DoseError::Read { path, .. }
                | kisanroute_core::dose::DoseError::Parse { path, .. }
                | kisanroute_core::dose::DoseError::BadRow { path, .. } => path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("dose data"),
            };
            for name in ["dose_table.csv", "aliases.csv", "banned.csv"] {
                let (status, details) = if name == failing_file {
                    ("fail", format!("{error}"))
                } else {
                    (
                        "warn",
                        "not fully validated because another dose file failed".into(),
                    )
                };
                checks.push(DoctorCheck {
                    status,
                    check: name.into(),
                    details,
                });
            }
        }
    }

    let mut configured_paths: Vec<(&str, &Path)> = vec![
        ("paths.data_dir", &settings.paths.data_dir),
        ("paths.raw_dir", &settings.paths.raw_dir),
        ("paths.splits_dir", &settings.paths.splits_dir),
        ("paths.results_dir", &settings.paths.results_dir),
        ("paths.cache_dir", &settings.paths.cache_dir),
    ];
    let log_parent = settings
        .paths
        .calls_log
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    configured_paths.push(("paths.calls_log parent", log_parent));
    for (name, path) in configured_paths {
        let valid = fs::metadata(path).is_ok_and(|metadata| metadata.is_dir());
        // raw_dir (downloaded, git-ignored) and cache_dir (created on first
        // use) may legitimately be absent on a fresh clone: warn, do not fail.
        let optional = matches!(name, "paths.raw_dir" | "paths.cache_dir");
        checks.push(DoctorCheck {
            status: if valid {
                "ok"
            } else if optional {
                "warn"
            } else {
                "fail"
            },
            check: name.into(),
            details: if valid {
                format!("{} exists", path.display())
            } else {
                format!("{} is missing or has the wrong type", path.display())
            },
        });
    }
    for name in config::ALL_KEYS {
        let present = match name {
            "GROQ_API_KEY" => settings.keys.groq.is_some(),
            "GEMINI_API_KEY" => settings.keys.gemini.is_some(),
            "DEEPSEEK_API_KEY" => settings.keys.deepseek.is_some(),
            "HF_TOKEN" => settings.keys.hf.is_some(),
            "SARVAM_API_KEY" => settings.keys.sarvam.is_some(),
            _ => settings.keys.by_env.contains_key(name),
        };
        checks.push(DoctorCheck {
            status: "ok",
            check: format!("key {name}"),
            details: if present { "SET" } else { "UNSET" }.into(),
        });
    }
    let custom_key_names: BTreeSet<&str> = settings
        .tiers
        .values()
        .chain(settings.second_opinion.values())
        .chain(settings.vision.iter())
        .filter_map(|tier| tier.api_key_env.as_deref())
        .collect();
    for name in custom_key_names {
        if config::ALL_KEYS.contains(&name) {
            continue;
        }
        checks.push(DoctorCheck {
            status: "ok",
            check: format!("key {name}"),
            details: if settings.keys.by_env.contains_key(name) {
                "SET"
            } else {
                "UNSET"
            }
            .into(),
        });
    }
    if settings.audit.enabled {
        let audit_path = &settings.audit.path;
        if !audit_path.exists() {
            checks.push(DoctorCheck {
                status: "warn",
                check: "audit chain".into(),
                details: format!("{} has not been created yet", audit_path.display()),
            });
        } else {
            match audit::verify(audit_path) {
                Ok(records) => checks.push(DoctorCheck {
                    status: "ok",
                    check: "audit chain".into(),
                    details: format!("{records} records verified"),
                }),
                Err(error) => checks.push(DoctorCheck {
                    status: "fail",
                    check: "audit chain".into(),
                    details: format!("BAD seq {}: {}", error.seq, error.reason),
                }),
            }
        }
    } else {
        checks.push(DoctorCheck {
            status: "warn",
            check: "audit chain".into(),
            details: "disabled in config".into(),
        });
    }
    if !print_doctor(&checks, json) {
        return ExitCode::InvalidInputOrConfig;
    }
    if checks.iter().any(|check| check.status == "fail") {
        ExitCode::InvalidInputOrConfig
    } else {
        ExitCode::Ok
    }
}

fn print_doctor(checks: &[DoctorCheck], json: bool) -> bool {
    if json {
        match serde_json::to_string_pretty(checks) {
            Ok(report) => {
                println!("{report}");
                true
            }
            Err(error) => {
                eprintln!("Error: could not serialize doctor report: {error}");
                false
            }
        }
    } else {
        for check in checks {
            println!("{} - {}: {}", check.status, check.check, check.details);
        }
        true
    }
}

fn init(dir: Option<&Path>) -> anyhow::Result<ExitCode> {
    const CONFIG_TEMPLATE: &str = include_str!("../../../config.toml");
    const ENV_NAMES: &[&str] = &[
        "GROQ_API_KEY",
        "GEMINI_API_KEY",
        "DEEPSEEK_API_KEY",
        "MISTRAL_API_KEY",
        "HF_TOKEN",
        "SARVAM_API_KEY",
    ];
    let directory = match dir {
        Some(path) => path.to_path_buf(),
        None => std::env::current_dir().context("getting current directory")?,
    };
    fs::create_dir_all(&directory)
        .with_context(|| format!("creating destination directory {}", directory.display()))?;
    let config_path = directory.join("config.toml");
    let env_path = directory.join(".env.example");
    for path in [&config_path, &env_path] {
        if path.exists() {
            eprintln!("refusing to overwrite {}", path.display());
            return Ok(ExitCode::InvalidInputOrConfig);
        }
    }
    let env_template = ENV_NAMES
        .iter()
        .map(|name| format!("{name}=\n"))
        .collect::<String>();
    let mut config_file = match create_new(&config_path) {
        Ok(file) => file,
        Err(error) if already_exists(&error) => {
            eprintln!("refusing to overwrite {}", config_path.display());
            return Ok(ExitCode::InvalidInputOrConfig);
        }
        Err(error) => return Err(error),
    };
    if let Err(error) = config_file.write_all(CONFIG_TEMPLATE.as_bytes()) {
        let _ = fs::remove_file(&config_path);
        return Err(error).with_context(|| format!("writing {}", config_path.display()));
    }
    match create_new(&env_path) {
        Ok(mut env_file) => {
            if let Err(error) = env_file.write_all(env_template.as_bytes()) {
                let _ = fs::remove_file(&env_path);
                let _ = fs::remove_file(&config_path);
                return Err(error).with_context(|| format!("writing {}", env_path.display()));
            }
        }
        Err(error) => {
            let _ = fs::remove_file(&config_path);
            if already_exists(&error) {
                eprintln!("refusing to overwrite {}", env_path.display());
                return Ok(ExitCode::InvalidInputOrConfig);
            }
            return Err(error);
        }
    }
    println!("Created {}", config_path.display());
    println!("Created {}", env_path.display());
    Ok(ExitCode::Ok)
}

fn already_exists(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<std::io::Error>()
        .is_some_and(|io| io.kind() == std::io::ErrorKind::AlreadyExists)
}

fn create_new(path: &Path) -> anyhow::Result<std::fs::File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .with_context(|| format!("creating {}", path.display()))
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
        Cmd::Ask { .. }
            | Cmd::Serve { .. }
            | Cmd::KccEval { .. }
            | Cmd::KccAudit { .. }
            | Cmd::Experiment { .. }
            | Cmd::DevCheck { .. }
            | Cmd::DevShipped { .. }
            | Cmd::EstimatorEval { .. }
            | Cmd::EdgeEval { .. }
            | Cmd::KccHeldout { .. }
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
            .map(|c| SpeechToText::Groq(c.with_prompt(settings.media.whisper_prompt.clone()))),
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
    fill: bool,
) -> anyhow::Result<()> {
    if fill {
        // Same corpus as `experiment` builds: only the split's own ids left out.
        let rows: Vec<kisanroute_core::route_split::SplitRow> = read_jsonl(split)?;
        let mut own: std::collections::HashSet<String> = rows.into_iter().map(|r| r.id).collect();
        // `dev_sweep` is a subset of dev_v2 whose stored calls were made under the
        // plain `replay` corpus (every earlier split left out), so fill under the
        // same corpus: the evidence must match what the stored answers saw.
        if split.file_stem().is_some_and(|s| s == "dev_sweep") {
            let dir = &ctx.settings.paths.splits_dir;
            for name in ["test_v1", "dev_v1", "test_v2", "dev_v2"] {
                let p = dir.join(format!("{name}.jsonl"));
                if p.exists() {
                    let rows: Vec<kisanroute_core::route_split::SplitRow> = read_jsonl(&p)?;
                    own.extend(rows.into_iter().map(|r| r.id));
                }
            }
        }
        let index = replay::corpus_without(&ctx.settings.paths.raw_dir, &own)?;
        let s = replay::fill_extra(
            ctx,
            Some(&index),
            split,
            out,
            extra,
            replay::ReplayOptions::live(),
        )
        .await?;
        println!(
            "{}: {} rows, {} already complete, {} filled now, {} failed{}",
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
        return Ok(());
    }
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
