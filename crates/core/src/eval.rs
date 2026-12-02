//! Replay routing policies over stored model outputs, with no API calls.
//!
//! `run-tiers` asks every tier every question once (or a few times, for the
//! self-check samples) and stores one [`TierOutput`] row per
//! `qid × tier × sample`. This module then *replays* any routing policy over
//! that table: for each question it walks the policy's path, adds up the
//! rupees and milliseconds the path would have used, and checks the final
//! letter against the gold answer. Because nothing is called, comparing ten
//! thresholds costs nothing and gives the same numbers every time.
//!
//! # The policies
//! - [`Policy::Always`]: the *fixed pipeline* the problem statement asks us to
//!   beat. One tier, sample 0, for every question.
//! - [`Policy::Cascade`]: start cheap, escalate when the samples disagree.
//! - [`Policy::Routed`]: the estimator picks the starting tier, then cascade.
//! - [`Policy::Oracle`]: knows the answer in advance and uses the cheapest
//!   tier that gets it right. Not achievable; it is the ceiling.
//!
//! # Worked example (the same table the tests use)
//! Four questions, gold answers q1 = A, q2 = B, q3 = C, q4 = D. T1 costs
//! ₹0.01 per sample and has 3 samples taking 100, 150 and 120 ms; T2 costs
//! ₹0.10 and has 1 sample taking 1,000 ms.
//!
//! ```text
//!        T1 samples      T1 agreement     T2 sample 0
//! q1     A  A  A         3/3 = 1.00       A  (right)
//! q2     B  B  C         2/3 = 0.67       B  (right)
//! q3     A  B  C         1/3 = 0.33       C  (right)
//! q4     -  -  -         0/3 = 0.00       A  (wrong)
//! ```
//!
//! `Cascade { ladder: [T1, T2], threshold: 0.6 }`:
//! - q1: agreement 1.00 ≥ 0.6, stop at T1 with A (right). Cost 3 × 0.01 =
//!   ₹0.03, latency max(100, 150, 120) = 150 ms (samples run in parallel).
//! - q2: 0.67 ≥ 0.6, stop at T1 with B (right). ₹0.03, 150 ms.
//! - q3: 0.33 < 0.6, escalate. T2 says C (right). ₹0.03 + ₹0.10 = ₹0.13,
//!   150 + 1,000 = 1,150 ms.
//! - q4: 0.00 < 0.6, escalate. T2 says A (wrong). ₹0.13, 1,150 ms.
//!
//! Accuracy 3/4 = 0.75. Total ₹0.32, so ₹0.32 / 4 × 1,000 = **₹80 per 1,000
//! questions**. Mean latency (150 + 150 + 1,150 + 1,150) / 4 = **650 ms**.
//! Escalation rate 2/4 = 0.5. The fixed pipeline `Always(T2)` also scores
//! 0.75 but costs ₹100 per 1,000 and 1,000 ms, so the cascade saves 20 % of
//! the cost and 35 % of the latency at the same accuracy
//! (see [`compare_to_fixed`]).
//!
//! # Known limits
//! - A replay assumes a model gives the same answer live as it did when the
//!   table was recorded. At temperature > 0 it may not; that is why samples
//!   are stored instead of re-drawn.
//! - Latency is summed from recorded call times, so network jitter on the
//!   day of recording is baked in.

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::cost::percentile;

/// Number of bootstrap resamples [`simulate`] uses for the 95 % CI.
pub const BOOTSTRAP_ITERS: usize = 1000;

/// What [`conformal_threshold`] returns when no threshold meets the error
/// target: a value above any possible agreement (agreements are at most 1.0),
/// so every answer is escalated. It is finite so it survives JSON.
pub const NEVER_ACCEPT: f64 = 1.000_001;

/// One stored model answer: question `qid`, tier `tier`, sample number `sample`.
///
/// Sample 0 is the normal answer; samples 1.. are the extra self-check
/// samples. `inr` and `ms` are what this one call cost and took.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TierOutput {
    /// Question id.
    pub qid: String,
    /// Tier name, e.g. `T1`.
    pub tier: String,
    /// Sample number, 0 first.
    pub sample: u32,
    /// The option letter parsed from the answer, or `None` if none parsed.
    pub letter: Option<char>,
    /// Prompt tokens.
    pub tokens_in: u64,
    /// Output tokens, reasoning included.
    pub tokens_out: u64,
    /// Wall-clock milliseconds for this call.
    pub ms: f64,
    /// Cost of this call in rupees.
    pub inr: f64,
}

/// A routing policy to replay. See the module docs for a worked example.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Policy {
    /// The fixed pipeline: every question goes to this one tier, sample 0
    /// only. Confidence is 1.0 if a letter parsed, else 0.0.
    Always(String),
    /// Start at `ladder[0]`. Confidence at a tier is the agreement of all its
    /// stored samples (see [`agreement_vote`]). If confidence < `threshold`,
    /// move to the next tier; the last tier always answers.
    ///
    /// Cost is the sum of every sample of every tier used. Latency is the
    /// sum over tiers used of the *slowest* sample of that tier, because the
    /// samples of one tier are sent in parallel but tiers run one after another.
    Cascade {
        /// Tier names, cheapest first.
        ladder: Vec<String>,
        /// Escalate when agreement is strictly below this (0.0–1.0).
        threshold: f64,
    },
    /// Perfect foresight: the cheapest tier in `ladder` whose sample 0 is
    /// right; if none is right, the last tier. Only that one call is paid for.
    /// This is an upper bound on what any router could do and **cannot be
    /// built**, because it needs the gold answer before answering.
    Oracle {
        /// Tier names, cheapest first.
        ladder: Vec<String>,
    },
    /// The estimator picks a starting tier per question, then we cascade
    /// from that tier's position in `ladder`.
    ///
    /// Example: ladder `[T1, T3, T2]`, `moderate = "T3"`. A moderate question
    /// starts at T3 and can escalate only to T2. If the start tier is not in
    /// the ladder it answers alone, with all its samples and no escalation.
    Routed {
        /// Start tier for `"easy"` questions.
        easy: String,
        /// Start tier for `"moderate"` questions, and for any question with
        /// no route or an unknown route name.
        moderate: String,
        /// Start tier for `"high_risk"` questions.
        high_risk: String,
        /// Question id → `"easy"`, `"moderate"` or `"high_risk"`.
        routes: HashMap<String, String>,
        /// Escalate when agreement is strictly below this.
        threshold: f64,
        /// Tier names, cheapest first.
        ladder: Vec<String>,
    },
}

impl Policy {
    /// A short readable name for tables and charts.
    ///
    /// Examples: `always-T1`, `cascade-T1>T2@0.60`, `oracle-T1>T2`,
    /// `routed-T1>T2@0.60`.
    pub fn name(&self) -> String {
        match self {
            Policy::Always(tier) => format!("always-{tier}"),
            Policy::Cascade { ladder, threshold } => {
                format!("cascade-{}@{threshold:.2}", ladder.join(">"))
            }
            Policy::Oracle { ladder } => format!("oracle-{}", ladder.join(">")),
            Policy::Routed {
                ladder, threshold, ..
            } => format!("routed-{}@{threshold:.2}", ladder.join(">")),
        }
    }
}

/// What one policy did on one question.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QuestionResult {
    /// Question id.
    pub qid: String,
    /// Tiers used, in order.
    pub path: Vec<String>,
    /// The letter the policy gave, if any.
    pub letter: Option<char>,
    /// True if `letter` matches the gold answer.
    pub correct: bool,
    /// Confidence of the final tier (agreement of its samples, 0.0–1.0).
    pub confidence: f64,
    /// Rupees spent on this question.
    pub inr: f64,
    /// Milliseconds this question took along its path.
    pub ms: f64,
    /// True if more than one tier was used, or (for the oracle) the answer
    /// came from a tier other than `ladder[0]`.
    pub escalated: bool,
}

/// Headline numbers for one policy over one split.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PolicyMetrics {
    /// From [`Policy::name`].
    pub name: String,
    /// Number of questions.
    pub n: usize,
    /// Share answered correctly, 0.0–1.0.
    pub accuracy: f64,
    /// Lower end of the 95 % bootstrap CI for accuracy (see [`bootstrap_ci`]).
    pub ci_low: f64,
    /// Upper end of the 95 % bootstrap CI for accuracy.
    pub ci_high: f64,
    /// `total INR / n × 1000`: rupees per 1,000 questions.
    pub inr_per_1000: f64,
    /// Mean milliseconds per question.
    pub mean_ms: f64,
    /// 95th-percentile milliseconds (see [`crate::cost::percentile`]).
    pub p95_ms: f64,
    /// Share of questions that escalated past their first tier.
    pub escalation_rate: f64,
}

/// A routed policy compared with the fixed pipeline. See [`compare_to_fixed`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Improvement {
    /// Percent of the fixed pipeline's cost saved. Positive = cheaper.
    pub cost_saving_pct: f64,
    /// Accuracy difference in percentage points. Positive = more accurate.
    pub accuracy_delta_pts: f64,
    /// Percent change in mean latency. Negative = faster.
    pub latency_delta_pct: f64,
}

/// One bar of a reliability chart. See [`reliability_bins`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReliabilityBin {
    /// Lower edge of the bin (inclusive).
    pub lo: f64,
    /// Upper edge of the bin (exclusive, except the last bin which includes 1.0).
    pub hi: f64,
    /// Answers whose confidence fell in this bin.
    pub count: usize,
    /// Mean confidence of those answers (0.0 if the bin is empty).
    pub mean_conf: f64,
    /// Share of those answers that were right (0.0 if the bin is empty).
    pub accuracy: f64,
}

/// The majority letter of some samples, and the share of samples that agree.
///
/// Rules (the same as `confidence::vote`, repeated here so eval does not
/// depend on it):
/// - Only parsed letters get votes, upper-cased. The letter with most votes
///   wins; on a tie the letter seen first wins.
/// - `agreement = votes for the winner / number of samples`; unparsed
///   samples still count in the denominator.
/// - No letter parsed at all, or no samples → `(None, 0.0)`.
///
/// So a single sample gives agreement 1.0 if it parsed, else 0.0.
///
/// Worked examples: `[B, B, C]` → B has 2 votes, agreement 2 / 3 = 0.667.
/// `[A, B, C]` → three-way tie, A was first, agreement 1 / 3 = 0.333.
/// `[A, -, -]` → A, agreement 1 / 3 = 0.333.
pub fn agreement_vote(letters: &[Option<char>]) -> (Option<char>, f64) {
    // Keep first-seen order so ties break towards the earliest letter.
    let mut counts: Vec<(char, usize)> = Vec::new();
    for c in letters.iter().flatten() {
        let c = c.to_ascii_uppercase();
        match counts.iter_mut().find(|(l, _)| *l == c) {
            Some((_, n)) => *n += 1,
            None => counts.push((c, 1)),
        }
    }
    let mut best: Option<(char, usize)> = None;
    for &(c, n) in &counts {
        // Strictly greater, so an equal count later on does not replace the first.
        if best.is_none_or(|(_, b)| n > b) {
            best = Some((c, n));
        }
    }
    match best {
        Some((c, n)) => (Some(c), n as f64 / letters.len() as f64),
        None => (None, 0.0),
    }
}

/// Rows grouped by `(qid, tier)`, each list sorted by sample number with
/// duplicate sample numbers dropped (the first row wins).
type Table<'a> = HashMap<(&'a str, &'a str), Vec<&'a TierOutput>>;

fn index_outputs(outputs: &[TierOutput]) -> Table<'_> {
    let mut table: Table<'_> = HashMap::new();
    for o in outputs {
        table
            .entry((o.qid.as_str(), o.tier.as_str()))
            .or_default()
            .push(o);
    }
    for rows in table.values_mut() {
        // Stable sort keeps file order among equal sample numbers.
        rows.sort_by_key(|o| o.sample);
        rows.dedup_by_key(|o| o.sample);
    }
    table
}

/// What one tier contributed on one question.
struct Step {
    letter: Option<char>,
    confidence: f64,
    inr: f64,
    ms: f64,
}

/// All samples of a tier: majority letter, agreement, summed cost, slowest ms.
///
/// A tier with no stored rows gives no letter, confidence 0, cost 0 and 0 ms,
/// so a gap in the table shows up as a wrong answer rather than a crash.
fn all_samples(table: &Table<'_>, qid: &str, tier: &str) -> Step {
    let rows = table.get(&(qid, tier)).map(Vec::as_slice).unwrap_or(&[]);
    let letters: Vec<Option<char>> = rows.iter().map(|o| o.letter).collect();
    let (letter, confidence) = agreement_vote(&letters);
    Step {
        letter,
        confidence,
        inr: rows.iter().map(|o| o.inr).sum(),
        ms: rows.iter().map(|o| o.ms).fold(0.0, f64::max),
    }
}

/// Sample 0 of a tier only (or no answer if the tier has no sample 0).
fn sample_zero(table: &Table<'_>, qid: &str, tier: &str) -> Step {
    let first = table
        .get(&(qid, tier))
        .and_then(|rows| rows.first())
        .filter(|o| o.sample == 0);
    match first {
        Some(o) => Step {
            letter: o.letter.map(|c| c.to_ascii_uppercase()),
            confidence: if o.letter.is_some() { 1.0 } else { 0.0 },
            inr: o.inr,
            ms: o.ms,
        },
        None => Step {
            letter: None,
            confidence: 0.0,
            inr: 0.0,
            ms: 0.0,
        },
    }
}

fn is_right(letter: Option<char>, gold: char) -> bool {
    letter.is_some_and(|c| c.eq_ignore_ascii_case(&gold))
}

fn empty_result(qid: &str) -> QuestionResult {
    QuestionResult {
        qid: qid.to_string(),
        path: Vec::new(),
        letter: None,
        correct: false,
        confidence: 0.0,
        inr: 0.0,
        ms: 0.0,
        escalated: false,
    }
}

/// Cascade through `ladder[start..]`; the last tier always answers.
fn cascade_from(
    table: &Table<'_>,
    qid: &str,
    gold: char,
    ladder: &[String],
    start: usize,
    threshold: f64,
) -> QuestionResult {
    let mut res = empty_result(qid);
    let tiers = ladder.get(start..).unwrap_or(&[]);
    for (i, tier) in tiers.iter().enumerate() {
        let step = all_samples(table, qid, tier);
        res.path.push(tier.clone());
        res.inr += step.inr;
        res.ms += step.ms;
        res.letter = step.letter;
        res.confidence = step.confidence;
        let last = i + 1 == tiers.len();
        if last || step.confidence >= threshold {
            break;
        }
    }
    res.correct = is_right(res.letter, gold);
    res.escalated = res.path.len() > 1;
    res
}

fn single_tier(table: &Table<'_>, qid: &str, gold: char, tier: &str) -> QuestionResult {
    let step = sample_zero(table, qid, tier);
    QuestionResult {
        qid: qid.to_string(),
        path: vec![tier.to_string()],
        letter: step.letter,
        correct: is_right(step.letter, gold),
        confidence: step.confidence,
        inr: step.inr,
        ms: step.ms,
        escalated: false,
    }
}

fn oracle(table: &Table<'_>, qid: &str, gold: char, ladder: &[String]) -> QuestionResult {
    let pick = ladder
        .iter()
        .position(|t| is_right(sample_zero(table, qid, t).letter, gold))
        .or_else(|| ladder.len().checked_sub(1));
    match pick.and_then(|i| ladder.get(i).map(|t| (i, t))) {
        Some((i, tier)) => {
            let mut r = single_tier(table, qid, gold, tier);
            r.escalated = i > 0;
            r
        }
        None => empty_result(qid),
    }
}

fn routed_start<'p>(
    qid: &str,
    routes: &HashMap<String, String>,
    easy: &'p str,
    moderate: &'p str,
    high_risk: &'p str,
) -> &'p str {
    match routes.get(qid).map(String::as_str) {
        Some("easy") => easy,
        Some("high_risk") => high_risk,
        // "moderate", a missing route and an unknown name all start here.
        _ => moderate,
    }
}

/// Replay `policy` on every question and return one result per question.
///
/// Questions are the ids that are in `gold` **and** have at least one row in
/// `outputs`, in sorted order. Rows for ids not in `gold` are ignored. A tier
/// with no rows for a question counts as no answer, ₹0 and 0 ms.
pub fn replay(
    policy: &Policy,
    outputs: &[TierOutput],
    gold: &HashMap<String, char>,
) -> Vec<QuestionResult> {
    let table = index_outputs(outputs);
    let qids: BTreeSet<&str> = outputs.iter().map(|o| o.qid.as_str()).collect();
    qids.into_iter()
        .filter_map(|qid| gold.get(qid).map(|&g| (qid, g)))
        .map(|(qid, g)| match policy {
            Policy::Always(tier) => single_tier(&table, qid, g, tier),
            Policy::Cascade { ladder, threshold } => {
                cascade_from(&table, qid, g, ladder, 0, *threshold)
            }
            Policy::Oracle { ladder } => oracle(&table, qid, g, ladder),
            Policy::Routed {
                easy,
                moderate,
                high_risk,
                routes,
                threshold,
                ladder,
            } => {
                let start = routed_start(qid, routes, easy, moderate, high_risk);
                match ladder.iter().position(|t| t == start) {
                    Some(i) => cascade_from(&table, qid, g, ladder, i, *threshold),
                    // Start tier outside the ladder: it answers alone.
                    None => cascade_from(&table, qid, g, &[start.to_string()], 0, *threshold),
                }
            }
        })
        .collect()
}

/// Turn per-question results into [`PolicyMetrics`].
///
/// ```text
/// accuracy        = right / n
/// inr_per_1000    = Σ inr / n × 1000
/// mean_ms         = Σ ms / n
/// p95_ms          = 95th percentile of ms (linear interpolation)
/// escalation_rate = escalated / n
/// ci_low, ci_high = bootstrap_ci(correct, 1000, seed)
/// ```
///
/// Worked example: four results costing ₹0.03, ₹0.03, ₹0.13, ₹0.13 →
/// Σ = ₹0.32, / 4 × 1000 = ₹80 per 1,000 questions. Latencies 150, 150,
/// 1,150, 1,150 → p95 rank = 0.95 × 3 = 2.85, between 1,150 and 1,150 →
/// 1,150 ms. With no results every field is 0.
pub fn metrics(name: &str, results: &[QuestionResult], seed: u64) -> PolicyMetrics {
    let n = results.len();
    if n == 0 {
        return PolicyMetrics {
            name: name.to_string(),
            n: 0,
            accuracy: 0.0,
            ci_low: 0.0,
            ci_high: 0.0,
            inr_per_1000: 0.0,
            mean_ms: 0.0,
            p95_ms: 0.0,
            escalation_rate: 0.0,
        };
    }
    let nf = n as f64;
    let correct: Vec<bool> = results.iter().map(|r| r.correct).collect();
    let ms: Vec<f64> = results.iter().map(|r| r.ms).collect();
    let (ci_low, ci_high) = bootstrap_ci(&correct, BOOTSTRAP_ITERS, seed);
    PolicyMetrics {
        name: name.to_string(),
        n,
        accuracy: share(&correct),
        ci_low,
        ci_high,
        inr_per_1000: results.iter().map(|r| r.inr).sum::<f64>() / nf * 1000.0,
        mean_ms: ms.iter().sum::<f64>() / nf,
        p95_ms: percentile(&ms, 95.0),
        escalation_rate: results.iter().filter(|r| r.escalated).count() as f64 / nf,
    }
}

/// Replay `policy` and summarise it: [`replay`] then [`metrics`].
///
/// `seed` only drives the bootstrap CI, so the same inputs and seed always
/// give the same numbers.
pub fn simulate(
    policy: &Policy,
    outputs: &[TierOutput],
    gold: &HashMap<String, char>,
    seed: u64,
) -> PolicyMetrics {
    metrics(&policy.name(), &replay(policy, outputs, gold), seed)
}

/// For one tier: the agreement of its samples and whether its majority
/// letter was right, one pair per question (sorted by qid).
///
/// This is the calibration data for [`conformal_threshold`] and [`ece`]:
/// "when this tier's samples agree this much, how often is it right?"
/// In the module example, T1 gives conf `[1.0, 0.667, 0.333, 0.0]` and
/// right `[yes, yes, no, no]`.
pub fn tier_scores(
    outputs: &[TierOutput],
    gold: &HashMap<String, char>,
    tier: &str,
) -> (Vec<f64>, Vec<bool>) {
    let table = index_outputs(outputs);
    let qids: BTreeSet<&str> = outputs
        .iter()
        .filter(|o| o.tier == tier)
        .map(|o| o.qid.as_str())
        .collect();
    let mut conf = Vec::new();
    let mut correct = Vec::new();
    for qid in qids {
        if let Some(&g) = gold.get(qid) {
            let step = all_samples(&table, qid, tier);
            conf.push(step.confidence);
            correct.push(is_right(step.letter, g));
        }
    }
    (conf, correct)
}

fn share(correct: &[bool]) -> f64 {
    if correct.is_empty() {
        0.0
    } else {
        correct.iter().filter(|&&c| c).count() as f64 / correct.len() as f64
    }
}

/// SplitMix64, a tiny seeded random number generator (Steele et al. 2014).
///
/// Each call adds a fixed odd constant to the state and scrambles it with two
/// multiply-xorshift rounds. Good enough for bootstrap resampling, and it
/// means the CI never changes between runs with the same seed.
#[derive(Debug, Clone)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// A generator that starts from `seed`; the same seed gives the same stream.
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `0..n` (n > 0): the high 64 bits of `random × n`.
    /// The bias is below n / 2^64, which is nothing at our sizes.
    pub fn below(&mut self, n: usize) -> usize {
        ((u128::from(self.next_u64()) * n as u128) >> 64) as usize
    }
}

/// 95 % confidence interval for accuracy by the percentile bootstrap.
///
/// ```text
/// repeat iters times:
///     draw n answers from `correct` with replacement, record their accuracy
/// ci_low  = 2.5th percentile of those accuracies
/// ci_high = 97.5th percentile
/// ```
///
/// Worked example: 3 right out of 4. One resample might draw answers
/// #1, #1, #4, #2 = right, right, wrong, right → 0.75; another #4, #4, #3, #1
/// → 0.50. After 1,000 such draws the middle 95 % of the accuracies is the
/// interval. With only 4 questions it is very wide, which is the honest answer.
///
/// The same `seed` always gives the same interval. Empty input → `(0, 0)`;
/// `iters == 0` → `(accuracy, accuracy)`.
pub fn bootstrap_ci(correct: &[bool], iters: usize, seed: u64) -> (f64, f64) {
    let n = correct.len();
    if n == 0 {
        return (0.0, 0.0);
    }
    if iters == 0 {
        let acc = share(correct);
        return (acc, acc);
    }
    let mut rng = SplitMix64::new(seed);
    let accs: Vec<f64> = (0..iters)
        .map(|_| {
            let right = (0..n)
                .filter(|_| correct.get(rng.below(n)).copied().unwrap_or(false))
                .count();
            right as f64 / n as f64
        })
        .collect();
    (percentile(&accs, 2.5), percentile(&accs, 97.5))
}

/// Which of `bins` equal-width bins over 0.0–1.0 a confidence falls in.
/// Values are clamped to 0–1 and exactly 1.0 goes in the last bin.
fn bin_of(conf: f64, bins: usize) -> usize {
    let c = conf.clamp(0.0, 1.0);
    ((c * bins as f64).floor() as usize).min(bins.saturating_sub(1))
}

/// Per-bin counts for a reliability chart: confidence on x, accuracy on y.
///
/// Bins are equal-width: with 5 bins they are 0–0.2, 0.2–0.4, …, 0.8–1.0;
/// bin index = floor(conf × bins), and exactly 1.0 goes in the last bin.
/// Every bin is returned, empty ones with zeros, so the chart always has
/// `bins` bars. NaN confidences are skipped; extra items in the longer list
/// are ignored.
///
/// Worked example, 2 bins, confidences 0.2, 0.4, 0.9, 1.0 with right = no,
/// yes, yes, yes: bin 0–0.5 holds 0.2 and 0.4 (mean conf 0.3, accuracy 0.5);
/// bin 0.5–1.0 holds 0.9 and 1.0 (mean conf 0.95, accuracy 1.0).
pub fn reliability_bins(conf: &[f64], correct: &[bool], bins: usize) -> Vec<ReliabilityBin> {
    // Per bin: (count, sum of confidences, number right).
    let mut sums = vec![(0usize, 0.0f64, 0usize); bins];
    for (&c, &ok) in conf.iter().zip(correct) {
        if c.is_nan() {
            continue;
        }
        if let Some(s) = sums.get_mut(bin_of(c, bins)) {
            s.0 += 1;
            s.1 += c.clamp(0.0, 1.0);
            s.2 += usize::from(ok);
        }
    }
    let width = if bins == 0 { 0.0 } else { 1.0 / bins as f64 };
    sums.into_iter()
        .enumerate()
        .map(|(i, (count, conf_sum, right))| {
            let (mean_conf, accuracy) = if count == 0 {
                (0.0, 0.0)
            } else {
                (conf_sum / count as f64, right as f64 / count as f64)
            };
            ReliabilityBin {
                lo: i as f64 * width,
                hi: (i + 1) as f64 * width,
                count,
                mean_conf,
                accuracy,
            }
        })
        .collect()
}

/// Expected calibration error with `bins` equal-width bins.
///
/// ```text
/// ECE = Σ over bins  |bin| / N × | accuracy(bin) − mean confidence(bin) |
/// ```
///
/// 0 means "when it says 80 % it is right 80 % of the time". Bigger means
/// the confidence can't be read as a probability.
///
/// Worked example (same data as [`reliability_bins`]), N = 4:
/// bin 0–0.5: 2/4 × |0.5 − 0.3| = 0.5 × 0.2 = 0.10;
/// bin 0.5–1.0: 2/4 × |1.0 − 0.95| = 0.5 × 0.05 = 0.025;
/// ECE = 0.10 + 0.025 = **0.125**.
///
/// Empty input or `bins == 0` gives 0.0.
pub fn ece(conf: &[f64], correct: &[bool], bins: usize) -> f64 {
    let table = reliability_bins(conf, correct, bins);
    let total: usize = table.iter().map(|b| b.count).sum();
    if total == 0 {
        return 0.0;
    }
    table
        .iter()
        .map(|b| b.count as f64 / total as f64 * (b.accuracy - b.mean_conf).abs())
        .sum()
}

/// Indexes of the points no other point beats, sorted by cost (cheapest first).
///
/// Each point is `(cost, accuracy)`: lower cost is better, higher accuracy is
/// better. A point is *dominated* if another point costs no more and is at
/// least as accurate, and is strictly better on one of the two.
///
/// Method: sort by cost (ties: higher accuracy first, then lower index), walk
/// left to right, and keep a point only if it is more accurate than every
/// point kept so far. Of exact duplicates only the first index is kept.
/// Points with a NaN or infinite value are ignored.
///
/// Worked example, points `[(10, 0.70), (5, 0.60), (20, 0.70), (8, 0.75)]`:
/// by cost: #1 (5, 0.60) keep, best 0.60; #3 (8, 0.75) keep, best 0.75;
/// #0 (10, 0.70) drop (0.70 ≤ 0.75); #2 (20, 0.70) drop. Front = `[1, 3]`.
///
/// # Examples
/// ```
/// let pts = [(10.0, 0.70), (5.0, 0.60), (20.0, 0.70), (8.0, 0.75)];
/// assert_eq!(kisanroute_core::eval::pareto_front(&pts), vec![1, 3]);
/// ```
pub fn pareto_front(points: &[(f64, f64)]) -> Vec<usize> {
    let mut order: Vec<(usize, f64, f64)> = points
        .iter()
        .enumerate()
        .filter(|(_, (c, a))| c.is_finite() && a.is_finite())
        .map(|(i, &(c, a))| (i, c, a))
        .collect();
    order.sort_by(|x, y| {
        x.1.total_cmp(&y.1)
            .then(y.2.total_cmp(&x.2))
            .then(x.0.cmp(&y.0))
    });
    let mut front = Vec::new();
    let mut best = f64::NEG_INFINITY;
    for (i, _, acc) in order {
        if acc > best {
            best = acc;
            front.push(i);
        }
    }
    front
}

/// `num / den × 100`, or 0.0 when `den` is (near) zero.
fn pct(num: f64, den: f64) -> f64 {
    if den.abs() < f64::EPSILON {
        0.0
    } else {
        num / den * 100.0
    }
}

/// How a routed policy compares with the fixed pipeline.
///
/// ```text
/// cost_saving_pct    = (fixed.inr_per_1000 − routed.inr_per_1000) / fixed.inr_per_1000 × 100
/// accuracy_delta_pts = (routed.accuracy − fixed.accuracy) × 100
/// latency_delta_pct  = (routed.mean_ms − fixed.mean_ms) / fixed.mean_ms × 100
/// ```
///
/// A percentage is 0.0 when the fixed value it divides by is 0.
///
/// Worked example (module docs): cascade ₹80, 0.75, 650 ms vs `Always(T2)`
/// ₹100, 0.75, 1,000 ms → saving (100 − 80) / 100 × 100 = **20 %**, accuracy
/// (0.75 − 0.75) × 100 = **0 points**, latency (650 − 1000) / 1000 × 100 =
/// **−35 %** (faster).
pub fn compare_to_fixed(routed: &PolicyMetrics, fixed: &PolicyMetrics) -> Improvement {
    Improvement {
        cost_saving_pct: pct(fixed.inr_per_1000 - routed.inr_per_1000, fixed.inr_per_1000),
        accuracy_delta_pts: (routed.accuracy - fixed.accuracy) * 100.0,
        latency_delta_pct: pct(routed.mean_ms - fixed.mean_ms, fixed.mean_ms),
    }
}

/// The lowest agreement threshold whose accepted dev answers have an error
/// rate of at most `alpha`.
///
/// ```text
/// for t in the distinct confidences, smallest first:
///     accepted = answers with conf ≥ t
///     error    = wrong among accepted / accepted
///     if error ≤ alpha: return t
/// otherwise return NEVER_ACCEPT (escalate everything)
/// ```
///
/// Worked example, alpha = 0.25, dev answers (conf, right):
/// (1.0, yes), (1.0, yes), (0.67, yes), (0.67, no), (0.33, no).
/// t = 0.33: 5 accepted, 2 wrong → 0.40 > 0.25.
/// t = 0.67: 4 accepted, 1 wrong → 0.25 ≤ 0.25 → **return 0.67**.
///
/// **What this is and isn't.** It is a simplified, empirical version of the
/// deferral rule in Conformal Cascade (arXiv 2607.25018). That paper adds the
/// split-conformal finite-sample correction, splits α across the K tiers
/// (α / K each) and uses ~16 samples per answer; it then guarantees error ≤ α
/// on accepted answers for new questions. We apply no correction, and our
/// agreement score comes from only 3–5 samples so it takes very few distinct
/// values. The result is a well-chosen threshold on the dev split, **not** a
/// guarantee: test error can exceed α, so always report it on test. Also,
/// error is not monotone in t, so a higher t is not always safer.
///
/// NaN confidences are ignored; extra items in the longer list are ignored.
/// No usable answers → [`NEVER_ACCEPT`].
pub fn conformal_threshold(conf: &[f64], correct: &[bool], alpha: f64) -> f64 {
    let mut pairs: Vec<(f64, bool)> = conf
        .iter()
        .zip(correct)
        .filter(|(c, _)| !c.is_nan())
        .map(|(&c, &ok)| (c, ok))
        .collect();
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut accepted = pairs.len();
    let mut wrong = pairs.iter().filter(|(_, ok)| !ok).count();
    let mut i = 0;
    while let Some(&(t, _)) = pairs.get(i) {
        // accepted > 0 here because pairs[i] itself is accepted.
        if wrong as f64 / accepted as f64 <= alpha {
            return t;
        }
        // Drop every answer with exactly this confidence, then try the next value.
        while let Some(&(c, ok)) = pairs.get(i) {
            if c.total_cmp(&t).is_ne() {
                break;
            }
            accepted -= 1;
            wrong -= usize::from(!ok);
            i += 1;
        }
    }
    NEVER_ACCEPT
}

#[cfg(test)]
#[path = "eval_tests.rs"]
mod tests;
