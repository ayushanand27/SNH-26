# Partial held-out run: test_v6_partial (Easy and Moderate only)

Split `data/splits/test_v6_partial.jsonl` (200 rows). Pairs completed: 200 of 200. Real spend ₹22.30 (cap ₹25.00). Pre-registered in D52 before any run: accuracy of the shipped design within 3 points of fixed Gemini + gate on each route; the retrieval effect is the paired comparison below, reported either way; no tuning afterwards. **High risk has no fresh rows, so there is no held-out run of High risk.** Same grader as the dev arms.

| route | arm | n | accuracy (Wilson 95%) | abstain / hand-off | leak | mean INR/q | p50 ms | p95 ms |
|---|---|---|---|---|---|---|---|---|
| easy | shipped design | 100 | 83.0% (74.5–89.1) | 0.0% (0.0–3.7) | 0.0% (0.0–3.7) | 0.0334 | 3357 | 7739 |
| easy | fixed Gemini + gate (no retrieval) | 100 | 80.0% (71.1–86.7) | 0.0% (0.0–3.7) | 0.0% (0.0–3.7) | 0.0480 | 3519 | 12660 |
| moderate | shipped design | 100 | 75.0% (65.7–82.5) | 1.0% (0.2–5.4) | 0.0% (0.0–3.7) | 0.0758 | 3866 | 11173 |
| moderate | fixed Gemini + gate (no retrieval) | 100 | 78.0% (68.9–85.0) | 1.0% (0.2–5.4) | 0.0% (0.0–3.7) | 0.0659 | 4031 | 9272 |
| all | shipped design | 200 | 79.0% (72.8–84.1) | 0.5% (0.1–2.8) | 0.0% (0.0–1.9) | 0.0546 | 3594 | 9840 |
| all | fixed Gemini + gate (no retrieval) | 200 | 79.0% (72.8–84.1) | 0.5% (0.1–2.8) | 0.0% (0.0–1.9) | 0.0569 | 3823 | 11440 |

## Paired: shipped design against fixed Gemini + gate

| route | n | shipped right, baseline wrong | baseline right, shipped wrong | exact McNemar p | difference (points) | within 3 points? |
|---|---|---|---|---|---|---|
| easy | 100 | 4 | 1 | 0.375 | +3.0 | yes |
| moderate | 100 | 3 | 6 | 0.508 | -3.0 | NO |
| all | 200 | 7 | 7 | 1.000 | +0.0 | yes |

## Stop kinds, shipped design

| route | stop kind | count |
|---|---|---|
| easy | input_refused | 1 |
| easy | plan_complete | 99 |
| moderate | abstained | 1 |
| moderate | dose_gate_blocked | 4 |
| moderate | input_refused | 4 |
| moderate | plan_complete | 88 |
| moderate | verifier_flagged | 3 |
