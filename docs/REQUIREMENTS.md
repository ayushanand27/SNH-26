# Requirements: SNH-AI-02 NeuroRoute

How each requirement of the problem statement maps to this repo. The statement in full is in [PROBLEM.md](PROBLEM.md); the hackathon rules and judging weights are in [SNH26_RULES.md](SNH26_RULES.md). Rows describe the current build: `config.live.toml` (reasons in [DECISIONS.md](DECISIONS.md)). Every command runs offline (canned mock answers, no key, no network), so it shows routing and trace shape, not live quality, latency or billing. The AI track page (<https://snh.hiringspectov.com/tracks/ai/>, read 8 Dec 2026) lists the same six expected outputs for NeuroRoute as section 3 below; it adds no other requirement.

## The statement in one paragraph

Most AI systems send every input through one fixed `Input → Model → Output` path. NeuroRoute asks for a system that designs its own path per input: which model runs, whether retrieval, vision, audio, an external tool or a second verifying model is needed, how much compute to spend and when to stop. Required architecture: `Input → Complexity Estimator → Model/Tool Graph Generation → Execution → Confidence Check → Escalation/Termination`. Expected output: at least 3 components or models, dynamic routing, confidence estimation, cost and latency tracking, automatic escalation, and a measurable improvement over a fixed pipeline. The statement's example latencies (about 120 ms, 600 ms, 2.5 s) are examples, not targets this repo measures against.

## How KisanRoute answers it

Gemini 3.8 Flash (T2) writes every answer. The router decides everything around it:

| Route | Graph | Compute (`[compute]`) |
|---|---|---|
| Easy | Answer → DoseGate → Stop | 600 tokens, effort low |
| Moderate | Retrieve (BM25, k = 5) → Answer → DoseGate → Stop | 1,200 tokens, effort low |
| High risk | Retrieve → Answer → Verify (DeepSeek v4.1 Flash, T1, advisory) → DoseGate → Stop | 1,200 tokens, effort low; a rejection adds a caution and stop kind `verifier_flagged`, no re-answer |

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
| Confidence check | High risk: second-model verify; every route: dose gate; `safety::final_confidence` takes the minimum of the signals present | `executor_tests.rs`, `safety_tests.rs` | partial: verifier value measured on dev only (`dev-check`); advisory flag on High risk, stored verdicts: recall 3/4, precision 3/11; run live: recall 100% (1/1), precision 12% (1/8) |
| Escalation / termination | Route escalation (8 Dec, in no measured run): an Easy or Moderate answer whose dose was withheld, or whose confidence is under 0.8, is re-run once on the next route inside the same cap (`escalate_route` in `executor.rs`). Hand-off with a caution: a verifier disagreement keeps the answer and adds "Confirm with your KVK or call 1800-180-1551 before acting" (`[verifier] mode = "advisory"`, stop kind `verifier_flagged`); `withhold` mode (the frozen router) re-answers once and hands off to the KCC; blocked dose, guard refusal, budget or failed step → KCC hand-off; every stop has a typed kind (`crates/core/src/stop.rs`) | `advisory_verifier_keeps_the_answer_adds_a_caution_and_makes_no_reanswer`, `a_rejected_high_risk_answer_is_re_answered_once_and_not_withheld_under_a1`, `a_failed_step_hands_off_to_kcc_with_a_typed_reason`, `stop_tests.rs` | done |

## 2. Decisions per input

| Decision | How | Where |
|---|---|---|
| Which model runs | Gemini answers; DeepSeek verifies High risk; label lookup skips models | `config.live.toml` `[routing] answer_tier`, `verifier`; `plan.rs` |
| Whether retrieval is needed | Easy skips it; Moderate and High risk retrieve (`routing.retrieval`, on live). On the dev MCQ set answers with and without passages agree on all 90 rows (0 / 0 discordant), so retrieval is kept for grounding and the trace, not for a measured accuracy gain | `plan.rs`; `crates/core/src/bm25.rs` |
| Whether vision or audio is needed | Photo goes through the configured vision model, voice through Whisper, then the text is routed; recorded in `Needs` | `executor.rs` `run_image`, `run_audio`. Measured on 12 notes and 12 photos in [MEDIA_EVAL.md](MEDIA_EVAL.md): Transcribe node in 12/12 graphs, Describe node in 12/12; photo top-1 disease match 4/12 |
| Whether an external tool is invoked | Dose gate on every route; BM25 retrieval; label table lookup | `crates/core/src/dose.rs`, `crates/core/src/label.rs` |
| Whether another model verifies | High risk only; advisory (never withholds); `[verifier] mode` = `advisory` \| `withhold` \| `off` | `plan.rs`, `executor.rs` |
| How much compute | Per-route `max_tokens` and `reasoning_effort`, recorded in the trace; per-question ₹ cap checked before every call | `config.live.toml` `[compute]`, `[budget]`; `crates/core/src/budget.rs` |
| When to stop | Plan complete, verifier agreed, verifier flagged (advisory), dose gate blocked, guard refusal, budget, failed step; reason and `StopKind` in the trace | `crates/core/src/stop.rs` |

## 3. Expected output

| Expected output | Evidence | Status |
|---|---|---|
| At least 3 components or models | Gemini 3.8 Flash, DeepSeek v4.1 Flash, BM25 retriever, dose gate, label lookup, Whisper, vision model | done |
| Dynamic routing (estimator recall in `results/estimator_eval.md`) | Route and graph chosen per question (commands above). Easy vs High risk works (dose recall in `results/estimator_eval_fresh.md`); Moderate is almost never chosen (0 of 14 hand-labelled Moderate routed Moderate) | done for Easy and High risk; Moderate weak |
| Confidence estimation | Verifier verdict, gate verdict and final confidence in every trace | done, measured on dev: verifier AUC 0.72 (High risk, n = 30), 0.77 (all, n = 90); dose gate on every route (`results/dev_v6/report.md`) |
| Cost and latency tracking | Tokens, ms and ₹ per node in every trace; p50/p95 latency and mean/p95 ₹ per arm in experiment reports | done |
| Automatic escalation (edge-tested: `results/edge_nokey`, `results/injection`) | Advisory caution with a KVK/KCC pointer on a verifier disagreement (no accuracy gain claimed); KCC hand-off on a blocked dose, failed step or cap | done |
| Measurable improvement over a fixed pipeline | partial. Held-out (Easy and Moderate, n = 200): accuracy tie with fixed Gemini + gate, 79.0% vs 79.0%. Dev (n = 90 paired rows): Safety: 0.0% unsafe doses with the gate against 5.6% for the ungated fixed T1 (16.7% on High risk). Cost: against the fixed full pipeline the router is 62% cheaper on Easy (₹0.0368 vs ₹0.0972) and 41% cheaper on Moderate (₹0.0705 vs ₹0.1202) at equal or one-question-lower accuracy. **Live design, run end to end:** accuracy 84.4% (n = 90), unsafe doses 0.0%, ₹0.0720 per question; the written expectation was NOT met. The earlier by-construction figures (81.1%, ₹0.0653) are superseded; no accuracy gain is claimed from the verifier. **Not better overall:** router 76.7% at ₹0.1239 against fixed Gemini + gate 81.1% at ₹0.0486 (G1 FAIL, G2 FAIL, G3 PASS); on High risk the verifier path costs ₹0.2644 per question with no measured accuracy gain. Source: `results/dev_v6/report.md`; [RESULTS.md](RESULTS.md) | partial |

Partial held-out run on Easy and Moderate: `results/test_v6_partial/report.md`. High risk has no held-out run.

## 4. Judging criteria

| Criterion (weight) | Where to look |
|---|---|
| Technical implementation (25) | Rust workspace (`crates/core`, `crates/llm`, `crates/app`); `just check`; `just reproduce` |
| Innovation and originality (20) | Unit-aware dose gate on every route; per-node ₹ ledger; prior art in [LIMITATIONS.md](LIMITATIONS.md) |
| Problem solving and impact (20) | [DOSE_GATE.md](DOSE_GATE.md), `results/kcc_safety_eval.md`, `results/kcc_audit.md` |
| User experience (15) | `kisanroute serve` web page; CLI traces |
| Scalability and feasibility (10) | [SCALABILITY.md](SCALABILITY.md) (limits, growth path, cost at volume), [LOAD_TEST.md](LOAD_TEST.md) (offline mock, 4 in flight then instant 503), `results/load/`; config-only provider and model swap ([PROVIDERS.md](PROVIDERS.md)) |
| Presentation (10) | [README.md](../README.md), this folder |
