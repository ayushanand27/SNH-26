# Routes, models and prices

The three routes and the models behind them. Reasons for this design: [DECISIONS.md](DECISIONS.md).

## The three routes

```mermaid
flowchart LR
    E[Estimator] -->|Easy| A1[Answer T2] --> G1[Dose gate] --> S1[Stop]
    E -->|Moderate| R2[Retrieve BM25] --> A2[Answer T2] --> G2[Dose gate] --> S2[Stop]
    E -->|High risk| R3[Retrieve] --> A3[Answer T2] --> V[Verify T1, advisory] --> G3[Dose gate] --> S3[Stop]
```

| Route | When | Compute | Example latency in the problem statement |
|---|---|---|---|
| Easy | Short factual question, no chemical or dose | 600 tokens, effort low | about 120 ms |
| Moderate | Needs local context or has several parts | 1,200 tokens, effort low | about 600 ms |
| High risk | Any pesticide, chemical or dose | 1,200 tokens, effort low | about 2.5 s |

| Point |
|---|
| On High risk the verifier is advisory. A rejection keeps the answer, adds a KVK / Kisan Call Centre caution and records stop kind `verifier_flagged`. There is no re-answer. |
| A question that names exactly one pesticide is answered from the label table with no model call. |
| Every answer then passes the output guard. |
| The latency column is the problem statement's example, not our measurement. |
| The earlier ladder (T1 first, escalating to T2 and T3) is what the test_v5 run measured. Clear `routing.answer_tier` to select it. |

## Models and prices

Deployed models go through the Velona gateway (OpenAI-compatible, UPI top-up). Prices are USD per 1M tokens as stored in [`config.live.toml`](../config.live.toml). The ledger uses these. The real bill is on the Velona dashboard. 1 USD = ₹92.35 (Wise mid-market, 1 Dec 2026).

| Tier | Model | Input $/1M | Output $/1M | 1,000 in + 500 out | Role |
|---|---|---:|---:|---:|---|
| T1 | `deepseek/deepseek-v4.1-flash` | 0.30 | 1.20 | $0.0009 = ₹0.083 | Verifier on High risk (77.8% on dev_sweep, n = 90) |
| T2 | `google/gemini-3.8-flash` | 0.50 | 3.00 | $0.0020 = ₹0.185 | Answers every route (85.6% on dev_sweep, n = 90) |
| T3 | `moonshotai/kimi-k3.1-pro` | 2.00 | 10.00 | $0.0070 = ₹0.646 | Not used live since 7 Dec. Kept for the frozen experiments |

| Topic | Detail |
|---|---|
| How the models were chosen | 11 models were scored on `dev_sweep` (90 multiple-choice questions, separate from test_v5). These three were picked for price spread and different model families. Full table: [EXPERIMENT_V5.md](EXPERIMENT_V5.md). |
| Kimi scores | 93.3% on 15 easy rows (not comparable with the 90-row scores) and 82.0% as a fixed model on test_v5 (n = 183). Independent indexes (Artificial Analysis) rank it above GPT-5.6 Terra. That matches our result but is not an agriculture benchmark. |
| Frozen reference ladder | `config.toml` holds Groq `gpt-oss-20b` ($0.075 / $0.30) and `gpt-oss-120b` ($0.15 / $0.60). The offline tests and the v1 to v4 replays use it. |

## Spending cap

| Item | Value | Why |
|---|---|---|
| Per question | ₹4.00 | Set when T3 was live: one Kimi call can cost up to ₹1.74 in worst-case arithmetic, and the first test_v5 run at ₹0.50 starved every escalation |
| Per day | ₹150 | Keeps a public demo bounded |
| Real per-call spend with this ladder | ₹0.02 to ₹0.35 | From the call log |

Groq free-tier limits (frozen reference ladder only): 30 requests a minute, 8,000 tokens a minute, 1,000 requests a day. Research notes also record 200,000 tokens a day.

Formulas and worked examples: [CALCULATIONS.md](CALCULATIONS.md).
