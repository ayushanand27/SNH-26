# Models tried

**This is a billing log of exploration, not an accuracy table.** It shows which models were called and what they cost while the project was built: model selection, the v1 to v5b runs and the dev-check preparation. A model with many calls is not a better model; it was only used more. Accuracy appears below only where a committed file under `results/` holds it, with its path. Everywhere else the cell says "not evaluated on a frozen split".

## What ships

Three models are configured in `config.live.toml`: T1 `deepseek/deepseek-v4.1-flash`, T2 `google/gemini-3.8-flash`, T3 `moonshotai/kimi-k3.1-pro`. Live routes use Gemini (answers) and DeepSeek v4.1 Flash (verifier); Kimi is configured but not on any live route since D48 ([DECISIONS.md](DECISIONS.md)). Every other model in the table was exploratory only and is not in the shipped config. Prices and roles: [MODELS.md](MODELS.md).

## Velona usage, 1 to 7 Dec 2026

Aggregate of the Velona usage export: 2,865 calls, all with status success, total ₹312.58. The raw export is not committed. The rupee figures are Velona's billing, not the modelled ledger used in the result tables.

| Model | Calls | ₹ | Accuracy on a frozen split (n, source) |
|---|--:|--:|---|
| `moonshotai/kimi-k3.1-pro` | 445 | 120.42 | Shipped T3. 82.0% fixed, n = 183 (`results/experiment_v5/results.md`); 93.3%, n = 15 easy dev rows (`results/replay_dev_sweep.jsonl`) |
| `deepseek/deepseek-v4.1-flash` | 1,033 | 49.35 | Shipped T1. 76.0% fixed, n = 183 (`results/experiment_v5/results.md`); 77.8%, n = 90 (`results/replay_dev_sweep.jsonl`) |
| `deepseek/deepseek-v4-pro` | 113 | 35.47 | 71.1%, n = 90 (`results/replay_dev_sweep.jsonl`) |
| `google/gemini-3.8-flash` | 377 | 35.01 | Shipped T2. 85.6%, n = 90 (`results/replay_dev_sweep.jsonl`); no fixed run on test_v5 |
| `openai/gpt-5.6-terra` | 90 | 19.36 | 81.1%, n = 90 (`results/replay_dev_sweep.jsonl`) |
| `google/gemini-3.1-pro-preview` | 16 | 17.85 | 80.0%, n = 15 easy dev rows (`results/replay_dev_sweep.jsonl`) |
| `moonshotai/kimi-k2.7-code` | 10 | 12.49 | not evaluated on a frozen split |
| `anthropic/claude-sonnet-5.5` | 16 | 6.90 | 86.7%, n = 15 easy dev rows (`results/replay_dev_sweep.jsonl`) |
| `qwen/qwen3.8-max-0902` | 16 | 5.19 | 86.7%, n = 15 easy dev rows (`results/replay_dev_sweep.jsonl`) |
| `openai/gpt-oss-20b` | 424 | 4.29 | 60.0%, n = 90 (`results/replay_dev_sweep.jsonl`, stored as `answer_t1`, served by Groq in that file) |
| `openai/gpt-oss-120b` | 234 | 3.71 | 68.9%, n = 90 (`results/replay_dev_sweep.jsonl`, stored as `answer_t3`, served by Groq in that file) |
| `qwen/qwen3.8-flash` | 91 | 2.54 | 74.4%, n = 90 (`results/replay_dev_sweep.jsonl`) |
| **Total** | **2,865** | **312.58** | |

Reading the table:

| Point |
|---|
| The n = 15 models were scored only on 15 easy rows, so their numbers are not comparable with the n = 90 ones. Per-route and per-model scoring: `python scripts/score_sweep.py`. |
| Accuracy here is MCQ letter accuracy on BhashaBench-Krishi rows. It says nothing about dose safety. |
| The Velona calls are not one-to-one with the dev_sweep rows: the log also holds the v1 to v5b runs and `dev-check` preparation, and the gpt-oss models appear because some runs went through the gateway. |
| No dev-check result exists yet; see [RESULTS.md](RESULTS.md). |
