//! Load `config.toml` and API keys into one checked [`Settings`] value.
//!
//! Keys never live in `config.toml`. They come from the process environment
//! or from a `.env` file, and a real environment variable wins over the file.
//! Keys are held as [`SecretString`], so printing `Settings` with `{:?}`
//! shows `[REDACTED]` instead of the key.
//!
//! The live build (`config.live.toml`, design D48) uses `VELONA_API_KEY` for
//! the answer model, the verifier and photos, and `GROQ_API_KEY` for voice
//! only. Keys are checked where a provider is built, not here, so a server can
//! start with only `VELONA_API_KEY` set. [`REQUIRED_KEYS`] belongs to the
//! frozen default `config.toml` and is enforced only when a caller asks for it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use secrecy::SecretString;
use serde::{Deserialize, Serialize};

/// Keys the frozen default `config.toml` (Groq and Gemini tiers) cannot run
/// without; the live config does not need them (see the module docs).
///
/// `HF_TOKEN` is not here: only the Python download script uses it.
pub const REQUIRED_KEYS: [&str; 2] = ["GROQ_API_KEY", "GEMINI_API_KEY"];

/// Every key the program will look for.
pub const ALL_KEYS: [&str; 5] = [
    "GROQ_API_KEY",
    "GEMINI_API_KEY",
    "DEEPSEEK_API_KEY",
    "HF_TOKEN",
    "SARVAM_API_KEY",
];

/// Why the settings could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The config file does not exist.
    #[error("Config file not found: {0}")]
    NotFound(PathBuf),
    /// The config or `.env` file exists but could not be read.
    #[error("Could not read {path}: {message}")]
    Read {
        /// The file we tried to read.
        path: PathBuf,
        /// What went wrong.
        message: String,
    },
    /// The file is not valid TOML, or a field is missing, misspelt or the wrong type.
    #[error("config.toml is invalid: {0}")]
    Parse(String),
    /// A value parsed but makes no sense, such as a price of zero.
    #[error("config.toml is invalid: {0}")]
    Invalid(String),
    /// One or more required API keys were not found.
    #[error("Missing keys in .env or environment: {}", .0.join(", "))]
    MissingKeys(Vec<String>),
}

/// One model tier: which model, what it costs, and its rate limits.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tier {
    /// API provider: `"groq"`, `"deepseek"` (needs `DEEPSEEK_API_KEY`), or
    /// `"openai"`: any OpenAI-compatible `/chat/completions` server (Mistral,
    /// Gemini's OpenAI endpoint, ...), which needs `base_url` and `api_key_env`.
    pub provider: String,
    /// Model id exactly as the provider's API expects it.
    pub model: String,
    /// USD per 1,000,000 input (prompt) tokens.
    pub price_in_per_1m_usd: f64,
    /// USD per 1,000,000 output tokens. Reasoning tokens are billed as output.
    pub price_out_per_1m_usd: f64,
    /// Free-tier requests per minute.
    pub requests_per_min: u32,
    /// Free-tier tokens per minute.
    pub tokens_per_min: u32,
    /// Free-tier requests per day.
    pub requests_per_day: u32,
    /// API root of an OpenAI-compatible gateway that serves this tier's model
    /// (e.g. `https://velona.in/v1`). Left out, the provider's own API is used.
    #[serde(default)]
    pub base_url: Option<String>,
    /// Name of the environment / `.env` variable holding this tier's key,
    /// e.g. `MISTRAL_API_KEY`. Needed for provider `openai`; the key itself
    /// never appears in `config.toml`.
    #[serde(default)]
    pub api_key_env: Option<String>,
    /// Also send `seed` and `reasoning_effort` to an OpenAI-compatible
    /// gateway, as the Groq client does. Off by default because some servers
    /// refuse unknown fields; turn it on when the gateway serves the same
    /// open-weight model a Groq tier uses (e.g. gpt-oss through Velona), so
    /// both hosts are asked for the same thing.
    #[serde(default)]
    pub send_openai_params: bool,
    /// Share of dev MCQs this tier's model answered correctly (0 to 1), as
    /// measured in `docs/EVIDENCE_SIGNAL.md`. Read only when
    /// `routing.answer_by_dev_accuracy` is on.
    #[serde(default)]
    pub dev_accuracy: Option<f64>,
    /// Number of dev rows behind `dev_accuracy`. A tier with fewer than
    /// `plan::MIN_DEV_ROWS_TO_RANK` rows is not ranked.
    #[serde(default)]
    pub dev_rows: u32,
}

/// Voice and photo input. Both default to **off**: a voice note or photo
/// then fails closed to the Kisan Call Centre with zero model calls, exactly
/// as before these switches existed.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Media {
    /// Transcribe voice notes with Groq Whisper (`whisper-large-v3-turbo`,
    /// uses `GROQ_API_KEY`; the offline mock when `--offline`).
    #[serde(default)]
    pub voice: bool,
    /// Read photos with the `[vision]` model (needs that table).
    #[serde(default)]
    pub image: bool,
    /// Sent to Whisper as its `prompt` field: a list of farm words that biases
    /// the transcript toward the right spelling (D49). Absent = no prompt.
    #[serde(default)]
    pub whisper_prompt: Option<String>,
}

/// Which live policy answers a text question.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LivePolicy {
    /// The routed ladder (T1 → T3 → KCC) with the dose gate: Groq only,
    /// fast, the default. `routed` is accepted as an alias.
    #[default]
    #[serde(alias = "routed")]
    Shipped,
    /// T1 ‖ T3 vote, a second model family when the vote is not trusted
    /// enough, or abstain, by cell probabilities fitted on dev_v2. Needs the
    /// `[second_opinion]` tier named in `[policy] second_opinion` and its key.
    Calibrated,
}

impl LivePolicy {
    /// `shipped` or `calibrated`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shipped => "shipped",
            Self::Calibrated => "calibrated",
        }
    }
}

impl std::str::FromStr for LivePolicy {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "shipped" | "routed" => Ok(Self::Shipped),
            "calibrated" => Ok(Self::Calibrated),
            other => Err(format!(
                "unknown policy {other:?}: use \"shipped\" or \"calibrated\""
            )),
        }
    }
}

/// `[policy]`: the live policy and what `calibrated` needs. Absent = shipped.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyCfg {
    /// Policy used when a request does not name one.
    #[serde(default)]
    pub default: LivePolicy,
    /// Fitted cell probabilities for `calibrated` (written by `fit-calibrated`).
    #[serde(default = "default_cells")]
    pub calibrated_cells: PathBuf,
    /// The `[second_opinion.NAME]` tier `calibrated` asks.
    #[serde(default = "default_second")]
    pub second_opinion: String,
}

fn default_cells() -> PathBuf {
    PathBuf::from("data/calibrated_cells_dev_v2.json")
}

fn default_second() -> String {
    "DS".into()
}

impl Default for PolicyCfg {
    fn default() -> Self {
        Self {
            default: LivePolicy::default(),
            calibrated_cells: default_cells(),
            second_opinion: default_second(),
        }
    }
}

/// How questions are routed. Every field has a default, so a config file
/// without a `[routing]` table routes exactly as before it existed.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Routing {
    /// Off (default): the 2-tier ladder sorted by price (T1 → T3), with the
    /// plans frozen replays were recorded with. On: the 3-tier ladder T1 → T2
    /// → T3 by name, Easy = T1 + self-check, Moderate = retrieve + T2 +
    /// self-check, HighRisk = retrieve + T3 + `verifier` + dose gate.
    /// Needs tiers T1, T2 and T3. See `crate::plan`.
    #[serde(default)]
    pub three_tier: bool,
    /// The HighRisk cross-family judge when `three_tier` or `answer_tier` is
    /// on: the name of a `[second_opinion.NAME]` table (or a ladder tier).
    /// Empty: the ladder's default verifier.
    #[serde(default)]
    pub verifier: String,
    /// One answering tier for every route (empty = off; the live product sets
    /// it, see DECISIONS D48). The router then picks checks, tools and compute,
    /// not models: Easy = Answer → DoseGate; Moderate = Retrieve → Answer →
    /// DoseGate; HighRisk = Retrieve → Answer → Verify(`verifier`) → DoseGate.
    #[serde(default)]
    pub answer_tier: String,
    /// Whether Moderate and HighRisk fetch KCC passages before answering when
    /// `answer_tier` is set (default true, as in every frozen run). Dev
    /// check, n = 90: answers with and without passages agree on every row
    /// (0 / 0 discordant), so the live product sets false (D50).
    #[serde(default = "default_true")]
    pub retrieval: bool,
    /// Whether a verifier or recheck rejection may withhold an answer
    /// (default true, as in every frozen run). With `false` a rejection
    /// triggers one re-answer and is logged; only the dose gate, the output
    /// guard and the budget can withhold. Set from the dev AUC rule (A1):
    /// a signal with dev AUC below 0.65 may not withhold.
    #[serde(default = "default_true")]
    pub verifier_withholds: bool,
    /// Live product only (default false, so no frozen run changes): when an
    /// Easy or Moderate answer ends with a withheld dose or a low check
    /// confidence, run once more on the next route up (Easy to Moderate,
    /// Moderate to High risk) within the same per-question budget.
    #[serde(default)]
    pub route_escalation: bool,
    /// RouteLite (off by default): keeps T1 → T3 escalation on Moderate but
    /// drops the HighRisk verify call, the post-escalation recheck and the
    /// confidence/evidence abstention. The dose gate and the output guard
    /// stay. A low-confidence answer gets a short note, not a refusal.
    /// Ignored when `three_tier` is on.
    #[serde(default)]
    pub lite: bool,
    /// RouteDirect (off by default; v5): each route makes ONE call on the tier
    /// that suits it. Easy answers on the cheapest tier; Moderate and HighRisk
    /// retrieve, answer on the second tier and pass the dose gate. No judge,
    /// verify, evidence check, escalation or recheck, so the cost of a question
    /// is one call. Uses RouteLite's output guard and low-confidence note.
    /// Ignored when `three_tier` is on.
    #[serde(default)]
    pub direct: bool,
    /// Label lookup (off by default; the live product turns it on): a question
    /// that names exactly one chemical and a crop is answered straight from the
    /// verified label table, with no model call, or refused at once if the
    /// chemical is banned. Experiments force this off. See `crate::label`.
    #[serde(default)]
    pub label_lookup: bool,
    /// Budget-aware graph fallback (off by default; the live product turns it
    /// on): when the route's template cannot fit the per-question cap, answer
    /// with the strongest tier that fits, dose gate kept, instead of running a
    /// graph the cap will cut short. At the live ₹4 cap nothing changes.
    /// Experiments leave it off. See `crate::graph`.
    #[serde(default)]
    pub graph_fallback: bool,
    /// Evidence escalates only (off by default; the live product turns it on):
    /// the evidence support score still triggers escalation on Moderate and is
    /// kept in the trace, but it no longer lowers the final confidence or
    /// causes an abstention. Abstention then comes only from a second model
    /// (verifier or recheck), the dose gate, the output guard or the budget.
    /// Reason: on dev, evidence support barely separates right from wrong
    /// answers (AUC 0.46 for T2, 0.64 to 0.67 for T1; see
    /// `docs/EVIDENCE_SIGNAL.md`). Frozen runs v1 to v5b used the old rule.
    #[serde(default)]
    pub evidence_escalates_only: bool,
    /// Answer HighRisk on the tier with the highest measured dev accuracy
    /// (off by default; the live product turns it on), not on the most
    /// expensive tier. The cheapest other tier verifies, and a rejected answer
    /// still escalates up the price ladder. Tiers with too few dev rows are not
    /// ranked; if none qualifies, the price rule applies. See DECISIONS D47.
    #[serde(default)]
    pub answer_by_dev_accuracy: bool,
    /// Confidence at or above which a check stops without escalating
    /// (default 0.8). The judge and recheck give 0 or 1, so for them any value
    /// in (0, 1] acts the same; it matters for the evidence score, where 0.8
    /// means support 0.32.
    #[serde(default = "default_confidence_threshold")]
    pub confidence_threshold: f64,
    /// Passages retrieved per question (default 5).
    #[serde(default = "default_retrieve_k")]
    pub retrieve_k: usize,
}

fn default_true() -> bool {
    true
}

fn default_confidence_threshold() -> f64 {
    0.8
}

fn default_retrieve_k() -> usize {
    crate::plan::RETRIEVE_K
}

impl Default for Routing {
    fn default() -> Self {
        Self {
            three_tier: false,
            verifier: String::new(),
            lite: false,
            direct: false,
            label_lookup: false,
            graph_fallback: false,
            evidence_escalates_only: false,
            answer_by_dev_accuracy: false,
            answer_tier: String::new(),
            verifier_withholds: true,
            route_escalation: false,
            retrieval: true,
            confidence_threshold: default_confidence_threshold(),
            retrieve_k: default_retrieve_k(),
        }
    }
}

/// Compute for one route's answer call.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RouteCompute {
    /// Output-token cap (reasoning included). At most
    /// [`crate::graph::PLAN_ANSWER_TOKENS`], so plan-time pricing stays an upper bound.
    pub max_tokens: u32,
    /// `low`, `medium` or `high`, sent where the provider supports it.
    pub reasoning_effort: String,
}

/// `[compute]`: per-route compute for the answer call. A route without an
/// entry uses the defaults every frozen run used (1,200 tokens, effort `low`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Compute {
    /// Easy route.
    #[serde(default)]
    pub easy: Option<RouteCompute>,
    /// Moderate route.
    #[serde(default)]
    pub moderate: Option<RouteCompute>,
    /// HighRisk route.
    #[serde(default)]
    pub high_risk: Option<RouteCompute>,
    /// Compute for the one re-answer a HighRisk verifier rejection triggers
    /// (with `answer_tier`). Absent: the HighRisk compute.
    #[serde(default)]
    pub retry: Option<RouteCompute>,
}

impl Compute {
    /// The configured compute for `route`, if any.
    pub fn for_route(&self, route: crate::estimator::Route) -> Option<&RouteCompute> {
        match route {
            crate::estimator::Route::Easy => self.easy.as_ref(),
            crate::estimator::Route::Moderate => self.moderate.as_ref(),
            crate::estimator::Route::HighRisk => self.high_risk.as_ref(),
        }
    }

    fn all(&self) -> impl Iterator<Item = (&'static str, &RouteCompute)> {
        [
            ("easy", self.easy.as_ref()),
            ("moderate", self.moderate.as_ref()),
            ("high_risk", self.high_risk.as_ref()),
            ("retry", self.retry.as_ref()),
        ]
        .into_iter()
        .filter_map(|(n, c)| c.map(|c| (n, c)))
    }
}

/// Estimator cutoffs, in points (100 points = score 1.00). Defaults are the
/// values every frozen run used.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EstimatorCfg {
    /// A score below this is Easy (default 30 = 0.30).
    #[serde(default = "default_easy_below")]
    pub easy_below_points: u32,
    /// A score at or above this is HighRisk (default 100 = 1.00).
    #[serde(default = "default_high_risk_at")]
    pub high_risk_at_points: u32,
    /// Fold Devanagari spelling variants and allow one edit on words of 5+
    /// letters before matching (D49). `false` everywhere except
    /// `config.live.toml`, so every frozen run routes as it did.
    #[serde(default)]
    pub fuzzy_devanagari: bool,
    /// D54: Latin-script dose cues and fuzzy pesticide names. `false`
    /// everywhere except `config.live.toml`.
    #[serde(default)]
    pub latin_dose_cues: bool,
}

fn default_easy_below() -> u32 {
    crate::estimator::EASY_BELOW_POINTS
}

fn default_high_risk_at() -> u32 {
    crate::estimator::HIGH_RISK_AT_POINTS
}

impl Default for EstimatorCfg {
    fn default() -> Self {
        Self {
            easy_below_points: default_easy_below(),
            high_risk_at_points: default_high_risk_at(),
            fuzzy_devanagari: false,
            latin_dose_cues: false,
        }
    }
}

impl EstimatorCfg {
    /// The cutoffs in the form the estimator takes.
    pub fn cutoffs(&self) -> crate::estimator::Cutoffs {
        crate::estimator::Cutoffs {
            easy_below_points: self.easy_below_points,
            high_risk_at_points: self.high_risk_at_points,
            fuzzy_devanagari: self.fuzzy_devanagari,
            latin_dose_cues: self.latin_dose_cues,
        }
    }
}

/// The hard spending limit for one question.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    /// Rupees one question may be billed, over every model call it makes.
    /// See [`crate::budget`] for the check made before each call.
    pub max_inr_per_question: f64,
    /// Rupees the whole service may bill in one UTC day, over every question.
    /// When the day's total reaches it, the ask endpoints answer 503
    /// "service limit reached" until the next UTC day.
    #[serde(default = "default_max_inr_per_day")]
    pub max_inr_per_day: f64,
}

fn default_max_inr_per_day() -> f64 {
    50.0
}

/// Where data, results and the cache live, relative to the repo root.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paths {
    /// Root of all data files.
    pub data_dir: PathBuf,
    /// Raw downloads from `scripts/download.py`. Not committed.
    pub raw_dir: PathBuf,
    /// Frozen dev/test splits. Committed.
    pub splits_dir: PathBuf,
    /// Metrics, tables and chart data.
    pub results_dir: PathBuf,
    /// Cached model responses, so a re-run costs nothing.
    pub cache_dir: PathBuf,
    /// One JSON line per model call.
    pub calls_log: PathBuf,
}

/// API keys. Each one is optional here; [`load`] checks the required ones.
#[derive(Debug, Default)]
pub struct Keys {
    /// Groq, for all three model tiers.
    pub groq: Option<SecretString>,
    /// Gemini, for query embeddings.
    pub gemini: Option<SecretString>,
    /// DeepSeek, for any tier whose provider is `deepseek` (optional).
    pub deepseek: Option<SecretString>,
    /// Hugging Face, used only by the Python download script.
    pub hf: Option<SecretString>,
    /// Sarvam, for Hindi speech-to-text (optional).
    pub sarvam: Option<SecretString>,
    /// Keys named by a tier's `api_key_env` (provider `openai`), by variable
    /// name. Only variables some tier names are read.
    pub by_env: BTreeMap<String, SecretString>,
}

/// HTTP server limits and proxy handling.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    /// Maximum sustained requests per minute from one client IP.
    #[serde(default = "default_rate_limit_per_minute")]
    pub rate_limit_per_minute: u32,
    /// Maximum token-bucket size for one client IP.
    #[serde(default = "default_rate_limit_burst")]
    pub rate_limit_burst: u32,
    /// Maximum sustained ask requests per minute from one client IP. Asks cost
    /// money, so this is far tighter than the general limit.
    #[serde(default = "default_ask_rate_limit_per_minute")]
    pub ask_rate_limit_per_minute: u32,
    /// Maximum token-bucket size of ask requests for one client IP.
    #[serde(default = "default_ask_rate_limit_burst")]
    pub ask_rate_limit_burst: u32,
    /// Trust the first `X-Forwarded-For` address instead of the socket peer.
    #[serde(default)]
    pub trust_proxy: bool,
    /// Deadline for `/api/*` requests.
    #[serde(default = "default_api_timeout_seconds")]
    pub api_timeout_seconds: u64,
}

fn default_rate_limit_per_minute() -> u32 {
    120
}

fn default_rate_limit_burst() -> u32 {
    60
}

fn default_ask_rate_limit_per_minute() -> u32 {
    12
}

fn default_ask_rate_limit_burst() -> u32 {
    8
}

fn default_api_timeout_seconds() -> u64 {
    60
}

impl Default for Server {
    fn default() -> Self {
        Self {
            rate_limit_per_minute: default_rate_limit_per_minute(),
            rate_limit_burst: default_rate_limit_burst(),
            ask_rate_limit_per_minute: default_ask_rate_limit_per_minute(),
            ask_rate_limit_burst: default_ask_rate_limit_burst(),
            trust_proxy: false,
            api_timeout_seconds: default_api_timeout_seconds(),
        }
    }
}

/// Whether answered questions are written to the tamper-evident JSONL log.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Audit {
    /// Persist successful answers. Defaults off unless enabled by config.
    #[serde(default)]
    pub enabled: bool,
    /// JSONL path, relative to the process working directory.
    #[serde(default = "default_audit_path")]
    pub path: PathBuf,
    /// Store the question in clear text in addition to its SHA-256 digest.
    #[serde(default)]
    pub store_question_text: bool,
}

fn default_audit_path() -> PathBuf {
    PathBuf::from("results/audit.jsonl")
}

impl Default for Audit {
    fn default() -> Self {
        Self {
            enabled: false,
            path: default_audit_path(),
            store_question_text: false,
        }
    }
}

/// Everything the program needs to run, checked once at start-up.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Seed for every random choice (splits, bootstrap), so runs repeat exactly.
    pub seed: u64,
    /// Rupees per US dollar, used to turn every cost into INR.
    pub usd_to_inr: f64,
    /// The day that rate was read, shown next to every INR figure.
    pub usd_to_inr_date: String,
    /// What the user sees when the dose gate blocks a dose.
    pub helpline_text: String,
    /// Model tiers by name (`T1`, `T2`, `T3`), sorted by name.
    pub tiers: BTreeMap<String, Tier>,
    /// File locations.
    pub paths: Paths,
    /// Per-question spending limit.
    pub budget: Budget,
    /// HTTP server limits. Absent = generous defaults.
    #[serde(default)]
    pub server: Server,
    /// Answer audit log. Absent = disabled.
    #[serde(default)]
    pub audit: Audit,
    /// Tiers that are *not* on the escalation ladder: independent second
    /// opinions (e.g. another model family) that `replay --extra NAME`
    /// records for offline scoring. Optional; empty if the table is absent.
    #[serde(default)]
    pub second_opinion: BTreeMap<String, Tier>,
    /// Voice and photo input switches; see [`Media`]. Absent = both off.
    #[serde(default)]
    pub media: Media,
    /// Ladder shape; see [`Routing`]. Absent = the 2-tier default.
    #[serde(default)]
    pub routing: Routing,
    /// `[estimator]` cutoffs.
    #[serde(default)]
    pub estimator: EstimatorCfg,
    /// `[verifier]` what a second-model rejection does; see [`VerifierCfg`].
    #[serde(default)]
    pub verifier: VerifierCfg,
    /// `[compute]` per-route answer compute.
    #[serde(default)]
    pub compute: Compute,
    /// Live policy choice; see [`PolicyCfg`]. Absent = `shipped`.
    #[serde(default)]
    pub policy: PolicyCfg,
    /// The vision model that reads a farmer's photo (provider `openai`).
    /// Absent: photos fail closed to the Kisan Call Centre.
    #[serde(default)]
    pub vision: Option<Tier>,
    /// API keys, filled from the environment, never from `config.toml`.
    #[serde(skip)]
    pub keys: Keys,
}

/// What a High-risk verifier rejection does (D50 / Part E).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerifierMode {
    /// The verdict is shown as a one-line caution; the answer is never
    /// withheld because of it and nothing is re-answered. The dose gate and
    /// the output guard still decide as before.
    Advisory,
    /// A rejection withholds the answer (hand-off to the KCC); the frozen
    /// router. One re-answer is tried first when `answer_tier` is set.
    Withhold,
    /// No verifier call is made.
    Off,
}

/// `[verifier]`: absent `mode` keeps the old switch, `routing.verifier_withholds`.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct VerifierCfg {
    /// `advisory`, `withhold` or `off`.
    #[serde(default)]
    pub mode: Option<VerifierMode>,
}

impl Settings {
    /// The verifier policy in force: `[verifier].mode`, else `withhold` (the
    /// frozen router, whose `routing.verifier_withholds` then says whether a
    /// rejection really withholds or only re-answers and logs, the A1 rule).
    pub fn verifier_mode(&self) -> VerifierMode {
        self.verifier.mode.unwrap_or(VerifierMode::Withhold)
    }

    /// Whether a rejection may withhold: `withhold` mode and the A1 switch.
    pub fn verifier_may_withhold(&self) -> bool {
        self.verifier_mode() == VerifierMode::Withhold && self.routing.verifier_withholds
    }

    /// Check values that parse fine but make no sense.
    ///
    /// # Errors
    /// Returns [`ConfigError::Invalid`] naming the first bad value.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let e = &self.estimator;
        if e.easy_below_points >= e.high_risk_at_points {
            return Err(ConfigError::Invalid(format!(
                "estimator.easy_below_points ({}) must be below high_risk_at_points ({})",
                e.easy_below_points, e.high_risk_at_points
            )));
        }
        let c = self.routing.confidence_threshold;
        if !(c.is_finite() && c > 0.0 && c <= 1.0) {
            return Err(ConfigError::Invalid(
                "routing.confidence_threshold must be in (0, 1]".into(),
            ));
        }
        for (route, c) in self.compute.all() {
            if c.max_tokens == 0 || c.max_tokens > crate::graph::PLAN_ANSWER_TOKENS {
                return Err(ConfigError::Invalid(format!(
                    "compute.{route}.max_tokens must be 1 to {}",
                    crate::graph::PLAN_ANSWER_TOKENS
                )));
            }
            if !matches!(c.reasoning_effort.as_str(), "low" | "medium" | "high") {
                return Err(ConfigError::Invalid(format!(
                    "compute.{route}.reasoning_effort must be low, medium or high"
                )));
            }
        }
        let answer = self.routing.answer_tier.trim();
        if !answer.is_empty() {
            if !self.tiers.contains_key(answer) {
                return Err(ConfigError::Invalid(format!(
                    "routing.answer_tier = \"{answer}\" is not a [tiers] entry"
                )));
            }
            let v = self.routing.verifier.trim();
            if v.is_empty() || self.any_tier(v).is_none() || v == answer {
                return Err(ConfigError::Invalid(
                    "routing.answer_tier needs routing.verifier: another configured tier".into(),
                ));
            }
            if self.compute.retry.is_some() && self.compute.retry == self.compute.high_risk {
                return Err(ConfigError::Invalid(
                    "compute.retry equals compute.high_risk: the re-answer would repeat the cached answer"
                        .into(),
                ));
            }
        }
        if !(1..=20).contains(&self.routing.retrieve_k) {
            return Err(ConfigError::Invalid(
                "routing.retrieve_k must be 1 to 20".into(),
            ));
        }
        if !(self.usd_to_inr.is_finite() && self.usd_to_inr > 0.0) {
            return Err(ConfigError::Invalid("usd_to_inr must be above 0".into()));
        }
        let limit = self.budget.max_inr_per_question;
        if !(limit.is_finite() && limit > 0.0) {
            return Err(ConfigError::Invalid(
                "budget.max_inr_per_question must be a number above 0".into(),
            ));
        }
        let day_limit = self.budget.max_inr_per_day;
        if !(day_limit.is_finite() && day_limit > 0.0) {
            return Err(ConfigError::Invalid(
                "budget.max_inr_per_day must be a number above 0".into(),
            ));
        }
        if self.tiers.is_empty() {
            return Err(ConfigError::Invalid("at least one tier is needed".into()));
        }
        if self.server.ask_rate_limit_per_minute == 0 || self.server.ask_rate_limit_burst == 0 {
            return Err(ConfigError::Invalid(
                "server ask rate limits must be above 0".into(),
            ));
        }
        if self.server.rate_limit_per_minute == 0 || self.server.rate_limit_burst == 0 {
            return Err(ConfigError::Invalid(
                "server rate limits must be above 0".into(),
            ));
        }
        if self.server.api_timeout_seconds == 0 {
            return Err(ConfigError::Invalid(
                "server.api_timeout_seconds must be above 0".into(),
            ));
        }
        let vision_name = "vision".to_string();
        let vision = self.vision.iter().map(|t| (&vision_name, t));
        for (name, t) in self.tiers.iter().chain(&self.second_opinion).chain(vision) {
            if t.provider.trim() == "openai" && (t.base_url.is_none() || t.api_key_env.is_none()) {
                return Err(ConfigError::Invalid(format!(
                    "tier {name}: provider openai needs base_url and api_key_env"
                )));
            }
            let priced = |x: f64| x.is_finite() && x > 0.0;
            if !(priced(t.price_in_per_1m_usd) && priced(t.price_out_per_1m_usd)) {
                return Err(ConfigError::Invalid(format!(
                    "tier {name}: prices must be above 0"
                )));
            }
            if t.requests_per_min == 0 || t.tokens_per_min == 0 || t.requests_per_day == 0 {
                return Err(ConfigError::Invalid(format!(
                    "tier {name}: limits must be above 0"
                )));
            }
            if let Some(url) = &t.base_url
                && !(url.starts_with("https://") || url.starts_with("http://"))
            {
                return Err(ConfigError::Invalid(format!(
                    "tier {name}: base_url must start with https:// or http://, got {url:?}"
                )));
            }
        }
        if self.media.image && self.vision.is_none() {
            return Err(ConfigError::Invalid(
                "media.image needs a [vision] table".into(),
            ));
        }
        if self.policy.default == LivePolicy::Calibrated
            && !self
                .second_opinion
                .contains_key(self.policy.second_opinion.trim())
        {
            return Err(ConfigError::Invalid(format!(
                "policy.default = \"calibrated\" needs [second_opinion.{}]",
                self.policy.second_opinion.trim()
            )));
        }
        if self.routing.three_tier {
            for need in ["T1", "T2", "T3"] {
                if !self.tiers.contains_key(need) {
                    return Err(ConfigError::Invalid(format!(
                        "routing.three_tier needs tier {need}"
                    )));
                }
            }
            let v = self.routing.verifier.trim();
            if !v.is_empty() && self.any_tier(v).is_none() {
                return Err(ConfigError::Invalid(format!(
                    "routing.verifier {v:?} is not a tier or second_opinion"
                )));
            }
        }
        Ok(())
    }

    /// The tier that serves `model`, if any.
    pub fn tier_for_model(&self, model: &str) -> Option<&Tier> {
        self.tiers
            .values()
            .chain(self.second_opinion.values())
            .chain(self.vision.iter())
            .find(|t| t.model == model)
    }

    /// A ladder tier or a second-opinion tier by name.
    pub fn any_tier(&self, name: &str) -> Option<&Tier> {
        self.tiers
            .get(name)
            .or_else(|| self.second_opinion.get(name))
    }
}

/// Read settings and keys, and fail with one clear message.
///
/// `env` looks up a variable by name. Pass [`process_env`] in real use, and a
/// closure over a test map in tests, so tests never touch the real environment.
///
/// # Errors
/// - [`ConfigError::NotFound`] if `config_path` does not exist.
/// - [`ConfigError::Read`] or [`ConfigError::Parse`] if a file can't be read or parsed.
/// - [`ConfigError::Invalid`] if a value fails [`Settings::validate`].
/// - [`ConfigError::MissingKeys`] if `require_keys` is true and a key in
///   [`REQUIRED_KEYS`] is in neither the environment nor `.env`.
pub fn load(
    config_path: &Path,
    env_path: &Path,
    env: &dyn Fn(&str) -> Option<String>,
    require_keys: bool,
) -> Result<Settings, ConfigError> {
    if !config_path.exists() {
        return Err(ConfigError::NotFound(config_path.to_path_buf()));
    }
    let text = std::fs::read_to_string(config_path).map_err(|e| ConfigError::Read {
        path: config_path.to_path_buf(),
        message: e.to_string(),
    })?;
    let mut settings: Settings =
        toml::from_str(&text).map_err(|e| ConfigError::Parse(e.to_string()))?;
    settings.validate()?;

    let file_vals = read_env_file(env_path)?;
    let find = |name: &str| -> Option<String> {
        env(name)
            .filter(|v| !v.is_empty())
            .or_else(|| file_vals.get(name).filter(|v| !v.is_empty()).cloned())
    };

    if require_keys {
        let missing: Vec<String> = REQUIRED_KEYS
            .iter()
            .filter(|k| find(k).is_none())
            .map(|k| (*k).to_string())
            .collect();
        if !missing.is_empty() {
            return Err(ConfigError::MissingKeys(missing));
        }
    }

    let secret = |name: &str| find(name).map(SecretString::from);
    settings.keys = Keys {
        groq: secret("GROQ_API_KEY"),
        gemini: secret("GEMINI_API_KEY"),
        deepseek: secret("DEEPSEEK_API_KEY"),
        hf: secret("HF_TOKEN"),
        sarvam: secret("SARVAM_API_KEY"),
        by_env: settings
            .tiers
            .values()
            .chain(settings.second_opinion.values())
            .chain(settings.vision.iter())
            .filter_map(|t| t.api_key_env.as_deref())
            .filter_map(|name| secret(name).map(|k| (name.to_string(), k)))
            .collect(),
    };
    Ok(settings)
}

/// Look a variable up in the real process environment.
pub fn process_env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// Read `KEY=VALUE` lines from a `.env` file. A missing file means no values.
fn read_env_file(path: &Path) -> Result<BTreeMap<String, String>, ConfigError> {
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let read_err = |e: dotenvy::Error| ConfigError::Read {
        path: path.to_path_buf(),
        message: e.to_string(),
    };
    let mut out = BTreeMap::new();
    for item in dotenvy::from_path_iter(path).map_err(read_err)? {
        let (k, v) = item.map_err(read_err)?;
        out.insert(k, v);
    }
    Ok(out)
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
