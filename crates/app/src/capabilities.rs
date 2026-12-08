//! What this running instance can do: voice, photo and the live policies,
//! each with how it runs (`live`, `mock`, `off`) and why.
//!
//! Served as `GET /api/capabilities` and printed on start-up, so the
//! dashboard can show a clear indicator and nobody mistakes a mock or a
//! missing key for a live model.

use kisanroute_core::config::LivePolicy;
use kisanroute_llm::vision::Vision;
use kisanroute_llm::whisper::{SpeechToText, WHISPER_MODEL};
use serde::Serialize;

use crate::executor::Ctx;

/// One input or policy's status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    /// True if a request for it will be answered (not refused or sent to KCC).
    pub available: bool,
    /// `live` (real API), `mock` (offline, deterministic) or `off`.
    pub mode: &'static str,
    /// The model that serves it, if any.
    pub model: Option<String>,
    /// Why, in words.
    pub detail: String,
}

/// Everything the dashboard shows about this instance.
#[derive(Debug, Clone, Serialize)]
pub struct Capabilities {
    /// Voice notes (`POST /api/ask-audio`).
    pub voice: Status,
    /// Photos (`POST /api/ask-image`).
    pub image: Status,
    /// Policy used when a request names none.
    pub default_policy: LivePolicy,
    /// The routed pipeline (`shipped` policy).
    pub shipped: Status,
    /// The cross-family calibrated vote.
    pub calibrated: Status,
    /// Per-question ₹ cap checked before every model call (`[budget]`).
    pub budget_inr_per_question: f64,
    /// Daily ₹ cap for the whole server (`[budget]`).
    pub budget_inr_per_day: f64,
    /// What retrieval searches: the KCC corpus or the label table rows.
    pub corpus: String,
    /// Model that answers every route, when `routing.answer_tier` is set.
    pub answer_model: Option<String>,
    /// Model that verifies High-risk answers, when one is configured.
    pub verifier_model: Option<String>,
    /// What a verifier rejection does: `advisory`, `withhold` or `off`.
    pub verifier_mode: Option<String>,
    /// Whether Moderate and High-risk fetch KCC passages before answering.
    pub retrieval: Option<bool>,
    /// Crate version, e.g. `1.0.0`.
    pub version: &'static str,
    /// Git commit the image was built from (`GIT_SHA` build arg), or `dev`.
    pub commit: &'static str,
}

/// Crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Commit baked in at build time by the Dockerfile's `GIT_SHA`, else `dev`.
pub const COMMIT: &str = match option_env!("KISANROUTE_COMMIT") {
    Some(c) if !c.is_empty() => c,
    _ => "dev",
};

impl Capabilities {
    /// One line for the start-up log.
    pub fn summary(&self) -> String {
        format!(
            "voice: {} | photo: {} | policy: {} (calibrated: {})",
            self.voice.mode,
            self.image.mode,
            self.default_policy.as_str(),
            if self.calibrated.available {
                self.calibrated.mode
            } else {
                "unavailable"
            }
        )
    }
}

impl Ctx {
    /// The status of voice, photo and the policies for this instance.
    pub fn capabilities(&self) -> Capabilities {
        let mock = self.backend.describe().starts_with("offline mock");
        let voice = match &self.stt {
            Some(SpeechToText::Groq(_)) => Status {
                available: true,
                mode: "live",
                model: Some(WHISPER_MODEL.into()),
                detail: "Groq Whisper with GROQ_API_KEY (12 live notes, docs/MEDIA_EVAL.md)".into(),
            },
            Some(SpeechToText::Mock(_)) => Status {
                available: true,
                mode: "mock",
                model: Some("mock transcriber".into()),
                detail: "offline: a deterministic mock transcript, no network".into(),
            },
            None => Status {
                available: false,
                mode: "off",
                model: None,
                detail: if self.settings.media.voice {
                    "no GROQ_API_KEY (or --ollama): voice notes go to the Kisan Call Centre".into()
                } else {
                    "media.voice = false: voice notes go to the Kisan Call Centre".into()
                },
            },
        };
        let image = match &self.vision {
            Some(Vision::Live { model, .. }) => Status {
                available: true,
                mode: "live",
                model: Some(model.clone()),
                detail: "vision model with its key (12 live photos on Gemini 3.8 Flash, docs/MEDIA_EVAL.md)"
                    .into(),
            },
            Some(Vision::Mock { model, .. }) => Status {
                available: true,
                mode: "mock",
                model: Some(format!("mock ({model})")),
                detail: "offline: a deterministic mock description, no network".into(),
            },
            None => {
                let key = self
                    .settings
                    .vision
                    .as_ref()
                    .and_then(|v| v.api_key_env.clone())
                    .unwrap_or_else(|| "the vision key".into());
                Status {
                    available: false,
                    mode: "off",
                    model: None,
                    detail: if self.settings.media.image {
                        format!("no {key} (or --ollama): photos go to the Kisan Call Centre")
                    } else {
                        "media.image = false: photos go to the Kisan Call Centre".into()
                    },
                }
            }
        };
        let live_mode = if mock { "mock" } else { "live" };
        let model_of = |tier: &str| self.settings.tiers.get(tier).map(|t| t.model.clone());
        let routing = &self.settings.routing;
        let single = !routing.answer_tier.trim().is_empty();
        let answer_model = if single {
            model_of(&routing.answer_tier)
        } else {
            None
        };
        let verifier_model = if single {
            model_of(&routing.verifier)
        } else {
            None
        };
        let verifier_mode = single.then(|| {
            match self.settings.verifier_mode() {
                kisanroute_core::VerifierMode::Advisory => "advisory",
                kisanroute_core::VerifierMode::Withhold => "withhold",
                kisanroute_core::VerifierMode::Off => "off",
            }
            .to_string()
        });
        let retrieval = single.then_some(routing.retrieval);
        let shipped = Status {
            available: true,
            mode: live_mode,
            model: answer_model.clone(),
            detail: if single {
                format!(
                    "{} answers every route; the router picks retrieval, a {} verify on High risk ({} mode) and the compute budget; dose gate on every route",
                    answer_model.as_deref().unwrap_or("?"),
                    verifier_model.as_deref().unwrap_or("no"),
                    match self.settings.verifier_mode() {
                        kisanroute_core::VerifierMode::Advisory => "advisory",
                        kisanroute_core::VerifierMode::Withhold => "withhold",
                        kisanroute_core::VerifierMode::Off => "off",
                    }
                )
            } else {
                "routed ladder (escalation through the configured tiers, then KCC) with the dose gate"
                    .into()
            },
        };
        let calibrated = match &self.calibrated {
            Ok(l) => {
                let shared = tiers_sharing_model(&self.settings, &l.ds_model);
                let independence = if shared.is_empty() {
                    "second opinion is a model no tier uses".to_string()
                } else {
                    format!(
                        "NOT independent: the second opinion is the same model as {}",
                        shared.join(", ")
                    )
                };
                Status {
                    available: true,
                    mode: live_mode,
                    model: Some(l.ds_model.clone()),
                    detail: format!(
                        "T1 ‖ T3 vote, {} second opinion, cells fitted on {}; {independence}; {}",
                        l.ds_tier,
                        l.cells.fitted_on,
                        crate::executor::live_calibrated::COST_NOTE
                    ),
                }
            }
            Err(why) => Status {
                available: false,
                mode: "off",
                model: None,
                detail: format!("refused (fail closed): {why}"),
            },
        };
        Capabilities {
            voice,
            image,
            default_policy: self.settings.policy.default,
            shipped,
            calibrated,
            budget_inr_per_question: self.settings.budget.max_inr_per_question,
            budget_inr_per_day: self.settings.budget.max_inr_per_day,
            corpus: self.corpus.clone(),
            answer_model,
            verifier_model,
            verifier_mode,
            retrieval,
            version: VERSION,
            commit: COMMIT,
        }
    }
}

/// Ladder tiers that run `model`. A second opinion from one of them is not an
/// independent check of that tier's answer.
pub fn tiers_sharing_model(settings: &kisanroute_core::Settings, model: &str) -> Vec<String> {
    settings
        .tiers
        .iter()
        .filter(|(_, t)| t.model == model)
        .map(|(name, _)| name.clone())
        .collect()
}

#[cfg(test)]
#[path = "capabilities_tests.rs"]
mod tests;
