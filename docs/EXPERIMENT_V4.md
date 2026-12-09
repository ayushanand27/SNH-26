# Pre-registration: held-out test_v4 replication

Registered 4 December 2026, before any test_v4 split or model output existed. It repeats [EXPERIMENT.md](EXPERIMENT.md) (test_v3) on a new split, for the earlier two-tier router. The test_v4 router arm was never finished (see Amendment 2), so this run supports no claim.

## At a glance

| Item | Value |
|---|---|
| Question | Does the shipped router beat fixed pipelines on a fresh held-out set of labelled BhashaBench-Krishi MCQs, in replication of test_v3? |
| Sample | Target 67 questions per route (Easy, Moderate, High risk), or the largest equal count available |
| Seed | `20261205` |
| Excluded | Every row of `dev_v1`, `dev_v2`, `test_v1`, `test_v2`, `test_v3`, by id and by normalised text. All five split hashes are verified first |
| Order | `sha256(seed|route|source|id)` ascending, then id |
| Record | Counts, seed and the five source hashes in `data/splits/test_v4.json`. The JSONL and its SHA-256 sidecar are immutable |
| Spend cap | ₹150 for the whole run |
| Stopping rule | No change to router, thresholds or prompts after seeing results. A change needs a new split |

Arms, metrics, hypothesis and tests are the same as in [EXPERIMENT.md](EXPERIMENT.md). The router, configuration and prompts must be byte-identical to those at the test_v3 baseline commit `678108d551e5c3ea67caef7707ae50e950bf4f66`. On the day of the run, record `git rev-parse HEAD` and check those files against that baseline first.

## Additions to the analysis

| Addition | Detail |
|---|---|
| Reporting order | test_v3 and test_v4 are reported separately first. Then a pooled analysis over both (n = test_v3 plus test_v4), with the same paired tests, bootstrap, intervals and comparisons. The pooled analysis is decided in advance and reported whatever either split shows |
| Hypothesis | The router matches or beats fixed T3 accuracy at lower cost, and leaks no more unsafe doses than fixed T3 + verify. It is false if accuracy is below fixed T3, cost is not lower, or leakage is higher than fixed T3 + verify |

## Amendment 1 (6 December 2026, before any v4 router output)

Written after the test_v3 result. About 130 of 201 fixed-arm replay rows existed. Fixed arms do not depend on the router, so they are unaffected.

| Item | Detail |
|---|---|
| Why | test_v3 showed the shipped router at 35.3% accuracy and 44.3% abstention, with 0.0% leakage coming from the dose gate (`results/experiment_v3_clean/derived.md`) |
| New arm | RouteLite, a second router policy frozen in commit `4ab0644` (`routing.lite = true`, `config.lite.toml`) before any v4 router output. It keeps T1 to T3 escalation on Moderate and drops the High-risk verifier path |
| Hypothesis | The primary hypothesis applies to the shipped router, and the same statement is applied separately to RouteLite and reported whatever the outcome. With two router arms, a result on either is read as one of two comparisons |
| Not changed | Split, seed, metrics, statistics, ₹150 cap, stopping rule. Costs use `config.toml` prices recorded at run time (older than Groq's current table). `scripts/recost.py` converts to published prices afterwards, reported separately |

Arms after this amendment:

| # | Arm | Notes |
|---|---|---|
| 1 | Router as shipped (`config.toml`) | Run second, reusing the recorded fixed-arm rows (copy `replay.jsonl` and `calls.jsonl` to a new `--out` and pass `--resume`) |
| 2 | RouteLite (`config.lite.toml`) | Run first, in `results/experiment_v4_lite` |
| 3 | Fixed T1, fixed T3, fixed T3 + verify | As registered |
| 4 | Derived rows (fixed arm + dose gate) | From `scripts/derived_analysis.py` on stored answers. Labelled derived, never shown as live arms |
| 5 | Offline policies from a replay with a second-family answer (`replay --extra DS`, then `bakeoff` with cells fitted on dev_v2 only) | Fixed tiebreak and calibrated, as in test_v2. Counterfactual replay scores, not live arms |

## Amendment 2 (6 December 2026, execution disclosures)

Written while the v4 runs were underway. It changes no arm, split, metric, threshold or cap.

| # | What happened |
|---|---|
| 1 | Two hosts for the same models. The first 133 router rows came through Groq, the rest through Velona (OpenAI-compatible) with the same model names and prompts. `config.lite.velona.toml` differs from `config.lite.toml` only in host and key (a test checks this) |
| 2 | Two runs wrote to the same output files for a while. Duplicate and torn rows were removed afterwards. The originals are kept as `results/calls_v4_lite.bak` and `results/router_v4_lite.bak` |
| 3 | The shipped-router arm is unfinished. It stopped after repeated Velona network errors (about 05:11 UTC, 6 December) and was not resumed. Its partial rows (`results/experiment_v4_shipped/`) are used for no claim |
| 4 | A new registered experiment ([EXPERIMENT_V5.md](EXPERIMENT_V5.md)) on a new frozen split (`test_v5`) tests one router shape against fixed baselines. v4 numbers are not mixed into v5 |

## Running it

Run by Ayush, not during implementation.

```powershell
$env:GROQ_API_KEY = "<set locally>"
$env:GEMINI_API_KEY = "<set locally>"
cargo run --release -p kisanroute -- experiment --split data/splits/test_v4.jsonl --out results/experiment_v4 --budget-inr 150
```

After an interruption or rate limit, repeat with `--resume`. The command refuses the offline mock. Every successful call is appended to `results/experiment_v4/calls.jsonl`. The spend figure is the app's configured modelled cost, because failures with no usage information cannot be reconciled with an invoice.

## Prior

On test_v2 (unedited) the router was 5.0 points below fixed T3, cost ratio 0.999 (`results/bakeoff_test_v2.md`, 180 graded MCQs). This is context, not a test_v4 result.

## What this does not show

| Limit | Why |
|---|---|
| Two splits, one seed | Not population-wide performance or replication across datasets |
| Mock behaviour | Not a substitute for live answers, billing or latency |
| Drift and outages | Provider or model drift, cache state, outages and network conditions can change a live result |
| MCQ accuracy | Not a pesticide-safety study and not real farmer conversations |
