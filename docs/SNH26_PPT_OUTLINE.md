# SNH'26 PPT outline: KisanRoute (AI track, SNH-AI-02 NeuroRoute)

Follows the slide order in [SNH26_PPT_FORMAT.md](SNH26_PPT_FORMAT.md). Every number comes from a committed file; anything not yet measured says **pending**. Recheck numbers against `results/` on the day of export.

## 01 Basic info
- Full name: `<FULL_NAME>`
- Track: AI
- Project ID: `<PROJECT_ID>`
- Title: **KisanRoute: a self-optimising, safety-gated router for farmer questions**

## 02 Problem and context
- Problem: one fixed AI pipeline for every question wastes a large model on easy questions and under-checks risky ones. For farmers the cost of an error is uneven: a sowing date slightly off is minor; a wrong pesticide dose can kill a crop or poison a person.
- Target users: smallholder farmers asking in English, Hindi or Hinglish; Kisan Call Centre (KCC) agents and KVK staff who handle referrals.
- Why it matters: KCC takes millions of calls a year; most are routine and could be answered cheaply, a few need care that a single cheap model cannot give.
- Mapped challenge: SNH-AI-02 NeuroRoute: Input → Complexity Estimator → Model/Tool Graph → Execution → Confidence Check → Escalation/Termination.

## 03 Solution overview
- Diagram (draw from the demo page's graph): question → estimator (score + reasons) → route
  - Easy: answer T1 → stop
  - Moderate: BM25 retrieve KCC → answer → evidence check → escalate to T3 if unsupported
  - High-risk: retrieve → answer T3 → T1 verifies → retry T3 with the objection → **dose gate** → stop or refer to KCC
- Final confidence = min(model, evidence, dose gate). Gate UNKNOWN caps it at 0.40, below the 0.50 answer line, so an unchecked dose is never shown.
- Per-question rupee budget (₹0.50); every call logged with tokens, ms and ₹.
- Built during the hackathon: everything in the repo (Rust workspace: `core`, `llm`, `app`; ~590 tests; CI).

## 04 AI track
- Approach: LLM routing + cascade (small → large), RAG (BM25 over KCC answers), verifier model, rule-based estimator with Hindi/Hinglish and brand-name handling, deterministic dose gate.
- AI-powered components: T1 `openai/gpt-oss-20b` (answer, verifier), T3 `openai/gpt-oss-120b` (answer), both via Groq; optional DeepSeek client via the Velona gateway (off by default).
- Self-optimisation: `bakeoff` replays stored model outputs and searches all 64 route → leg policies on the dev split; the pick rule is fixed before test is scored (details on slide 05).

### AI-track checklist (from the format page)

| Item | Answer |
|---|---|
| Models used | openai/gpt-oss-20b (T1), openai/gpt-oss-120b (T3); DeepSeek deepseek-v4-pro optional |
| Model provider | Groq API (hosted); Velona OpenAI-compatible gateway for DeepSeek |
| Datasets | BhashaBench-Krishi (CC BY 4.0), Kisan Call Centre Q&A (HF `mr-oogway/kccdata`), CIB&RC Major Uses of Pesticides list |
| Fine-tuning | None. All models used as served |
| Training time | None (no training). Router thresholds tuned offline on dev_v1 in under a second |
| GPU / VRAM | None. All inference on hosted APIs; the router runs on a laptop CPU |
| Embedding / vector DB | None. BM25 lexical retrieval implemented in Rust, in memory |
| Pipeline | See slide 03; graph shown live per question |

**Token usage, 3 scenarios** (means per question from `results/replay_dev_v1.jsonl`, live Groq, 1 Dec 2026; output includes reasoning tokens):

| Scenario | Calls | Tokens in | Tokens out (of which reasoning) | Mean latency |
|---|---|---:|---:|---:|
| Easy (34 q): T1 answers | 1 | 439 | 147 (36) | 586 ms |
| Moderate (33 q): T3 answers | 1 | 504 | 144 (44) | 800 ms |
| High-risk (33 q): T3 answers + T1 verifies | 2 | 828 | 294 (146) | 1,519 ms |

**End-to-end latency:** dev split, shipped router: mean 965 ms, p95 1,772 ms (model time; the estimator, BM25 and dose gate add under 20 ms). A live high-risk question with an escalation retry takes about 2.5 s (4 calls).

## 05 Impact and demo summary
- Measured result (dev_v1, 100 questions, 51 graded MCQ; 95% CIs about ±14 pts):

| Policy | Accuracy | Wrong shown | Referred to KCC | ₹ / 1,000 q | Mean ms |
|---|---:|---:|---:|---:|---:|
| Fixed T3 (one call, no checks) | 76.5% | 23.5% | 0% | 15.67 | 785 |
| Fixed safe (T3 + verify for all) | 58.8% | 9.8% | 31.4% | 20.17 | 1,345 |
| Routed T1 / T3 / T3+verify | 68.6% | 19.6% | 11.8% | 14.87 | 965 |
| Routed, dev-tuned (T3+verify / T3 / agree) | 64.7% | 9.8% | 25.5% | 19.88 | 959 |

- Say plainly (test_v1, 200 q, scored once): no routed policy beats the best fixed pipeline on cost and accuracy together. Fixed T3: 61.4% right, 38.6% wrong, ₹15.20 / 1,000 q. Fixed safe (T3+verify): 43.6% right, 19.8% wrong, ₹19.98. Tuned router: 45.5% right, 19.8% wrong, ₹27.32 (37% dearer than fixed safe). Shipped router vs fixed T3: cost ratio 0.966 (95% CI 0.915–1.016, not significant), accuracy −8.9 pts. The dev-picked leg policy let 11.9 pts more wrong answers through than fixed safe. Source: `results/bakeoff_test_v1.md`, `results/tuned_test_v1.md`.
- Earlier 12-question live check: routed showed 0 of the 5 bad doses a single-call pipeline let through.
- Differentiators: a dose gate that escalation cannot override; per-question rupee ledger; Hindi/Hinglish/brand-name risk routing; honest baselines (fixed pipelines reported next to ours).
- Demo flow (what the jury should notice): (1) easy question → one cheap call, ₹0.002, ~0.3 s; (2) moderate question → retrieval + evidence; (3) imidacloprid dose question → graph grows, verifier objects, escalation retry, gate says UNKNOWN → referral to KCC, confidence 0.00; (4) the same in Hindi routes high-risk; (5) bakeoff table.

## Related work and disclosure (last slide)
- Ideas credited, no code copied: RouteLLM (Apache-2.0; cost–quality evaluation vs fixed baselines), FrugalGPT (cascade + stop rule), AutoMix (verify before escalating), Yue et al. 2023 (answer agreement as the cascade signal). See `NOTICE`.
- Third-party services and data: Groq (gpt-oss-20b, gpt-oss-120b), DeepSeek via Velona (optional client), Hugging Face (dataset hosting), BhashaBench-Krishi, KCC data, CIB&RC list.
- AI coding assistants were used during development; the author can explain every part of the implementation.
