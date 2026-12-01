# Research notes (1 Dec 2026). Raw input for docs; verify before quoting.

## Corrections to design
1. T2 qwen/qwen3.8-27b is a Groq preview model ("may be discontinued at short notice"), $0.80/$4.00 per 1M; gpt-oss-120b is $0.15/$0.60. So escalate by measured cost: T1 → T3 → T2. T2 is a different-family second opinion, not a cost step.
2. Free tier per model: 30 RPM, 1K req/day, 8K tok/min, 200K tok/day. gpt-oss reasoning tokens eat the daily cap. Fixes: low reasoning effort, cap max_tokens, small dev set, spread runs or Groq Developer plan (<$1 total). Logprobs not confirmed.
3. Dose source: CIB&RC "Major Uses of Pesticides (Insecticides)" as on 30.09.2025 (JAU mirror). ~170–180 active ingredients. Columns: crop, pest, a.i. g/ha, formulation g or ml/ha, water L/ha, waiting period days. Example: Imidacloprid 17.8% SL on cotton, 100–125 ml/ha in 500–700 L water, 40 days. PPQS has bio-insecticides as on 31.03.2024. Both say "for guidance, not legal purposes".
4. Farmer.Chat (Digital Green): GPT-4/GPT-3.5 split, sub-query decomposition, planner+executor agents; ~25% queries unanswered, ~9 s avg latency. Mar 2026 paper: fine-tuned GPT-4o-mini + stitching, ~85% cheaper than GPT-4, high-severity dosage errors ≤2 per condition. So "cheap model + decomposition for farmers" is not novel.
5. DAG routing not novel: HybridFlow (Dec 2025) subtask DAG + MLP router + budget threshold; 22–24% of planner DAGs needed repair → we use fixed DAG templates chosen by the estimator. "One Supervisor, Many Modalities" (PwC, Mar 2026) decomposition + RouteLLM + cost tiers.
6. Competitors: Wadhwani AI Krishi Saathi (chatbot for KCC advisors, 279K+ queries, crop-protection summaries, no dose checking described). Bharat-VISTAAR (launched 17 Feb 2026, voice-first, Hindi+English, ICAR packages, IMD, Agmarknet, pest surveillance). ICAR Oilseeds Kisaan Mitra on WhatsApp (Feb 2026). Kisan Sarathi (human experts, 19.2 lakh queries). Kisan e-Mitra (PM-Kisan scheme chatbot). None publicly mentions dose/label verification or cost routing.

## Routers
- RouteLLM (2024): strong/weak binary router trained on preference data; cost saving at fixed quality. No safety, no domain verifier, binary only.
- FrugalGPT (2023): LLM cascade with a scorer; misses per-node cost ledger, safety.
- AutoMix (2023): self-verification + POMDP meta-verifier for escalation.
- Hybrid LLM (ICLR 2024): small-vs-large router, quality knob at test time, up to 40% fewer large calls. No safety, verifier, multilingual.
- RouterBench (2024), RouterEval (2025: 200M+ records; most routers fall short of the best single model; optimises performance not cost).
- OpenRouter Auto (Aug 2026): ~30 task types, picks by recent user spend; only cost_tier knob, no ₹ budget, no safety/domain check.
- Not Diamond: pre-generation model picker; ~+100–150 ms, $0.05/1M routed tokens (third-party profile).
- Conformal Cascade (arXiv 2607.25018, Jul 2026): split-conformal deferral on sampled answers; error ≤ α on accepted answers if each tier uses α/K; no logprobs; ~200 calibration queries/tier, 16 samples default (we can afford 3–5: weaker guarantee, say so). 43% saving vs always-strong in their example.
- Martian: not verified, don't cite.

## Standards
- NeMo Guardrails: self-check fact-checking, AlignScore, sampling-consistency hallucination check, Llama Guard.
- Groq hosts gpt-oss-safeguard-20b (policy-as-prompt, JSON verdict+rationale; same price as 20b; 3 RPM free) → "LLM confirm" step for dose gate.
- Insecticides Act 1968 in force; draft Pesticides Management Bill 2025 not passed.
- India AI Governance Guidelines (Nov 2025): human-in-the-loop at critical decisions, grievance mechanisms, AI incident database → helpline handoff + incident log map onto these.
- Rust refs: TensorZero (Rust gateway, <1 ms p99 overhead claim, archived when read), Helicone AI Gateway (Rust single binary), vLLM Semantic Router (Go + Rust Candle classifier), fastembed-rs.

## Differentiators ranked by judge impact/hour
1. Unit-aware dose gate: ml/acre, ml/L, g/ha → label units; crop registration check; waiting period.
2. Conformal thresholds with stated α from stored outputs (no API cost).
3. ₹ ledger per DAG node incl. reasoning tokens and failed calls; Pareto in ₹/1,000 queries.
4. Verifier audit table: wrong doses passed by no check vs safeguard-only vs table+safeguard, vs hand labels.
5. Structured helpline handoff (crop, chemical, blocked dose, reason) + incident log.
6. Hindi vs English split (check BBK has Hindi).
7. Rust router decision time in µs.

## Farmer questions
1. "Dawai ka naam aur matra kahan se pata karte ho: dukaandaar, KVK, phone, YouTube?"
2. "Kabhi galat dawai ya zyada matra se fasal ya sehat ko nuksaan hua?"
3. "Matra acre mein samajhte ho ya litre/tanki mein?"
4. "Kisan Call Centre (1800-180-1551) pe kabhi call kiya? Kitna time laga, jawab kaam aaya?"
5. "Phone pe likhna, bolna ya WhatsApp voice: kya aasaan hai?"
6. "Agar app bole 'yeh matra pakki nahi, helpline pe poochho', to bharosa badhega ya gussa aayega?"

## Sources
console.groq.com/docs/models; console.groq.com/docs/rate-limits; console.groq.com/docs/model/openai/gpt-oss-safeguard-20b; new.jau.in/storage/document/dynamic_document//residue_insecticide_30092025_20251226_783.pdf; ppqs.gov.in/sites/default/files/major_uses_of_pesticides_insecticides_bio_insecticides_as_on_31.03.2024.pdf; arxiv.org/html/2603.03294v1; arxiv.org/html/2409.08916v2; arxiv.org/pdf/2512.22137; arxiv.org/pdf/2603.11545; arxiv.org/pdf/2607.25018; arxiv.org/html/2503.10657v2; arxiv.org/abs/2404.14618v1; openrouter.ai/blog/announcements/introducing-the-new-auto-router/; llmreference.com/router/not-diamond; wadhwaniai.org/impact/agriculture/; frontiertech.niti.gov.in/story/how-bharat-vistaar-is-connecting-140m-farmers-to-smarter-agriculture/; pib.gov.in/FactsheetDetails.aspx?Id=150641; downtoearth.org.in (Pesticides Management Bill 2025); khaitanco.com (India AI Governance Guidelines 11 Nov 2025); docs.nvidia.com/nemo/guardrails; github.com/tensorzero/tensorzero; docs.helicone.ai/ai-gateway; vllm.ai/blog/2025-10-27-semantic-router-modular; github.com/Anush008/fastembed-rs
