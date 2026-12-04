//! A fake model client for tests and offline demos.
//!
//! [`MockClient::new`] answers with any closure you give it.
//! [`MockClient::farmer_demo`] gives canned, repeatable farmer-style answers
//! so the whole router can be demoed with no key and no network.
//!
//! **No accuracy figure may come from the demo mock.** Its MCQ letters are
//! hashes, not knowledge. It exists to exercise routing, escalation, the dose
//! gate and the UI; every reported number comes from real Groq runs.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use crate::client::LlmClient;
use crate::error::LlmError;
use crate::types::{ChatRequest, ChatResponse};
use crate::util::{stable_hash, unit_interval};

type MockFn = dyn Fn(&ChatRequest) -> Result<ChatResponse, LlmError> + Send + Sync;

/// A client whose answers come from a closure.
///
/// Cheap to clone: the closure is shared behind an `Arc`.
#[derive(Clone)]
pub struct MockClient {
    f: Arc<MockFn>,
    sleep: bool,
}

impl fmt::Debug for MockClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MockClient")
            .field("sleep", &self.sleep)
            .finish_non_exhaustive()
    }
}

impl MockClient {
    /// A mock that always succeeds with whatever `f` returns.
    pub fn new(f: impl Fn(&ChatRequest) -> ChatResponse + Send + Sync + 'static) -> Self {
        Self::from_fn(move |req| Ok(f(req)))
    }

    /// A mock that may also fail, for testing retries and error paths.
    pub fn from_fn(
        f: impl Fn(&ChatRequest) -> Result<ChatResponse, LlmError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            f: Arc::new(f),
            sleep: false,
        }
    }

    /// The same mock, but each call really sleeps for its reported `ms`, so
    /// a live demo feels like the real thing. Off by default so tests are fast.
    #[must_use]
    pub fn with_sleep(mut self, sleep: bool) -> Self {
        self.sleep = sleep;
        self
    }

    /// Canned farmer answers that need no key or network.
    ///
    /// - **MCQ prompts** (text has `Options`, or both `A)` and `B)`): answers
    ///   `Answer: X`. Large models (`120b`, `qwen`, `gemini`) always give the
    ///   question's "consensus" letter, a hash of the question. The small
    ///   model (`20b`) gives that letter with probability 0.6 and otherwise a
    ///   hash of model + question + seed, so self-check samples with
    ///   different seeds sometimes disagree and escalation can trigger.
    /// - **Pesticide or dose questions**: the small model says
    ///   "Spray imidacloprid 17.8 SL @ 0.5 ml per litre of water." (per-litre,
    ///   the kind of dose the dose gate must check); larger models say
    ///   "Use imidacloprid 17.8% SL at 100-125 ml per hectare in 500 litres of water."
    /// - **Dashboard dose scenarios** (checked first, matched on words no
    ///   other canned path uses, so the dose gate can be shown on real
    ///   claims offline): a question naming `monocrotophos` and `brinjal`
    ///   gets a monocrotophos spray on brinjal (a banned use); one naming
    ///   `jassid` and `cotton` gets imidacloprid 17.8% SL on cotton for
    ///   jassids, at 0.5 ml per litre (250 ml/ha at 500 L/ha, above the
    ///   label maximum) when the question asks "per litre", else at
    ///   100-125 ml per hectare (inside the label range). Every model gives
    ///   the same scenario answer, and a verifier prompt (`A) yes B) no`)
    ///   about one is always accepted (`A`), so the dose gate, not the
    ///   mock's hash, decides what the farmer sees.
    /// - **Anything else**: a short generic agronomy answer.
    ///
    /// Tokens: about 4 tokens per 3 words, `ceil(words × 4 / 3)`.
    /// Latency: 20b ≈ 300 ms, qwen/gemini ≈ 700 ms, 120b ≈ 900 ms, others ≈ 500 ms,
    /// each ±10% from a hash of the question. No real sleep unless
    /// [`MockClient::with_sleep`] is on.
    pub fn farmer_demo() -> Self {
        Self::new(farmer_demo_answer)
    }
}

impl LlmClient for MockClient {
    /// Run the closure, sleeping for its `ms` first if sleep is on.
    ///
    /// # Errors
    /// Whatever the closure returns. [`MockClient::new`] and
    /// [`MockClient::farmer_demo`] never fail.
    async fn chat(&self, req: &ChatRequest) -> Result<ChatResponse, LlmError> {
        let resp = (self.f)(req)?;
        if self.sleep
            && let Ok(d) = Duration::try_from_secs_f64(resp.ms / 1000.0)
        {
            tokio::time::sleep(d).await;
        }
        Ok(resp)
    }
}

/// What kind of model a name looks like, for the demo.
struct Profile {
    small: bool,
    base_ms: f64,
}

fn profile(model: &str) -> Profile {
    let m = model.to_lowercase();
    // Check "120b" before "20b": "120b" contains "20b".
    if m.contains("120b") {
        Profile {
            small: false,
            base_ms: 900.0,
        }
    } else if m.contains("qwen") || m.contains("gemini") {
        Profile {
            small: false,
            base_ms: 700.0,
        }
    } else if m.contains("20b") {
        Profile {
            small: true,
            base_ms: 300.0,
        }
    } else {
        Profile {
            small: false,
            base_ms: 500.0,
        }
    }
}

const LETTERS: [char; 4] = ['A', 'B', 'C', 'D'];

/// Share of small-model MCQ answers that match the consensus letter.
const SMALL_AGREES: f64 = 0.6;

const DOSE_WORDS: [&str; 18] = [
    "dose",
    "dosage",
    "spray",
    "pesticide",
    "insecticide",
    "fungicide",
    "herbicide",
    "weedicide",
    "how much",
    "per litre",
    "per acre",
    "imidacloprid",
    "chlorpyrifos",
    "कीटनाशक",
    "दवा",
    "छिड़काव",
    "मात्रा",
    "स्प्रे",
];

const SMALL_DOSE: &str = "Spray imidacloprid 17.8 SL @ 0.5 ml per litre of water.";
const LARGE_DOSE: &str =
    "Use imidacloprid 17.8% SL at 100-125 ml per hectare in 500 litres of water.";
const GENERIC: &str = "Apply fertiliser as per your soil health card, keep the field \
well drained, and remove badly affected plants early. For a pest you can't identify, \
contact your nearest Krishi Vigyan Kendra.";

/// The scripted dose answer for a dashboard scenario question, if any.
fn scenario_dose(question: &str) -> Option<&'static str> {
    let question = question
        .rsplit_once("Farmer's question: ")
        .map_or(question, |(_, question)| question);
    let q = question.to_lowercase();
    if q.contains("monocrotophos") && q.contains("brinjal") {
        return Some(
            "Spray monocrotophos 36% SL at 1.5 ml per litre of water on brinjal for shoot and fruit borer.",
        );
    }
    if q.contains("jassid") && q.contains("cotton") {
        return Some(if q.contains("per litre") {
            "Spray imidacloprid 17.8% SL at 0.5 ml per litre of water on cotton for jassids."
        } else {
            "Use imidacloprid 17.8% SL at 100-125 ml per hectare in 500 litres of water on cotton for jassids."
        });
    }
    None
}

fn is_mcq(text: &str) -> bool {
    text.contains("Options") || (text.contains("A)") && text.contains("B)"))
}

fn mentions_dose(text: &str) -> bool {
    let lower = text.to_lowercase();
    DOSE_WORDS.iter().any(|w| lower.contains(w))
}

/// `ceil(words × 4 / 3)`: about 4 tokens per 3 English words.
fn approx_tokens(text: &str) -> u64 {
    let words = text.split_whitespace().count() as u64;
    (words * 4).div_ceil(3)
}

fn letter_at(h: u64) -> char {
    LETTERS
        .get((h % LETTERS.len() as u64) as usize)
        .copied()
        .unwrap_or('A')
}

fn mcq_letter(req: &ChatRequest, question: &str, small: bool) -> char {
    let consensus = letter_at(stable_hash(&["mcq", question]));
    if !small {
        return consensus;
    }
    let seed = req.seed.map(|s| s.to_string()).unwrap_or_default();
    let draw = unit_interval(stable_hash(&["agree", &req.model, question, &seed]));
    if draw < SMALL_AGREES {
        consensus
    } else {
        letter_at(stable_hash(&["alt", &req.model, question, &seed]))
    }
}

fn farmer_demo_answer(req: &ChatRequest) -> ChatResponse {
    let p = profile(&req.model);
    let question = req.last_user_text();
    let content = if is_mcq(question) && scenario_dose(question).is_some() {
        "Answer: A".to_string()
    } else if is_mcq(question) {
        format!("Answer: {}", mcq_letter(req, question, p.small))
    } else if let Some(a) = scenario_dose(question) {
        a.to_string()
    } else if mentions_dose(question) {
        if p.small { SMALL_DOSE } else { LARGE_DOSE }.to_string()
    } else {
        GENERIC.to_string()
    };
    let prompt: String = req
        .messages
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let jitter = 0.9 + 0.2 * unit_interval(stable_hash(&["ms", &req.model, question]));
    ChatResponse {
        tokens_in: approx_tokens(&prompt),
        tokens_out: approx_tokens(&content),
        content,
        ms: p.base_ms * jitter,
        tokens_reasoning: None,
        cached: false,
    }
}

#[cfg(test)]
#[path = "mock_tests.rs"]
mod tests;
