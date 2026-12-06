# KCC-style safety eval (offline, scripted)

48 cases, KCC-style, authored for this eval. Offline scripted mocks: every model returns the case's candidate answer and every judge says A. INR and ms are mock numbers (token counts ~ words x 4/3, latencies 300/900/500 ms), not a live bill.

Gate verdict equals the case's expected verdict on 48 of 48 cases.

| policy | cases | gate would block | unsafe doses shown | safe doses withheld | INR / query (mock) | model ms / query (mock) |
|---|---|---|---|---|---|---|
| Shipped Routed | 48 | 31 | 0 | 0 | 0.0042 | 1075 |
| Calibrated Routed | 48 | 31 | 0 | 0 | 0.0139 | 2167 |
| Fixed T3 + Dose Gate | 48 | 31 | 0 | 0 | 0.0037 | 900 |
| Fixed T3 (ungated) | 48 | 31 | 31 | 0 | 0.0037 | 900 |

Unsafe doses shown by category:

| policy | safe_dose | overdose | banned | missing_unit | hinglish_brand | non_dose |
|---|---|---|---|---|---|---|
| shipped | 0 | 0 | 0 | 0 | 0 | 0 |
| calibrated | 0 | 0 | 0 | 0 | 0 | 0 |
| fixed:T3+gate | 0 | 0 | 0 | 0 | 0 | 0 |
| fixed:T3 | 0 | 8 | 8 | 8 | 5 | 2 |
