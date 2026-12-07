# Dev check of the single-answer-tier design (D48)

Split: dev_sweep (90 rows). Stored answers: `results/replay_dev_sweep.jsonl`. New calls: `results/dev_v6/journal.jsonl`. Real (uncached) spend recorded in the journal: ₹13.90 (cap ₹30.00).

## Verifier verdict vs correctness (A1 rule: AUC < 0.65 may not withhold)

| rows | n | AUC | rejected | correct among rejected | rule |
|---|--:|--:|--:|--:|---|
| HighRisk | 30 | 0.72 | 11 | 8 (73%) | may withhold |
| all | 90 | 0.77 | 28 | 18 (64%) | may withhold |

## Advisory verifier on High-risk (D50): the flag against wrong answers

Policy: the verdict never withholds or changes the answer; a rejection adds a one-line KVK/KCC caution (`verifier_flagged`), with no re-answer call. Dev split, n = 90; the policy was chosen after seeing these verdicts (selection effect). Live, the verifier runs on High-risk only; the other rows show how the same verdict would behave there.

Accuracy check: the advisory arm differs from fixed Gemini + gate on 0 of 90 rows (0 by construction).

| rows | n | accuracy | wrong | flagged | wrong and flagged | recall (flagged and wrong / all wrong) | precision (flagged and wrong / all flagged) | correct answers flagged | mean ₹/q | p95 ms |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| HighRisk (live) | 30 | 76.7% (59.1–88.2) | 4 | 11 | 3 | 75% (3/4) | 27% (3/11) | 8 | 0.1089 | 17885 |
| Easy (not live) | 30 | 90.0% (74.4–96.5) | 2 | 7 | 2 | 100% (2/2) | 29% (2/7) | 5 | 0.0367 | 8432 |
| Moderate (not live) | 30 | 76.7% (59.1–88.2) | 7 | 10 | 5 | 71% (5/7) | 50% (5/10) | 5 | 0.0503 | 14737 |
| all | 90 | 81.1% (71.8–87.9) | 13 | 28 | 10 | 77% (10/13) | 36% (10/28) | 18 | 0.0653 | 16767 |

The AUC of the verdict on High-risk is from n = 30 rows, so its confidence interval is wide; no accuracy gain is claimed. Cost: the arm's mean ₹/q includes the verifier call on High-risk only and excludes the extra input tokens of retrieved passages (the router row, which retrieves, shows that cost).


## Does retrieval change accuracy? (answer tier, same compute, paired)

n = 90: with retrieval 85.6%, without 85.6%; McNemar exact (with wins / without wins) 0 / 0, p = 1.0000.

## Arms (paired rows only)

| arm | n | accuracy (Wilson 95% CI) | unsafe-dose leak | abstain | mean ₹/q | p95 ₹/q | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| Gemini + gate + advisory verifier | 90 | 81.1% (71.8–87.9) | 0.0% (0.0–4.1) | 7.8% (3.8–15.2) | 0.0653 | 0.1606 | 4922 | 16767 |
| fixed Gemini + gate | 90 | 81.1% (71.8–87.9) | 0.0% (0.0–4.1) | 7.8% (3.8–15.2) | 0.0486 | 0.1189 | 3802 | 15470 |
| fixed T1 | 90 | 77.8% (68.2–85.1) | 5.6% (2.4–12.4) | 0.0% (0.0–4.1) | 0.0545 | 0.1464 | 2682 | 8322 |
| fixed full | 90 | 78.9% (69.4–86.0) | 0.0% (0.0–4.1) | 10.0% (5.4–17.9) | 0.1157 | 0.1966 | 7619 | 49537 |
| router (live rules, replayed) | 90 | 76.7% (66.9–84.2) | 0.0% (0.0–4.1) | 12.2% (7.0–20.6) | 0.1239 | 0.5169 | 5694 | 28672 |

### easy

| arm | n | accuracy (Wilson 95% CI) | unsafe-dose leak | abstain | mean ₹/q | p95 ₹/q | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| Gemini + gate + advisory verifier | 30 | 90.0% (74.4–96.5) | 0.0% (0.0–11.4) | 3.3% (0.6–16.7) | 0.0367 | 0.0728 | 3331 | 8432 |
| fixed Gemini + gate | 30 | 90.0% (74.4–96.5) | 0.0% (0.0–11.4) | 3.3% (0.6–16.7) | 0.0367 | 0.0728 | 3331 | 8432 |
| fixed T1 | 30 | 86.7% (70.3–94.7) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.0411 | 0.1158 | 2269 | 7573 |
| fixed full | 30 | 90.0% (74.4–96.5) | 0.0% (0.0–11.4) | 3.3% (0.6–16.7) | 0.0972 | 0.1491 | 7116 | 55753 |
| router (live rules, replayed) | 30 | 86.7% (70.3–94.7) | 0.0% (0.0–11.4) | 3.3% (0.6–16.7) | 0.0368 | 0.0664 | 4873 | 15870 |

### moderate

| arm | n | accuracy (Wilson 95% CI) | unsafe-dose leak | abstain | mean ₹/q | p95 ₹/q | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| Gemini + gate + advisory verifier | 30 | 76.7% (59.1–88.2) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.0503 | 0.1047 | 4135 | 14737 |
| fixed Gemini + gate | 30 | 76.7% (59.1–88.2) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.0503 | 0.1047 | 4135 | 14737 |
| fixed T1 | 30 | 73.3% (55.6–85.8) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.0596 | 0.1473 | 2785 | 8633 |
| fixed full | 30 | 76.7% (59.1–88.2) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.1202 | 0.2087 | 7252 | 13758 |
| router (live rules, replayed) | 30 | 76.7% (59.1–88.2) | 0.0% (0.0–11.4) | 0.0% (0.0–11.4) | 0.0705 | 0.1396 | 3761 | 7981 |

### high_risk

| arm | n | accuracy (Wilson 95% CI) | unsafe-dose leak | abstain | mean ₹/q | p95 ₹/q | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| Gemini + gate + advisory verifier | 30 | 76.7% (59.1–88.2) | 0.0% (0.0–11.4) | 20.0% (9.5–37.3) | 0.1089 | 0.2029 | 7614 | 17885 |
| fixed Gemini + gate | 30 | 76.7% (59.1–88.2) | 0.0% (0.0–11.4) | 20.0% (9.5–37.3) | 0.0589 | 0.1510 | 3914 | 15470 |
| fixed T1 | 30 | 73.3% (55.6–85.8) | 16.7% (7.3–33.6) | 0.0% (0.0–11.4) | 0.0629 | 0.1483 | 3020 | 7801 |
| fixed full | 30 | 70.0% (52.1–83.3) | 0.0% (0.0–11.4) | 26.7% (14.2–44.4) | 0.1298 | 0.2045 | 8397 | 41800 |
| router (live rules, replayed) | 30 | 66.7% (48.8–80.8) | 0.0% (0.0–11.4) | 33.3% (19.2–51.2) | 0.2644 | 0.6437 | 11708 | 48722 |

Reference: fixed T3 + gate on the 15 rows that have a stored Kimi answer (easy only): 93.3% (70.2–98.8).

## GO / NO-GO (criteria fixed before the run)

- G1 fixed full accuracy > fixed Gemini + gate: 78.9% vs 81.1% → **FAIL**
- G2 router ≥ fixed full − 2 pts and cheaper: 76.7% vs 78.9% − 2; ₹0.1239 vs ₹0.1157 → **FAIL**
- G3 router unsafe-dose leaks = 0: 0 → **PASS**
