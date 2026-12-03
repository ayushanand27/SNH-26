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
    /// The routed Groq ladder.
    pub shipped: Status,
    /// The cross-family calibrated vote.
    pub calibrated: Status,
}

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
                detail: "Groq Whisper with GROQ_API_KEY (not yet tested live from the cloud build)"
                    .into(),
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
                detail: "vision model with its key (not yet tested live from the cloud build)"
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
        let shipped = Status {
            available: true,
            mode: live_mode,
            model: None,
            detail: "routed ladder T1 → T3 → KCC with the dose gate".into(),
        };
        let calibrated = match &self.calibrated {
            Ok(l) => Status {
                available: true,
                mode: live_mode,
                model: Some(l.ds_model.clone()),
                detail: format!(
                    "T1 ‖ T3 vote, {} second opinion, cells fitted on {}; {}",
                    l.ds_tier,
                    l.cells.fitted_on,
                    crate::executor::live_calibrated::COST_NOTE
                ),
            },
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
        }
    }
}
