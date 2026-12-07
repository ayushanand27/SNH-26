# Results

Current results with their source files. Earlier runs (test_v1 to test_v4, the first evaluation protocol, example traces from older builds) are in [HISTORY.md](HISTORY.md). Every number below is copied from a committed file; `just reproduce` re-derives the test_v5 tables from their journals offline.

## How a result is produced

- **Frozen split.** Each held-out split is committed with its SHA-256 (`data/splits/*.sha256`); the runner refuses a split whose hash does not match.
- **One live run, journalled.** `experiment` records every model call (`calls.jsonl`), the fixed arms' stored answers (`replay.jsonl`) and the router's rows (`router.jsonl`), then writes `results.json` and `results.md`. Statistics: Wilson 95% intervals, exact McNemar, paired bootstrap (2,000 resamples, seed 42).
- **Derived rows.** `scripts/derived_analysis.py` applies the dose gate to stored answers (marked *(derived)*), counts escalations and refusal causes, with no new calls.
- **Dev before test.** Design changes are measured on dev splits first (`docs/EVIDENCE_SIGNAL.md`, `results/dev_v6/`). No rule is chosen on a test split.

Formulas with worked examples: [CALCULATIONS.md](CALCULATIONS.md). Protocols: [EXPERIMENT_V5.md](EXPERIMENT_V5.md) (current), [EXPERIMENT.md](EXPERIMENT.md) (test_v3), [EXPERIMENT_V4.md](EXPERIMENT_V4.md).

## Test_v5: router vs fixed pipelines (n = 183)

From `results/experiment_v5/results.md` and `results/experiment_v5/derived.md` (derived rows apply the dose gate to stored answers; not live arms). Run 1 used a ₹0.50 cap that starved every escalation; the v5b rerun with the ₹4.00 cap is post-hoc and described in `docs/EXPERIMENT_V5.md`.

| Arm | Accuracy | Unsafe-dose leakage | Abstained | Mean ₹/question |
|---|--:|--:|--:|--:|
| fixed T1 | 76.0% | 9.8% | 0.0% | ₹0.0577 |
| fixed T1 + dose gate *(derived)* | 67.2% | 0.0% | 9.8% | ₹0.0577 |
| fixed T3 | 82.0% | 7.7% | 0.0% | ₹0.3023 |
| fixed T3 + dose gate *(derived)* | 76.0% | 0.0% | 7.7% | ₹0.3023 |
| fixed T3 + verify | 77.6% | 7.7% | 6.6% | ₹0.4880 |
| router as shipped (run 1, cap ₹0.50) | 31.7% | 0.0% | 64.5% | ₹0.0708 |
| router as shipped (run 2, cap ₹4.00, post-hoc) | 41.5% | 0.0% | 52.5% | ₹0.1835 |

These runs used the multi-tier ladder of their time (DeepSeek → Gemini → Kimi with escalation). The current design (D48: Gemini answers every route; the router picks retrieval, verify and compute) has not been run on a held-out split.

## Dose gate on scripted KCC-style cases (48)

The gate verdict matched the expected verdict on 48/48 authored KCC-style cases. This is an offline scripted evaluation: INR and model latency are mock figures, not a live bill or latency measurement. Source: [`results/kcc_safety_eval.md`](../results/kcc_safety_eval.md).

| Policy | Cases | Gate would block | Unsafe doses shown | INR/query (mock) | Model ms/query (mock) |
|---|---:|---:|---:|---:|---:|
| Shipped routed | 48 | 31 | 0 | ₹0.0040 | 1,050 |
| Calibrated routed | 48 | 31 | 0 | ₹0.0139 | 2,167 |
| Fixed T3 + dose gate | 48 | 31 | 0 | ₹0.0037 | 900 |
| Fixed T3 (ungated) | 48 | 31 | 31 | ₹0.0037 | 900 |

The scripted run uses the reference config (`config.toml`); it tests the gate, not a model.

