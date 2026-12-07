//! Speech to text for voice notes: Groq's hosted Whisper, plus an offline mock.
//!
//! A voice note becomes text here, and the text then takes the normal routed
//! path (estimator → plan → dose gate). This module only turns audio into
//! text and says what that cost; it never answers the farmer.
//!
//! One call is one `POST {base}/audio/transcriptions` with a
//! `multipart/form-data` body: `file` (the clip), `model`
//! (`whisper-large-v3-turbo`), `response_format=verbose_json` and
//! `temperature=0`. From the reply we read `text`, `language` and
//! `duration` (seconds). The body is built by hand so the crate needs no
//! extra HTTP features.
//!
//! # Cost
//! Groq bills Whisper by audio length: **$0.04 per hour** for
//! `whisper-large-v3-turbo` (Groq model page, read 3 Dec 2026). We bill at
//! least [`MIN_BILLED_SECS`] per clip, as Groq has done for short clips; this
//! can only over-state cost, never under-state it. A 10 s note costs
//! `10 / 3600 × 0.04 = $0.000111`, about ₹0.0103 at ₹92.35 per USD.
//!
//! # Failure modes
//! | Failure | What happens |
//! |---|---|
//! | empty clip, or larger than [`MAX_AUDIO_BYTES`] | [`ClipError`], no network call |
//! | unknown audio type | [`AudioFormat::from_mime`] gives `None`; the server answers 415 |
//! | non-2xx, timeout, network error | [`LlmError`]; the caller abstains to the Kisan Call Centre |
//! | reply without `duration` | [`LlmError::Decode`]: cost would be unknown, so we fail closed |
//! | empty transcript (silence, noise) | returned as is; the caller abstains |
//!
//! There is no retry here: a voice note that fails to transcribe goes to
//! KCC at once, which is the safe outcome and keeps the farmer's wait short.

use std::time::Instant;

use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;

use crate::error::LlmError;
use crate::groq::{
    CONNECT_TIMEOUT, GROQ_BASE_URL, REQUEST_TIMEOUT, decode_err, map_reqwest, ok_body,
};

/// The Groq speech model we call.
pub const WHISPER_MODEL: &str = "whisper-large-v3-turbo";
/// Groq's price for [`WHISPER_MODEL`], USD per hour of audio (read 3 Dec 2026).
pub const WHISPER_USD_PER_HOUR: f64 = 0.04;
/// Shortest length billed for one clip, in seconds (an upper bound on cost).
pub const MIN_BILLED_SECS: f64 = 10.0;
/// Largest clip we accept. Groq takes up to 100 MB; a farmer's voice note
/// is far smaller, and a low cap keeps one upload from holding the server.
pub const MAX_AUDIO_BYTES: usize = 10 * 1024 * 1024;

/// Audio container types Groq's transcription API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioFormat {
    /// FLAC.
    Flac,
    /// MP3 / MPEG audio.
    Mp3,
    /// M4A / MP4 audio.
    M4a,
    /// Ogg (usually Opus).
    Ogg,
    /// WAV.
    Wav,
    /// WebM (what browsers' `MediaRecorder` makes).
    Webm,
}

impl AudioFormat {
    /// The format for a `Content-Type` such as `audio/webm;codecs=opus`, or
    /// `None` if Groq would not accept it.
    ///
    /// # Examples
    /// ```
    /// use kisanroute_llm::whisper::AudioFormat;
    /// assert_eq!(AudioFormat::from_mime("audio/webm;codecs=opus"), Some(AudioFormat::Webm));
    /// assert_eq!(AudioFormat::from_mime("image/png"), None);
    /// ```
    pub fn from_mime(mime: &str) -> Option<Self> {
        let base = mime
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        match base.as_str() {
            "audio/flac" | "audio/x-flac" => Some(Self::Flac),
            "audio/mpeg" | "audio/mp3" | "audio/mpga" => Some(Self::Mp3),
            "audio/mp4" | "audio/m4a" | "audio/x-m4a" => Some(Self::M4a),
            "audio/ogg" | "audio/opus" => Some(Self::Ogg),
            "audio/wav" | "audio/x-wav" | "audio/wave" => Some(Self::Wav),
            "audio/webm" | "video/webm" => Some(Self::Webm),
            _ => None,
        }
    }

    /// The format for a file extension such as `wav` or `.WEBM`.
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.trim_start_matches('.').to_ascii_lowercase().as_str() {
            "flac" => Some(Self::Flac),
            "mp3" | "mpeg" | "mpga" => Some(Self::Mp3),
            "m4a" | "mp4" => Some(Self::M4a),
            "ogg" | "opus" => Some(Self::Ogg),
            "wav" => Some(Self::Wav),
            "webm" => Some(Self::Webm),
            _ => None,
        }
    }

    /// File extension sent to Groq, which reads the format from it.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Flac => "flac",
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Ogg => "ogg",
            Self::Wav => "wav",
            Self::Webm => "webm",
        }
    }

    /// The canonical MIME type.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Flac => "audio/flac",
            Self::Mp3 => "audio/mpeg",
            Self::M4a => "audio/mp4",
            Self::Ogg => "audio/ogg",
            Self::Wav => "audio/wav",
            Self::Webm => "audio/webm",
        }
    }
}

/// Why a clip was refused before any network call.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ClipError {
    /// No bytes.
    #[error("the voice note is empty")]
    Empty,
    /// More than [`MAX_AUDIO_BYTES`].
    #[error("the voice note is {0} bytes; the limit is {MAX_AUDIO_BYTES}")]
    TooLarge(usize),
}

/// One recorded voice note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioClip {
    bytes: Vec<u8>,
    format: AudioFormat,
}

impl AudioClip {
    /// A clip of `bytes` in `format`.
    ///
    /// # Errors
    /// [`ClipError::Empty`] or [`ClipError::TooLarge`].
    pub fn new(bytes: Vec<u8>, format: AudioFormat) -> Result<Self, ClipError> {
        if bytes.is_empty() {
            return Err(ClipError::Empty);
        }
        if bytes.len() > MAX_AUDIO_BYTES {
            return Err(ClipError::TooLarge(bytes.len()));
        }
        Ok(Self { bytes, format })
    }

    /// The raw audio.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The container type.
    pub fn format(&self) -> AudioFormat {
        self.format
    }
}

/// What a voice note said, and what hearing it took.
#[derive(Debug, Clone, PartialEq)]
pub struct Transcription {
    /// The words, trimmed. May be empty for silence or noise.
    pub text: String,
    /// Language Whisper detected (e.g. `hindi`), if it said.
    pub language: Option<String>,
    /// Audio length in seconds, as the provider measured it.
    pub duration_secs: f64,
    /// Wall-clock ms of the call.
    pub ms: f64,
    /// Model that transcribed it.
    pub model: String,
}

impl Transcription {
    /// Billed cost in USD: `max(duration, MIN_BILLED_SECS) / 3600 × $0.04`.
    ///
    /// # Examples
    /// ```
    /// use kisanroute_llm::whisper::whisper_cost_usd;
    /// // 3 s is billed as 10 s: 10 / 3600 × 0.04
    /// assert!((whisper_cost_usd(3.0) - 10.0 / 3600.0 * 0.04).abs() < 1e-12);
    /// ```
    pub fn cost_usd(&self) -> f64 {
        whisper_cost_usd(self.duration_secs)
    }
}

/// Billed USD for `secs` of audio. NaN or negative lengths are billed as the
/// minimum.
pub fn whisper_cost_usd(secs: f64) -> f64 {
    let billed = if secs.is_finite() {
        secs.max(MIN_BILLED_SECS)
    } else {
        MIN_BILLED_SECS
    };
    billed / 3600.0 * WHISPER_USD_PER_HOUR
}

/// A client for Groq's transcription API.
#[derive(Debug)]
pub struct WhisperClient {
    http: reqwest::Client,
    api_key: SecretString,
    base_url: String,
    model: String,
    prompt: Option<String>,
}

impl WhisperClient {
    /// A client for the real Groq API with [`WHISPER_MODEL`].
    ///
    /// # Errors
    /// [`LlmError::InvalidConfig`] if the HTTP client can't be built.
    pub fn new(api_key: SecretString) -> Result<Self, LlmError> {
        Self::with_base_url(api_key, GROQ_BASE_URL.to_string())
    }

    /// A client for any OpenAI-compatible transcription server, e.g. a test server.
    ///
    /// # Errors
    /// [`LlmError::InvalidConfig`] if `base_url` does not start with
    /// `http://` or `https://`, or the HTTP client can't be built.
    pub fn with_base_url(api_key: SecretString, base_url: String) -> Result<Self, LlmError> {
        let base_url = base_url.trim_end_matches('/').to_string();
        if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
            return Err(LlmError::InvalidConfig(format!(
                "base_url must start with http:// or https://, got {base_url:?}"
            )));
        }
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .user_agent(concat!("kisanroute/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| LlmError::InvalidConfig(format!("could not build HTTP client: {e}")))?;
        Ok(Self {
            http,
            api_key,
            base_url,
            model: WHISPER_MODEL.to_string(),
            prompt: None,
        })
    }

    /// Send `prompt` (a vocabulary list) with every request. `None` or an
    /// empty string sends nothing.
    #[must_use]
    pub fn with_prompt(mut self, prompt: Option<String>) -> Self {
        self.prompt = prompt.filter(|p| !p.trim().is_empty());
        self
    }

    /// The model this client asks for.
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Transcribe one clip.
    ///
    /// # Errors
    /// [`LlmError::Http`] for a non-2xx status, [`LlmError::Timeout`] /
    /// [`LlmError::Transport`] for network trouble, [`LlmError::Decode`] if
    /// the reply has no `text` or no `duration`.
    pub async fn transcribe(&self, clip: &AudioClip) -> Result<Transcription, LlmError> {
        let url = format!("{}/audio/transcriptions", self.base_url);
        let boundary = boundary_for(clip.bytes());
        let body = multipart_body(&boundary, &self.model, self.prompt.as_deref(), clip);
        let start = Instant::now();
        // bearer_auth marks the header as sensitive, so reqwest won't print it.
        let resp = self
            .http
            .post(&url)
            .bearer_auth(self.api_key.expose_secret())
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await
            .map_err(map_reqwest)?;
        let text = ok_body(resp).await?;
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        let parsed: WireTranscription =
            serde_json::from_str(&text).map_err(|e| decode_err(&e, &text))?;
        let duration_secs = parsed
            .duration
            .filter(|d| d.is_finite() && *d >= 0.0)
            .ok_or_else(|| {
                LlmError::Decode("transcription has no duration, so its cost is unknown".into())
            })?;
        tracing::debug!(model = %self.model, duration_secs, ms, "whisper transcription done");
        Ok(Transcription {
            text: parsed.text.trim().to_string(),
            language: parsed.language,
            duration_secs,
            ms,
            model: self.model.clone(),
        })
    }
}

/// A boundary string that does not occur in the audio.
fn boundary_for(bytes: &[u8]) -> String {
    let mut n: u64 = 0x6b69_7361_6e72_6f75; // "kisanrou"
    loop {
        let b = format!("----kisanroute{n:016x}");
        if !contains(bytes, b.as_bytes()) {
            return b;
        }
        n = n.wrapping_add(1);
    }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// The `multipart/form-data` body for one transcription request.
pub(crate) fn multipart_body(
    boundary: &str,
    model: &str,
    prompt: Option<&str>,
    clip: &AudioClip,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(clip.bytes().len() + 512);
    let mut field = |name: &str, value: &str| {
        out.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    };
    field("model", model);
    field("response_format", "verbose_json");
    field("temperature", "0");
    if let Some(p) = prompt {
        field("prompt", p);
    }
    let fmt = clip.format();
    out.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"note.{}\"\r\nContent-Type: {}\r\n\r\n",
            fmt.extension(),
            fmt.mime()
        )
        .as_bytes(),
    );
    out.extend_from_slice(clip.bytes());
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    out
}

#[derive(Deserialize)]
struct WireTranscription {
    text: String,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
}

/// The transcript the offline mock gives for a clip that is real audio
/// (not UTF-8 text): the dashboard's Hinglish dose question.
pub const MOCK_DEMO_TRANSCRIPT: &str =
    "Confidor kitna ml per litre dalna hai kapas me safed makhi ke liye?";

/// An offline stand-in for [`WhisperClient`]. No network; the trace still
/// prices it like Whisper so the demo shows what a live call would cost.
///
/// - A clip whose bytes are UTF-8 text is "heard" as that text, so tests and
///   scripts can send a voice note without recording one.
/// - Any other clip is heard as [`MOCK_DEMO_TRANSCRIPT`].
/// - [`MockTranscriber::failing`] fails every call, to test the fail-closed path.
#[derive(Debug, Clone, Default)]
pub struct MockTranscriber {
    fail: bool,
}

impl MockTranscriber {
    /// A mock that always succeeds.
    pub fn new() -> Self {
        Self { fail: false }
    }

    /// A mock whose every call fails with a timeout.
    pub fn failing() -> Self {
        Self { fail: true }
    }

    /// "Transcribe" `clip` as described on the type.
    ///
    /// # Errors
    /// [`LlmError::Timeout`] for a [`MockTranscriber::failing`] mock.
    pub fn transcribe(&self, clip: &AudioClip) -> Result<Transcription, LlmError> {
        if self.fail {
            return Err(LlmError::Timeout);
        }
        let text = std::str::from_utf8(clip.bytes())
            .map_or(MOCK_DEMO_TRANSCRIPT, str::trim)
            .to_string();
        // About 2.5 spoken words a second.
        let words = text.split_whitespace().count();
        #[expect(clippy::cast_precision_loss, reason = "word counts are small")]
        let duration_secs = words as f64 / 2.5;
        Ok(Transcription {
            text,
            language: None,
            duration_secs,
            ms: 0.0,
            model: WHISPER_MODEL.to_string(),
        })
    }
}

/// Speech to text as configured for a run: Groq Whisper or the offline mock.
#[derive(Debug)]
pub enum SpeechToText {
    /// Groq's hosted Whisper.
    Groq(WhisperClient),
    /// Offline mock.
    Mock(MockTranscriber),
}

impl SpeechToText {
    /// Transcribe `clip`.
    ///
    /// # Errors
    /// As [`WhisperClient::transcribe`] or [`MockTranscriber::transcribe`].
    pub async fn transcribe(&self, clip: &AudioClip) -> Result<Transcription, LlmError> {
        match self {
            Self::Groq(c) => c.transcribe(clip).await,
            Self::Mock(m) => m.transcribe(clip),
        }
    }

    /// `groq` or `mock`, for the trace.
    pub fn provider(&self) -> &'static str {
        match self {
            Self::Groq(_) => "groq",
            Self::Mock(_) => "mock",
        }
    }
}

#[cfg(test)]
#[path = "whisper_tests.rs"]
mod tests;
