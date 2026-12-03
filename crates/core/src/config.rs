//! Load `config.toml` and API keys into one checked [`Settings`] value.
//!
//! Keys never live in `config.toml`. They come from the process environment
//! or from a `.env` file, and a real environment variable wins over the file.
//! Keys are held as [`SecretString`], so printing `Settings` with `{:?}`
//! shows `[REDACTED]` instead of the key.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use secrecy::SecretString;
use serde::Deserialize;

/// Keys the Rust program cannot run without.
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
    /// API provider: `"groq"`, or `"deepseek"` (needs `DEEPSEEK_API_KEY`).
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
}

/// The hard spending limit for one question.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    /// Rupees one question may be billed, over every model call it makes.
    /// See [`crate::budget`] for the check made before each call.
    pub max_inr_per_question: f64,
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
    /// Tiers that are *not* on the escalation ladder: independent second
    /// opinions (e.g. another model family) that `replay --extra NAME`
    /// records for offline scoring. Optional; empty if the table is absent.
    #[serde(default)]
    pub second_opinion: BTreeMap<String, Tier>,
    /// API keys, filled from the environment, never from `config.toml`.
    #[serde(skip)]
    pub keys: Keys,
}

impl Settings {
    /// Check values that parse fine but make no sense.
    ///
    /// # Errors
    /// Returns [`ConfigError::Invalid`] naming the first bad value.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if !(self.usd_to_inr.is_finite() && self.usd_to_inr > 0.0) {
            return Err(ConfigError::Invalid("usd_to_inr must be above 0".into()));
        }
        let limit = self.budget.max_inr_per_question;
        if !(limit.is_finite() && limit > 0.0) {
            return Err(ConfigError::Invalid(
                "budget.max_inr_per_question must be a number above 0".into(),
            ));
        }
        if self.tiers.is_empty() {
            return Err(ConfigError::Invalid("at least one tier is needed".into()));
        }
        for (name, t) in self.tiers.iter().chain(&self.second_opinion) {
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
        Ok(())
    }

    /// The tier that serves `model`, if any.
    pub fn tier_for_model(&self, model: &str) -> Option<&Tier> {
        self.tiers
            .values()
            .chain(self.second_opinion.values())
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
