<div align="center">

# KisanRoute

**An inference router for Indian farmer questions that decides, per question, how much checking and compute to spend.**
One model answers. The router picks retrieval, a second-model check and the compute budget. No pesticide dose is shown unless a checked label row allows it.

[![CI](https://github.com/ayushanand27/SNH-26/actions/workflows/ci.yml/badge.svg)](https://github.com/ayushanand27/SNH-26/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/rust-1.97-orange.svg)
![Problem](https://img.shields.io/badge/SNH'26-SNH--AI--02%20NeuroRoute-8A2BE2.svg)

[Live demo (earlier build)](https://kisanroute.proudbeach-00e2b0a0.southeastasia.azurecontainerapps.io) ·
[Results](docs/RESULTS.md) ·
[Requirement map](docs/REQUIREMENTS.md) ·
[Limitations](docs/LIMITATIONS.md) ·
[All docs](docs/README.md)

</div>

SpectoV National Hackathon SNH'26, AI track, problem **SNH-AI-02 NeuroRoute**. Team lead Ayush Anand, Manipal University Jaipur.

## Demo

![Dashboard: a High-risk voice note recorded live on 7 Dec 2026, with the pathway decisions panel and the dose gate blocking the dose](docs/assets/dashboard_desktop_high_risk.png)

The screenshot is the dashboard (`kisanroute --config config.live.toml --offline serve`) showing a trace recorded live on 7 Dec 2026; phone-width and other views are in [docs/assets](docs/assets/).

The demo video is not recorded yet. Shot list: [docs/DEMO_SCRIPT.md](docs/DEMO_SCRIPT.md). The public URL runs an earlier build until it is redeployed ([docs/DEPLOY.md](docs/DEPLOY.md)). Run the three graphs offline with the commands in [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md#how-kisanroute-answers-it).

## Why this exists

Most AI systems run one fixed pipeline: input, one model, output. A simple question wastes a big model. A risky one gets too little care. In farm advice the cost of a wrong answer is uneven: "when do I sow wheat?" is cheap to get slightly wrong, "how much imidacloprid per acre?" can burn a crop or poison a person.

NeuroRoute asks for a system that designs its own path for each input. KisanRoute does that in Rust:

```text
Input → Complexity Estimator → Model/Tool Graph → Execution → Confidence Check → Escalation or Stop
```

## What it does

| | |
|---|---|
| **Estimates risk** | Rule-based estimator (features, score, reasons) puts every question on one of three routes: Easy, Moderate, High risk. Any pesticide or dose forces High risk. |
| **Builds a graph per question** | Easy: answer → dose gate. Moderate: answer → dose gate. High risk: answer → second-model verify (advisory) → dose gate. BM25 retrieval is a per-route node behind `routing.retrieval`; it is off live because it changed no answer on dev (0 / 0 discordant). A question naming one pesticide is answered from the label table with no model call. Hard rules are checked in code and the trace says why each node is there. |
| **One answering model, a different verifier** | `gemini-3.8-flash` answers every route (best on dev: 85.6% vs 77.8% for `deepseek-v4.1-flash`, n = 90); `deepseek-v4.1-flash` verifies High-risk answers. Whisper reads voice notes and a vision model reads photos. |
| **Spends compute by route** | `max_tokens` and reasoning effort per route from `[compute]`, recorded in the trace. A per-question cap (₹4) and a daily cap (₹150) are hard stops; every call is priced in rupees before it is made. |
| **Escalates or stops** | On High risk a second model (DeepSeek) checks the answer in **advisory** mode: a disagreement never withholds the answer; it adds a one-line caution ("A second model disagreed. Confirm with your KVK or call 1800-180-1551 before acting") and the stop kind `verifier_flagged`, with no re-answer call. A blocked dose, a failed step or the cap ends in a hand-off to the Kisan Call Centre, 1800-180-1551, with a typed stop reason. |
| **Gates every dose** | No pesticide dose is shown unless a human-checked label row allows it. 40 of 44 table rows are checked against the CIB&RC list of 30.09.2026; the other 4 fail closed. |

This design (D48 in [docs/DECISIONS.md](docs/DECISIONS.md)) was chosen on dev data and has **not** been run on a held-out split yet.

```mermaid
flowchart TD
    IN[Question, voice or photo] --> MEDIA[Whisper or vision model<br/>reads it into text]
    MEDIA --> CE[Complexity estimator<br/>score, route, reasons]
    IN --> CE
    CE -->|one pesticide named| LB[Label table<br/>no model call]
    CE -->|Easy| A1[Gemini answers<br/>low compute]
    CE -->|Moderate| A2[Gemini answers]
    CE -->|High risk| A3[Gemini answers] --> V[DeepSeek verifies<br/>advisory]
    V -->|disagrees| CA[Keep the answer, add caution<br/>KVK or 1800-180-1551]
    A1 --> DG[Dose gate<br/>label table + unit conversion]
    A2 --> DG
    V -->|agrees| DG
    CA --> DG
    DG -->|blocked| KCC[Hand off to Kisan Call Centre<br/>1800-180-1551]
    DG -->|allowed or no dose| OUT[Answer + trace + cost log]
    LB --> OUT
```

Details: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), routes and prices: [docs/MODELS.md](docs/MODELS.md).

## Problem statement checklist

One line per requirement of SNH-AI-02, with its evidence.

| Requirement | Status | Evidence |
|---|---|---|
| Complexity estimator | Done | `crates/core/src/estimator.rs`; [REQUIREMENTS.md](docs/REQUIREMENTS.md) |
| Model/tool graph generation | Done: route templates checked by a composer, no LLM planner | `crates/core/src/graph.rs`, `plan.rs` |
| Execution | Done | `crates/app/src/executor.rs` |
| Confidence estimation | Done, measured on dev: verifier AUC 0.72 (High risk, n = 30, wide interval), 0.77 (all, n = 90); advisory flag on High risk: 3 of 4 wrong answers flagged, 3 of 11 flags were wrong answers (8 correct answers got a caution); dose gate on every route | `results/dev_v6/report.md` |
| Automatic escalation and termination | Done: re-answer on rejection, KCC hand-off, typed stop kind per question | `executor.rs`, `stop.rs`; [REQUIREMENTS.md](docs/REQUIREMENTS.md) |
| Which model, retrieval, tool, verifier, budget, stop | Done: decisions recorded in every trace | [REQUIREMENTS.md](docs/REQUIREMENTS.md#2-decisions-per-input) |
| Vision and audio | Done and measured on 12 voice notes and 12 photos (n = 12 each): transcribed 12/12; photo top-1 disease match 4/12, healthy leaves recognised 0/2. Input-robustness changes (D49) are reported as before/after on the same inputs, not a held-out test: the offline spelling fix re-routes 1 of 12 stored transcripts (Easy to Moderate) and changes 0 of 90 dev_sweep rows; the Whisper-prompt and vision-prompt after runs are in the same file if present. Self-adjusting inputs are not claimed | [docs/MEDIA_EVAL.md](docs/MEDIA_EVAL.md#before--after) |
| At least 3 models/components | Done: Gemini, DeepSeek, BM25 retrieval, dose gate, label lookup, Whisper, vision model | `config.live.toml` |
| Cost and latency tracking | Done: tokens, ms and ₹ per node; latency is seconds, not the statement's example milliseconds | `crates/core/src/cost.rs`; [RESULTS.md](docs/RESULTS.md) |
| External tools | Done: BM25 retrieval, dose gate, label lookup (local, no external API). The public demo has no KCC corpus (its source has no stated licence), so retrieval runs over the label table there | [LIMITATIONS.md](docs/LIMITATIONS.md) |
| Measurable improvement over a fixed pipeline | **Partial (dev only, n = 90; no held-out run).** Safety: 0.0% unsafe doses with the gate against 5.6% for an ungated fixed pipeline (16.7% on High risk). Cost: against the full pipeline on every question the router is 62% cheaper on Easy (₹0.0368 vs ₹0.0972, 86.7% vs 90.0%) and 41% cheaper on Moderate (₹0.0705 vs ₹0.1202, equal 76.7%). **Live design (advisory verifier):** same accuracy as Gemini + gate by construction, 81.1% at ₹0.0653 per question (the verifier adds ₹0.05 on High-risk questions: ₹0.1089 against ₹0.0589); the verifier is not claimed to improve accuracy. **Not an improvement overall:** router 76.7% at ₹0.1239 against fixed Gemini + gate 81.1% at ₹0.0486, and High-risk questions cost more with the verifier (₹0.2644) with no measured accuracy gain (G1 and G2 FAIL, G3 PASS) | `results/dev_v6/report.md`; [RESULTS.md](docs/RESULTS.md) |

Every row mapped to code, tests and evidence: [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md).

## Results at a glance

Held-out split test_v5, n = 183 exam-style questions, measured on the **earlier** design (DeepSeek first, escalating to Gemini and Kimi). Source: [`results/experiment_v5/derived.md`](results/experiment_v5/derived.md). *(derived)* rows apply the dose gate to stored answers.

| Arm | Accuracy | Unsafe-dose leakage | Abstained | Mean ₹ per question |
|---|--:|--:|--:|--:|
| fixed T1 | 76.0% | 9.8% | 0.0% | ₹0.0577 |
| fixed T1 + dose gate *(derived)* | 67.2% | 0.0% | 9.8% | ₹0.0577 |
| fixed T3 | 82.0% | 7.7% | 0.0% | ₹0.3023 |
| fixed T3 + dose gate *(derived)* | 76.0% | 0.0% | 7.7% | ₹0.3023 |
| router as shipped (run 1, cap ₹0.50) | 31.7% | 0.0% | 64.5% | ₹0.0708 |
| **router as shipped (run 2, cap ₹4, post-hoc)** | 41.5% | 0.0% | 52.5% | ₹0.1835 |

What this says, plainly:

- The router did **not** beat one call to the strongest model on accuracy. Run 1 (₹0.50 cap) starved T3; run 2 at the deployed ₹4 cap reached T3 and the verifier but still withheld 52.5% of answers, mostly on a low final-confidence score (87 answered, 87.4% right on those). Run 2 was added after run 1 and is post-hoc.
- The **0% unsafe-dose leakage comes from the dose gate**. Fixed T3 plus the gate is also 0%.
- The router's real gains are the hard rupee cap and the fail-closed hand-off. On dev, no extra check beat Gemini + the dose gate (below).
- Refusals are not selective: fixed T3 was right on 78.1% of the questions the run 2 router refused. Dev data shows why: the evidence score that drove most refusals barely separates right from wrong answers ([docs/EVIDENCE_SIGNAL.md](docs/EVIDENCE_SIGNAL.md)). Dev data then showed Gemini alone beating every rule that routed between DeepSeek and Gemini, which led to the current design (D48). A last dev-check of that design (n = 34 paired rows, ₹10 cap) found the full pipeline at 79.4% against 85.3% for Gemini + gate, a failed check with overlapping intervals ([docs/RESULTS.md](docs/RESULTS.md)). It has **not** been measured on a held-out split, and we do not claim it beats a fixed pipeline.

All tables, protocol and earlier runs: [docs/RESULTS.md](docs/RESULTS.md). Limits: [docs/LIMITATIONS.md](docs/LIMITATIONS.md).

## Live checks

First single runs on 7 Dec 2026 with `config.live.toml` as it was then (the earlier ladder design); traces are committed.

| Input | Result | Trace |
|---|---|---|
| Hindi voice note, 6.7 s (earlier ladder build; the deployed build's 12 notes are in [MEDIA_EVAL.md](docs/MEDIA_EVAL.md)) | Whisper transcribed it in 0.6 s, routed HighRisk, the large tier answered, a second model verified, dose gate found no dose, then the evidence score was too low and the system handed off to the Kisan Call Centre (recorded before `evidence_escalates_only`). ₹0.59, 9.2 s | [`results/live_voice.json`](results/live_voice.json) |
| Tomato leaf photo (earlier ladder build; 12 photos in [MEDIA_EVAL.md](docs/MEDIA_EVAL.md)) | Vision model described it, the cheap tier answered, confidence was low so it escalated, the dose gate blocked an unlabelled dose and kept the diagnosis. ₹0.33, 13.9 s | [`results/live_photo.json`](results/live_photo.json) |

The voice run showed the weakness that led to `evidence_escalates_only`: retrieval found little support for a Hindi-script question, so a verified answer was withheld.

## Quick start

```sh
git clone https://github.com/ayushanand27/SNH-26 && cd SNH-26
cargo run -p kisanroute -- --offline ask "How much imidacloprid per acre for cotton aphids?"   # no key needed
cargo run -p kisanroute -- --offline serve --host 127.0.0.1 --port 8080                        # dashboard at http://127.0.0.1:8080
cargo run -p kisanroute -- --config config.live.toml ask "When should I sow wheat in Bihar?"   # live, needs a key
just reproduce                                                                                 # re-derive committed v5/v5b tables offline, smoke test, link check
```

Offline mode uses canned mock answers: its latency and cost are not live measurements. The `ask` output is the full trace: estimate, graph with a reason per node, every call with tokens, milliseconds and rupees, confidence, dose-gate verdict and stop reason. Add `--json` for JSON. Voice and photo: `ask --audio note.mp3` and `ask --image leaf.jpg`.

More: [docs/REPRODUCE.md](docs/REPRODUCE.md), [docs/CLI.md](docs/CLI.md).

## Use your own provider

The deployed build uses the Velona gateway, but nothing is tied to it. Any OpenAI-compatible endpoint works: copy [`config.custom.example.toml`](config.custom.example.toml), set `base_url`, `api_key_env`, `model` and the prices for each tier, export your key and run. Guide: [docs/PROVIDERS.md](docs/PROVIDERS.md). Only Velona and Groq have been tested.

## Repo layout

```text
crates/core/   pure logic: estimator, graph composer, plan, stop kinds, dose gate, BM25, cost ledger
crates/llm/    model clients, cache, rate limiter, Whisper, vision, offline mock
crates/app/    CLI, DAG executor, experiment runner, axum server and dashboard
data/          frozen splits, dose table, aliases, banned list (raw data is git-ignored)
results/       every committed result and trace
docs/          architecture, results, limits, protocols, guides
scripts/       Python helpers for download and derived analysis
config*.toml   live config, offline reference and frozen experiment configs
```

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

CI also runs cargo-deny and a fuzz smoke test. Contributing: [CONTRIBUTING.md](CONTRIBUTING.md). Security policy: [SECURITY.md](SECURITY.md).

## Models and AI tools

Shipped models: `google/gemini-3.8-flash` (answers) and `deepseek/deepseek-v4.1-flash` (verifier), with `moonshotai/kimi-k3.1-pro` configured but unused live; Whisper and a vision model for voice and photo. Twelve models were called while the project was built, 2,865 calls and ₹312.58 in total; the other models were exploratory only. The list with calls, cost and any committed accuracy is in [docs/MODELS_TRIED.md](docs/MODELS_TRIED.md) (a billing log, not an accuracy table). Every outside dataset, model and service: [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md). AI coding assistants were used during development.

## Documentation

| Doc | What it holds |
|---|---|
| [docs/README.md](docs/README.md) | Index of every document |
| [docs/RESULTS.md](docs/RESULTS.md) | Protocol and all committed results |
| [docs/LIMITATIONS.md](docs/LIMITATIONS.md) | What the project does not show |
| [docs/DOSE_GATE.md](docs/DOSE_GATE.md), [docs/DOSE_EVIDENCE.md](docs/DOSE_EVIDENCE.md) | The safety gate and its label evidence |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/CALCULATIONS.md](docs/CALCULATIONS.md) | Design and every formula |
| [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md) | Each requirement mapped to code and a command |
| [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md), [NOTICE](NOTICE) | Outside models, data and papers |
| [CHANGELOG.md](CHANGELOG.md) | Changes |

## License

MIT, see [LICENSE](LICENSE). Pesticide data comes from the CIB&RC "Major Uses of Pesticides (Insecticides)" list as on 30.09.2026, a government publication marked for guidance, not legal purposes. KisanRoute is a research prototype and not a substitute for an agricultural officer.
