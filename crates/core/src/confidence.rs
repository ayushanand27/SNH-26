//! Confidence check: read the option letter out of a model's reply, vote over
//! several replies, and decide whether to escalate.
//!
//! This is the fifth box of the NeuroRoute pipeline
//! (… → Execution → **Confidence Check** → Escalation/Termination).
//!
//! # Why sampling agreement
//! Groq does not reliably return token log-probabilities for these models, so
//! we cannot read the model's own probability. Instead we ask the same tier a
//! few times and see how often the answers agree (self-consistency, as in
//! NeMo Guardrails' sampling check and the Conformal Cascade paper). A model
//! that knows the answer tends to repeat it; one that is guessing scatters.
//!
//! # The agreement formula
//! ```text
//! agreement = (samples that gave the winning letter) / (all samples)
//! ```
//!
//! Worked example, 3 samples B, B, C: B appears 2 times, C once, so the winner
//! is **B** and agreement = 2 / 3 = **0.667**. With a threshold of 0.8 this
//! escalates (0.667 < 0.8); with 0.6 it stops.
//!
//! A sample whose letter could not be parsed still counts in the bottom of the
//! fraction, as a sample that did not agree: B, B, (none) → B with 2 / 3.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

/// "Answer: B", "answer is (c)", "Final answer - **D**". Groups: 1 = colon or
/// dash, 2 = opening bracket or bold, 3 = letter.
static ANSWER_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)answer\s*(?:is\s*)?(?:option\s*)?([:\-])?\s*(\*\*\s*\(?|\()?\s*([a-d])(?:[^a-z]|$)",
    )
    .ok()
});
/// "**D**", "**(b)**".
static BOLD_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)\*\*\s*\(?([a-d])\)?\s*\*\*").ok());
/// "(b)".
static PAREN_RE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?i)\(([a-d])\)").ok());
/// A line that starts with the letter and a dot, bracket or colon ("B.",
/// "c) Neem oil"), or a line that is only the letter ("D").
static LINE_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?im)^\s*([a-d])(?:[.):]|\s*$)").ok());

/// Read the chosen option letter (A–D) from a model's reply.
///
/// Patterns are tried strongest first, and within a pattern the **last**
/// match wins, because models often think aloud and then give a final answer:
///
/// 1. the word "answer": `Answer: B`, `answer is (c)`, `Final answer - **D**`;
/// 2. bold: `**D**`;
/// 3. brackets: `(b)`;
/// 4. a line starting with the letter: `B.`, `c) Neem oil`, or a line `D`.
///
/// Letters are case-insensitive and returned in upper case. Only A–D count;
/// "Answer: E" gives `None`. One guard: after "answer is" with no colon,
/// bracket or bold, a lower-case letter is read as an English word, not an
/// option, so "the answer is a fungal disease" gives `None`.
///
/// # Examples
/// ```
/// use kisanroute_core::confidence::parse_letter;
///
/// assert_eq!(parse_letter("Answer: B"), Some('B'));
/// assert_eq!(parse_letter("I think (a)... no. Final answer: C."), Some('C'));
/// assert_eq!(parse_letter("no idea"), None);
/// ```
pub fn parse_letter(text: &str) -> Option<char> {
    answer_letter(text)
        .or_else(|| last_capture(&BOLD_RE, text))
        .or_else(|| last_capture(&PAREN_RE, text))
        .or_else(|| last_capture(&LINE_RE, text))
}

/// Last letter after the word "answer", applying the lower-case guard.
fn answer_letter(text: &str) -> Option<char> {
    let re = ANSWER_RE.as_ref()?;
    re.captures_iter(text)
        .filter_map(|c| {
            let letter = c.get(3)?.as_str().chars().next()?;
            let marked = c.get(1).is_some() || c.get(2).is_some();
            (marked || letter.is_ascii_uppercase()).then(|| letter.to_ascii_uppercase())
        })
        .last()
}

/// Upper-cased first group of the last match of `re`, if any.
fn last_capture(re: &LazyLock<Option<Regex>>, text: &str) -> Option<char> {
    let re = re.as_ref()?;
    re.captures_iter(text)
        .filter_map(|c| c.get(1)?.as_str().chars().next())
        .last()
        .map(|c| c.to_ascii_uppercase())
}

/// The result of a vote over several samples.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vote {
    /// The most common letter, or `None` if no sample had a letter.
    pub letter: Option<char>,
    /// Share of all samples that gave `letter`, from 0.0 to 1.0.
    pub agreement: f64,
}

/// Majority vote over parsed letters.
///
/// - The winner is the letter given most often.
/// - A tie goes to the letter seen first, so the first (usually the
///   temperature-0) answer wins ties.
/// - `agreement = winner's count / samples.len()`; unparsed samples (`None`)
///   count in the total but never win.
/// - No samples, or no letters at all: `letter = None`, `agreement = 0.0`.
///
/// Worked example: `[B, B, C]` → B: 2, C: 1 → **B**, agreement 2 / 3 = **0.667**.
/// Tie example: `[C, B]` → C: 1, B: 1, C was first → **C**, agreement 1 / 2 = 0.5.
///
/// # Examples
/// ```
/// use kisanroute_core::confidence::vote;
///
/// let v = vote(&[Some('B'), Some('B'), Some('C')]);
/// assert_eq!(v.letter, Some('B'));
/// assert!((v.agreement - 2.0 / 3.0).abs() < 1e-12);
/// ```
pub fn vote(letters: &[Option<char>]) -> Vote {
    // letter → (count, index of first sighting)
    let mut tally: BTreeMap<char, (usize, usize)> = BTreeMap::new();
    for (i, l) in letters.iter().enumerate() {
        if let Some(c) = l {
            tally.entry(*c).or_insert((0, i)).0 += 1;
        }
    }
    // Highest count first; on a tie, the smaller first-seen index wins.
    let best = tally
        .into_iter()
        .max_by(|a, b| a.1.0.cmp(&b.1.0).then_with(|| b.1.1.cmp(&a.1.1)));
    match best {
        Some((letter, (count, _))) => Vote {
            letter: Some(letter),
            // Both are small counts, so the casts are exact.
            agreement: count as f64 / letters.len() as f64,
        },
        None => Vote {
            letter: None,
            agreement: 0.0,
        },
    }
}

/// True when agreement is too low to trust the answer: `agreement < threshold`.
///
/// A NaN agreement also escalates, so a bug upstream fails safe (spends a bit
/// more) instead of returning an unchecked answer.
///
/// Worked example: agreement 0.667 with threshold 0.8 → 0.667 < 0.8 → **escalate**.
/// Agreement 1.0 with threshold 0.8 → **stop**.
pub fn should_escalate(agreement: f64, threshold: f64) -> bool {
    // Only a real "agreement ≥ threshold" stops; NaN on either side escalates.
    !matches!(
        agreement.partial_cmp(&threshold),
        Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
    )
}

#[cfg(test)]
#[path = "confidence_tests.rs"]
mod tests;
