//! Keyword retrieval over the KCC corpus with Okapi BM25, written by hand.
//!
//! BM25 scores a document higher when it contains the query's words, more so
//! for rare words, more so when a word repeats, and a little less when the
//! document is long. It needs no model and no network, and runs in
//! microseconds, which is why the cheap routes use it.
//!
//! # The formulas
//! For a query with words `t` and a document `D`:
//!
//! ```text
//! idf(t)      = ln(1 + (N − df(t) + 0.5) / (df(t) + 0.5))
//! norm(D)     = 1 − b + b × |D| / avgdl
//! weight(t,D) = tf(t,D) × (k1 + 1) / (tf(t,D) + k1 × norm(D))
//! score(D)    = Σ over distinct query words t of idf(t) × weight(t,D)
//! ```
//!
//! - `N` is the number of documents; `df(t)` is how many contain `t`.
//! - `tf(t,D)` is how often `t` appears in `D`; `|D|` is the token count of
//!   `D`; `avgdl` is the mean token count over all documents.
//! - `k1 = 1.5` caps how much repeats help: the weight can never pass `k1 + 1 = 2.5`.
//! - `b = 0.75` sets how much long documents are pulled down.
//! - The `1 +` inside `ln` keeps idf above zero even for a word in every
//!   document (the original Robertson idf goes negative there).
//!
//! # Worked example
//! Three documents, after tokenising (stopwords like "on" removed):
//!
//! ```text
//! d1 = [aphid, aphid, mustard]   |d1| = 3
//! d2 = [mustard, sowing, time]   |d2| = 3
//! d3 = [wheat, rust]             |d3| = 2
//! N = 3, avgdl = (3 + 3 + 2) / 3 = 2.6667
//! ```
//!
//! Query `"aphid in mustard"` → words `[aphid, mustard]` ("in" is a stopword).
//!
//! ```text
//! idf(aphid)   = ln(1 + (3 − 1 + 0.5) / (1 + 0.5)) = ln(2.6667) = 0.98083
//! idf(mustard) = ln(1 + (3 − 2 + 0.5) / (2 + 0.5)) = ln(1.6)    = 0.47000
//! norm(d1)     = 1 − 0.75 + 0.75 × 3 / 2.6667 = 0.25 + 0.84375 = 1.09375
//! k1 × norm    = 1.5 × 1.09375 = 1.640625
//! weight(aphid, d1)   = 2 × 2.5 / (2 + 1.640625) = 5 / 3.640625   = 1.37339
//! weight(mustard, d1) = 1 × 2.5 / (1 + 1.640625) = 2.5 / 2.640625 = 0.94675
//! score(d1) = 0.98083 × 1.37339 + 0.47000 × 0.94675 = 1.34706 + 0.44497 = 1.79204
//! score(d2) = 0.47000 × 0.94675 = 0.44497   (same length as d1, so same norm)
//! score(d3) = 0                              (no query word; not returned)
//! ```
//!
//! So `search("aphid in mustard", 3)` returns d1 (1.792), then d2 (0.445).
//!
//! # Known weaknesses, and why we accept them here
//! - No synonyms: "pest" doesn't match "insect". Dense retrieval would; it
//!   costs an API call per query, which the Easy route avoids on purpose.
//! - No stemming: "aphid" and "aphids" are different words. KCC text is
//!   short and repetitive, so exact words already find most answers.
//! - Hindi and English words don't match each other; the tokenizer at least
//!   keeps Devanagari words whole, so Hindi queries match Hindi documents.

use std::collections::HashMap;

use serde::Serialize;

use crate::data::Doc;

/// Term-frequency saturation. Weight per word never passes `K1 + 1`.
pub const K1: f64 = 1.5;
/// Length normalisation: 0 ignores document length, 1 fully divides by it.
pub const B: f64 = 0.75;

/// Common English words that match almost every document and carry no meaning here.
const STOPWORDS: [&str; 44] = [
    "a", "about", "an", "and", "are", "as", "at", "be", "by", "can", "do", "does", "for", "from",
    "has", "have", "how", "i", "if", "in", "into", "is", "it", "its", "me", "my", "of", "on", "or",
    "our", "should", "so", "that", "the", "their", "then", "this", "to", "was", "we", "what",
    "when", "which", "with",
];

/// Characters of a query that [`Bm25Index::search`] reads.
pub const MAX_QUERY_CHARS: usize = 4_000;
/// Query words (in order, repeats included) that [`Bm25Index::search`] reads.
pub const MAX_QUERY_WORDS: usize = 256;

/// One search result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    /// Id of the matching [`Doc`].
    pub doc_id: String,
    /// BM25 score; higher is a better match, always above zero.
    pub score: f64,
    /// The document text, so callers can put it straight into a prompt.
    pub text: String,
}

/// True for characters that belong inside a word.
///
/// Letters and digits in any script count. The whole Devanagari block
/// (U+0900–U+097F) also counts, except the danda `।`, double danda `॥` and
/// abbreviation sign `॰`, which are punctuation. This matters because the
/// virama `्` and nukta `़` are not "alphanumeric" in Unicode, and splitting on
/// them would break words like "स्प्रे" (spray) into pieces.
fn is_word_char(c: char) -> bool {
    let devanagari = ('\u{0900}'..='\u{097F}').contains(&c) && !matches!(c, '।' | '॥' | '॰');
    c.is_alphanumeric() || devanagari
}

/// Split text into lowercase words, dropping English stopwords.
///
/// A word is a run of letters/digits (any script, Devanagari kept whole);
/// everything else separates words. `"2ml/lit"` → `["2ml", "lit"]`.
///
/// # Examples
/// ```
/// use kisanroute_core::bm25::tokenize;
/// assert_eq!(tokenize("Spray Rogor @2ml/lit on the crop"),
///            vec!["spray", "rogor", "2ml", "lit", "crop"]);
/// assert_eq!(tokenize("गेहूं में सफेद मक्खी।"), vec!["गेहूं", "में", "सफेद", "मक्खी"]);
/// ```
pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    for c in text.chars() {
        if is_word_char(c) {
            word.extend(c.to_lowercase());
        } else if !word.is_empty() {
            push_word(&mut out, std::mem::take(&mut word));
        }
    }
    if !word.is_empty() {
        push_word(&mut out, word);
    }
    out
}

fn push_word(out: &mut Vec<String>, word: String) {
    if !STOPWORDS.contains(&word.as_str()) {
        out.push(word);
    }
}

/// An inverted index: for each word, which documents hold it and how often.
#[derive(Debug, Clone)]
pub struct Bm25Index {
    docs: Vec<Doc>,
    /// Token count of each document, by position in `docs`.
    doc_len: Vec<usize>,
    /// Mean of `doc_len`.
    avgdl: f64,
    /// word → list of (document position, term frequency).
    postings: HashMap<String, Vec<(usize, u32)>>,
}

impl Bm25Index {
    /// Tokenise every document and build the index. Cost is linear in the
    /// total number of tokens; 20,000 KCC documents take well under a second.
    pub fn build(docs: &[Doc]) -> Self {
        let mut doc_len = Vec::with_capacity(docs.len());
        let mut postings: HashMap<String, Vec<(usize, u32)>> = HashMap::new();
        for (i, d) in docs.iter().enumerate() {
            let tokens = tokenize(&d.text);
            doc_len.push(tokens.len());
            let mut tf: HashMap<String, u32> = HashMap::new();
            for t in tokens {
                *tf.entry(t).or_insert(0) += 1;
            }
            for (t, n) in tf {
                postings.entry(t).or_default().push((i, n));
            }
        }
        let total: usize = doc_len.iter().sum();
        let avgdl = if docs.is_empty() {
            0.0
        } else {
            total as f64 / docs.len() as f64
        };
        Self {
            docs: docs.to_vec(),
            doc_len,
            avgdl,
            postings,
        }
    }

    /// Number of documents in the index.
    pub fn len(&self) -> usize {
        self.docs.len()
    }

    /// True if the index holds no documents.
    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// `idf(t) = ln(1 + (N − df + 0.5) / (df + 0.5))`; see the module docs.
    ///
    /// Worked example: N = 3, df = 1 → ln(1 + 2.5 / 1.5) = ln(2.6667) = 0.98083.
    pub fn idf(&self, word: &str) -> f64 {
        let n = self.docs.len() as f64;
        let df = self.postings.get(word).map_or(0, Vec::len) as f64;
        (1.0 + (n - df + 0.5) / (df + 0.5)).ln()
    }

    /// The `k` best documents for `query`, best first.
    ///
    /// Only the first [`MAX_QUERY_CHARS`] characters and [`MAX_QUERY_WORDS`]
    /// words of the query are used.
    ///
    /// Each distinct query word is counted once (asking "aphid aphid" is the
    /// same as asking "aphid"). Only documents sharing at least one word with
    /// the query are returned, so the list can be shorter than `k`. Equal
    /// scores keep corpus order, so results never change between runs.
    pub fn search(&self, query: &str, k: usize) -> Vec<Hit> {
        if k == 0 || self.docs.is_empty() {
            return Vec::new();
        }
        // Cap the query so a pathological input cannot make scoring slow.
        let query = crate::data::truncate_chars(query, MAX_QUERY_CHARS);
        let mut words: Vec<String> = Vec::new();
        for w in tokenize(query).into_iter().take(MAX_QUERY_WORDS) {
            if !words.contains(&w) {
                words.push(w);
            }
        }
        let mut scores: HashMap<usize, f64> = HashMap::new();
        for w in &words {
            let Some(list) = self.postings.get(w) else {
                continue;
            };
            let idf = self.idf(w);
            for &(doc, tf) in list {
                let len = self.doc_len.get(doc).copied().unwrap_or(0) as f64;
                *scores.entry(doc).or_insert(0.0) += idf * self.term_weight(f64::from(tf), len);
            }
        }
        let mut ranked: Vec<(usize, f64)> = scores.into_iter().filter(|(_, s)| *s > 0.0).collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        ranked
            .into_iter()
            .take(k)
            .filter_map(|(i, score)| {
                self.docs.get(i).map(|d| Hit {
                    doc_id: d.id.clone(),
                    score,
                    text: d.text.clone(),
                })
            })
            .collect()
    }

    /// `tf × (k1 + 1) / (tf + k1 × (1 − b + b × len / avgdl))`.
    ///
    /// Worked example (module docs): tf 2, len 3, avgdl 2.6667 →
    /// 5 / (2 + 1.640625) = 1.37339.
    fn term_weight(&self, tf: f64, len: f64) -> f64 {
        // avgdl is 0 only when every document is empty, and then no word has
        // postings, so this branch can't be reached through `search`; it just
        // keeps the maths free of a division by zero.
        let rel_len = if self.avgdl > 0.0 {
            len / self.avgdl
        } else {
            1.0
        };
        let norm = 1.0 - B + B * rel_len;
        tf * (K1 + 1.0) / (tf + K1 * norm)
    }
}

#[cfg(test)]
#[path = "bm25_tests.rs"]
mod tests;
