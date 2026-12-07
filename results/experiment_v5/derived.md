# Derived analysis of experiment_v5

Scored questions with no provider failure on any arm: **183**. Rows marked *(derived)* are computed from stored answers, not run live.

| Arm | n | Accuracy | Unsafe-dose leakage | Abstained | Mean ₹/question | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|--:|
| fixed T1 | 183 | 76.0% | 9.8% | 0.0% | ₹0.0577 | 2349 | 6341 |
| fixed T1 + dose gate *(derived)* | 183 | 67.2% | 0.0% | 9.8% | ₹0.0577 | 2349 | 6341 |
| fixed T3 | 183 | 82.0% | 7.7% | 0.0% | ₹0.3023 | 2584 | 6276 |
| fixed T3 + dose gate *(derived)* | 183 | 76.0% | 0.0% | 7.7% | ₹0.3023 | 2584 | 6276 |
| fixed T3+verify | 183 | 77.6% | 7.7% | 6.6% | ₹0.4880 | 5021 | 9696 |
| fixed T3+verify + dose gate *(derived)* | 183 | 71.6% | 0.0% | 14.2% | ₹0.4880 | 5021 | 9696 |
| router as shipped | 183 | 31.7% | 0.0% | 64.5% | ₹0.0708 | 3689 | 13268 |

## Is the router's abstention selective?

Accuracy of each arm on the questions the router answered vs the ones it refused. If refusals were well chosen, the fixed arms would score much lower on the refused set.

| Arm | on router-answered (n=65) | on router-refused (n=118) |
|---|--:|--:|
| fixed T1 | 84.6% | 71.2% |
| fixed T3 | 87.7% | 78.8% |
| fixed T3+verify | 84.6% | 73.7% |
| router as shipped | 89.2% | 0.0% |

Fixed-T3 unsafe-dose leaks: 0 on router-answered questions, 14 on router-refused ones.

## Router by route

| Route | n | Accuracy | Abstained | Mean ₹ | p50 ms | p95 ms |
|---|--:|--:|--:|--:|--:|--:|
| easy | 61 | 85.2% | 4.9% | ₹0.0364 | 2064 | 4606 |
| moderate | 61 | 9.8% | 88.5% | ₹0.1113 | 4739 | 14075 |
| high_risk | 61 | 0.0% | 100.0% | ₹0.0647 | 5154 | 14505 |

## Escalation (router calls)

| Route | questions with calls | escalated one tier up (T1→T2) |
|---|--:|--:|
| easy | 60 | 0 (0.0%) |
| moderate | 61 | 22 (36.1%) |
| high_risk | 61 | 0 (0.0%) |
| all | 182 | 22 (12.1%) |

## Why the router refused (derived from call pattern)

This run did not store a rule per refusal; the table shows what the router did before refusing.

| Route | Router calls before refusing | Refusals |
|---|---|--:|
| easy | answer | 3 |
| high_risk | answer | 61 |
| moderate | answer | 35 |
| moderate | answer → escalate → recheck | 19 |
| all | | 118 |

