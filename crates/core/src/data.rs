//! BhashaBench-Krishi MCQs and KCC rows: normalise, split, freeze.
//!
//! Downloads happen in `scripts/`. Everything here works on plain
//! [`serde_json::Value`] rows, so it can be tested without the network.
//!
//! # Why a hash instead of a random shuffle
//! Splits and corpus samples are ordered by a SHA-256 hash, not by a random
//! number generator. A RNG's output can change between library versions; a
//! hash never does. Anyone can re-check which rows landed in the test split
//! by hashing the same string by hand:
//!
//! ```text
//! key(row) = hex(sha256("{seed}|{level}|{id}"))
//! sort the rows of one level by key (ties: by id), take test first, then dev
//! ```
//!
//! Worked example, seed 42, level `easy`, id `q7`: the string hashed is
//! `"42|easy|q7"`. Its hex digest is a 64-character string, and rows are
//! sorted by that string as text. A different seed gives a different but
//! equally fixed order.
//!
//! # Failures real datasets have, and what we do about each
//! - Column names differ between dataset versions: [`McqFields`] lists
//!   several candidate names per field and the first one present wins.
//! - Options come as four columns, as one list, as one object, or as a JSON
//!   string holding a list: all four shapes are accepted.
//! - The answer comes as a letter (`"B"`, `"(b)"`, `"Option B"`), a number,
//!   or the option's own text: all are mapped to a letter. A row whose answer
//!   can't be mapped to exactly one of A–D is dropped, never guessed.
//! - "Match the column" or 2-option questions sneak in: anything that isn't
//!   exactly four non-empty options is dropped.
//! - The same KCC question is asked thousands of times: only the first copy
//!   is kept, so retrieval isn't flooded with duplicates.
//! - A level has too few questions for the split asked for: we return an
//!   error instead of a silently smaller test set.
//! - Two rows share an id: we return an error, because the same question
//!   could otherwise land in both dev and test.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// The four option letters, in order.
pub const LETTERS: [char; 4] = ['A', 'B', 'C', 'D'];

/// Shortest KCC answer we keep, in characters (not bytes, so Hindi counts fairly).
///
/// Answers like `"ok"` or `"call kvk"` carry nothing a model can use.
pub const MIN_KCC_ANSWER_CHARS: usize = 15;

/// Why data could not be read, written or split.
#[derive(Debug, thiserror::Error)]
pub enum DataError {
    /// A file could not be opened, created, read or written.
    #[error("{path}: {message}")]
    Io {
        /// The file.
        path: PathBuf,
        /// What went wrong.
        message: String,
    },
    /// A JSONL line is not valid JSON or not the expected shape.
    #[error("{path} line {line}: {message}")]
    Json {
        /// The file.
        path: PathBuf,
        /// 1-based line number.
        line: usize,
        /// What went wrong.
        message: String,
    },
    /// A difficulty level has fewer questions than the split needs.
    #[error("Level {level:?} has {have} questions, need {need}")]
    TooFewRows {
        /// The level, e.g. `"hard"`.
        level: String,
        /// How many questions that level has.
        have: usize,
        /// `test_per_level + dev_per_level`.
        need: usize,
    },
    /// Two rows share an id, so one question could land in both halves.
    #[error("Duplicate question id {0:?}")]
    DuplicateId(String),
}

/// How hard a question is, as BhashaBench-Krishi labels it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Difficulty {
    /// Recall-level questions.
    Easy,
    /// Questions needing one step of reasoning.
    Medium,
    /// Multi-step or specialist questions.
    Hard,
}

impl Difficulty {
    /// All levels, easiest first. Splits walk the levels in this order.
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

    /// Lowercase name, the same text serde writes: `"easy"`, `"medium"`, `"hard"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Difficulty::Easy => "easy",
            Difficulty::Medium => "medium",
            Difficulty::Hard => "hard",
        }
    }

    /// Read a level label, ignoring case and surrounding spaces.
    ///
    /// Accepts common synonyms (`moderate` → Medium, `difficult` → Hard) and
    /// returns `None` for anything else.
    ///
    /// # Examples
    /// ```
    /// use kisanroute_core::data::Difficulty;
    /// assert_eq!(Difficulty::parse(" Moderate "), Some(Difficulty::Medium));
    /// assert_eq!(Difficulty::parse("expert"), None);
    /// ```
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_lowercase().as_str() {
            "easy" | "simple" | "low" => Some(Difficulty::Easy),
            "medium" | "moderate" | "intermediate" | "mid" => Some(Difficulty::Medium),
            "hard" | "difficult" | "high" | "advanced" => Some(Difficulty::Hard),
            _ => None,
        }
    }
}

/// One clean multiple-choice question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mcq {
    /// Stable id from the source dataset.
    pub id: String,
    /// Question text, trimmed.
    pub question: String,
    /// Exactly four options, in A, B, C, D order.
    pub options: Vec<String>,
    /// The correct letter, `'A'..='D'`.
    pub answer: char,
    /// Difficulty level.
    pub difficulty: Difficulty,
    /// Subject area, e.g. `"Agronomy"`; empty if the source has none.
    pub domain: String,
}

/// Which raw column holds each field. Every field lists candidates, and the
/// first one present (and usable) in a row wins.
///
/// The BhashaBench-Krishi column names are not known until the data is
/// downloaded, so [`McqFields::default`] holds our best guesses. If the real
/// names differ, build a `McqFields` with the right names; no code change needed.
#[derive(Debug, Clone, PartialEq)]
pub struct McqFields {
    /// Candidate id columns.
    pub id: Vec<String>,
    /// Candidate question-text columns.
    pub question: Vec<String>,
    /// Candidate sets of four option columns, each in A, B, C, D order.
    pub option_columns: Vec<[String; 4]>,
    /// Candidate single columns holding all four options (a list, an object,
    /// or a string containing a JSON list).
    pub option_list: Vec<String>,
    /// Candidate answer columns (letter, index or option text).
    pub answer: Vec<String>,
    /// Candidate difficulty columns.
    pub difficulty: Vec<String>,
    /// Candidate domain columns. A missing domain is allowed (empty string).
    pub domain: Vec<String>,
    /// Candidate question-type columns. If one is present, its value must be in `mcq_types`.
    pub qtype: Vec<String>,
    /// Allowed question-type values, compared lowercase.
    pub mcq_types: Vec<String>,
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| (*s).to_string()).collect()
}

fn four(a: &str, b: &str, c: &str, d: &str) -> [String; 4] {
    [a.into(), b.into(), c.into(), d.into()]
}

impl Default for McqFields {
    fn default() -> Self {
        Self {
            id: strings(&["id", "question_id", "qid", "uid"]),
            question: strings(&["question", "question_text", "prompt"]),
            option_columns: vec![
                four("option_a", "option_b", "option_c", "option_d"),
                four("optionA", "optionB", "optionC", "optionD"),
                four("A", "B", "C", "D"),
                four("option1", "option2", "option3", "option4"),
            ],
            option_list: strings(&["options", "choices"]),
            answer: strings(&["answer", "correct_answer", "correct_option", "label"]),
            difficulty: strings(&["difficulty_level", "difficulty", "question_level", "level"]),
            domain: strings(&["domain", "subject_domain", "subject", "category"]),
            qtype: strings(&["question_type", "qtype"]),
            mcq_types: strings(&[
                "mcq",
                "multiple choice",
                "multiple-choice",
                "multiple_choice",
            ]),
        }
    }
}

/// First candidate column present in `raw` with a non-null value.
fn pick<'a>(raw: &'a Value, names: &[String]) -> Option<&'a Value> {
    names
        .iter()
        .filter_map(|n| raw.get(n))
        .find(|v| !v.is_null())
}

/// A JSON scalar as trimmed text: strings as they are, numbers and bools printed.
fn scalar_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// A compiled regex, or `None` if the pattern were ever invalid (it is a
/// fixed literal, so in practice it always compiles; this just avoids a panic path).
fn re(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

/// `"A. urea"`, `"(A) urea"`, `"A) urea"`, `"A: urea"`: marker letter + the rest.
static OPTION_PREFIX: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"^\(?([A-Da-d])[\).:]\s+(.+)$"));
/// Answer that is only a letter: `"b"`, `"(B)"`, `"B."`, `"Option B"`.
static ANSWER_LETTER: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"(?i)^(?:option\s*)?\(?([a-d])\)?\.?$"));
/// Answer that is only a 1-based number: `"2"`, `"Option 2"`, `"(2)"`.
static ANSWER_NUMBER: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"(?i)^(?:option\s*)?\(?([1-4])\)?\.?$"));
/// Answer that starts with a letter marker: `"B. Nitrogen"`.
static ANSWER_MARKER: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"(?i)^\(?([a-d])[\).:]\s+\S"));

/// First capture group of `regex` on `text`, as one char.
fn first_char(regex: &LazyLock<Option<Regex>>, text: &str) -> Option<char> {
    let caps = regex.as_ref()?.captures(text)?;
    caps.get(1)?.as_str().chars().next()
}

/// The option text without its marker, if it starts with `letter`'s marker.
fn strip_letter_prefix(text: &str, letter: char) -> Option<String> {
    let caps = OPTION_PREFIX.as_ref()?.captures(text)?;
    let found = caps.get(1)?.as_str().chars().next()?.to_ascii_uppercase();
    if found != letter {
        return None;
    }
    Some(caps.get(2)?.as_str().trim().to_string())
}

/// Exactly four non-empty option strings, in order, or `None`.
///
/// If *all four* start with their own letter marker (`"A. urea"`,
/// `"B. dap"`, ...), the markers are removed. If only some do, the text is
/// kept as it is, because then the "marker" is probably part of the option.
fn four_options(vals: Vec<Option<String>>) -> Option<Vec<String>> {
    if vals.len() != 4 {
        return None;
    }
    let vals: Vec<String> = vals.into_iter().collect::<Option<Vec<_>>>()?;
    if vals.iter().any(String::is_empty) {
        return None;
    }
    let stripped: Option<Vec<String>> = vals
        .iter()
        .zip(LETTERS)
        .map(|(v, l)| strip_letter_prefix(v, l))
        .collect();
    Some(stripped.unwrap_or(vals))
}

/// Read options from four columns, or from one list/object/JSON-string column.
fn options_from(raw: &Value, f: &McqFields) -> Option<Vec<String>> {
    for cols in &f.option_columns {
        if cols
            .iter()
            .all(|c| raw.get(c).is_some_and(|v| !v.is_null()))
        {
            let vals = cols
                .iter()
                .map(|c| raw.get(c).and_then(scalar_text))
                .collect();
            if let Some(opts) = four_options(vals) {
                return Some(opts);
            }
        }
    }
    for col in &f.option_list {
        let Some(v) = raw.get(col) else { continue };
        let owned;
        let v = match v {
            Value::String(s) => match serde_json::from_str::<Value>(s) {
                Ok(inner) => {
                    owned = inner;
                    &owned
                }
                Err(_) => continue,
            },
            other => other,
        };
        let vals: Vec<Option<String>> = match v {
            Value::Array(items) => items.iter().map(scalar_text).collect(),
            // Without serde_json's preserve_order feature, object keys come out
            // sorted, which is the right order for keys like A..D or option_a..option_d.
            Value::Object(map) => map.values().map(scalar_text).collect(),
            _ => continue,
        };
        if let Some(opts) = four_options(vals) {
            return Some(opts);
        }
    }
    None
}

/// Map a raw answer to a letter, using the options for text matches.
///
/// Rules, tried in order:
/// 1. JSON integer `n`: a 0-based index, as Hugging Face `ClassLabel` and
///    MMLU store it (0 → A, 3 → D).
/// 2. Text that is only a letter: `"b"`, `"(B)"`, `"B."`, `"Option B"`.
/// 3. Text that is only a number: 1-based, because people count from one
///    (`"2"` or `"Option 2"` → B).
/// 4. Text starting with a letter marker: `"B. Nitrogen"` → B.
/// 5. Text equal (ignoring case) to exactly one option's text.
fn answer_letter(v: &Value, options: &[String]) -> Option<char> {
    if let Value::Number(n) = v {
        let i = usize::try_from(n.as_u64()?).ok()?;
        return LETTERS.get(i).copied();
    }
    let text = scalar_text(v)?;
    if let Some(c) = first_char(&ANSWER_LETTER, &text) {
        return Some(c.to_ascii_uppercase());
    }
    if let Some(d) = first_char(&ANSWER_NUMBER, &text) {
        let i = usize::try_from(d.to_digit(10)?).ok()?;
        return LETTERS.get(i.checked_sub(1)?).copied();
    }
    if let Some(c) = first_char(&ANSWER_MARKER, &text) {
        return Some(c.to_ascii_uppercase());
    }
    let low = text.to_lowercase();
    let mut matches = options
        .iter()
        .zip(LETTERS)
        .filter(|(o, _)| o.to_lowercase() == low)
        .map(|(_, l)| l);
    match (matches.next(), matches.next()) {
        (Some(l), None) => Some(l),
        _ => None,
    }
}

/// Turn one raw BhashaBench row into an [`Mcq`], or `None` if it is not a
/// clean four-option MCQ with a known answer and level.
///
/// A row is dropped (never guessed) when: it has a question-type column whose
/// value isn't an MCQ type; its id, question or difficulty is missing; it
/// doesn't have exactly four non-empty options; or its answer doesn't map to
/// exactly one letter. See the module docs for the shapes accepted.
///
/// # Examples
/// ```
/// use kisanroute_core::data::{normalise_mcq, McqFields};
/// let raw = serde_json::json!({
///     "id": 7, "question": "Best month to sow wheat in Punjab?",
///     "options": ["June", "November", "March", "August"],
///     "answer": "B", "difficulty": "Easy", "domain": "Agronomy"
/// });
/// let q = normalise_mcq(&raw, &McqFields::default()).unwrap();
/// assert_eq!((q.id.as_str(), q.answer), ("7", 'B'));
/// ```
pub fn normalise_mcq(raw: &Value, f: &McqFields) -> Option<Mcq> {
    if let Some(t) = pick(raw, &f.qtype) {
        let t = scalar_text(t)?.to_lowercase();
        if !f.mcq_types.iter().any(|m| m.to_lowercase() == t) {
            return None;
        }
    }
    let id = pick(raw, &f.id).and_then(scalar_text)?;
    let question = pick(raw, &f.question).and_then(scalar_text)?;
    if id.is_empty() || question.is_empty() {
        return None;
    }
    let options = options_from(raw, f)?;
    let answer = answer_letter(pick(raw, &f.answer)?, &options)?;
    let difficulty = Difficulty::parse(&pick(raw, &f.difficulty).and_then(scalar_text)?)?;
    let domain = pick(raw, &f.domain)
        .and_then(scalar_text)
        .unwrap_or_default();
    Some(Mcq {
        id,
        question,
        options,
        answer,
        difficulty,
        domain,
    })
}

/// The frozen dev and test sets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Split {
    /// Used to tune thresholds. Never reported as a final score.
    pub dev: Vec<Mcq>,
    /// Touched once, for the final numbers.
    pub test: Vec<Mcq>,
}

/// Hex SHA-256 of a UTF-8 string.
fn sha256_hex(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

/// Split questions into dev and test with the same count per difficulty level.
///
/// For each level (easy, medium, hard), rows are sorted by
/// `hex(sha256("{seed}|{level}|{id}"))` (ties by id). The first
/// `test_per_level` go to test, the next `dev_per_level` go to dev, and the
/// rest are unused. Test is taken *first*, so changing the dev size later can
/// never move a question into or out of the test set.
///
/// Worked example: 170 easy rows, test 100, dev 67 → need 100 + 67 = 167;
/// positions 0..100 of the hashed order are test, 100..167 are dev, and
/// 167..170 are left out. With 3 levels that gives 300 test and 201 dev.
///
/// # Errors
/// - [`DataError::DuplicateId`] if two rows share an id.
/// - [`DataError::TooFewRows`] if a level has fewer than
///   `test_per_level + dev_per_level` rows.
pub fn stratified_split(
    rows: &[Mcq],
    dev_per_level: usize,
    test_per_level: usize,
    seed: u64,
) -> Result<Split, DataError> {
    let mut seen = HashSet::new();
    for r in rows {
        if !seen.insert(r.id.as_str()) {
            return Err(DataError::DuplicateId(r.id.clone()));
        }
    }
    let mut by_level: BTreeMap<Difficulty, Vec<&Mcq>> = BTreeMap::new();
    for r in rows {
        by_level.entry(r.difficulty).or_default().push(r);
    }
    let need = test_per_level + dev_per_level;
    let mut split = Split {
        dev: Vec::new(),
        test: Vec::new(),
    };
    for level in Difficulty::ALL {
        let pool = by_level.remove(&level).unwrap_or_default();
        if pool.len() < need {
            return Err(DataError::TooFewRows {
                level: level.as_str().to_string(),
                have: pool.len(),
                need,
            });
        }
        let mut keyed: Vec<(String, &Mcq)> = pool
            .into_iter()
            .map(|r| (split_key(seed, level, &r.id), r))
            .collect();
        keyed.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
        let mut ordered = keyed.into_iter().map(|(_, r)| r.clone());
        split.test.extend(ordered.by_ref().take(test_per_level));
        split.dev.extend(ordered.take(dev_per_level));
    }
    Ok(split)
}

/// The sort key [`stratified_split`] uses: `hex(sha256("{seed}|{level}|{id}"))`.
///
/// Public so a reader can check by hand where any question landed.
///
/// # Examples
/// ```
/// use kisanroute_core::data::{split_key, Difficulty};
/// let k = split_key(42, Difficulty::Easy, "q7");
/// assert_eq!(k.len(), 64); // 32 bytes as hex
/// ```
pub fn split_key(seed: u64, level: Difficulty, id: &str) -> String {
    sha256_hex(&format!("{seed}|{}|{id}", level.as_str()))
}

/// One cleaned Kisan Call Centre question and answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KccRow {
    /// `kcc-{i}`, where `i` is the row's position in the raw download.
    pub id: String,
    /// Farmer's question, lowercase, single-spaced.
    pub question: String,
    /// Call-centre answer, lowercase, single-spaced.
    pub answer: String,
    /// Crop name, lowercase, if the raw row had one.
    pub crop: Option<String>,
}

/// Raw KCC column names we accept, most likely first.
const KCC_QUESTION: [&str; 4] = ["questions", "QueryText", "question", "query"];
const KCC_ANSWER: [&str; 4] = ["answers", "KccAns", "answer", "kccans"];
const KCC_CROP: [&str; 2] = ["Crop", "crop"];

/// First named field holding non-blank text, lowercased with whitespace collapsed.
fn kcc_text(raw: &Value, names: &[&str]) -> String {
    names
        .iter()
        .filter_map(|n| raw.get(*n).and_then(Value::as_str))
        .map(|s| {
            s.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
        })
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}

/// Clean raw KCC rows (Hugging Face `mr-oogway/kccdata` or the data.gov.in export).
///
/// Each kept row is lowercased, and runs of spaces, tabs and newlines become
/// one space. A row is dropped if its question is empty, its answer is
/// shorter than [`MIN_KCC_ANSWER_CHARS`] characters, or its question was
/// already seen (the first copy wins). Ids are `kcc-{i}` with `i` the raw
/// index, so an id always points back to its source row.
pub fn clean_kcc_rows(raw: &[Value]) -> Vec<KccRow> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (i, r) in raw.iter().enumerate() {
        let question = kcc_text(r, &KCC_QUESTION);
        let answer = kcc_text(r, &KCC_ANSWER);
        if question.is_empty() || answer.chars().count() < MIN_KCC_ANSWER_CHARS {
            continue;
        }
        if !seen.insert(question.clone()) {
            continue;
        }
        let crop = Some(kcc_text(r, &KCC_CROP)).filter(|c| !c.is_empty());
        out.push(KccRow {
            id: format!("kcc-{i}"),
            question,
            answer,
            crop,
        });
    }
    out
}

/// One retrieval document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    /// Same id as the [`KccRow`] it came from.
    pub id: String,
    /// `"Q: {question} A: {answer}"`.
    pub text: String,
}

/// Sample up to `n` KCC rows as retrieval documents, never using an excluded id.
///
/// The excluded ids are the safety-slice rows: if they were in the corpus,
/// the retriever would hand the model the very answer we test it on.
/// Rows are ordered by `hex(sha256("{seed}|corpus|{id}"))` and the first `n`
/// are kept, so the same seed always gives the same corpus. If fewer than
/// `n` rows are left after exclusion, all of them are returned.
pub fn build_corpus(
    rows: &[KccRow],
    exclude_ids: &HashSet<String>,
    n: usize,
    seed: u64,
) -> Vec<Doc> {
    let mut keyed: Vec<(String, &KccRow)> = rows
        .iter()
        .filter(|r| !exclude_ids.contains(&r.id))
        .map(|r| (sha256_hex(&format!("{seed}|corpus|{}", r.id)), r))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
    keyed
        .into_iter()
        .take(n)
        .map(|(_, r)| Doc {
            id: r.id.clone(),
            text: format!("Q: {} A: {}", r.question, r.answer),
        })
        .collect()
}

fn io_err(path: &Path, e: &dyn std::fmt::Display) -> DataError {
    DataError::Io {
        path: path.to_path_buf(),
        message: e.to_string(),
    }
}

/// Read one JSON value per line. Blank lines are skipped.
///
/// # Errors
/// - [`DataError::Io`] if the file can't be opened or read.
/// - [`DataError::Json`] naming the 1-based line that doesn't parse as `T`.
pub fn read_jsonl<T: DeserializeOwned>(path: &Path) -> Result<Vec<T>, DataError> {
    let file = File::open(path).map_err(|e| io_err(path, &e))?;
    let mut out = Vec::new();
    for (i, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|e| io_err(path, &e))?;
        if line.trim().is_empty() {
            continue;
        }
        let row = serde_json::from_str(&line).map_err(|e| DataError::Json {
            path: path.to_path_buf(),
            line: i + 1,
            message: e.to_string(),
        })?;
        out.push(row);
    }
    Ok(out)
}

/// Write one JSON value per line, replacing the file and creating parent folders.
///
/// # Errors
/// Returns [`DataError::Io`] if a folder or the file can't be created or
/// written, or [`DataError::Json`] if a row can't be turned into JSON.
pub fn write_jsonl<T: Serialize>(path: &Path, rows: &[T]) -> Result<(), DataError> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| io_err(path, &e))?;
    }
    let file = File::create(path).map_err(|e| io_err(path, &e))?;
    let mut w = BufWriter::new(file);
    for (i, row) in rows.iter().enumerate() {
        let line = serde_json::to_string(row).map_err(|e| DataError::Json {
            path: path.to_path_buf(),
            line: i + 1,
            message: e.to_string(),
        })?;
        writeln!(w, "{line}").map_err(|e| io_err(path, &e))?;
    }
    w.flush().map_err(|e| io_err(path, &e))
}

/// Hex SHA-256 of a file's bytes, used to prove the frozen test split never changed.
///
/// Reads in 64 KiB chunks, so a large file never has to fit in memory.
///
/// # Errors
/// Returns [`DataError::Io`] if the file can't be opened or read.
pub fn sha256_file(path: &Path) -> Result<String, DataError> {
    let mut file = File::open(path).map_err(|e| io_err(path, &e))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| io_err(path, &e))?;
        if n == 0 {
            break;
        }
        hasher.update(buf.get(..n).unwrap_or_default());
    }
    Ok(hex::encode(hasher.finalize()))
}

#[cfg(test)]
#[path = "data_tests.rs"]
mod tests;

/// The first `max` characters of `s` (never splits a UTF-8 character, so
/// Devanagari is safe). Returns `s` unchanged when it is short enough.
///
/// ```
/// use kisanroute_core::data::truncate_chars;
/// assert_eq!(truncate_chars("कपास cotton", 4), "कपास");
/// assert_eq!(truncate_chars("ok", 10), "ok");
/// ```
pub fn truncate_chars(s: &str, max: usize) -> &str {
    match s.char_indices().nth(max) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}
