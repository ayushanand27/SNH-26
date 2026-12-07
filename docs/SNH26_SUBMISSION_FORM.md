# SNH'26 submission form

Fields of the submission form at https://snh.hiringspectov.com/submission/. **Deadline: 8 December 2026 (extended).**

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

> KisanRoute is a Rust inference router for farmer questions. A rule-based complexity estimator labels each question Easy, Moderate or HighRisk; any pesticide, chemical or dose mention (including Hindi and romanised names) forces HighRisk. Each route has a fixed, tested model/tool graph. Gemini 3.8 Flash answers every route; the router decides what surrounds it: Easy is one low-compute answer; Moderate is one answer plus the gate (BM25 retrieval is built in and switched off live because it changed no dev answer); HighRisk answers and has DeepSeek v4.1 Flash verify the answer in advisory mode: if it disagrees the answer stays, with a caution to confirm with the KVK or call 1800-180-1551, and the trace records `verifier_flagged`. A question naming one pesticide is answered from the verified CIB&RC label table with no model call. A unit-aware dose gate checks every answer on every route and removes any dose it cannot verify, handing the farmer to the Kisan Call Centre (1800-180-1551). Every node records tokens, milliseconds, rupees, compute budget and a typed stop reason, under a per-question rupee cap. Voice (Whisper) and photo input are read into text and routed the same way. This design has no held-out result; on 90 paired dev questions the full pipeline scored 78.9%, the router 76.7%, fixed Gemini + gate 81.1% and the live design (Gemini + gate + advisory verifier) 81.1% by construction at ₹0.0653 per question (intervals overlap), so we do not claim it beats a single model or that the verifier improves accuracy; what we do measure is 0.0% unsafe doses with the gate against 5.6% without it, and a router that costs 62% less than the full pipeline on Easy and 41% less on Moderate questions. Earlier design on test_v5 (n = 183): 0.0% unsafe-dose leakage but lower accuracy than a single strong model; see docs/RESULTS.md.

### Technologies Used

> Rust (tokio, axum, clap); Velona OpenAI-compatible gateway serving Gemini 3.8 Flash (answers) and DeepSeek v4.1 Flash (verifier); Groq Whisper (voice) and Gemini 3.8 Flash (photo); BM25 retrieval and the dose gate implemented in the repo; Azure Container Apps; BhashaBench-Krishi and Kisan Call Centre Q&A datasets (Hugging Face); CIB&RC pesticide label list; routing and cascade ideas credited from RouteLLM, FrugalGPT and AutoMix (no code copied). AI coding assistants were used during development. Every model tried, with calls and cost: docs/MODELS_TRIED.md in the repository (a billing log of exploration, not an accuracy table).

**PPT:** `<GOOGLE_DRIVE_LINK>`
**GitHub / Source Code Repository Link:** `<REPO_URL>`
**Demo Video:** `<VIDEO_LINK>`

Before pasting: every number must be in a committed file under `results/` or `docs/RESULTS.md`.

## Pre-submit checklist

- [ ] Repository is public (or shared with the evaluators) and opens without signing in.
- [ ] No `.env`, API keys or tokens are committed anywhere in the git history.
- [ ] PPT Drive link is set to "Anyone with the link can view".
- [ ] Demo video is under 5 minutes and plays from its link.
- [ ] Every link (repo, PPT, video, live demo) has been opened in a private browser window.
- [ ] Numbers in the form, PPT and README match committed result files; anything unmeasured is marked pending.
