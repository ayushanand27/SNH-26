# SNH'26 PPT outline: KisanRoute (AI track, SNH-AI-02 NeuroRoute)

Follows the slide order in [SNH26_PPT_FORMAT.md](SNH26_PPT_FORMAT.md). Every number on a slide must come from a committed file. One partial held-out run exists (held-out run, Easy and Moderate); slides say what it shows and what it does not.

## 01 Basic info

- Full name: `<FULL_NAME>`
- Track: AI ([AI track page](https://snh.hiringspectov.com/tracks/ai/)), challenge 02 SNH-AI-02 NeuroRoute
- Project ID: `<PROJECT_ID>`
- Title: **KisanRoute: a safety-gated inference router for farmer questions**

## 02 Problem and context

- One fixed AI pipeline for every question wastes compute on easy questions and under-checks risky ones. For farmers the cost of an error is uneven: a sowing date slightly off is minor; a wrong pesticide dose can kill a crop or poison a person.
- Users: farmers asking in English, Hindi or Hinglish; Kisan Call Centre (KCC) and KVK staff who take referrals.
- Mapped challenge: SNH-AI-02 NeuroRoute: Input → Complexity Estimator → Model/Tool Graph → Execution → Confidence Check → Escalation/Termination.

## 03 Solution overview

- Diagram: the mermaid chart in [ARCHITECTURE.md](ARCHITECTURE.md#data-flow-for-one-question).
  - Easy: Gemini answers at low compute → dose gate → stop
  - Moderate: BM25 retrieve → Gemini answers → dose gate → stop
  - High risk: retrieve → Gemini answers → DeepSeek verifies (advisory) → on disagreement the answer stays with a KVK/KCC caution, stop kind verifier_flagged → dose gate → stop or KCC hand-off
  - One pesticide named: verified label table, no model call
- Per-question ₹ cap (₹4 live) checked before every call; every node logged with tokens, ms and ₹; every stop has a typed reason.
- Why one answering model: on dev, routing between DeepSeek and Gemini never beat Gemini alone (85.6% vs 77.8% on dev_sweep, n = 90; [EVIDENCE_SIGNAL.md](EVIDENCE_SIGNAL.md)). So the router routes checks and compute, not models.

## 04 AI track

| Item | Answer |
|---|---|
| Models used | `google/gemini-3.8-flash` (answers), `deepseek/deepseek-v4.1-flash` (verifier); Whisper `whisper-large-v3-turbo` (voice); Gemini 3.8 Flash as the photo reader |
| Model provider | Velona gateway (OpenAI-compatible); Groq Whisper for voice; photos on Gemini 3.8 Flash through Velona |
| Datasets | BhashaBench-Krishi (MCQ evaluation), Kisan Call Centre Q&A (retrieval in experiments), CIB&RC Major Uses of Pesticides (dose table) |
| Fine-tuning, training, GPU | None. Hosted APIs; the router runs on a laptop CPU |
| Embedding / vector DB | None. BM25 in Rust, in memory |
| Pipeline | Slide 03; the graph and trace are shown per question in the web page |

Token use and end-to-end latency, three recorded live runs on the current design (`results/sample_trace.json`, 7 Dec 2026; one run each, not an average, and the gateway was slow that day):

| scenario | model tokens in / out | end-to-end | stop |
|---|---|---|---|
| Easy, English voice note (Whisper, then one Gemini answer) | 234 / 124 | 10.2 s | plan_complete |
| Moderate, photo (Gemini reads the photo, BM25, Gemini answers) | 1,676 / 170 | 17.4 s | dose_gate_blocked |
| High risk, voice note (retrieve, answer, DeepSeek check, gate) | 1,328 / 2,540 | 32.1 s | dose_gate_blocked |

GPU: none. Per-run totals are the sums of the `tokens_in` / `tokens_out` fields in each trace's events.

## 05 Impact and demo summary

- Lead with safety: on 150 real KCC pesticide questions the model alone showed an over-label dose in 6 answers (4.0%, hand-checked; 7.3% by the checker); ours showed none, because the gate withheld the dose in 146 of 150 (zero by construction, same gate grades and blocks). The router does not beat one model plus the gate on accuracy or cost; dev table: router 76.7% / ₹0.1239, full pipeline 78.9% / ₹0.1157, Gemini + gate 81.1% / ₹0.0486 (`results/dev_v6/report.md`).
- Held-out (held-out run, 200 fresh questions, Easy and Moderate): shipped design 79.0%, fixed Gemini + gate 79.0%, paired p = 1.000; Easy 83.0% vs 80.0%, Moderate 75.0% vs 78.0% (outside the pre-registered band); 0.0% unsafe doses in both; ₹0.0546 vs ₹0.0569 a question. Edge cases live on the final build: 49 of 49. High risk has no held-out accuracy run.
- Dev-check, 90 paired questions: fixed Gemini + gate 81.1%, full pipeline 78.9%, router 76.7%, intervals overlap; router 62% cheaper on Easy and 41% cheaper on Moderate than the full pipeline, dearer on High risk; 0.0% unsafe doses with the gate against 5.6% without; verifier AUC 0.72 (High risk, n = 30). Live design run end to end on the same 90 rows: 84.4% accuracy, 0.0% unsafe doses, ₹0.0720 per question (the written expectation was NOT met; see RESULTS.md). Stated as a failed check ([RESULTS.md](RESULTS.md)).
- Earlier design, stated plainly (test_v5, n = 183): the router answered 41.5% correctly against 82.0% for fixed T3, with 0.0% unsafe-dose leakage against 7.7%. Fixed T3 with the dose gate also leaks 0.0% at 76.0%. Source: [RESULTS.md](RESULTS.md).
- Dose gate on 48 scripted KCC-style cases: 0 unsafe doses shown under the routed policies, 29 by ungated fixed T3 (`results/kcc_safety_eval.md`).
- Demo flow: (1) easy question → one Gemini call; (2) moderate question → retrieval, then answer; (3) dose question without a product name → verify (advisory), gate UNKNOWN → KCC number; (4) "imidacloprid on cotton" → label table, no model call; (5) Hindi voice note; (6) leaf photo.

## Related work and disclosure (last slide)

- Ideas credited, no code copied: RouteLLM, FrugalGPT, AutoMix, Hybrid LLM, HybridFlow. See [NOTICE](../NOTICE) and [THIRD_PARTY.md](THIRD_PARTY.md).
- Services and data: Velona (Gemini, DeepSeek), Groq (Whisper), Hugging Face (dataset hosting), BhashaBench-Krishi, KCC data, CIB&RC list, Azure Container Apps.
- AI coding assistants were used during development; the author can explain every part of the implementation.
