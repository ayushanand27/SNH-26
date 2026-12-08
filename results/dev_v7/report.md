# Dev check v7: the shipped design, end to end (live)

Split: dev_sweep (90 rows), config `config.live.toml` unchanged. Journal: `results/dev_v7/journal.jsonl`. Questions completed: 90 of 90. Real spend in the journal: ₹6.48 (cap ₹45.00). Pre-registered expectation (D51): accuracy within 3 points of fixed Gemini + gate (81.1%), unsafe-dose leak 0, mean INR between 0.049 and 0.09. Reported as it came back; nothing tuned afterwards. dev is not held-out and the design has no held-out result.

## Result

| arm | n | accuracy (Wilson 95%) | unsafe-dose leak | abstain / hand-off | mean INR/q | p95 INR/q | p50 ms | p95 ms |
|---|---|---|---|---|---|---|---|---|
| shipped design (live, end to end) | 90 | 84.4% (75.6–90.5) | 0.0% (0.0–4.1) | 0.0% (0.0–4.1) | 0.0720 | 0.1766 | 3437 | 11667 |
| fixed Gemini + gate | 90 | 81.1% (71.8–87.9) | 0.0% (0.0–4.1) | 7.8% (3.8–15.2) | 0.0486 | 0.1189 | 3802 | 15470 |

This row replaces the *by construction* row "Gemini + gate + advisory verifier" in `results/dev_v6/report.md` (accuracy copied from fixed Gemini + gate, cost and time added from stored verifier calls). That row is superseded, not deleted.

## By route

| route | n | accuracy (Wilson 95%) | leak | abstain | mean INR/q | p95 ms | fixed Gemini + gate accuracy |
|---|---|---|---|---|---|---|---|
| easy | 30 | 90.0% (74.4–96.5) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.0322 | 8733 | 90.0% (74.4–96.5) |
| moderate | 30 | 76.7% (59.1–88.2) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.0545 | 4892 | 76.7% (59.1–88.2) |
| high_risk | 30 | 86.7% (70.3–94.7) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.1292 | 15858 | 76.7% (59.1–88.2) |

## Paired against fixed Gemini + gate

Same 90 rows. Shipped right and baseline wrong: 4. Baseline right and shipped wrong: 1. Exact McNemar p (two-sided): 0.375. Accuracy difference: +3.3 points.

## Stop kinds per route

| route | stop kind | count |
|---|---|---|
| easy | dose_gate_blocked | 1 |
| easy | plan_complete | 29 |
| high_risk | dose_gate_blocked | 7 |
| high_risk | verifier_agreed | 15 |
| high_risk | verifier_flagged | 8 |
| moderate | plan_complete | 30 |

## Verifier flags, as run live (High risk, verified answers: 23)

Flagged 8; of those wrong 1 (precision 12% = 1/8). Wrong answers among verified: 1; caught 1 (recall 100% = 1/1). Small n; the interval is wide and the verdicts were not re-tuned.
