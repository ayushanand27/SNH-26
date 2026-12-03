# Project status: KisanRoute (SNH'26, SNH-AI-02 NeuroRoute)

Last audit: 3 Dec 2026, on `origin/main` `2daf5ee`. Reconciled 3 Dec 2026 onto `main` `d60297d` (PR 4) + draft PR 5 `20bf1ba` + this audit's files, on branch `claude/project-thread-mpls6o` (uncommitted, awaiting review). Submission deadline 6 Dec 2026 (no edits after).

## Reconciliation checks (real run, 3 Dec 2026, cloud container, offline, rustc 1.97.0)

| Check | `main` d60297d alone | Reconciled tree (main + PR 5 + audit) |
|---|---|---|
| `cargo fmt --all -- --check` | pass (exit 0) | pass (exit 0) |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | pass (exit 0) | pass (exit 0) |
| `cargo test --workspace` | 668 passed, 0 failed, 2 ignored | **723 passed, 0 failed, 4 ignored** |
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
- Tuned config: wrong 19.8% (same as T3+verify), +1.9 pts vs T3+verify, 37% dearer; vs fixed T3 −15.8 pts and 1.8× cost.
- Main cause (thread diagnosis 3 Dec): T3+verify on HighRisk. The T1 verifier accepts 71% of right and 51% of wrong T3 answers.

## Known bugs (tests marked `#[ignore = "BUG..."]`; all 4 re-run with `--ignored` on the reconciled tree and still fail)

1. **Pest match** (`ps_coverage::every_listed_pest_is_recognised_for_its_row`). Root cause: `row_pests` (`crates/core/src/dose.rs` ~line 1234) splits `"aphids, jassids, thrips, whitefly"` on `,` without trimming, so row pests are `" whitefly"`; the answer matcher (`prepare`, ~line 801) trims, so `"whitefly" != " whitefly"`. Every pest after the first in every multi-pest row is affected. Fails closed: verdict UNKNOWN, dose withheld. Fix: `fold(p.trim())`.
2. **10× overdose without a pest** (`ps_coverage::overdose_above_every_pest_max_is_unsafe_even_without_pest`): returns UNKNOWN at the "target pest not stated" early return (~line 1841) before any magnitude check. Fails closed (blocked). Fix: before returning UNKNOWN, if the amount exceeds the max of every formulation row for that crop, return UNSAFE.
3. **NaN config** (`edge_cases::config_nan_values_are_invalid`): `Settings::validate` (`crates/core/src/config.rs:153`, `:166`) uses `x <= 0.0`, which is false for NaN. Fix: reject `!x.is_finite() || x <= 0.0`.
4. **Percentile overflow** (`edge_cases::percentile_opposite_extremes_stays_finite`): `crates/core/src/cost.rs:96` `a + (b - a) * frac`; `b - a` overflows to inf for `[-MAX, MAX]`, and `inf - inf = NaN` when `lo == hi` on `[1, inf]`. Empty slice already returns 0; index rounding is in bounds. Fix: return `a` when `lo == hi`, else `a * (1 - f) + b * f`.

## Documentation drift

- README route table (lines 128-130) still shows the removed `SelfCheck` step and "TBD after run" (still true after PR 4).
- `docs/PS_ALIGNMENT.md` basis table said t3/t4/deepseek were unmerged; they are merged (updated in this audit).
- `data/dose_table.csv`: rows have `checked=no`; 3 rows count as verified by citation (`safety::is_verified`). Three top rows await a human check (`docs/VERIFY_DOSE_ROWS.md` on branch `verify-rows`).

## Next priorities (by judging weight)

1. Fix the 4 known bugs above (small, tested).
2. Router accuracy: pick an option from the diagnosis (fresh dev_v2/test_v2, cross-family verifier, calibrated decisions). Do not touch test_v1.
3. Refresh README route table from code and committed results.
4. PPT to Drive, 3–5 min demo video, submission form (deadline 6 Dec).
