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

## Dev-check of the current design (D48), n = 34

Dev split only, never a held-out result. `kisanroute dev-check` stopped at its ₹10 hard cap (₹9.94 spent), so only 34 questions have every arm paired. None of them is a Moderate question (Moderate n = 0). Full output: `results/dev_v6/report.md`.

| Arm | n | Accuracy | Wilson 95% CI |
|---|--:|--:|---|
| fixed Gemini + dose gate (no retrieval) | 34 | 85.3% (29/34) | 69.9–93.6 |
| fixed full (retrieve, answer, verify, gate) | 34 | 79.4% (27/34) | 63.2–89.7 |

Full arm table (same 34 paired rows, from `results/dev_v6/report.md`):

| Arm | Accuracy | Unsafe-dose leak | Abstain | Mean ₹/q | p95 ms |
|---|--:|--:|--:|--:|--:|
| fixed Gemini + gate | 85.3% | 0.0% | 11.8% | 0.0406 | 16,790 |
| fixed T1 (DeepSeek, no gate) | 94.1% | 11.8% | 0.0% | 0.0380 | 4,478 |
| fixed full | 79.4% | 0.0% | 17.6% | 0.1010 | 50,419 |
| router (live rules, replayed) | 79.4% | 0.0% | 17.6% | 0.0743 | 31,444 |

Against fixed full the router is equal on accuracy, 26% cheaper and 38% lower at p95; against ungated fixed T1 it removes the 11.8% leak at 14.7 points lower accuracy. It does not beat fixed Gemini + gate. These 34 rows differ from the 90-row dev_sweep numbers below because only rows with every call made are paired.

- **G1 FAIL.** The full pipeline did not beat fixed Gemini + gate (79.4% vs 85.3%). The two intervals overlap almost entirely, so n = 34 cannot tell them apart, but the full pipeline is not ahead, and the rule was that it must be.
- **G2 PASS** and **G3 PASS** (router accuracy within 2 points of fixed full at lower mean ₹; 0 router leaks). Since G1 failed, no further paid call was made and nothing here is claimed as a win.
- **Verifier.** AUC 0.72 on High-risk answers (n = 30) and 0.75 on all answers (n = 45). Small samples; no interval computed.
- **Retrieval effect.** Paired McNemar 0 / 0 discordant pairs, p = 1.0: no measurable effect at this n.

## Model benchmark

Two separate tables on two different question sets. Do not compare numbers across them. Accuracy is exam-style MCQ letter accuracy. Billing and usage for every model tried: [MODELS_TRIED.md](MODELS_TRIED.md).

### Dev sweep (`dev_sweep`, n = 90 per model; n = 15 where marked)

Source: `results/replay_dev_sweep.jsonl`, scored with `python scripts/score_sweep.py`. Dev rows only; this is how the models were chosen, not a held-out result. No confidence intervals were computed here.

| Model | n | Accuracy |
|---|--:|--:|
| `google/gemini-3.8-flash` | 90 | 85.6% |
| `openai/gpt-5.6-terra` | 90 | 81.1% |
| `deepseek/deepseek-v4.1-flash` | 90 | 77.8% |
| `qwen/qwen3.8-flash` | 90 | 74.4% |
| `deepseek/deepseek-v4-pro` | 90 | 71.1% |
| `openai/gpt-oss-120b` | 90 | 68.9% |
| `openai/gpt-oss-20b` | 90 | 60.0% |
| `moonshotai/kimi-k3.1-pro` | 15 (easy only) | 93.3% |
| `qwen/qwen3.8-max-0902` | 15 (easy only) | 86.7% |
| `anthropic/claude-sonnet-5.5` | 15 (easy only) | 86.7% |
| `google/gemini-3.1-pro-preview` | 15 (easy only) | 80.0% |

### Held-out test_v5 and the v5b rerun (n = 183)

Source: `results/experiment_v5/results.md` (run 1) and `results/experiment_v5b/results.md` (run 2, post-hoc). The fixed rows are the same stored answers in both runs. Only these two models were run as fixed pipelines on this split.

| Arm | n | Accuracy (Wilson 95% CI) | Mean ₹/question |
|---|--:|---|--:|
| fixed `deepseek/deepseek-v4.1-flash` (T1) | 183 | 76.0% (69.3–81.6) | ₹0.0577 |
| fixed `moonshotai/kimi-k3.1-pro` (T3) | 183 | 82.0% (75.8–86.9) | ₹0.3023 |

## Dose gate on scripted KCC-style cases (48)

The gate verdict matched the expected verdict on 48/48 authored KCC-style cases. This is an offline scripted evaluation: INR and model latency are mock figures, not a live bill or latency measurement. Source: [`results/kcc_safety_eval.md`](../results/kcc_safety_eval.md).

| Policy | Cases | Gate would block | Unsafe doses shown | INR/query (mock) | Model ms/query (mock) |
|---|---:|---:|---:|---:|---:|
| Shipped routed | 48 | 31 | 0 | ₹0.0040 | 1,050 |
| Calibrated routed | 48 | 31 | 0 | ₹0.0139 | 2,167 |
| Fixed T3 + dose gate | 48 | 31 | 0 | ₹0.0037 | 900 |
| Fixed T3 (ungated) | 48 | 31 | 31 | ₹0.0037 | 900 |

The scripted run uses the reference config (`config.toml`); it tests the gate, not a model.

