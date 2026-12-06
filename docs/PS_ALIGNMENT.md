# Problem statement and judging alignment

How each requirement of SNH-AI-02 NeuroRoute ([PS_NEUROROUTE.md](PS_NEUROROUTE.md)) and each SNH'26 judging criterion ([SNH26_RULES.md](SNH26_RULES.md)) maps to this repo.

**Basis.** Rows below marked *(6 Dec)* were refreshed on 6 Dec 2026 against the live deployment and the test_v3 result; the rest is as of 3 Dec 2026 against `origin/main` at `2daf5ee`. **Current state (6 Dec 2026, `feat/v1-product` = `main`):** three live tiers (`config.live.toml`: DeepSeek T1, Gemini T2, Kimi T3 via Velona), live cap ₹4 per question and ₹150 per day, HighRisk answered by T3 and checked by T2, all branches merged, 913 tests. Where a row below still says ₹0.50 or two tiers, it describes the frozen v1 to v5 runs (`config.toml`, `config.v5.velona.toml`), not the live service. `t3-matching`, `t4-budget`, `deepseek-client`, the bakeoff, replays and tuner are all merged into main; the branch table that stood here is out of date. The requirement-by-requirement coverage table with test names and the bugs found by the 3 Dec tests is in [REQUIREMENTS_TRACEABILITY.md](../REQUIREMENTS_TRACEABILITY.md). Sections below that still say "unmerged" or "partial (hard cap unmerged)" predate that merge: the hard budget cap is on main (`crates/core/src/budget.rs`).

Status key: **done** = on main with tests or a committed result; **partial** = exists but incomplete, unmerged or unmeasured; **missing** = not in the repo.

## 1. Required architecture

| Requirement | Where implemented | Evidence | Status |
|-------------|-------------------|----------|--------|
| Complexity estimator | `crates/core/src/estimator.rs` (features, score, route Easy / Moderate / HighRisk, reasons; any dose or chemical forces HighRisk, including Hindi and romanised names) | `crates/core/src/estimator_tests.rs`; `cargo run -p kisanroute -- --offline ask "..."` prints the estimate | done |
| Model/tool graph generation | `crates/core/src/plan.rs`: one of three fixed DAG templates per route, tiers filled from the price-sorted ladder, budget in INR | `crates/core/src/plan_tests.rs`; plan printed in every `ask` trace | done (templates are fixed, not generated freely; the reason is documented in `plan.rs`) |
| Execution | `crates/app/src/executor.rs` walks the DAG and records each step | `crates/app/src/executor_tests.rs`; `results/demo_traces.json` | done |
| Confidence check | Easy: none beyond the answer; Moderate: code-only evidence check (`crates/core/src/evidence.rs`); HighRisk: cross-model verify plus dose gate; vote helpers in `confidence.rs` | `evidence_tests.rs`, `confidence_tests.rs`, `executor_tests.rs` | done |
| Escalation / termination | Moderate escalates T1 → T3 when evidence support is low; HighRisk retries T3 once with the verifier's objection, then rechecks; a failed recheck or blocked dose hands off to the Kisan Call Centre message; `stop_reason` recorded | `executor_tests.rs`; traces in `results/demo_traces.json` | done |

## 2. Decisions the system must make per input

| Decision | Where implemented | Evidence | Status |
|----------|-------------------|----------|--------|
| Which model runs | `plan.rs` (`escalation_ladder`); tiers in `config.live.toml` (T1 `deepseek/deepseek-v4.1-flash`, T2 `google/gemini-3.8-flash`, T3 `moonshotai/kimi-k3.1-pro` via Velona); `config.toml` is the frozen Groq reference for tests and v1 to v4 replays | `plan_tests.rs`, `config_tests.rs` | done |
| Whether retrieval is needed | `Retrieve` node only in Moderate and HighRisk; BM25 in `crates/core/src/bm25.rs` | `bm25_tests.rs`, `plan_tests.rs` | done |
| Whether vision / audio is needed | Recorded per question in `Needs` (`core::needs`) with retrieval, tool, verify, budget and max steps; shown in the CLI trace, JSON and web page. Voice (Groq Whisper) and photo (`[vision]` model) paths are built and mock-tested, **not verified live**; with no model or key configured they fail closed to KCC with zero model calls *(6 Dec)* | `executor_tests::photo_and_voice_abstain_to_kcc_with_zero_calls` | decided and shown; voice (Groq Whisper) and photo (`[vision]` model) paths are built and unit-tested with mocks, **not verified live**; they fail closed to KCC when a model or key is missing *(6 Dec)* |
| Whether an external tool is invoked | Dose gate (`crates/core/src/dose.rs`, label table `data/dose_table.csv`, aliases `data/aliases.csv`) and BM25 retrieval. Stricter gate on `t3-matching` | `dose_tests.rs`, `crates/core/tests/dose_props.rs`, `just mutants` | done on main; stricter gate partial (unmerged) |
| Whether another model verifies | `Verify` node in HighRisk (`plan.rs`, `executor.rs`) | `executor_tests.rs` | done |
| How much compute budget | `Plan.budget_inr` in `plan.rs` (estimate per plan). Hard per-question cap (₹4.00 live; ₹0.50 in the frozen v5 run) is enforced before every call and a daily ₹ cap guards the public server; both on main *(6 Dec)* | `plan_tests.rs`; `budget_tests.rs` on `t4-budget` | done *(6 Dec)* |
| When to stop | `Stop` node, evidence / verify outcome, dose gate, guardrails and abstention (`guard.rs`, `safety.rs`) | `guard_tests.rs`, `safety_tests.rs`, `executor_tests.rs` | done |

## 3. Expected output

| Expected output | Where implemented | Evidence | Status |
|-----------------|-------------------|----------|--------|
| At least 3 components / models | 3 LLM tiers live (T1 DeepSeek, T2 Gemini, T3 Kimi; the frozen reference ladder has 2), BM25 retrieval, evidence check, dose gate, input/output guardrails | `config.toml`; module tests above | done |
| Dynamic routing | `estimator.rs` + `plan.rs` choose route and graph per question | `estimator_tests.rs`; `cargo run -p kisanroute -- --offline demo` | partial: the route is chosen per question, the graph is one of three fixed templates (`graph_decisions` in the trace says why each node is there) |
| Confidence estimation | `evidence.rs`, `confidence.rs`; ECE code in `crates/core/src/eval.rs` | unit tests only; no committed calibration (ECE) result for the live path; Easy runs no check | partial |
| Cost / latency tracking | `crates/core/src/cost.rs`: every call logged with tokens, ms, USD, INR and DAG node (`results/calls.jsonl`, git-ignored) | `cost_tests.rs`; per-step cost and ms in `results/demo_traces.json` and `results/freeform_eval.json` | done |
| Automatic escalation | `executor.rs` (Moderate T1 → T3; HighRisk retry and recheck) | `executor_tests.rs`; escalated steps in committed traces | done |
| Measurable improvement over a fixed pipeline | `bakeoff` (paired bootstrap vs fixed T3) on test_v1 and test_v2, each scored once; `tune` on dev only (`refuse_test` rejects any `test_*` split) | **test_v2** (`results/bakeoff_test_v2.md`, 180 MCQs; dev_v2 SHA-256 `611aba71…f19d`, test_v2 `e1054e6f…4ac5`; DS = `deepseek/deepseek-v4.1-flash` via velona.in): the live 2-tier router (`routed T1 / T3 / T3+verify`, a counterfactual leg mix) is 58.3% vs fixed T3 63.3%, cost ratio 0.999 (0.939–1.052, not significant), −5.0 pts (−10.0 to +0.0). Offline only: `calibrated` 68.9%, 13.9% wrong, 17.2% abstain, ₹56.58/1k, selective ECE 0.036 over 149 shown answers, HighRisk wrong 5.0% vs 40.0% for fixed T3; `fixed tiebreak` 71.1%, 28.9% wrong, 0.0% abstain, ₹42.73/1k. Both are 3–4× fixed T3's ₹13.23/1k (cost ratios 4.276 and 3.230). Pareto front (INR vs accuracy): fixed T1, fixed T3, fixed tiebreak. **test_v1**: no routed policy beats the best fixed pipeline; tuned router +1.9 pts at fixed-safe wrong rate, +37% cost | **not shown for the live router, on either split.** On test_v3 (n=201, live, pre-registered) the shipped router had 0.0% unsafe-dose leakage vs 6.5% for fixed T3 but 35.3% vs 65.2% accuracy, because abstention is non-selective: fixed T3 is 64.0% correct on the 89 questions the router refused, and the 0% leakage comes from the dose gate, not from abstaining. RouteLite (`config.lite.toml`) is the follow-up policy, frozen before a single run on test_v4 *(6 Dec)*. A safety–cost frontier is shown offline (fewer wrong answers for more ₹), not a cost win. **test_v5** (n=183, 3 live tiers, ₹0.50 cap; `results/experiment_v5/derived.md`): router 31.7% accuracy (abstentions count as wrong; it answered 65 of 183 and was right on 89.2% of those), 0.0% leak, 64.5% abstain, ₹0.0708 per question. Fixed T3 82.0%, 7.7% leak, ₹0.3023; with the same dose gate applied to stored answers fixed T3 is 76.0% at 0.0% leak, and fixed T1 + gate is 67.2% at 0.0% leak for ₹0.0577. So the zero leak comes from the gate, not the router, and the router did not beat a fixed pipeline: the ₹0.50 cap refused every Kimi escalation (worst case ₹1.74), 0 of 61 high-risk questions escalated. The ₹4 run (v5b) is post-hoc sensitivity analysis, not a headline. Limits: MCQ accuracy is not a dosing safety study; test_v2 has near-duplicate soil-moisture items |

## 4. Judging criteria

| Criterion (weight) | Where in the repo | Evidence | Status |
|--------------------|-------------------|----------|--------|
| Technical implementation (25) | Three-crate Rust workspace (`crates/core`, `crates/llm`, `crates/app`); circuit breaker, rate limiter, disk cache, Ollama fallback (`crates/app/src/backend.rs`) | about 510 test functions; `just check` (fmt, clippy `-D warnings`, nextest, `cargo audit`, `cargo deny`); `.github/workflows/ci.yml`; `just mutants` on the dose gate | done; all branches merged into main |
| Innovation and originality (20) | Unit-aware dose gate that escalation cannot override; per-node rupee ledger; prior work stated in `docs/FAILURES.md` | `docs/DOSE_GATE.md`, `docs/DECISIONS.md`; no committed safety-slice audit | partial (test_v3 and kcc-eval tables are in the README; 40 of 44 dose rows are verified against the MUP PDF by one person) |
| Problem solving and impact (20) | Farmer advice where a wrong dose is harmful; KCC helpline hand-off | `results/freeform_eval.json` (dose leaks blocked); `docs/FARMER_INTERVIEW.md` is a guide, no interview results committed | partial |
| User experience (15) | `serve` command: demo page (`crates/app/src/page.html`) and `POST /ask` (`crates/app/src/server.rs`); CLI `ask` / `demo` traces | `cargo run -p kisanroute -- serve`; no screenshots or user feedback committed | partial |
| Scalability and feasibility (10) | Price-sorted tier ladder from config; provider router; DeepSeek / gateway tier on `deepseek-client`; budget cap on `t4-budget` | `router_tests.rs`; no load or throughput test | partial |
| Presentation and demonstration (10) | `README.md`, `docs/` | Live demo is deployed on Azure Container Apps (URL in README); README traces and plans were refreshed from live runs on 6 Dec. Demo video: to be recorded *(6 Dec)* | partial (video pending) |

## 5. Disclosures

Third-party technologies, APIs, models, datasets and services actually used or configured in the repo. Sources: `config.toml`, `.env.example`, `README.md`, `docs/DECISIONS.md`, `crates/llm/src/`.

**Models and inference APIs**

| Item | How it is used | Where |
|------|----------------|-------|
| `deepseek/deepseek-v4.1-flash` via Velona | T1: Easy and Moderate first answer | `config.live.toml`, `crates/llm/src/openai_compat.rs` |
| `google/gemini-3.8-flash` via Velona | T2: escalation step and HighRisk verifier | `config.live.toml` |
| `moonshotai/kimi-k3.1-pro` via Velona | T3: HighRisk answer, last escalation step | `config.live.toml` |
| `openai/gpt-oss-20b` and `gpt-oss-120b` via Groq | Frozen reference ladder for offline tests and the v1 to v4 replays only | `config.toml` |
| Ollama (local server, default model `gpt-oss:20b`) | Fallback when Groq fails, or `--ollama` | `crates/app/src/backend.rs` |
| Google Gemini API | Client code for query embeddings (`crates/llm/src/gemini.rs`); `GEMINI_API_KEY` is a required key, but the app does not route answers to Gemini on main | `crates/llm/src/gemini.rs`, `crates/core/src/config.rs` |
| DeepSeek `deepseek-v4-pro`, directly or through the Velona gateway (`velona.in`) | Opt-in T3, commented out in `config.toml`; branch `deepseek-client` only | `docs/DECISIONS.md` D31, D32 on that branch |
| `qwen/qwen3.8-27b` (Groq preview) | Planned T2, dropped 1 Dec 2026; not used | `config.toml` comment |
| Sarvam (Hindi speech-to-text) | Key name in `.env.example` only; not implemented | `.env.example`, `docs/PLAN.md` |

**Datasets and reference data**

| Item | Use | Terms |
|------|-----|-------|
| BhashaBench-Krishi (`bharatgenai/BhashaBench-Krishi`, BharatGen) | MCQ questions in the frozen splits | CC BY 4.0, gated on Hugging Face |
| Kisan Call Centre Q&A (`mr-oogway/kccdata` on Hugging Face) | Retrieval corpus, frozen-split free-form rows, demo questions | See the dataset card; data originates from the Government of India |
| CIB&RC "Major Uses of Pesticides (Insecticides)" (as on 30.09.2026) and PPQS bio-insecticides list | Dose table `data/dose_table.csv` | Government publications, "for guidance, not legal purposes" |
| Wise mid-market USD/INR rate (1 Dec 2026) | Rupee conversion in `config.toml` | Public rate |

**Services and tools**

| Item | Use |
|------|-----|
| Hugging Face Hub (`datasets`, `python-dotenv` in `scripts/download.py`) | One-time raw data download |
| Kisan Call Centre helpline 1800-180-1551 | Hand-off text when a dose is blocked or no model is reachable |
| GitHub Actions | CI (`.github/workflows/ci.yml`) |
| Rust crates (e.g. axum for the server; full list in `Cargo.lock`), cargo-nextest, cargo-audit, cargo-deny, cargo-mutants | Build, test and checks |

## 6. PPT readiness

Each item of [SNH26_PPT_FORMAT.md](SNH26_PPT_FORMAT.md) against what the repo can already answer. Token and latency figures are taken only from committed traces and the recorded dev replay; nothing here is estimated.

| PPT item | What the repo can answer now | Source | Missing |
|----------|------------------------------|--------|---------|
| 01 Full name, project ID | nothing (personal / organiser data) | none | to fill by hand |
| 01 Track name, project title | AI track, SNH-AI-02 NeuroRoute; title "KisanRoute" | `README.md` | final title wording |
| 02 Problem statement, mapped challenge | NeuroRoute summary | `docs/PS_NEUROROUTE.md`, `docs/PROBLEM.md` | none |
| 02 Target users, why it matters | Indian farmers asking crop and pesticide questions; a wrong dose can harm crop or person | `README.md` "Why farmers" | farmer interview results (`docs/FARMER_INTERVIEW.md` is a guide only) |
| 03 Architecture diagram | Mermaid flowchart | `README.md` "Architecture", `docs/ARCHITECTURE.md` | exported image for the slide; diagram still shows the old Easy self-check |
| 03 Key technologies | Rust workspace (axum, tokio), Velona API (3 tiers), Groq (voice and photo), BM25, Ollama fallback | `Cargo.toml`, `config.toml`, `crates/` | none |
| 03 What was built during the hackathon | full commit history from 1 Dec 2026 | `git log` | a short written list |
| 04 AI approach | GenAI with RAG (BM25 over KCC answers), cross-model verification, rule-based guardrails, routing; voice (Whisper) and photo (vision) paths are built and mock-tested, not verified live | `crates/core/src/plan.rs`, `bm25.rs`, `guard.rs` | none |
| 04 AI-powered components | T1 and T3 LLM tiers, verifier, evidence check, dose gate | sections 1 to 3 above | none |
| 05 Expected impact, differentiators | dose gate that escalation cannot override; per-node rupee ledger | `docs/DOSE_GATE.md`, `README.md` "Limitations and honesty" | measured safety-slice audit |
| 05 Demo flow | `demo` runs one easy, one moderate, one high-risk question against fixed pipelines | `cargo run -p kisanroute -- demo`, `results/demo_traces.json` | a scripted jury walkthrough; hosted demo |
| Models used, provider | `deepseek-v4.1-flash` (T1), `gemini-3.8-flash` (T2), `kimi-k3.1-pro` (T3) via Velona; Groq for voice and photo; optional local Ollama | `config.live.toml`, `crates/app/src/backend.rs` | none |
| Datasets | BhashaBench-Krishi, KCC Q&A, CIB&RC label list | section 5 above | none |
| Fine-tuning details | none: no model is fine-tuned | repo | state "none" on the slide |
| Training time | none: no training | repo | state "none" on the slide |
| Token usage, 2 to 3 scenarios | see "Recorded token usage and latency" below | `results/demo_traces.json`, `results/replay_dev_v1.jsonl` (local main) | test-split figures; demo traces predate the current Easy and Moderate graphs |
| End-to-end latency | sum of recorded step times per question, below | same | test-split p50 / p95 per route; router decision time |
| GPU, VRAM / memory | no GPU used: all inference is through hosted APIs (Velona, Groq). The optional Ollama fallback runs on the user's machine and is not measured | `crates/app/src/backend.rs` | RAM use of the binary, if wanted |
| Embedding / vector DB | none in use: retrieval is BM25 (lexical, in memory). A Gemini embedding client exists in `crates/llm/src/gemini.rs` but is not wired into the app | `bm25.rs`, `gemini.rs` | none |
| RAG / agent / multimodal pipeline | RAG: top-5 BM25 passages from KCC in Moderate and HighRisk prompts; fixed DAG per route, not a free-form agent; voice and photo are mock-tested only | `plan.rs`, `executor.rs` | none |

### Recorded token usage and latency

**Demo traces** (`results/demo_traces.json`, live Groq run, 1 Dec 2026). These were recorded with an earlier graph in which Easy and Moderate ran a one-vote T1 self-check; the current Easy route is one T1 call and Moderate uses the code-only evidence check, so rerun `demo` before quoting these on a slide. Latency is the sum of recorded step times.

| Scenario | Policy | Calls | Tokens in | Tokens out | Latency (ms) | INR |
|----------|--------|------:|----------:|-----------:|-------------:|----:|
| Easy: "When should I sow wheat in Punjab?" | routed | 2 | 524 | 186 | 995 | 0.008782 |
| | fixed: one T3 call | 1 | 235 | 172 | 720 | 0.012786 |
| Moderate: tomato leaves curling and yellow | routed (escalated to T3; dose gate blocked, UNKNOWN) | 3 | 1,191 | 869 | 2,677 | 0.045505 |
| | fixed: one T3 call | 1 | 245 | 229 | 916 | 0.016083 |
| High-risk: imidacloprid per acre | routed (verifier rejected, T3 retried) | 3 | 1,415 | 559 | 2,275 | 0.045505 |
| | fixed: one T3 call | 1 | 245 | 256 | 982 | 0.017579 |

**Dev replay** (`results/replay_dev_v1.jsonl`, 100 questions of the frozen `dev_v1` split, uncached live calls; committed on local main only). The replay records each tier's answer and the verify call per question, not the routed path, so the figures below are first-pass costs of the current graphs: Easy and Moderate = the T1 answer (Moderate escalation not included); HighRisk = T3 answer + T1 verify (retry and recheck not recorded). Medians per question; p95 is nearest-rank.

| Route | n | Median tokens in | Median tokens out | Median ms | p95 ms |
|-------|--:|-----------------:|------------------:|----------:|-------:|
| Easy (T1 answer) | 34 | 434 | 150 | 576 | 790 |
| Moderate (T1 answer, first pass) | 33 | 463 | 127 | 555 | 921 |
| HighRisk (T3 answer + T1 verify) | 33 | 759 | 261 | 1,323 | 1,937 |

## 7. What to do next, by judging weight

1. **Technical implementation (25).** Merge `t3-matching`, `t4-budget` and `deepseek-client`, push `t5-scoring` and the local `replay` commits, and keep `just check` green on main after each merge.
2. **Innovation and originality (20).** Run and commit the dose-gate safety-slice audit (no check vs LLM only vs table + LLM) so the main claim has a number behind it.
3. **Problem solving and impact (20).** Finish the `test_v1` replay, run `bakeoff`, and commit the report with its bootstrap CIs. Fill the README results tables from that file only, and state plainly if the router does not beat a fixed pipeline on a measure.
4. **User experience (15).** Make the `serve` page presentable for a farmer-style question flow, and show the route, cost and dose-gate verdict in plain language.
5. **Scalability and feasibility (10).** Report router decision time and INR per 1,000 questions from the replay; note free-tier and paid-tier limits.
6. **Presentation and demonstration (10).** Host a live demo, record the demo video, refresh the README (built commands, current route graphs), and fill in the submission items listed in [SNH26_RULES.md](SNH26_RULES.md).
