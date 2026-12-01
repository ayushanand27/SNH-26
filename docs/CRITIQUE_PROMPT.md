# Critique prompt for outside LLMs

Paste everything between the two lines below into ChatGPT, Gemini, DeepSeek and Grok, one at a time. Save each reply in `docs/notes/critiques/<model>.md`. Check any paper or number a reply cites before acting on it.

---

You are a strict judge at a national AI hackathon. Critique the project below harshly. Do not be polite. Assume the team will lose points for any weakness you miss.

PROBLEM STATEMENT (given by the organisers)
NeuroRoute: Self-Optimizing AI Inference Architecture. Modern AI systems often use a fixed pipeline: Input, then Model, then Output. But different inputs need very different computational effort. Build an adaptive inference system that designs its own computational pathway for every input. For each input it must decide: which model runs; whether retrieval is needed; whether vision or audio processing is needed; whether an external tool is called; whether another model should verify the result; how much compute budget to allocate; when to stop reasoning. Required architecture: Input, Complexity Estimator, Model/Tool Graph Generation, Execution, Confidence Check, Escalation/Termination. Example: easy request goes to a small model in about 120 ms; moderate request goes to RAG plus a medium model in about 600 ms; high-risk request goes to multiple models plus verification in about 2.5 s. Teams must show: at least 3 components or models, dynamic routing, confidence estimation, cost and latency tracking, automatic escalation, and measurable improvement over a fixed pipeline. Submission is due in 6 days.

OUR PROJECT: KisanRoute
A cost-aware router for Indian farmer questions, written in Rust (three crates: pure logic core, async LLM client, CLI; an HTTP server and web page exist on a side branch, not merged).

Design summary:
1. Complexity estimator: rule-based features (word count, Hindi script, pesticide or dose mention, multi-part question, numbers, agriculture terms) give a score and one of three routes: Easy, Moderate, HighRisk. Any dose or chemical mention forces HighRisk.
2. Graph generation: the route picks one of three fixed DAG templates (not an LLM-written plan, because published work found about a quarter of planner-written DAGs needed repair). Easy: answer with the cheapest model, stop. Moderate: BM25 retrieval over Kisan Call Centre (KCC) answers, cheapest model answers, a self-check vote, stop. HighRisk: retrieval, the larger model answers, the small model verifies, pesticide dose gate, one T3 retry reserved, stop. Each plan carries a rupee budget.
3. Models, both on the Groq free tier (zero spend): T1 gpt-oss-20b ($0.075 in, $0.30 out per 1M tokens), T3 gpt-oss-120b ($0.15, $0.60). A third tier (Qwen preview, $0.80/$4.00) was dropped as too costly. Escalation ladder is sorted by price. Gemini is an optional extra provider behind a router; nothing requires its key.
4. Confidence: majority vote over sampled answers; agreement share below a threshold triggers escalation one step up the ladder if budget allows.
5. Cost tracking: every call logged with tokens (including hidden reasoning tokens), ms, USD and INR, tagged with the DAG node that made it.
6. Vision and audio: the estimator decides "not needed" for text questions; no vision model is built. Hindi audio is optional.
7. Deterministic guardrails before and after the models (built and unit-tested in the core crate, NOT yet wired into the main executor): regex input rules (self-harm, emergency, banned or unregistered chemicals) return fixed refusal or helpline templates (Tele-MANAS 14416, 112, KCC 1800-180-1551) with no model call; output rules and abstention when evidence is missing.
8. Evidence check (built and tested, NOT yet wired in): answer terms must appear in the retrieved passages; low support lowers confidence.
9. Client stack: response cache keyed by sha256 of the request; circuit breaker (5 failures, 30 s cooldown, half-open probe), rate limiter sized to free-tier RPM, offline mock client so all 476 tests run with no key. CI runs fmt, clippy -D warnings, tests and cargo-audit.

Current measured results (be harsh about these): on a live 3-question demo the routed policy cost 28.7% MORE than the fixed always-T1 pipeline, because high-risk verification and moderate self-check votes add calls; the fixed pipeline passed a dose the gate blocks. On the imidacloprid-on-cotton question the gate returned SAFE at 100 to 125 ml/ha. Known bugs: confidence stays 1.00 when the gate says UNKNOWN; a Hindi pesticide question can route Easy; 19 of 20 dose-table rows are not yet verified against the source PDF.

Dose gate: extracts every pesticide dose from an answer, converts units (ml per litre, ml per acre with 1 ha = 2.471 acres, ml per 15 litre tank) to label units (ml or g per hectare with spray water litres per hectare), and checks it against a table built from the Indian CIB&RC "Major Uses of Pesticides" list, including whether the chemical is registered for that crop. Unsafe or unknown doses are removed and the farmer is told to call the Kisan Call Centre helpline. Escalation can never override the gate.

Evaluation protocol:
- Headline benchmark: BhashaBench-Krishi English multiple-choice questions, stratified by difficulty, dev and test splits, test file frozen with a sha256 hash before any tuning. Exact letter match, no LLM judge.
- Every tier is run once on every question and outputs are stored; all policies are replayed from that table so they are compared on identical answers.
- Baselines: always-T1, always-T3, a confidence cascade, and an oracle (cheapest correct tier).
- Metrics: accuracy with bootstrap 95% confidence intervals, INR per 1,000 questions, p50 and p95 latency, escalation rate, expected calibration error, cost versus accuracy Pareto front.
- Safety slice: KCC rows containing a pesticide dose, hand-labelled safe or unsafe; we count wrong doses passed by no check, by an LLM-only check, and by table plus LLM.

Claimed differentiators:
1. Unit-aware pesticide dose gate with crop registration check that escalation cannot override.
2. Audit of the gate against independent hand labels.
3. Per-node rupee ledger including reasoning tokens and failed calls, shown on a Pareto chart.
4. Fixed, tested DAG templates chosen per question instead of an LLM planner.
We admit routing, cascades, DAG routing with cost tiers, and cheap models for farmers all exist already (RouteLLM, FrugalGPT, AutoMix, HybridFlow, Farmer.Chat).

Known risks we see: free-tier daily token caps; three samples of the small model may cost more than one call of the mid model; the MCQ benchmark is exam style, not farmer phrasing; dose table rows must be hand-checked; routing currently costs more than the fixed pipeline on the demo set.

YOUR TASK
Score each item from 1 to 10 with one line of reasoning:
1. Problem fit (does it meet every listed requirement?)
2. Technical depth
3. Measurable improvement over a fixed pipeline (is the comparison fair and convincing?)
4. Safety
5. Novelty versus prior work
6. Demo strength
7. Code quality and engineering practice
8. Honesty of claims

Then give:
A. The top 5 weaknesses, worst first.
B. The 5 questions a judge is most likely to ask, and what a weak answer would sound like.
C. Concrete fixes we can finish in under 6 days, ranked by points gained per hour.

Rules: at most 600 words in total. Cite a paper or product only if you are confident it exists; otherwise say "unverified". Do not invent numbers.

---
