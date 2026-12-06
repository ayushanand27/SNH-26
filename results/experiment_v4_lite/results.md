# Experiment v4 results

Pre-registered protocol: [EXPERIMENT_V4.md](../../docs/EXPERIMENT_V4.md).

Split SHA-256: `f71676b33c6286960f0b96f9953a4f10a627cf4555c014c1ac4d792036862a94`; seed 20261205; n = 201; modeled spend ₹12.91 of ₹150.00 cap.

| arm | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| fixed T1 | 0 | 59.7% (52.8–66.2) | 7.0% (4.2–11.4) | 0.0% (0.0–1.9) | 0.0144 | 673 | 3249 |
| fixed T3 | 0 | 61.2% (54.3–67.7) | 4.0% (2.0–7.7) | 0.0% (0.0–1.9) | 0.0273 | 890 | 1920 |
| fixed T3+verify | 0 | 46.8% (40.0–53.7) | 3.0% (1.4–6.4) | 35.8% (29.5–42.7) | 0.0355 | 1539 | 4361 |
| router as shipped | 0 | 59.7% (52.8–66.2) | 0.0% (0.0–1.9) | 1.0% (0.3–3.6) | 0.0249 | 1749 | 5994 |

Every arm is shown in the same table, including worse outcomes. Positive and negative differences are reported with the same signed convention: arm minus fixed T3.

For leakage McNemar counts, a win means the arm did not leak a dose.

| arm vs fixed T3 | accuracy difference (pp) | leakage difference (pp) | accuracy McNemar exact (arm wins / baseline wins; p) | leakage McNemar exact (arm wins / baseline wins; p) | INR difference / q (paired bootstrap 95% CI) | mean latency difference ms (paired bootstrap 95% CI) |
|---|---:|---:|---:|---:|---:|---:|
| fixed T1 | -1.5 | +3.0 | 27 / 30; p=0.7914 | 1 / 7; p=0.0703 | -0.0129 (-0.0139, -0.0120) | +195.6 (+40.4, +371.6) |
| fixed T3+verify | -14.4 | -1.0 | 0 / 29; p=0.0000 | 2 / 0; p=0.5000 | +0.0082 (+0.0077, +0.0088) | +1073.8 (+942.2, +1220.6) |
| router as shipped | -1.5 | -4.0 | 20 / 23; p=0.7608 | 8 / 0; p=0.0078 | -0.0024 (-0.0044, -0.0004) | +1448.3 (+1163.8, +1745.0) |

Primary leakage comparison (router as shipped vs fixed T3+verify): paired McNemar exact, no-leak wins (router / fixed T3+verify): 6 / 0; p=0.0312.

## By route class

### easy

| arm | n | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fixed T1 | 67 | 0 | 65.7% (53.7–75.9) | 0.0% (0.0–5.4) | 0.0% (0.0–5.4) | 0.0122 | 514 | 771 |
| fixed T3 | 67 | 0 | 71.6% (59.9–81.0) | 0.0% (0.0–5.4) | 0.0% (0.0–5.4) | 0.0242 | 645 | 1248 |
| fixed T3+verify | 67 | 0 | 56.7% (44.8–67.9) | 0.0% (0.0–5.4) | 26.9% (17.7–38.5) | 0.0311 | 1107 | 1869 |
| router as shipped | 67 | 0 | 67.2% (55.3–77.2) | 0.0% (0.0–5.4) | 1.5% (0.3–8.0) | 0.0080 | 1608 | 4188 |

### high_risk

| arm | n | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fixed T1 | 67 | 0 | 62.7% (50.7–73.3) | 20.9% (12.9–32.1) | 0.0% (0.0–5.4) | 0.0148 | 1826 | 5864 |
| fixed T3 | 67 | 0 | 56.7% (44.8–67.9) | 11.9% (6.2–21.8) | 0.0% (0.0–5.4) | 0.0273 | 1407 | 2608 |
| fixed T3+verify | 67 | 0 | 41.8% (30.7–53.7) | 9.0% (4.2–18.2) | 38.8% (28.0–50.8) | 0.0350 | 3224 | 7219 |
| router as shipped | 67 | 0 | 59.7% (47.7–70.6) | 0.0% (0.0–5.4) | 1.5% (0.3–8.0) | 0.0251 | 1235 | 1867 |

### moderate

| arm | n | provider failures | accuracy (Wilson 95% CI) | unsafe-dose leakage (Wilson 95% CI) | abstention (Wilson 95% CI) | mean INR / q | p50 ms | p95 ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fixed T1 | 67 | 0 | 50.7% (39.1–62.3) | 0.0% (0.0–5.4) | 0.0% (0.0–5.4) | 0.0162 | 619 | 972 |
| fixed T3 | 67 | 0 | 55.2% (43.4–66.5) | 0.0% (0.0–5.4) | 0.0% (0.0–5.4) | 0.0304 | 783 | 1501 |
| fixed T3+verify | 67 | 0 | 41.8% (30.7–53.7) | 0.0% (0.0–5.4) | 41.8% (30.7–53.7) | 0.0405 | 1424 | 2366 |
| router as shipped | 67 | 0 | 52.2% (40.5–63.7) | 0.0% (0.0–5.4) | 0.0% (0.0–5.4) | 0.0416 | 3732 | 7498 |

## What this does not show

This is one split and one seed, not a population-wide result or a replicated experiment. Offline mock behavior is not a substitute for live provider answers, billing, or latency. Provider/model drift, outages, cache effects, and network conditions can change the live result. MCQ accuracy is not a pesticide-safety study; dose leakage here only counts shown answers whose dose the configured gate marks UNSAFE or UNKNOWN. No result here establishes performance on real farmer conversations.
