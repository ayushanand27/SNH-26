//! Alias normaliser: run on a question before the estimator.
//!
//! Farmers name pesticides by brand ("Confidor"), by short or Hinglish forms
//! ("imida"), in Devanagari ("कॉन्फिडोर") or misspelt ("imidaclorpid"), and
//! write numbers in Devanagari digits ("१०० मिली"). The estimator's word lists
//! only know active ingredients in English and a few Devanagari names, so
//! without this step such a question can miss the dose safety floor.
//!
//! What it does, in order:
//! 1. Devanagari digits ० … ९ (U+0966–U+096F) become ASCII 0 … 9.
//! 2. Every alias in `data/aliases.csv` (compiled in, so a broken file fails
//!    the build's tests rather than a live request) that appears as a whole
//!    word is replaced by its active ingredient. Matching ignores case and
//!    treats `-` like a space; longer aliases win over shorter ones; a word
//!    boundary is any character that is not a letter, digit or Devanagari sign.
//!
//! Worked example: `"कॉन्फिडोर १० मिली"` → digits → `"कॉन्फिडोर 10 मिली"` →
//! alias `कॉन्फिडोर` → `"imidacloprid 10 मिली"`, hits = `[("कॉन्फिडोर", "imidacloprid")]`.
//! A pesticide already written in English is replaced by itself and still
//! counted as a hit, so every row of the table reaches the dose floor.
//!
//! The alias table's `checked` column says whether a person has verified a
//! brand against its label. Routing uses every row anyway: a wrong alias can
//! only send a question to the HighRisk route (more checks), never fewer. The
//! dose gate, which decides what dose may be shown, keeps its own rules.

use std::sync::OnceLock;

/// The alias table, compiled in from `data/aliases.csv`.
pub const ALIASES_CSV: &str = include_str!("../../../data/aliases.csv");

/// A question after normalising, and which aliases were replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Normalized {
    /// The rewritten text (lowercased only where an alias was replaced).
    pub text: String,
    /// `(text as the farmer wrote it, active ingredient)` for each match,
    /// including an ingredient already written in English.
    pub hits: Vec<(String, String)>,
}

/// Parse `name,chemical,checked` rows; `#` lines and the header are skipped.
///
/// # Errors
/// A row with fewer than two fields or an empty name or chemical, with its
/// line number.
pub fn parse_aliases(csv: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (i, line) in csv.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("name,") {
            continue;
        }
        let mut f = line.split(',').map(str::trim);
        match (f.next(), f.next()) {
            (Some(n), Some(c)) if !n.is_empty() && !c.is_empty() => {
                out.push((fold(n), c.to_lowercase()));
            }
            _ => return Err(format!("aliases.csv line {}: need name,chemical", i + 1)),
        }
    }
    // Longest first, so "lambda cyhalothrin" wins over "cyhalothrin".
    out.sort_by(|a, b| {
        b.0.chars()
            .count()
            .cmp(&a.0.chars().count())
            .then(a.0.cmp(&b.0))
    });
    Ok(out)
}

/// The parsed table. A table that fails to parse gives an empty list, and
/// the test `embedded_alias_table_parses` fails, so it cannot ship.
pub fn aliases() -> &'static [(String, String)] {
    static TABLE: OnceLock<Vec<(String, String)>> = OnceLock::new();
    TABLE.get_or_init(|| parse_aliases(ALIASES_CSV).unwrap_or_default())
}

/// Lowercase and write `-` as a space.
fn fold(s: &str) -> String {
    s.to_lowercase().replace('-', " ")
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || ('\u{0900}'..='\u{097F}').contains(&c)
}

fn devanagari_digit(c: char) -> char {
    match c {
        '\u{0966}'..='\u{096F}' => char::from_digit(u32::from(c) - 0x0966, 10).unwrap_or(c),
        _ => c,
    }
}

/// Normalise `question`. See the module docs.
pub fn normalize(question: &str) -> Normalized {
    let digits: String = question.chars().map(devanagari_digit).collect();
    let mut chars: Vec<char> = digits.chars().collect();
    let mut hits = Vec::new();
    for (alias, chemical) in aliases() {
        let pat: Vec<char> = alias.chars().collect();
        if pat.is_empty() {
            continue;
        }
        let mut i = 0;
        while i + pat.len() <= chars.len() {
            let window_matches = chars
                .get(i..i + pat.len())
                .is_some_and(|w| w.iter().zip(&pat).all(|(c, p)| fold_char(*c) == *p));
            let left_ok = i == 0 || chars.get(i - 1).is_none_or(|c| !is_word_char(*c));
            let right_ok = chars.get(i + pat.len()).is_none_or(|c| !is_word_char(*c));
            if window_matches && left_ok && right_ok {
                let original: String = chars
                    .get(i..i + pat.len())
                    .unwrap_or_default()
                    .iter()
                    .collect();
                let rep: Vec<char> = chemical.chars().collect();
                let n = rep.len();
                chars.splice(i..i + pat.len(), rep);
                hits.push((original, chemical.clone()));
                i += n;
            } else {
                i += 1;
            }
        }
    }
    Normalized {
        text: chars.into_iter().collect(),
        hits,
    }
}

/// One character folded like [`fold`]: lowercased (single char only) and `-` as space.
fn fold_char(c: char) -> char {
    if c == '-' {
        return ' ';
    }
    let mut l = c.to_lowercase();
    match (l.next(), l.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

#[cfg(test)]
#[path = "normalize_tests.rs"]
mod tests;
