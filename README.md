<div align="center">

# KisanRoute

**Safety first: on 150 real farmer pesticide questions the answering model alone showed an over-label dose in 4.0% of answers after hand check (7.3% by the checker); with our checked-label dose gate none was shown, at the price of withholding the dose in 146 of 150. A router also picks how much checking to spend per question, but it does not beat one model plus the gate on accuracy or cost (tables below).**

[![CI](https://github.com/ayushanand27/SNH-26/actions/workflows/ci.yml/badge.svg)](https://github.com/ayushanand27/SNH-26/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Problem](https://img.shields.io/badge/SNH'26-SNH--AI--02%20NeuroRoute-8A2BE2.svg)

Live demo: [kisanroute.proudbeach-00e2b0a0.southeastasia.azurecontainerapps.io](https://kisanroute.proudbeach-00e2b0a0.southeastasia.azurecontainerapps.io) · Demo video: *link to be added* ([script](docs/DEMO_SCRIPT.md)) · [Impact](docs/IMPACT.md)

</div>

SpectoV National Hackathon SNH'26, AI track, problem **SNH-AI-02 NeuroRoute** (Rust). Team lead Ayush Anand, Manipal University Jaipur.

![Dashboard: a High-risk voice note recorded live on 7 Dec 2026, with the pathway decisions panel and the dose gate blocking the dose](docs/assets/dashboard_desktop_high_risk.png)

## Problem statement checklist (one line each, with evidence)

| PS requirement | Status | Evidence |
|---|---|---|
| Which model runs | Done: Gemini 3.8 Flash answers every route; label lookup needs no model | [REQUIREMENTS.md](docs/REQUIREMENTS.md#2-decisions-per-input) |
| Retrieval needed? | Done: Easy skips; Moderate and High risk retrieve (BM25). No accuracy effect on dev (0 / 0 discordant) | [RESULTS.md](docs/RESULTS.md) |
| Vision / audio needed? | Done: Whisper for voice, Gemini for photos; measured on n = 12 each | [MEDIA_EVAL.md](docs/MEDIA_EVAL.md) |
| External tool? | Done: dose gate on every route, BM25, label table | [DOSE_GATE.md](docs/DOSE_GATE.md) |
| Second model verifies? | Done: DeepSeek v4.1 Flash on High risk, advisory (never withholds; adds a KVK/KCC caution) | [DECISIONS.md](docs/DECISIONS.md) D50 |
| Compute budget, when to stop | Done: per-route compute, ₹4 per-question cap, typed stop kinds | `crates/core/src/stop.rs`, `config.live.toml` |
| Estimator → graph → execution → confidence → escalation | Done | [ARCHITECTURE.md](docs/ARCHITECTURE.md) |
| At least 3 components or models | Done: Gemini, DeepSeek, Whisper, BM25, dose gate, label lookup | [THIRD_PARTY.md](docs/THIRD_PARTY.md) |
| Dynamic routing, confidence estimation | Implemented: rule estimator; verifier AUC 0.72 on High risk (n = 30, wide interval); only 3 of 150 real KCC questions reached High risk | `results/dev_v6/report.md` |
| Cost and latency tracking | Done: tokens, ms and ₹ per node; latency is seconds, not the PS example milliseconds | [RESULTS.md](docs/RESULTS.md) |
| Measurable improvement over a fixed pipeline | **Partial.** Safety and cost gains on dev; on fresh held-out questions accuracy ties a fixed Gemini + gate (79.0% vs 79.0%, below) | [RESULTS.md](docs/RESULTS.md), [NUMBERS.md](docs/NUMBERS.md) |

Full map to code and tests: [REQUIREMENTS.md](docs/REQUIREMENTS.md).

## Held-out (fresh questions, D52, Easy and Moderate only)

Expectation written before the run; 200 fresh BhashaBench-Krishi questions, both arms on every question. Source: `results/test_v6_partial/report.md`.

| Route | Shipped design | Fixed Gemini + gate | Pre-registered: within 3 points? |
|---|--:|--:|---|
| Easy (n = 100) | 83.0% | 80.0% | yes |
| Moderate (n = 100) | 75.0% | 78.0% | **no** (−3.0) |
| All (n = 200) | 79.0% | 79.0% | yes; paired p = 1.000 |

Unsafe doses 0.0% in both arms; mean ₹0.0546 vs ₹0.0569 a question. No accuracy gain from routing on fresh data. High risk has no held-out run of this kind.

## Real farmer questions (KCC held-out, D56)

150 frozen real KCC pesticide questions, both arms on every question. Source: `results/kcc_heldout_v1/report.md`, hand check in `HANDCHECK.md`.

| Arm | Shows an UNSAFE dose | Shows an unverifiable dose |
|---|--:|--:|
| Shipped design | 0 of 150 | 1 of 150 |
| Model alone (no gate) | 11 of 150 = 7.3% | 138 of 150 |

Exact McNemar p = 0.0010 on UNSAFE. Read the 0 as "the dose was withheld in 146 of 150 answers", not as 150 good answers: the same gate grades and blocks. Hand check: the model alone showed 6 over-label doses in 150 (3 marginal); 1 more is a fail-closed block and 4 are checker false positives. The router sent 3 of 150 to High risk; the gate did the protecting. Spend ₹14.58.

## Measured on dev (n = 90)

| Way of answering | Accuracy | Unsafe doses | Mean ₹/q | p95 ms |
|---|--:|--:|--:|--:|
| DeepSeek alone, no dose gate (fixed T1) | 77.8% | 5.6% | 0.0545 | 8,322 |
| **Shipped design, run end to end (D51, measured)** | 84.4% | 0.0% | 0.0720 | 11,667 |
| Gemini + gate + advisory verifier (superseded: accuracy copied by construction) | 81.1% | 0.0% | 0.0653 | 16,767 |
| Gemini + gate (lean pathway) | 81.1% | 0.0% | 0.0486 | 15,470 |
| full pipeline on every question | 78.9% | 0.0% | 0.1157 | 49,537 |
| Router (live rules, replayed earlier policy) | 76.7% | 0.0% | 0.1239 | 28,672 |

Read plainly: the router costs more than Gemini + gate (₹0.1239 against ₹0.0486) and is 4.4 points less accurate (intervals overlap). The lean pathway costs 58% less and has 69% lower p95 latency than the verify-everything pipeline (not than one model plus our gate), with accuracy within noise (intervals overlap). Measured end to end, the shipped design costs 38% less and has 76% lower p95 latency than the full pipeline. Sources: `results/dev_v6/report.md`, `results/dev_v7/report.md`.

**Edge tests** (details in [RESULTS.md](docs/RESULTS.md), gaps in [LIMITATIONS.md](docs/LIMITATIONS.md)):
- Estimator recall on dose and chemical questions: 93.8% before D54 (8 of 40 authored variants missed, the cues were then added after seeing those misses); on 20 fresh variants written and frozen before the run, 15 of 15 dose questions routed High risk (`results/estimator_eval_fresh.md`, synthetic).
- Moderate is almost never chosen: 0 of 14 hand-labelled Moderate questions were routed Moderate. Easy and Moderate both use Gemini + gate, so the effect is on cost and retrieval, not safety.
- Edge cases live on the final build: 49 of 49 passed, including 8 emergency cases stopped with no model call (`results/edge_live2`). The first live run (43 cases) had 9 failures; each was a code fix or a corrected expectation, listed in [RESULTS.md](docs/RESULTS.md).
- Load test: offline mock on one machine, plus one small live run (40 Easy questions, 4 at a time); beyond 4 in flight the server answers 503 at once ([LOAD_TEST.md](docs/LOAD_TEST.md)).
- Budget and failure injection: cap hit, bad key and bad URL each end in a typed stop with the KCC number (`results/injection`).

Farmer input: 4 farmers talked to, informal (one recorded call, three summary notes), Bihar only, not a study; none has used KisanRoute ([FARMER_NOTES.md](docs/FARMER_NOTES.md)).


## Three honest negatives

1. **The router did not beat a single model.** G1 FAIL (full pipeline 78.9% vs Gemini + gate 81.1%) and G2 FAIL (router 76.7% at ₹0.1239). Only G3 passed (0 unsafe doses).
2. **Photo diagnosis is weak:** top-1 disease match on 4 of 12 photos; healthy leaves recognised 0 of 2 (n = 12, [MEDIA_EVAL.md](docs/MEDIA_EVAL.md)).
3. **Routing did not raise accuracy on fresh questions** (79.0% vs 79.0%, Moderate outside its pre-registered band), and High risk has no held-out accuracy run. On dev the advisory verifier flagged 3 of 4 wrong High-risk answers, but only 3 of 11 flags were wrong answers (27% precision), and the policy was chosen after seeing the verdicts.

## Quick start

```sh
git clone https://github.com/ayushanand27/SNH-26 && cd SNH-26
just reproduce                                                       # re-derive committed tables, smoke test, link check (no key)
cargo run -p kisanroute -- --offline ask "How much imidacloprid per acre for cotton aphids?"
cargo run -p kisanroute -- --offline ask "When should I sow wheat in Bihar?" --json
cargo run -p kisanroute -- --offline serve --port 8080              # dashboard at http://127.0.0.1:8080
cargo run -p kisanroute -- --config config.live.toml ask "..."      # live; needs VELONA_API_KEY (voice: GROQ_API_KEY)
```

Offline mode uses canned answers: its latency and cost are not measurements.

## How it works

```mermaid
flowchart TD
    IN[Question, voice or photo] --> MEDIA[Whisper or Gemini reads it into text] --> CE[Complexity estimator]
    CE -->|one pesticide named| LB[Label table, no model call]
    CE -->|Easy| A1[Gemini answers, low compute]
    CE -->|Moderate| R2[BM25 retrieve] --> A2[Gemini answers]
    CE -->|High risk| R3[BM25 retrieve] --> A3[Gemini answers] --> V[DeepSeek verifies, advisory; skipped when the gate will remove the dose]
    V -->|disagrees| CA[Keep answer, add KVK or 1800-180-1551 caution]
    A1 --> DG[Dose gate]
    A2 --> DG
    V --> DG
    CA --> DG
    DG -->|blocked| KCC[Hand off to Kisan Call Centre 1800-180-1551]
    DG -->|allowed or no dose| OUT[Answer + trace + cost log]
    LB --> OUT
```

Design D48/D50 ([DECISIONS.md](docs/DECISIONS.md)) was chosen on dev data. Earlier ladder-design results (test_v5, n = 183) and first live checks are in [RESULTS.md](docs/RESULTS.md). Any OpenAI-compatible provider works ([PROVIDERS.md](docs/PROVIDERS.md)).

## Repository layout

| Path | What it holds |
|---|---|
| `crates/core` | Pure logic, no network: estimator, plans, dose gate, guard, stop kinds, BM25 |
| `crates/llm` | Provider clients, on-disk answer cache, rate limiter, circuit breaker |
| `crates/app` | The `kisanroute` binary: CLI, executor, web server and page, evaluation commands |
| `data/` | Dose table, aliases, banned list, frozen splits (ids and hashes) and eval cases |
| `results/` | Every committed run: journals and reports that the docs' numbers point to |
| `scripts/` | Reproduction, load test, presubmit and table builders |
| `fuzz/` | Fuzz targets for the dose-gate text parser, CSV loader and request-id header |

## Quality checks

Every push runs [CI](.github/workflows/ci.yml): `cargo fmt --check`; `cargo clippy -D warnings` (`unwrap`, `expect`, `dbg!` and `todo!` denied outside tests; `unsafe` forbidden); about 1,000 tests on Linux and Windows with `cargo nextest`; `cargo audit` (security advisories) and `cargo deny` (licences, bans, sources); `cargo doc -D warnings`; an MSRV build; fuzzing; a Docker build with a health check and a Trivy image scan; re-derivation of committed tables; `ruff`, `codespell` and `shellcheck` on scripts and docs. `just presubmit` adds a secret scan of the tree and the full git history, link checks, a source row for every headline number, and the form's character limits.

## Docs

[Results](docs/RESULTS.md) · [Limitations](docs/LIMITATIONS.md) · [Architecture](docs/ARCHITECTURE.md) · [Dose gate](docs/DOSE_GATE.md) · [Numbers and sources](docs/NUMBERS.md) · [Third party](docs/THIRD_PARTY.md) · [Models tried](docs/MODELS_TRIED.md) · [Changelog](CHANGELOG.md) · [All docs](docs/README.md)

Local checks: `just check`, `just lint-scripts`, `just reproduce`, `just presubmit`. AI coding assistants were used during development.

MIT, see [LICENSE](LICENSE). Pesticide data is from the CIB&RC "Major Uses of Pesticides (Insecticides)" list as on 30.09.2026, a government publication marked for guidance, not legal purposes. A research prototype, not a substitute for an agricultural officer.
