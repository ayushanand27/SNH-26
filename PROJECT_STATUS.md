# Project status: KisanRoute (SNH'26, SNH-AI-02 NeuroRoute)

Last audit: 3 Dec 2026, on `origin/main` `2daf5ee`. Reconciled 3 Dec 2026 onto `main` `d60297d` (PR 4) + draft PR 5 `20bf1ba` + this audit's files, on branch `claude/project-thread-mpls6o` (uncommitted, awaiting review). Submission deadline 6 Dec 2026 (no edits after).

## Reconciliation checks (real run, 3 Dec 2026, cloud container, offline, rustc 1.97.0)

| Check | `main` d60297d alone | Reconciled tree (main + PR 5 + audit) |
|---|---|---|
| `cargo fmt --all -- --check` | pass (exit 0) | pass (exit 0) |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | pass (exit 0) | pass (exit 0) |
| `cargo test --workspace` | 668 passed, 0 failed, 2 ignored | 723 passed, 0 failed, 4 ignored (after bug fixes and hardening: **740 passed, 0 failed, 0 ignored**) |
| `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` | pass (exit 0) | not rerun |
| `cargo audit`, `cargo deny check`, secret scan | **not run** (tools not installed; needs crates.io advisory DB) | **pending, run on PC** |

## Status key

- **Verified**: code + passing test in the run above.
- **Partially verified**: code exists and runs, but tests or evidence are limited.
- **Pending**: not done yet, or done but not yet run.
- **Blocked**: needs internet, API keys or a human (runs on the user's PC).

## Earlier audit checks (real run, 3 Dec 2026, on 2daf5ee)

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| `cargo test --workspace` | **691 passed, 0 failed, 4 ignored** (each ignored test names a known bug, see below) |

New in this audit (uncommitted): `crates/core/tests/ps_coverage.rs` (28 pass, 2 ignored) and `crates/app/tests/ps_offline.rs` (9 pass: real binary, `--offline`, includes the `serve` HTTP API and a bakeoff reproducibility check).

## What is genuinely implemented (verified by running it)

- Full PS pipeline: estimator → DAG plan → executor → confidence (model, evidence, dose gate) → escalation / KCC hand-off. See [REQUIREMENTS_TRACEABILITY.md](REQUIREMENTS_TRACEABILITY.md).
- Per-question hard rupee budget, per-step tokens / ms / ₹ ledger.
- Dose gate on the CIB&RC-shaped table, fail-closed on unknown chemical, crop, pest, unit, formulation, unchecked rows; banned list; pre-harvest interval.
- Web page (`serve`) calls the real backend (`POST /api/ask` → `executor::run_input`, optional fixed-T3 side-by-side; `GET /api/presets`; PR 4). In `--offline` mode the backend uses the mock client with canned answers; with keys it calls Groq. The page itself has no mock data.
- Offline `bakeoff`, `tune`, `tune-eval` with paired bootstrap CIs; dev and test replays are committed and reproducible.

## Not implemented / limited

- Vision and speech: decided and recorded in `Needs`, but photo/voice input abstains to KCC (no model configured). Sarvam key exists only in `.env.example`.
- Gemini embedding client exists (`crates/llm/src/gemini.rs`) but is not wired in; `GEMINI_API_KEY` is still a required key online.
- Plans are three fixed templates, not freely generated graphs.
- No hosted demo, no demo video yet.

## Honest benchmark position (test_v1, scored once; never tune on it)

- Shipped router vs fixed T3: accuracy −8.9 pts (CI −16.8 to −1.0), cost ratio 0.966 (0.915–1.016, not significant).
- Shipped router vs fixed T3+verify: 26.5% cheaper, 27.9% faster mean, +8.9 pts accuracy, but wrong answers 35.6% vs 19.8%.
- test_v2 (180 MCQs, scored once, results/bakeoff_test_v2.md): routed vs fixed T3 is 58.3% vs 63.3% (−5.0 pts, −10.0 to +0.0), cost ratio 0.999 (0.939–1.052). Routed vs fixed T3+verify: 27.0% cheaper, 32.0% faster mean, but wrong answers 33.3% vs 16.1%.
- Tuned config: wrong 19.8% (same as T3+verify), +1.9 pts vs T3+verify, 37% dearer; vs fixed T3 −15.8 pts and 1.8× cost.
- Main cause (thread diagnosis 3 Dec): T3+verify on HighRisk. The T1 verifier accepts 71% of right and 51% of wrong T3 answers.

## Known bugs

All four bugs found by the audit (whitefly pest match, overdose without pest, NaN config, percentile overflow) are fixed and their tests un-ignored (DECISIONS D41, D42). SonarCloud gate failure on `main` fixed (D40).

## Documentation drift

- README route table (lines 128-130) still shows the removed `SelfCheck` step and "TBD after run" (still true after PR 4).
- `docs/PS_ALIGNMENT.md` basis table said t3/t4/deepseek were unmerged; they are merged (updated in this audit).
- `data/dose_table.csv`: 12 rows are marked `checked=yes` after visual human verification against the MUP; all other rows remain unchecked and fail closed. See [docs/DOSE_EVIDENCE.md](docs/DOSE_EVIDENCE.md).

## Next priorities (by judging weight)

1. Fix the 4 known bugs above (small, tested).
2. Router accuracy: pick an option from the diagnosis (fresh dev_v2/test_v2, cross-family verifier, calibrated decisions). Do not touch test_v1.
3. Refresh README route table from code and committed results.
4. PPT to Drive, 3–5 min demo video, submission form (deadline 6 Dec).
