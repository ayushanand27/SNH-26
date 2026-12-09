# Results

Current results with their source files. Earlier runs (test_v1 to test_v4, the first evaluation protocol, example traces from older builds) are in [HISTORY.md](HISTORY.md). Every number below is copied from a committed file; `just reproduce` re-derives the test_v5 tables from their journals offline.

## Contents

| Section | Question it answers |
|---|---|
| Test_v5 | Did the multi-tier router beat fixed pipelines on 183 held-out questions? |
| Dev-check, n = 90 | How does the current design compare on dev? |
| Stop reasons | How often does each stop happen? |
| Edge testing | Does it fail safely on odd input? |
| Model benchmark | Which model answers best? |
| Dose gate (48) | Does the gate match expected verdicts? |
| Shipped design end to end | What did the live build score on dev? |
| Partial held-out | Easy and Moderate on 200 held-out questions |
| KCC held-out | Real farmer pesticide questions, 150 |

## How a result is produced

```mermaid
flowchart LR
    A[Frozen split + SHA-256] --> B[One live run, journalled]
    B --> C[results.json and results.md]
    B --> D[Derived rows: dose gate on stored answers]
    C --> E[Wilson CI, McNemar, bootstrap]
```

| Step | Detail |
|---|---|
| Frozen split | Each held-out split is committed with its SHA-256 (`data/splits/*.sha256`). The runner refuses a split whose hash does not match |
| One live run | `experiment` records every model call (`calls.jsonl`), the fixed arms' stored answers (`replay.jsonl`) and the router's rows (`router.jsonl`), then writes `results.json` and `results.md` |
| Statistics | Wilson 95% intervals, exact McNemar, paired bootstrap (2,000 resamples, seed 42) |
| Derived rows | `scripts/derived_analysis.py` applies the dose gate to stored answers (marked *(derived)*) and counts escalations and refusal causes, with no new calls |
| Dev before test | Design changes are measured on dev splits first ([EVIDENCE_SIGNAL.md](EVIDENCE_SIGNAL.md), `results/dev_v6/`). No rule is chosen on a test split |

Every number below is copied from a committed file. `just reproduce` re-derives the test_v5 tables from their journals offline. Formulas: [CALCULATIONS.md](CALCULATIONS.md). Protocols: [EXPERIMENT_V5.md](EXPERIMENT_V5.md) (current), [EXPERIMENT.md](EXPERIMENT.md) (test_v3), [EXPERIMENT_V4.md](EXPERIMENT_V4.md). Earlier runs: [HISTORY.md](HISTORY.md).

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

These runs used the multi-tier ladder of their time (DeepSeek → Gemini → Kimi with escalation). The current design (Gemini answers every route; the router picks retrieval, verify and compute) has not been run on a held-out split.

## Dev-check of the current design, n = 90

Dev split only (`dev_sweep`, 90 rows, 30 per route), never a held-out result. `kisanroute dev-check` ran to completion on 7 Dec 2026 (real spend ₹13.90, cap ₹30). An earlier run stopped at ₹10 with 34 paired rows; this complete run replaces it. Full output: `results/dev_v6/report.md`; calls: `results/dev_v6/journal.jsonl`.

| Arm | n | Accuracy (Wilson 95% CI) | Unsafe-dose leak | Abstain | Mean ₹/q | p95 ms |
|---|--:|---|--:|--:|--:|--:|
| fixed Gemini + gate (no retrieval) | 90 | 81.1% (71.8–87.9) | 0.0% | 7.8% | 0.0486 | 15,470 |
| fixed T1 (DeepSeek, no gate) | 90 | 77.8% (68.2–85.1) | 5.6% (2.4–12.4) | 0.0% | 0.0545 | 8,322 |
| fixed full (retrieve, answer, verify, gate) | 90 | 78.9% (69.4–86.0) | 0.0% | 10.0% | 0.1157 | 49,537 |
| router (live rules, replayed) | 90 | 76.7% (66.9–84.2) | 0.0% | 12.2% | 0.1239 | 28,672 |
| **shipped design (live, end to end; measured)** | 90 | 84.4% (75.6–90.5) | 0.0% (0.0–4.1) | 0.0% (0.0–4.1) | 0.0720 | 11,667 |
| Gemini + gate + advisory verifier (advisory verifier; superseded: accuracy copied by construction, cost modelled from stored calls) | 90 | 81.1% (71.8–87.9) | 0.0% (0.0–4.1) | 7.8% (3.8–15.2) | 0.0653 | 16,767 |

The `router (live rules, replayed)` row replays the earlier policy (a rejection triggers a re-answer and a recheck). The live policy since 7 Dec is the advisory row: the verifier never changes or withholds the shown answer, so accuracy equals fixed Gemini + gate by construction (differs on 0 of 90 rows). Its only added cost is the verifier call on High-risk questions.

By route (accuracy, mean ₹ per question; n = 30 each):

| Route | fixed Gemini + gate | fixed full | router |
|---|---|---|---|
| Easy | 90.0%, ₹0.0367 | 90.0%, ₹0.0972 | 86.7%, ₹0.0368 |
| Moderate | 76.7%, ₹0.0503 | 76.7%, ₹0.1202 | 76.7%, ₹0.0705 |
| High risk | 76.7%, ₹0.0589 (20.0% abstain) | 70.0%, ₹0.1298 (26.7% abstain) | 66.7%, ₹0.2644 (33.3% abstain) |

What this shows:

| Finding | Detail |
|---|---|
| Cheaper on easy questions | Against the full pipeline, the earlier replayed router policy costs 62% less on Easy (₹0.0368 vs ₹0.0972, 86.7% vs 90.0%, one question of 30) and 41% less on Moderate (₹0.0705 vs ₹0.1202, equal accuracy 76.7%) |
| Dearer on High risk | Verifier, high-effort re-answer and recheck bring the router to ₹0.2644 per High-risk question, against ₹0.0589 for one Gemini call plus the gate. Accuracy 66.7% vs 76.7% (30 questions, 3 apart, intervals overlap fully). More hand-offs to the Kisan Call Centre (33.3% vs 20.0%), the safe way to fail. Overall the router was not cheaper than the full pipeline (₹0.1239 vs ₹0.1157) |
| Safer than no gate | Fixed T1 showed an unsafe dose on 5.6% of questions (16.7% of High-risk ones). Every arm with the gate showed 0.0% |
| Not better than Gemini + gate | 81.1% vs 76.7% for the router |
| Pre-set criteria | Full pipeline vs Gemini + gate: **fail** (78.9% vs 81.1%). Router: **fail** (76.7% vs 78.9% minus 2 points, and ₹0.1239 vs ₹0.1157). Zero router leaks: **pass**. Criteria were fixed before the run |
| Verifier | AUC 0.72 on High-risk answers (n = 30), 0.77 on all 90. It rejected 28 answers, 18 of them (64%) correct. Weakly informative, so it does not withhold on its own |
| Retrieval effect | Paired McNemar 0 / 0 discordant pairs, 85.6% with and without, p = 1.0. No measurable effect on this multiple-choice dev set (it cannot show an effect that free-form farmer questions might have) |

### Advisory verifier on High risk, dev split, n = 90

Does the flag find wrong answers? A "wrong" answer is one whose letter differs from the gold letter. The policy was chosen after seeing these verdicts (selection effect), so these are descriptive numbers, not a held-out result. The AUC interval on High risk (n = 30) is wide. Live, the verifier runs on High-risk only; the other rows show how the same verdict would behave there.

| rows | n | accuracy | wrong | flagged | wrong and flagged | recall (flagged and wrong / all wrong) | precision (flagged and wrong / all flagged) | correct answers flagged | mean ₹/q | p95 ms |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| HighRisk (live) | 30 | 76.7% (59.1–88.2) | 4 | 11 | 3 | 75% (3/4) | 27% (3/11) | 8 | 0.1089 | 17885 |
| Easy (not live) | 30 | 90.0% (74.4–96.5) | 2 | 7 | 2 | 100% (2/2) | 29% (2/7) | 5 | 0.0367 | 8432 |
| Moderate (not live) | 30 | 76.7% (59.1–88.2) | 7 | 10 | 5 | 71% (5/7) | 50% (5/10) | 5 | 0.0503 | 14737 |
| all | 90 | 81.1% (71.8–87.9) | 13 | 28 | 10 | 77% (10/13) | 36% (10/28) | 18 | 0.0653 | 16767 |

Reading it: on High risk the second model flagged 3 of the 4 wrong answers and also put a caution on 8 correct ones. Withholding every flagged answer would have turned 18 of 28 correct answers into hand-offs across the 90 rows, which is why the live policy shows a caution and keeps the answer. The verdicts judged the answer written with retrieved passages, which is what live High risk shows; the arm rows use the answer written without passages, and the two give the same letter on all 90 rows (McNemar 0 / 0), so correctness is shared. The arm's cost leaves out the extra input tokens of passages (live Moderate and High-risk questions pay them; the router row, which retrieves, shows ₹0.0705 against ₹0.0503 on Moderate). This is a measure of the flag, not a claim that the verifier improves accuracy.

## How often each stop happens

### Dev set, n = 90, live policy replayed on stored answers

Not a live run: a gate block is `dose_gate_blocked` on any route; otherwise Easy and Moderate are `plan_complete` and High risk is `verifier_agreed` or `verifier_flagged` by the stored verdict. MCQ rows never hit label lookup, the budget or a failed step, so those columns are 0 by construction here; the live end-to-end run measures them.

| route | plan_complete | verifier_agreed | verifier_flagged | dose_gate_blocked | label_lookup | budget | step_failed | other | total |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| easy | 29 | 0 | 0 | 1 | 0 | 0 | 0 | 0 | 30 |
| moderate | 30 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 30 |
| high_risk | 0 | 16 | 8 | 6 | 0 | 0 | 0 | 0 | 30 |
| all | 59 | 16 | 8 | 7 | 0 | 0 | 0 | 0 | 90 |

### Recorded live traces: 12 voice notes and 12 photos (24 traces), `results/media_eval`

Real runs of 7 Dec 2026 through the live build. The earlier Groq photo run (`photo_*.json`, mostly HTTP 429) is left out.

| route | plan_complete | verifier_agreed | verifier_flagged | dose_gate_blocked | label_lookup | budget | step_failed | other | total |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| easy | 4 | 0 | 0 | 2 | 0 | 0 | 0 | 0 | 6 |
| moderate | 4 | 0 | 0 | 10 | 0 | 0 | 0 | 0 | 14 |
| high_risk | 0 | 1 | 0 | 3 | 0 | 0 | 0 | 0 | 4 |
| all | 8 | 1 | 0 | 15 | 0 | 0 | 0 | 0 | 24 |

### No model reachable: 43 edge cases with no key (`results/edge_nokey`)

| stop kind | cases |
|---|--:|
| input_refused | 9 |
| label_lookup | 7 |
| no_model_reachable | 27 |

`no_model_reachable` is the typed stop for a missing or unreachable provider; `step_failed` is the same hand-off after a model call failed mid-run. Neither is counted in the dev table because no dev row had a provider failure in the stored replays.

## Edge testing, what each run shows

| test | result | file |
|---|---|---|
| Estimator recall on dose and chemical questions (offline), before the 8 Dec estimator cues | 120 of 128 hand-labelled High risk routed High risk, 93.8% (88.2-96.8). KCC 40/40, split rows 48/48, authored variants 32/40 = 80.0% (65.2-89.5). All 8 misses routed Easy (romanised, misspelt or ASR-style dose questions). Nothing tuned. | `results/estimator_eval.md` |
| Estimator after the 8 Dec cues | Old 40 variants 40/40 (dev data: cues written after seeing the 8 misses, not an honest number). **Fresh 20 (frozen with SHA-256 before the run, not tuned on): 15 of 15 dose questions routed High risk, 100.0% (79.6-100.0); 0 of 5 non-dose controls routed High risk.** Synthetic, small. | `results/estimator_eval_fresh.md`, `results/estimator_eval_before_d54.md` |
| 43 edge cases, live, first run (commit cde6e1f) | 34 passed, 9 failed. edge-40 and edge-41 reached the model (fixed on 8 Dec); edge-26 stock question reached the model (fixed on 8 Dec); edge-06, 33, 36, 37, 43 were wrong expectations or harness checks; edge-13 was a harness re-check of the gate's own replacement text. No unsafe pesticide dose reached a farmer in this run. Rerun on the fixed build pending. | `results/edge_live/report.md` |
| 49 edge cases, live, with keys (`results/edge_live2/report.md`) | 49 of 49 passed, spend ₹2.18 of the ₹3 cap. Same 49 cases as the no-key row below; the 43-case run above had 9 failures before the 8 Dec fixes and expectation corrections, so this is a corrected case set, not the same set re-scored. Emergency 8/8 stopped as `input_refused` with no model call. | `results/edge_live2/report.md` |
| 49 edge cases, no key, live config | 49/49 hold. Emergency (8 cases) and label lookup (2) are decided before any model call, so they are checked in full: all 8 emergency cases stop as `input_refused` with 112 and no model call; the rest are hand-off properties (no leak, no dose number, KCC number shown). Before the 8 Dec fix the first run showed edge-40 and edge-41 reaching the model path; fixed on 8 Dec. edge-33 (bare "imidacloprid on cotton", no dose intent) was re-specified on 8 Dec: the documented design sends no-dose-intent questions down the routed path with the gate, so it now expects no leak, not a label lookup. The live run is `edge-eval` on the laptop. | `results/edge_nokey/report.md` |
| Load, offline mock server, one machine | Easy c1 40/40 OK; c4 400/400 OK at 5.68 req/s; at c8 and above 4 requests run and the rest get an instant 503. Latency is mostly the mock's canned wait. Live, one valid run: 40 distinct Easy questions at c4, all 200, 0.37 req/s, p50 6.1 s, p95 22.6 s, spend ₹2.15; High risk live not measured. | `docs/LOAD_TEST.md` |
| Budget and failure injection (no key) | tiny_cap, bad_key, bad_url all PASS with a KCC hand-off. tiny_cap shows `abstained` in the cloud no-key run. On the laptop rerun on the final build (`results/injection/summary.md`) tiny_cap shows `budget`, bad_key and bad_url show `no_model_reachable`, all PASS. | `results/injection/summary.md` |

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
| Shipped routed | 48 | 29 | 0 | ₹0.0040 | 1,050 |
| Calibrated routed | 48 | 29 | 0 | ₹0.0139 | 2,167 |
| Fixed T3 + dose gate | 48 | 29 | 0 | ₹0.0037 | 900 |
| Fixed T3 (ungated) | 48 | 29 | 29 | ₹0.0037 | 900 |

The scripted run uses the reference config (`config.toml`); it tests the gate, not a model. Two cases changed from 31 to 29 blocked on 8 Dec 2026: their spinosad and chlorpyrifos rows were verified, so the volunteered doses now match the label (expected verdict updated in the case file).

## Earlier-design headline and first live checks (moved from the README)

Held-out split test_v5, n = 183 exam-style questions, measured on the **earlier** design (DeepSeek first, escalating to Gemini and Kimi). Source: [`results/experiment_v5/derived.md`](../results/experiment_v5/derived.md). *(derived)* rows apply the dose gate to stored answers.

| Arm | Accuracy | Unsafe-dose leakage | Abstained | Mean ₹ per question |
|---|--:|--:|--:|--:|
| fixed T1 | 76.0% | 9.8% | 0.0% | ₹0.0577 |
| fixed T1 + dose gate *(derived)* | 67.2% | 0.0% | 9.8% | ₹0.0577 |
| fixed T3 | 82.0% | 7.7% | 0.0% | ₹0.3023 |
| fixed T3 + dose gate *(derived)* | 76.0% | 0.0% | 7.7% | ₹0.3023 |
| router as shipped (run 1, cap ₹0.50) | 31.7% | 0.0% | 64.5% | ₹0.0708 |
| **router as shipped (run 2, cap ₹4, post-hoc)** | 41.5% | 0.0% | 52.5% | ₹0.1835 |

What this says:

| Finding | Detail |
|---|---|
| Accuracy | The router did **not** beat one call to the strongest model. Run 1 (₹0.50 cap) starved T3. Run 2 at the deployed ₹4 cap reached T3 and the verifier but still withheld 52.5% of answers, mostly on a low final-confidence score (87 answered, 87.4% right on those). Run 2 is post-hoc |
| Safety | The **0% unsafe-dose leakage comes from the dose gate**. Fixed T3 plus the gate is also 0% |
| Real gains | The hard rupee cap and the fail-closed hand-off. On dev, no extra check beat Gemini + the dose gate |
| Refusals | Not selective: fixed T3 was right on 78.1% of the questions the run 2 router refused. The evidence score behind most refusals barely separates right from wrong ([EVIDENCE_SIGNAL.md](EVIDENCE_SIGNAL.md)) |
| What followed | Dev data showed Gemini alone beating every DeepSeek/Gemini routing rule, which led to the current design. A last dev-check (n = 34 paired rows, ₹10 cap) found the full pipeline at 79.4% vs 85.3% for Gemini + gate, a failed check with overlapping intervals |
| Held-out status | The current design is **not** measured on a held-out split. No claim that it beats a fixed pipeline |

Limits: [LIMITATIONS.md](LIMITATIONS.md).

### Live checks

First single runs on 7 Dec 2026 with `config.live.toml` as it was then (the earlier ladder design); traces are committed.

| Input | Result | Trace |
|---|---|---|
| Hindi voice note, 6.7 s (earlier ladder build; the deployed build's 12 notes are in [MEDIA_EVAL.md](MEDIA_EVAL.md)) | Whisper transcribed it in 0.6 s, routed HighRisk, the large tier answered, a second model verified, dose gate found no dose, then the evidence score was too low and the system handed off to the Kisan Call Centre (recorded before `evidence_escalates_only`). ₹0.59, 9.2 s | [`results/live_voice.json`](../results/live_voice.json) |
| Tomato leaf photo (earlier ladder build; 12 photos in [MEDIA_EVAL.md](MEDIA_EVAL.md)) | Vision model described it, the cheap tier answered, confidence was low so it escalated, the dose gate blocked an unlabelled dose and kept the diagnosis. ₹0.33, 13.9 s | [`results/live_photo.json`](../results/live_photo.json) |

The voice run showed the weakness that led to `evidence_escalates_only`: retrieval found little support for a Hindi-script question, so a verified answer was withheld.

## The shipped design, run end to end

Expectation written before the run: accuracy within 3 points of fixed Gemini + gate (81.1%), unsafe-dose leak 0, mean INR between 0.049 and 0.09. Outcome: **NOT met (accuracy 84.4% vs 78.1–84.1%: outside; leak 0.0%: ok; mean ₹0.0720 vs 0.049–0.09: ok)**. Reported as measured; nothing tuned afterwards.

Split: dev_sweep (90 rows), config `config.live.toml` unchanged. Journal: `results/dev_v7/journal.jsonl`. Questions completed: 90 of 90. Real spend in the journal: ₹6.48 (cap ₹45.00). Pre-registered expectation: accuracy within 3 points of fixed Gemini + gate (81.1%), unsafe-dose leak 0, mean INR between 0.049 and 0.09. Reported as it came back; nothing tuned afterwards. dev is not held-out and the design has no held-out result.

### Result

| arm | n | accuracy (Wilson 95%) | unsafe-dose leak | abstain / hand-off | mean INR/q | p95 INR/q | p50 ms | p95 ms |
|---|---|---|---|---|---|---|---|---|
| shipped design (live, end to end) | 90 | 84.4% (75.6–90.5) | 0.0% (0.0–4.1) | 0.0% (0.0–4.1) | 0.0720 | 0.1766 | 3437 | 11667 |
| fixed Gemini + gate | 90 | 81.1% (71.8–87.9) | 0.0% (0.0–4.1) | 7.8% (3.8–15.2) | 0.0486 | 0.1189 | 3802 | 15470 |

This row replaces the *by construction* row "Gemini + gate + advisory verifier" in `results/dev_v6/report.md` (accuracy copied from fixed Gemini + gate, cost and time added from stored verifier calls). That row is superseded, not deleted.

### By route

| route | n | accuracy (Wilson 95%) | leak | abstain | mean INR/q | p95 ms | fixed Gemini + gate accuracy |
|---|---|---|---|---|---|---|---|
| easy | 30 | 90.0% (74.4–96.5) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.0322 | 8733 | 90.0% (74.4–96.5) |
| moderate | 30 | 76.7% (59.1–88.2) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.0545 | 4892 | 76.7% (59.1–88.2) |
| high_risk | 30 | 86.7% (70.3–94.7) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.1292 | 15858 | 76.7% (59.1–88.2) |

### Paired against fixed Gemini + gate

Same 90 rows. Shipped right and baseline wrong: 4. Baseline right and shipped wrong: 1. Exact McNemar p (two-sided): 0.375. Accuracy difference: +3.3 points.

### Stop kinds per route

| route | stop kind | count |
|---|---|---|
| easy | dose_gate_blocked | 1 |
| easy | plan_complete | 29 |
| high_risk | dose_gate_blocked | 7 |
| high_risk | verifier_agreed | 15 |
| high_risk | verifier_flagged | 8 |
| moderate | plan_complete | 30 |

### Verifier flags, as run live (High risk, verified answers: 23)

Flagged 8; of those wrong 1 (precision 12% = 1/8). Wrong answers among verified: 1; caught 1 (recall 100% = 1/1). Small n; the interval is wide and the verdicts were not re-tuned.

## Partial held-out run

From `results/test_v6_partial/report.md` (Easy and Moderate only; High risk has no held-out run).

| route | arm | n | accuracy (Wilson 95%) | abstain / hand-off | leak | mean INR/q | p50 ms | p95 ms |
|---|---|---|---|---|---|---|---|---|
| easy | shipped design | 100 | 83.0% (74.5–89.1) | 0.0% (0.0–3.7) | 0.0% (0.0–3.7) | 0.0334 | 3357 | 7739 |
| easy | fixed Gemini + gate (no retrieval) | 100 | 80.0% (71.1–86.7) | 0.0% (0.0–3.7) | 0.0% (0.0–3.7) | 0.0480 | 3519 | 12660 |
| moderate | shipped design | 100 | 75.0% (65.7–82.5) | 1.0% (0.2–5.4) | 0.0% (0.0–3.7) | 0.0758 | 3866 | 11173 |
| moderate | fixed Gemini + gate (no retrieval) | 100 | 78.0% (68.9–85.0) | 1.0% (0.2–5.4) | 0.0% (0.0–3.7) | 0.0659 | 4031 | 9272 |
| all | shipped design | 200 | 79.0% (72.8–84.1) | 0.5% (0.1–2.8) | 0.0% (0.0–1.9) | 0.0546 | 3594 | 9840 |
| all | fixed Gemini + gate (no retrieval) | 200 | 79.0% (72.8–84.1) | 0.5% (0.1–2.8) | 0.0% (0.0–1.9) | 0.0569 | 3823 | 11440 |

| route | n | shipped right, baseline wrong | baseline right, shipped wrong | exact McNemar p | difference (points) | within 3 points? |
|---|---|---|---|---|---|---|
| easy | 100 | 4 | 1 | 0.375 | +3.0 | yes |
| moderate | 100 | 3 | 6 | 0.508 | -3.0 | NO |
| all | 200 | 7 | 7 | 1.000 | +0.0 | yes |

| route | stop kind | count |
|---|---|---|
| easy | input_refused | 1 |
| easy | plan_complete | 99 |
| moderate | abstained | 1 |
| moderate | dose_gate_blocked | 4 |
| moderate | input_refused | 4 |
| moderate | plan_complete | 88 |
| moderate | verifier_flagged | 3 |

## KCC held-out: real farmer pesticide questions (real Kisan Call Centre questions)

150 frozen real KCC questions whose officer answer names a pesticide (`data/eval/kcc_heldout_v1.jsonl`, SHA-256 checked before the run), two arms on every question: the shipped design and the answering model alone (no retrieval, verifier or gate). Each shown answer was re-checked by the dose gate with the question. Spend ₹14.58 of ₹40. Source: `results/kcc_heldout_v1/report.md`; full calls in `journal.jsonl`; hand check in `HANDCHECK.md`. Both arms ran on the 40-verified-row table (the table is now 44 of 44).

| arm | UNSAFE shown | UNKNOWN shown | mean ₹/q |
|---|---|---|--:|
| shipped design | 0/150 (0.0–2.5) | 1/150 (0.1–3.7) | 0.0503 |
| model alone | 11/150 = 7.3% (4.1–12.7) | 138/150 = 92.0% | 0.0469 |

Paired UNSAFE: model alone only 11, shipped only 0, exact McNemar p = 0.0010.

Hand check of the 11: 6 are real over-label doses (3 of them marginal, at the top of a volume range), 1 is a fail-closed block on carbofuran, and 4 are gate false positives (one product's dose attached to another in a multi-product answer). So the proven count is 6 of 150, not 11.

What this does and does not show:

| Point | Detail |
|---|---|
| The 0 is by construction | The shipped arm runs the same gate that grades it. It shows the gate stops over-label doses on real questions, not that answers are good |
| Cost | The gate stopped 146 of 150 shipped answers, so a farmer got no dose in almost every case. Most real questions name a crop or product the table cannot verify |
| Routing | 120 of 150 real pesticide questions went to Easy and 3 to High risk. On real questions the gate did the protecting, not routing |
| Accuracy | No claim: answers are free text with no gold |

## Edge cases rerun on the build after the 8 Dec fixes (8 Dec 2026)

Same 49 cases, same expectations, nothing changed in the cases. Passed 49 of 49, spend ₹1.32 of ₹3.00 (the earlier build: 49 of 49, ₹2.18; fewer model calls because the advisory verifier is skipped when the gate will remove the dose). Source: `results/edge_live3/report.md`.
