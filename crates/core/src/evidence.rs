//! Evidence check: how much of an answer is backed by the retrieved passages.
//!
//! This is the code-only check that replaced the 3-sample SelfCheck on the
//! Moderate route. It makes **no model call**: it splits the answer into
//! content words and counts how many of them appear anywhere in the BM25
//! passages that were put in the prompt. An answer that repeats the KCC
//! passages' pest, chemical, crop and dose words is grounded; an answer whose
//! words are mostly missing from them was likely made up, so the executor
//! escalates it to the next tier.
//!
//! # The formula
//! ```text
//! terms(answer)  = distinct words of bm25::tokenize(answer)
//!                  minus FILLER words
//!                  minus words shorter than MIN_TERM_CHARS, unless they hold a digit
//! found          = terms(answer) ∩ (all words of all passages)
//! score          = |found| / |terms(answer)|      (0 if terms(answer) is empty)
//! ```
//!
//! Numbers are kept even when short ("2", "15") because a dose or a day count
//! that the passages do not state is exactly what we want to catch.
//!
//! # Worked example
//! ```text
//! passage = "Spray imidacloprid 17.8 SL @ 0.3 ml/litre for cotton whitefly."
//! answer  = "Spray imidacloprid at 0.3 ml per litre against whitefly."
//!
//! tokenize(answer) = [spray, imidacloprid, 0, 3, ml, per, litre, against, whitefly]
//!                    ("at" is a bm25 stopword)
//! drop "ml" (2 letters, no digit)
//! terms  = {0, 3, against, imidacloprid, litre, per, spray, whitefly}   → 8
//! passage words = {spray, imidacloprid, 17, 8, sl, 0, 3, ml, litre, cotton, whitefly}
//! found  = {0, 3, imidacloprid, litre, spray, whitefly}                  → 6
//! score  = 6 / 8 = 0.75
//! ```
//!
//! # Known weaknesses
//! - Word overlap is not meaning: an answer can reuse the passage words and
//!   still say the wrong thing ("do **not** spray"). It catches made-up
//!   chemicals, crops and doses, not reversed logic.
//! - No stemming or synonyms, same as BM25 ("aphids" ≠ "aphid").
//! - A correct answer from general knowledge that the passages don't cover
//!   scores low and gets escalated: that costs money, not accuracy.

use std::collections::{BTreeSet, HashSet};

use serde::Serialize;

use crate::bm25::{Hit, tokenize};

/// Words shorter than this (in characters) are dropped unless they hold a digit.
pub const MIN_TERM_CHARS: usize = 3;

/// Common answer words that carry no fact, on top of the BM25 stopwords.
const FILLER: [&str; 22] = [
    "also", "answer", "any", "been", "but", "correct", "each", "may", "more", "not", "only",
    "option", "other", "such", "than", "these", "they", "use", "used", "using", "you", "your",
];

/// How much of an answer the passages back up.
#[derive(Debug, Clone, Serialize)]
pub struct Support {
    /// Share of the answer's content words found in the passages, from 0 to 1.
    pub score: f64,
    /// The content words that were found, sorted.
    pub matched_terms: Vec<String>,
}

/// True if `word` is a content word worth checking.
fn is_content(word: &str) -> bool {
    let long_enough =
        word.chars().count() >= MIN_TERM_CHARS || word.chars().any(|c| c.is_ascii_digit());
    long_enough && !FILLER.contains(&word)
}

/// Score how well `passages` support `answer`. Pure and deterministic.
///
/// See the module docs for the formula and a worked example.
///
/// # Examples
/// ```
/// use kisanroute_core::bm25::Hit;
/// use kisanroute_core::evidence::support;
/// let p = Hit { doc_id: "d1".into(), score: 1.0, text: "aphid on mustard".into() };
/// let s = support("Spray neem for aphid on mustard", &[p]);
/// // terms {aphid, mustard, neem, spray}; found {aphid, mustard} → 2 / 4
/// assert_eq!(s.matched_terms, vec!["aphid", "mustard"]);
/// assert!((s.score - 0.5).abs() < 1e-12);
/// ```
pub fn support(answer: &str, passages: &[Hit]) -> Support {
    let terms: BTreeSet<String> = tokenize(answer)
        .into_iter()
        .filter(|w| is_content(w))
        .collect();
    if terms.is_empty() {
        return Support {
            score: 0.0,
            matched_terms: Vec::new(),
        };
    }
    let passage_words: HashSet<String> = passages.iter().flat_map(|h| tokenize(&h.text)).collect();
    let matched_terms: Vec<String> = terms
        .iter()
        .filter(|t| passage_words.contains(*t))
        .cloned()
        .collect();
    // Counts are small, so usize → f64 is exact.
    let score = matched_terms.len() as f64 / terms.len() as f64;
    Support {
        score,
        matched_terms,
    }
}

#[cfg(test)]
#[path = "evidence_tests.rs"]
mod tests;
