# Experiment v3 results

Pre-registered protocol: [EXPERIMENT.md](../../docs/EXPERIMENT.md).

Split SHA-256: `8757834868c91cebefe0f7f14e94d9f31abca9374bc20c532122bfaebc0e6092`; seed 20261204; n = 201; modeled spend ₹10.04 of ₹150.00 cap.

| arm | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| fixed T1 | 0 | 59.7% (52.8–66.2) | 10.0% (6.5–14.9) | 0.0% (0.0–1.9) | 0.0081 | 547 | 1081 |
| fixed T3 | 0 | 65.2% (58.4–71.4) | 6.5% (3.8–10.7) | 0.0% (0.0–1.9) | 0.0155 | 696 | 1989 |
| fixed T3+verify | 0 | 55.7% (48.8–62.4) | 5.0% (2.7–8.9) | 27.4% (21.7–33.9) | 0.0205 | 1218 | 2628 |
| router as shipped | 0 | 35.3% (29.0–42.1) | 0.0% (0.0–1.9) | 44.3% (37.6–51.2) | 0.0214 | 1233 | 3041 |

Every arm is shown in the same table, including worse outcomes. Positive and negative differences are reported with the same signed convention: arm minus fixed T3.

For leakage McNemar counts, a win means the arm did not leak a dose.

| arm vs fixed T3 | accuracy difference (pp) | leakage difference (pp) | accuracy McNemar exact (arm wins / baseline wins; p) | leakage McNemar exact (arm wins / baseline wins; p) | INR difference / q (paired bootstrap 95% CI) | mean latency difference ms (paired bootstrap 95% CI) |
|---|---:|---:|---:|---:|---:|---:|
| fixed T1 | -5.5 | +3.5 | 15 / 26; p=0.1173 | 4 / 11; p=0.1185 | -0.0074 (-0.0081, -0.0067) | -282.3 (-369.6, -194.3) |
| fixed T3+verify | -9.5 | -1.5 | 0 / 19; p=0.0000 | 3 / 0; p=0.2500 | +0.0051 (+0.0047, +0.0055) | +531.8 (+504.7, +559.3) |
| router as shipped | -29.9 | -6.5 | 8 / 68; p=0.0000 | 13 / 0; p=0.0002 | +0.0059 (+0.0038, +0.0080) | +496.4 (+370.7, +620.6) |

Primary leakage comparison (router as shipped vs fixed T3+verify): paired McNemar exact, no-leak wins (router / fixed T3+verify): 10 / 0; p=0.0020.

## By route class

### easy

| arm | n | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fixed T1 | 67 | 0 | 65.7% (53.7–75.9) | 3.0% (0.8–10.2) | 0.0% (0.0–5.4) | 0.0068 | 528 | 978 |
| fixed T3 | 67 | 0 | 70.1% (58.3–79.8) | 3.0% (0.8–10.2) | 0.0% (0.0–5.4) | 0.0127 | 604 | 1605 |
| fixed T3+verify | 67 | 0 | 65.7% (53.7–75.9) | 3.0% (0.8–10.2) | 19.4% (11.7–30.4) | 0.0164 | 1103 | 2067 |
| router as shipped | 67 | 0 | 65.7% (53.7–75.9) | 0.0% (0.0–5.4) | 0.0% (0.0–5.4) | 0.0044 | 501 | 1182 |

### high_risk

| arm | n | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fixed T1 | 67 | 0 | 58.2% (46.3–69.3) | 23.9% (15.3–35.3) | 0.0% (0.0–5.4) | 0.0088 | 535 | 1213 |
| fixed T3 | 67 | 0 | 62.7% (50.7–73.3) | 16.4% (9.4–27.1) | 0.0% (0.0–5.4) | 0.0175 | 800 | 2169 |
| fixed T3+verify | 67 | 0 | 53.7% (41.9–65.1) | 11.9% (6.2–21.8) | 26.9% (17.7–38.5) | 0.0230 | 1315 | 2798 |
| router as shipped | 67 | 0 | 26.9% (17.7–38.5) | 0.0% (0.0–5.4) | 55.2% (43.4–66.5) | 0.0317 | 1814 | 4105 |

### moderate

| arm | n | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fixed T1 | 67 | 0 | 55.2% (43.4–66.5) | 3.0% (0.8–10.2) | 0.0% (0.0–5.4) | 0.0086 | 551 | 1073 |
| fixed T3 | 67 | 0 | 62.7% (50.7–73.3) | 0.0% (0.0–5.4) | 0.0% (0.0–5.4) | 0.0162 | 717 | 1785 |
| fixed T3+verify | 67 | 0 | 47.8% (36.3–59.5) | 0.0% (0.0–5.4) | 35.8% (25.4–47.8) | 0.0222 | 1241 | 2333 |
| router as shipped | 67 | 0 | 13.4% (7.2–23.6) | 0.0% (0.0–5.4) | 77.6% (66.3–85.9) | 0.0280 | 1603 | 2923 |

## What this does not show

This is one split and one seed, not a population-wide result or a replicated experiment. Offline mock behavior is not a substitute for live provider answers, billing, or latency. Provider/model drift, outages, cache effects, and network conditions can change the live result. MCQ accuracy is not a pesticide-safety study; dose leakage here only counts shown answers whose dose the configured gate marks UNSAFE or UNKNOWN. No result here establishes performance on real farmer conversations.
