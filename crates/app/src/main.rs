//! KisanRoute command line.
//!
//! - `ask "<question>" [--offline | --ollama] [--json]`: run the routed
//!   pipeline (estimate → plan → execute → confidence → escalate/stop) on one
//!   question and print the route, every step, latency and cost.
//! - `demo [--offline | --ollama] [--baseline T3]`: three questions (easy,
//!   moderate, high-risk) through the router and through a fixed one-model
//!   pipeline, then a comparison table.
//!
//! Logs go to stderr (`RUST_LOG=kisanroute=debug`); stdout holds the report.
//! Keys are read from the environment or `.env` and are never printed.

mod backend;
mod demo;
mod executor;
mod report;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::Context;
use clap::{Parser, Subcommand};
use kisanroute_core::bm25::Bm25Index;
use kisanroute_core::config::{self, process_env};
use kisanroute_core::cost::CallLog;
use kisanroute_core::data::{Doc, KccRow, clean_kcc_rows, read_jsonl};
use kisanroute_core::dose::DoseGate;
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
    /// Path to the .env file with GROQ_API_KEY.
    #[arg(long, global = true, default_value = ".env")]
    env: PathBuf,
    /// Use canned mock answers: no key, no network.
    #[arg(long, global = true, conflicts_with = "ollama")]
    offline: bool,
    /// Skip Groq and use the local Ollama server only.
    #[arg(long, global = true)]
    ollama: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Route one question and print the trace.
    Ask {
        /// The farmer's question.
        question: String,
        /// Print the full trace as JSON instead of the table.
        #[arg(long)]
        json: bool,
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
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("kisanroute=info")),
        )
        .with_writer(std::io::stderr)
        .init();

    let cli = Cli::parse();
    let mode = if cli.offline {
        Mode::Offline
    } else if cli.ollama {
        Mode::OllamaOnly
    } else {
        Mode::Live
    };
    let ctx = build_ctx(&cli.config, &cli.env, mode)?;
    eprintln!("providers: {}", ctx.backend.describe());

    match cli.cmd {
        Cmd::Ask { question, json } => {
            let trace = executor::run(&ctx, &question).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&trace)?);
            } else {
                print!("{}", report::trace_text(&trace, &ctx.settings));
            }
        }
        Cmd::Demo { baseline, out } => {
            demo::run_demo(&ctx, &baseline, out.as_deref()).await?;
        }
    }
    Ok(())
}

/// Load settings, the model backend, the dose gate and the retrieval corpus.
fn build_ctx(config_path: &Path, env_path: &Path, mode: Mode) -> anyhow::Result<Ctx> {
    // Keys are checked here, not in config::load, because only GROQ_API_KEY
    // is needed for `ask`, and not at all offline or with Ollama.
    let settings = config::load(config_path, env_path, &process_env, false)
        .with_context(|| format!("loading {}", config_path.display()))?;
    let backend = Backend::new(mode, true, &settings, &env_or_dotenv(env_path))?;

    let data = &settings.paths.data_dir;
    let gate = match DoseGate::load(&data.join("dose_table.csv"), &data.join("aliases.csv")) {
        Ok(g) => Some(g),
        Err(e) => {
            tracing::warn!(error = %e, "dose gate table not loaded; doses will be withheld");
            None
        }
    };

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
    Ok(Ctx {
        settings,
        backend,
        gate,
        index,
        corpus,
        run_id,
        log,
    })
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
