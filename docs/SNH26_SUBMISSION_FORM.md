# SNH'26 submission form

Fields of the submission form at https://snh.hiringspectov.com/submission/. **Deadline: 6 December 2026.**

| Field | Notes |
|-------|-------|
| Registration ID | Required. Format like `SNH-7K2MQ` |
| Project ID | |
| Full Name | |
| Email ID | |
| Mobile Number | 10-digit Indian number |
| Problem Statement | |
| Proposed Solution | Explain the solution and how it addresses the problem |
| Technologies Used | |
| PPT | Google Drive link to a PDF or presentation, shared so that anyone with the link can view |
| GitHub / Source Code Repository Link | |
| Demo Video | Link; maximum 5 minutes |

## Draft answers

Ready-to-paste text, written only from what is in the repo. Test-split numbers are from committed result files. Recheck against the repo on the day of submission.

**Registration ID:** `<REGISTRATION_ID>`
**Project ID:** `<PROJECT_ID>`
**Full Name:** `<FULL_NAME>`
**Email ID:** `<EMAIL>`
**Mobile Number:** `<MOBILE>`

### Problem Statement

> SNH-AI-02 NeuroRoute: Self-Optimizing AI Inference Architecture. Most AI systems run every input through one fixed pipeline (input, one model, output), so simple questions waste a large model and hard or risky questions get too little care. The challenge is an inference system that designs its own computational path for each input: which model runs, whether retrieval is needed, whether another model verifies, how much budget to spend and when to stop, following Input → Complexity Estimator → Model/Tool Graph Generation → Execution → Confidence Check → Escalation/Termination. We apply it to questions from Indian farmers, where the cost of a wrong answer is uneven: a sowing date that is slightly off is minor, but a wrong pesticide dose can damage a crop or harm a person.

### Proposed Solution

> KisanRoute is a Rust inference router for farmer questions. A rule-based complexity estimator labels each question Easy, Moderate or HighRisk; any pesticide, chemical or dose mention (including Hindi and romanised names) forces HighRisk. Each route has a fixed, tested model/tool graph: Easy is one call to a small model (T1, gpt-oss-20b); Moderate retrieves Kisan Call Centre answers with BM25, answers with T1 and runs a code-only evidence check that escalates to the larger model (T3, gpt-oss-120b) when the answer is not supported by the passages; HighRisk retrieves, answers with T3, has T1 verify the answer, retries T3 once with the verifier's objection, and then passes the answer through a dose gate. The dose gate converts units (per acre, per tank, per litre) and checks every dose against a label table built from the CIB&RC list of registered pesticide uses; any dose that is out of range or cannot be read is removed and the farmer is referred to the Kisan Call Centre (1800-180-1551). Escalation can never override the gate. Final confidence is the minimum of the model, evidence and dose-gate signals, and every model call is logged with tokens, latency and cost in rupees against a ₹0.50 per-question budget. An alias normaliser maps brand, Hinglish, Devanagari and misspelt pesticide names to the active ingredient before routing, and every trace records what the question needs (vision, audio, retrieval, tool, verifier, budget, steps); photo and voice inputs are sent to the Kisan Call Centre with zero model calls because no vision or speech model is configured. An offline bakeoff scores fixed and routed pipelines on the same recorded model replies, and a tuner searches routing cutoffs and Platt-calibrated escalation and abstain thresholds on the dev split only. Honest result on the frozen 200-question test split, scored once: no routed policy beats the best fixed pipeline on cost and accuracy together. One large-model call is the most accurate (61.4%) but 38.6% of its answers are wrong. The tuned router matches the fixed safe pipeline's wrong rate (19.8%) with 1.9 points more right answers, at 37% higher cost. The shipped router's cost difference from one large-model call is not significant (paired bootstrap cost ratio 0.966, 95% CI 0.915 to 1.016) and it is 8.9 points less accurate. On a 12-question live check KisanRoute showed none of the 5 doses that a single-call pipeline let through.

### Technologies Used

> Rust (tokio, axum, clap), Groq API (openai/gpt-oss-20b, openai/gpt-oss-120b), DeepSeek via the Velona OpenAI-compatible gateway (optional client), BM25 retrieval (implemented in the repo), local Ollama as a fallback, BhashaBench-Krishi and Kisan Call Centre Q&A datasets (Hugging Face), routing and cascade ideas credited from RouteLLM, FrugalGPT and AutoMix and Platt scaling for calibration (no code copied), CIB&RC Major Uses of Pesticides list, GitHub Actions CI, cargo-nextest, cargo-audit, cargo-deny, cargo-mutants, Python (dataset download script only).

**PPT:** `<GOOGLE_DRIVE_LINK>`
**GitHub / Source Code Repository Link:** `<REPO_URL>`
**Demo Video:** `<VIDEO_LINK>`

Before pasting: numbers above are from `results/bakeoff_test_v1.md` and `results/tuned_test_v1.md`; recheck them. DeepSeek was not used for any submitted result.

## Pre-submit checklist

- [ ] Repository is public (or shared with the evaluators) and opens without signing in.
- [ ] No `.env`, API keys or tokens are committed anywhere in the git history.
- [ ] PPT Drive link is set to "Anyone with the link can view".
- [ ] Demo video is under 5 minutes and plays from its link.
- [ ] Every link (repo, PPT, video, live demo) has been opened in a private browser window.
- [ ] Numbers in the form, PPT and README match committed result files; anything unmeasured is marked pending.
