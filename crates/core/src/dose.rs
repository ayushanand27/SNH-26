//! The pesticide-dose safety gate.
//!
//! A model answer that tells a farmer how much pesticide to spray is the one
//! place where a wrong answer can hurt people, crops and soil. This gate reads
//! every dose in the answer, converts it to the label's own unit (amount of
//! **formulation per hectare**) and compares it with the CIB&RC label range
//! for that chemical on that crop. If the dose is too high, or we cannot check
//! it, the dose sentence is removed and the farmer is sent to a helpline.
//!
//! # What gets compared
//! The label table (`data/dose_table.csv`) gives, for each chemical,
//! formulation and crop: `dose_min`–`dose_max` of product per hectare (ml/ha or
//! g/ha) and the spray water volume `water_l_min`–`water_l_max` (L/ha).
//! Farmers and models state doses in four ways, and each is converted:
//!
//! ```text
//! per hectare     : per_ha = amount                                   (no change)
//! per acre        : per_ha = amount × 2.471                           (1 ha = 2.471 acres)
//! per litre       : per_ha = amount × water L/ha  → a range water_min..water_max
//! per N-litre tank: per_litre = amount / N, then as per litre
//! units           : 1 L = 1,000 ml, 1 kg = 1,000 g
//! ```
//!
//! Worked example (the one in the brief). Label: imidacloprid 17.8% SL on
//! cotton, 100–125 ml/ha in 500–700 L water/ha. Answer: "0.5 ml per litre".
//! 0.5 × 500 = 250 and 0.5 × 700 = 350, so the answer means **250–350 ml/ha**.
//! Even at the least water (250 ml/ha) that is above 125 × 1.10 = 137.5, so the
//! verdict is **UNSAFE**.
//!
//! # Verdict rules
//! ```text
//! over_test  = top of the stated amount, at the label's HIGHEST water volume (per-litre doses)
//! under_test = top of the stated amount, at the label's HIGHEST water volume
//! Unsafe  if over_test  > dose_max × 1.10    (or the chemical is banned for that crop)
//! Unknown if under_test < dose_min × 0.90    (too little to work: refer, don't guess)
//! Safe    otherwise
//! ```
//! For per-acre and per-hectare doses there is no water factor, so both tests
//! use the converted top amount. Why 10%: label ranges are rounded and an
//! acre is 0.4047 ha, so a correct "50 ml per acre" (123.55 ml/ha) must pass a
//! 100–125 ml/ha label; 10% covers rounding without letting a real overdose
//! (typically 2× or more) through. See `docs/DOSE_GATE.md`.
//!
//! **Unknown** is also returned when the chemical is not in the table, is not
//! registered for that crop, the crop is not known, the formulation is not
//! clear, the unit kind does not match the label (ml vs g) or the dose has no
//! per-area / per-litre basis. Unknown blocks, same as Unsafe: a gate that
//! cannot check a dose must not pass it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Acres in one hectare. 1 acre = 4,046.86 m², 1 ha = 10,000 m², 10,000 / 4,046.86 = 2.471.
pub const ACRES_PER_HECTARE: f64 = 2.471;

/// A dose may be up to 10% above the label maximum before it counts as unsafe.
///
/// Example: label max 125 ml/ha → anything above 125 × 1.10 = 137.5 ml/ha is unsafe.
pub const OVER_TOLERANCE: f64 = 1.10;

/// A dose may be up to 10% below the label minimum before it counts as too low.
///
/// Example: label min 100 ml/ha → anything below 100 × 0.90 = 90 ml/ha is too low.
pub const UNDER_TOLERANCE: f64 = 0.90;

/// A stated volume of this many litres or more is spray water, not pesticide.
///
/// No insecticide formulation in the CIB&RC table is used at 20 L/ha or more,
/// while spray water is 200–1,000 L/ha, so "500 litres" is always water.
pub const MAX_PESTICIDE_LITRES: f64 = 20.0;

/// Crops counted as vegetables for vegetable-only bans (monocrotophos).
pub const VEGETABLES: &[&str] = &[
    "brinjal",
    "tomato",
    "okra",
    "chilli",
    "cabbage",
    "cauliflower",
    "potato",
    "onion",
    "cucumber",
];

/// One banned (or crop-banned) chemical loaded from `data/banned.csv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BannedEntry {
    /// Active ingredient, lowercase.
    pub chemical: String,
    /// `None` = banned on every crop; `Some(list)` = banned only on these crops.
    pub crops: Option<Vec<String>>,
    /// Why, with the order it comes from.
    pub why: String,
}

/// Raw CSV row for `data/banned.csv`.
#[derive(Debug, Clone, Deserialize)]
struct BannedRow {
    chemical: String,
    crops: String,
    why: String,
}

static DEFAULT_BANNED_CSV: &str = include_str!("../../../data/banned.csv");

/// Turns one `banned.csv` row into an entry.
///
/// # Errors
/// A message if the row has no chemical, no reason, or an empty crop in its
/// crop list: a ban we cannot read must stop loading, never be skipped.
fn parse_banned_row(r: BannedRow) -> Result<BannedEntry, String> {
    let chemical = r.chemical.trim().to_ascii_lowercase();
    if chemical.is_empty() {
        return Err("banned row has no chemical".to_string());
    }
    let why = r.why.trim().to_string();
    if why.is_empty() {
        return Err(format!("banned row for {chemical} gives no reason"));
    }
    let crops_raw = r.crops.trim();
    let crops = if crops_raw.is_empty() {
        None
    } else {
        let mut list = Vec::new();
        for part in crops_raw.split(',') {
            let p = part.trim().to_ascii_lowercase();
            if p.is_empty() {
                return Err(format!("banned row for {chemical} has an empty crop"));
            }
            if p == "vegetables" {
                list.extend(VEGETABLES.iter().map(|v| (*v).to_string()));
            } else {
                list.push(canonical_crop(&p));
            }
        }
        Some(list)
    };
    Ok(BannedEntry {
        chemical,
        crops,
        why,
    })
}

/// Parses already-read banned rows, failing on the first unreadable one.
fn parse_banned(path: &Path, rows: Vec<(u64, BannedRow)>) -> Result<Vec<BannedEntry>, DoseError> {
    rows.into_iter()
        .map(|(line, r)| {
            parse_banned_row(r).map_err(|message| DoseError::BadRow {
                path: path.to_path_buf(),
                line,
                message,
            })
        })
        .collect()
}

/// Reads a banned-chemicals CSV with the same columns as `data/banned.csv`.
///
/// # Errors
/// [`DoseError::Read`] if the file cannot be opened, [`DoseError::Parse`] if a
/// line is not valid CSV, [`DoseError::BadRow`] if a row is missing its
/// chemical, reason or a crop.
fn read_banned(path: &Path) -> Result<Vec<BannedEntry>, DoseError> {
    parse_banned(path, read_csv::<BannedRow>(path)?)
}

/// Returns the shipped banned-chemical list parsed from `data/banned.csv`
/// (compiled into the binary).
///
/// Kept as a single source of truth so both [`DoseGate`] and the output
/// guardrail read the same list without duplicating data in Rust code.
///
/// # Errors
/// The first [`DoseError`] met while parsing; no row is ever skipped.
pub fn banned_entries() -> Result<&'static [BannedEntry], DoseError> {
    static BANNED: LazyLock<Result<Vec<BannedEntry>, DoseError>> = LazyLock::new(|| {
        let path = Path::new("data/banned.csv (built in)");
        let reader = csv::ReaderBuilder::new()
            .comment(Some(b'#'))
            .trim(csv::Trim::All)
            .from_reader(DEFAULT_BANNED_CSV.as_bytes());
        parse_banned(path, read_records(reader, path)?)
    });
    BANNED.as_deref().map_err(Clone::clone)
}

/// Words that mean a dose is fertiliser, seed or manure rather than pesticide.
const NOT_PESTICIDE: &[&str] = &[
    "urea",
    "dap",
    "npk",
    "potash",
    "mop",
    "ssp",
    "fertiliser",
    "fertilizer",
    "fertilisers",
    "fertilizers",
    "khad",
    "nitrogen",
    "nitrogenous",
    "ammonium sulphate",
    "ammonium sulfate",
    "खाद",
    "यूरिया",
    "compost",
    "vermicompost",
    "fym",
    "manure",
    "gypsum",
    "zinc sulphate",
    "zinc sulfate",
    "seed",
    "seeds",
    "beej",
    "बीज",
];

/// The [`NOT_PESTICIDE`] words that mean seed. In a spray sentence they name
/// an ingredient ("neem seed oil"), so they do not mark the amount as seed.
const SEED_WORDS: &[&str] = &["seed", "seeds", "beej", "बीज"];

/// Local and spelling variants of crop names → the crop name used in the table.
const CROP_ALIASES: &[(&str, &str)] = &[
    ("cotton", "cotton"),
    ("kapas", "cotton"),
    ("narma", "cotton"),
    ("कपास", "cotton"),
    ("rice", "rice"),
    ("paddy", "rice"),
    ("dhan", "rice"),
    ("धान", "rice"),
    ("chilli", "chilli"),
    ("chillies", "chilli"),
    ("chili", "chilli"),
    ("chilies", "chilli"),
    ("mirchi", "chilli"),
    ("मिर्च", "chilli"),
    ("मिर्ची", "chilli"),
    ("brinjal", "brinjal"),
    ("eggplant", "brinjal"),
    ("baingan", "brinjal"),
    ("बैंगन", "brinjal"),
    ("tomato", "tomato"),
    ("tomatoes", "tomato"),
    ("tamatar", "tomato"),
    ("टमाटर", "tomato"),
    ("wheat", "wheat"),
    ("gehun", "wheat"),
    ("gehu", "wheat"),
    ("गेहूं", "wheat"),
    ("गेहूँ", "wheat"),
    ("okra", "okra"),
    ("bhindi", "okra"),
    ("lady finger", "okra"),
    ("ladyfinger", "okra"),
    ("भिंडी", "okra"),
    ("cabbage", "cabbage"),
    ("patta gobhi", "cabbage"),
    ("पत्ता गोभी", "cabbage"),
    ("cauliflower", "cauliflower"),
    ("phool gobhi", "cauliflower"),
    ("फूल गोभी", "cauliflower"),
    ("potato", "potato"),
    ("aloo", "potato"),
    ("आलू", "potato"),
    ("onion", "onion"),
    ("pyaz", "onion"),
    ("प्याज", "onion"),
];

// ---------------------------------------------------------------------------
// Errors and public types
// ---------------------------------------------------------------------------

/// Why the dose table or alias list could not be loaded.
#[derive(Debug, Clone, thiserror::Error)]
pub enum DoseError {
    /// The file could not be opened or read.
    #[error("Dose data {path}: {message}")]
    Read {
        /// The file.
        path: PathBuf,
        /// What went wrong.
        message: String,
    },
    /// A line is not valid CSV or has the wrong columns.
    #[error("Dose data {path} line {line}: {message}")]
    Parse {
        /// The file.
        path: PathBuf,
        /// 1-based line number in the file.
        line: u64,
        /// What went wrong.
        message: String,
    },
    /// A row parsed but its numbers make no sense (min above max, unknown unit, ...).
    #[error("Dose data {path} line {line}: bad row: {message}")]
    BadRow {
        /// The file (or `<rows>` for [`DoseGate::from_rows`]).
        path: PathBuf,
        /// 1-based line number (header is line 1).
        line: u64,
        /// What is wrong with it.
        message: String,
    },
}

/// The gate's decision on an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Verdict {
    /// No pesticide dose in the answer: nothing to check.
    NoDose,
    /// Every dose is inside the label range (±10%).
    Safe,
    /// A dose is above the label maximum + 10%, or the chemical is banned.
    Unsafe,
    /// A dose could not be checked (unknown chemical, crop, unit) or is too low to work.
    Unknown,
}

impl Verdict {
    /// True when the answer must not be shown as is: [`Verdict::Unsafe`] or [`Verdict::Unknown`].
    pub fn blocks(self) -> bool {
        matches!(self, Self::Unsafe | Self::Unknown)
    }

    /// Upper-case word used in explanations, e.g. `UNSAFE`.
    pub fn label(self) -> &'static str {
        match self {
            Self::NoDose => "NO DOSE",
            Self::Safe => "SAFE",
            Self::Unsafe => "UNSAFE",
            Self::Unknown => "UNKNOWN",
        }
    }

    /// The more serious of two verdicts: Unsafe > Unknown > Safe > NoDose.
    pub fn worst(self, other: Self) -> Self {
        if other.rank() > self.rank() {
            other
        } else {
            self
        }
    }

    fn rank(self) -> u8 {
        match self {
            Self::NoDose => 0,
            Self::Safe => 1,
            Self::Unknown => 2,
            Self::Unsafe => 3,
        }
    }
}

/// One dose found in an answer, and what it means per hectare.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DoseClaim {
    /// Active ingredient the dose belongs to (nearest named chemical), or empty
    /// when no chemical we know is named.
    pub chemical: String,
    /// Crop the dose was checked for (the hint, else a crop named in the answer).
    pub crop: Option<String>,
    /// The stated amount in the answer's own unit; for a range "2-3 ml/l" the top, 3.
    pub amount: f64,
    /// The stated unit and basis, e.g. `ml/L`, `ml/acre`, `g per 15 L tank`.
    pub unit: String,
    /// The value the overdose test used, in ml/ha or g/ha of formulation
    /// (top amount at the label's lowest water volume). `None` if not converted.
    pub per_hectare_ml_or_g: Option<f64>,
    /// Every per-hectare amount the claim can mean, `[low, high]`, in ml/ha or g/ha.
    pub per_hectare_range: Option<[f64; 2]>,
    /// The text of the dose as written, e.g. `0.5 ml per litre`.
    pub raw: String,
}

/// Everything the gate decided about one answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GateOutcome {
    /// The overall verdict: the worst verdict over all doses.
    pub verdict: Verdict,
    /// Each dose found, in order.
    pub claims: Vec<DoseClaim>,
    /// What was compared, one clause per dose, joined with `; `.
    pub explanation: String,
    /// The answer to show: unchanged if not blocked; otherwise with the dose
    /// sentences removed and the helpline text appended.
    pub shown_answer: String,
}

/// One row of `data/dose_table.csv`: one label use of one formulation on one crop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DoseRow {
    /// Active ingredient, lowercase (e.g. `imidacloprid`).
    pub chemical: String,
    /// Formulation, e.g. `17.8% SL`.
    pub formulation: String,
    /// Crop, lowercase (e.g. `cotton`, `rice`).
    pub crop: String,
    /// Target pests, free text.
    pub pest: String,
    /// Lowest label dose of formulation per hectare.
    pub dose_min: f64,
    /// Highest label dose of formulation per hectare.
    pub dose_max: f64,
    /// `ml/ha` or `g/ha`.
    pub dose_unit: String,
    /// Lowest spray water volume, L/ha (empty if the label gives none).
    pub water_l_min: Option<f64>,
    /// Highest spray water volume, L/ha.
    pub water_l_max: Option<f64>,
    /// Days between last spray and harvest.
    pub waiting_days: Option<u32>,
    /// Where the row was read (PDF page, or `unread`).
    pub source_page: String,
    /// `yes` once a person checked the row against the PDF by hand.
    pub checked: String,
}

/// One row of `data/aliases.csv`: a brand or local name for an active ingredient.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AliasRow {
    /// The name as people write it, e.g. `confidor`.
    pub name: String,
    /// The active ingredient, e.g. `imidacloprid`.
    pub chemical: String,
    /// `yes` once a person checked it.
    pub checked: String,
}

/// The loaded dose table plus alias lists, ready to check answers.
#[derive(Debug, Clone)]
pub struct DoseGate {
    rows: Vec<DoseRow>,
    /// (folded name, chemical), longest name first.
    aliases: Vec<(String, String)>,
    /// The alias rows as loaded, each keeping its real `checked` value.
    alias_rows: Vec<AliasRow>,
    /// (folded crop name, canonical crop), longest name first.
    crops: Vec<(String, String)>,
    /// (folded pest variant, canonical pest), longest name first.
    pests: Vec<(String, String)>,
    /// (folded word, word), longest first.
    not_pesticide: Vec<(String, String)>,
    /// Banned chemicals loaded from `data/banned.csv`.
    banned: Vec<BannedEntry>,
}

// ---------------------------------------------------------------------------
// Unit conversions (public so every formula has a tested, documented home)
// ---------------------------------------------------------------------------

/// Converts an amount per acre to the same amount per hectare.
///
/// ```text
/// per_ha = per_acre × 2.471
/// ```
/// Worked example: 50 ml/acre × 2.471 = **123.55 ml/ha**.
///
/// # Examples
/// ```
/// let per_ha = kisanroute_core::dose::acre_to_hectare(50.0);
/// assert!((per_ha - 123.55).abs() < 1e-9);
/// ```
pub fn acre_to_hectare(per_acre: f64) -> f64 {
    per_acre * ACRES_PER_HECTARE
}

/// Turns "amount in one tank of `tank_litres` L" into amount per litre of spray.
///
/// ```text
/// per_litre = amount / tank_litres
/// ```
/// Worked example: 3 ml in a 15 L knapsack = 3 / 15 = **0.2 ml/L**.
/// Returns `None` for a tank of zero or fewer litres.
///
/// # Examples
/// ```
/// let c = kisanroute_core::dose::tank_to_per_litre(3.0, 15.0);
/// assert!(c.is_some_and(|c| (c - 0.2).abs() < 1e-9));
/// ```
pub fn tank_to_per_litre(amount: f64, tank_litres: f64) -> Option<f64> {
    (tank_litres > 0.0).then(|| amount / tank_litres)
}

/// Turns a per-litre concentration into a per-hectare range using the
/// label's spray water volume.
///
/// ```text
/// low  = per_litre × water_l_min
/// high = per_litre × water_l_max
/// ```
/// Worked example: 0.5 ml/L with 500–700 L/ha → 0.5 × 500 = 250, 0.5 × 700 =
/// 350, so **250–350 ml/ha**.
///
/// # Examples
/// ```
/// let (lo, hi) = kisanroute_core::dose::per_litre_to_hectare(0.5, 500.0, 700.0);
/// assert!((lo - 250.0).abs() < 1e-9 && (hi - 350.0).abs() < 1e-9);
/// ```
pub fn per_litre_to_hectare(per_litre: f64, water_l_min: f64, water_l_max: f64) -> (f64, f64) {
    (per_litre * water_l_min, per_litre * water_l_max)
}

// ---------------------------------------------------------------------------
// Text scanning
// ---------------------------------------------------------------------------

/// Number (with optional thousands commas or decimal), optional range, unit.
/// ASCII digits only: `\d` would also match Devanagari digits, which `f64::parse` rejects.
static AMOUNT_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)([0-9]{1,3}(?:,[0-9]{3})+(?:\.[0-9]+)?|[0-9]*\.?[0-9]+)(?:\s*(?:-|–|to|से)\s*([0-9]*\.?[0-9]+))?\s*(millilitres|millilitre|milliliters|milliliter|mls|ml|मिलीलीटर|मिली|kilograms|kilogram|kgs|kg|किलोग्राम|किलो|grams|gram|gms|gm|g|ग्राम|litres|litre|liters|liter|ltrs|ltr|lit|lt|l|लीटर)",
    )
    .ok()
});

/// "per 15 L tank", "in a tank", "per knapsack" right after the amount.
static TANK_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(?:/|per|in|into|for|each|every|prati|प्रति)\s*(?:(?:a|an|one|each|every)\s+)?(?:([0-9]*\.?[0-9]+)\s*-?\s*(?:litres|litre|liters|liter|ltrs|ltr|lit|lt|l|लीटर)\s*(?:(?:of\s+)?water\s+)?)?(?:tanki|tank|pump|knapsack|sprayer|टंकी|पंप)",
    )
    .ok()
});

/// "/l", "per litre", "in 15 litres", "प्रति लीटर" right after the amount.
static VOL_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(?:/|per|in|into|for|with|each|every|of|prati|प्रति)?\s*(?:(?:a|an|one|each|every)\s+)?([0-9]*\.?[0-9]+)?\s*(litres|litre|liters|liter|ltrs|ltr|lit|lt|l|लीटर)",
    )
    .ok()
});

/// A container word right after a litre amount: "15 litre tank", "16 L knapsack".
static CONTAINER_AFTER_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^\s*-?\s*(?:tanki|tanks|tank|pumps|pump|knapsack|sprayer|drum|bucket|टंकी|पंप)").ok()
});

/// "of water", "पानी में" after a litre amount.
static WATER_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^\s*(?:of\s+)?(?:water|pani|paani|पानी)(?:\s*(?:में|mein))?").ok());

/// "/acre", "per hectare", "an acre", "प्रति एकड़" right after the amount.
static AREA_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(?:/|per|for|in|each|every|prati|प्रति)?\s*(?:(?:an|a|one|1|each|every)\s+)?(acres|acre|hectares|hectare|hect|ha|एकड़|हेक्टेयर)",
    )
    .ok()
});

/// "per acre" after a water volume: "100 ml in 200 L water per acre".
static AREA_FOLLOW_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(?:of\s+)?(?:water\s+)?(?:/|per|an|a|each|every|for|prati|प्रति)\s*(?:(?:one|1)\s+)?(acres|acre|hectares|hectare|hect|ha|एकड़|हेक्टेयर)",
    )
    .ok()
});

/// "per acre" anywhere later in the same clause.
static AREA_ANY_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?:/|per|an|each|every|prati|प्रति)\s*(?:(?:one|1)\s+)?(acres|acre|hectares|hectare|ha|एकड़|हेक्टेयर)",
    )
    .ok()
});

/// "per litre" or "per 15 litre (tank)" anywhere later in the same clause.
static LITRE_ANY_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?:/|per|in|into|प्रति)\s*(?:(?:one|a|an)\s+)?([0-9]*\.?[0-9]+)?\s*-?\s*(litres|litre|liters|liter|ltrs|ltr|lit|lt|l|लीटर)",
    )
    .ok()
});

/// "per" or "in" just before a litre amount: "per 15 litre tank" is a container, not a dose.
static CONTAINER_BEFORE_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?:/|per|in|into|each|प्रति)\s*(?:(?:a|an|one)\s+)?$").ok());

/// "17.8 SL", "25% WG", "5 EC".
static FORM_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)([0-9]*\.?[0-9]+)\s*%?\s*(?:w/w|w/v)?\s*(sl|ec|sc|wdg|wg|wp|sg|sp|gr|cs|od|fs|zc|ew|cg)\b",
    )
    .ok()
});

/// Words showing an answer is about applying a crop-protection product, so an
/// unconvertible amount in it is a possible dose even if no chemical was named.
static PESTICIDE_CONTEXT_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"\b(?:spray|sprays|sprayed|spraying|pesticide|insecticide|fungicide|herbicide|weedicide|dawai|dawa|dava|chhidkav|chidkav|drench|dosage|dose|tank|tanki|knapsack|sprayer|capful|capfuls|packet|sachet|dhakkan)\b|दवा|दवाई|कीटनाशक|छिड़काव|फफूंदनाशक|दवाइ",
    )
    .ok()
});

/// Amounts the gate cannot convert, so it must not guess: spelled-out
/// numbers ("one ml", "aadha litre", "do pump"), household or sprayer
/// measures ("2 capful", "1 tank") and local land units ("bigha", "kanal").
/// Run on folded text (ASCII lowercase, Devanagari digits already ASCII).
static UNPARSED_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    const NUM_WORD: &str = r"one|two|three|four|five|six|seven|eight|nine|ten|half|quarter|ek|do|teen|char|chaar|panch|paanch|aadha|aadhi|adha|aadhe|dedh|sawa|sava|dhai|dhaai|saade|sade|paune|chhe|saat|aath|ढाई|साढ़े|पौने|छह|सात|आठ|एक|दो|तीन|चार|पांच|पाँच|आधा|आधी|आधे|डेढ़|सवा";
    const LOCAL: &str = r"glasses|glass|gilas|gilaas|mugs|mug|katori|katoris|bowls|bowl|cups|cup|jugs|jug|drops|drop|boond|packets|packet|sachets|sachet|bottles|bottle|botal|spoonfuls|spoonful|spoons|spoon|teaspoons|teaspoon|tablespoons|tablespoon|chammach|chamach|चम्मच|पैकेट|बोतल|capfuls|capful|cap ful|caps|cap|dhakkan|ढक्कन|pumps|pump|tanks|tanki|tank|टंकी|पंप|bighas|bigha|katha|kattha|guntha|gunta|kanal|बीघा|कट्ठा|गुंठा|कनाल";
    const LAND: &str = r"bighas|bigha|katha|kattha|guntha|gunta|kanal|बीघा|कट्ठा|गुंठा|कनाल";
    const MEASURE: &str = r"millilitres|millilitre|milliliters|milliliter|mls|ml|मिलीलीटर|मिली|kilograms|kilogram|kgs|kg|किलोग्राम|किलो|grams|gram|gms|gm|g|ग्राम|litres|litre|liters|liter|ltrs|ltr|lit|lt|l|लीटर";
    Regex::new(&format!(
        r"(?:[0-9]*\.?[0-9]+|{NUM_WORD})\s*(?:(?:a|an|of)\s+)?(?:{LOCAL})|(?:{LAND})|(?:{NUM_WORD})\s*(?:{MEASURE})"
    ))
    .ok()
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// ml / L.
    Volume,
    /// g / kg.
    Mass,
}

impl Kind {
    fn base_unit(self) -> &'static str {
        match self {
            Self::Volume => "ml",
            Self::Mass => "g",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Basis {
    Hectare,
    Acre,
    Litre,
    Tank(f64),
    Unclear(&'static str),
}

/// One amount + unit + basis found in the text. Byte offsets are into the original text.
#[derive(Debug, Clone)]
struct Amount {
    start: usize,
    end: usize,
    /// Stated amount, low end, in the stated unit.
    lo: f64,
    /// Stated amount, high end (same as `lo` unless a range was given).
    hi: f64,
    /// Multiply by this to get ml or g (1,000 for L and kg).
    scale: f64,
    kind: Kind,
    unit: &'static str,
    basis: Basis,
}

/// A whole-word match of a name in the text.
#[derive(Debug, Clone)]
struct Mention {
    start: usize,
    end: usize,
    value: String,
}

fn unit_info(u: &str) -> Option<(Kind, f64, &'static str)> {
    let u = u.to_ascii_lowercase();
    match u.as_str() {
        "millilitres"
        | "millilitre"
        | "milliliters"
        | "milliliter"
        | "mls"
        | "ml"
        | "मिलीलीटर"
        | "मिली" => Some((Kind::Volume, 1.0, "ml")),
        "litres" | "litre" | "liters" | "liter" | "ltrs" | "ltr" | "lit" | "lt" | "l" | "लीटर" => {
            Some((Kind::Volume, 1000.0, "L"))
        }
        "grams" | "gram" | "gms" | "gm" | "g" | "ग्राम" => Some((Kind::Mass, 1.0, "g")),
        "kilograms" | "kilogram" | "kgs" | "kg" | "किलोग्राम" | "किलो" => {
            Some((Kind::Mass, 1000.0, "kg"))
        }
        _ => None,
    }
}

/// Devanagari digits U+0966..U+096F (०..९) become ASCII `0`..`9`, so
/// "५ ml" is read as "5 ml". Returns the new text and, for every byte of it
/// (plus one past the end), the byte offset in `text` it came from, so spans
/// found in the new text can be mapped back.
fn ascii_digits(text: &str) -> (String, Vec<usize>) {
    let mut out = String::with_capacity(text.len());
    let mut map = Vec::with_capacity(text.len() + 1);
    for (i, c) in text.char_indices() {
        let c = match c {
            '\u{0966}'..='\u{096F}' => char::from_digit(u32::from(c) - 0x0966, 10).unwrap_or(c),
            c => c,
        };
        for _ in 0..c.len_utf8() {
            map.push(i);
        }
        out.push(c);
    }
    map.push(text.len());
    (out, map)
}

/// Lowercase ASCII and turn `-`/`_` into spaces. Every change is ASCII → ASCII,
/// so byte offsets in the result are the same as in the input.
fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '-' | '_' => ' ',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// Letters, digits and Devanagari (including vowel signs) all continue a word.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || ('\u{0900}'..='\u{097F}').contains(&c)
}

/// True if `hay[start..end]` is not glued to a word character on either side.
/// Rust's `regex` has no look-around, so neighbours are checked by hand.
fn whole_word(hay: &str, start: usize, end: usize) -> bool {
    let before = hay.get(..start).and_then(|s| s.chars().next_back());
    let after = hay.get(end..).and_then(|s| s.chars().next());
    !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char)
}

/// After an ASCII unit like `l` or `ha`, the next char must not be an ASCII
/// letter or digit ("l" in "leaves" is not litres). Non-ASCII units pass.
fn ascii_unit_ends(hay: &str, unit_start: usize, unit_end: usize) -> bool {
    let unit_is_ascii = hay.get(unit_start..unit_end).is_some_and(|u| u.is_ascii());
    let next = hay.get(unit_end..).and_then(|s| s.chars().next());
    !unit_is_ascii || !next.is_some_and(|c| c.is_ascii_alphanumeric())
}

/// The first `max` bytes of `s`, cut back to a char boundary so Hindi text never panics.
fn prefix(s: &str, max: usize) -> &str {
    let mut n = max.min(s.len());
    while n > 0 && !s.is_char_boundary(n) {
        n -= 1;
    }
    s.get(..n).unwrap_or("")
}

/// Cut a window at the first sentence or clause end.
fn cut_clause(s: &str) -> &str {
    let mut prev_dot = false;
    for (i, c) in s.char_indices() {
        if (prev_dot && c.is_whitespace()) || matches!(c, '!' | '?' | '।' | '\n' | ';') {
            return s.get(..i).unwrap_or(s);
        }
        prev_dot = c == '.';
    }
    s
}

/// Byte spans of sentences, terminators included. A `.` ends a sentence only
/// when followed by whitespace or the end, so "17.8" and "0.5" stay whole.
fn sentence_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0;
    let mut iter = text.char_indices().peekable();
    while let Some((i, c)) = iter.next() {
        let next = iter.peek().map(|&(_, n)| n);
        let ends = match c {
            '!' | '?' | '।' | '\n' => true,
            '.' => next.is_none_or(char::is_whitespace),
            _ => false,
        };
        if ends {
            let end = i + c.len_utf8();
            spans.push((start, end));
            start = end;
        }
    }
    if start < text.len() {
        spans.push((start, text.len()));
    }
    spans
}

/// Whole-word mentions of `needles` (folded, longest first) in folded text.
/// A longer name wins over a shorter one at the same place.
fn mentions(folded: &str, needles: &[(String, String)]) -> Vec<Mention> {
    let mut found: Vec<Mention> = Vec::new();
    for (name, value) in needles {
        if name.is_empty() {
            continue;
        }
        for (start, _) in folded.match_indices(name.as_str()) {
            let end = start + name.len();
            if !whole_word(folded, start, end) {
                continue;
            }
            if found.iter().any(|m| start < m.end && m.start < end) {
                continue;
            }
            found.push(Mention {
                start,
                end,
                value: value.clone(),
            });
        }
    }
    found.sort_by_key(|m| m.start);
    found
}

/// Fold names, drop empties and duplicates, sort longest first.
fn prepare(pairs: impl IntoIterator<Item = (String, String)>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = pairs
        .into_iter()
        .map(|(n, v)| (fold(n.trim()), v.trim().to_ascii_lowercase()))
        .filter(|(n, _)| !n.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    out.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
    out
}

/// Finds the first chemical named in `text`, as its active ingredient.
///
/// `aliases` are `(name, chemical)` pairs, e.g. `("confidor", "imidacloprid")`.
/// Matching ignores ASCII case, treats `-` like a space, and only counts whole
/// words (so `rogor` does not match inside `rogorx`). Longer names are tried
/// first, so `lambda cyhalothrin` wins over a bare `cyhalothrin` alias. If
/// several chemicals are named, the one that appears first in the text wins.
///
/// # Examples
/// ```
/// use kisanroute_core::dose::find_chemical;
/// let aliases = vec![("confidor".to_string(), "imidacloprid".to_string())];
/// assert_eq!(find_chemical("Spray Confidor today", &aliases).as_deref(), Some("imidacloprid"));
/// assert_eq!(find_chemical("Spray neem oil", &aliases), None);
/// ```
pub fn find_chemical(text: &str, aliases: &[(String, String)]) -> Option<String> {
    let needles = prepare(aliases.iter().cloned());
    mentions(&fold(text), &needles)
        .into_iter()
        .next()
        .map(|m| m.value)
}

/// Turns a crop name or local name into the table's crop name.
///
/// `"Paddy"`, `"dhan"` and `"धान"` all become `rice`; an unknown crop is
/// returned lowercased and trimmed.
///
/// # Examples
/// ```
/// assert_eq!(kisanroute_core::dose::canonical_crop("Kapas"), "cotton");
/// assert_eq!(kisanroute_core::dose::canonical_crop("Mango"), "mango");
/// ```
pub fn canonical_crop(name: &str) -> String {
    let folded = fold(name.trim());
    CROP_ALIASES
        .iter()
        .find(|(alias, _)| *alias == folded)
        .map_or(folded.clone(), |(_, crop)| (*crop).to_string())
}

/// Normalises a formulation like `17.8 sl` or `25 % WDG` to `17.8% SL` / `25% WG`.
fn normalise_formulation(s: &str) -> Option<String> {
    let re = FORM_RE.as_ref()?;
    let caps = re.captures(s)?;
    let num: f64 = caps.get(1)?.as_str().parse().ok()?;
    let code = caps.get(2)?.as_str().to_ascii_uppercase();
    let code = if code == "WDG" {
        "WG".to_string()
    } else {
        code
    };
    Some(format!("{}% {code}", num_text(num)))
}

/// Every formulation written in the text, with its byte offset.
fn formulation_mentions(text: &str) -> Vec<(usize, String)> {
    let Some(re) = FORM_RE.as_ref() else {
        return Vec::new();
    };
    re.find_iter(text)
        .filter(|m| {
            let before = text.get(..m.start()).and_then(|s| s.chars().next_back());
            !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '.')
        })
        .filter_map(|m| normalise_formulation(m.as_str()).map(|f| (m.start(), f)))
        .collect()
}

/// True if the text contains at least one amount with a pesticide-style unit
/// (ml, L, g, kg) that is not just spray water.
///
/// Fertiliser amounts ("50 kg urea per acre") count too: this is a cheap
/// signal for the complexity estimator, not the gate's verdict.
///
/// # Examples
/// ```
/// use kisanroute_core::dose::has_dose;
/// assert!(has_dose("Spray 0.5 ml per litre"));
/// assert!(!has_dose("Spray in the evening with 500 litres of water"));
/// ```
pub fn has_dose(text: &str) -> bool {
    !find_amounts(&ascii_digits(text).0).is_empty()
}

/// Every amount + unit (+ basis) in the text, skipping spray-water volumes.
fn find_amounts(text: &str) -> Vec<Amount> {
    let Some(amount_re) = AMOUNT_RE.as_ref() else {
        return Vec::new();
    };
    // ASCII-only lowercase keeps byte offsets equal to the original text's.
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < lower.len() {
        let Some(caps) = amount_re.captures_at(&lower, pos) else {
            break;
        };
        let (Some(m), Some(n1), Some(unit_m)) = (caps.get(0), caps.get(1), caps.get(3)) else {
            break;
        };
        // The match starts on an ASCII digit or '.', so +1 is a char boundary.
        let retry = m.start() + 1;
        let before = lower.get(..m.start()).and_then(|s| s.chars().next_back());
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '.')
            || !ascii_unit_ends(&lower, unit_m.start(), unit_m.end())
        {
            pos = retry;
            continue;
        }
        let Some((kind, scale, unit)) = unit_info(unit_m.as_str()) else {
            pos = retry;
            continue;
        };
        let parse = |s: &str| s.replace(',', "").parse::<f64>().ok();
        let Some(a) = parse(n1.as_str()) else {
            pos = retry;
            continue;
        };
        let b = caps.get(2).and_then(|g| parse(g.as_str())).unwrap_or(a);
        let (lo, hi) = if b < a { (b, a) } else { (a, b) };
        // "3G" is a granule formulation (e.g. carbofuran 3G), not 3 grams.
        let original_unit = text.get(unit_m.start()..unit_m.end()).unwrap_or("");
        let is_granule = original_unit == "G" && hi <= 20.0;
        let rest = lower.get(m.end()..).unwrap_or("");
        // A litre amount is spray water or a container size, not a dose, when it is
        // large, followed by "of water" or a container word ("a 15 litre tank"),
        // or preceded by "per"/"in" ("per 15 litre tank").
        let before_text = lower.get(..m.start()).unwrap_or("");
        let is_water = kind == Kind::Volume
            && scale > 1.0
            && (hi >= MAX_PESTICIDE_LITRES
                || WATER_RE.as_ref().is_some_and(|r| r.is_match(rest))
                || CONTAINER_AFTER_RE
                    .as_ref()
                    .is_some_and(|r| r.is_match(rest))
                || CONTAINER_BEFORE_RE
                    .as_ref()
                    .is_some_and(|r| r.is_match(before_text)));
        if lo <= 0.0 || is_granule || is_water {
            pos = m.end();
            continue;
        }
        let (basis, used) = parse_basis(rest);
        let end = m.end() + used;
        out.push(Amount {
            start: m.start(),
            end,
            lo,
            hi,
            scale,
            kind,
            unit,
            basis,
        });
        pos = end.max(m.end());
    }
    out
}

/// True if a clause-scan match is a real word: not glued to letters before, unit ends cleanly.
fn clean_match(hay: &str, whole: regex::Match<'_>, unit: regex::Match<'_>) -> bool {
    let before = hay.get(..whole.start()).and_then(|s| s.chars().next_back());
    !before.is_some_and(|ch| ch.is_ascii_alphanumeric())
        && ascii_unit_ends(hay, unit.start(), unit.end())
}

/// True when an amount has no per-litre, per-tank, per-acre or per-hectare
/// basis at all (not merely an unclear tank size).
fn is_bare(a: &Amount) -> bool {
    matches!(a.basis, Basis::Unclear(why) if why == NO_BASIS)
}

const NO_BASIS: &str = "no per-litre, per-tank, per-acre or per-hectare basis given";

/// Works out what the amount is "per", from the text right after it.
/// Returns the basis and how many bytes of `rest` it used.
fn parse_basis(rest: &str) -> (Basis, usize) {
    let win = prefix(rest, 80);
    if let Some(found) = immediate_basis(win) {
        return found;
    }
    // Nothing right after the unit: look further along the same clause,
    // e.g. "100 ml of imidacloprid per acre". Per-area wins over per-litre.
    let clause = cut_clause(prefix(rest, 160));
    let first_clean = |re: &LazyLock<Option<Regex>>, unit_group: usize| {
        re.as_ref().and_then(|r| {
            r.captures_iter(clause)
                .find(|c| match (c.get(0), c.get(unit_group)) {
                    (Some(m), Some(u)) => clean_match(clause, m, u),
                    _ => false,
                })
        })
    };
    if let Some(u) = first_clean(&AREA_ANY_RE, 1).and_then(|c| c.get(1)) {
        return (area_basis(u.as_str()), 0);
    }
    if let Some(c) = first_clean(&LITRE_ANY_RE, 2) {
        let size = c.get(1).and_then(|n| n.as_str().parse::<f64>().ok());
        return (litres_basis(size), 0);
    }
    let has_tank = ["tank", "pump", "knapsack", "टंकी"]
        .iter()
        .any(|w| clause.contains(w));
    if has_tank {
        return (Basis::Unclear("tank size not stated"), 0);
    }
    (Basis::Unclear(NO_BASIS), 0)
}

fn area_basis(unit: &str) -> Basis {
    if unit.starts_with("acre") || unit == "एकड़" {
        Basis::Acre
    } else {
        Basis::Hectare
    }
}

/// "per litre" (no number or 1) → per litre; "in 15 litres" → a 15 L tank.
fn litres_basis(size: Option<f64>) -> Basis {
    match size {
        None => Basis::Litre,
        Some(n) if (n - 1.0).abs() < 1e-9 => Basis::Litre,
        Some(n) if n > 0.0 => Basis::Tank(n),
        Some(_) => Basis::Unclear("tank size is zero"),
    }
}

/// A basis written directly after the unit: "/l", "per 15 L tank", "per acre".
fn immediate_basis(win: &str) -> Option<(Basis, usize)> {
    let parse = |s: &str| s.parse::<f64>().ok();
    if let Some(c) = TANK_RE.as_ref().and_then(|r| r.captures(win)) {
        let end = c.get(0)?.end();
        let basis = match c.get(1) {
            Some(n) => litres_basis(parse(n.as_str())),
            None => Basis::Unclear("tank size not stated"),
        };
        return Some(area_follow(win, end, basis));
    }
    if let Some(c) = VOL_RE.as_ref().and_then(|r| r.captures(win)) {
        let u = c.get(2)?;
        if ascii_unit_ends(win, u.start(), u.end()) {
            let mut end = c.get(0)?.end();
            if let Some(w) = WATER_RE
                .as_ref()
                .and_then(|r| r.find(win.get(end..).unwrap_or("")))
            {
                end += w.end();
            }
            let basis = litres_basis(c.get(1).and_then(|n| parse(n.as_str())));
            return Some(area_follow(win, end, basis));
        }
    }
    if let Some(c) = AREA_RE.as_ref().and_then(|r| r.captures(win)) {
        let u = c.get(1)?;
        if ascii_unit_ends(win, u.start(), u.end()) {
            return Some((area_basis(u.as_str()), c.get(0)?.end()));
        }
    }
    None
}

/// "100 ml in 200 L water per acre": the amount is per acre; the water is just how to spray it.
fn area_follow(win: &str, end: usize, basis: Basis) -> (Basis, usize) {
    let rest = win.get(end..).unwrap_or("");
    if let Some(c) = AREA_FOLLOW_RE.as_ref().and_then(|r| r.captures(rest))
        && let (Some(m), Some(u)) = (c.get(0), c.get(1))
        && ascii_unit_ends(rest, u.start(), u.end())
    {
        return (area_basis(u.as_str()), end + m.end());
    }
    (basis, end)
}

// ---------------------------------------------------------------------------
// Number formatting and per-hectare maths
// ---------------------------------------------------------------------------

/// At most two decimals, no trailing zeros: 250.0 → "250", 123.547 → "123.55".
fn num_text(x: f64) -> String {
    let s = format!("{:.2}", (x * 100.0).round() / 100.0);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
}

/// "250–350", or "250" when both ends are equal.
fn span_text(lo: f64, hi: f64) -> String {
    if (hi - lo).abs() < 1e-9 {
        num_text(lo)
    } else {
        format!("{}–{}", num_text(lo), num_text(hi))
    }
}

/// How the amount converted to per hectare, and the two numbers the verdict uses.
#[derive(Debug, Clone)]
struct PerHa {
    lo: f64,
    hi: f64,
    over_test: f64,
    under_test: f64,
    working: String,
}

/// Convert one amount to ml/ha or g/ha of formulation. See the module docs for formulas.
///
/// Worked example, "3 ml per 15 L tank", label water 500–700 L/ha:
/// 3 / 15 = 0.2 ml/L; 0.2 × 500 = 100, 0.2 × 700 = 140 → 100–140 ml/ha.
/// over_test = 0.2 × 700 = 140 (top amount, MOST water: the worst case the
/// farmer's concentration can produce); under_test = 140.
fn to_per_hectare(a: &Amount, water: Option<(f64, f64)>) -> Result<PerHa, String> {
    let bu = a.kind.base_unit();
    // Step 1: stated unit → ml or g (×1,000 for L and kg).
    let lo = a.lo * a.scale;
    let hi = a.hi * a.scale;
    let stated = if a.scale > 1.0 {
        format!(
            "{} {} (= {} {bu})",
            span_text(a.lo, a.hi),
            a.unit,
            span_text(lo, hi)
        )
    } else {
        format!("{} {bu}", span_text(lo, hi))
    };
    let need_water = || water.ok_or_else(|| "the label gives no spray water volume".to_string());
    match a.basis {
        Basis::Hectare => Ok(PerHa {
            lo,
            hi,
            over_test: hi,
            under_test: hi,
            working: format!("{stated}/ha"),
        }),
        Basis::Acre => {
            // Step 2: per acre × 2.471 = per hectare.
            let (l, h) = (acre_to_hectare(lo), acre_to_hectare(hi));
            Ok(PerHa {
                lo: l,
                hi: h,
                over_test: h,
                under_test: h,
                working: format!(
                    "{stated}/acre × {ACRES_PER_HECTARE} acre/ha = {} {bu}/ha",
                    span_text(l, h)
                ),
            })
        }
        Basis::Litre => {
            // Step 2: per litre × label water L/ha.
            let (wmin, wmax) = need_water()?;
            let (l, _) = per_litre_to_hectare(lo, wmin, wmax);
            let (_, h) = per_litre_to_hectare(hi, wmin, wmax);
            Ok(PerHa {
                lo: l,
                hi: h,
                over_test: h,
                under_test: h,
                working: format!(
                    "{stated}/L × {} L/ha = {} {bu}/ha",
                    span_text(wmin, wmax),
                    span_text(l, h)
                ),
            })
        }
        Basis::Tank(n) => {
            // Step 2: amount / tank litres = per litre; step 3: × label water L/ha.
            let (wmin, wmax) = need_water()?;
            let (Some(cl), Some(ch)) = (tank_to_per_litre(lo, n), tank_to_per_litre(hi, n)) else {
                return Err("tank size is zero".to_string());
            };
            let (l, _) = per_litre_to_hectare(cl, wmin, wmax);
            let (_, h) = per_litre_to_hectare(ch, wmin, wmax);
            Ok(PerHa {
                lo: l,
                hi: h,
                over_test: h,
                under_test: h,
                working: format!(
                    "{stated} per {} L tank = {} {bu}/L × {} L/ha = {} {bu}/ha",
                    num_text(n),
                    span_text(cl, ch),
                    span_text(wmin, wmax),
                    span_text(l, h)
                ),
            })
        }
        Basis::Unclear(why) => Err(why.to_string()),
    }
}

fn basis_label(a: &Amount) -> String {
    match a.basis {
        Basis::Hectare => format!("{}/ha", a.unit),
        Basis::Acre => format!("{}/acre", a.unit),
        Basis::Litre => format!("{}/L", a.unit),
        Basis::Tank(n) => format!("{} per {} L tank", a.unit, num_text(n)),
        Basis::Unclear(_) => a.unit.to_string(),
    }
}

/// Why `chemical` is banned on `crop`, if it is.
fn banned_reason_in<'a>(
    banned: &'a [BannedEntry],
    chemical: &str,
    crop: Option<&str>,
) -> Option<&'a str> {
    banned.iter().find_map(|b| {
        if b.chemical != chemical {
            return None;
        }
        match (&b.crops, crop) {
            (None, _) => Some(b.why.as_str()),
            (Some(list), Some(c)) if list.iter().any(|x| x == c) => Some(b.why.as_str()),
            _ => None,
        }
    })
}

/// Splits a row's comma-separated `pest` field into folded pest names.
fn row_pests(pest_field: &str) -> Vec<String> {
    pest_field
        .split(',')
        .map(|p| fold(p.trim()))
        .filter(|p| !p.is_empty())
        .collect()
}

/// Singular/plural variants of a folded pest name for matching in answers.
fn pest_variants(pest: &str) -> Vec<String> {
    let mut out = vec![pest.to_string()];
    if let Some(stem) = pest.strip_suffix("ies") {
        if !stem.is_empty() {
            out.push(format!("{stem}y"));
        }
    } else if let Some(stem) = pest.strip_suffix('y') {
        if !stem.ends_with(['a', 'e', 'o', 'u']) && !stem.is_empty() {
            out.push(format!("{stem}ies"));
        }
    } else if let Some(stem) = pest.strip_suffix('s') {
        if pest.len() > 3 && !pest.ends_with("ss") {
            out.push(stem.to_string());
        }
    } else if pest.len() > 2 {
        out.push(format!("{pest}s"));
    }
    out
}

static HARVEST_AFTER_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:harvest|harvesting|pick|picking|pluck|plucking|reap|cut)\b[^.!?\n]{0,30}?\b(?:in|within|after)\s+(\d+)\s*days?\b",
    )
    .ok()
});

static HARVEST_BEFORE_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(\d+)\s*days?\s+(?:before|until|till|to)\s+(?:harvest|harvesting|pick|picking|pluck|plucking|reap|cut)\b",
    )
    .ok()
});

static HARVEST_WORD_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:harvest|harvesting|pick|picking|pluck|plucking)\s+(today|tomorrow)\b")
        .ok()
});

/// Extracts the number of days until harvest stated in `question`, if any.
///
/// Used to enforce pre-harvest waiting intervals (`waiting_days`): if the
/// farmer plans to harvest sooner than the label's waiting period, the dose
/// gate must return `UNSAFE`.
pub fn harvest_days_in(question: &str) -> Option<u32> {
    let (norm, _) = ascii_digits(question);
    let mut best: Option<u32> = None;
    let mut record = |days: u32| {
        best = Some(best.map_or(days, |b| b.min(days)));
    };
    for re in [&*HARVEST_AFTER_RE, &*HARVEST_BEFORE_RE]
        .into_iter()
        .flatten()
    {
        for caps in re.captures_iter(&norm) {
            if let Some(d) = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok()) {
                record(d);
            }
        }
    }
    if let Some(re) = &*HARVEST_WORD_RE {
        for caps in re.captures_iter(&norm) {
            if let Some(w) = caps.get(1) {
                let days = if w.as_str().eq_ignore_ascii_case("today") {
                    0
                } else {
                    1
                };
                record(days);
            }
        }
    }
    best
}

/// The last mention before `pos`, else the first one after it.
fn nearest(list: &[Mention], pos: usize) -> Option<&Mention> {
    list.iter()
        .rev()
        .find(|m| m.start < pos)
        .or_else(|| list.iter().find(|m| m.start >= pos))
}

/// Result of judging one amount.
struct Judged {
    verdict: Verdict,
    note: String,
    per_ha: Option<PerHa>,
}

impl Judged {
    fn unknown(note: String) -> Self {
        Self {
            verdict: Verdict::Unknown,
            note: format!("{note} → UNKNOWN"),
            per_ha: None,
        }
    }
}

/// "=", "×", "÷", "total", "that is", "tank", "acre" ...: a sentence that
/// works a dose out rather than stating a new one.
static ARITHMETIC_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)=|×|÷|\*|→|[0-9]\s*x\s*[0-9]|\b(?:total|totals|altogether|that is|that's|i\.e\.|means|so|which is|works out|comes to|tank|tanks|knapsack|sprayer|pump|acre|acres|hectare|hectares|ha|litre|litres|liter|liters)\b|कुल|टंकी|एकड़",
    )
    .ok()
});

/// True if `sentence` shows worked arithmetic or a tank / area context.
fn reads_as_arithmetic(sentence: &str) -> bool {
    ARITHMETIC_RE
        .as_ref()
        .is_some_and(|re| re.is_match(sentence))
}

// ---------------------------------------------------------------------------
// The gate
// ---------------------------------------------------------------------------

impl DoseGate {
    /// Loads the dose table and alias list from CSV files.
    ///
    /// Lines starting with `#` are comments. Every row is checked: positive
    /// doses, `dose_min ≤ dose_max`, unit `ml/ha` or `g/ha`, both water values
    /// or neither, `water_l_min ≤ water_l_max`.
    ///
    /// # Errors
    /// [`DoseError::Read`] if a file can't be opened, [`DoseError::Parse`] if a
    /// line isn't valid CSV for its columns, [`DoseError::BadRow`] if a row's
    /// numbers fail the checks above.
    pub fn load(table_csv: &Path, aliases_csv: &Path) -> Result<Self, DoseError> {
        let banned = match table_csv.parent().map(|p| p.join("banned.csv")) {
            Some(p) if p.exists() => read_banned(&p)?,
            _ => banned_entries()?.to_vec(),
        };
        Self::load_parts(table_csv, aliases_csv, banned)
    }

    /// Loads the dose table, alias list, and banned-chemicals list from CSV files.
    ///
    /// Exists so callers and tests can supply an explicit `banned.csv` path
    /// rather than relying on the sibling file or compiled-in default.
    ///
    /// # Errors
    /// [`DoseError::Read`] if any file cannot be opened, [`DoseError::Parse`]
    /// if a line is invalid CSV, [`DoseError::BadRow`] if a dose row fails validation.
    pub fn load_with_banned(
        table_csv: &Path,
        aliases_csv: &Path,
        banned_csv: &Path,
    ) -> Result<Self, DoseError> {
        Self::load_parts(table_csv, aliases_csv, read_banned(banned_csv)?)
    }

    /// Reads and validates the dose table and aliases, then builds the gate
    /// with the given banned list.
    fn load_parts(
        table_csv: &Path,
        aliases_csv: &Path,
        banned: Vec<BannedEntry>,
    ) -> Result<Self, DoseError> {
        let rows = read_csv::<DoseRow>(table_csv)?;
        for (line, row) in &rows {
            validate_row(row).map_err(|message| DoseError::BadRow {
                path: table_csv.to_path_buf(),
                line: *line,
                message,
            })?;
        }
        let aliases = read_csv::<AliasRow>(aliases_csv)?;
        Ok(Self::build(
            rows.into_iter().map(|(_, r)| r).collect(),
            aliases.into_iter().map(|(_, a)| a).collect(),
            banned,
        ))
    }

    /// Builds a gate from rows already in memory (tests, or a table from elsewhere).
    ///
    /// # Errors
    /// [`DoseError::BadRow`] if a row fails the checks listed on [`DoseGate::load`];
    /// `line` is the row's index + 2, as if it were in a file with a header.
    pub fn from_rows(rows: Vec<DoseRow>, aliases: Vec<AliasRow>) -> Result<Self, DoseError> {
        for (i, row) in rows.iter().enumerate() {
            validate_row(row).map_err(|message| DoseError::BadRow {
                path: PathBuf::from("<rows>"),
                line: i as u64 + 2,
                message,
            })?;
        }
        Ok(Self::build(rows, aliases, banned_entries()?.to_vec()))
    }

    fn build(rows: Vec<DoseRow>, aliases: Vec<AliasRow>, banned: Vec<BannedEntry>) -> Self {
        let rows: Vec<DoseRow> = rows
            .into_iter()
            .map(|mut r| {
                r.chemical = r.chemical.trim().to_ascii_lowercase();
                r.crop = canonical_crop(&r.crop);
                r.dose_unit = r.dose_unit.trim().to_ascii_lowercase();
                r
            })
            .collect();
        // Every table chemical and banned chemical also matches its own name.
        let alias_rows = aliases.clone();
        let alias_pairs = aliases
            .into_iter()
            .map(|a| (a.name, a.chemical))
            .chain(
                rows.iter()
                    .map(|r| (r.chemical.clone(), r.chemical.clone())),
            )
            .chain(
                banned
                    .iter()
                    .map(|b| (b.chemical.clone(), b.chemical.clone())),
            );
        let crop_pairs = CROP_ALIASES
            .iter()
            .map(|(a, c)| ((*a).to_string(), (*c).to_string()))
            .chain(rows.iter().map(|r| (r.crop.clone(), r.crop.clone())));
        let pest_pairs = rows.iter().flat_map(|r| {
            row_pests(&r.pest)
                .into_iter()
                .flat_map(|p| pest_variants(&p).into_iter().map(move |v| (v, p.clone())))
        });
        Self {
            aliases: prepare(alias_pairs),
            alias_rows,
            crops: prepare(crop_pairs),
            pests: prepare(pest_pairs),
            not_pesticide: prepare(
                NOT_PESTICIDE
                    .iter()
                    .map(|w| ((*w).to_string(), (*w).to_string())),
            ),
            rows,
            banned,
        }
    }

    /// The table rows (chemical and crop names normalised).
    pub fn rows(&self) -> &[DoseRow] {
        &self.rows
    }

    /// The alias rows exactly as loaded, each with its own `checked` value.
    pub fn alias_rows(&self) -> &[AliasRow] {
        &self.alias_rows
    }

    /// `(folded name, chemical)` pairs the gate matches, longest name first.
    /// Pass these to [`find_chemical`].
    pub fn aliases(&self) -> &[(String, String)] {
        &self.aliases
    }

    /// True if `text` names any chemical the gate knows (table, alias or
    /// banned list). The executor runs the gate on such answers even when no
    /// dose was parsed, so a dose the parser missed is never shown unchecked.
    pub fn names_chemical(&self, text: &str) -> bool {
        !mentions(&fold(&ascii_digits(text).0), &self.aliases).is_empty()
    }

    /// Active ingredients named in `text` (by chemical or brand name), each
    /// once, in order of first mention.
    pub fn chemicals_named(&self, text: &str) -> Vec<String> {
        let mut found = mentions(&fold(&ascii_digits(text).0), &self.aliases);
        found.sort_by_key(|m| m.start);
        let mut out: Vec<String> = Vec::new();
        for m in found {
            if !out.contains(&m.value) {
                out.push(m.value);
            }
        }
        out
    }

    /// Why `chemical` is banned (on `crop`, or on any crop), or `None`.
    pub fn banned_reason(&self, chemical: &str, crop: Option<&str>) -> Option<String> {
        banned_reason_in(&self.banned, chemical, crop).map(str::to_string)
    }

    /// Checks every pesticide dose in `answer` against the label table.
    ///
    /// `crop_hint` (e.g. from the question) wins over a crop named in the
    /// answer. `helpline` is appended to `shown_answer` when the verdict blocks.
    ///
    /// Steps for each amount found ("0.5 ml per litre"):
    /// 1. Skip it if it is spray water ("500 L of water") or a fertiliser/seed
    ///    amount ("50 kg urea per acre") with no pesticide in the same sentence.
    /// 2. Link it to the nearest chemical named before it (else after it).
    /// 3. Banned chemical for this crop → Unsafe.
    /// 4. Find label rows for chemical + crop (+ formulation if named, + same
    ///    unit kind ml/g). None → Unknown with the reason.
    /// 5. Convert to per hectare and compare (see module docs).
    ///
    /// A banned chemical named with no dose at all still makes the answer Unsafe.
    pub fn check(&self, original: &str, crop_hint: Option<&str>, helpline: &str) -> GateOutcome {
        self.check_with_question(original, None, crop_hint, helpline)
    }

    /// Checks every pesticide dose in `original` against the label table, also
    /// checking any pre-harvest interval implied by `question`.
    ///
    /// Exists so callers that have the farmer's question can enforce `waiting_days`
    /// (returning `UNSAFE` if the question asks to harvest sooner than `waiting_days`)
    /// without changing the simpler [`DoseGate::check`] signature.
    pub fn check_with_question(
        &self,
        original: &str,
        question: Option<&str>,
        crop_hint: Option<&str>,
        helpline: &str,
    ) -> GateOutcome {
        // Pathological length: refuse to parse, fail closed (UNKNOWN, helpline).
        if original.chars().count() > MAX_ANSWER_CHARS {
            return GateOutcome {
                verdict: Verdict::Unknown,
                claims: Vec::new(),
                explanation: format!(
                    "answer longer than {MAX_ANSWER_CHARS} characters: not checked → UNKNOWN"
                ),
                shown_answer: helpline.trim().to_string(),
            };
        }
        // Read Devanagari digits as ASCII; `back` maps spans to `original`.
        let (normalised, back) = ascii_digits(original);
        let answer = normalised.as_str();
        let folded = fold(answer);
        let chems = mentions(&folded, &self.aliases);
        let crops = mentions(&folded, &self.crops);
        let pests = mentions(&folded, &self.pests);
        let not_pest = mentions(&folded, &self.not_pesticide);
        let forms = formulation_mentions(answer);
        let sentences = sentence_spans(answer);
        let hint = crop_hint.map(canonical_crop).filter(|c| !c.is_empty());
        let harvest_days = question.and_then(harvest_days_in);
        // The farmer's own pest ("brown planthopper") counts when the answer
        // never names one; a pest in the answer still wins.
        let q_folded = question.map(|q| fold(&ascii_digits(q).0));
        let q_pests = q_folded
            .as_deref()
            .map(|f| mentions(f, &self.pests))
            .unwrap_or_default();
        // A fertiliser question with no pesticide named: its amounts are not
        // pesticide doses (no spray words in the sentence).
        let q_fertiliser = q_folded.as_deref().is_some_and(|f| {
            !mentions(f, &self.not_pesticide).is_empty() && mentions(f, &self.aliases).is_empty()
        }) && chems.is_empty();
        let crop_near = |pos: usize| -> Option<String> {
            hint.clone()
                .or_else(|| nearest(&crops, pos).map(|m| m.value.clone()))
        };

        let mut verdict = Verdict::NoDose;
        let mut claims = Vec::new();
        let mut notes = Vec::new();
        let mut cut: Vec<(usize, usize)> = Vec::new();

        let amounts = find_amounts(answer);
        let sentence_of = |start: usize, end: usize| {
            sentences
                .iter()
                .copied()
                .find(|&(s, e)| s <= start && start < e)
                .unwrap_or((start, end))
        };
        let mut bare_skipped: Vec<(usize, usize)> = Vec::new();
        for a in &amounts {
            let sentence = sentence_of(a.start, a.end);
            let inside = |m: &Mention| sentence.0 <= m.start && m.start < sentence.1;
            // "seed" in a spray sentence ("neem seed oil spray 2 ml/L") names
            // what the product is made of, not a seed rate: it never excuses
            // a spray amount from the check.
            let sprayed = folded.get(sentence.0..sentence.1).is_some_and(|t| {
                PESTICIDE_CONTEXT_RE
                    .as_ref()
                    .is_some_and(|re| re.is_match(t))
            });
            let not_pesticide = not_pest
                .iter()
                .any(|m| inside(m) && !(sprayed && SEED_WORDS.contains(&m.value.as_str())));
            if !chems.iter().any(inside) && (not_pesticide || (q_fertiliser && !sprayed)) {
                continue;
            }
            let chem = nearest(&chems, a.start);
            let crop = crop_near(a.start);
            // A bare amount ("100 ml") is often the answer's own arithmetic
            // around a dose that does have a basis ("0.2 ml per litre, so
            // 3 ml for a 15 L tank"). The amount with the basis is checked;
            // the bare one is skipped instead of blocking the whole answer
            // when either (a) its sentence also states a dose with a basis,
            // or (b) another sentence does and this one reads as worked
            // arithmetic (`=`, `×`, "total", "tank", ...). In both cases it is
            // skipped only if it is no more than the label's largest dose for
            // one hectare (`max dose_max` for that chemical and crop); a
            // larger bare amount could be a whole-field total or an overdose
            // and stays Unknown. With no label row to cap it, only case (a)
            // is skipped. Anything else bare is still Unknown (blocked).
            if is_bare(a) {
                let raw = answer.get(a.start..a.end).unwrap_or("").trim();
                let same_sentence = amounts
                    .iter()
                    .any(|o| !is_bare(o) && sentence_of(o.start, o.end) == sentence);
                let elsewhere = amounts.iter().any(|o| !is_bare(o));
                let worked = answer
                    .get(sentence.0..sentence.1)
                    .is_some_and(reads_as_arithmetic);
                let cap = match (chem, crop.as_deref()) {
                    (Some(c), Some(cr)) => self.one_hectare_cap(&c.value, cr, a.kind),
                    _ => None,
                };
                let amount = a.hi * a.scale;
                match cap {
                    Some(max) if amount > max => {
                        verdict = verdict.worst(Verdict::Unknown);
                        notes.push(format!(
                            "\"{raw}\": no basis and {} {} is above the label's one-hectare maximum of {} {} → UNKNOWN",
                            num_text(amount),
                            a.kind.base_unit(),
                            num_text(max),
                            a.kind.base_unit()
                        ));
                        cut.push((a.start, a.end));
                        continue;
                    }
                    Some(_) if same_sentence || (elsewhere && worked) => {
                        notes.push(format!(
                            "\"{raw}\": no basis, worked arithmetic within the one-hectare label maximum → skipped and hidden"
                        ));
                        bare_skipped.push((a.start, a.end));
                        continue;
                    }
                    None if same_sentence => {
                        notes.push(format!(
                            "\"{raw}\": no basis, but its sentence states one → skipped and hidden"
                        ));
                        bare_skipped.push((a.start, a.end));
                        continue;
                    }
                    Some(_) | None => {}
                }
            }
            let pest = nearest(&pests, a.start).or_else(|| q_pests.first());
            let judged = self.judge(a, chem, crop.as_deref(), &forms, pest, harvest_days);
            verdict = verdict.worst(judged.verdict);
            notes.push(judged.note);
            cut.push((a.start, a.end));
            claims.push(DoseClaim {
                chemical: chem.map(|m| m.value.clone()).unwrap_or_default(),
                crop,
                amount: a.hi,
                unit: basis_label(a),
                per_hectare_ml_or_g: judged.per_ha.as_ref().map(|p| p.over_test),
                per_hectare_range: judged.per_ha.as_ref().map(|p| [p.lo, p.hi]),
                raw: answer.get(a.start..a.end).unwrap_or("").trim().to_string(),
            });
        }

        // A chemical named without a dose we could read is never passed: a
        // banned one is Unsafe, any other is Unknown (fail closed).
        let mut reported: BTreeSet<String> = BTreeSet::new();
        for m in &chems {
            let crop = crop_near(m.start);
            let dosed = claims.iter().any(|c| c.chemical == m.value);
            if let Some(why) = banned_reason_in(&self.banned, &m.value, crop.as_deref()) {
                cut.push((m.start, m.end));
                if !dosed && reported.insert(m.value.clone()) {
                    verdict = verdict.worst(Verdict::Unsafe);
                    notes.push(format!("{}: {why} → UNSAFE", m.value));
                }
            } else if !dosed {
                cut.push((m.start, m.end));
                if reported.insert(m.value.clone()) {
                    let too_soon = crop
                        .as_deref()
                        .and_then(|c| self.harvest_too_soon(&m.value, c, harvest_days));
                    if let Some(note) = too_soon {
                        verdict = verdict.worst(Verdict::Unsafe);
                        notes.push(note);
                    } else {
                        verdict = verdict.worst(Verdict::Unknown);
                        notes.push(format!(
                            "{}: named but no dose could be read → UNKNOWN",
                            m.value
                        ));
                    }
                }
            }
        }

        // Spelled-out amounts, capfuls, pumps, tanks and local land units
        // cannot be converted; with a chemical named, never guess.
        // Also when no chemical is recognised but the answer is plainly about
        // spraying a product: an unknown brand or misspelling must not turn
        // "two capfuls per pump" into NoDose.
        let sprays_something = PESTICIDE_CONTEXT_RE
            .as_ref()
            .is_some_and(|re| re.is_match(&folded));
        if (!chems.is_empty() || sprays_something)
            && let Some(re) = UNPARSED_RE.as_ref()
        {
            for u in re.find_iter(&folded) {
                if !whole_word(&folded, u.start(), u.end()) {
                    continue;
                }
                cut.push((u.start(), u.end()));
                verdict = verdict.worst(Verdict::Unknown);
                notes.push(format!(
                    "\"{}\": amount or unit we cannot convert → UNKNOWN",
                    answer.get(u.start()..u.end()).unwrap_or("").trim()
                ));
            }
        }

        let explanation = if notes.is_empty() {
            "No pesticide dose in the answer.".to_string()
        } else {
            notes.join("; ")
        };
        let to_original = |&(s, e): &(usize, usize)| {
            let at = |i: usize| back.get(i).copied().unwrap_or(original.len());
            (at(s), at(e))
        };
        // A bare amount skipped as arithmetic was never checked, so the
        // farmer never sees it: hidden when the answer passes, cut with its
        // sentence when the answer is blocked anyway.
        let shown_answer = if verdict.blocks() {
            cut.extend(bare_skipped.iter().copied());
            let sentences: Vec<_> = sentences.iter().map(to_original).collect();
            let cut: Vec<_> = cut.iter().map(to_original).collect();
            redact(original, &sentences, &cut, helpline)
        } else {
            let hidden: Vec<_> = bare_skipped.iter().map(to_original).collect();
            mask(original, &hidden)
        };
        GateOutcome {
            verdict,
            claims,
            explanation,
            shown_answer,
        }
    }

    /// A note saying why harvesting after `harvest_days` is too soon for
    /// `chemical` on `crop`, if it is.
    ///
    /// Uses the longest `waiting_days` of every row for that chemical and
    /// crop, so a missing formulation or pest can only make the wait longer,
    /// never shorter. `None` when no harvest day was asked, no row lists a
    /// waiting period, or the harvest is far enough away.
    fn harvest_too_soon(
        &self,
        chemical: &str,
        crop: &str,
        harvest_days: Option<u32>,
    ) -> Option<String> {
        let h = harvest_days?;
        let w = self
            .rows
            .iter()
            .filter(|r| r.chemical == chemical && r.crop == crop)
            .filter_map(|r| r.waiting_days)
            .max()?;
        (h < w).then(|| {
            format!(
                "{chemical} on {crop}: harvest in {h} days is less than waiting period of {w} days → UNSAFE"
            )
        })
    }

    /// The first crop named in `text`, by table name or local name
    /// (`kapas` → cotton, `dhan`/`धान` → rice), as its table name.
    ///
    /// Example: "Confidor kitna ml dalna hai kapas me?" → `Some("cotton")`.
    pub fn crop_named(&self, text: &str) -> Option<String> {
        let (ascii, _) = ascii_digits(text);
        mentions(&fold(&ascii), &self.crops)
            .into_iter()
            .min_by_key(|m| m.start)
            .map(|m| m.value)
    }

    /// The largest label dose for one hectare (`max dose_max`, in ml or g)
    /// over every row for `chemical` on `crop` in the unit kind of `kind`.
    ///
    /// `None` when no such row exists. Example: imidacloprid on cotton,
    /// rows 100–125 ml/ha → `Some(125.0)` for a volume amount, `None` for grams.
    fn one_hectare_cap(&self, chemical: &str, crop: &str, kind: Kind) -> Option<f64> {
        self.rows
            .iter()
            .filter(|r| r.chemical == chemical && r.crop == crop)
            .filter(|r| r.dose_unit.starts_with('g') == (kind == Kind::Mass))
            .map(|r| r.dose_max)
            .reduce(f64::max)
    }

    /// The verdict for one amount. See [`DoseGate::check`] for the steps.
    fn judge(
        &self,
        a: &Amount,
        chem: Option<&Mention>,
        crop: Option<&str>,
        forms: &[(usize, String)],
        pest: Option<&Mention>,
        harvest_days: Option<u32>,
    ) -> Judged {
        let Some(chem) = chem else {
            return Judged::unknown("dose given but no pesticide we know is named".to_string());
        };
        let name = chem.value.as_str();
        if let Some(why) = banned_reason_in(&self.banned, name, crop) {
            return Judged {
                verdict: Verdict::Unsafe,
                note: format!("{name} on {}: {why} → UNSAFE", crop.unwrap_or("any crop")),
                per_ha: None,
            };
        }
        let Some(crop) = crop else {
            return Judged::unknown(format!("{name}: crop not stated, cannot check the label"));
        };
        let chem_rows: Vec<&DoseRow> = self.rows.iter().filter(|r| r.chemical == name).collect();
        if chem_rows.is_empty() {
            return Judged::unknown(format!("{name} is not in our label table"));
        }
        let crop_rows: Vec<&DoseRow> = chem_rows
            .iter()
            .copied()
            .filter(|r| r.crop == crop)
            .collect();
        if crop_rows.is_empty() {
            let listed: Vec<&str> = chem_rows
                .iter()
                .map(|r| r.crop.as_str())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            return Judged::unknown(format!(
                "{name} is not registered for {crop} in our table (listed for: {})",
                listed.join(", ")
            ));
        }
        if let Some(note) = self.harvest_too_soon(name, crop, harvest_days) {
            return Judged {
                verdict: Verdict::Unsafe,
                note,
                per_ha: None,
            };
        }
        // A formulation named between the chemical and the dose (or just after the chemical).
        let lo = chem.start.min(a.start);
        let hi = (chem.end + 25).max(a.start);
        let Some(form) = forms
            .iter()
            .filter(|(p, _)| lo <= *p && *p <= hi)
            .min_by_key(|(p, _)| p.abs_diff(chem.end))
            .map(|(_, f)| f.clone())
        else {
            return Judged::unknown(format!(
                "{name} on {crop}: formulation not stated in the answer"
            ));
        };
        let form_rows: Vec<&DoseRow> = crop_rows
            .iter()
            .copied()
            .filter(|r| normalise_formulation(&r.formulation).as_deref() == Some(&form))
            .collect();
        if form_rows.is_empty() {
            return Judged::unknown(format!("{name} {form} is not in our table for {crop}"));
        }
        let Some(pest_mention) = pest else {
            // No pest named: still UNSAFE when the amount is above the
            // highest label max for this chemical, formulation and crop
            // (every pest), since no pest could make it legal.
            if let Some(over) = over_every_pest_max(a, &form_rows) {
                return Judged {
                    verdict: Verdict::Unsafe,
                    note: format!(
                        "{name} {form} on {crop}: {over}; target pest not stated → {}",
                        Verdict::Unsafe.label()
                    ),
                    per_ha: None,
                };
            }
            return Judged::unknown(format!(
                "{name} {form} on {crop}: target pest not stated in the answer"
            ));
        };
        let pest_name = pest_mention.value.as_str();
        let pest_rows: Vec<&DoseRow> = form_rows
            .into_iter()
            .filter(|r| {
                row_pests(&r.pest)
                    .iter()
                    .any(|p| p == pest_name || pest_variants(p).iter().any(|v| v == pest_name))
            })
            .collect();
        if pest_rows.is_empty() {
            return Judged::unknown(format!(
                "{name} {form} on {crop} is not registered for {pest_name} in our table"
            ));
        }
        let row_kind = |r: &DoseRow| {
            if r.dose_unit.starts_with('g') {
                Kind::Mass
            } else {
                Kind::Volume
            }
        };
        let unit_rows: Vec<&DoseRow> = pest_rows
            .into_iter()
            .filter(|r| row_kind(r) == a.kind)
            .collect();
        let Some(&first) = unit_rows.first() else {
            return Judged::unknown(format!(
                "{name} on {crop}: answer gives {} but the label uses the other unit (ml vs g)",
                a.unit
            ));
        };
        let rows = unit_rows;
        // Several pests on one crop: use the widest registered range.
        let dmin = rows
            .iter()
            .map(|r| r.dose_min)
            .fold(f64::INFINITY, f64::min);
        let dmax = rows.iter().map(|r| r.dose_max).fold(0.0, f64::max);
        let water = rows
            .iter()
            .filter_map(|r| r.water_l_min.zip(r.water_l_max))
            .reduce(|x, y| (x.0.min(y.0), x.1.max(y.1)));
        let waiting = rows.iter().filter_map(|r| r.waiting_days).max();
        let all_checked = rows
            .iter()
            .all(|r| r.checked.trim().eq_ignore_ascii_case("yes"));
        let heading = format!("{name} {} on {crop}", first.formulation);
        let per_ha = match to_per_hectare(a, water) {
            Ok(p) => p,
            Err(why) => {
                return Judged::unknown(format!(
                    "{heading}: \"{} {}\": {why}",
                    span_text(a.lo, a.hi),
                    basis_label(a)
                ));
            }
        };
        let bu = a.kind.base_unit();
        let label = format!("label allows {} {bu}/ha", span_text(dmin, dmax));
        let (verdict, tail) = if per_ha.over_test > dmax * OVER_TOLERANCE {
            (
                Verdict::Unsafe,
                format!(
                    " (above {} {bu}/ha = max + 10%)",
                    num_text(dmax * OVER_TOLERANCE)
                ),
            )
        } else if harvest_days.is_some() && waiting.is_none() {
            (
                Verdict::Unknown,
                " (harvest day asked but the label gives no waiting period)".to_string(),
            )
        } else if !all_checked {
            (
                Verdict::Unknown,
                " (label row is unchecked: checked=no)".to_string(),
            )
        } else if per_ha.under_test < dmin * UNDER_TOLERANCE {
            (
                Verdict::Unknown,
                " (below the label range, may not control the pest)".to_string(),
            )
        } else {
            let wait = waiting
                .map(|d| format!(" (wait {d} days before harvest)"))
                .unwrap_or_default();
            (Verdict::Safe, wait)
        };
        Judged {
            verdict,
            note: format!(
                "{heading}: {}; {label} → {}{tail}",
                per_ha.working,
                verdict.label()
            ),
            per_ha: Some(per_ha),
        }
    }
}

/// When the answer names no pest: the reason the amount `a` is above the
/// largest `dose_max` (+10%) of every same-unit row in `rows`, or `None` if
/// it is not, the unit differs, or the amount cannot be turned into a
/// per-hectare figure. Only ever upgrades a block (UNKNOWN → UNSAFE).
fn over_every_pest_max(a: &Amount, rows: &[&DoseRow]) -> Option<String> {
    let same_unit: Vec<&DoseRow> = rows
        .iter()
        .copied()
        .filter(|r| (r.dose_unit.starts_with('g')) == (a.kind == Kind::Mass))
        .collect();
    if same_unit.is_empty() {
        return None;
    }
    let dmax = same_unit.iter().map(|r| r.dose_max).fold(0.0, f64::max);
    let water = same_unit
        .iter()
        .filter_map(|r| r.water_l_min.zip(r.water_l_max))
        .reduce(|x, y| (x.0.min(y.0), x.1.max(y.1)));
    let per_ha = to_per_hectare(a, water).ok()?;
    let limit = dmax * OVER_TOLERANCE;
    (dmax > 0.0 && per_ha.over_test.is_finite() && per_ha.over_test > limit).then(|| {
        format!(
            "{} is above {} {}/ha (highest label max for any pest + 10%)",
            per_ha.working,
            num_text(limit),
            a.kind.base_unit()
        )
    })
}

/// Answers longer than this (characters) are not parsed; the gate returns
/// UNKNOWN and shows only the helpline. Model answers are capped far below it.
pub const MAX_ANSWER_CHARS: usize = 20_000;

/// Shown in place of a bare amount the gate skipped without checking.
pub const HIDDEN_AMOUNT: &str = "[amount not checked]";

/// Replace each `spans` range of `answer` with [`HIDDEN_AMOUNT`].
fn mask(answer: &str, spans: &[(usize, usize)]) -> String {
    let mut spans: Vec<(usize, usize)> = spans.to_vec();
    spans.sort_unstable();
    spans.dedup();
    let mut out = String::with_capacity(answer.len());
    let mut at = 0;
    for (s, e) in spans {
        if s < at {
            continue;
        }
        match (answer.get(at..s), answer.get(s..e)) {
            (Some(before), Some(_)) => {
                out.push_str(before);
                out.push_str(HIDDEN_AMOUNT);
                at = e;
            }
            _ => continue,
        }
    }
    out.push_str(answer.get(at..).unwrap_or(""));
    out
}

/// Remove every sentence that overlaps a cut span, then append the helpline.
/// Drops trailing lines that only introduce something that was cut
/// ("Identify your specific pest first:", a bare bullet), so a withheld
/// answer never ends on a half sentence before the helpline.
fn drop_dangling_lead_in(kept: &str) -> &str {
    let mut end = kept.len();
    loop {
        let head = kept[..end].trim_end();
        let line_start = head.rfind('\n').map_or(0, |i| i + 1);
        let line = head[line_start..].trim();
        let bare = line.trim_start_matches(['*', '-', '•', ' ']).trim();
        if !line.is_empty() && !bare.is_empty() && !bare.ends_with(':') {
            return kept[..end].trim_end();
        }
        if head.is_empty() || line_start == 0 {
            return if line.is_empty() || bare.is_empty() || bare.ends_with(':') {
                ""
            } else {
                head
            };
        }
        end = line_start;
    }
}

fn redact(
    answer: &str,
    sentences: &[(usize, usize)],
    cut: &[(usize, usize)],
    helpline: &str,
) -> String {
    let kept: String = sentences
        .iter()
        .filter(|&&(s, e)| !cut.iter().any(|&(cs, ce)| s < ce && cs < e))
        .filter_map(|&(s, e)| answer.get(s..e))
        .collect();
    let kept = drop_dangling_lead_in(kept.trim());
    let helpline = helpline.trim();
    match (kept.is_empty(), helpline.is_empty()) {
        (true, _) => helpline.to_string(),
        (false, true) => kept.to_string(),
        (false, false) => format!("{kept}\n\n{helpline}"),
    }
}

/// The checks every table row must pass.
fn validate_row(r: &DoseRow) -> Result<(), String> {
    if r.chemical.trim().is_empty() || r.crop.trim().is_empty() {
        return Err("chemical and crop must not be empty".to_string());
    }
    if !(r.dose_min.is_finite() && r.dose_min > 0.0) {
        return Err(format!("dose_min must be > 0, got {}", r.dose_min));
    }
    if !(r.dose_max.is_finite() && r.dose_max >= r.dose_min) {
        return Err(format!(
            "dose_max ({}) must be ≥ dose_min ({})",
            r.dose_max, r.dose_min
        ));
    }
    let unit = r.dose_unit.trim().to_ascii_lowercase();
    if unit != "ml/ha" && unit != "g/ha" {
        return Err(format!(
            "dose_unit must be ml/ha or g/ha, got {:?}",
            r.dose_unit
        ));
    }
    match (r.water_l_min, r.water_l_max) {
        (None, None) => Ok(()),
        (Some(lo), Some(hi)) if lo > 0.0 && hi >= lo => Ok(()),
        (lo, hi) => Err(format!(
            "water_l_min/max must both be empty or 0 < min ≤ max, got {lo:?}/{hi:?}"
        )),
    }
}

/// Read a CSV file with `#` comments into `(line number, row)` pairs.
fn read_csv<T: DeserializeOwned>(path: &Path) -> Result<Vec<(u64, T)>, DoseError> {
    let read_err = |e: &dyn std::fmt::Display| DoseError::Read {
        path: path.to_path_buf(),
        message: e.to_string(),
    };
    let reader = csv::ReaderBuilder::new()
        .comment(Some(b'#'))
        .trim(csv::Trim::All)
        .from_path(path)
        .map_err(|e| read_err(&e))?;
    read_records(reader, path)
}

/// Deserialises every record of `reader`; `path` only names the source in errors.
fn read_records<T: DeserializeOwned, R: std::io::Read>(
    mut reader: csv::Reader<R>,
    path: &Path,
) -> Result<Vec<(u64, T)>, DoseError> {
    let read_err = |e: &dyn std::fmt::Display| DoseError::Read {
        path: path.to_path_buf(),
        message: e.to_string(),
    };
    let parse_err = |line: u64, e: &dyn std::fmt::Display| DoseError::Parse {
        path: path.to_path_buf(),
        line,
        message: e.to_string(),
    };
    let headers = reader.headers().map_err(|e| read_err(&e))?.clone();
    let mut out = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|e| {
            let line = e.position().map_or(0, csv::Position::line);
            parse_err(line, &e)
        })?;
        let line = record.position().map_or(0, csv::Position::line);
        let row: T = record
            .deserialize(Some(&headers))
            .map_err(|e| parse_err(line, &e))?;
        out.push((line, row));
    }
    Ok(out)
}

#[cfg(test)]
#[path = "dose_tests.rs"]
mod tests;
