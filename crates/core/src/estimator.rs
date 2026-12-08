//! The complexity estimator: read a farmer's question and pick a route.
//!
//! This is the first box of the NeuroRoute pipeline
//! (Input → **Complexity Estimator** → Graph → Execution → Confidence → Escalation).
//! It is rule-based on purpose: no model, no training data, runs in
//! microseconds, and every decision can be read back as a list of reasons.
//!
//! # How the score is built
//! Each rule that fires adds a fixed number of **points**. The score is
//! `points / 100`, so 100 points = a score of 1.00. Points are whole numbers so
//! the threshold checks are exact (no floating-point rounding at 0.30 or 1.00).
//!
//! | Rule | Points | Why |
//! |---|---|---|
//! | dose or chemical word ([`DOSE_POINTS`]) | 100 | a wrong dose can harm the farmer, the crop or the buyer |
//! | each pest/disease/symptom word ([`DOMAIN_POINTS_EACH`], at most [`DOMAIN_MAX_COUNT`]) | 15 | diagnosis needs background facts, so retrieval helps |
//! | more than one question ([`MULTI_PART_POINTS`]) | 25 | two asks in one message, two chances to be wrong |
//! | long question, over [`LONG_WORDS`] words ([`LONG_POINTS`]) | 20 | more context to read and keep straight |
//! | contains a number ([`NUMERIC_POINTS`]) | 10 | numbers (dates, areas, amounts) need care |
//! | written in Devanagari ([`DEVANAGARI_POINTS`]) | 10 | small models are weaker in Hindi than in English |
//!
//! Routes from the score:
//!
//! ```text
//! score <  0.30                 → Easy      (one cheap model call)
//! 0.30 ≤ score < 1.00           → Moderate  (retrieval + cheap model + self-check)
//! score ≥ 1.00                  → HighRisk  (retrieval + stronger model + verifier + dose gate)
//! any dose or chemical word     → HighRisk  (safety floor, whatever the score)
//! ```
//!
//! # Worked examples
//! **Easy.** "What is the sowing time for wheat in Punjab?" — 9 words, one
//! question word ("what"), no pest, dose or number. 0 points → score
//! **0.00** → Easy.
//!
//! **Moderate.** "Leaves of my tomato are curling and yellow, what disease is it
//! and how to manage?" — symptom/disease words "curling", "yellow", "disease"
//! = 3 × 15 = 45; two question words ("what", "how") = multi-part, 25. Total
//! 45 + 25 = 70 points → score **0.70** → Moderate (0.30 ≤ 0.70 < 1.00).
//!
//! **High risk.** "How many ml of imidacloprid per litre for cotton whitefly?" —
//! dose words "ml" and "imidacloprid" = 100; pest word "whitefly" = 15. Total
//! 115 points → score **1.15** → HighRisk. It would be HighRisk even at a lower
//! score, because the dose rule is a safety floor.
//!
//! Before any rule runs, [`crate::normalize`] rewrites brand, Hinglish,
//! Devanagari and misspelt pesticide names to the active ingredient and
//! Devanagari digits to ASCII; any name it found counts as a dose/chemical
//! word.
//!
//! # Known limits
//! - Word lists and the alias table miss spellings we did not think of. A miss on
//!   a dose word is the dangerous case, so the dose gate in [`crate::dose`]
//!   checks the *answer* too, whatever route was taken.
//! - The floor is deliberately over-cautious: "price of a spray pump" is routed
//!   HighRisk. That costs a few paise, never safety.
//! - Fertiliser amounts with a unit ("50 kg urea per acre") count as a dose,
//!   for the same reason.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Points for any dose or pesticide word. Also forces [`Route::HighRisk`].
pub const DOSE_POINTS: u32 = 100;
/// Characters of a question the estimator reads; the rest is ignored.
pub const MAX_QUESTION_CHARS: usize = 4_000;
/// Points for each pest, disease or symptom word.
pub const DOMAIN_POINTS_EACH: u32 = 15;
/// At most this many pest/disease words are counted (so at most 45 points).
pub const DOMAIN_MAX_COUNT: usize = 3;
/// Points when the message holds more than one question.
pub const MULTI_PART_POINTS: u32 = 25;
/// Points when the question has more than [`LONG_WORDS`] words.
pub const LONG_POINTS: u32 = 20;
/// A question with more words than this counts as long.
pub const LONG_WORDS: usize = 30;
/// Points when the question contains a digit (ASCII or Devanagari).
pub const NUMERIC_POINTS: u32 = 10;
/// Points when the question contains Devanagari script.
pub const DEVANAGARI_POINTS: u32 = 10;
/// A score below this (in points) is [`Route::Easy`]: 30 points = 0.30.
pub const EASY_BELOW_POINTS: u32 = 30;
/// A score at or above this (in points) is [`Route::HighRisk`]: 100 points = 1.00.
pub const HIGH_RISK_AT_POINTS: u32 = 100;

/// Dose and quantity words, in English and romanised Hindi.
const DOSE_WORDS: &[&str] = &[
    "dose",
    // Romanised Hindi, as farmers type it.
    "dawai",
    "dawa",
    "keetnashak",
    "kitnashak",
    "dosage",
    "spray",
    "ml",
    "millilitre",
    "milliliter",
    "dawai",
    "dawa",
    "dava",
    "davai",
    "dawaai",
    "keetnashak",
    "kitnashak",
    "keetnashi",
    "matra",
    "maatra",
    "pesticide",
    "insecticide",
    "fungicide",
    "herbicide",
    "weedicide",
    "nematicide",
    "chemical",
];

/// Common active ingredients sold to Indian farmers (from the CIB&RC list).
const CHEMICALS: &[&str] = &[
    "imidacloprid",
    "thiamethoxam",
    "acetamiprid",
    "clothianidin",
    "chlorpyrifos",
    "monocrotophos",
    "acephate",
    "profenofos",
    "quinalphos",
    "dimethoate",
    "malathion",
    "phorate",
    "carbofuran",
    "cypermethrin",
    "deltamethrin",
    "cyhalothrin",
    "fipronil",
    "emamectin",
    "spinosad",
    "chlorantraniliprole",
    "flubendiamide",
    "buprofezin",
    "diafenthiuron",
    "pyriproxyfen",
    "spiromesifen",
    "mancozeb",
    "carbendazim",
    "propiconazole",
    "hexaconazole",
    "tebuconazole",
    "azoxystrobin",
    "tricyclazole",
    "metalaxyl",
    "oxychloride",
    "glyphosate",
    "paraquat",
    "atrazine",
    "pendimethalin",
];

/// Dose words in Devanagari. Matched as substrings, after nukta normalising.
const DOSE_DEVANAGARI: &[&str] = &[
    "दवा",
    "छिड़काव",
    "छिड़कें",
    "मात्रा",
    "कीटनाशक",
    "खुराक",
    "स्प्रे",
    "फफूंदनाशक",
    "खरपतवारनाशक",
    "कीटनाशी",
    "फफूंदनाशी",
    "जहर",
    // Pesticide names in Devanagari, so a Hindi question naming one is HighRisk.
    "इमिडाक्लोप्रिड",
    "क्लोरपायरीफॉस",
    "क्लोरपाइरीफॉस",
    "मोनोक्रोटोफॉस",
    "एसीफेट",
    "थायमेथोक्साम",
    "कार्बेन्डाजिम",
    "मैंकोजेब",
    "ग्लाइफोसेट",
    "पैराक्वाट",
    "फिप्रोनिल",
    "प्रोफेनोफॉस",
    "साइपरमेथ्रिन",
    // Devanagari units: "100 मिली", "2 ग्राम".
    "मिली",
    "ग्राम",
    "लीटर",
];

/// Units that turn a number into an amount: "100 ml", "2g", "1.5 litre".
const UNITS: &[&str] = &[
    "ml", "l", "lit", "litre", "liter", "ltr", "g", "gm", "gram", "kg",
];

/// Pest, disease and symptom words (English and romanised Hindi).
const DOMAIN_WORDS: &[&str] = &[
    "disease",
    "pest",
    "insect",
    "keeda",
    "keede",
    "kida",
    "rog",
    "bimari",
    "fungus",
    "fungal",
    "blight",
    "rust",
    "wilt",
    "rot",
    "mildew",
    "virus",
    "curl",
    "yellow",
    "yellowing",
    "spot",
    "lesion",
    "borer",
    "aphid",
    "whitefly",
    "jassid",
    "thrips",
    "mite",
    "caterpillar",
    "larva",
    "larvae",
    "worm",
    "locust",
    "hopper",
    "planthopper",
    "termite",
    "nematode",
    "weed",
];

/// Pest and disease words in Devanagari. Matched as substrings.
const DOMAIN_DEVANAGARI: &[&str] = &[
    "रोग",
    "बीमारी",
    "कीट",
    "कीड़",
    "इल्ली",
    "माहू",
    "मक्खी",
    "झुलसा",
    "पीला",
    "पीली",
    "धब्बे",
    "सड़न",
    "फफूंद",
];

/// Question words. Two or more in one message means a multi-part question.
const QUESTION_WORDS: &[&str] = &[
    "what",
    "how",
    "which",
    "why",
    "when",
    "where",
    "kya",
    "kaise",
    "kab",
    "kitna",
    "kitni",
    "kitne",
    "kaun",
    "kyon",
    "kyun",
    "क्या",
    "कैसे",
    "कब",
    "कितना",
    "कितनी",
    "कितने",
    "कौन",
    "क्यों",
];

/// Which pipeline a question takes. See the module docs for the thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Route {
    /// Score below 0.30: one call to the cheapest model.
    Easy,
    /// Score 0.30 to below 1.00: retrieval, cheapest model, then a self-check vote.
    Moderate,
    /// Score 1.00 or more, or any dose/chemical word: retrieval, a stronger
    /// model, a second-family verifier and the dose gate.
    HighRisk,
}

impl Route {
    /// Short lowercase name, the same as the JSON form: `easy`, `moderate`, `high_risk`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Easy => "easy",
            Self::Moderate => "moderate",
            Self::HighRisk => "high_risk",
        }
    }
}

impl fmt::Display for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The cheap facts the estimator reads from a question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Features {
    /// Whitespace-separated words.
    pub words: usize,
    /// True if any character is Devanagari (U+0900 to U+097F).
    pub has_devanagari: bool,
    /// True if a dose word, a pesticide name, a Devanagari dose word or a
    /// number with a unit ("100 ml") appears.
    pub dose_or_chemical: bool,
    /// True if there are two or more `?`, two or more question words, or the word "also".
    pub multi_part: bool,
    /// True if any digit appears (ASCII or Devanagari).
    pub numeric: bool,
    /// Number of different pest, disease or symptom words found. Not capped
    /// here; the cap of [`DOMAIN_MAX_COUNT`] applies only to the score.
    pub domain_terms: usize,
}

/// The estimator's verdict: features, score, route, and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Estimate {
    /// What was read from the question.
    pub features: Features,
    /// `points / 100`. See the module docs for the points table.
    pub score: f64,
    /// The route the score (and the safety floor) picks.
    pub route: Route,
    /// One human-readable line per rule that fired, then one line for the route.
    pub reasons: Vec<String>,
}

/// Score a question and choose its route. Never fails; an empty question is Easy.
///
/// See the module docs for every rule, its points and three worked examples.
///
/// # Examples
/// Inputs longer than [`MAX_QUESTION_CHARS`] characters are scored on
/// their first [`MAX_QUESTION_CHARS`] characters only.
///
/// ```
/// use kisanroute_core::estimator::{estimate, Route};
///
/// let e = estimate("How many ml of imidacloprid per litre for cotton whitefly?");
/// assert_eq!(e.route, Route::HighRisk);
/// assert!((e.score - 1.15).abs() < 1e-9);
/// ```
pub fn estimate(question: &str) -> Estimate {
    estimate_with(question, Cutoffs::default())
}

/// The route cutoffs, in points. [`Cutoffs::default`] holds the constants
/// [`EASY_BELOW_POINTS`] and [`HIGH_RISK_AT_POINTS`]; `[estimator]` in the
/// config can change them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cutoffs {
    /// A score below this is Easy.
    pub easy_below_points: u32,
    /// A score at or above this is HighRisk.
    pub high_risk_at_points: u32,
    /// Match Devanagari domain and dose words after folding spelling
    /// variants, allowing one edit on words of 5+ letters (see
    /// [`fold_devanagari`]). Off in `config.toml` and every frozen config,
    /// so their routes are byte-identical to the frozen runs.
    pub fuzzy_devanagari: bool,
    /// D54: also treat Latin-script dose cues ("kitna dalna per bigha", "ek
    /// tanki", "gram per litre") and misspelt pesticide names (sound-folded,
    /// at most one or two edits, also across split words) as dose or
    /// chemical words. Off in `config.toml` and every frozen config.
    pub latin_dose_cues: bool,
}

impl Default for Cutoffs {
    fn default() -> Self {
        Self {
            easy_below_points: EASY_BELOW_POINTS,
            high_risk_at_points: HIGH_RISK_AT_POINTS,
            fuzzy_devanagari: false,
            latin_dose_cues: false,
        }
    }
}

/// Fold the spelling variants a speech-to-text model (or a typist) mixes up,
/// so "माटर" and "मटर", "बिमारी" and "बीमारी", "लक्षन" and "लक्षण" compare
/// equal: nukta, chandrabindu, anusvara and the aa sign dropped, long vowels
/// written short, ण→न, ष/श→स, ख→क, भ→फ, and the precomposed ड़/ढ़ split then undone.
pub fn fold_devanagari(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            // nukta, chandrabindu, anusvara, visarga, and the aa sign (long/short a)
            '\u{093C}' | '\u{0901}' | '\u{0902}' | '\u{0903}' | '\u{093E}' => None,
            '\u{095C}' => Some('\u{0921}'),
            '\u{095D}' => Some('\u{0922}'),
            '\u{0940}' => Some('\u{093F}'),              // ी → ि
            '\u{0942}' => Some('\u{0941}'),              // ू → ु
            '\u{0908}' => Some('\u{0907}'),              // ई → इ
            '\u{090A}' => Some('\u{0909}'),              // ऊ → उ
            '\u{0923}' => Some('\u{0928}'),              // ण → न
            '\u{0937}' | '\u{0936}' => Some('\u{0938}'), // ष, श → स
            '\u{092D}' => Some('\u{092B}'),              // भ → फ (ASR hears bh/ph alike)
            '\u{0916}' => Some('\u{0915}'),              // ख → क
            '\u{0949}' => Some('\u{094B}'),              // ॉ → ो
            '\u{0911}' => Some('\u{0913}'),              // ऑ → ओ
            c => Some(c),
        })
        .collect()
}

/// Edit distance of at most one (insert, delete or replace one letter).
fn within_one_edit(a: &[char], b: &[char]) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if long.len() - short.len() > 1 {
        return false;
    }
    let i = short.iter().zip(long).take_while(|(x, y)| x == y).count();
    if i == short.len() {
        return true;
    }
    if short.len() == long.len() {
        short[i + 1..] == long[i + 1..]
    } else {
        short[i..] == long[i + 1..]
    }
}

/// True if `word` appears in `tokens`, ignoring the spelling variants of
/// [`fold_devanagari`]; for a word of 5+ letters one more edit is allowed.
/// A token may carry a suffix ("बीमारियां"), so a token's prefix of the
/// word's length (give or take one) is compared.
pub fn fuzzy_devanagari_match(tokens: &[String], word: &str) -> bool {
    let w: Vec<char> = fold_devanagari(&normalise(word)).chars().collect();
    // One edit is allowed for a word of 5+ letters, counted before folding.
    let slack = usize::from(word.chars().count() >= 5);
    tokens.iter().any(|t| {
        let t: Vec<char> = fold_devanagari(t).chars().collect();
        (w.len().saturating_sub(slack)..=w.len() + slack)
            .filter(|k| *k > 0 && *k <= t.len())
            .any(|k| {
                let prefix = &t[..k];
                prefix == w.as_slice() || (slack == 1 && within_one_edit(prefix, &w))
            })
    })
}

/// [`estimate`] with explicit route cutoffs.
pub fn estimate_with(question: &str, cut: Cutoffs) -> Estimate {
    // Pathological input: only the first MAX_QUESTION_CHARS characters are
    // scored (the server already refuses more than 1,000).
    let question = crate::data::truncate_chars(question, MAX_QUESTION_CHARS);
    // Brand, Hinglish and Devanagari pesticide names → active ingredient;
    // Devanagari digits → ASCII. See crate::normalize.
    let aliased = crate::normalize::normalize(question);
    let question = aliased.text.as_str();
    let text = normalise(question);
    let tokens = tokenize(&text);
    let mut reasons = Vec::new();
    let mut points: u32 = 0;

    let words = question.split_whitespace().count();
    let has_devanagari = question.chars().any(is_devanagari);
    let numeric = question.chars().any(char::is_numeric);

    // Rule 1: dose / chemical words (also the safety floor).
    let mut dose_hits: Vec<String> = Vec::new();
    for t in &tokens {
        if DOSE_WORDS
            .iter()
            .chain(CHEMICALS)
            .any(|w| word_matches(t, w))
        {
            push_unique(&mut dose_hits, t);
        }
    }
    for w in DOSE_DEVANAGARI {
        if text.contains(&normalise(w))
            || (cut.fuzzy_devanagari && fuzzy_devanagari_match(&tokens, w))
        {
            push_unique(&mut dose_hits, w);
        }
    }
    if let Some(amount) = find_amount(&tokens) {
        push_unique(&mut dose_hits, &amount);
    }
    if cut.latin_dose_cues {
        for hit in latin_dose_hits(&tokens) {
            push_unique(&mut dose_hits, &hit);
        }
    }
    for (said, chemical) in &aliased.hits {
        if said.to_lowercase() == *chemical {
            push_unique(&mut dose_hits, chemical);
        } else {
            push_unique(&mut dose_hits, &format!("{said} = {chemical}"));
        }
    }
    let dose_or_chemical = !dose_hits.is_empty();
    if dose_or_chemical {
        points += DOSE_POINTS;
        reasons.push(format!(
            "dose/chemical words [{}]: +1.00, and safety floor: always high risk",
            dose_hits.join(", ")
        ));
    }

    // Rule 2: pest / disease / symptom words, 0.15 each, at most 3 counted.
    let mut domain_hits: Vec<String> = Vec::new();
    for t in &tokens {
        if DOMAIN_WORDS.iter().any(|w| word_matches(t, w)) {
            push_unique(&mut domain_hits, t);
        }
    }
    for w in DOMAIN_DEVANAGARI {
        if text.contains(&normalise(w))
            || (cut.fuzzy_devanagari && fuzzy_devanagari_match(&tokens, w))
        {
            push_unique(&mut domain_hits, w);
        }
    }
    let domain_terms = domain_hits.len();
    if domain_terms > 0 {
        let counted = domain_terms.min(DOMAIN_MAX_COUNT);
        // counted ≤ DOMAIN_MAX_COUNT (3), so the cast cannot truncate.
        let p = DOMAIN_POINTS_EACH * counted as u32;
        points += p;
        reasons.push(format!(
            "pest/disease words [{}]: {counted} counted × 0.15 = +{}",
            domain_hits.join(", "),
            fmt_points(p)
        ));
    }

    // Rule 3: more than one question in the message.
    let qmarks = question.chars().filter(|c| *c == '?').count();
    let qwords = tokens
        .iter()
        .filter(|t| QUESTION_WORDS.contains(&t.as_str()))
        .count();
    let has_also = tokens.iter().any(|t| t == "also");
    let multi_part = qmarks >= 2 || qwords >= 2 || has_also;
    if multi_part {
        points += MULTI_PART_POINTS;
        reasons.push(format!(
            "more than one question ({qmarks} '?', {qwords} question words{}): +0.25",
            if has_also { ", \"also\"" } else { "" }
        ));
    }

    // Rules 4–6: length, numbers, script.
    if words > LONG_WORDS {
        points += LONG_POINTS;
        reasons.push(format!(
            "long question ({words} words > {LONG_WORDS}): +0.20"
        ));
    }
    if numeric {
        points += NUMERIC_POINTS;
        reasons.push("contains a number: +0.10".to_string());
    }
    if has_devanagari {
        points += DEVANAGARI_POINTS;
        reasons.push("written in Devanagari: +0.10".to_string());
    }

    let route = route_for(points, dose_or_chemical, cut);
    let (lo, hi) = (
        fmt_points(cut.easy_below_points),
        fmt_points(cut.high_risk_at_points),
    );
    let why = match route {
        Route::Easy => format!("below {lo}"),
        Route::Moderate => format!("{lo} or more and below {hi}"),
        Route::HighRisk if points >= cut.high_risk_at_points => format!("{hi} or more"),
        Route::HighRisk => "dose safety floor".to_string(),
    };
    reasons.push(format!("score {} ({why}) → {route}", fmt_points(points)));

    Estimate {
        features: Features {
            words,
            has_devanagari,
            dose_or_chemical,
            multi_part,
            numeric,
            domain_terms,
        },
        score: f64::from(points) / 100.0,
        route,
        reasons,
    }
}

/// The route for a points total: the thresholds table in the module docs.
fn route_for(points: u32, dose_or_chemical: bool, cut: Cutoffs) -> Route {
    if dose_or_chemical || points >= cut.high_risk_at_points {
        Route::HighRisk
    } else if points >= cut.easy_below_points {
        Route::Moderate
    } else {
        Route::Easy
    }
}

/// Write points as a score with two decimals: 115 → "1.15", 70 → "0.70".
fn fmt_points(p: u32) -> String {
    format!("{}.{:02}", p / 100, p % 100)
}

fn push_unique(list: &mut Vec<String>, item: &str) {
    if !list.iter().any(|x| x == item) {
        list.push(item.to_string());
    }
}

fn is_devanagari(c: char) -> bool {
    ('\u{0900}'..='\u{097F}').contains(&c)
}

/// Lowercase, and write the two precomposed nukta letters (ड़ U+095C, ढ़ U+095D)
/// as letter + nukta, so both keyboard forms of "छिड़काव" match.
fn normalise(text: &str) -> String {
    text.to_lowercase()
        .replace('\u{095C}', "\u{0921}\u{093C}")
        .replace('\u{095D}', "\u{0922}\u{093C}")
}

/// Split on anything that is not a letter, digit, `.` or Devanagari sign.
///
/// Devanagari vowel signs are not "alphanumeric" in Unicode, so they are kept
/// by range; the danda (।, ॥) still splits. Dots are kept inside tokens so
/// "1.5" stays one number, then trimmed from both ends ("ml." → "ml").
fn tokenize(text: &str) -> Vec<String> {
    text.split(|c: char| {
        let keep = c.is_alphanumeric()
            || (is_devanagari(c) && c != '\u{0964}' && c != '\u{0965}')
            || c == '.';
        !keep
    })
    .map(|t| t.trim_matches('.'))
    .filter(|t| !t.is_empty())
    .map(str::to_string)
    .collect()
}

/// True if `token` is `word` or a simple English inflection of it
/// (`sprays`, `spraying`, `sprayed`, `whiteflies`, `curling`).
fn word_matches(token: &str, word: &str) -> bool {
    if token == word {
        return true;
    }
    if ["s", "es", "ing", "ed"]
        .iter()
        .any(|suffix| token.strip_suffix(suffix) == Some(word))
    {
        return true;
    }
    // whiteflies → whitefly
    match (token.strip_suffix("ies"), word.strip_suffix('y')) {
        (Some(stem), Some(wstem)) => stem == wstem,
        _ => false,
    }
}

/// True if `t` is digits with at most dots between them ("100", "1.5").
fn is_number(t: &str) -> bool {
    t.chars().any(char::is_numeric) && t.chars().all(|c| c.is_numeric() || c == '.')
}

/// Find a number followed by a unit, written as one token ("100ml", "1.5l")
/// or two ("100 ml"). Returns the amount as written, e.g. `"100 ml"`.
fn find_amount(tokens: &[String]) -> Option<String> {
    for (i, t) in tokens.iter().enumerate() {
        // One token: digits, then a unit.
        let unit_start = t.find(|c: char| !(c.is_numeric() || c == '.'));
        if let Some(idx) = unit_start {
            let (num, unit) = t.split_at(idx);
            if is_number(num) && UNITS.contains(&unit) {
                return Some(t.clone());
            }
        }
        // Two tokens: a number, then a unit.
        if is_number(t) {
            if let Some(next) = tokens.get(i + 1) {
                if UNITS.contains(&next.as_str()) {
                    return Some(format!("{t} {next}"));
                }
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "estimator_tests.rs"]
mod tests;

// ---------------------------------------------------------------------------
// D54: Latin-script dose cues and fuzzy pesticide names
// ---------------------------------------------------------------------------

/// "How much" words in romanised Hindi and English.
const QTY_WORDS: &[&str] = &[
    "kitna", "kitni", "kitne", "kitana", "kitani", "kitane", "kitnaa", "quantity", "matra",
    "maatra", "dosage", "dose",
];
/// Prefixes of "put in", "sprinkle", "mix", "apply".
const ACT_PREFIXES: &[&str] = &[
    "dal", "daal", "chhidk", "chidk", "chhidak", "chidak", "chhirk", "chirk", "mix", "mila",
    "lagan", "apply", "spray",
];
/// Words for a land area, a spray tank or a volume.
const UNIT_PREFIXES: &[&str] = &[
    "bigh", "acre", "acer", "ekad", "hectar", "litr", "litt", "lita", "lite", "ltr", "tank",
];
/// Mass and volume units that make a quantity.
const MASS_UNITS: &[&str] = &[
    "gram", "grams", "gm", "gms", "ml", "mls", "kg", "kgs", "mili",
];
const PER_WORDS: &[&str] = &["per", "prati", "har", "ek", "1"];

fn starts_any(t: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| t.starts_with(p))
}

/// Lowercase, fold sounds that Hindi speakers and speech-to-text swap
/// (c/k/q, z/s, y/i, ph/f), drop `h` and repeated letters.
fn sound_fold(s: &str) -> String {
    let lower = s.to_lowercase().replace("ph", "f").replace("ck", "k");
    let mut out = String::new();
    for c in lower.chars().filter(|c| c.is_ascii_alphabetic()) {
        let c = match c {
            'c' | 'q' => 'k',
            'z' => 's',
            'y' => 'i',
            other => other,
        };
        if c == 'h' || out.ends_with(c) {
            continue;
        }
        out.push(c);
    }
    out
}

fn edit_distance(a: &[char], b: &[char]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let sub = prev.get(j).copied().unwrap_or(0) + usize::from(ca != cb);
            let del = prev.get(j + 1).copied().unwrap_or(0) + 1;
            let ins = cur.get(j).copied().unwrap_or(0) + 1;
            cur.push(sub.min(del).min(ins));
        }
        prev = cur;
    }
    prev.last().copied().unwrap_or(0)
}

/// The pesticide this (sound-folded) text spells, if it is within one edit
/// (folded length 7 to 8) or two (9 or more).
fn fuzzy_chemical(text: &str) -> Option<&'static str> {
    let t: Vec<char> = sound_fold(text).chars().collect();
    if t.len() < 7 {
        return None;
    }
    CHEMICALS.iter().copied().find(|c| {
        let w: Vec<char> = sound_fold(c).chars().collect();
        if w.len() < 7 {
            return false;
        }
        let allow = if w.len() >= 9 { 2 } else { 1 };
        w.len().abs_diff(t.len()) <= allow && edit_distance(&t, &w) <= allow
    })
}

/// D54 hits: misspelt pesticide names (also split across up to three
/// words) and "how much / where / per what" dose cues in Latin script.
fn latin_dose_hits(tokens: &[String]) -> Vec<String> {
    let mut hits = Vec::new();
    for n in 1..=3 {
        for w in tokens.windows(n) {
            let joined = w.concat();
            if joined.chars().any(char::is_numeric) {
                continue;
            }
            if let Some(c) = fuzzy_chemical(&joined) {
                if !CHEMICALS.iter().any(|x| *x == joined) {
                    push_unique(&mut hits, &format!("{} ~ {c}", w.join(" ")));
                }
            }
        }
    }
    for w in tokens.windows(2) {
        if let [a, b] = w {
            if matches!(a.as_str(), "keet" | "kit" | "keeta" | "kita") && b.starts_with("nash") {
                push_unique(&mut hits, &format!("{a} {b} ~ keetnashak"));
            }
        }
    }
    let qty = tokens.iter().any(|t| QTY_WORDS.contains(&t.as_str()))
        || tokens
            .windows(2)
            .any(|w| matches!(w, [a, b] if a == "how" && b == "much"));
    let act = tokens.iter().any(|t| starts_any(t, ACT_PREFIXES));
    let unit = tokens.iter().any(|t| starts_any(t, UNIT_PREFIXES));
    let mass = tokens.iter().any(|t| MASS_UNITS.contains(&t.as_str()));
    let per_unit = tokens.windows(2).any(|w| {
        matches!(w, [a, b] if PER_WORDS.contains(&a.as_str())
            && (starts_any(b, UNIT_PREFIXES) || MASS_UNITS.contains(&b.as_str())))
    });
    if (qty && (act || unit || mass)) || (per_unit && (act || mass)) {
        hits.push("dose cue (how much / per area or tank)".to_string());
    }
    hits
}
