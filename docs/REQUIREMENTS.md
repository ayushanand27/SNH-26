# Requirements: SNH-AI-02 NeuroRoute

How each requirement of the problem statement maps to this repo. The statement in full is in [PROBLEM.md](PROBLEM.md); the hackathon rules and judging weights are in [SNH26_RULES.md](SNH26_RULES.md). Rows describe the current build: `config.live.toml`, decision D48 in [DECISIONS.md](DECISIONS.md). Every command runs offline (canned mock answers, no key, no network), so it shows routing and trace shape, not live quality, latency or billing.

## The statement in one paragraph

Most AI systems send every input through one fixed `Input → Model → Output` path. NeuroRoute asks for a system that designs its own path per input: which model runs, whether retrieval, vision, audio, an external tool or a second verifying model is needed, how much compute to spend and when to stop. Required architecture: `Input → Complexity Estimator → Model/Tool Graph Generation → Execution → Confidence Check → Escalation/Termination`. Expected output: at least 3 components or models, dynamic routing, confidence estimation, cost and latency tracking, automatic escalation, and a measurable improvement over a fixed pipeline. The statement's example latencies (about 120 ms, 600 ms, 2.5 s) are examples, not targets this repo measures against.

## How KisanRoute answers it

Gemini 3.8 Flash (T2) writes every answer. The router decides everything around it:

| Route | Graph | Compute (`[compute]`) |
|---|---|---|
| Easy | Answer → DoseGate → Stop | 600 tokens, effort low |
| Moderate | Retrieve (BM25, k = 5) → Answer → DoseGate → Stop | 1,200 tokens, effort low |
| High risk | Retrieve → Answer → Verify (DeepSeek v4.1 Flash, T1) → DoseGate → Stop | 1,200 tokens, effort low; one re-answer at effort high if the verifier rejects |

A question that names exactly one pesticide is answered from the verified label table with no model call (tier 0). See the three graphs:

```bash
cargo run -p kisanroute -- --config config.live.toml --offline ask "What is the capital of India for farmers?"
cargo run -p kisanroute -- --config config.live.toml --offline ask "My tomato leaves have brown spots with yellow rings, what disease is this and how to manage it?"
cargo run -p kisanroute -- --config config.live.toml --offline ask "How much pesticide should I spray on brinjal for fruit borer?"
```

Add `--json` for the full trace (route, plan, per-node ₹ and ms, compute, stop kind).

## 1. Required architecture

| Stage | Code | Tests | Status |
|---|---|---|---|
| Complexity estimator | `crates/core/src/estimator.rs` `estimate_with`: features, score, route, reasons; any dose or chemical word forces High risk, in Hindi and romanised script too; cutoffs from `[estimator]` | `estimator_tests.rs`; `crates/core/tests/ps_coverage.rs` | done |
| Model/tool graph generation | `crates/core/src/plan.rs` `plan_for` builds the route's template; `crates/core/src/graph.rs` `compose` checks it against hard rules and the ₹ cap and records why each node is there | `plan_tests.rs`, `graph_tests.rs`, `crates/core/tests/composer_proofs.rs` | done; templates, not free-form graphs |
| Execution | `crates/app/src/executor.rs` `run_input` walks the graph and records every step | `executor_tests.rs` `live_graphs_answer_on_one_tier_gate_every_route_and_record_compute`; `crates/app/tests/ps_offline.rs` | done |
| Confidence check | High risk: second-model verify; every route: dose gate; `safety::final_confidence` takes the minimum of the signals present | `executor_tests.rs`, `safety_tests.rs` | partial: verifier value measured on dev only (`dev-check`) |
| Escalation / termination | Verifier rejection → one re-answer at higher compute, then recheck (`executor.rs` `reanswer`); blocked dose, guard refusal, budget or failed step → KCC hand-off; every stop has a typed kind (`crates/core/src/stop.rs`) | `a_rejected_high_risk_answer_is_re_answered_once_and_not_withheld_under_a1`, `a_failed_step_hands_off_to_kcc_with_a_typed_reason`, `stop_tests.rs` | done |

## 2. Decisions per input

| Decision | How | Where |
|---|---|---|
| Which model runs | Gemini answers; DeepSeek verifies High risk; label lookup skips models | `config.live.toml` `[routing] answer_tier`, `verifier`; `plan.rs` |
| Whether retrieval is needed | Moderate and High risk retrieve; Easy does not | `plan.rs`; `crates/core/src/bm25.rs` |
| Whether vision or audio is needed | Photo goes through the configured vision model, voice through Whisper, then the text is routed; recorded in `Needs` | `executor.rs` `run_image`, `run_audio`. Measured on 12 notes and 12 photos in [MEDIA_EVAL.md](MEDIA_EVAL.md): Transcribe node in 12/12 graphs, Describe node in 12/12; photo top-1 disease match 4/12 |
| Whether an external tool is invoked | Dose gate on every route; BM25 retrieval; label table lookup | `crates/core/src/dose.rs`, `crates/core/src/label.rs` |
| Whether another model verifies | High risk only | `plan.rs`, `executor.rs` |
| How much compute | Per-route `max_tokens` and `reasoning_effort`, recorded in the trace; per-question ₹ cap checked before every call | `config.live.toml` `[compute]`, `[budget]`; `crates/core/src/budget.rs` |
| When to stop | Plan complete, verifier agreed, dose gate blocked, guard refusal, budget, failed step; reason and `StopKind` in the trace | `crates/core/src/stop.rs` |

## 3. Expected output

| Expected output | Evidence | Status |
|---|---|---|
| At least 3 components or models | Gemini 3.8 Flash, DeepSeek v4.1 Flash, BM25 retriever, dose gate, label lookup, Whisper, vision model | done |
| Dynamic routing | Route and graph chosen per question (commands above) | done |
| Confidence estimation | Verifier verdict, gate verdict and final confidence in every trace | done, measured on dev: verifier AUC 0.72 (High risk, n = 30), 0.75 (all, n = 45); dose gate on every route (`results/dev_v6/report.md`) |
| Cost and latency tracking | Tokens, ms and ₹ per node in every trace; p50/p95 latency and mean/p95 ₹ per arm in experiment reports | done |
| Automatic escalation | Re-answer on verifier rejection; KCC hand-off on a blocked dose | done |
| Measurable improvement over a fixed pipeline | partial (dev only, n = 34 paired rows, ₹10 cap, no Moderate rows). Against the fixed full pipeline (retrieve, answer, verify, gate) the router has equal accuracy, 79.4% (27/34), at ₹0.0743 against ₹0.1010 per question (26% cheaper) and p95 latency 31.4 s against 50.4 s (38% lower). Against ungated fixed T1 the router leaks 0.0% unsafe doses against 11.8%. It is **not** better than fixed Gemini + gate (85.3%, ₹0.0406; G1 FAIL), and fixed T1 had the highest raw accuracy, 94.1%, because it has no gate. No held-out run. Source: `results/dev_v6/report.md`; [RESULTS.md](RESULTS.md) | partial |

## 4. Judging criteria

| Criterion (weight) | Where to look |
|---|---|
| Technical implementation (25) | Rust workspace (`crates/core`, `crates/llm`, `crates/app`); `just check`; `just reproduce` |
| Innovation and originality (20) | Unit-aware dose gate on every route; per-node ₹ ledger; prior art in [LIMITATIONS.md](LIMITATIONS.md) |
| Problem solving and impact (20) | [DOSE_GATE.md](DOSE_GATE.md), `results/kcc_safety_eval.md`, `results/kcc_audit.md` |
| User experience (15) | `kisanroute serve` web page; CLI traces |
| Scalability and feasibility (10) | [LOAD_TEST.md](LOAD_TEST.md), `results/load/`; config-only provider and model swap ([PROVIDERS.md](PROVIDERS.md)) |
| Presentation (10) | [README.md](../README.md), this folder |
