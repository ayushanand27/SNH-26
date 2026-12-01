//! A hard rupee budget for one question.
//!
//! # The rule
//! Before every model call the executor asks [`QuestionBudget::admit`]:
//!
//! ```text
//! allowed  ⇔  spent_inr + worst_case_inr(next call) ≤ limit_inr
//! ```
//!
//! - `spent_inr` is the sum of what earlier calls for this question were
//!   **billed**, priced from the token counts in each provider response
//!   (prompt tokens, and output tokens with hidden reasoning tokens included),
//!   never from an estimate.
//! - `worst_case_inr` is the most the next call could be billed
//!   ([`worst_case_call_usd`] × `usd_to_inr`): every prompt byte counted as a
//!   token, and the whole output cap (`max_tokens`, reasoning included) used.
//! - `limit_inr` is `[budget] max_inr_per_question` in `config.toml`.
//!
//! If the call is not allowed it is not made: the executor stops and shows
//! the abstain message that sends the farmer to the Kisan Call Centre.
//!
//! # Why prompt bytes bound prompt tokens
//! The tokenisers in use are byte-level BPE, where every token stands for at
//! least one byte, so a prompt of `n` UTF-8 bytes is at most `n` tokens before
//! the provider's chat template is added. Over the 276 cached Groq calls on
//! 1 Dec 2026, billed prompt tokens were below the byte count of the messages
//! (content plus role) by at least 266 tokens, so the template overhead fits
//! inside that slack.
//!
//! # Failing closed
//! A worst case or a charge that is NaN, infinite or negative can only come
//! from a bug. A bad worst case is refused; a bad charge marks the whole budget
//! as spent. A NaN limit admits nothing.

use serde::Serialize;

use crate::config::Settings;
use crate::cost::{CostError, cost_usd};

/// Why a model call was not made: it could push the question over budget.
#[derive(Debug, Clone, PartialEq, Serialize, thiserror::Error)]
#[error(
    "per-question budget: spent ₹{spent_inr:.4} + next call worst case ₹{next_worst_inr:.4} \
     would exceed the limit ₹{limit_inr:.4}"
)]
pub struct BudgetExceeded {
    /// Rupees already billed for this question.
    pub spent_inr: f64,
    /// The most the refused call could have been billed.
    pub next_worst_inr: f64,
    /// The per-question limit from `config.toml`.
    pub limit_inr: f64,
}

/// Rupees spent so far on one question, against a hard limit.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestionBudget {
    limit_inr: f64,
    spent_inr: f64,
}

impl QuestionBudget {
    /// A budget of `limit_inr` rupees with nothing spent.
    pub fn new(limit_inr: f64) -> Self {
        Self {
            limit_inr,
            spent_inr: 0.0,
        }
    }

    /// The limit in rupees.
    pub fn limit_inr(&self) -> f64 {
        self.limit_inr
    }

    /// Rupees billed so far.
    pub fn spent_inr(&self) -> f64 {
        self.spent_inr
    }

    /// May a call whose worst-case cost is `next_worst_inr` be made?
    ///
    /// # Errors
    /// [`BudgetExceeded`] if `spent + next_worst_inr > limit`, or if any of
    /// the three is NaN, or if `next_worst_inr` is negative.
    pub fn admit(&self, next_worst_inr: f64) -> Result<(), BudgetExceeded> {
        let total = self.spent_inr + next_worst_inr;
        // Written as a positive test so NaN anywhere fails it.
        if next_worst_inr >= 0.0 && total <= self.limit_inr {
            Ok(())
        } else {
            Err(BudgetExceeded {
                spent_inr: self.spent_inr,
                next_worst_inr,
                limit_inr: self.limit_inr,
            })
        }
    }

    /// Add what a call was billed. A NaN, infinite or negative charge marks
    /// the budget as fully spent (fail closed).
    pub fn charge(&mut self, billed_inr: f64) {
        if billed_inr.is_finite() && billed_inr >= 0.0 {
            self.spent_inr += billed_inr;
        } else {
            self.spent_inr = f64::INFINITY;
        }
    }
}

/// The most one call to `model` can be billed, in USD.
///
/// ```text
/// worst_usd = (prompt_bytes × price_in_per_1m + max_tokens × price_out_per_1m) / 1,000,000
/// ```
///
/// Worked example, T3 ($0.15 in / $0.60 out), a 3,000-byte prompt and a
/// 1,200-token output cap: 3,000 × 0.15 = 450, 1,200 × 0.60 = 720,
/// (450 + 720) / 1,000,000 = **$0.00117**.
///
/// # Errors
/// [`CostError::UnknownModel`] if no tier in `config.toml` prices `model`.
pub fn worst_case_call_usd(
    settings: &Settings,
    model: &str,
    prompt_bytes: u64,
    max_tokens: u32,
) -> Result<f64, CostError> {
    cost_usd(settings, model, prompt_bytes, u64::from(max_tokens))
}

#[cfg(test)]
#[path = "budget_tests.rs"]
mod tests;
