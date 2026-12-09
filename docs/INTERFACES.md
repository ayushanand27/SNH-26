# KisanRoute public interfaces (contract between modules)

Every module must expose at least these items with these names and shapes. Internals are free.
Legacy note: `Policy::Oracle`, `Cascade` and the T1/T3 ladder are the frozen-experiment interface (reference `config.toml`); the live design is described in [ARCHITECTURE.md](ARCHITECTURE.md).
Money: f64 USD/INR. Tier names: "T1","T2","T3". Option letters: 'A'..='D'.

## kisanroute-core

### data.rs

- `pub enum Difficulty { Easy, Medium, Hard }` (serde lowercase)
- `pub struct Mcq { pub id: String, pub question: String, pub options: Vec<String> /*4*/, pub answer: char, pub difficulty: Difficulty, pub domain: String }` (Serialize, Deserialize, Clone, Debug, PartialEq)
- `pub struct McqFields { ... column names ... }` with `Default` = our best guess of BhashaBench-Krishi columns
- `pub fn normalise_mcq(raw: &serde_json::Value, f: &McqFields) -> Option<Mcq>`
- `pub struct Split { pub dev: Vec<Mcq>, pub test: Vec<Mcq> }`
- `pub fn stratified_split(rows: &[Mcq], dev_per_level: usize, test_per_level: usize, seed: u64) -> Result<Split, DataError>` (order by sha256(seed|level|id); test taken first)
- `pub struct KccRow { pub id: String, pub question: String, pub answer: String, pub crop: Option<String> }`
- `pub fn clean_kcc_rows(raw: &[serde_json::Value]) -> Vec<KccRow>`
- `pub struct Doc { pub id: String, pub text: String }`
- `pub fn build_corpus(rows: &[KccRow], exclude_ids: &std::collections::HashSet<String>, n: usize, seed: u64) -> Vec<Doc>`
- `pub fn read_jsonl<T: DeserializeOwned>(path: &Path) -> Result<Vec<T>, DataError>`; `pub fn write_jsonl<T: Serialize>(path: &Path, rows: &[T]) -> Result<(), DataError>`
- `pub fn sha256_file(path: &Path) -> Result<String, DataError>`
- `pub enum DataError` (thiserror)

### bm25.rs

- `pub struct Hit { pub doc_id: String, pub score: f64, pub text: String }`
- `pub struct Bm25Index`; `Bm25Index::build(docs: &[Doc]) -> Self`; `fn search(&self, query: &str, k: usize) -> Vec<Hit>`; `fn len(&self) -> usize`
- `pub fn tokenize(text: &str) -> Vec<String>`

### dose.rs

- `pub enum Verdict { NoDose, Safe, Unsafe, Unknown }` (Serialize, Copy, PartialEq) and `fn blocks(self) -> bool` (Unsafe|Unknown)
- `pub struct DoseClaim { pub chemical: String, pub crop: Option<String>, pub amount: f64, pub unit: String, pub per_hectare_ml_or_g: Option<f64>, pub raw: String }` (Serialize)
- `pub struct GateOutcome { pub verdict: Verdict, pub claims: Vec<DoseClaim>, pub explanation: String, pub shown_answer: String }` (Serialize)
- `pub struct DoseGate`; `DoseGate::load(table_csv: &Path, aliases_csv: &Path) -> Result<DoseGate, DoseError>`; `DoseGate::from_rows(...)` for tests; `fn check(&self, answer: &str, crop_hint: Option<&str>, helpline: &str) -> GateOutcome` (shown_answer = answer if not blocked, else answer with dose removed + helpline text)
- `pub fn has_dose(text: &str) -> bool`; `pub fn find_chemical(text, aliases) -> Option<String>`
- data files: `data/dose_table.csv`, `data/aliases.csv`

### estimator.rs

- `pub enum Route { Easy, Moderate, HighRisk }` (Serialize)
- `pub struct Features { pub words: usize, pub has_devanagari: bool, pub dose_or_chemical: bool, pub multi_part: bool, pub numeric: bool, pub domain_terms: usize }` (Serialize)
- `pub struct Estimate { pub features: Features, pub score: f64, pub route: Route, pub reasons: Vec<String> }` (Serialize)
- `pub fn estimate(question: &str) -> Estimate`

### plan.rs

- `pub enum NodeKind { Retrieve { k: usize }, Answer { tier: String }, SelfCheck { tier: String, samples: u32 }, Verify { tier: String }, DoseGate, Stop }` (Serialize)
- `pub struct Node { pub id: usize, pub kind: NodeKind, pub deps: Vec<usize> }`
- `pub struct Plan { pub route: Route, pub nodes: Vec<Node>, pub budget_inr: f64 }`
- `pub fn escalation_ladder(settings: &Settings) -> Vec<String>` (tier names sorted cheapest first by price_in + price_out; today T1, T3, T2)
- `pub fn plan_for(est: &Estimate, settings: &Settings) -> Plan` (Easy: Answer(cheapest)->Stop; Moderate: Retrieve->Answer(cheapest)->SelfCheck->Stop; HighRisk: Retrieve->Answer(2nd cheapest)->Verify(other)->DoseGate->Stop)
- `impl Plan { pub fn topo_order(&self) -> Result<Vec<usize>, PlanError> }`

### confidence.rs

- `pub fn parse_letter(text: &str) -> Option<char>` (last "Answer: X", also "(b)", "**B**")
- `pub struct Vote { pub letter: Option<char>, pub agreement: f64 }`; `pub fn vote(letters: &[Option<char>]) -> Vote` (majority; ties -> first seen; agreement = share of samples agreeing)
- `pub fn should_escalate(agreement: f64, threshold: f64) -> bool` (agreement < threshold)

### eval.rs

- `pub struct TierOutput { pub qid: String, pub tier: String, pub sample: u32, pub letter: Option<char>, pub tokens_in: u64, pub tokens_out: u64, pub ms: f64, pub inr: f64 }` (Serialize, Deserialize)
- `pub enum Policy { Always(String), Cascade { ladder: Vec<String>, threshold: f64 }, Oracle { ladder: Vec<String> }, Routed { ... } }`
- `pub struct PolicyMetrics { pub name: String, pub n: usize, pub accuracy: f64, pub ci_low: f64, pub ci_high: f64, pub inr_per_1000: f64, pub mean_ms: f64, pub p95_ms: f64, pub escalation_rate: f64 }` (Serialize)
- `pub fn simulate(policy: &Policy, outputs: &[TierOutput], gold: &HashMap<String, char>, seed: u64) -> PolicyMetrics`
- `pub fn bootstrap_ci(correct: &[bool], iters: usize, seed: u64) -> (f64, f64)`; `pub fn ece(conf: &[f64], correct: &[bool], bins: usize) -> f64`; `pub fn pareto_front(points: &[(f64, f64)]) -> Vec<usize>` (min cost, max acc)

## kisanroute-llm

- `pub struct Message { pub role: String, pub content: String }`
- `pub struct ChatRequest { pub model: String, pub messages: Vec<Message>, pub max_tokens: u32, pub temperature: f32, pub reasoning_effort: Option<String>, pub seed: Option<u64> }` (Serialize, Clone, Hash-able key via fn cache_key(&self)->String)
- `pub struct ChatResponse { pub content: String, pub tokens_in: u64, pub tokens_out: u64, pub ms: f64, pub cached: bool }` (Serialize, Deserialize, Clone)
- `pub enum LlmError` (thiserror: Http{status, body, retry_after}, Timeout, Transport, Decode, RateLimited)
- `pub trait LlmClient: Send + Sync { fn chat(&self, req: &ChatRequest) -> impl Future<Output = Result<ChatResponse, LlmError>> + Send; }`
- `pub struct GroqClient`; `GroqClient::new(api_key: SecretString) -> Result<Self, LlmError>`; `GroqClient::with_base_url(api_key, base_url: String)`
- `pub struct CachedClient<C>`; `CachedClient::new(inner: C, dir: PathBuf)`
- `pub struct RateLimited<C>`; per-model requests/min pacing + retry on 429/5xx honouring retry-after
- `pub struct MockClient`; `MockClient::new(f: impl Fn(&ChatRequest) -> ChatResponse + Send + Sync + 'static)`; `MockClient::farmer_demo()` returns plausible canned answers offline (letters for MCQ prompts, a dose sentence for pesticide questions)

## kisanroute (app)

- `executor.rs`: `pub struct Trace { pub question, pub estimate, pub plan, pub events: Vec<TraceEvent>, pub answer: String, pub gate: Option<GateOutcome>, pub total_inr: f64, pub total_ms: f64, pub escalated: bool, pub stop_reason: String }`; `pub async fn run<C: LlmClient>(ctx: &Ctx<C>, question: &str) -> anyhow::Result<Trace>`
- CLI: `kisanroute ask "<q>" [--offline] [--policy shipped|calibrated] [--audio f | --image f]`, `fit-calibrated`, `kcc-eval`, `smoke`, `prep`, `run-tiers --split dev|test [--offline]`, `eval`, `serve [--port 8080] [--offline | --ollama]` (HTTP: `GET /` dashboard, `POST /api/ask` `{question, input: text|image|voice, compare_baseline, policy: shipped|calibrated}` → `{routed, baseline, baseline_unsafe_dose_shown}` (503 if `calibrated` is unavailable), `POST /api/ask-audio?policy=` and `/api/ask-image?policy=` (raw body), `GET /api/capabilities`, `GET /api/presets`, `GET /api/benchmarks`, `GET /api/dose-evidence`, `POST /ask`, `GET /health`)
