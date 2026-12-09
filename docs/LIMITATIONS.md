# Limitations

What this project does not show, where it can fail, and what others already do. One list: the README, deck and video draw from this file. Last updated 9 Dec 2026.

## What is not shown yet

| Limit | Detail |
|---|---|
| Route escalation was added on 8 Dec and is not in any held-out or dev run | An Easy or Moderate answer whose dose the gate withheld, or whose check confidence is under 0.8, is re-run once on the next route (Easy to Moderate, Moderate to High risk) inside the same ₹4 cap. No number in this repo includes it. A High-risk verifier disagreement still only adds a caution and the KVK / 1800-180-1551 line; it does not re-answer (blocking lost accuracy on dev). |
| Easy cost run not run | The Easy cost run was pre-registered but not run before submission. |
| Hindi and Hinglish answers | Questions are understood but answered in English. |
| Held-out evidence for the current design is partial | Since the 7 Dec redesign ([DECISIONS.md](DECISIONS.md)) Gemini 3.8 Flash answers every route and the router decides retrieval, a DeepSeek verifier on High risk, and the compute budget. One held-out run exists (held-out run, `results/test_v6_partial/report.md`): Easy and Moderate only, 200 fresh questions, accuracy tied with fixed Gemini + gate (79.0% vs 79.0%, p = 1.000), Moderate outside its pre-registered ±3 band. High risk has no held-out accuracy run. No document claims the design beats a fixed pipeline on accuracy. |
| The earlier router lost on test_v5 | It answered 31.7% (run 1) and 41.5% (run 2, post-hoc) correctly against 82.0% for fixed T3, mainly because it abstained on 64.5% and 52.5% of questions. It leaked no unsafe dose (fixed T3 leaked 7.7%), but fixed T3 with the dose gate applied to its stored answers also leaks none at 76.0% accuracy. Source: [RESULTS.md](RESULTS.md). |
| Dev-check of the current design | the full pipeline did not beat Gemini + gate, and the router did not beat the full pipeline overall. On 90 paired dev rows fixed Gemini + gate scored 81.1%, fixed full 78.9% and the router 76.7%; the intervals overlap, so the data cannot separate them (G1 FAIL, G2 FAIL). The router is cheaper than the full pipeline on Easy and Moderate questions and dearer on High-risk ones (₹0.2644 against ₹0.1298). Retrieval showed no effect (0 / 0 discordant, p = 1.0) on this multiple-choice set. The High-risk verifier runs in advisory mode: it adds a caution and never withholds or re-answers, because the problem statement asks for a verifying model on high-risk requests and withholding cost accuracy on dev; it is not claimed to improve accuracy. Source: [RESULTS.md](RESULTS.md). The design has no held-out run and none is planned before submission. |
| The verifier is weakly informative | Its AUC is 0.72 on High-risk answers (n = 30) and 0.77 on all 90; 18 of the 28 answers it rejected were correct. It is advisory only: on High risk it flagged 3 of 4 wrong answers and 11 answers in all (8 correct ones got a caution). The advisory policy was chosen after seeing these verdicts (selection effect) and the High-risk interval at n = 30 is wide. On High risk, fixed full (with the verifier) scored 70.0% against 76.7% for Gemini + gate: two questions of 30, within noise, but not a gain. |
| No component ablation on held-out data | The planned v6 arms (fixed Gemini + gate without retrieval, fixed full pipeline) exist in code (`experiment`, protocol v6) but have not been run on a test split. |
| Benchmark style | BhashaBench-Krishi is exam-style multiple choice, not how farmers talk. MCQ accuracy is not a dosing safety study; the dose gate is tested separately. |
| Farmer evidence is four informal conversations, not a study | One recorded phone call (n = 1, consent given, `docs/notes/farmer_interviews.md`) and three summary notes written by the author from real conversations, not verbatim and not recorded ([FARMER_NOTES.md](FARMER_NOTES.md)). Bihar only. No farmer has used KisanRoute; nothing here is validation or adoption. |
| Photo diagnosis is weak | On 12 public-dataset photos (n = 12, no intervals) the top-1 disease match was 4/12 and the label appeared anywhere in the answer 7/12; healthy leaves were recognised 0/2. Photo 11, a healthy tomato leaf, got a chlorantraniliprole recommendation at the label dose. Details: [MEDIA_EVAL.md](MEDIA_EVAL.md). |
| The dose gate does not judge whether a spray is needed | It checks the dose, the unit and the crop registration. A correctly dosed spray for a problem the plant does not have passes as SAFE (photo 11). |
| Speech recognition spelling breaks keyword routing | Whisper wrote tomato as "माटर" and disease as "बिमारी" in voice note 10, so the estimator routed a disease question Easy. Voice note 6 lost its first clause and the system asked for the crop instead of guessing. |
| Latency is seconds, not milliseconds | The problem statement's examples are about 120 ms, 600 ms and 2.5 s. Measured: photo Describe 7 to 54 s per photo, voice notes 4 to 32 s of node time, and p95 31 s on the dev-check router. Source: [MEDIA_EVAL.md](MEDIA_EVAL.md), [RESULTS.md](RESULTS.md). |
| Voice and photo gains were measured on the inputs that exposed the faults | The Whisper prompt, the vision prompt and the fuzzy Devanagari matching were each chosen after reading failures on these same 12 notes and 12 photos, then re-measured on them once. That is not a held-out test: a gain here may not carry to new farmers, voices or photos, and a loss would be reported the same way. The fuzzy matching can also raise the score of an unrelated word that is one edit from a keyword (a Hindi word of 5+ letters); no row of `dev_sweep` changed, but those rows are English. See [MEDIA_EVAL.md](MEDIA_EVAL.md#before--after) and D49. |
| The Groq free tier cannot serve photos | Its 7,000 input tokens a minute allow about 3 photos a minute; 10 of 12 photos failed with HTTP 429 there. Photos now use Gemini through Velona. |

## Safety layer

| Limit | Detail |
|---|---|
| Dose table | 44 of 44 rows are checked by one person (the owner) against the CIB&RC MUP of 30.09.2026; the last 4 were read on 8 Dec 2026, after the held-out runs (the two held-out runs used the 40-row table). No independent second reviewer. On 8 Dec 2026 a friend of the owner re-checked the table sitting together with the owner and the results matched; that is a joint re-check, not an independent review. A re-check sheet exists ([DOSE_REVIEW_SHEET.csv](DOSE_REVIEW_SHEET.csv)); a re-check the owner fills in is not an independent second review and is labelled that way. The table covers 44 chemical-crop pairs only: a dose for any pair not in it is UNKNOWN and handed to the helpline. Evidence: [DOSE_EVIDENCE.md](DOSE_EVIDENCE.md). |
| Gate coverage | Local units such as bigha are not converted. Any dose the gate cannot parse is blocked, which can block safe advice. In one live run a correct imidacloprid answer was blocked because its arithmetic had a bare "100 ml" with no per-hectare basis. |
| Banned list | `data/banned.csv` blocks endosulfan, phorate, phosphamidon, methyl parathion, aldicarb and carbofuran on every crop, and monocrotophos on vegetables. Carbofuran 3% CG is still allowed on labelled crops (S.O. 4294(E), 3 Oct 2023), but the gate cannot read that label, so it fails closed on all carbofuran. The source says it is for guidance, not legal purposes. KisanRoute is not a substitute for the label, a KVK or the Kisan Call Centre. |
| Tier 0 label lookup skips the model and the answer-text gate | For a question that names exactly one chemical, the label dose (or a ban notice) is built from verified rows only and shown with its source page; the unit conversion in `crates/core/src/label.rs` is plain arithmetic covered by unit tests. On in `config.live.toml`, off in `config.toml`, forced off inside `experiment`. |

## Data and service

| Limit | Detail |
|---|---|
| KCC corpus is not redistributed | Experiments retrieve from the Hugging Face copy `mr-oogway/kccdata` (first 20,000 cleaned rows). That copy declares no licence and no source, so it is not committed or copied into the demo container; without `data/raw/kcc_raw.jsonl` the server retrieves from the dose label table rows instead. Details: [THIRD_PARTY.md](THIRD_PARTY.md). |
| KCC rows committed in two splits | `data/splits/test_v1.jsonl` (99 rows) and `dev_v1.jsonl` (49 rows) hold KCC question and answer text from the same unlicensed mirror. Decision (7 Dec 2026): keep them and disclose. The text comes from an unlicensed Hugging Face mirror of Government of India (data.gov.in) records, and no current result or live path depends on it. Anyone who objects to the mirror can delete those 148 rows; only the frozen v1 experiments are affected. |
| Service limits | The live config caps ₹4.00 per question and ₹150 per day; 4 asks run at once (`server::MAX_IN_FLIGHT`), one replica. At the daily cap the server answers 503 "service limit reached". Load numbers: `results/load/`, [LOAD_TEST.md](LOAD_TEST.md). |
| Rupee figures are modelled | The ledger multiplies tokens by list prices in the config (read 1 Dec 2026, ₹92.35 per $). The real bill is the gateway dashboard. `config.toml` keeps the frozen reference prices for offline tests and the frozen v1 to v4 replays. |
| Kimi (T3) is configured but unused live | It stays for the frozen experiments and `just reproduce`; it is validated on 15 dev rows only. |
| Keys | Keys were pasted into chats and logs during development. The deployed app (8 Dec 2026) reads its keys from Azure Container Apps secrets, not from the image ([DEPLOY.md](DEPLOY.md)). Revoking the older exposed key is the owner's action and is not recorded in this repo. |

## Failure modes of KisanRoute itself

| Our failure mode | Effect | Mitigation | Where |
|------------------|--------|------------|-------|
| Dose table rows are wrong or out of date | Gate blocks a safe dose or passes an unsafe one | Each row carries its source and date; unchecked rows never return SAFE | `data/dose_table.csv`, `dose.rs`, `safety.rs` |
| Chemical name or alias not in `aliases.csv` | Dose is not detected as that chemical | Any dose with an unknown chemical is `Unknown`, which blocks | `dose.rs` (`Verdict::blocks`) |
| Dose phrased in a unit we do not parse | Claim missed | A dose that is seen but cannot be parsed is `Unknown` (blocks) | `dose.rs` |
| Estimator misses a risky question | Easy route | In the live design the dose gate runs on every route, so a dose in an Easy answer is still checked; dose and chemical words force High risk | `estimator.rs`, `plan.rs` |
| Verifier rejects a correct answer | A needless caution on a correct answer (8 of 30 High-risk dev answers) | Advisory mode: a rejection never withholds; the answer gets a one-line caution and stop kind `verifier_flagged` | `executor.rs` (`VERIFIER_CAUTION`) |
| A model step fails (timeout, provider error) | No answer | The trace ends in a KCC hand-off with reason `step_failed`, never a server error | `executor.rs`, `guard.rs` |
| A provider retires a configured model | Calls fail | Tiers and models are config; the failed step hands off to KCC | `config.live.toml` |
| Provider rate or spend limit hit mid-run | Run incomplete | Disk cache, pacing per model, resume from cache, hard ₹ cap on real spend | `kisanroute-llm` (`CachedClient`, `RateLimited`), `replay.rs` |
| Model answer not in "Answer: X" form | Counted wrong | `parse_letter` accepts several forms; unparsed rate is reported | `confidence.rs` |

## Prior art and where it fails

Known weaknesses of existing farmer advisory products and LLM routers, the evidence for each, and how KisanRoute responds.

How to read the evidence column:

- Claims come from `docs/notes/research.md` (desk research, 1 Dec 2026) and the earlier design notes. Numbers are the authors' own claims, not our measurements.
- Unverified: means we have the source link but have not re-read the exact passage. Check before quoting it to a judge.
- "Not publicly described" means we found no public mention. It does not prove the feature is absent.

### Farmer advisory products

| Product | Failure mode | Evidence | How KisanRoute improves | Where in code |
|---------|--------------|----------|-------------------------|---------------|
| Farmer.Chat (Digital Green) | High latency on a GPT-4 class pipeline | About 9 s average latency reported. Source: arxiv.org/html/2409.08916v2 (**unverified** passage) | Easy questions skip retrieval and verification and get the lowest compute budget. We report p50 and p95 latency per route | `estimator.rs`, `plan.rs`, `cost.rs` (`percentile`) |
| Farmer.Chat | Many questions left unanswered | About 25% of queries unanswered. Same source (**unverified**) | We do not claim to fix coverage. We abstain on purpose only for unsafe or unknown doses, and log each abstention with a reason | `dose.rs`, trace `stop_reason` |
| Farmer.Chat (Mar 2026 paper) | Dosage errors still occur after fine-tuning | High-severity dosage errors up to 2 per condition. Source: arxiv.org/html/2603.03294v1 (**unverified**) | Every dose in a HighRisk answer is checked against a label table. If the table cannot back it, the dose is removed and the helpline is shown | `dose.rs` (`DoseGate::check`) |
| Farmer.Chat | Already uses a cheap model plus decomposition | GPT-4 / GPT-3.5 split, planner and executor agents, about 85% cheaper than GPT-4 in the 2026 paper | **Not novel for us.** We do not claim "cheap model for farmers" as new | n/a |
| Krishi Saathi (Wadhwani AI) | Built for call-centre advisors; crop-protection summaries with no dose checking described | 279K+ queries. Source: wadhwaniai.org/impact/agriculture/ | Dose gate with unit conversion and crop registration check | `dose.rs` |
| Bharat-VISTAAR | Voice-first, Hindi and English, ICAR packages, weather, prices. No public mention of dose or label verification, or of cost routing | Launched 17 Feb 2026. Source: frontiertech.niti.gov.in story on Bharat-VISTAAR | Per-question cost ledger in INR and a dose gate. Voice is live in our build (Groq Whisper, `[media]` in `config.live.toml`; measured on 12 notes in [MEDIA_EVAL.md](MEDIA_EVAL.md)); photos go to Gemini 3.8 Flash through Velona | `cost.rs`, `dose.rs`, `whisper.rs` |
| Kisan e-Mitra | Scope limited to the PM-Kisan scheme | Source: pib.gov.in/FactsheetDetails.aspx?Id=150641 | Out of scope for us. We answer crop and pest questions, not scheme queries | n/a |
| Kisan Sarathi | Human experts, so slow and costly to scale | 19.2 lakh queries handled (research notes) | We do not replace experts. Blocked doses hand off to the Kisan Call Centre with a structured note | `dose.rs`, `config.toml` (`helpline_text`) |
| ICAR Oilseeds Kisaan Mitra (WhatsApp) | No public mention of dose verification | Feb 2026 launch (research notes) | Same dose gate | `dose.rs` |
| Generic LLM chatbots | Confident but wrong doses; units mixed up (ml per litre vs per acre); one model for every question | General LLM behaviour; no single source | Units are converted before comparison. Route picks retrieval, checks and compute per question. A second model reads High-risk answers (advisory: a disagreement adds a KVK/KCC caution and never withholds); doses are checked by the table, not by a model | `dose.rs`, `confidence.rs`, `plan.rs` |

### LLM routers and cascades

| System | Failure mode or gap | Evidence | How KisanRoute improves | Where in code |
|--------|---------------------|----------|-------------------------|---------------|
| RouteLLM (2024) | Binary strong vs weak choice only. No safety check, no domain verifier | lmsys.org/blog/2024-07-01-routellm/ | Retrieval yes or no, second-model verify yes or no and compute budget chosen per question; dose gate on every route | `plan.rs`, `config.live.toml` `[compute]` |
| FrugalGPT (2023) | Cascade with a learned scorer; needs labelled in-domain data; no per-node cost ledger or safety step | arxiv.org/abs/2305.05176 | Every DAG node logs its own tokens, ms and INR. Dose gate sits outside the cascade and cannot be overridden by escalation | `cost.rs` (`CallRecord.node`), `plan.rs` |
| AutoMix (2023) | Self-verification plus a POMDP meta-verifier. Self-verification can share the model's own blind spots | arxiv.org/abs/2310.12963 | High-risk answers are checked by a second model from a different family (Gemini 3.8 Flash answers, DeepSeek v4.1 Flash verifies, advisory: a disagreement adds a KVK/KCC caution), and doses by a table, not by either model | `plan.rs` (`Verify`), `dose.rs` |
| Hybrid LLM (ICLR 2024) | Small vs large only; no safety, no verifier, no multilingual handling | arxiv.org/abs/2404.14618v1 | Estimator reads Devanagari as a feature; safety floor routes every dose question to HighRisk | `estimator.rs` |
| RouterEval (2025) | Most routers fall short of the best single model; benchmark optimises performance, not cost | arxiv.org/html/2503.10657v2 | We report single-model arms (DeepSeek alone, Gemini + gate), the full pipeline and the router on the same rows, with Wilson intervals and paired tests. An oracle row appears only in the frozen v1 to v4 reports ([HISTORY.md](HISTORY.md)). If the router loses, the README says so (it did: G1 and G2 FAIL) | `eval.rs` |
| RouterBench (2024), LLMRouterBench (Jan 2026) | Simple baselines are hard to beat | arxiv.org/abs/2403.12031, arxiv.org/abs/2601.07206 | Same: baselines are never cut | `eval.rs` |
| OpenRouter Auto (Aug 2026) | Picks among about 30 task types by recent user spend; only a cost-tier knob; no rupee budget; no safety or domain check | openrouter.ai/blog/announcements/introducing-the-new-auto-router/ | Budget in INR per route; domain dose gate | `plan.rs` (`budget_inr`), `dose.rs` |
| Not Diamond | Pre-generation model picker; adds about 100 to 150 ms and $0.05 per 1M routed tokens | llmreference.com/router/not-diamond (third-party profile, **unverified**) | Our estimator is rule-based Rust with no network call. We will report its decision time in microseconds once measured | `estimator.rs` |
| HybridFlow (Dec 2025) | LLM planner writes a subtask DAG; 22 to 24% of planner DAGs needed repair | arxiv.org/pdf/2512.22137 (**unverified** passage) | We do not let an LLM write the graph. The estimator picks one of three fixed, tested DAG templates, so no repair step is needed | `plan.rs` (`plan_for`, `topo_order`) |
| "One Supervisor, Many Modalities" (PwC, Mar 2026) | Already does decomposition plus RouteLLM plus cost tiers | arxiv.org/pdf/2603.11545 | **Not novel for us.** DAG routing with cost tiers is prior work | n/a |
| Conformal Cascade (Jul 2026) | Guarantee needs about 200 calibration queries per tier and 16 samples by default | arxiv.org/pdf/2607.25018 | Optional. If used, we state the weaker guarantee we get with 3 to 5 samples | `eval.rs` (if added) |
| Martian | Could not verify | n/a | Not cited | n/a |

### What is not novel in KisanRoute

These parts are prior work, so we do not claim them as new.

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

## What each test does not cover

| Limit | Detail |
|---|---|
| Estimator recall | variants are authored by the owner, not real farmer text; the split rows are mostly MCQs; labels are hand-made by one person. 14 of 14 hand-labelled Moderate rows were routed Easy, so Moderate recall is not shown. |
| Edge cases | 43 hand-written cases; the no-key run checks hand-off only. Live behaviour is checked only after the laptop run. |
| Load test | mock server, one machine, no network or provider variance; live load is not measured. |
| Injection | cloud run has no key, so the budget stop is not exercised there. |
| Held-out run covers only Easy and Moderate | Easy and Moderate only. High risk has no held-out run. |
| Moderate recall is unmeasured and low | 0 of 14 hand-labelled Moderate questions were routed Moderate (all 14 routed Easy). Easy and Moderate use the same Gemini + gate, so this affects cost and retrieval, not safety. The Easy/Moderate split is weak. |
| Fertiliser and micronutrient amounts are not gated | The dose gate covers pesticides with a verified label row. A live answer gave zinc sulphate at 5 grams per litre and urea at about 65 kg per hectare; neither was checked against any table. A wrong fertiliser amount would reach the farmer. |
| Estimator cues were tuned on 40 variants | The cues were written after seeing 8 misses on the first 40 variants, so those 40 are dev data. The honest number is the 20 fresh variants (15 dose questions), which is small and synthetic, so its interval is wide (79.6 to 100.0). |
| Edge-case expectations were corrected after the first live run | (edge-06, 33, 36, 37, 43; reasons in RESULTS.md and git history). The original expectations were mine and partly wrong, not the system. |
| +3.3 points over fixed Gemini + gate is not a retrieval effect | The live shipped design's +3.3 points over fixed Gemini + gate on dev is not a retrieval effect we can claim. The two live arms disagree on 5 of 90 rows (4 one way, 1 the other, McNemar p = 0.375), while the earlier stored-answer replay with and without passages showed 0 discordant pairs. Different live samples of the same model can differ by about this much, so the difference is within run-to-run noise on this set. The partial held-out run tests it on 200 fresh Easy and Moderate rows. |
| Partial held-out run measured (`results/test_v6_partial/report.md`) | High risk has no held-out run. |
| Held-out run, 5 of 200 shipped-arm rows were refused before any model call | Two hit the 1,000-character length cap (working as designed). Three were refused as off-topic: two were refused on a word list match with no farming term in the question ("investment" in an accounting MCQ; "coding strand" in a molecular-biology MCQ, an older word), and one is not explained by that word list and was not diagnosed. These are exam questions, not farmer questions, but they count as wrong answers for the shipped arm, so the Moderate -3.0 gap is partly this guard. After the held-out run the word list was narrowed to phrases, so those three would now pass the guard; the held-out numbers are not re-run and stay as measured on the earlier build. Real farm questions are not affected, because the off-topic list only applies when no farming term is present. |
| KCC held-out run | the dose gate stopped 146 of 150 real pesticide answers, so it protects by withholding; usefulness on real questions is low until the table covers more products and crops. |
| KCC held-out | the router sent 120 of 150 real pesticide questions to Easy and only 3 to High risk. Safety on these rests on the gate that runs on every route, not on the estimator. |
| KCC held-out | the gate's checker attached one product's dose to another in 4 multi-product answers (false UNSAFE, over-blocking). Found in the hand check and not fixed after the run. |
| Frontend items that need new API fields are post-submission | the gate verdict taken from the matched label row, escalation shown as a counted event (today the page shows only what the trace already records), and an explicit `banned` field (the page reads it from the label-lookup trace note). The Unguarded comparison is loaded as a second request that re-asks the routed question (cache hit), not from a separate endpoint. |
