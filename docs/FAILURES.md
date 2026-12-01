# Failure modes of current products, and what KisanRoute does about them

This file lists known weaknesses of existing farmer advisory products and LLM routers, the evidence for each, and how KisanRoute responds.

How to read the evidence column:
- Claims come from `docs/notes/research.md` (desk research, 1 Dec 2026) and the earlier design notes. Numbers are the authors' own claims, not our measurements.
- **Unverified** means we have the source link but have not re-read the exact passage. Check before quoting it to a judge.
- "Not publicly described" means we found no public mention. It does not prove the feature is absent.

## A. Farmer advisory products

| Product | Failure mode | Evidence | How KisanRoute improves | Where in code |
|---------|--------------|----------|-------------------------|---------------|
| Farmer.Chat (Digital Green) | High latency on a GPT-4 class pipeline | About 9 s average latency reported. Source: arxiv.org/html/2409.08916v2 (**unverified** passage) | Easy questions go to the cheapest tier with no retrieval. We report p50 and p95 latency per route | `estimator.rs`, `plan.rs`, `cost.rs` (`percentile`) |
| Farmer.Chat | Many questions left unanswered | About 25% of queries unanswered. Same source (**unverified**) | We do not claim to fix coverage. We abstain on purpose only for unsafe or unknown doses, and log each abstention with a reason | `dose.rs`, trace `stop_reason` |
| Farmer.Chat (Mar 2026 paper) | Dosage errors still occur after fine-tuning | High-severity dosage errors up to 2 per condition. Source: arxiv.org/html/2603.03294v1 (**unverified**) | Every dose in a HighRisk answer is checked against a label table. If the table cannot back it, the dose is removed and the helpline is shown | `dose.rs` (`DoseGate::check`) |
| Farmer.Chat | Already uses a cheap model plus decomposition | GPT-4 / GPT-3.5 split, planner and executor agents, about 85% cheaper than GPT-4 in the 2026 paper | **Not novel for us.** We do not claim "cheap model for farmers" as new | n/a |
| Krishi Saathi (Wadhwani AI) | Built for call-centre advisors; crop-protection summaries with no dose checking described | 279K+ queries. Source: wadhwaniai.org/impact/agriculture/ | Dose gate with unit conversion and crop registration check | `dose.rs` |
| Bharat-VISTAAR | Voice-first, Hindi and English, ICAR packages, weather, prices. No public mention of dose or label verification, or of cost routing | Launched 17 Feb 2026. Source: frontiertech.niti.gov.in story on Bharat-VISTAAR | Per-question cost ledger in INR and a dose gate. Voice is not in our core build (Sarvam audio is on the cut list) | `cost.rs`, `dose.rs` |
| Kisan e-Mitra | Scope limited to the PM-Kisan scheme | Source: pib.gov.in/FactsheetDetails.aspx?Id=150641 | Out of scope for us. We answer crop and pest questions, not scheme queries | n/a |
| Kisan Sarathi | Human experts, so slow and costly to scale | 19.2 lakh queries handled (research notes) | We do not replace experts. Blocked doses hand off to the Kisan Call Centre with a structured note | `dose.rs`, `config.toml` (`helpline_text`) |
| ICAR Oilseeds Kisaan Mitra (WhatsApp) | No public mention of dose verification | Feb 2026 launch (research notes) | Same dose gate | `dose.rs` |
| Generic LLM chatbots | Confident but wrong doses; units mixed up (ml per litre vs per acre); one model for every question | General LLM behaviour; no single source | Units are converted before comparison. Route picks compute per question. Confidence from sample agreement triggers escalation | `dose.rs`, `confidence.rs`, `plan.rs` |

## B. LLM routers and cascades

| System | Failure mode or gap | Evidence | How KisanRoute improves | Where in code |
|--------|---------------------|----------|-------------------------|---------------|
| RouteLLM (2024) | Binary strong vs weak choice only. No safety check, no domain verifier | lmsys.org/blog/2024-07-01-routellm/ | Three tiers, retrieval yes or no, verifier yes or no, dose gate yes or no, all chosen per question | `plan.rs` |
| FrugalGPT (2023) | Cascade with a learned scorer; needs labelled in-domain data; no per-node cost ledger or safety step | arxiv.org/abs/2305.05176 | Every DAG node logs its own tokens, ms and INR. Dose gate sits outside the cascade and cannot be overridden by escalation | `cost.rs` (`CallRecord.node`), `plan.rs` |
| AutoMix (2023) | Self-verification plus a POMDP meta-verifier. Self-verification can share the model's own blind spots | arxiv.org/abs/2310.12963 | High-risk answers are verified by a different model family (T2 Qwen vs gpt-oss), and doses by a table, not by the model | `plan.rs` (`Verify`), `dose.rs` |
| Hybrid LLM (ICLR 2024) | Small vs large only; no safety, no verifier, no multilingual handling | arxiv.org/abs/2404.14618v1 | Estimator reads Devanagari as a feature; safety floor routes every dose question to HighRisk | `estimator.rs` |
| RouterEval (2025) | Most routers fall short of the best single model; benchmark optimises performance, not cost | arxiv.org/html/2503.10657v2 | We always report always-T1, always-T3, always-T2 and oracle next to the router, with confidence intervals. If the router loses, the README says so | `eval.rs` |
| RouterBench (2024), LLMRouterBench (Jan 2026) | Simple baselines are hard to beat | arxiv.org/abs/2403.12031, arxiv.org/abs/2601.07206 | Same: baselines are never cut | `eval.rs` |
| OpenRouter Auto (Aug 2026) | Picks among about 30 task types by recent user spend; only a cost-tier knob; no rupee budget; no safety or domain check | openrouter.ai/blog/announcements/introducing-the-new-auto-router/ | Budget in INR per route; domain dose gate | `plan.rs` (`budget_inr`), `dose.rs` |
| Not Diamond | Pre-generation model picker; adds about 100 to 150 ms and $0.05 per 1M routed tokens | llmreference.com/router/not-diamond (third-party profile, **unverified**) | Our estimator is rule-based Rust with no network call. We will report its decision time in microseconds once measured | `estimator.rs` |
| HybridFlow (Dec 2025) | LLM planner writes a subtask DAG; 22 to 24% of planner DAGs needed repair | arxiv.org/pdf/2512.22137 (**unverified** passage) | We do not let an LLM write the graph. The estimator picks one of three fixed, tested DAG templates, so no repair step is needed | `plan.rs` (`plan_for`, `topo_order`) |
| "One Supervisor, Many Modalities" (PwC, Mar 2026) | Already does decomposition plus RouteLLM plus cost tiers | arxiv.org/pdf/2603.11545 | **Not novel for us.** DAG routing with cost tiers is prior work | n/a |
| Conformal Cascade (Jul 2026) | Guarantee needs about 200 calibration queries per tier and 16 samples by default | arxiv.org/pdf/2607.25018 | Optional. If used, we state the weaker guarantee we get with 3 to 5 samples | `eval.rs` (if added) |
| Martian | Could not verify | n/a | Not cited | n/a |

## C. What is not novel in KisanRoute

Being honest here protects us in judging.

- Routing between cheap and expensive models: RouteLLM, FrugalGPT, AutoMix, Hybrid LLM.
- DAG of models and tools with cost tiers: HybridFlow, PwC "One Supervisor".
- Cheap model plus decomposition for farmers: Farmer.Chat.
- Self-consistency (sampling agreement) as confidence: well known; NeMo Guardrails ships a sampling-consistency check.
- BM25 retrieval: standard.

What we think is new in combination, and must prove with numbers:
1. A unit-aware pesticide dose gate (ml/L, per acre, per tank to label units, crop registration check) that escalation cannot override.
2. An audit of the gate against hand labels: wrong doses passed by no check, by an LLM-only check, and by table plus LLM.
3. A per-node rupee ledger that counts reasoning tokens, failed calls and verifier calls, shown as INR per 1,000 questions on a Pareto chart.
4. Fixed DAG templates picked by a transparent estimator, instead of an LLM-written plan that may need repair.

## D. Failure modes of KisanRoute itself

| Our failure mode | Effect | Mitigation | Where |
|------------------|--------|------------|-------|
| Dose table rows are wrong or out of date | Gate blocks a safe dose or passes an unsafe one | Each row carries its source and date; rows stay marked unverified until hand-checked against the CIB&RC PDF | `data/dose_table.csv`, `dose.rs` |
| Chemical name or alias not in `aliases.csv` | Dose is not detected as that chemical | Any dose with an unknown chemical is `Unknown`, which blocks | `dose.rs` (`Verdict::blocks`) |
| Dose phrased in a unit we do not parse | Claim missed | `has_dose` looks for numbers next to unit words; if a dose is seen but cannot be parsed, verdict is `Unknown` (blocks) | `dose.rs` |
| Estimator misses a risky question | Easy route, no gate | Dose and chemical words force HighRisk regardless of score. Planned: run the gate on every answer as a last check | `estimator.rs` |
| Self-check samples cost more than one bigger call | Router more expensive than fixed T3 | Measured from the call log; fewer samples or lower reasoning effort if so. See `docs/CALCULATIONS.md` section 8 | `cost.rs`, `eval.rs` |
| Agreement threshold sits on a possible vote value | Escalation flips on float rounding | Thresholds chosen between possible agreement values | `confidence.rs` |
| Groq preview model T2 removed | HighRisk verify step fails | Config-driven tiers; drop T2 and verify with T3 | `config.toml` |
| Free-tier daily token cap hit mid-run | Eval incomplete | Disk cache, pacing per model, resume from cache | `kisanroute-llm` (`CachedClient`, `RateLimited`) |
| MCQ benchmark is exam style, not farmer phrasing | Accuracy may not carry over to real farmers | Say so; use KCC rows for the safety slice and the demo | `README.md` limitations |
| Model answer not in "Answer: X" form | Counted wrong | `parse_letter` accepts several forms; unparsed rate is reported | `confidence.rs` |
