# Requirements traceability (SNH-AI-02 NeuroRoute)

Each official requirement ([docs/PS_NEUROROUTE.md](docs/PS_NEUROROUTE.md)) mapped to code, tests and committed evidence.
Basis: `HEAD` at `81f345c` (3 Dec 2026), with the current working-tree state.
The dose table has 12 owner-verified rows against the CIB&RC MUP dated 30.09.2026; all other rows fail closed.

`cargo nextest run --workspace`: 891 passed, 0 failed (6 Dec 2026, run on the maintainer's PC; `cargo fmt` and `cargo clippy -D warnings` clean).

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
| Vision / audio needed | `needs.rs`; Groq Whisper `whisper-large-v3-turbo`; Gemini Vision `gemini-3.5-flash-lite` | `whisper_http.rs`, `media_e2e_tests.rs`, `capabilities.rs`; absent keys fail closed to KCC | partial: live paths implemented; live-key calls not verified here |
| External tool invoked | dose gate `dose.rs` + `data/*.csv`; BM25 | `dose_tests.rs`, `tests/dose_props.rs`, `ps_coverage`; 12 `checked=yes` rows in `data/dose_table.csv` against the CIB&RC MUP (30.09.2026) | met |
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

## D. Previously found bugs and configuration notes

The earlier pest-match and overdose-classification cases are fixed and covered by passing tests. `config.tuned.toml` is not a `Settings` file (it has `split`, `feasible`); it loads only through `tune-eval`, not `--config`.

## E. Hardening items from the 3 Dec brief (state after the stabilisation commits, 3 Dec 2026)

| Item | State |
|---|---|
| `serve` binds 127.0.0.1 | verified (`server.rs`) |
| `GET /health`, `/api/ask` (+ `compare_baseline`), `/api/presets` | verified (`server_tests.rs`, `ps_offline`) |
| Body limit 16 KiB, ≤4 concurrent asks (503), CSP without inline script, nosniff/DENY/no-referrer | verified (`server_tests.rs`: 413, 503, header and `/app.js` tests; page checked in Chromium with zero console errors) |
| Page rendering | verified: dynamic content is built with `h()`/DOM nodes and `textContent`/`createTextNode`; server values are not parsed as HTML; CSP blocks inline script. |
| reqwest connect/request timeouts | verified (Groq/Gemini 10 s / 60 s; DeepSeek own) |
| Keys never in Debug output | verified (`llm/tests/edge_cases.rs::client_debug_output_never_contains_the_key`) |
| Prompt-injection delimiters | deferred (DECISIONS D44: shared with the running v2 replay) |
| `unwrap`/`expect` in lib code | verified: none outside tests/doc examples (clippy deny) |
| Input caps (estimator, BM25, dose gate) | verified (D43; `edge_cases.rs` huge-input tests) |
| `smoke --offline` | verified: 32 of 32 checks; `smoke_tests.rs` |
| Rustdoc | verified: `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` exit 0; public items in core/llm documented (`missing_docs`), app-crate private items in server/executor/backend/smoke/main documented |
| SonarCloud gate (blocking fs in async, unpinned actions) | fixed in code (D40); new SonarCloud run pending on push |
| `cargo audit` / `cargo deny` | runs in CI via `just check` on push; not run in this container |
