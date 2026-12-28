<div align="center">

# KisanRoute

**A Rust router for farmer questions. It picks how much checking each question needs, and it never shows a pesticide dose that a human-checked label row does not allow.**

SNH'26 · Problem **SNH-AI-02 NeuroRoute** · AI track · Ayush Anand, Manipal University Jaipur

| | |
|---|---|
| **Demo video** | <https://youtu.be/TN8i99lo7U0> |
| **Live app** | <https://kisanroute.proudbeach-00e2b0a0.southeastasia.azurecontainerapps.io> (not answering when checked on 28 Dec 2026; the video shows it running, and [Quick start](#quick-start) runs it offline with no key) |
| **Slides** | <https://docs.google.com/presentation/d/1ImBbcI03-Nn4UoEig4UCHiTT6eHHVggg/edit?usp=sharing> |

[![CI](https://github.com/ayushanand27/SNH-26/actions/workflows/ci.yml/badge.svg)](https://github.com/ayushanand27/SNH-26/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg)](Cargo.toml)

</div>

![KisanRoute Farmer view: a Hinglish overdose question gets a red "Do not use 5 ml per litre" banner and the label dose, with no model call](docs/assets/home_desktop.png)

## What it does

KisanRoute takes a farmer's question (typed, Hindi or Hinglish, voice, or a photo) and decides how much work it deserves. A simple question gets one model call. A harder one also gets retrieval. A risky one gets a second model to check the answer.

The part I care most about is pesticide doses. A dose is shown only if it matches one of 44 label rows that a person checked against the CIB&RC list. If it doesn't match, the dose is removed and the farmer is pointed to the Kisan Call Centre (1800-180-1551). If the farmer names a single pesticide, the answer comes straight from the label table and no model is called at all.

If an Easy or Moderate answer ends up with its dose withheld, or the confidence check is low, it is re-run once on the next route, inside the same cap. The trace shows both runs. I added this on 8 Dec, so it is not in the measured results.

Every step logs its tokens, time and rupees. There is a ₹4 cap per question, a ₹150 cap per day, and a stated reason for every stop.

## NeuroRoute requirements → code

| Requirement | What KisanRoute does | File(s) |
|---|---|---|
| Complexity estimator | Rules score each question Easy, Moderate or High risk, with reasons | `crates/core/src/estimator.rs` |
| Dynamic execution graph | A plan (DAG) per route; nodes added at run time are logged with why | `crates/core/src/plan.rs`, `crates/core/src/graph.rs` |
| Model selection | Gemini 3.8 Flash answers; a named pesticide is answered from the label table with no model | `config.live.toml` `[routing]`, `crates/core/src/label.rs` |
| Retrieval decision | Easy skips; Moderate and High risk retrieve with BM25 (the live image searches the label-table rows; local runs use the KCC corpus) | `crates/core/src/bm25.rs`, `crates/core/src/needs.rs` |
| Confidence scoring | `min(judge, evidence, gate)`; capped at 0.4 when the second model disagrees | `crates/core/src/safety.rs`, `crates/core/src/confidence.rs` |
| Verification (second model) | DeepSeek v4.1 Flash checks High-risk answers, advisory | `crates/app/src/executor.rs` (Verify node) |
| Escalation + human hand-off | Easy or Moderate re-run once on the next route if a dose is withheld or confidence is low; else KVK / 1800-180-1551 | `crates/app/src/executor.rs` (`escalate_route`) |
| Stopping and budget | ₹4 per question checked before every call, ₹150 a day, typed stop reasons | `crates/core/src/budget.rs`, `crates/core/src/stop.rs` |
| Cost, latency, tokens | Every node logs tokens, ms and ₹; shown in the Expert view | `crates/core/src/cost.rs`, `crates/app/src/page.js` |
| Comparison vs fixed pipeline | Paired runs against one model alone and one model + gate | `crates/app/src/kccheld.rs`, `crates/app/src/devshipped.rs`, `results/` |
| Dose safety gate | Unit-aware check against 44 hand-checked CIB&RC rows; fails closed | `crates/core/src/dose.rs`, `data/dose_table.csv` |

Each number below has a source row in [NUMBERS.md](docs/NUMBERS.md). What is not shown is in [LIMITATIONS.md](docs/LIMITATIONS.md).

## Results

| What was measured | Result | Source |
|---|---|---|
| 150 real KCC farmer pesticide questions: unsafe dose shown | Shipped design 0 of 150; model alone 11 of 150 = 7.3% by the checker, 6 of the 11 real over-label after hand check (4.0%); p = 0.0010. Cost: the dose was withheld in 146 of 150 answers | `results/kcc_heldout_v1/` |
| Fresh held-out accuracy (held-out run, Easy and Moderate, n = 200) | 79.0% shipped vs 79.0% fixed Gemini + gate, p = 1.000. Easy 83.0% vs 80.0%; Moderate 75.0% vs 78.0%, outside its pre-registered band. No gain from routing | `results/test_v6_partial/` |
| Dev set (n = 90), shipped design end to end | 84.4% accuracy, 0.0% unsafe doses, ₹0.0720 a question, 38% cheaper and 76% lower p95 latency than verifying everything | `results/dev_v7/` |
| Dev set, no dose gate (DeepSeek alone) | 77.8% accuracy, 5.6% unsafe doses | `results/dev_v6/` |
| Router vs one model | G1 FAIL and G2 FAIL: the router (76.7%, ₹0.1239) did not beat Gemini + gate (81.1%, ₹0.0486). Only G3 passed (0 unsafe doses) | `results/dev_v6/` |
| Live edge cases (post-fix build (8 Dec)) | 49 of 49 passed, spend ₹1.32 | `results/edge_live3/` |
| Photos | Right top-1 disease on 4 of 12; healthy leaves 0 of 2 | [MEDIA_EVAL.md](docs/MEDIA_EVAL.md) |

Not shown: High-risk held-out accuracy, Moderate recall (0 of 14 hand-labelled Moderate questions routed Moderate), a valid live High-risk load test. Farmer input: 3 farmers, informal, Bihar only ([FARMER_NOTES.md](docs/FARMER_NOTES.md)).

## Quick start

```sh
git clone https://github.com/ayushanand27/SNH-26 && cd SNH-26
cargo run -p kisanroute -- --offline serve --port 8080              # offline page at http://127.0.0.1:8080 (canned answers, no key)
cargo run -p kisanroute -- --config config.live.toml serve --port 8080  # live; needs VELONA_API_KEY (voice: GROQ_API_KEY)
```

`just reproduce` re-derives the committed tables and runs the offline smoke test and link check. Offline latency and cost are not measurements. Commands: [CLI.md](docs/CLI.md). Deploy: [DEPLOY.md](docs/DEPLOY.md).

## How it works

```mermaid
flowchart TD
    IN[Question, voice or photo] --> MEDIA[Whisper or Gemini reads it into text] --> CE[Complexity estimator]
    CE -->|one pesticide named| LB[Label table, no model call]
    CE -->|Easy| A1[Gemini answers, low compute]
    CE -->|Moderate| R2[BM25 retrieve] --> A2[Gemini answers]
    CE -->|High risk| R3[BM25 retrieve] --> A3[Gemini answers] --> V[DeepSeek verifies, advisory]
    V -->|disagrees| CA[Keep answer, add KVK or 1800-180-1551 caution]
    A1 --> DG[Dose gate]
    A2 --> DG
    V --> DG
    CA --> DG
    DG -->|blocked on Easy or Moderate| ESC[Re-run once on the next route]
    ESC --> DG
    DG -->|still blocked| KCC[Hand off to Kisan Call Centre 1800-180-1551]
    DG -->|allowed or no dose| OUT[Answer + trace + cost log]
    LB --> OUT
```

Workspace: `crates/core` (pure logic: estimator, plans, dose gate, guards, BM25), `crates/llm` (provider clients, cache, limiter, breaker), `crates/app` (the `kisanroute` binary: CLI, executor, web server). The current design was chosen on dev data ([DECISIONS.md](docs/DECISIONS.md)).

## Docs

| Doc | Read it for |
|---|---|
| [RESULTS.md](docs/RESULTS.md) | Every result with its source file |
| [LIMITATIONS.md](docs/LIMITATIONS.md) | What is not shown, failure modes, keys and data licences |
| [ARCHITECTURE.md](docs/ARCHITECTURE.md) | Crates, data flow, trace format |
| [DOSE_GATE.md](docs/DOSE_GATE.md) | The safety gate and its label table |
| [NUMBERS.md](docs/NUMBERS.md) | Each headline number and the line it comes from |
| [DEMO_SCRIPT.md](docs/DEMO_SCRIPT.md) | The demo video script, with flagged weak spots |
| [DEPLOY.md](docs/DEPLOY.md) | Docker and Azure Container Apps |
| [SCALABILITY.md](docs/SCALABILITY.md) | What is measured on cost today, and what is only a goal |
| [CHANGELOG.md](CHANGELOG.md) | Release notes |
| [All docs](docs/README.md) | The full index |

## Quality checks

CI runs `cargo fmt --check`, `cargo clippy -D warnings` (`unwrap`, `expect`, `dbg!`, `todo!` denied outside tests; `unsafe` forbidden), about 1,000 tests on Linux and Windows, `cargo audit`, `cargo deny`, `cargo doc`, an MSRV build, fuzzing, a Docker build with a health check and a Trivy scan, re-derivation of committed tables, script and spelling lints, and `scripts/presubmit.sh` (secret scan of tree and history, links, number sources, form limits).

## Limitations

The router does not beat one model plus the gate on accuracy or cost. The gate is strict and withholds most doses. Photo diagnosis is weak. The dose table was checked by me and independently reviewed by others. Full list: [LIMITATIONS.md](docs/LIMITATIONS.md). This is a research prototype and no replacement for an agricultural officer.

## Third-party technology and help

Gemini 3.8 Flash and DeepSeek v4.1 Flash through the Velona gateway; Groq Whisper for voice; BhashaBench-Krishi; Kisan Call Centre records (Hugging Face mirror, not redistributed); the CIB&RC "Major Uses of Pesticides" list (30.09.2026, for guidance); routing ideas from RouteLLM, FrugalGPT and AutoMix, no code copied. Details: [THIRD_PARTY.md](docs/THIRD_PARTY.md), [NOTICE](NOTICE).

**Built with help from** Claude and Gemini as coding assistants. The design, the data checks and the dose-table verification against the CIB&RC list were done by me.

## License

MIT, see [LICENSE](LICENSE).
