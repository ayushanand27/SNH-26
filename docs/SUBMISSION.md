# Specto AI-track submission checklist

This draft uses repository evidence only. Test_v3 figures come from [`results/experiment_v3_clean/results.json`](../results/experiment_v3_clean/results.json) (split SHA-256 `8757834868c91cebefe0f7f14e94d9f31abca9374bc20c532122bfaebc0e6092`, n = 201, seed 20261204).

## Specto AI-track checklist

| Field | Submission-ready detail | Evidence |
|---|---|---|
| Models and providers by tier | **T1:** `openai/gpt-oss-20b` via Groq. **T3:** `openai/gpt-oss-120b` via Groq. Optional second opinion: `deepseek/deepseek-v4.1-flash` through the Velona OpenAI-compatible endpoint; it is not a default ladder tier. Voice transcription uses Groq Whisper `whisper-large-v3-turbo`. Photo description is configured as `gemini-3.5-flash-lite` through Google's OpenAI-compatible endpoint with `GEMINI_API_KEY`; its model/prices are marked unverified in config. | [`config.toml`](../config.toml) `[tiers.*]`, `[second_opinion.DS]`, `[vision]`; [`crates/llm/src/whisper.rs`](../crates/llm/src/whisper.rs) |
| Datasets | BhashaBench-Krishi labelled MCQs; Kisan Call Centre (KCC) Q&A corpus for retrieval; CIB&RC *Major Uses of Pesticides (Insecticides)* dated 30.09.2026 for the dose table. The dose table has 33 data rows, of which 12 are marked `checked=yes`; the gate uses only those verified rows. | [`data/raw/bbk_raw.jsonl`](../data/raw/bbk_raw.jsonl), [`data/raw/kcc_raw.jsonl`](../data/raw/kcc_raw.jsonl), [`data/raw/mup_insecticide_30092026.pdf`](../data/raw/mup_insecticide_30092026.pdf), [`data/dose_table.csv`](../data/dose_table.csv), [`docs/DOSE_EVIDENCE.md`](DOSE_EVIDENCE.md) |
| Fine-tuning and calibration | No model fine-tuning or weight updates. Post-hoc `tune` calibration fits Platt maps from (1) T1/T3 agreement and (2) agreement plus verifier acceptance to whether T3's answer was correct, using graded development replay data. The separate committed live `calibrated` policy uses smoothed correctness rates for vote-pattern cells fitted on `dev_v2`; it does not fine-tune a model. | [`crates/app/src/tune.rs`](../crates/app/src/tune.rs), [`crates/core/src/calibrate.rs`](../crates/core/src/calibrate.rs), [`crates/app/src/calibrated.rs`](../crates/app/src/calibrated.rs), [`data/calibrated_cells_dev_v2.json`](../data/calibrated_cells_dev_v2.json) |
| Training / calibration time | Calibration/fit wall time was not recorded in the committed fit artifact. | [`data/calibrated_cells_dev_v2.json`](../data/calibrated_cells_dev_v2.json) |
| Token usage by scenario | The results report has no per-route token field, and the call journal does not tag every call with a route, so a per-route split is not reported. Total across all 1034 recorded calls in [`results/experiment_v3_clean/calls.jsonl`](../results/experiment_v3_clean/calls.jsonl): 650,997 tokens (input + output, all experiment arms; the fixed-arm calls are replayed from cache, the router calls include fresh live calls). | [`crates/app/src/experiment.rs`](../crates/app/src/experiment.rs) `ExperimentReport`; [`crates/core/src/cost.rs`](../crates/core/src/cost.rs) `CallRecord`; [`data/splits/test_v3.jsonl`](../data/splits/test_v3.jsonl) |
| End-to-end latency by route class | Router as shipped, p50 / p95 ms: Easy 501 / 1,182; Moderate 1,603 / 2,923; HighRisk 1,814 / 4,105 (from `results.json.by_route`). | [`crates/app/src/experiment.rs`](../crates/app/src/experiment.rs) `ExperimentReport`, `ArmMetrics` |
| Test_v3 headline | Router as shipped on test_v3 (n=201, one split, one seed): accuracy 35.3% vs fixed T3 65.2% (-29.9 pp, McNemar exact p<0.0001); unsafe-dose leakage 0.0% vs 6.5% (13 wins / 0 losses, p=0.0002); abstention 44.3%; mean cost INR 0.0214 vs 0.0155; mean latency +496 ms. MCQ accuracy counts every abstention as wrong. Against fixed T3+verify the router had no-leak wins 10 / 0 (p=0.0020). No all-metrics win is claimed. Source: results/experiment_v3_clean/results.md. | [`docs/EXPERIMENT.md`](EXPERIMENT.md), [`crates/app/src/experiment.rs`](../crates/app/src/experiment.rs) `ExperimentReport` |
| GPU and VRAM | None used; no project GPU or VRAM allocation. The registered experiment uses hosted provider inference. The repository has an optional Ollama mode, but the live `experiment` command refuses Ollama fallback. | [`docs/EXPERIMENT.md`](EXPERIMENT.md), [`crates/app/src/experiment.rs`](../crates/app/src/experiment.rs) `run_cli`, [`docs/CLI.md`](CLI.md) |
| Embeddings and vector database | None. Retrieval is local, in-memory lexical BM25 over KCC text; there is no embedding model or vector database. If the KCC corpus file is unavailable, the app can fall back to dose-table rows, not a remote vector store. | [`crates/core/src/bm25.rs`](../crates/core/src/bm25.rs) `Bm25Index`; [`crates/app/src/main.rs`](../crates/app/src/main.rs) `load_corpus` |

## RAG, agent, and multimodal pipeline

KisanRoute uses a deterministic estimator and fixed DAG templates, not an LLM-written autonomous plan. Moderate and HighRisk routes retrieve local KCC passages with BM25; retrieved text is supplied to the answering step and evidence support is checked. Voice input is transcribed with Groq Whisper, then routed as text. Photo input is read into text by the configured vision endpoint, then routed. The answer passes through the dose gate; an unsafe, banned, unknown, or unchecked use is withheld and the KCC helpline 1800-180-1551 is shown. Offline media uses canned mocks and is not evidence of live provider performance.

Evidence: [`crates/core/src/plan.rs`](../crates/core/src/plan.rs) `plan_for`, [`crates/core/src/bm25.rs`](../crates/core/src/bm25.rs), [`crates/app/src/executor.rs`](../crates/app/src/executor.rs), [`crates/llm/src/whisper.rs`](../crates/llm/src/whisper.rs), [`crates/llm/src/vision.rs`](../crates/llm/src/vision.rs), [`crates/core/src/dose.rs`](../crates/core/src/dose.rs), [`config.toml`](../config.toml).

## What was built during the hackathon

- A Rust workspace with pure routing/safety logic, hosted model clients, a CLI, and an HTTP dashboard.
- Per-question estimator, fixed Easy/Moderate/HighRisk graphs, execution traces, escalation/stop behavior, and rupee cost/latency accounting.
- Local KCC BM25 retrieval, voice/photo input paths with mock and hosted-provider configurations, and a fail-closed pesticide dose gate.
- Frozen benchmark replays, a post-hoc calibration/tuning path, and the pre-registered held-out test_v3 experiment harness.

Evidence: [`crates/core/src/`](../crates/core/src), [`crates/llm/src/`](../crates/llm/src), [`crates/app/src/`](../crates/app/src), [`docs/EXPERIMENT.md`](EXPERIMENT.md).

## Limitations

- Only 12 of 33 dose-table rows are verified; all other rows must remain fail-closed.
- Offline mode uses canned deterministic answers and mocks; it does not establish model quality, real latency, or provider billing.
- The test_v3 result is one held-out split and one seed; it cannot establish population-wide performance or replication. `router.jsonl` also holds superseded rows from an aborted first attempt (no Groq key was loaded, so calls failed); the report uses the final row per question and shows 0 provider failures.
- Live operation depends on external provider availability, keys, rate limits, and model behavior. Vision configuration is explicitly unverified; voice/photo live paths have not been verified for this submission.
- MCQ accuracy is not a pesticide-safety study. Test_v2 did not measure dose leakage for the MCQ replay; test_v3 is designed to report that separately.

Evidence: [`data/dose_table.csv`](../data/dose_table.csv), [`docs/EXPERIMENT.md`](EXPERIMENT.md), [`results/bakeoff_test_v2.md`](../results/bakeoff_test_v2.md), [`config.toml`](../config.toml).
