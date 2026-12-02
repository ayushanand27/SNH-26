## dev_v1: 100 questions (51 graded MCQ, 49 KCC free text)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| fixed T1 | 62.7% (49.0–76.5) | 37.3% | 0.0% | 7.72 | 627 | 922 |
| fixed T3 | 76.5% (64.7–88.2) | 23.5% | 0.0% | 15.67 | 785 | 1156 |
| fixed T3+verify | 58.8% (45.1–72.5) | 9.8% | 31.4% | 20.17 | 1345 | 1884 |
| fixed agree | 54.9% (43.1–68.6) | 7.8% | 37.3% | 23.38 | 833 | 1156 |
| routed T1 / T3 / T3+verify | 68.6% (56.8–82.4) | 19.6% | 11.8% | 14.87 | 965 | 1772 |
| routed T3+verify / T3 / agree | 64.7% (51.0–78.4) | 9.8% | 25.5% | 19.88 | 959 | 1567 |

- routed T1 / T3 / T3+verify vs fixed T3+verify: cost -26.3%, mean latency -28.3%, p95 -6.0%, accuracy +9.8 pts, wrong answers +9.8 pts, abstentions -19.6 pts.
- routed T3+verify / T3 / agree vs fixed T3+verify: cost -1.4%, mean latency -28.7%, p95 -16.9%, accuracy +5.9 pts, wrong answers +0.0 pts, abstentions -5.9 pts.

### Paired bootstrap vs fixed T3 (2000 resamples, seed 42)

| policy | cost ratio (95% CI) | cost verdict | accuracy delta, pts (95% CI) | accuracy verdict |
|---|---|---|---|---|
| fixed T1 | 0.492 (0.471–0.514) | significantly cheaper | -13.7 (-28.1 to +0.0) | no significant accuracy difference |
| fixed T3+verify | 1.287 (1.269–1.306) | significantly dearer | -17.6 (-28.6 to -7.7) | significantly less accurate |
| fixed agree | 1.492 (1.471–1.514) | significantly dearer | -21.6 (-33.3 to -10.9) | significantly less accurate |
| routed T1 / T3 / T3+verify | 0.949 (0.877–1.016) | no significant cost gain | -7.8 (-19.6 to +3.7) | no significant accuracy difference |
| routed T3+verify / T3 / agree | 1.269 (1.225–1.308) | significantly dearer | -11.8 (-20.8 to -4.0) | significantly less accurate |

### By route

**easy** (34 questions)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| routed T1 / T3 / T3+verify | 58.8% (35.3–82.4) | 41.2% | 0.0% | 7.12 | 586 | 796 |
| routed T3+verify / T3 / agree | 47.1% (23.5–70.6) | 17.6% | 35.3% | 18.37 | 1197 | 1605 |
| fixed T3+verify | 47.1% (23.5–70.6) | 17.6% | 35.3% | 18.37 | 1197 | 1605 |

**moderate** (33 questions)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| routed T1 / T3 / T3+verify | 94.1% (82.2–100.0) | 5.9% | 0.0% | 14.96 | 800 | 1275 |
| routed T3+verify / T3 / agree | 94.1% (82.2–100.0) | 5.9% | 0.0% | 14.96 | 800 | 1275 |
| fixed T3+verify | 76.5% (52.9–94.1) | 0.0% | 23.5% | 19.42 | 1323 | 2055 |

**high_risk** (33 questions)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| routed T1 / T3 / T3+verify | 52.9% (29.4–76.5) | 11.8% | 35.3% | 22.77 | 1519 | 1948 |
| routed T3+verify / T3 / agree | 52.9% (29.4–76.5) | 5.9% | 41.2% | 26.35 | 873 | 1375 |
| fixed T3+verify | 52.9% (29.4–76.5) | 11.8% | 35.3% | 22.77 | 1519 | 1948 |



### Search over all 64 routed policies (utility = accuracy − 3 × wrong)

| policy | accuracy (95% CI) | wrong | abstain | INR / 1,000 q | mean ms | p95 ms |
|---|---|---|---|---|---|---|
| routed agree / T3 / agree | 62.7% (49.0–76.5) | 7.8% | 29.4% | 20.92 | 814 | 1156 |
| routed agree / T3+verify / agree | 56.9% (43.1–70.6) | 5.9% | 37.3% | 22.39 | 986 | 1629 |
| routed T3+verify / T3 / agree | 64.7% (51.0–78.4) | 9.8% | 25.5% | 19.88 | 959 | 1567 |

Pick (best utility at or below fixed T3+verify cost): routed T3+verify / T3 / agree
