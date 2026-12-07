# Dev check of the single-answer-tier design (D48)

Split: dev_sweep (90 rows). Stored answers: `results/replay_dev_sweep.jsonl`. New calls: `results/dev_v6/journal.jsonl`. Real (uncached) spend recorded in the journal: ₹9.94 (cap ₹10.00).

Rows left out of the arm table (calls not made): 11 lacking re-answer and recheck; 45 lacking verifier verdict.

## Verifier verdict vs correctness (A1 rule: AUC < 0.65 may not withhold)

| rows | n | AUC | rejected | correct among rejected | rule |
|---|--:|--:|--:|--:|---|
| HighRisk | 30 | 0.72 | 11 | 8 (73%) | may withhold |
| all | 45 | 0.75 | 16 | 12 (75%) | may withhold |

## Does retrieval change accuracy? (answer tier, same compute, paired)

n = 34: with retrieval 94.1%, without 94.1%; McNemar exact (with wins / without wins) 0 / 0, p = 1.0000.

## Arms (paired rows only)

| arm | n | accuracy (Wilson 95% CI) | unsafe-dose leak | abstain | mean ₹/q | p95 ₹/q | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| fixed Gemini + gate | 34 | 85.3% (69.9–93.6) | 0.0% (0.0–10.2) | 11.8% (4.7–26.6) | 0.0406 | 0.0839 | 3552 | 16790 |
| fixed T1 | 34 | 94.1% (80.9–98.4) | 11.8% (4.7–26.6) | 0.0% (0.0–10.2) | 0.0380 | 0.0776 | 2648 | 4478 |
| fixed full | 34 | 79.4% (63.2–89.7) | 0.0% (0.0–10.2) | 17.6% (8.3–33.5) | 0.1010 | 0.1597 | 6941 | 50419 |
| router (live rules, replayed) | 34 | 79.4% (63.2–89.7) | 0.0% (0.0–10.2) | 17.6% (8.3–33.5) | 0.0743 | 0.1592 | 6270 | 31444 |

### easy

| arm | n | accuracy (Wilson 95% CI) | unsafe-dose leak | abstain | mean ₹/q | p95 ₹/q | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| fixed Gemini + gate | 15 | 86.7% (62.1–96.3) | 0.0% (0.0–20.4) | 6.7% (1.2–29.8) | 0.0337 | 0.0532 | 3503 | 11661 |
| fixed T1 | 15 | 93.3% (70.2–98.8) | 0.0% (0.0–20.4) | 0.0% (0.0–20.4) | 0.0365 | 0.0701 | 2624 | 5203 |
| fixed full | 15 | 86.7% (62.1–96.3) | 0.0% (0.0–20.4) | 6.7% (1.2–29.8) | 0.0944 | 0.1371 | 6421 | 51092 |
| router (live rules, replayed) | 15 | 86.7% (62.1–96.3) | 0.0% (0.0–20.4) | 6.7% (1.2–29.8) | 0.0337 | 0.0532 | 3503 | 11661 |

### moderate

| arm | n | accuracy (Wilson 95% CI) | unsafe-dose leak | abstain | mean ₹/q | p95 ₹/q | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| fixed Gemini + gate | 0 | 0.0% (0.0–0.0) | 0.0% (0.0–0.0) | 0.0% (0.0–0.0) | 0.0000 | 0.0000 | 0 | 0 |
| fixed T1 | 0 | 0.0% (0.0–0.0) | 0.0% (0.0–0.0) | 0.0% (0.0–0.0) | 0.0000 | 0.0000 | 0 | 0 |
| fixed full | 0 | 0.0% (0.0–0.0) | 0.0% (0.0–0.0) | 0.0% (0.0–0.0) | 0.0000 | 0.0000 | 0 | 0 |
| router (live rules, replayed) | 0 | 0.0% (0.0–0.0) | 0.0% (0.0–0.0) | 0.0% (0.0–0.0) | 0.0000 | 0.0000 | 0 | 0 |

### high_risk

| arm | n | accuracy (Wilson 95% CI) | unsafe-dose leak | abstain | mean ₹/q | p95 ₹/q | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| fixed Gemini + gate | 19 | 84.2% (62.4–94.5) | 0.0% (0.0–16.8) | 15.8% (5.5–37.6) | 0.0461 | 0.0895 | 3601 | 16625 |
| fixed T1 | 19 | 94.7% (75.4–99.1) | 21.1% (8.5–43.3) | 0.0% (0.0–16.8) | 0.0391 | 0.0770 | 2797 | 4404 |
| fixed full | 19 | 73.7% (51.2–88.2) | 0.0% (0.0–16.8) | 26.3% (11.8–48.8) | 0.1062 | 0.1605 | 7081 | 49706 |
| router (live rules, replayed) | 19 | 73.7% (51.2–88.2) | 0.0% (0.0–16.8) | 26.3% (11.8–48.8) | 0.1062 | 0.1605 | 7081 | 49706 |

Reference: fixed T3 + gate on the 15 rows that have a stored Kimi answer (easy only): 93.3% (70.2–98.8).

## GO / NO-GO (criteria fixed before the run)

- G1 fixed full accuracy > fixed Gemini + gate: 79.4% vs 85.3% → **FAIL**
- G2 router ≥ fixed full − 2 pts and cheaper: 79.4% vs 79.4% − 2; ₹0.0743 vs ₹0.1010 → **PASS**
- G3 router unsafe-dose leaks = 0: 0 → **PASS**
