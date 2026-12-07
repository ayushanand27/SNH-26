<div align="center">

# KisanRoute

**A self-optimizing inference router for Indian farmer questions.**
Cheap model when the question is easy. Strong model plus a second checker when it is risky. Never an unchecked pesticide dose.

[![CI](https://github.com/ayushanand27/SNH-26/actions/workflows/ci.yml/badge.svg)](https://github.com/ayushanand27/SNH-26/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/rust-1.97-orange.svg)
![Tests](https://img.shields.io/badge/tests-926%20passing-brightgreen.svg)
![Problem](https://img.shields.io/badge/SNH'26-SNH--AI--02%20NeuroRoute-8A2BE2.svg)

[Live demo](https://kisanroute.proudbeach-00e2b0a0.southeastasia.azurecontainerapps.io) ·
[5-minute demo video](docs/assets/kisanroute-demo.mp4) ·
[Results](docs/RESULTS.md) ·
[Requirement map](REQUIREMENTS_TRACEABILITY.md) ·
[All docs](docs/README.md)

</div>

SpectoV National Hackathon SNH'26, AI track, problem **SNH-AI-02 NeuroRoute**. Team lead Ayush Anand, Manipal University Jaipur.

## Demo

▶ **[Watch the 5-minute demo video](docs/assets/kisanroute-demo.mp4)**

The video shows one easy question, one moderate question, one pesticide-dose question that ends at the Kisan Call Centre number, a Hindi voice note and a leaf photo. Shot list: [docs/DEMO_SCRIPT.md](docs/DEMO_SCRIPT.md).

## Why this exists

Most AI systems run one fixed pipeline: input, one model, output. A simple question wastes a big model. A risky one gets too little care. In farm advice the cost of a wrong answer is uneven: "when do I sow wheat?" is cheap to get slightly wrong, "how much imidacloprid per acre?" can burn a crop or poison a person.

NeuroRoute asks for a system that designs its own path for each input. KisanRoute does that in Rust:

```text
Input → Complexity Estimator → Model/Tool Graph → Execution → Confidence Check → Escalation or Stop
```

## What it does

| | |
|---|---|
| **Estimates risk** | Rule-based estimator (features, score, reasons) puts every question on one of three routes: Easy, Moderate, HighRisk. Any pesticide or dose forces HighRisk. |
| **Builds a graph per question** | A composer picks a legal node graph from a closed set (retrieve, answer, verify, evidence check, dose gate, stop) under a rupee cap. Hard rules are enforced in code and the trace says why each node was kept or pruned. |
| **Runs three models from three families** | T1 `deepseek-v4.1-flash`, T2 `gemini-3.8-flash`, T3 `kimi-k3.1-pro`, plus Whisper for voice and a vision model for photos. |
| **Tracks cost and latency** | Every call is priced in rupees before it is made. A per-question cap (₹4) and a daily cap (₹150) are hard stops. |
| **Escalates or stops** | Low confidence moves one tier up if budget remains, otherwise the answer is withheld and the farmer is handed to the Kisan Call Centre, 1800-180-1551. |
| **Gates every dose** | No pesticide dose is shown unless a human-checked label row allows it. 40 of 44 table rows are checked against the CIB&RC list of 30.09.2026; the other 4 fail closed. |

```mermaid
flowchart TD
    IN[Question, voice or photo] --> MEDIA[Whisper or vision model<br/>reads it into text]
    MEDIA --> CE[Complexity estimator<br/>score, route, reasons]
    IN --> CE
    CE --> GG[Graph composer<br/>legal graph under the rupee cap]
    GG --> EX[Executor<br/>retrieve, answer, verify, evidence check]
    EX --> CC{Confidence check}
    CC -->|low, budget left| ESC[Escalate one tier]
    ESC --> EX
    CC -->|ok| DG[Dose gate<br/>label table + unit conversion]
    CC -->|low, no budget| KCC
    DG -->|blocked| KCC[Hand off to Kisan Call Centre<br/>1800-180-1551]
    DG -->|allowed or no dose| OUT[Answer + trace + cost log]
```

Details: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), routes and prices: [docs/MODELS.md](docs/MODELS.md).

## Problem statement checklist

| Required by the problem statement | Where | Status |
|---|---|---|
| Complexity estimator | `crates/core/src/estimator.rs` | Done |
| Model/tool graph generation | `crates/core/src/graph.rs`, `plan.rs` | Done: composer over a closed node set, no LLM planner |
| Execution | `crates/app/src/executor.rs` | Done |
| Confidence estimation | `crates/core/src/confidence.rs`, `safety.rs` | Done: cross-model verifier or recheck, dose gate, evidence score. Evidence only escalates in the live config, because on dev it barely separates right from wrong (AUC 0.46 to 0.67, [docs/EVIDENCE_SIGNAL.md](docs/EVIDENCE_SIGNAL.md)). Not calibrated on a farmer set |
| Automatic escalation and termination | `executor.rs`, `guard.rs` | Done, with a recorded `stop_reason` per question |
| Model, retrieval, vision/audio, tool, verifier, budget, stop decisions | graph decisions in every trace | Done |
| At least 3 models/components | 3 LLM tiers, BM25 retrieval, evidence check, dose gate, Whisper, vision model | Done |
| Cost and latency tracking | `crates/core/src/cost.rs` | Done |
| Voice and photo input | `crates/llm/src/whisper.rs`, `vision.rs` | Run live once each on 7 Dec 2026 (see [Live checks](#live-checks)) |
| External tools | BM25 retrieval, dose gate, label lookup | Deterministic local tools; no external API tool. Retrieval uses the first 20,000 cleaned KCC answers when `data/raw/kcc_raw.jsonl` is present (local runs and experiments). The public demo container has no KCC corpus (its source has no stated licence, see [docs/LIMITATIONS.md](docs/LIMITATIONS.md)), so there BM25 runs over the dose label table instead; the trace note says which |
| Measurable improvement over a fixed pipeline | [docs/RESULTS.md](docs/RESULTS.md) | **Not shown on accuracy.** Shown on safety and cost, see below |

Every row mapped to code, tests and evidence: [REQUIREMENTS_TRACEABILITY.md](REQUIREMENTS_TRACEABILITY.md) and [docs/PS_ALIGNMENT.md](docs/PS_ALIGNMENT.md).

## Results at a glance

Held-out split test_v5, n = 183 exam-style questions, three-model ladder. Source: [`results/experiment_v5/derived.md`](results/experiment_v5/derived.md). *(derived)* rows apply the dose gate to stored answers.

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
- The router's real gains are the hard rupee cap, the fail-closed hand-off and a cheap Easy route (about ₹0.04 against ₹0.25 per question, n = 61, inside the confidence intervals).
- Refusals are not selective: fixed T3 was right on 78.1% of the questions the run 2 router refused. Dev data shows why: the evidence score that drove most refusals barely separates right from wrong answers ([docs/EVIDENCE_SIGNAL.md](docs/EVIDENCE_SIGNAL.md)). The live config now uses evidence only to escalate (`evidence_escalates_only`) and answers HighRisk on the tier with the best dev accuracy (Gemini, verified by DeepSeek; DECISIONS D47). These changes have **not** been measured on a held-out split.

All tables, protocol and earlier runs: [docs/RESULTS.md](docs/RESULTS.md). Limits: [docs/LIMITATIONS.md](docs/LIMITATIONS.md).

## Live checks

Run on 7 Dec 2026 with `config.live.toml`; traces are committed.

| Input | Result | Trace |
|---|---|---|
| Hindi voice note, 6.7 s | Whisper read it correctly in 0.6 s, routed HighRisk, T3 answered, T2 verified, dose gate found no dose, then the evidence score was too low and the system handed off to the Kisan Call Centre (recorded before `evidence_escalates_only`). ₹0.59, 9.2 s | [`results/live_voice.json`](results/live_voice.json) |
| Tomato leaf photo | Vision model described it, T1 answered, confidence was low so it escalated to T2, the dose gate blocked an unlabelled dose and kept the diagnosis. ₹0.33, 13.9 s | [`results/live_photo.json`](results/live_photo.json) |

The voice run showed the weakness that led to `evidence_escalates_only`: retrieval found little support for a Hindi-script question, so a verified answer was withheld.

## Quick start

```sh
git clone https://github.com/ayushanand27/SNH-26 && cd SNH-26
cargo run -p kisanroute -- --offline ask "How much imidacloprid per acre for cotton aphids?"   # no key needed
cargo run -p kisanroute -- --offline serve --host 127.0.0.1 --port 8080                        # dashboard at http://127.0.0.1:8080
cargo run -p kisanroute -- --config config.live.toml ask "When should I sow wheat in Bihar?"   # live, needs a key
just reproduce                                                                                 # re-derive committed v5/v5b tables offline + smoke test
```

Offline mode uses canned mock answers: its latency and cost are not live measurements. The `ask` output is the full trace: estimate, graph with a reason per node, every call with tokens, milliseconds and rupees, confidence, dose-gate verdict and stop reason. Add `--json` for JSON. Voice and photo: `ask --audio note.mp3` and `ask --image leaf.jpg`.

More: [docs/REPRODUCE.md](docs/REPRODUCE.md), [docs/CLI.md](docs/CLI.md).

## Use your own provider

The deployed build uses the Velona gateway, but nothing is tied to it. Any OpenAI-compatible endpoint works: copy [`config.custom.example.toml`](config.custom.example.toml), set `base_url`, `api_key_env`, `model` and the prices for each tier, export your key and run. Guide: [docs/PROVIDERS.md](docs/PROVIDERS.md). Only Velona and Groq have been tested.

## Repo layout

```text
crates/core/   pure logic: estimator, graph composer, plan, confidence, dose gate, BM25, cost ledger
crates/llm/    model clients, cache, rate limiter, Whisper, vision, offline mock
crates/app/    CLI, DAG executor, experiment runner, axum server and dashboard
data/          frozen splits, dose table, aliases, banned list (raw data is git-ignored)
results/       every committed result and trace
docs/          architecture, results, limits, protocols, guides
scripts/       Python helpers for download and derived analysis
config*.toml   live ladder, offline reference and experiment configs
```

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo nextest run          # 926 tests
```

CI also runs cargo-deny and a fuzz smoke test. Contributing: [CONTRIBUTING.md](CONTRIBUTING.md). Security policy: [SECURITY.md](SECURITY.md).

## Documentation

| Doc | What it holds |
|---|---|
| [docs/README.md](docs/README.md) | Index of every document |
| [docs/RESULTS.md](docs/RESULTS.md) | Protocol and all committed results |
| [docs/LIMITATIONS.md](docs/LIMITATIONS.md) | What the project does not show |
| [docs/DOSE_GATE.md](docs/DOSE_GATE.md), [docs/DOSE_EVIDENCE.md](docs/DOSE_EVIDENCE.md) | The safety gate and its label evidence |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/CALCULATIONS.md](docs/CALCULATIONS.md) | Design and every formula |
| [docs/JUDGES.md](docs/JUDGES.md) | Short read for evaluators |
| [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md), [NOTICE](NOTICE) | Outside models, data and papers |
| [CHANGELOG.md](CHANGELOG.md) | Changes |

## License

MIT, see [LICENSE](LICENSE). Pesticide data comes from the CIB&RC "Major Uses of Pesticides (Insecticides)" list as on 30.09.2026, a government publication marked for guidance, not legal purposes. KisanRoute is a research prototype and not a substitute for an agricultural officer.
