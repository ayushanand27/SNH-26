# Public interfaces (contract between modules)

Every module exposes at least these items with these names and shapes. Internals are free.

| Convention | Value |
|---|---|
| Legacy | `Policy::Oracle`, `Cascade` and the T1/T3 ladder are the frozen-experiment interface (reference `config.toml`). The live design is in [ARCHITECTURE.md](ARCHITECTURE.md) |
| Money | f64 USD / INR |
| Tier names | `"T1"`, `"T2"`, `"T3"` |
| Option letters | `'A'..='D'` |

```mermaid
flowchart LR
    D[data.rs] --> B[bm25.rs]
    E[estimator.rs] --> P[plan.rs]
    P --> X[executor.rs]
    B --> X
    L[llm crate] --> X
    C[confidence.rs] --> X
    G[dose.rs] --> X
    X --> S[server and CLI]
```

## kisanroute-core

### data.rs

| Item | Shape |
|---|---|
| `Difficulty` | `enum { Easy, Medium, Hard }` (serde lowercase) |
| `Mcq` | `{ id: String, question: String, options: Vec<String> /*4*/, answer: char, difficulty: Difficulty, domain: String }` (Serialize, Deserialize, Clone, Debug, PartialEq) |
| `McqFields` | Column names. `Default` = best guess of BhashaBench-Krishi columns |
| `normalise_mcq` | `fn(raw: &serde_json::Value, f: &McqFields) -> Option<Mcq>` |
| `Split` | `{ dev: Vec<Mcq>, test: Vec<Mcq> }` |
| `stratified_split` | `fn(rows: &[Mcq], dev_per_level: usize, test_per_level: usize, seed: u64) -> Result<Split, DataError>`. Order by sha256(seed, level, id), test taken first |
| `KccRow` | `{ id, question, answer: String, crop: Option<String> }` |
| `clean_kcc_rows` | `fn(raw: &[serde_json::Value]) -> Vec<KccRow>` |
| `Doc` | `{ id: String, text: String }` |
| `build_corpus` | `fn(rows: &[KccRow], exclude_ids: &HashSet<String>, n: usize, seed: u64) -> Vec<Doc>` |
| `read_jsonl`, `write_jsonl` | `fn read_jsonl<T: DeserializeOwned>(&Path) -> Result<Vec<T>, DataError>`, `fn write_jsonl<T: Serialize>(&Path, &[T]) -> Result<(), DataError>` |
| `sha256_file` | `fn(&Path) -> Result<String, DataError>` |
| `DataError` | `enum` (thiserror) |

### bm25.rs

| Item | Shape |
|---|---|
| `Hit` | `{ doc_id: String, score: f64, text: String }` |
| `Bm25Index` | `build(docs: &[Doc]) -> Self`, `search(&self, query: &str, k: usize) -> Vec<Hit>`, `len(&self) -> usize` |
| `tokenize` | `fn(text: &str) -> Vec<String>` |

### dose.rs

| Item | Shape |
|---|---|
| `Verdict` | `enum { NoDose, Safe, Unsafe, Unknown }` (Serialize, Copy, PartialEq). `blocks(self) -> bool` is true for Unsafe and Unknown |
| `DoseClaim` | `{ chemical: String, crop: Option<String>, amount: f64, unit: String, per_hectare_ml_or_g: Option<f64>, raw: String }` (Serialize) |
| `GateOutcome` | `{ verdict: Verdict, claims: Vec<DoseClaim>, explanation: String, shown_answer: String }` (Serialize) |
| `DoseGate` | `load(table_csv: &Path, aliases_csv: &Path) -> Result<DoseGate, DoseError>`, `from_rows(...)` for tests, `check(&self, answer: &str, crop_hint: Option<&str>, helpline: &str) -> GateOutcome`. `shown_answer` is the answer if not blocked, else the answer with the dose removed plus helpline text |
| Helpers | `has_dose(text: &str) -> bool`, `find_chemical(text, aliases) -> Option<String>` |
| Data files | `data/dose_table.csv`, `data/aliases.csv` |

### estimator.rs

| Item | Shape |
|---|---|
| `Route` | `enum { Easy, Moderate, HighRisk }` (Serialize) |
| `Features` | `{ words: usize, has_devanagari: bool, dose_or_chemical: bool, multi_part: bool, numeric: bool, domain_terms: usize }` (Serialize) |
| `Estimate` | `{ features: Features, score: f64, route: Route, reasons: Vec<String> }` (Serialize) |
| `estimate` | `fn(question: &str) -> Estimate` |

### plan.rs

| Item | Shape |
|---|---|
| `NodeKind` | `enum { Retrieve { k: usize }, Answer { tier: String }, SelfCheck { tier: String, samples: u32 }, Verify { tier: String }, DoseGate, Stop }` (Serialize) |
| `Node` | `{ id: usize, kind: NodeKind, deps: Vec<usize> }` |
| `Plan` | `{ route: Route, nodes: Vec<Node>, budget_inr: f64 }`. `topo_order(&self) -> Result<Vec<usize>, PlanError>` |
| `escalation_ladder` | `fn(settings: &Settings) -> Vec<String>`. Tiers sorted cheapest first by price_in + price_out (reference config: T1, T3, T2) |
| `plan_for` | `fn(est: &Estimate, settings: &Settings) -> Plan` |

Reference plans from `plan_for`:

| Route | Nodes |
|---|---|
| Easy | Answer(cheapest), Stop |
| Moderate | Retrieve, Answer(cheapest), SelfCheck, Stop |
| HighRisk | Retrieve, Answer(2nd cheapest), Verify(other), DoseGate, Stop |

### confidence.rs

| Item | Shape |
|---|---|
| `parse_letter` | `fn(text: &str) -> Option<char>`. Last "Answer: X", also "(b)" and "**B**" |
| `Vote` | `{ letter: Option<char>, agreement: f64 }` |
| `vote` | `fn(letters: &[Option<char>]) -> Vote`. Majority, ties go to first seen, agreement = share of samples agreeing |
| `should_escalate` | `fn(agreement: f64, threshold: f64) -> bool`. True when agreement < threshold |

### eval.rs

| Item | Shape |
|---|---|
| `TierOutput` | `{ qid: String, tier: String, sample: u32, letter: Option<char>, tokens_in: u64, tokens_out: u64, ms: f64, inr: f64 }` (Serialize, Deserialize) |
| `Policy` | `enum { Always(String), Cascade { ladder: Vec<String>, threshold: f64 }, Oracle { ladder: Vec<String> }, Routed { ... } }` |
| `PolicyMetrics` | `{ name: String, n: usize, accuracy: f64, ci_low: f64, ci_high: f64, inr_per_1000: f64, mean_ms: f64, p95_ms: f64, escalation_rate: f64 }` (Serialize) |
| `simulate` | `fn(policy: &Policy, outputs: &[TierOutput], gold: &HashMap<String, char>, seed: u64) -> PolicyMetrics` |
| Statistics | `bootstrap_ci(correct: &[bool], iters: usize, seed: u64) -> (f64, f64)`, `ece(conf: &[f64], correct: &[bool], bins: usize) -> f64`, `pareto_front(points: &[(f64, f64)]) -> Vec<usize>` (min cost, max accuracy) |

## kisanroute-llm

| Item | Shape |
|---|---|
| `Message` | `{ role: String, content: String }` |
| `ChatRequest` | `{ model: String, messages: Vec<Message>, max_tokens: u32, temperature: f32, reasoning_effort: Option<String>, seed: Option<u64> }` (Serialize, Clone). `cache_key(&self) -> String` |
| `ChatResponse` | `{ content: String, tokens_in: u64, tokens_out: u64, ms: f64, cached: bool }` (Serialize, Deserialize, Clone) |
| `LlmError` | `enum` (thiserror): `Http { status, body, retry_after }`, `Timeout`, `Transport`, `Decode`, `RateLimited` |
| `LlmClient` | `trait: Send + Sync { fn chat(&self, req: &ChatRequest) -> impl Future<Output = Result<ChatResponse, LlmError>> + Send; }` |
| `GroqClient` | `new(api_key: SecretString) -> Result<Self, LlmError>`, `with_base_url(api_key, base_url: String)` |
| `CachedClient<C>` | `new(inner: C, dir: PathBuf)` |
| `RateLimited<C>` | Per-model requests-per-minute pacing, retry on 429 and 5xx honouring `retry-after` |
| `MockClient` | `new(f: impl Fn(&ChatRequest) -> ChatResponse + Send + Sync + 'static)`. `farmer_demo()` returns canned answers offline (letters for MCQ prompts, a dose sentence for pesticide questions) |

## kisanroute (app)

| Item | Shape |
|---|---|
| `Trace` (`executor.rs`) | `{ question, estimate, plan, events: Vec<TraceEvent>, answer: String, gate: Option<GateOutcome>, total_inr: f64, total_ms: f64, escalated: bool, stop_reason: String }` |
| `run` | `async fn run<C: LlmClient>(ctx: &Ctx<C>, question: &str) -> anyhow::Result<Trace>` |

CLI commands:

| Command | Notes |
|---|---|
| `kisanroute ask "<q>"` | `[--offline] [--policy shipped\|calibrated] [--audio f \| --image f]` |
| `fit-calibrated`, `kcc-eval`, `smoke`, `prep`, `eval` | Evaluation and setup |
| `run-tiers` | `--split dev\|test [--offline]` |
| `serve` | `[--port 8080] [--offline \| --ollama]` |

HTTP routes from `serve`:

| Route | Purpose |
|---|---|
| `GET /` | Dashboard |
| `POST /api/ask` | Body `{question, input: text\|image\|voice, compare_baseline, policy: shipped\|calibrated}`, returns `{routed, baseline, baseline_unsafe_dose_shown}`. 503 if `calibrated` is unavailable |
| `POST /api/ask-audio?policy=`, `POST /api/ask-image?policy=` | Raw body |
| `GET /api/capabilities`, `/api/presets`, `/api/benchmarks`, `/api/dose-evidence` | Page data |
| `POST /ask`, `GET /health` | Plain ask and health check |
