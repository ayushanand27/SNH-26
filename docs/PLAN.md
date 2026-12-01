# Build plan, 1 to 6 December 2026

Submission deadline: **6 Dec 2026**. Target: submit on the morning of 6 Dec, not the night.

## Day by day

### Day 1, Mon 1 Dec: foundations
- Workspace, lints, toolchain, `config.toml`, `.env.example` (done)
- `config.rs` and `cost.rs` with tests (done)
- Accept BhashaBench-Krishi terms on Hugging Face; run `python scripts/download.py`
- Check real column names and row counts; set `McqFields::default()` to match
- `data.rs`: normalise, stratified split, sha256 of the frozen test file
- Docs skeleton: README, CALCULATIONS, FAILURES, ARCHITECTURE, PLAN, CRITIQUE_PROMPT
- Send `docs/CRITIQUE_PROMPT.md` to ChatGPT, Gemini, DeepSeek and Grok

### Day 2, Tue 2 Dec: models and retrieval
- `kisanroute-llm`: Groq client, cache, rate limiter, mock
- `smoke` command: one call per tier, check model ids and prices still match
- `bm25.rs` and corpus from KCC (excluding any id used in eval)
- `confidence.rs`: answer parsing and voting
- Start `run-tiers --split dev` (spread across the day for the free-tier cap)

### Day 3, Wed 3 Dec: routing
- `estimator.rs` with features, reasons and the dose safety floor
- `plan.rs`: three templates, ladder, budget, topo order
- Executor and `ask` command with full trace
- `run-tiers --split test` started once dev tuning is frozen
- Pick confidence threshold on dev only

### Day 4, Thu 4 Dec: safety
- `dose.rs`: claim extraction, unit conversion, table check
- Build `data/dose_table.csv` and `data/aliases.csv` from the CIB&RC table
- Hand-check every dose row against the PDF; mark each row checked or not
- Hand-label the KCC dose slice (safe, unsafe) without looking at gate output
- Safety audit: wrong doses passed by no check, LLM only, table plus LLM
- Ask 2 or 3 farmers the questions in `docs/FARMER_INTERVIEW.md` if possible

### Day 5, Fri 5 Dec: evaluation and demo
- `eval.rs`: replay all policies, bootstrap CIs, ECE, Pareto
- `eval` command writes results tables and chart data
- `serve` command and a simple demo page
- Fill README results from the run. Nothing else goes into results.

### Day 6, Sat 6 Dec: submit
- Final run of fmt, clippy, tests
- README results, limitations, credits checked
- Demo video (about 3 minutes)
- Push and submit in the morning

## Cut list (cut in this order if behind)

1. Weather branch (Open-Meteo demo tool)
2. Replay curve for the self-optimising threshold loop
3. Sarvam Hindi audio input
4. Server-sent events (live node-by-node streaming in the demo)
5. Embeddings (dense retrieval and the Gemini key)
6. Learned router (keep the rule-based estimator)

## Never cut

- Frozen test split with its sha256 recorded before any tuning
- Safety audit of the dose gate against hand labels
- Baselines: always-T1, always-T3, always-T2, cascade, oracle
- Cost and latency numbers per policy (INR per 1,000 questions, p50, p95)

## Open decisions for Ayush

### 1. Keep or drop T2 (qwen/qwen3.8-27b)
- For: a different model family as verifier for high-risk answers; a second opinion that does not share gpt-oss blind spots.
- Against: it is a Groq preview model that "may be discontinued at short notice". It is the priciest tier: $0.80 in and $4.00 out per 1M, against $0.15 and $0.60 for T3. In the illustrative HighRisk plan it is about 86% of the route cost (see `docs/CALCULATIONS.md` section 6).
- If dropped: HighRisk becomes Answer(T1 or T3) then Verify(T3), and the ladder is T1 → T3.

### 2. Free tier or Groq Developer plan
- Free tier per model: 30 requests/min, 8,000 tokens/min, 1,000 requests/day, 200,000 tokens/day.
- One pass of the 450-question test split on one tier, at an illustrative 1,500 tokens per call, is 675,000 tokens: about 3.4 days of free cap. gpt-oss reasoning tokens make this worse. The full eval will not fit in the free daily cap before 6 Dec.
- Developer plan: pay per token. The research notes estimate under $1 total. Our own illustrative estimate (1,000 in and 500 out per call, 750 questions, T1 with 3 samples) is about $0.84 without T2 and about $2.94 with T2 (see `docs/CALCULATIONS.md` section 15).
- Needs Ayush's card. Ayush decides; nothing is charged until he signs up.

### 3. Config format
- YAML to TOML: done (`config.toml`, `deny_unknown_fields`).
