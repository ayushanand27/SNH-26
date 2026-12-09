# SNH'26 submission form

Fields of the submission form at <https://snh.hiringspectov.com/submission/>. **Deadline: 8 December 2026 (extended).**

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

Submitted on 8 Dec 2026 with this text. Name, email, mobile and registration ID are left out of the public repo. Written only from what is in the repo. Every number is sourced in [NUMBERS.md](NUMBERS.md). Recheck against the repo on the day of submission.

**Registration ID:** `<REGISTRATION_ID>`
**Project ID:** SNH-AI-02
**Full Name:** `<FULL_NAME>`
**Email ID:** `<EMAIL>`
**Mobile Number:** `<MOBILE>`

### Problem Statement (548 characters, limit 800)

> Most AI systems send every input through the same fixed path, from input to one model to output. So an easy question uses a big model for no reason, and a risky one doesn't get enough checking. SNH-AI-02 NeuroRoute asks for a system that picks its own path for each input. It decides which model to run, whether to retrieve, whether a second model should verify, how much to spend and when to stop. I applied this to questions from Indian farmers. A wrong sowing date is a small problem, but a wrong pesticide dose can ruin a crop or hurt a person.

### Proposed Solution (1497 characters, limit 1,500)

> KisanRoute is a Rust router I built for farmer questions. A rule-based estimator marks each question Easy, Moderate or High risk. A named pesticide or dose sends it to High risk. Gemini 3.8 Flash answers on every route. Easy gets one quick answer. Moderate pulls passages with BM25 first, then answers. High risk does retrieval, then an answer, then DeepSeek v4.1 Flash checks it. If it disagrees, the answer stays but carries a note to confirm with the KVK or call 1800-180-1551. A dose gate runs on every route. It removes any dose it can't match to a hand-checked CIB&RC label row and sends the farmer to the Kisan Call Centre. If someone names one pesticide and asks for a dose, the answer comes straight from the label table with no model call. Voice (Whisper) and photos (Gemini) are turned into text first. Every step logs tokens, time, rupees and a stop reason, under a ₹4 cap per question. Here is what I tested. On 150 real Kisan Call Centre pesticide questions, the model alone gave 6 over-label doses, which is 4.0% after a hand check. KisanRoute gave none, because the gate withheld the dose in 146 of 150. On 200 fresh held-out questions it matched a fixed Gemini plus gate at 79.0% with 0.0% unsafe doses. On my 90-question dev set the shipped design costs 38% less than a verify-everything pipeline, though one model plus the gate is cheaper still. If an Easy or Moderate answer has its dose withheld, it is re-run once on the next route. It is live on Azure with over 1,000 tests.

### Technologies Used

> Rust (tokio, axum, clap); Velona OpenAI-compatible gateway serving Gemini 3.8 Flash (answers, photo reading) and DeepSeek v4.1 Flash (verifier); Groq Whisper large-v3-turbo (voice); BM25 retrieval, complexity estimator and dose gate written in the repo; Azure Container Apps; BhashaBench-Krishi (BharatGen, CC BY 4.0) for MCQ evaluation; Kisan Call Centre Q&A (Hugging Face mirror mr-oogway/kccdata, no declared licence, disclosed, mostly not committed); CIB&RC Major Uses of Pesticides (dose labels, hand-checked); PlantDoc and Wikimedia photos (licences listed per photo) for the media evaluation only; routing ideas credited to RouteLLM, FrugalGPT and AutoMix (no code copied). AI coding assistants (Claude, Gemini) were used during development. Model log: docs/MODELS_TRIED.md.

**PPT:** <https://docs.google.com/presentation/d/1ImBbcI03-Nn4UoEig4UCHiTT6eHHVggg/edit?usp=sharing>
**GitHub / Source Code Repository Link:** <https://github.com/ayushanand27/SNH-26>
**Demo Video:** <https://youtu.be/TN8i99lo7U0>

Before pasting: every number must be in a committed file under `results/` or `docs/RESULTS.md`.

## Pre-submit checklist

- [ ] Repository is public (or shared with the evaluators) and opens without signing in.
- [ ] No `.env`, API keys or tokens are committed anywhere in the git history.
- [ ] PPT Drive link is set to "Anyone with the link can view".
- [ ] Demo video is under 5 minutes and plays from its link.
- [ ] Every link (repo, PPT, video, live demo) has been opened in a private browser window.
- [ ] Numbers in the form, PPT and README match committed result files; anything unmeasured is marked pending.

## Appendix: longer text (not for the form fields)

**Problem statement, long form.**

> SNH-AI-02 NeuroRoute: Self-Optimizing AI Inference Architecture. Most AI systems run every input through one fixed pipeline (input, one model, output), so simple questions waste a large model and hard or risky questions get too little care. The challenge is an inference system that designs its own computational path for each input: which model runs, whether retrieval is needed, whether another model verifies, how much budget to spend and when to stop, following Input → Complexity Estimator → Model/Tool Graph Generation → Execution → Confidence Check → Escalation/Termination. We apply it to questions from Indian farmers, where the cost of a wrong answer is uneven: a sowing date that is slightly off is minor, but a wrong pesticide dose can damage a crop or harm a person.

**Proposed solution, long form.** The short version above is the one to paste; where they differ, the short version and [DECISIONS.md](DECISIONS.md) D50 win.

> KisanRoute is a Rust inference router for farmer questions. A rule-based complexity estimator labels each question Easy, Moderate or HighRisk; any pesticide, chemical or dose mention (including Hindi and romanised names) forces HighRisk. Each route has a fixed, tested model/tool graph. Gemini 3.8 Flash answers every route; the router decides what surrounds it: Easy is one low-compute answer; Moderate retrieves with BM25 first, then answers; HighRisk retrieves, answers and has DeepSeek v4.1 Flash verify the answer in advisory mode: if it disagrees the answer stays, with a caution to confirm with the KVK or call 1800-180-1551, and the trace records `verifier_flagged`. A question naming one pesticide is answered from the verified CIB&RC label table with no model call. A unit-aware dose gate checks every answer on every route and removes any dose it cannot verify, handing the farmer to the Kisan Call Centre (1800-180-1551). Every node records tokens, milliseconds, rupees, compute budget and a typed stop reason, under a per-question rupee cap. Voice (Whisper) and photo input are read into text and routed the same way. On 200 fresh held-out questions (Easy and Moderate, D52) the shipped design and fixed Gemini + gate both scored 79.0% with 0.0% unsafe doses, and Moderate fell outside its pre-registered band (75.0% vs 78.0%). On 90 paired dev questions the full pipeline scored 78.9%, the router 76.7%, fixed Gemini + gate 81.1% and the live design run end to end 84.4% at ₹0.0720 per question (intervals overlap), so we do not claim it beats a single model or that the verifier improves accuracy; what we do measure is 0.0% unsafe doses with the gate against 5.6% without it, and a router that costs 62% less than the full pipeline on Easy and 41% less on Moderate questions. Earlier design on test_v5 (n = 183): 0.0% unsafe-dose leakage but lower accuracy than a single strong model; see docs/RESULTS.md.
