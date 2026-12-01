//! The request and response shapes every client shares.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// One chat message: who said it (`system`, `user`, `assistant`) and what.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Message {
    /// `system`, `user` or `assistant`.
    pub role: String,
    /// The text of the message.
    pub content: String,
}

impl Message {
    /// A `system` message: instructions the model should follow.
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".into(),
            content: content.into(),
        }
    }

    /// A `user` message: the question.
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: content.into(),
        }
    }

    /// An `assistant` message: an earlier model answer, e.g. for a verifier.
    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".into(),
            content: content.into(),
        }
    }
}

/// Everything that decides what a model answers.
///
/// The field order is part of the cache key (see [`ChatRequest::cache_key`]),
/// so reordering or renaming fields makes every cached answer a miss.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatRequest {
    /// Model id exactly as the provider expects it, e.g. `openai/gpt-oss-20b`.
    pub model: String,
    /// The conversation, oldest first.
    pub messages: Vec<Message>,
    /// Cap on output tokens, reasoning included. Sent to Groq as
    /// `max_completion_tokens`. Too low and a reasoning model may spend it all
    /// thinking and return no answer.
    pub max_tokens: u32,
    /// Sampling temperature. 0 for the main answer; above 0 for self-check samples.
    pub temperature: f32,
    /// `low`, `medium` or `high` for reasoning models; `None` to leave it out.
    pub reasoning_effort: Option<String>,
    /// Sampling seed. Give each self-check sample its own seed (e.g. base
    /// seed + sample number) so samples get different cache keys.
    pub seed: Option<u64>,
}

impl ChatRequest {
    /// A request with no seed and no reasoning effort set.
    pub fn new(
        model: impl Into<String>,
        messages: Vec<Message>,
        max_tokens: u32,
        temperature: f32,
    ) -> Self {
        Self {
            model: model.into(),
            messages,
            max_tokens,
            temperature,
            reasoning_effort: None,
            seed: None,
        }
    }

    /// The same request with `seed` set.
    #[must_use]
    pub fn with_seed(mut self, seed: u64) -> Self {
        self.seed = Some(seed);
        self
    }

    /// The same request with `reasoning_effort` set (`low`, `medium`, `high`).
    #[must_use]
    pub fn with_reasoning_effort(mut self, effort: impl Into<String>) -> Self {
        self.reasoning_effort = Some(effort.into());
        self
    }

    /// The content of the last `user` message, or `""` if there is none.
    pub fn last_user_text(&self) -> &str {
        self.messages
            .iter()
            .rev()
            .find(|m| m.role == "user")
            .map_or("", |m| m.content.as_str())
    }

    /// UTF-8 bytes of every message's role and content, summed.
    ///
    /// An upper bound on the prompt tokens the messages themselves can be
    /// billed: byte-level BPE tokenisers never use fewer than one byte per
    /// token. Used to price the worst case of a call before it is made.
    pub fn prompt_bytes(&self) -> u64 {
        self.messages
            .iter()
            .map(|m| (m.role.len() + m.content.len()) as u64)
            .sum()
    }

    /// A 64-character hex key that is the same for identical requests.
    ///
    /// ```text
    /// key = hex(sha256(JSON of the whole request))
    /// ```
    ///
    /// Why the whole request: the answer depends on model, every message,
    /// max tokens, temperature, reasoning effort and seed. Two requests that
    /// agree on all of these are the same question to the same model with the
    /// same dice, so the stored answer can be reused and a re-run costs ₹0.
    /// Change any one (a new prompt template, another self-check seed) and the
    /// key changes, so a stale answer is never reused.
    ///
    /// # Examples
    /// ```
    /// use kisanroute_llm::{ChatRequest, Message};
    /// let a = ChatRequest::new("m", vec![Message::user("hi")], 64, 0.0);
    /// let b = a.clone().with_seed(1);
    /// assert_eq!(a.cache_key(), a.clone().cache_key());
    /// assert_ne!(a.cache_key(), b.cache_key());
    /// assert_eq!(a.cache_key().len(), 64);
    /// ```
    pub fn cache_key(&self) -> String {
        // Serialising plain strings, numbers and options cannot fail; the
        // Debug fallback only exists so this function never panics.
        let bytes = serde_json::to_vec(self).unwrap_or_else(|_| format!("{self:?}").into_bytes());
        hex::encode(Sha256::digest(&bytes))
    }
}

/// A model's answer plus what it cost in tokens and time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatResponse {
    /// The visible answer. Empty if the provider sent `content: null`.
    pub content: String,
    /// Prompt tokens, as the provider counted them.
    pub tokens_in: u64,
    /// Output tokens as the provider counted them, **including hidden
    /// reasoning tokens** (billed as output).
    pub tokens_out: u64,
    /// Hidden reasoning tokens inside `tokens_out`, when the provider reports
    /// them; `None` when it does not (never estimated).
    #[serde(default)]
    pub tokens_reasoning: Option<u64>,
    /// Wall-clock milliseconds of the original call. A cache hit keeps the
    /// original figure so latency tables show what the route really takes.
    pub ms: f64,
    /// True if this answer came from the disk cache and cost nothing now.
    pub cached: bool,
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod tests;
