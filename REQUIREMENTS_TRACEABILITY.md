# Requirements traceability (SNH-AI-02 NeuroRoute)

Each official requirement ([docs/PS_NEUROROUTE.md](docs/PS_NEUROROUTE.md)) mapped to code, tests and committed evidence.
Basis: `origin/main` at `2daf5ee` (3 Dec 2026) plus the uncommitted test files `crates/core/tests/ps_coverage.rs` and `crates/app/tests/ps_offline.rs`.
All test results below come from a real `cargo test --workspace` run on 3 Dec 2026 (see [PROJECT_STATUS.md](PROJECT_STATUS.md)).

Reconciled 3 Dec 2026 onto `main` `d60297d` (PR 4) + draft PR 5 + these tests: 723 passed, 0 failed, 4 ignored (see PROJECT_STATUS.md). Rows below are unchanged by PR 4/PR 5 except where noted.

Status: **met** = code + passing test + evidence (verified); **partial** = works but limited or unmeasured (partially verified); **gap** = not met; **blocked** = needs the user's PC (internet/keys).

## A. Required architecture

| PS item | Code | Tests | Evidence | Status |
|---|---|---|---|---|
| Complexity estimator | `crates/core/src/estimator.rs` (`estimate`) | `estimator_tests.rs`; `ps_coverage::routes_cover_all_three_paths`, `any_chemical_or_dose_forces_high_risk_in_any_script`, `estimator_is_deterministic_and_explains_itself` | reasons printed in every `ask` trace | met |
| Model/tool graph generation | `crates/core/src/plan.rs` (one DAG template per route, tiers from config ladder) | `plan_tests.rs`; `ps_offline::easy_question_uses_one_small_model_call`, `high_risk_question_gets_retrieval_verify_and_dose_gate`, `moderate_question_retrieves_before_answering` | plan in `--json` trace and web page | met (templates, not free-form generation) |
| Execution | `crates/app/src/executor.rs` | `executor_tests.rs`; all `ps_offline` tests run the real binary | `results/demo_traces.json` | met |
| Confidence check | `evidence.rs`, `confidence.rs`, `safety.rs` (`final_confidence` = min of model, evidence, gate), Verify node | `evidence_tests.rs`, `confidence_tests.rs`, `safety_tests.rs`; `ps_coverage::blocking_verdicts_cap_confidence` | Platt + ECE in `results/tuned_test_v1.md` (agree: ECE 0.317 → 0.161) | met |
| Escalation / termination | `executor.rs` (Moderate T1→T3, HighRisk retry + recheck, budget stop, KCC hand-off), `stop_reason` | `executor_tests.rs`; `ps_offline::blocked_dose_is_never_shown_and_hands_off_to_kcc` | stop reason in every trace | met |

## B. Per-input decisions

| Decision | Code | Tests | Status |
|---|---|---|---|
| Which model runs | `plan.rs` ladder; `config.toml` T1 `gpt-oss-20b`, T3 `gpt-oss-120b` (Groq); DeepSeek T3 opt-in | `plan_tests.rs`, `config_tests.rs`, `router_tests.rs` | met |
| Retrieval needed | `Retrieve` node in Moderate/HighRisk, BM25 `bm25.rs` | `bm25_tests.rs`; `ps_offline::moderate_question_retrieves_before_answering` | met |
| Vision / audio needed | `needs.rs` decides and records; image/voice abstain to KCC with 0 calls | `executor_tests::photo_and_voice_abstain_to_kcc_with_zero_calls`; `ps_offline::serve_api_end_to_end` (HTTP image/voice) | partial: decided, not processed (no vision/speech model) |
| External tool invoked | dose gate `dose.rs` + `data/*.csv`; BM25 | `dose_tests.rs`, `tests/dose_props.rs`, `ps_coverage` (17 gate tests) | met |
| Verification by another model | `Verify` node (T1 judges T3) | `executor_tests.rs`; `ps_offline::high_risk_question_gets_retrieval_verify_and_dose_gate` | met |
| Compute budget | `budget.rs` hard per-question cap (₹0.50) checked before every call | `budget_tests.rs`; `ps_coverage::broken_config_values_are_rejected` | met |
| When to stop | `Stop` node, guard (`guard.rs`), abstention, gate | `guard_tests.rs`, `safety_tests.rs` | met |

## C. Expected output

| Expected output | Evidence | Status |
|---|---|---|
| ≥ 3 components/models | T1, T3 (+ opt-in DeepSeek), BM25, evidence check, dose gate, guardrails | met |
| Dynamic routing | `ps_offline` shows three different graphs for three inputs | met |
| Confidence estimation | as A; calibration committed on test_v1 | met |
| Cost & latency tracking | every event has tokens, ms, ₹ (`ps_offline::assert_tracked` on every trace) | met |
| Automatic escalation | executor; escalated steps in traces | met |
| Measurable improvement over a fixed pipeline (PR 5 router v2: **pending** dev_v2/test_v2 replay on the PC; no claim until scored) | `results/bakeoff_test_v1.md`, `results/tuned_test_v1.md`; reproducibility: `ps_offline::bakeoff_on_committed_dev_replay_reproduces_committed_scores` | **gap, honestly reported**: on test_v1 the shipped router is 8.9 pts less accurate than fixed T3 (CI −16.8 to −1.0) with no significant cost gain (0.966, CI 0.915–1.016). It is 26.5% cheaper and 8.9 pts more accurate than fixed T3+verify, but with more wrong answers (35.6% vs 19.8%). |

## D. Bugs and gaps found by the new tests (not fixed; still failing on the reconciled tree; root causes in PROJECT_STATUS.md)

1. **Pest match bug** (`ps_coverage::every_listed_pest_is_recognised_for_its_row`, ignored): the cotton imidacloprid row lists `whitefly`, but the gate answers "not registered for whitefly". Fails closed (UNKNOWN), so not unsafe, but a correct answer is withheld.
2. **Overdose without a pest is UNKNOWN, not UNSAFE** (`overdose_above_every_pest_max_is_unsafe_even_without_pest`, ignored): 1,100 ml/ha imidacloprid on cotton is blocked but labelled UNKNOWN. Still fail-closed; explanation is weaker than it could be.
3. `config.tuned.toml` is not a `Settings` file (it has `split`, `feasible`); it loads only through `tune-eval`. Not a bug, but don't pass it as `--config`.

## E. Hardening items from the 3 Dec brief (state after the stabilisation commits, 3 Dec 2026)

| Item | State |
|---|---|
| `serve` binds 127.0.0.1 | verified (`server.rs`) |
| `GET /health`, `/api/ask` (+ `compare_baseline`), `/api/presets` | verified (`server_tests.rs`, `ps_offline`) |
| Body limit 16 KiB, ≤4 concurrent asks (503), CSP without inline script, nosniff/DENY/no-referrer | verified (`server_tests.rs`: 413, 503, header and `/app.js` tests; page checked in Chromium with zero console errors) |
| Page rendering | partial: HTML strings built with `esc()` (now escapes `'` too) and `textContent` for the answer; CSP blocks inline script. Not DOM-only. |
| reqwest connect/request timeouts | verified (Groq/Gemini 10 s / 60 s; DeepSeek own) |
| Keys never in Debug output | verified (`llm/tests/edge_cases.rs::client_debug_output_never_contains_the_key`) |
| Prompt-injection delimiters | deferred (DECISIONS D44: shared with the running v2 replay) |
| `unwrap`/`expect` in lib code | verified: none outside tests/doc examples (clippy deny) |
| Input caps (estimator, BM25, dose gate) | verified (D43; `edge_cases.rs` huge-input tests) |
| `smoke --offline` | verified: 32 of 32 checks; `smoke_tests.rs` |
| Rustdoc | verified: `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` exit 0; public items in core/llm documented (`missing_docs`), app-crate private items in server/executor/backend/smoke/main documented |
| SonarCloud gate (blocking fs in async, unpinned actions) | fixed in code (D40); new SonarCloud run pending on push |
| `cargo audit` / `cargo deny` | runs in CI via `just check` on push; not run in this container |
