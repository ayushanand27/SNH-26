# Routes, model tiers and prices

The three routes and the deployed model ladder with prices. Moved from the root README on 7 Dec 2026.

## The three routes

| Route | When | Plan (DAG, from `plan.rs`) | Problem's example latency |
|-------|------|------------|---------------------------|
| Easy | Short factual question, no chemical or dose | Answer(T1) → Stop | about 120 ms |
| Moderate | Needs local context or several parts | Retrieve(BM25) → Answer(T1) → EvidenceCheck → Stop; escalates up the ladder (T2, then T3) when the evidence or vote check fails | about 600 ms |
| HighRisk | Any pesticide, chemical or dose | Retrieve → Answer(T3) → Verify(T2) → DoseGate → Stop; on rejection T3 retries once with the objection | about 2.5 s |

Every answer then passes the output guard. The latency column is the example in the problem statement, not our measurement; measured mean and p95 per policy are in [Results](RESULTS.md). Groq latency depends on load, reasoning effort and output length.

## Model tiers and prices

The deployed ladder ([`config.live.toml`](../config.live.toml)) goes through the Velona gateway (velona.in, OpenAI-compatible, UPI top-up). Prices are USD per 1M tokens as stored in the config; the ledger uses these, and the real bill is on the Velona dashboard. Rupee figures use 1 USD = ₹92.35 (Wise mid-market, 1 Dec 2026).

| Tier | Model | Input $/1M | Output $/1M | Cost of 1,000 in + 500 out | Role |
|------|-------|-----------:|------------:|---------------------------:|------|
| T1 | `deepseek/deepseek-v4.1-flash` | 0.30 | 1.20 | $0.0009 = ₹0.083 | Cheapest; first answer, verifier |
| T2 | `google/gemini-3.8-flash` | 0.50 | 3.00 | $0.0020 = ₹0.185 | Middle; best measured on dev_sweep (85.6%, n = 90) |
| T3 | `moonshotai/kimi-k3.1-pro` | 2.00 | 10.00 | $0.0070 = ₹0.646 | Highest priced; escalation. **Validated on only 15 easy rows (93.3%)**; its test_v5 score as a fixed model is 82.0% (n = 183) |

How the ladder was chosen: 11 models were scored on `dev_sweep` (90 MCQs from dev_v2, disjoint from test_v5) and the three above were picked for price spread and family diversity; the full table is in [docs/EXPERIMENT_V5.md](EXPERIMENT_V5.md). Kimi's and the other 15-row scores are not comparable with the 90-row scores. Independent general-intelligence indexes (Artificial Analysis) rank Kimi K3.1 Pro above GPT-5.6 Terra, which matches our result but is not an agriculture benchmark. The frozen Groq reference ladder (`config.toml`: `gpt-oss-20b` at $0.075 / $0.30 and `gpt-oss-120b` at $0.15 / $0.60) is what the offline tests and the v1 to v4 replays use.

**Cap and the T3 price.** One kimi call can cost up to ₹1.74 in the ledger's worst-case arithmetic, so the deployed cap is ₹4.00 per question (the first test_v5 run used ₹0.50 and starved every escalation). Real per-call spend with this ladder was ₹0.02 to ₹0.35.

Groq free-tier limits, for the frozen reference ladder only (from `config.toml` and Groq's rate-limits page): 30 requests/min, 8,000 tokens/min, 1,000 requests/day. The research notes also record 200,000 tokens/day.

Every formula and worked example: [docs/CALCULATIONS.md](CALCULATIONS.md).
