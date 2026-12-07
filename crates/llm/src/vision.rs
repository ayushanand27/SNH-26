//! Photo input: a vision model reads the farmer's photo into words, and the
//! words then take the normal routed path (estimator → plan → dose gate).
//!
//! The model is told to report only what it can see (crop, symptoms, pest,
//! any pesticide label's product name, active ingredient and concentration)
//! as one short question, and to answer exactly [`UNREADABLE`] when it can't
//! tell. It is never asked for advice or a dose: the routed models answer,
//! and the dose gate checks any dose.
//!
//! The live model is any OpenAI-compatible vision endpoint
//! ([`OpenAiCompatClient::describe_image`]), e.g. Gemini's. Offline,
//! [`MockDescriber`] stands in.

use crate::compat::OpenAiCompatClient;
use crate::error::LlmError;
use crate::types::ChatResponse;

/// Largest photo we accept. A phone photo resized for upload is well below.
pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
/// Output-token cap for one description.
pub const DESCRIBE_MAX_TOKENS: u32 = 300;
/// What the model must answer when it cannot read the photo.
pub const UNREADABLE: &str = "UNREADABLE";

/// System prompt for the vision call (D49, one change on the 7 Dec 2026 run:
/// name the crop first, say "looks healthy" instead of guessing a disease,
/// describe only what is visible). The text the first 12 photos were run
/// with is kept as [`DESCRIBE_INSTRUCTION_V1`].
pub const DESCRIBE_INSTRUCTION: &str = "You read photos sent by Indian farmers. First name the \
crop if you can identify it; if you cannot, say \"crop not identifiable\". Then report only \
what is visible: the symptoms (spots, curling, yellowing, holes...), any insect or pest, and, \
if a pesticide bottle or label is shown, its product name, active ingredient and concentration \
exactly as printed. If the leaf shows no clear disease or pest damage, say it looks healthy \
and do not guess a disease. Do not name a disease or pest you cannot see. Write it as one \
short question a farmer would ask, in English, at most 60 words, for example: 'My cotton \
leaves have whiteflies; label says Imidacloprid 17.8% SL. How much should I spray?'. Never \
give advice or a dose. If you cannot tell what the photo shows, answer exactly UNREADABLE.";

/// The vision prompt used for `results/media_eval/velona_photo_*.json`,
/// before D49. Kept so the "before" column can be reproduced.
pub const DESCRIBE_INSTRUCTION_V1: &str = "You read photos sent by Indian farmers. Report only \
what is visible: the crop, the symptoms (spots, curling, yellowing, holes...), any insect or \
pest, and, if a pesticide bottle or label is shown, its product name, active ingredient and \
concentration exactly as printed. Write it as one short question a farmer would ask, in \
English, at most 60 words, for example: 'My cotton leaves have whiteflies; label says \
Imidacloprid 17.8% SL. How much should I spray?'. Never give advice or a dose. If you \
cannot tell what the photo shows, answer exactly UNREADABLE.";

/// Image types we send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    /// JPEG.
    Jpeg,
    /// PNG.
    Png,
    /// WebP.
    Webp,
}

impl ImageFormat {
    /// The format for a `Content-Type` such as `image/jpeg`, or `None`.
    ///
    /// # Examples
    /// ```
    /// use kisanroute_llm::vision::ImageFormat;
    /// assert_eq!(ImageFormat::from_mime("image/jpeg"), Some(ImageFormat::Jpeg));
    /// assert_eq!(ImageFormat::from_mime("audio/wav"), None);
    /// ```
    pub fn from_mime(mime: &str) -> Option<Self> {
        let base = mime
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        match base.as_str() {
            "image/jpeg" | "image/jpg" => Some(Self::Jpeg),
            "image/png" => Some(Self::Png),
            "image/webp" => Some(Self::Webp),
            _ => None,
        }
    }

    /// The format for a file extension such as `jpg` or `.PNG`.
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.trim_start_matches('.').to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "png" => Some(Self::Png),
            "webp" => Some(Self::Webp),
            _ => None,
        }
    }

    /// The MIME type.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
        }
    }
}

/// Why a photo was refused before any network call.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ImageError {
    /// No bytes.
    #[error("the photo is empty")]
    Empty,
    /// More than [`MAX_IMAGE_BYTES`].
    #[error("the photo is {0} bytes; the limit is {MAX_IMAGE_BYTES}")]
    TooLarge(usize),
}

/// One photo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageClip {
    bytes: Vec<u8>,
    format: ImageFormat,
}

impl ImageClip {
    /// A photo of `bytes` in `format`.
    ///
    /// # Errors
    /// [`ImageError::Empty`] or [`ImageError::TooLarge`].
    pub fn new(bytes: Vec<u8>, format: ImageFormat) -> Result<Self, ImageError> {
        if bytes.is_empty() {
            return Err(ImageError::Empty);
        }
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(ImageError::TooLarge(bytes.len()));
        }
        Ok(Self { bytes, format })
    }

    /// The raw image.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The image type.
    pub fn format(&self) -> ImageFormat {
        self.format
    }
}

/// The text the offline mock reads from any photo that is not UTF-8 text.
pub const MOCK_PHOTO_TEXT: &str =
    "My tomato leaves are curling and turning yellow. What disease is it and how to manage?";

/// An offline stand-in for the vision model.
///
/// A photo whose bytes are UTF-8 text is "read" as that text (so tests can
/// script it, including [`UNREADABLE`]); any other photo reads as
/// [`MOCK_PHOTO_TEXT`]. [`MockDescriber::failing`] fails every call.
#[derive(Debug, Clone, Default)]
pub struct MockDescriber {
    fail: bool,
}

impl MockDescriber {
    /// A mock that always succeeds.
    pub fn new() -> Self {
        Self { fail: false }
    }

    /// A mock whose every call fails with a timeout.
    pub fn failing() -> Self {
        Self { fail: true }
    }

    /// "Read" `image` as described on the type. Token counts are rough
    /// (a 258-token image plus the prompt in, ~25 out) so the trace can price it.
    ///
    /// # Errors
    /// [`LlmError::Timeout`] for a [`MockDescriber::failing`] mock.
    pub fn describe(&self, image: &ImageClip) -> Result<ChatResponse, LlmError> {
        if self.fail {
            return Err(LlmError::Timeout);
        }
        let content = std::str::from_utf8(image.bytes())
            .map_or(MOCK_PHOTO_TEXT, str::trim)
            .to_string();
        Ok(ChatResponse {
            content,
            tokens_in: 400,
            tokens_out: 25,
            ms: 0.0,
            tokens_reasoning: None,
            cached: false,
        })
    }
}

/// The vision model as configured for a run.
#[derive(Debug)]
pub enum Vision {
    /// An OpenAI-compatible vision endpoint and the model id to ask.
    Live {
        /// The client.
        client: OpenAiCompatClient,
        /// Model id, e.g. a Gemini Flash Lite id from `config.toml`.
        model: String,
    },
    /// Offline mock, priced as `model`.
    Mock {
        /// The mock.
        mock: MockDescriber,
        /// Model id the trace prices it as.
        model: String,
    },
}

impl Vision {
    /// The model id that reads photos.
    pub fn model(&self) -> &str {
        match self {
            Self::Live { model, .. } | Self::Mock { model, .. } => model,
        }
    }

    /// Read `image` into words.
    ///
    /// # Errors
    /// As [`OpenAiCompatClient::describe_image`] or [`MockDescriber::describe`].
    pub async fn describe(&self, image: &ImageClip) -> Result<ChatResponse, LlmError> {
        match self {
            Self::Live { client, model } => {
                client
                    .describe_image(model, DESCRIBE_INSTRUCTION, image, DESCRIBE_MAX_TOKENS)
                    .await
            }
            Self::Mock { mock, .. } => mock.describe(image),
        }
    }
}

/// True if a description says the photo could not be read (or is empty).
pub fn is_unreadable(text: &str) -> bool {
    let t = text.trim();
    t.is_empty() || t.to_ascii_uppercase().contains(UNREADABLE)
}
