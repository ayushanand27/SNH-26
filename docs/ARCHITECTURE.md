# KisanRoute architecture

## Overview

KisanRoute answers farmer questions. For each question it decides how much computation to spend: which model, whether to retrieve, whether to verify, whether to check a pesticide dose, and when to stop. Every model call is priced in INR and logged.

The pipeline follows the NeuroRoute required architecture:

```text
Input → Complexity Estimator → Model/Tool Graph Generation → Execution → Confidence Check → Escalation/Termination
```

## Crates

The repo is a Cargo workspace with three crates. Each crate has one job.

| Crate | Path | Job | Async? | Network? |
|-------|------|-----|--------|----------|
| `kisanroute-core` | `crates/core` | All decision logic and maths: config, cost, data, BM25, dose gate, estimator, plan, confidence, eval | No | No |
| `kisanroute-llm` | `crates/llm` | Talking to model APIs: Groq, DeepSeek and OpenAI-compatible clients, disk cache, rate limiting, retries, offline mock | Yes | Yes |
| `kisanroute` | `crates/app` | The binary: CLI commands, DAG executor, HTTP server (axum) | Yes | Yes |

Why split it this way:

| Point |
|---|
| Core has no network and no async, so its tests run in seconds and are fully repeatable. Every number in the README can be checked against a test there. |
| The LLM crate hides the provider behind one trait (`LlmClient`). Tests and the offline demo swap in `MockClient`. |
| The app is thin. It wires core and llm together. Logic that can be tested lives in core. |

## Modules in `kisanroute-core`

| Module | Responsibility | Key items |
|--------|----------------|-----------|
| `config` | Read `config.toml` and API keys into one checked `Settings` | `load`, `Settings::validate`, `Tier` |
| `cost` | Price each call in USD and INR, append to the JSONL call log, summarise per tier | `cost_usd`, `CallRecord`, `CallLog`, `summarise`, `percentile` |
| `data` | Normalise BhashaBench-Krishi MCQs and KCC rows, make the frozen dev/test split, build the retrieval corpus | `normalise_mcq`, `stratified_split`, `clean_kcc_rows`, `build_corpus`, `sha256_file` |
| `bm25` | Keyword retrieval over the KCC corpus | `Bm25Index::build`, `search`, `tokenize` |
| `dose` | Find doses in an answer, convert units, check against the label table | `DoseGate::check`, `Verdict`, `GateOutcome` |
| `estimator` | Turn a question into features, a score and a route | `estimate`, `Route`, `Features` |
| `plan` | Build the DAG for a route, order it, set a budget | `plan_for`, `escalation_ladder`, `Plan::topo_order` |
| `confidence` | Parse the answer letter, vote over samples, decide to escalate | `parse_letter`, `vote`, `should_escalate` |
| `eval` | Replay policies over stored outputs; accuracy, CIs, ECE, Pareto | `simulate`, `bootstrap_ci`, `ece`, `pareto_front` |

Full signatures are in `docs/INTERFACES.md`.

## Modules in `kisanroute-llm`

| Item | Responsibility |
|------|----------------|
| `LlmClient` trait | One method, `chat`. Native `async fn` in trait, no `async_trait` macro |
| `GroqClient` | OpenAI-compatible chat calls to Groq with one shared `reqwest::Client` and timeouts |
| `CachedClient<C>` | Saves each response to disk under a key made from the request. A repeat call costs nothing |
| `RateLimited<C>` | Paces requests per model to the free-tier limits; retries 429 and 5xx with exponential backoff and jitter; honours `Retry-After` |
| `MockClient` | Offline answers: a letter for MCQ prompts, a dose sentence for pesticide questions. Used by tests and `--offline` |
| `LlmError` | `Http`, `Timeout`, `Transport`, `Decode`, `RateLimited`, with helpers such as `is_retryable` |

The wrappers stack around the real client, for example `CachedClient<RateLimited<GroqClient>>`, so a cached answer returns before any pacing or network call. The exact order is set in `crates/app`; check there.

## The app (`kisanroute`)

CLI commands (see `docs/INTERFACES.md`):

| Command | What it does |
|---------|--------------|
| `ask "<question>" [--offline]` | Run one question through the full pipeline and print the trace |
| `smoke` | One tiny live call per tier to check keys and model ids |
| `prep` | Read raw downloads, normalise, freeze the dev/test split, record sha256 |
| `run-tiers --split dev\|test [--offline]` | Run every tier on every question once and store the outputs |
| `eval` | Replay all policies over stored outputs and write results tables |
| `serve [--port 8080] [--offline]` | HTTP API for the demo page |

The executor (`executor.rs`) takes a `Plan`, walks it in topological order, and runs each node.

## Data flow for one question

Live design (`config.live.toml`): one model answers, the router decides everything around it.

```mermaid
flowchart TD
    Q[Question: text, voice or photo] --> E[Complexity estimator<br/>estimator.rs]
    E -->|one pesticide named| LB[Label lookup<br/>label.rs, no model call]
    E -->|Easy| A1[Gemini answers]
    E -->|Moderate| R2[BM25 retrieve] --> A2[Gemini answers]
    E -->|High risk| R3[BM25 retrieve] --> A3[Gemini answers] --> V[DeepSeek verifies<br/>advisory]
    V -->|disagrees| C[Keep answer, add KVK / 1800-180-1551 caution]
    A1 --> D[Dose gate<br/>dose.rs]
    A2 --> D
    V --> D
    C --> D
    D -->|blocked on Easy or Moderate| ESC[Re-run once on the next route]
    ESC --> D
    D -->|still blocked| H[Remove dose, hand off to Kisan Call Centre]
    D -->|allowed or no dose| S[Answer + trace]
    H --> S
    LB --> S
    S --> L[(Log per node: tokens, ms, rupees, stop reason)]
```

Step by step:

1. Estimate. `estimate_with(question, cutoffs)` returns features, a score, a route and plain-English reasons. Any dose or chemical mention forces `HighRisk`.
2. Plan. `plan_for(estimate, settings)` returns the route's DAG; `graph::compose` checks it against hard rules (exactly one Stop, a dose gate where one is needed, a verifier that is not the answering tier, the ₹ cap) and records why each node is there.
3. Execute. The executor walks the DAG. Retrieve calls BM25 locally. Answer and Verify call models with the route's `max_tokens` and `reasoning_effort` (`[compute]`). DoseGate runs locally.
4. Check. On High risk the verifier reads the answer. In the live (advisory) mode a disagreement never withholds or changes the answer. It adds the line "A second model disagreed. Confirm with your KVK or call 1800-180-1551 before acting" and the stop reason `verifier_flagged`. If the verifier's reply cannot be read, the answer is shown as unverified with confidence capped at 0.4.
5. Escalate. If an Easy or Moderate answer ends with its dose withheld, or with confidence under 0.8, the executor re-runs it once on the next route (Easy to Moderate, Moderate to High risk) inside the same ₹4 cap. The trace records both runs. High risk never escalates.
6. Stop. Every run ends with a typed `StopKind` (`stop.rs`). The dose gate always has the last word: nothing can un-block a dose. A failed step hands off to KCC with reason `step_failed`.
7. Log. Every call becomes a `CallRecord` line in `results/calls.jsonl`. The whole run becomes a `Trace`.

The earlier ladder design (Answer T1, escalate to T2 and T3 on a failed vote or evidence check) runs when `routing.answer_tier` is empty, as in `config.toml`; it is what test_v5 measured.

## Why fixed templates, not an LLM-written graph

HybridFlow (Dec 2025) reports that 22 to 24% of planner-written DAGs needed repair. A broken plan for a dose question is a safety risk. So the estimator picks among three tested templates. The graph is still built per question (different nodes, tiers and budget), and still a real DAG with dependencies, but its shapes are known in advance and unit-tested.

## Trace format

One `Trace` per question, written as JSON. Fields from `docs/INTERFACES.md`:

| Field | Meaning |
|-------|---------|
| `question` | The input text |
| `estimate` | Features, score, route, reasons |
| `plan` | Route, nodes with ids, kinds and dependencies, `budget_inr` |
| `events` | One `TraceEvent` per node run, in order |
| `answer` | Final text shown to the user (after the dose gate) |
| `gate` | Dose gate outcome, if the plan had a DoseGate node |
| `total_inr` | Sum of all call costs for this question |
| `total_ms` | Wall-clock time for the question |
| `escalated` | True if any escalation happened |
| `stop_reason` | Why the run stopped, in plain words |

The exact `TraceEvent` fields are set in `crates/app/src/executor.rs`. They are expected to carry the node id and kind, the tier and model, tokens in and out, ms, INR, whether the call was cached, and the parsed letter or gate verdict.

Example shape (**illustrative**, no real values):

```json
{
  "question": "...",
  "estimate": { "route": "HighRisk", "score": 0.0, "reasons": ["mentions a pesticide"] },
  "plan": { "route": "HighRisk", "budget_inr": 0.0, "nodes": [ { "id": 0, "kind": "Retrieve", "deps": [] } ] },
  "events": [ { "node": 1, "tier": "T3", "tokens_in": 0, "tokens_out": 0, "ms": 0.0, "inr": 0.0, "cached": false } ],
  "answer": "...",
  "gate": { "verdict": "Unknown", "explanation": "..." },
  "total_inr": 0.0,
  "total_ms": 0.0,
  "escalated": false,
  "stop_reason": "..."
}
```

## Call log format

`results/calls.jsonl`, one JSON object per line, written by `CallLog::append`. Fields: `run_id`, `qid`, `tier`, `model`, `node`, `tokens_in`, `tokens_out`, `ms`, `usd`, `inr`, `cached`, `ts`. See `crates/core/src/cost.rs`.

## Evaluation data flow

```mermaid
flowchart LR
    RAW[data/raw/*.jsonl<br/>scripts/download.py] --> PREP[prep: normalise + frozen split + sha256]
    PREP --> SPL[data/splits/dev, test]
    SPL --> RUN[run-tiers: every tier on every question once]
    RUN --> OUT[stored TierOutput rows]
    OUT --> EV[eval: replay policies offline]
    EV --> RES[results tables, Pareto, CIs, ECE]
```

Running each tier once and replaying policies from stored outputs (the RouterBench approach) means every baseline, threshold sweep and router is compared on exactly the same answers, at no extra API cost.

## Why Rust

| Point |
|---|
| One small binary: for CLI, eval and server. No Python runtime on the demo machine. Python is used only for the one-off dataset download. |
| Fast, measurable routing. The estimator and planner are pure functions; their decision time can be reported in microseconds. |
| Type-checked contracts. `Route`, `NodeKind` and `Verdict` are enums, and matches are exhaustive, so a new route or verdict cannot be silently ignored. |
| Safe concurrency. Tokio runs parallel samples; the borrow checker and the `await_holding_lock` lint stop common async bugs. |
| Secrets stay hidden. Keys are `secrecy::SecretString`, so `{:?}` prints `[REDACTED]`. |
| Same practices as production Rust LLM gateways: (codex-rs, TensorZero, Helicone): see `docs/CODING_STANDARDS.md`. |

The cost of this choice: fewer ML libraries. That is one reason the router is rule-based and embeddings are on the cut list.
