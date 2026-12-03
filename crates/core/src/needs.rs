//! What a question needs from the system, read from its input kind and plan.
//!
//! The NeuroRoute brief asks the router to decide, per input, whether it
//! needs vision or audio, retrieval, an external tool, a verifier, how much
//! money it may spend and when to stop. [`Needs`] states those decisions in
//! one place so the trace, the CLI and the web page can show them.
//!
//! | field | set when |
//! |---|---|
//! | `vision` | the input is a photo |
//! | `audio` | the input is a voice note |
//! | `retrieval` | the plan has a `Retrieve` node |
//! | `tool` | the plan has a `DoseGate` node (the label-table lookup) |
//! | `verify` | the plan has a `Verify` node |
//! | `budget_inr` | the hard per-question limit from `config.toml` |
//! | `max_steps` | nodes in the plan (escalation adds at most one more model call) |
//!
//! KisanRoute has no vision model configured, so a photo fails closed:
//! [`Needs::unsupported`] gives the reason, the executor makes **zero** model
//! calls and the farmer is sent to the Kisan Call Centre. A voice note is
//! answered only when its audio comes with it (`/api/ask-audio` or
//! `ask --audio`): it is transcribed by Whisper, then routed like text. A
//! `voice` input with no audio attached fails closed the same way as a photo.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::plan::{NodeKind, Plan};

/// How the question arrived.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    /// Typed text.
    #[default]
    Text,
    /// A photo (of a leaf, pest, label...).
    Image,
    /// A recorded voice note.
    Voice,
}

impl InputKind {
    /// `text`, `image` or `voice`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
            Self::Voice => "voice",
        }
    }
}

impl FromStr for InputKind {
    type Err = String;

    /// Case-insensitive `text`, `image` or `voice`.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "text" => Ok(Self::Text),
            "image" => Ok(Self::Image),
            "voice" => Ok(Self::Voice),
            other => Err(format!(
                "unknown input kind {other:?}: use text, image or voice"
            )),
        }
    }
}

/// What one question needs. See the module docs for each field.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Needs {
    /// A vision model (photo input).
    pub vision: bool,
    /// A speech model (voice input).
    pub audio: bool,
    /// Passages from the KCC corpus.
    pub retrieval: bool,
    /// The dose-gate label-table tool.
    pub tool: bool,
    /// A second model to verify the answer.
    pub verify: bool,
    /// Hard rupee limit for the question.
    pub budget_inr: f64,
    /// Nodes in the plan.
    pub max_steps: u32,
}

impl Needs {
    /// Needs of `plan` for an input of `kind`, held to `budget_inr`.
    pub fn for_plan(kind: InputKind, plan: &Plan, budget_inr: f64) -> Self {
        let has = |f: fn(&NodeKind) -> bool| plan.nodes.iter().any(|n| f(&n.kind));
        Needs {
            vision: kind == InputKind::Image,
            audio: kind == InputKind::Voice,
            retrieval: has(|k| matches!(k, NodeKind::Retrieve { .. })),
            tool: has(|k| matches!(k, NodeKind::DoseGate)),
            verify: has(|k| matches!(k, NodeKind::Verify { .. })),
            budget_inr,
            max_steps: u32::try_from(plan.nodes.len()).unwrap_or(u32::MAX),
        }
    }

    /// Why this input cannot be handled, or `None` if it can.
    pub fn unsupported(&self) -> Option<&'static str> {
        if self.vision {
            Some("photo input needs a vision model, and none is configured")
        } else if self.audio {
            Some(
                "voice input needs the recording itself for speech-to-text; send it to /api/ask-audio",
            )
        } else {
            None
        }
    }
}

#[cfg(test)]
#[path = "needs_tests.rs"]
mod tests;
