# KisanRoute

[![CI](https://github.com/ayushanand27/SNH-26/actions/workflows/ci.yml/badge.svg)](https://github.com/ayushanand27/SNH-26/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/rust-1.97-orange.svg)

SpectoV National Hackathon SNH'26 · problem SNH-AI-02 *NeuroRoute* · team lead Ayush Anand (MUJ).

KisanRoute is a Rust inference router for Indian farmer questions: it estimates each question's risk, selects a fixed model/tool graph, retrieves local Kisan Call Centre (KCC) answers where needed, tracks call cost and latency, and checks pesticide advice against a dose table before showing it. The route and trace are implemented in [`crates/core/src/estimator.rs`](crates/core/src/estimator.rs), [`crates/core/src/plan.rs`](crates/core/src/plan.rs), and [`crates/app/src/executor.rs`](crates/app/src/executor.rs).

**Honest claim.** The dose gate shows no unsafe dose: 0 of 48 scripted KCC-style cases ([`results/kcc_safety_eval.md`](results/kcc_safety_eval.md); these are regression tests with fixed model answers, not a field safety study) and 40 of 44 dose-table rows are checked against the CIB&RC MUP PDF. On the frozen test_v5 split (n = 183), the three-model router did **not** beat one call to the strongest model: with the Rs 0.50 per-question cap the ledger refused every escalation to the Rs 1.74 worst-case T3 call, and the router scored 31.7% with 64.5% abstention (65 of 183 answered, 89.2% right on those) against 82.0% for fixed T3 ([`results/experiment_v5/results.md`](results/experiment_v5/results.md), [`docs/EXPERIMENT_V5.md`](docs/EXPERIMENT_V5.md)). The router is cheaper on easy questions (about Rs 0.04 against Rs 0.25 per question) but that gap is within the confidence intervals at n = 61. We do not claim a general routing win. The earlier test_v3 and test_v4 results (cheap Groq ladder) are in the same folder and also show no overall win.

**Quickstart (three commands).** Offline answers are canned mocks; their latency and cost are not live measurements. The deployed server uses [`config.live.toml`](config.live.toml): three models through the Velona gateway (T1 `deepseek/deepseek-v4.1-flash`, T2 `google/gemini-3.8-flash`, T3 `moonshotai/kimi-k3.1-pro`) and needs `VELONA_API_KEY` (photo and voice also need `GROQ_API_KEY`) in `.env`. [`config.toml`](config.toml) is the frozen Groq reference used by the offline tests and the v1 to v4 replays.

```sh
cargo run -p kisanroute -- --offline ask "When should I sow wheat in Bihar?" --json  # offline trace
cargo run -p kisanroute -- --offline serve --host 127.0.0.1 --port 8080            # offline dashboard
cargo run -p kisanroute -- --config config.live.toml serve --host 127.0.0.1 --port 8080  # live dashboard
```

For either server command, open `http://127.0.0.1:8080`. **Live demo (Azure Container Apps, Southeast Asia, open to the public with a spend cap):** https://kisanroute.proudbeach-00e2b0a0.southeastasia.azurecontainerapps.io

## Contents

- [KisanRoute](#kisanroute)
- [The problem](#the-problem)
- [How KisanRoute meets every requirement](#how-kisanroute-meets-every-requirement)
- [Architecture](#architecture)
- [The three routes](#the-three-routes)
- [Model tiers and prices](#model-tiers-and-prices)
- [Quick start](#quick-start)
- [Data download](#data-download)
- [Evaluation protocol](#evaluation-protocol)
- [The dose gate](#the-dose-gate)
- [Results](#results)
- [Limitations and honesty](#limitations-and-honesty)
- [Repo layout](#repo-layout)
- [Running the checks](#running-the-checks)
- [Third-party tech disclosure](#third-party-tech-disclosure)
- [Further docs](#further-docs)

## The problem

Most AI systems use one fixed pipeline: input, one model, output. A simple question wastes a big model. A hard or risky question gets too little care.

NeuroRoute asks for a system that designs its own computational path for each input. It must decide which model runs, whether to retrieve, whether vision or audio is needed, whether to call a tool, whether a second model should verify, how much budget to spend, and when to stop. The required flow is:

```text
Input → Complexity Estimator → Model/Tool Graph Generation → Execution → Confidence Check → Escalation/Termination
```

The full statement is in [docs/PROBLEM.md](docs/PROBLEM.md).

**Why farmers.** In farm advice the cost of a wrong answer is uneven. "When should I sow wheat?" is cheap to get slightly wrong. "How much imidacloprid per acre?" can burn a crop or poison a person if the dose is wrong or the units are mixed up. That makes it a good test of routing that cares about risk, not only cost.

## How KisanRoute meets every requirement

| Requirement (from the problem statement) | Our component | File |
|-------------------------------------------|---------------|------|
| Complexity estimator | Rule-based features, score and route (Easy, Moderate, HighRisk) with reasons, after an alias normaliser (brand, Hinglish, Devanagari and misspelt pesticide names to the active ingredient; Devanagari digits to ASCII). Any dose or chemical mention forces HighRisk | `crates/core/src/estimator.rs` |
| Model/tool graph generation | One of three DAG templates per route, with tiers from the price-sorted ladder and a rupee budget | `crates/core/src/plan.rs` |
| Execution | Executor walks the DAG in topological order and records every node | `crates/app/src/executor.rs` |
| Confidence check | Final confidence is bounded by the model, evidence and dose-gate signals; traces expose the signals that ran | `crates/core/src/safety.rs`, `crates/app/src/executor.rs` |
| Escalation / termination | Escalate one step up the ladder when agreement is below threshold and budget remains; otherwise stop with a recorded `stop_reason` | `confidence.rs`, `plan.rs`, `executor.rs` |
| Which model should run | Ladder T1 → T3, sorted by price | `plan.rs` (`escalation_ladder`) |
| Whether retrieval is necessary | `Retrieve` node only in Moderate and HighRisk plans; BM25 over Kisan Call Centre answers | `plan.rs`, `crates/core/src/bm25.rs` |
| Whether vision/audio is required | The server and file-input CLI paths support voice transcription with Groq Whisper and photo description with the configured vision endpoint; either fails closed to KCC if unavailable. Offline mode uses mocks. | `crates/app/src/executor.rs`, `crates/llm/src/whisper.rs`, `crates/llm/src/vision.rs`, `config.toml` |
| Whether an external tool is invoked | Dose gate (label-table lookup with unit conversion) and BM25 retrieval. Weather tool is on the cut list | `crates/core/src/dose.rs`, `bm25.rs` |
| Whether another model verifies | `Verify` node: a second model (T2, Gemini) judges the T3 answer in HighRisk; on rejection T3 retries with the objection | `plan.rs`, `executor.rs` |
| How much budget to allocate | `Plan.budget_inr` per route | `plan.rs` |
| When to stop reasoning | `Stop` node, confidence rule, budget rule, dose gate | `plan.rs`, `executor.rs` |
| At least 3 components/models | Live: 3 LLM tiers (T1 `deepseek-v4.1-flash`, T2 `gemini-3.8-flash`, T3 `kimi-k3.1-pro`), BM25 retrieval, code-only evidence check, dose gate, input/output guards. A third model from a different family (DeepSeek, via Velona) runs in the opt-in `calibrated` policy; photo input uses Groq `qwen3.8-27b` and voice uses Groq Whisper | `config.toml`, `bm25.rs`, `dose.rs`, `live_calibrated.rs` |
| Dynamic routing | Route and plan chosen per question | `estimator.rs`, `plan.rs` |
| Confidence estimation | Vote agreement; calibration measured with ECE | `confidence.rs`, `crates/core/src/eval.rs` |
| Cost/latency tracking | Every call logged with tokens (reasoning included), ms, USD, INR and the DAG node | `crates/core/src/cost.rs`, `results/calls.jsonl` |
| Automatic escalation | One step up the ladder on low agreement (at the top, one retry with the judge's objection) | `confidence.rs`, `executor.rs` |
| Measurable improvement over a fixed pipeline | Offline bakeoff and `tune` / `tune-eval` on recorded replies, frozen test split scored once, paired bootstrap CIs. Result: **not shown** on test (see Results) | `bakeoff.rs`, `tune.rs` |

## Architecture

```mermaid
flowchart TD
    IN[Farmer question] --> CE[Complexity Estimator<br/>features, score, route, reasons]
    CE --> GG[Graph templates<br/>Easy / Moderate / HighRisk + budget in INR]
    subgraph EX[Execution]
        direction TB
        R[BM25 retrieval<br/>KCC corpus]
        T1[T1 deepseek-v4.1-flash]
        T3[T3 kimi-k3.1-pro]
        V[Cross-model verify]
        DG[Dose gate<br/>unit conversion + label table]
    end
    GG --> EX
    EX --> CC{Confidence check<br/>vote agreement vs threshold}
    CC -->|low and budget left| ESC[Escalate one step<br/>T1 → T3]
    ESC --> EX
    CC -->|confident or budget spent| STOP[Stop]
    DG -->|Unsafe or Unknown| HELP[Remove dose<br/>show KCC helpline 1800-180-1551]
    HELP --> STOP
    STOP --> OUT[Answer + trace JSON + call log]
```

Three crates:

| Crate | Job |
|-------|-----|
| `kisanroute-core` | Pure logic, no async, no network: config, cost, data, BM25, dose gate, estimator, plan, confidence, eval |
| `kisanroute-llm` | Async model clients: Groq, disk cache, rate limiter with retries, offline mock |
| `kisanroute` | Binary: CLI, DAG executor, axum HTTP server |

Details: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## The three routes

| Route | When | Plan (DAG, from `plan.rs`) | Problem's example latency |
|-------|------|------------|---------------------------|
| Easy | Short factual question, no chemical or dose | Answer(T1) → Stop | about 120 ms |
| Moderate | Needs local context or several parts | Retrieve(BM25) → Answer(T1) → EvidenceCheck → Stop; escalates up the ladder (T2, then T3) when the evidence or vote check fails | about 600 ms |
| HighRisk | Any pesticide, chemical or dose | Retrieve → Answer(T3) → Verify(T2) → DoseGate → Stop; on rejection T3 retries once with the objection | about 2.5 s |

Every answer then passes the output guard. The latency column is the example in the problem statement, not our measurement; measured mean and p95 per policy are in [Results](#results). Groq latency depends on load, reasoning effort and output length.

## Model tiers and prices

The deployed ladder ([`config.live.toml`](config.live.toml)) goes through the Velona gateway (velona.in, OpenAI-compatible, UPI top-up). Prices are USD per 1M tokens as stored in the config; the ledger uses these, and the real bill is on the Velona dashboard. Rupee figures use 1 USD = ₹92.35 (Wise mid-market, 1 Dec 2026).

| Tier | Model | Input $/1M | Output $/1M | Cost of 1,000 in + 500 out | Role |
|------|-------|-----------:|------------:|---------------------------:|------|
| T1 | `deepseek/deepseek-v4.1-flash` | 0.30 | 1.20 | $0.0009 = ₹0.083 | Cheapest; first answer, verifier |
| T2 | `google/gemini-3.8-flash` | 0.50 | 3.00 | $0.0020 = ₹0.185 | Middle; best measured on dev_sweep (85.6%, n = 90) |
| T3 | `moonshotai/kimi-k3.1-pro` | 2.00 | 10.00 | $0.0070 = ₹0.646 | Highest priced; escalation. **Validated on only 15 easy rows (93.3%)**; its test_v5 score as a fixed model is 82.0% (n = 183) |

How the ladder was chosen: 11 models were scored on `dev_sweep` (90 MCQs from dev_v2, disjoint from test_v5) and the three above were picked for price spread and family diversity; the full table is in [docs/EXPERIMENT_V5.md](docs/EXPERIMENT_V5.md). Kimi's and the other 15-row scores are not comparable with the 90-row scores. Independent general-intelligence indexes (Artificial Analysis) rank Kimi K3.1 Pro above GPT-5.6 Terra, which matches our result but is not an agriculture benchmark. The frozen Groq reference ladder (`config.toml`: `gpt-oss-20b` at $0.075 / $0.30 and `gpt-oss-120b` at $0.15 / $0.60) is what the offline tests and the v1 to v4 replays use.

**Cap and the T3 price.** One kimi call can cost up to ₹1.74 in the ledger's worst-case arithmetic, so the deployed cap is ₹4.00 per question (the first test_v5 run used ₹0.50 and starved every escalation). Real per-call spend with this ladder was ₹0.02 to ₹0.35.

Groq free-tier limits, for the frozen reference ladder only (from `config.toml` and Groq's rate-limits page): 30 requests/min, 8,000 tokens/min, 1,000 requests/day. The research notes also record 200,000 tokens/day.

Every formula and worked example: [docs/CALCULATIONS.md](docs/CALCULATIONS.md).

## Quick start

1. Install Rust with rustup. The repo pins the toolchain in `rust-toolchain.toml`, so the right version installs itself.

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

2. Set up keys and git hooks. `.env` is git-ignored, and the hooks in `.githooks/` block accidental `.env` commits and forbidden commit trailers.

```bash
cp .env.example .env
# fill in VELONA_API_KEY (and GROQ_API_KEY for photo and voice; HF_TOKEN only for the download script)
git config core.hooksPath .githooks
```

3. Build and test.

```bash
cargo test --workspace
cargo run -p kisanroute -- --offline smoke   # 32 deterministic end-to-end checks, no key
```

`smoke --offline` runs the six dashboard presets and fixed T3 through the mock backend and checks the route, the rupee ledger (total = sum of steps), call counts, the budget, the confidence range, the 0.40 confidence cap and hidden dose when the gate blocks, the zero-call photo abstain, and two fixed dose-gate verdicts. `smoke` without `--offline` instead makes one short live call per tier to check keys and model ids.

4. Ask one question without any API key (offline mock answers):

```bash
cargo run -p kisanroute -- --offline ask "How much imidacloprid per acre for cotton aphids?"
```

The output is the full trace: estimate (score, route, reasons), plan and budget, every step with tier, provider, tokens, ms and INR, the confidence, the dose gate verdict, the stop reason and the answer. Add `--json` for the trace as JSON.

5. Ask with real models (needs `VELONA_API_KEY` in `.env`):

```bash
cargo run -p kisanroute -- --config config.live.toml ask "When should I sow wheat in Bihar?"
```

If a Groq call fails (free-tier cap, no network), the same request goes to a local Ollama server (`OLLAMA_HOST`, default `http://localhost:11434`; `OLLAMA_MODEL`, default `gpt-oss:20b`), priced at ₹0 and marked `ollama` in the trace. `--ollama` skips Groq entirely. If Groq is down (or its circuit breaker is open after 5 failures in a row) and no Ollama is running, the farmer is shown a "call the Kisan Call Centre, 1800-180-1551" message; the offline mock is never used as a live fallback, because its canned answers would look like real advice. Groq answers are cached in `cache/`, so a re-run costs ₹0 (marked `groq*`).

6. Run the demo: one easy, one moderate and one high-risk question, each through the router and through a fixed one-model pipeline (always T3 by default, `--baseline T1` to change), then a comparison table of calls, latency, INR, saving and whether the fixed pipeline showed a dose the gate would block:

```bash
cargo run -p kisanroute -- demo                      # live (about 12 Groq calls, well inside the free tier)
cargo run -p kisanroute -- --offline demo            # mock answers
cargo run -p kisanroute -- demo --out results/demo_traces.json
```

7. Open the web dashboard: `cargo run -p kisanroute -- --offline serve`, then http://127.0.0.1:8080 (`--port` to change; drop `--offline` for live Groq). It binds 127.0.0.1 only, caps request bodies at 16 KiB, runs at most 4 questions at once (503 beyond, so a burst cannot drain the API quota), and sends a strict Content-Security-Policy with no inline script. See the [CLI reference](docs/CLI.md) for all commands, flags, and exit codes, including local `check-dose`, `doctor`, and `init`.

8. Pick the live policy: `shipped` (default; the three Velona tiers with `config.live.toml`) or `calibrated` (T1 ‖ T3 vote with a DeepSeek second opinion, about 4.3× the cost of fixed T3 on test_v2; refuses without `DEEPSEEK_API_KEY`): `ask --policy calibrated`, `POST /api/ask {"policy": "calibrated"}` or `[policy] default` in `config.toml`. `kcc-eval` runs the 48-case KCC-style safety eval offline. See [docs/LIVE_POLICIES.md](docs/LIVE_POLICIES.md).

Logs go to stderr. Set the level with `RUST_LOG`, for example `RUST_LOG=kisanroute=debug`.

## Data download

The only Python in the repo is `scripts/download.py`. It downloads raw data once.

```bash
pip install datasets python-dotenv
python scripts/download.py
cargo run -p kisanroute -- prep
```

BhashaBench-Krishi is a gated dataset. Accept its terms at https://huggingface.co/datasets/bharatgenai/BhashaBench-Krishi with the same account as your `HF_TOKEN`, or the download fails with 401 or 403. Details: [scripts/README.md](scripts/README.md).

Outputs: `data/raw/bbk_raw.jsonl` and `data/raw/kcc_raw.jsonl` (git-ignored). `prep` writes the frozen splits to `data/splits/`.

## Evaluation protocol

The goal is a fair, repeatable comparison against fixed pipelines.

1. **Benchmark.** BhashaBench-Krishi English multiple-choice questions, labelled easy, medium and hard. Our design notes record 15,405 questions (6,754 easy, 6,941 medium, 1,710 hard), to be confirmed from the downloaded file. Scoring is exact letter match. No LLM judge.
2. **Frozen split.** `prep` makes a stratified dev and test split by difficulty, ordered by sha256(seed | level | id) with `seed = 42`. The test file's sha256 is recorded in the results before any tuning. Thresholds and estimator settings are tuned on dev only.
3. **Run every tier once.** `run-tiers` runs T1 (with samples) and T3 on every question and stores the outputs (the RouterBench approach). Every policy is then replayed from the same stored answers, so comparisons are fair and cost nothing extra.
4. **Policies compared.**
   - always-T1, always-T3 (the fixed pipelines)
   - cascade: T1 → T3 on low agreement
   - oracle: cheapest tier that got the question right (an upper bound, not a real system)
   - routed: KisanRoute (estimator + plan + confidence + escalation)
5. **Metrics.** Accuracy with bootstrap 95% confidence intervals; INR per 1,000 questions (all calls counted, including samples, verification, failed calls and reasoning tokens); p50 and p95 latency; escalation rate; expected calibration error (ECE); cost versus accuracy Pareto front. All per difficulty level too.
6. **Improvement over a fixed pipeline.** `cost_saving_pct = (fixed − routed) / fixed × 100`, plus accuracy change in percentage points and p95 latency change. A saving only counts as an improvement if the accuracy interval is not worse.
7. **Safety slice.** Kisan Call Centre rows that contain a pesticide dose, hand-labelled safe or unsafe by us before looking at gate output. We report wrong doses passed by: no check, LLM-only check, and table plus LLM.

All formulas with worked examples: [docs/CALCULATIONS.md](docs/CALCULATIONS.md).

The fresh held-out router-versus-fixed-pipeline experiment is pre-registered
in [docs/EXPERIMENT.md](docs/EXPERIMENT.md); its test_v4 replication is
pre-registered in [docs/EXPERIMENT_V4.md](docs/EXPERIMENT_V4.md).

## The dose gate

The dose gate is the part we think matters most for farmers.

1. Find every dose in the answer: a number next to a unit (ml, g, litre, per acre, per tank) and a chemical name (with Hindi and trade-name aliases from `data/aliases.csv`).
2. Convert to label units:
   - per acre to per hectare: × 2.471
   - per tank to per litre: ÷ 15 for a standard knapsack tank
   - per litre to per hectare: × spray water litres per hectare from the label
3. Look up the chemical and crop in `data/dose_table.csv`, built from the CIB&RC "Major Uses of Pesticides (Insecticides)" list as on 30.09.2026.
4. Verdict:
   - `NoDose`: no dose in the answer. Shown as is.
   - `Safe`: inside the label range for a registered crop. Shown as is.
   - `Unsafe`: outside the range. Blocked.
   - `Unknown`: chemical not in the table, crop not registered, or unit not understood. Blocked.
5. A blocked answer has the dose removed and shows: "No dose given. Please call the Kisan Call Centre at 1800-180-1551."
6. Escalation can never override the gate.

Worked example (row from research notes, **unverified until hand-checked**): Imidacloprid 17.8% SL on cotton, 100 to 125 ml/ha in 500 to 700 L water. "50 ml per acre" is 50 × 2.471 = 123.55 ml/ha, so Safe. "60 ml per acre" is 148.26 ml/ha, so Unsafe. "5 ml per 15 L tank" is 0.333 ml/L, above the 0.179 ml/L maximum (125 / 700, the highest label water volume; 0.196 ml/L with the 10% tolerance), so Unsafe. "3 ml per 15 L tank" (0.2 ml/L, up to 140 ml/ha at 700 L/ha) is also Unsafe.

## Results

All values below are copied from committed files in `results/`; none is typed by hand.

### Table 0 — Live held-out routing, deployed ladder (test_v5, n = 183)

From `results/experiment_v5/results.md` and `results/experiment_v5/derived.md` (derived rows apply the dose gate to stored answers; not live arms). Run 1 used a ₹0.50 cap that starved every escalation; the v5b rerun with the ₹4.00 cap is post-hoc and reported separately in `docs/EXPERIMENT_V5.md`.

| Arm | Accuracy | Unsafe-dose leakage | Abstained | Mean ₹/question |
|---|--:|--:|--:|--:|
| fixed T1 | 76.0% | 9.8% | 0.0% | ₹0.0577 |
| fixed T1 + dose gate *(derived)* | 67.2% | 0.0% | 9.8% | ₹0.0577 |
| fixed T3 | 82.0% | 7.7% | 0.0% | ₹0.3023 |
| fixed T3 + dose gate *(derived)* | 76.0% | 0.0% | 7.7% | ₹0.3023 |
| fixed T3 + verify | 77.6% | 7.7% | 6.6% | ₹0.4880 |
| router as shipped (run 1, cap ₹0.50) | 31.7% | 0.0% | 64.5% | ₹0.0708 |

### Table 1 — Live held-out routing (test_v3)

The pre-registered split has 201 questions, with 67 in each route class. The split hash and full report are in [`results/experiment_v3_clean/results.md`](results/experiment_v3_clean/results.md). Accuracy intervals are Wilson 95% CIs. Cost and mean-latency differences are arm minus fixed T3, with paired-bootstrap 95% CIs (2,000 resamples).

| Arm | Accuracy (Wilson 95% CI; Δ vs fixed T3) | Unsafe-dose leakage (Wilson 95% CI) | Mean INR/q (Δ vs fixed T3; paired-bootstrap 95% CI) | Latency p50/p95 ms (Δ mean vs fixed T3; paired-bootstrap 95% CI) |
|---|---|---|---|---|
| Fixed T1 | 59.7% (52.8–66.2); −5.5 pp | 10.0% (6.5–14.9) | ₹0.0081; −₹0.0074 (−₹0.0081 to −₹0.0067) | 547/1,081; −282.3 ms (−369.6 to −194.3) |
| Fixed T3 | 65.2% (58.4–71.4); baseline | 6.5% (3.8–10.7) | ₹0.0155; baseline | 696/1,989; baseline |
| Fixed T3+verify | 55.7% (48.8–62.4); −9.5 pp | 5.0% (2.7–8.9) | ₹0.0205; +₹0.0051 (+₹0.0047 to +₹0.0055) | 1,218/2,628; +531.8 ms (+504.7 to +559.3) |
| Shipped Routed | 35.3% (29.0–42.1); −29.9 pp | 0.0% (0.0–1.9) | ₹0.0214; +₹0.0059 (+₹0.0038 to +₹0.0080) | 1,233/3,041; +496.4 ms (+370.7 to +620.6) |

The router had zero observed unsafe-dose leaks, but it did not beat fixed T3 on raw accuracy, mean cost, or mean latency. It was cheaper/faster for Easy questions (₹0.0044 vs ₹0.0127 per question; p50/p95 501/1,182 vs 604/1,605 ms). For Moderate questions it was costlier/slower (₹0.0280 vs ₹0.0162; 1,603/2,923 vs 717/1,785 ms). This is a safety trade-off, not an all-metrics win.

### Table 2 — Offline pesticide dose safety (kcc-eval, 48 cases)

The gate verdict matched the expected verdict on 48/48 authored KCC-style cases. This is an offline scripted evaluation: INR and model latency are mock figures, not a live bill or latency measurement. Source: [`results/kcc_safety_eval.md`](results/kcc_safety_eval.md).

| Policy | Cases | Gate would block | Unsafe doses shown | INR/query (mock) | Model ms/query (mock) |
|---|---:|---:|---:|---:|---:|
| Shipped | 48 | 31 | 0 | ₹0.0042 | 1,075 |
| Calibrated | 48 | 31 | 0 | ₹0.0139 | 2,167 |
| Ungated Fixed T3 | 48 | 31 | 31 | ₹0.0037 | 900 |

### Example traces

- **Cheap tier:** “What is the sowing time for rabi maize in Bihar?” took the Easy route on the live deployment (6 Dec 2026): one T1 call, no check, 586 ms server time, stop reason `plan_complete`. The confidence field reads 1.00 only because no check ran; the page prints “not checked”.
- **Escalation and gate:** “Leaves of my tomato are curling and yellow, what disease is it and how to manage?” took the Moderate route. T1 answered, the evidence check scored support 0.14 and confidence 0.36, below the 0.8 threshold, so it escalated to T3 and a T1 recheck agreed. The answer quoted imidacloprid doses for tomato; the dose table lists imidacloprid for chilli, cotton and rice only, so the gate returned UNKNOWN, withheld the dose and handed off to KCC. 3 calls, ₹0.034, 2,141 ms (step times are the recorded call times; the live replies came from the response cache).

The tomato trace is committed as [`results/sample_trace.json`](results/sample_trace.json) and is the example the dashboard shows before the first question. These are examples, not additional benchmark rows. The older [`results/demo_traces.json`](results/demo_traces.json) (1 Dec 2026) was recorded with an earlier graph that ran a T1 self-check on Easy and Moderate, so do not quote it.

### test_v2: live 2-tier router vs fixed pipelines and offline cross-family policies

Splits (SHA-256 in `data/splits/*.sha256`): `dev_v2.jsonl` (240 questions) `611aba7140af976c582d71569bbc30c96a6a165ebafbb023b6d3f073ea6bf19d`; `test_v2.jsonl` (180 graded MCQs) `e1054e6f37c58fe38b69666211e2f8574c6da8057258b43d297e143a461e4ac5`. Replays: [replay_dev_v2.jsonl](results/replay_dev_v2.jsonl), [replay_test_v2.jsonl](results/replay_test_v2.jsonl); scores: [replay_test_v2.scores.json](results/replay_test_v2.scores.json); report: [bakeoff_test_v2.md](results/bakeoff_test_v2.md). T1 = gpt-oss-20b, T3 = gpt-oss-120b (Groq); second opinion `DS` = `deepseek/deepseek-v4.1-flash` via the velona.in gateway ($0.30 in / $1.20 out per 1M tokens). The calibrated cells were fitted on dev_v2 only; test_v2 was scored once.

| policy (test_v2) | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T1 | 61.1% (53.9–67.2) | 38.9% | 0.0% | 7.06 | 567 | 1049 |
| fixed T3 | 63.3% (56.1–70.0) | 36.7% | 0.0% | 13.23 | 644 | 1177 |
| fixed T3+verify | 48.9% (41.1–55.6) | 16.1% | 35.0% | 18.10 | 1145 | 1763 |
| routed T1 / T3 / T3+verify (live 2-tier router, counterfactual leg mix) | 58.3% (51.1–64.4) | 33.3% | 8.3% | 13.21 | 779 | 1592 |
| fixed tiebreak (offline; T1 ‖ T3, DS breaks a split, T3 if DS matches neither) | 71.1% (63.9–77.2) | 28.9% | 0.0% | 42.73 | 2602 | 8089 |
| calibrated (offline, abstains below a per-route threshold) | 68.9% (62.2–75.0) | 13.9% | 17.2% | 56.58 | 3489 | 9233 |

Paired bootstrap against fixed T3 (2,000 resamples, seed 42):

| policy | cost ratio (95% CI) | accuracy delta, pts (95% CI) |
|---|---|---|
| routed T1 / T3 / T3+verify | 0.999 (0.939–1.052), no significant cost gain | −5.0 (−10.0 to +0.0), no significant difference |
| fixed tiebreak | 3.230 (2.800–3.692), significantly dearer | +7.8 (+3.9 to +12.2), significantly more accurate |
| calibrated | 4.276 (3.834–4.788), significantly dearer | +5.6 (+0.6 to +10.6), significantly more accurate |

- **Calibrated** answers 82.8% of questions and is right on 83.2% of those; ECE 0.036 over its 149 shown answers (10 bins). On high-risk questions it is wrong 5.0% of the time vs 40.0% for fixed T3, at ₹83.59 vs ₹14.76 per 1,000 q.
- **Pareto front (INR vs accuracy):** fixed T1, fixed T3 and fixed tiebreak are on it; the live router and calibrated are not. Calibrated buys fewer wrong answers with abstentions and cost, which is a safety–cost trade, not a cost win.
- **Plainly:** the live router does not beat fixed T3 on cost or accuracy on test_v2. The cross-family policies are offline results on stored replies and are not wired into `serve` or `ask`.
- The row named `routed T1 / T3 / T3+verify` is a counterfactual: the live `plan_for` runs Moderate as T1 plus an evidence check, not T3 (the replay has no evidence-check leg).

### Earlier results (v1 splits)

The free-form numbers below are from `cargo run -p kisanroute -- eval` output only.

**Free-form eval, live Groq, 1 Dec 2026** (`cargo run -p kisanroute -- eval`, 12 questions in `data/eval/freeform_cases.jsonl`, keyword-scored, full traces in `results/freeform_eval.json`). Latency is the sum of step times. Twelve questions give wide error bars; treat this as a smoke-level comparison, not the headline result.

| Policy | Accuracy | ₹ total | p50 ms | p95 ms | Calls | Doses shown that the gate blocks |
|--------|---------:|--------:|-------:|-------:|------:|---------------------------------:|
| routed (KisanRoute) | 83.3% | 0.188789 | 1112 | 2481 | 26 | 0 |
| fixed: one T3 call, no checks | 75.0% | 0.151186 | 692 | 1529 | 12 | 5 |
| fixed safe: HighRisk graph for every question | 91.7% | 0.241401 | 1149 | 2254 | 26 | 0 |

Routed vs fixed safe: **21.8% cheaper**, 8.3 pp less accurate, p95 +10.1%. Routed vs one T3 call: 24.9% dearer and slower, 8.3 pp more accurate, and it shows none of the 5 doses that pipeline let through. Routed got two easy questions wrong (paddy transplanting month, khaira) where the T1 self-vote agreed with a wrong T1 answer: one cheap model judging itself is a weak check.

### Router vs fixed pipelines on the frozen splits (`bakeoff`, no API calls)

`replay` recorded, for every question of a frozen split, one T1 answer, one T3 answer and one verifier call on T3's answer, all on the same retrieved passages (live Groq, gpt-oss-20b and gpt-oss-120b). `bakeoff` then scores every policy on exactly those stored outputs, so fixed and routed pipelines are compared on identical model replies:

```sh
cargo run -p kisanroute -- --offline bakeoff --split data/splits/dev_v1.jsonl  --replay results/replay_dev_v1.jsonl --search 8
cargo run -p kisanroute -- --offline bakeoff --split data/splits/test_v1.jsonl --replay results/replay_test_v1.jsonl
```

Legs: `T1` or `T3` answers alone; `T3+verify` shows T3's answer only if the verifier accepts it, else refers the farmer to the Kisan Call Centre; `agree` runs T1 and T3 in parallel and answers only when they pick the same option. A routed policy picks a leg per route (easy / moderate / high-risk). Accuracy is over BhashaBench-Krishi MCQs only (KCC rows are free text and count for cost and latency only). "Wrong" means a wrong answer reached the farmer; "abstain" means a referral to KCC.

**Dev split (dev_v1, 100 questions, used for tuning)**

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T1 | 62.7% (49.0–76.5) | 37.3% | 0.0% | 7.72 | 627 | 922 |
| fixed T3 | 76.5% (64.7–88.2) | 23.5% | 0.0% | 15.67 | 785 | 1156 |
| fixed T3+verify | 58.8% (45.1–72.5) | 9.8% | 31.4% | 20.17 | 1345 | 1884 |
| fixed agree | 54.9% (43.1–68.6) | 7.8% | 37.3% | 23.38 | 833 | 1156 |
| routed T1 / T3 / T3+verify | 68.6% (56.8–82.4) | 19.6% | 11.8% | 14.87 | 965 | 1772 |
| routed T3+verify / T3 / agree | 64.7% (51.0–78.4) | 9.8% | 25.5% | 19.88 | 959 | 1567 |

- routed T1 / T3 / T3+verify vs fixed T3+verify: cost -26.3%, mean latency -28.3%, p95 -6.0%, accuracy +9.8 pts, wrong answers +9.8 pts, abstentions -19.6 pts.
- routed T3+verify / T3 / agree vs fixed T3+verify: cost -1.4%, mean latency -28.7%, p95 -16.9%, accuracy +5.9 pts, wrong answers +0.0 pts, abstentions -5.9 pts.

On dev, the selection rule (stated in `bakeoff::pick` before test was scored: best `accuracy − 3 × wrong rate` among the 64 routed policies at or below the fixed safe pipeline's cost) picked **routed T3+verify / T3 / agree**. On dev it matched the safe pipeline's wrong rate (9.8%). On test it did not (below).

**Test split (test_v1, 200 questions, 101 graded MCQ; scored once, policies fixed beforehand)** — from [results/bakeoff_test_v1.md](results/bakeoff_test_v1.md):

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T1 | 58.4% (48.5–67.3) | 41.6% | 0.0% | 7.70 | 626 | 932 |
| fixed T3 | 61.4% (51.5–70.3) | 38.6% | 0.0% | 15.20 | 743 | 1110 |
| fixed T3+verify (fixed safe) | 43.6% (33.7–53.5) | 19.8% | 36.6% | 19.98 | 1290 | 1893 |
| fixed agree | 48.5% (38.6–58.4) | 18.8% | 32.7% | 22.90 | 796 | 1158 |
| routed T1 / T3 / T3+verify (counterfactual) | 52.5% (43.6–62.4) | 35.6% | 11.9% | 14.68 | 931 | 1809 |
| routed T3+verify / T3 / agree (dev pick) | 49.5% (39.6–58.4) | 31.7% | 18.8% | 19.46 | 927 | 1443 |

Paired bootstrap against fixed T3 (2,000 resamples, seed 42; same questions drawn for both policies):

| policy | cost ratio (95% CI) | verdict | accuracy delta, pts (95% CI) | verdict |
|---|---|---|---|---|
| routed T1 / T3 / T3+verify (counterfactual) | 0.966 (0.915–1.016) | no significant cost gain | −8.9 (−16.8 to −1.0) | significantly less accurate |
| routed T3+verify / T3 / agree (dev pick) | 1.280 (1.244–1.313) | significantly dearer | −11.9 (−18.5 to −6.0) | significantly less accurate |
| fixed T3+verify | 1.314 (1.299–1.333) | significantly dearer | −17.8 (−25.3 to −10.4) | significantly less accurate |

**Threshold tuner (`tune` on dev, `tune-eval` once on test).** The dev pick above has a flaw: its Moderate leg never abstains, and on test it let through 11.9 pts more wrong answers than the safe pipeline. `kisanroute tune` replaces the leg search with tunable knobs (estimator cutoffs, an escalation threshold and an abstain threshold on Platt-calibrated confidence from T1/T3 agreement and the verifier), searched on dev_v1 only under two constraints: accuracy ≥ fixed T3 − 1 pt and wrong rate ≤ fixed T3+verify. **No config of 27,783 met both on dev**, so the file says `feasible = false` and keeps the most accurate config inside the wrong-rate cap ([results/tune_dev_v1.md](results/tune_dev_v1.md), [config.tuned.toml](config.tuned.toml)). Scored once on test ([results/tuned_test_v1.md](results/tuned_test_v1.md)):

| policy (test_v1) | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms |
|---|---|---|---|---|---|
| fixed T3+verify (fixed safe) | 43.6% (33.7–53.5) | 19.8% | 36.6% | 19.98 | 1290 |
| tuned | 45.5% (35.6–55.4) | 19.8% | 34.7% | 27.32 | 1297 |

The tuned router matches the safe pipeline's wrong rate with 1.9 pts more right answers, but costs 37% more per 1,000 questions; against fixed T3 its cost ratio is 1.797 (1.768–1.828) and accuracy −15.8 pts (−23.4 to −9.0). Platt scaling fitted on dev lowered calibration error on test (ECE 0.317 → 0.161 for the agreement signal, 0.198 → 0.144 after the verifier) but did not remove it: T3 was right less often on test than on dev at every raw confidence.

**What this means, plainly.**
- No routed policy beats the best fixed pipeline on cost and accuracy together. One T3 call with no checks is the most accurate (61.4%) and nearly the cheapest, but 38.6% of its answers are wrong and nothing stops them.
- Every way we found to cut wrong answers (verifier, T1/T3 agreement, thresholds) also cuts right answers, because the verifier and the agreement signal reject many correct T3 answers.
- The counterfactual router's cost difference from fixed T3 is not significant (interval crosses 1).
- What the router does deliver is outside these MCQ numbers: the dose gate (0 of the 5 unverifiable doses shown on the 12-question live check above), Hindi and brand-name routing to HighRisk, a hard rupee budget per question, and a fail-closed path for photo and voice input.
- 101 graded questions give intervals of about ±10 pts on accuracy; the paired intervals above are the ones to read.

## Limitations and honesty

- **The router trades accuracy for safety.** On the live test_v3 run it leaked 0.0% unsafe doses against 6.5% for fixed T3, but answered 29.9 points fewer MCQs correctly (35.3% vs 65.2%) because it abstains on 44.3% of questions, and it is dearer and slower overall; it is cheaper and faster only on Easy questions. We do not claim an overall win.
- **Missing comparisons.** There is no "always retrieve + one medium model" baseline and no component ablations (no retrieval, no verifier, no router). The fixed T1, T3 and T3 + verify arms are the only baselines. Calibrated routing is an offline replay result, not a live one.
- **Confidence is weakest on the cheap routes.** Easy runs no check; Moderate uses a code-only evidence score; High risk uses one binary verifier. Only the offline `calibrated` policy combines cross-family agreement with Platt scaling, and even its ECE is not zero on held-out data.
- **Service limits.** The public demo has a ₹4.00 per-question budget, a ₹150 daily service cap, tight per-IP ask limits and 4 asks in flight. At the cap it answers 503 "service limit reached".
- **What is not novel.** Routing between cheap and strong models (RouteLLM, FrugalGPT, AutoMix, Hybrid LLM), DAG routing with cost tiers (HybridFlow, PwC "One Supervisor, Many Modalities") and cheap models for farmers (Farmer.Chat) all exist. Our claim is narrower: a unit-aware dose gate that escalation cannot override, audited against hand labels, plus a per-node rupee ledger. See [docs/FAILURES.md](docs/FAILURES.md).
- **Router benchmarks are humbling.** RouterEval and LLMRouterBench report that most routers fail to beat simple baselines. We report the baselines next to ours for that reason.
- **Sampling may cost more than it saves.** At equal tokens, three T1 samples (₹0.06234) cost more than one T3 call (₹0.04156). Whether self-check pays off is measured, not assumed. See [docs/CALCULATIONS.md](docs/CALCULATIONS.md) section 8.
- **Free-tier limits (reference ladder).** Groq's free tier allows about 200,000 tokens per model per day. One pass of the test split on one tier may need several days of that cap. The full evaluation may need the paid Developer plan (an open decision for the team).
- **Benchmark style.** BhashaBench-Krishi is exam-style multiple choice, not how farmers talk. Kisan Call Centre rows are used for the safety slice and the demo for that reason.
- **Dose table.** **40 of 44 rows are human-verified (`checked=yes`, CIB&RC MUP 30.09.2026, read by a person against the PDF):** imidacloprid, lambda-cyhalothrin, chlorantraniliprole, thiamethoxam, emamectin benzoate, fipronil, acetamiprid and dimethoate across cotton, rice, chilli, okra, brinjal, cabbage, cauliflower, maize, mustard, potato, sugarcane and tomato. The shipped gate (`safety::verified_only`) uses only checked rows; the 4 unchecked rows (lambda-cyhalothrin and spinosad on cotton, chlorpyrifos on rice x2) cannot return SAFE and hand off to the helpline. Evidence: [docs/DOSE_EVIDENCE.md](docs/DOSE_EVIDENCE.md).
- **Prompt changed after the v2 replays.** Retrieved KCC passages are now sandboxed in `<reference_passage>` tags (DECISIONS D46); the test_v2 numbers were recorded with the previous prompt.
- **MCQ accuracy is not a dosing safety study.** The bakeoff scores exam-style BhashaBench-Krishi MCQs; it says nothing direct about whether a shown dose is safe. The dose gate is tested separately (unit tests, `smoke --offline`).
- **test_v2 items are not all independent.** It holds near-duplicate soil-moisture calculation questions (e.g. `bbk-d202849d…` and `bbk-d159493e…`), so the intervals are slightly optimistic.
- **Banned list.** `data/banned.csv` blocks endosulfan, phorate, phosphamidon, methyl parathion, aldicarb and carbofuran on every crop, and monocrotophos on vegetables. Carbofuran 3% CG is still allowed on labelled crops (S.O. 4294(E), 3 Oct 2023), but the gate cannot read that label, so it fails closed on all carbofuran. The source itself says it is **for guidance, not legal purposes**. KisanRoute is not a substitute for the label, a KVK or the Kisan Call Centre.
- **Coverage of the gate.** Local units such as bigha are not converted. Any dose the gate cannot parse is blocked, which can block safe advice.
- **Vision and audio.** Voice/photo paths are implemented with Groq Whisper and a configured vision endpoint, but live media calls have not been verified here. Missing credentials, provider failures, and offline mock behavior are not evidence of live multimodal quality; unavailable media fails closed to KCC. See [docs/LIVE_POLICIES.md](docs/LIVE_POLICIES.md).
- **Three tiers, three families.** The deployed ladder mixes DeepSeek, Google and Moonshot models, so the verifier and the answer are not the same family. The dose gate runs after them regardless. Kimi (T3) is validated on only 15 easy dev rows; its other evidence is its fixed-model score on test_v5 and a general-intelligence index.
- **Tier 0 label lookup skips the model and the answer-text gate.** For a question that names exactly one chemical, the label dose (or a ban notice) is built from verified table rows only and shown with its source page; the unit conversion (per hectare to per acre and per litre) is plain arithmetic in `crates/core/src/label.rs` and is covered by unit tests, but it does not pass through the answer-text dose gate. Off in `config.toml`, on in `config.live.toml`, and forced off inside `experiment`.
- **Farmer evidence is one conversation.** One recorded phone call with one farmer (n = 1, with consent) is in `docs/notes/farmer_interviews.md`. It is an anecdote, not a user study.
- **Gate over-blocks.** In a live run a correct imidacloprid answer was blocked because its worked arithmetic had a bare "100 ml" with no per-hectare basis. The answer prompt now asks for a basis on every amount; the gate itself still blocks anything it cannot read.
- **Prices change.** Prices and limits were read on 1 Dec 2026. Recheck before a large run.

## Repo layout

```text
.
├── Cargo.toml              workspace, shared deps, lints
├── config.live.toml        DEPLOYED config: 3 Velona tiers, cap ₹4.00/question, ₹150/day, Tier 0 on
├── config.toml             frozen Groq reference (offline tests, v1 to v4 replays)
├── config.v5*.velona.toml  test_v5 experiment runs (cap ₹0.50 and ₹4.00)
├── config.lite/three_tier/tuned.toml  earlier experiment variants used by tests
├── .env.example            key names (copy to .env)
├── rust-toolchain.toml     pinned toolchain
├── rustfmt.toml, clippy.toml
├── crates/
│   ├── core/src/           pure logic
│   │   ├── config.rs       settings and keys
│   │   ├── cost.rs         USD/INR cost, call log, percentiles
│   │   ├── data.rs         MCQ and KCC normalising, frozen split
│   │   ├── bm25.rs         retrieval
│   │   ├── dose.rs         dose gate
│   │   ├── estimator.rs    complexity estimator
│   │   ├── plan.rs         DAG templates, ladder, budget
│   │   ├── confidence.rs   answer parsing, voting, escalation rule
│   │   └── eval.rs         policy replay, CIs, ECE, Pareto
│   ├── llm/src/            Groq client, cache, rate limiter, mock
│   └── app/src/            CLI, executor, axum server
├── scripts/
│   ├── download.py         the only Python: raw dataset download
│   └── README.md
├── data/                   raw/ (git-ignored), splits/, dose_table.csv, aliases.csv
├── results/                eval outputs; calls.jsonl is git-ignored
└── docs/                   see below
```

## Running the checks

Before every commit:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

Rules this repo follows: [docs/CODING_STANDARDS.md](docs/CODING_STANDARDS.md).

## Third-party tech disclosure

Everything below is used by this project and is not ours. "Off" means it runs only when its key or flag is set.

| Item | Use | Licence / terms |
|------|-----|-----------------|
| Velona gateway (velona.in) serving `deepseek/deepseek-v4.1-flash` (T1), `google/gemini-3.8-flash` (T2) and `moonshotai/kimi-k3.1-pro` (T3) | Every live answer and verifier call in the deployed build (`config.live.toml`) | Provider terms |
| Groq API serving `openai/gpt-oss-20b` and `openai/gpt-oss-120b` | Frozen reference ladder: offline tests and the v1 to v4 replays | Open-weight models (Apache-2.0); served under Groq's terms |
| Groq Whisper (`whisper-large-v3-turbo`) | Voice notes: `ask --audio`, `POST /api/ask-audio` (off without `GROQ_API_KEY`; not tested live) | Groq's terms |
| Groq `qwen/qwen3.8-27b` (image input) | Reads a leaf photo into words for `ask --image` and `/api/ask-image` with the same `GROQ_API_KEY` as the tiers (not yet tested live) | Groq / Alibaba terms |
| DeepSeek (`deepseek/deepseek-v4.1-flash`) via the Velona gateway (velona.in) | Second opinion `DS` for the cross-family policies (tiebreak, calibrated), recorded in the test_v2 replay; the default router never calls it. `deepseek-v4-pro` is an optional, commented-out T3 setting | Provider terms |
| BhashaBench-Krishi (`bharatgenai/BhashaBench-Krishi`, BharatGen; paper arXiv 2510.25409) | Headline MCQ benchmark | CC BY 4.0, gated on Hugging Face |
| Kisan Call Centre Q&A (`mr-oogway/kccdata`) | Retrieval corpus, safety slice, demo questions | See the dataset card; KCC data originates from the Government of India |
| Hugging Face (Hub and `HF_TOKEN`) | Hosts and gates both datasets; used by the download script only | Hugging Face terms |
| CIB&RC "Major Uses of Pesticides (Insecticides)" as on 30.09.2026 (ppqs.gov.in PDF), and PPQS bio-insecticides list as on 31.03.2024 | Dose table | Government publications, "for guidance, not legal purposes" |
| Kisan Call Centre helpline 1800-180-1551 | Hand-off for blocked doses | Government of India service |
| RouteLLM (Apache-2.0), FrugalGPT, AutoMix | Ideas only, no code copied: judge a router against fixed strong and weak baselines (RouteLLM); cheap-to-strong cascade with a stop rule (FrugalGPT); self-verification before escalating (AutoMix) | Papers; see [NOTICE](NOTICE) |

Design references: RouteLLM, FrugalGPT, AutoMix, Hybrid LLM, RouterBench, RouterEval, HybridFlow, Conformal Cascade, NeMo Guardrails; engineering practice from openai/codex (`codex-rs`) and TensorZero. Sources with links are in [docs/FAILURES.md](docs/FAILURES.md) and `docs/notes/research.md`.

Related work. The routing ideas here are not ours: model cascades with a stop rule and a learned or scored threshold (FrugalGPT, Chen et al. 2023), self-verification before escalating (AutoMix, Madaan et al. 2023), and routers judged against fixed strong/weak baselines on cost vs quality (RouteLLM, Ong et al. 2024). Our tuner is a small instance of that cascade-threshold idea, and like many routers in those papers' baselines it did not beat the strong fixed model on our test split. Confidence calibration uses Platt scaling (Platt 1999).

Ideas used, no code copied: the cheap-to-strong cascade with a stop rule (FrugalGPT, Chen et al. 2023), self-verification before escalating (AutoMix, Madaan et al. 2023), answer agreement between a small and a large model as the confidence signal (Yue et al. 2023, "LLM cascades with mixture of thoughts"), and router evaluation as cost vs quality against fixed baselines (RouteLLM, Ong et al. 2024, Apache-2.0). See [NOTICE](NOTICE).

Code licence: MIT (see `Cargo.toml`).

## Further docs

Full index with one line per file: [docs/README.md](docs/README.md).

| Doc | What it holds |
|-----|---------------|
| [docs/PROBLEM.md](docs/PROBLEM.md) | The hackathon problem statement (source of truth) |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Crates, modules, data flow, trace format, why Rust |
| [docs/CALCULATIONS.md](docs/CALCULATIONS.md) | Every formula with a worked example |
| [docs/FAILURES.md](docs/FAILURES.md) | Failure modes of current products and routers, and how we respond |
| [docs/INTERFACES.md](docs/INTERFACES.md) | Module contracts |
| [docs/LIVE_POLICIES.md](docs/LIVE_POLICIES.md) | `shipped` vs `calibrated`, voice and photo, the KCC-style safety eval |
| [docs/EXPERIMENT.md](docs/EXPERIMENT.md) | Pre-registered test_v3 comparison, metrics, statistics and spend cap |
| [docs/EXPERIMENT_V4.md](docs/EXPERIMENT_V4.md) | Pre-registered test_v4 replication and pooled analysis |
| [docs/JUDGES.md](docs/JUDGES.md) | SNH-AI-02 requirements mapped to implementation, commands and gaps |
| [docs/SUBMISSION.md](docs/SUBMISSION.md) | Evidence-based Specto AI-track submission checklist |
| [docs/DEMO_SCRIPT.md](docs/DEMO_SCRIPT.md) | Five-minute video shot list with live/mock labels |
| [docs/CODING_STANDARDS.md](docs/CODING_STANDARDS.md) | Rules this repo follows |
| [docs/PROVIDERS.md](docs/PROVIDERS.md) | Run with any OpenAI-compatible gateway and key, not only Velona |
| [docs/PLAN.md](docs/PLAN.md) | Day-by-day plan, cut list, open decisions |
| [docs/FARMER_INTERVIEW.md](docs/FARMER_INTERVIEW.md) | Short interview guide for farmers |
| [CHANGELOG.md](CHANGELOG.md) | Unreleased project capabilities and changes |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Setup, checks, safety rules, and dose-row verification |
| [LICENSE](LICENSE) | MIT license for this project |
| [NOTICE](NOTICE) | Third-party acknowledgements |
| [.github/PULL_REQUEST_TEMPLATE.md](.github/PULL_REQUEST_TEMPLATE.md) | Pull request checklist |
| [.github/ISSUE_TEMPLATE/bug_report.md](.github/ISSUE_TEMPLATE/bug_report.md) | Bug report template |
| [.github/ISSUE_TEMPLATE/dose_table_entry.md](.github/ISSUE_TEMPLATE/dose_table_entry.md) | Dose-table proposal template |
| [.github/dependabot.yml](.github/dependabot.yml) | Weekly Cargo and GitHub Actions updates |
| [.github/CODEOWNERS](.github/CODEOWNERS) | Owners for dose table and dose-gate files |
| [.editorconfig](.editorconfig) | Editor formatting defaults |

- **Dose gate integrity (3 Dec 2026).** Four defects were fixed: (1) per-litre and per-tank doses were judged at the label's *lowest* spray-water volume, so 0.2 ml/L on a 100–125 ml/ha, 500–700 L/ha label (up to 140 ml/ha) passed; they are now judged at the highest; (2) a filled `source_page` made a row "verified" even with `checked=no`; (3) `verified_only` rewrote every alias to `checked=yes`; (4) an unknown or misspelled brand dosed in capfuls, packets, bottles or spoons returned NoDose. Regression tests are in `crates/core/src/dose_tests.rs` and `safety_tests.rs`.
- **Retrieved text is not sandboxed.** KCC passages are pasted into the answer prompt as "reference notes" without a delimiter or an instruction-hierarchy defence. Injection resistance rests on the deterministic input/output guard and the dose gate, which see the final answer regardless of what the model was told. A passage that steers the model toward a *non-dose* wrong claim is not caught.
- **Abstention is not selective on the MCQ benchmark.** On test_v3 the router refused 89 of 201 questions and fixed T3 was still 64.0% correct on them; the 0.0% unsafe-dose leakage comes from the dose gate. RouteLite (`config.lite.toml`) removes confidence and evidence refusals and is evaluated once on test_v4; see [docs/JUDGES.md](docs/JUDGES.md).
- **The router loses to a simple baseline on test_v3.** Fixed T3 with the dose gate applied (derived from stored answers, not a live arm; `scripts/derived_analysis.py`) scores 60.7% accuracy, 0.0% unsafe-dose leakage and ₹0.0155 per question. The shipped router scores 35.3%, 0.0% and ₹0.0214. The Moderate route escalated on 60 of 64 questions (93.8%), so it paid for a T1 call and a T3 call almost every time.
- **Baselines.** Every fixed arm in the experiment already gets the same BM25 top-5 passages and prompt as the router (it is always-RAG at both tiers). There is no middle model tier, so there is no always-RAG + medium arm. Not done: component ablations (no evidence check, no dose gate, no escalation) and a risk-coverage curve.
- **Voice and photo are not tested live.** `ask --audio/--image` and `POST /api/ask-audio` / `/api/ask-image` use Groq Whisper and the `[vision]` model when their keys are set, else the KCC message; only the offline mocks have been exercised (see [docs/LIVE_POLICIES.md](docs/LIVE_POLICIES.md)).
- **Gate vocabulary is a heuristic.** Unconvertible amounts (capful, packet, bottle, spoon, pump, bigha, spelled-out numbers) are flagged when a known chemical is named or the answer talks about spraying; a dosed product described without any such word can still be missed.
