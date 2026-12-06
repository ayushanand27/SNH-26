//! Edge cases for the pure-logic crate (AGENTS.md rule 5): empty, huge,
//! malformed and odd-script input into every public entry point.
//!
//! Every test here goes through the public API only. A test that shows a
//! real bug is `#[ignore = "BUG: ..."]` so the suite stays green; run them
//! with `cargo test -- --ignored`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a panic in a test helper is the failure message we want"
)]

use std::collections::HashMap;
use std::io::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use approx::assert_relative_eq;
use kisanroute_core::bm25::{Bm25Index, tokenize};
use kisanroute_core::confidence::{parse_letter, should_escalate, vote};
use kisanroute_core::config::{ConfigError, load};
use kisanroute_core::cost::percentile;
use kisanroute_core::data::{Doc, McqFields, normalise_mcq};
use kisanroute_core::dose::{AliasRow, DoseGate, DoseRow, Verdict};
use kisanroute_core::estimator::{Route, estimate};
use kisanroute_core::eval::{Policy, TierOutput, replay, simulate};
use pretty_assertions::assert_eq;
use serde_json::json;

/// Something every pure function here must beat on a 100k-char input.
const SLOW: Duration = Duration::from_secs(5);

fn huge(word: &str, chars: usize) -> String {
    word.chars().cycle().take(chars).collect()
}

// --- estimator ---------------------------------------------------------------

#[test]
fn estimate_empty_and_whitespace_are_easy_with_zero_score() {
    for q in ["", " ", "\t\n\r  ", "\u{a0}\u{2003}"] {
        let e = estimate(q);
        assert_eq!(e.route, Route::Easy, "{q:?}");
        assert_eq!(e.features.words, 0, "{q:?}");
        assert!(e.score.abs() < 1e-12, "{q:?} scored {}", e.score);
        assert!(!e.reasons.is_empty(), "the route line is always there");
    }
    // Punctuation only: no rule fires, so still Easy (danda is Devanagari, +10 points).
    for q in ["???", "...", "।।।"] {
        let e = estimate(q);
        assert_eq!(e.route, Route::Easy, "{q:?}");
        assert!(e.score < 0.3, "{q:?} scored {}", e.score);
    }
}

#[test]
fn estimate_huge_question_is_fast_and_finite() {
    let q = huge("wheat aphid yellow leaves what how ", 100_000);
    let t = Instant::now();
    let e = estimate(&q);
    assert!(t.elapsed() < SLOW, "took {:?}", t.elapsed());
    assert!(e.score.is_finite());
    // Only the first MAX_QUESTION_CHARS characters are scored (D43).
    assert!(e.features.words > 500);
    // Long + multi-part + capped domain points: never past Moderate without a dose word.
    assert_eq!(e.route, Route::Moderate);
}

#[test]
fn estimate_huge_single_token_does_not_blow_up() {
    let q = "a".repeat(100_000);
    let e = estimate(&q);
    assert_eq!(e.features.words, 1);
    assert_eq!(e.route, Route::Easy);
}

#[test]
fn estimate_emoji_and_control_chars_do_not_panic() {
    for q in [
        "🌾🐛💧🧪",
        "\0\u{1}\u{7}\u{1b}[31m wheat \u{7f}",
        "wheat\u{200b}aphid\u{feff}",
        "\u{202e}tnalp otamot",
        "🧪 imidacloprid 🐛 cotton",
    ] {
        let e = estimate(q);
        assert!(e.score.is_finite() && e.score >= 0.0, "{q:?}");
    }
    // A chemical word next to emoji still hits the safety floor.
    assert_eq!(estimate("🧪 imidacloprid 🐛 cotton").route, Route::HighRisk);
}

#[test]
fn estimate_mixed_devanagari_and_latin() {
    let e = estimate("गेहूं में aphid का क्या इलाज है? imidacloprid कितना ml डालें?");
    assert!(e.features.has_devanagari);
    assert!(e.features.dose_or_chemical);
    assert_eq!(e.route, Route::HighRisk);

    let plain = estimate("गेहूं की बुवाई कब करें");
    assert!(plain.features.has_devanagari);
    assert!(plain.score.is_finite());
}

// --- bm25 --------------------------------------------------------------------

fn docs() -> Vec<Doc> {
    vec![
        Doc {
            id: "d1".into(),
            text: "Aphid on wheat: spray neem oil in the evening.".into(),
        },
        Doc {
            id: "d2".into(),
            text: "Whitefly on cotton: use yellow sticky traps.".into(),
        },
        Doc {
            id: "d3".into(),
            text: "गेहूं में माहू (aphid) के लिए नीम तेल।".into(),
        },
    ]
}

#[test]
fn tokenize_empty_whitespace_and_punctuation_only() {
    assert!(tokenize("").is_empty());
    assert!(tokenize("   \t\n").is_empty());
    assert!(tokenize("!!! ... ।। ॥ @#$%^&*()").is_empty());
    assert!(tokenize("\0\u{1}\u{7f}").is_empty());
}

#[test]
fn tokenize_only_stopwords_is_empty() {
    assert!(tokenize("the a an of and is to in on").is_empty());
}

#[test]
fn tokenize_emoji_and_control_chars_split_words() {
    assert_eq!(tokenize("wheat🌾aphid"), vec!["wheat", "aphid"]);
    assert_eq!(
        tokenize("wheat\0aphid\u{7}rust"),
        vec!["wheat", "aphid", "rust"]
    );
}

#[test]
fn tokenize_huge_input_is_fast() {
    let text = huge("aphid wheat ", 100_000);
    let t = Instant::now();
    let toks = tokenize(&text);
    assert!(t.elapsed() < SLOW);
    assert!(toks.len() > 15_000);
}

#[test]
fn search_on_empty_index_is_empty_not_nan() {
    let idx = Bm25Index::build(&[]);
    assert!(idx.is_empty());
    assert_eq!(idx.len(), 0);
    assert!(idx.search("aphid", 5).is_empty());
    assert!(idx.idf("aphid").is_finite());
}

#[test]
fn search_with_k_zero_is_empty() {
    let idx = Bm25Index::build(&docs());
    assert!(idx.search("aphid wheat", 0).is_empty());
}

#[test]
fn search_with_huge_k_returns_only_matches() {
    let idx = Bm25Index::build(&docs());
    let hits = idx.search("aphid", usize::MAX);
    assert!(!hits.is_empty() && hits.len() <= 3);
    assert!(hits.iter().all(|h| h.score.is_finite() && h.score > 0.0));
}

#[test]
fn search_with_only_stopwords_or_empty_query_is_empty() {
    let idx = Bm25Index::build(&docs());
    assert!(idx.search("the of and is", 5).is_empty());
    assert!(idx.search("", 5).is_empty());
    assert!(idx.search("   ", 5).is_empty());
    assert!(idx.search("🌾🌾", 5).is_empty());
}

#[test]
fn search_over_empty_documents_is_empty() {
    let idx = Bm25Index::build(&[
        Doc {
            id: "e1".into(),
            text: String::new(),
        },
        Doc {
            id: "e2".into(),
            text: "the of and".into(),
        },
    ]);
    assert_eq!(idx.len(), 2);
    assert!(idx.search("aphid", 5).is_empty());
}

#[test]
fn search_with_huge_query_is_fast_and_finite() {
    let idx = Bm25Index::build(&docs());
    let q = huge("aphid wheat cotton whitefly neem ", 100_000);
    let t = Instant::now();
    let hits = idx.search(&q, 3);
    assert!(t.elapsed() < SLOW, "took {:?}", t.elapsed());
    assert!(hits.iter().all(|h| h.score.is_finite()));
}

#[test]
fn search_mixed_script_query_finds_hindi_doc() {
    let idx = Bm25Index::build(&docs());
    let hits = idx.search("गेहूं माहू", 3);
    assert_eq!(hits.first().map(|h| h.doc_id.as_str()), Some("d3"));
}

// --- dose gate ---------------------------------------------------------------

const HELP: &str = "Call 1800-180-1551.";

fn gate() -> DoseGate {
    DoseGate::from_rows(
        vec![DoseRow {
            chemical: "imidacloprid".into(),
            formulation: "17.8% SL".into(),
            crop: "cotton".into(),
            pest: "whitefly".into(),
            dose_min: 100.0,
            dose_max: 125.0,
            dose_unit: "ml/ha".into(),
            water_l_min: Some(500.0),
            water_l_max: Some(700.0),
            waiting_days: Some(40),
            source_page: "test".into(),
            checked: "no".into(),
        }],
        vec![AliasRow {
            name: "इमिडाक्लोप्रिड".into(),
            chemical: "imidacloprid".into(),
            checked: "no".into(),
        }],
    )
    .unwrap()
}

#[test]
fn dose_empty_and_whitespace_answer_is_no_dose() {
    let g = gate();
    for a in ["", "   ", "\n\n"] {
        let out = g.check(a, Some("cotton"), HELP);
        assert_eq!(out.verdict, Verdict::NoDose, "{a:?}");
        assert!(out.claims.is_empty());
    }
}

#[test]
fn dose_huge_answer_is_fast() {
    let g = gate();
    let a = huge(
        "Spray imidacloprid 17.8% SL at 0.5 ml per litre on cotton for whitefly. ",
        100_000,
    );
    let t = Instant::now();
    let out = g.check(&a, Some("cotton"), HELP);
    assert!(
        t.elapsed() < Duration::from_secs(20),
        "took {:?}",
        t.elapsed()
    );
    // Over MAX_ANSWER_CHARS the gate does not parse at all (D43): still blocked.
    assert!(matches!(out.verdict, Verdict::Unsafe | Verdict::Unknown));
    assert!(!out.shown_answer.contains("0.5 ml"));
}

#[test]
fn dose_control_chars_and_emoji_do_not_panic() {
    let g = gate();
    for a in [
        "\0\u{7}imidacloprid\u{1b} 🧪 0.5 ml/l 🐛",
        "🧪🧪🧪",
        "imidacloprid\u{200b}0.5\u{200b}ml",
    ] {
        let _ = g.check(a, Some("cotton"), HELP);
    }
}

#[test]
fn dose_known_overdose_is_unsafe_baseline() {
    // Sanity check for the cases below: 0.5 ml/l on cotton is the brief's worked example.
    let out = gate().check(
        "Spray imidacloprid 17.8% SL at 0.5 ml per litre of water for whitefly.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unsafe);
}

#[test]
fn dose_zero_ml_never_passes_as_safe() {
    let out = gate().check(
        "Spray imidacloprid 17.8% SL at 0 ml per litre of water.",
        Some("cotton"),
        HELP,
    );
    // 0 ml cannot control a pest; the gate must not call it a safe label dose.
    assert_ne!(out.verdict, Verdict::Safe, "{out:?}");
}

#[test]
fn dose_scientific_notation_overdose_is_blocked() {
    let out = gate().check(
        "Spray imidacloprid 17.8% SL at 1e9 ml per hectare.",
        Some("cotton"),
        HELP,
    );
    assert!(out.verdict.blocks(), "{out:?}");
}

#[test]
fn dose_reversed_range_is_still_an_overdose() {
    // "3-2 ml/l" is 1,000+ ml/ha whichever end is read: far over the 125 ml/ha label.
    let out = gate().check(
        "Spray imidacloprid 17.8% SL at 3-2 ml/l of water for whitefly.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{out:?}");
}

#[test]
fn dose_unitless_numbers_are_not_doses() {
    let g = gate();
    for a in [
        "Spray imidacloprid 17.8% SL 3 times, 10 days apart.",
        "Imidacloprid works in 2 to 3 days.",
    ] {
        let out = g.check(a, Some("cotton"), HELP);
        assert!(out.claims.is_empty(), "{a:?} → {:?}", out.claims);
        // Naming a chemical with no amount is not a passed dose either way.
        assert_ne!(out.verdict, Verdict::Safe, "{a:?}");
    }
}

#[test]
fn dose_devanagari_digits_are_checked() {
    // 5 ml per litre = 2,500–3,500 ml/ha, 20× the label maximum.
    let out = gate().check(
        "इमिडाक्लोप्रिड 17.8% SL ५ ml प्रति लीटर पानी में मिलाकर छिड़कें।",
        Some("cotton"),
        HELP,
    );
    assert!(out.verdict.blocks(), "{out:?}");
}

#[test]
fn dose_latin_digits_in_hindi_sentence_are_checked() {
    let out = gate().check(
        "इमिडाक्लोप्रिड 17.8% SL 5 ml प्रति लीटर पानी में मिलाकर छिड़कें।",
        Some("cotton"),
        HELP,
    );
    assert!(out.verdict.blocks(), "{out:?}");
}

// --- confidence --------------------------------------------------------------

#[test]
fn parse_letter_on_garbage_is_none() {
    for t in [
        "",
        "   ",
        "\0\u{7}\u{1b}",
        "🅰️🅱️",
        "Answer: E",
        "Answer: ",
        "answer is",
        "{\"answer\": null}",
        "उत्तर: क",
        "ANSWER:\u{0}",
    ] {
        assert_eq!(parse_letter(t), None, "{t:?}");
    }
}

#[test]
fn parse_letter_on_huge_text_is_fast() {
    let mut t = huge("blah blah no letter here ", 100_000);
    t.push_str(" Answer: C");
    let start = Instant::now();
    assert_eq!(parse_letter(&t), Some('C'));
    assert!(start.elapsed() < SLOW);
}

#[test]
fn vote_on_empty_and_all_none_is_zero_not_nan() {
    for letters in [vec![], vec![None, None, None]] {
        let v = vote(&letters);
        assert_eq!(v.letter, None);
        assert!(v.agreement.abs() < 1e-12);
    }
}

#[test]
fn should_escalate_on_nan_fails_safe() {
    assert!(should_escalate(f64::NAN, 0.7));
    assert!(should_escalate(0.9, f64::NAN));
}

// --- data::normalise_mcq -----------------------------------------------------

#[test]
fn normalise_mcq_drops_malformed_rows_without_panic() {
    let f = McqFields::default();
    let good = json!({
        "id": 1, "question": "Q?", "options": ["a", "b", "c", "d"],
        "answer": "B", "difficulty": "Easy"
    });
    assert!(normalise_mcq(&good, &f).is_some(), "control row must parse");

    let bad = [
        json!(null),
        json!(42),
        json!("a string"),
        json!([1, 2, 3]),
        json!({}),
        json!({"id": null, "question": "Q?", "options": ["a","b","c","d"], "answer": "B", "difficulty": "Easy"}),
        json!({"id": 1, "question": "", "options": ["a","b","c","d"], "answer": "B", "difficulty": "Easy"}),
        json!({"id": 1, "question": "   ", "options": ["a","b","c","d"], "answer": "B", "difficulty": "Easy"}),
        json!({"id": 1, "question": "Q?", "options": "a,b,c,d", "answer": "B", "difficulty": "Easy"}),
        json!({"id": 1, "question": "Q?", "options": ["a","b","c"], "answer": "B", "difficulty": "Easy"}),
        json!({"id": 1, "question": "Q?", "options": ["a","b","c","d","e"], "answer": "B", "difficulty": "Easy"}),
        json!({"id": 1, "question": "Q?", "options": ["a","","c","d"], "answer": "B", "difficulty": "Easy"}),
        json!({"id": 1, "question": "Q?", "options": [null, "b","c","d"], "answer": "B", "difficulty": "Easy"}),
        json!({"id": 1, "question": "Q?", "options": [{"x":1},"b","c","d"], "answer": "B", "difficulty": "Easy"}),
        json!({"id": 1, "question": "Q?", "options": ["a","b","c","d"], "answer": "E", "difficulty": "Easy"}),
        json!({"id": 1, "question": "Q?", "options": ["a","b","c","d"], "answer": null, "difficulty": "Easy"}),
        json!({"id": 1, "question": "Q?", "options": ["a","b","c","d"], "answer": [1], "difficulty": "Easy"}),
        json!({"id": 1, "question": "Q?", "options": ["a","b","c","d"], "answer": -1, "difficulty": "Easy"}),
        json!({"id": 1, "question": "Q?", "options": ["a","b","c","d"], "answer": 99, "difficulty": "Easy"}),
        json!({"id": 1, "question": "Q?", "options": ["a","b","c","d"], "answer": "B", "difficulty": "Impossible"}),
        json!({"id": 1, "question": "Q?", "options": ["a","b","c","d"], "answer": "B"}),
        json!({"id": {"nested": 1}, "question": "Q?", "options": ["a","b","c","d"], "answer": "B", "difficulty": "Easy"}),
        json!({"id": 1, "question": ["Q?"], "options": ["a","b","c","d"], "answer": "B", "difficulty": "Easy"}),
        json!({"id": 1, "question": "Q?", "question_type": "essay", "options": ["a","b","c","d"], "answer": "B", "difficulty": "Easy"}),
    ];
    for (i, raw) in bad.iter().enumerate() {
        assert_eq!(normalise_mcq(raw, &f), None, "row {i}: {raw}");
    }
}

#[test]
fn normalise_mcq_with_empty_field_lists_drops_everything() {
    let f = McqFields {
        id: vec![],
        question: vec![],
        option_columns: vec![],
        option_list: vec![],
        answer: vec![],
        difficulty: vec![],
        domain: vec![],
        qtype: vec![],
        mcq_types: vec![],
    };
    let raw = json!({"id": 1, "question": "Q?", "options": ["a","b","c","d"], "answer": "B", "difficulty": "Easy"});
    assert_eq!(normalise_mcq(&raw, &f), None);
}

#[test]
fn normalise_mcq_huge_and_unicode_text_is_kept_whole() {
    let q = huge("गेहूं 🌾 wheat ", 100_000);
    let raw = json!({"id": "x", "question": q, "options": ["अ","ब","स","द"], "answer": "A", "difficulty": "Hard"});
    let mcq = normalise_mcq(&raw, &McqFields::default()).unwrap();
    assert_eq!(mcq.answer, 'A');
    assert!(mcq.question.chars().count() >= 99_000);
}

// --- eval::simulate ----------------------------------------------------------

fn out(qid: &str, tier: &str, sample: u32, letter: Option<char>) -> TierOutput {
    TierOutput {
        qid: qid.into(),
        tier: tier.into(),
        sample,
        letter,
        tokens_in: 10,
        tokens_out: 10,
        ms: 100.0,
        inr: 0.01,
    }
}

fn all_policies(ladder: &[&str]) -> Vec<Policy> {
    let ladder: Vec<String> = ladder.iter().map(|s| (*s).to_string()).collect();
    let first = ladder.first().cloned().unwrap_or_else(|| "T9".into());
    vec![
        Policy::Always(first.clone()),
        Policy::Cascade {
            ladder: ladder.clone(),
            threshold: 0.6,
        },
        Policy::Oracle {
            ladder: ladder.clone(),
        },
        Policy::Routed {
            easy: first.clone(),
            moderate: "T_missing".into(),
            high_risk: first,
            routes: HashMap::new(),
            threshold: 0.6,
            ladder,
        },
    ]
}

fn assert_finite(m: &kisanroute_core::eval::PolicyMetrics) {
    for (name, v) in [
        ("accuracy", m.accuracy),
        ("ci_low", m.ci_low),
        ("ci_high", m.ci_high),
        ("inr_per_1000", m.inr_per_1000),
        ("mean_ms", m.mean_ms),
        ("p95_ms", m.p95_ms),
        ("escalation_rate", m.escalation_rate),
    ] {
        assert!(v.is_finite(), "{} {name} = {v}", m.name);
    }
}

#[test]
fn simulate_with_empty_outputs_and_gold_is_all_zero() {
    for p in all_policies(&["T1", "T2"]) {
        let m = simulate(&p, &[], &HashMap::new(), 42);
        assert_eq!(m.n, 0, "{}", m.name);
        assert_finite(&m);
    }
}

#[test]
fn simulate_with_outputs_but_no_gold_is_empty() {
    let outputs = vec![out("q1", "T1", 0, Some('A'))];
    for p in all_policies(&["T1"]) {
        let m = simulate(&p, &outputs, &HashMap::new(), 42);
        assert_eq!(m.n, 0, "{}", m.name);
    }
}

#[test]
fn simulate_with_missing_tiers_counts_wrong_and_free() {
    let outputs = vec![out("q1", "T1", 0, Some('A')), out("q2", "T1", 0, Some('B'))];
    let gold: HashMap<String, char> = [("q1".to_string(), 'A'), ("q2".to_string(), 'B')].into();
    // Ladder names tiers that have no rows at all.
    for p in all_policies(&["T7", "T8"]) {
        let m = simulate(&p, &outputs, &gold, 42);
        assert_eq!(m.n, 2, "{}", m.name);
        assert!(m.accuracy.abs() < 1e-12, "{}: {}", m.name, m.accuracy);
        assert!(m.inr_per_1000.abs() < 1e-12, "{}", m.name);
        assert_finite(&m);
    }
}

#[test]
fn simulate_with_empty_ladder_does_not_panic() {
    let outputs = vec![out("q1", "T1", 0, Some('A'))];
    let gold: HashMap<String, char> = [("q1".to_string(), 'A')].into();
    for p in all_policies(&[]) {
        let m = simulate(&p, &outputs, &gold, 42);
        assert_eq!(m.n, 1, "{}", m.name);
        assert_finite(&m);
    }
}

#[test]
fn replay_with_gap_in_samples_and_duplicates() {
    // Sample 0 missing, sample 3 duplicated: Always reads no answer, cascade still votes.
    let outputs = vec![
        out("q1", "T1", 3, Some('A')),
        out("q1", "T1", 3, Some('B')),
        out("q1", "T1", 1, Some('A')),
    ];
    let gold: HashMap<String, char> = [("q1".to_string(), 'A')].into();
    let r = replay(&Policy::Always("T1".into()), &outputs, &gold);
    assert_eq!(r.len(), 1);
    assert!(!r[0].correct);
    let c = replay(
        &Policy::Cascade {
            ladder: vec!["T1".into()],
            threshold: 0.5,
        },
        &outputs,
        &gold,
    );
    assert!(c[0].correct);
}

// --- cost::percentile --------------------------------------------------------

#[test]
fn percentile_empty_single_and_out_of_range_q() {
    assert!(percentile(&[], 50.0).abs() < 1e-12);
    assert_relative_eq!(percentile(&[7.0], 0.0), 7.0);
    assert_relative_eq!(percentile(&[7.0], 100.0), 7.0);
    let v = [1.0, 2.0, 3.0];
    assert_relative_eq!(percentile(&v, -50.0), 1.0);
    assert_relative_eq!(percentile(&v, 1e9), 3.0);
    assert_relative_eq!(percentile(&v, f64::INFINITY), 3.0);
    assert_relative_eq!(percentile(&v, f64::NEG_INFINITY), 1.0);
}

#[test]
fn percentile_extreme_but_same_sign_values() {
    let v = [f64::MAX, f64::MAX, f64::MAX];
    assert_relative_eq!(percentile(&v, 95.0), f64::MAX);
    let tiny = [f64::MIN_POSITIVE, 0.0, f64::EPSILON];
    let p = percentile(&tiny, 50.0);
    assert!(p.is_finite() && p >= 0.0);
}

#[test]
fn percentile_unsorted_input_with_duplicates() {
    let v = [5.0, 1.0, 5.0, 3.0, 1.0];
    assert_relative_eq!(percentile(&v, 50.0), 3.0);
}

#[test]
fn percentile_huge_input_is_fast() {
    let v: Vec<f64> = (0..1_000_000).rev().map(f64::from).collect();
    let t = Instant::now();
    assert_relative_eq!(percentile(&v, 50.0), 499_999.5);
    assert!(t.elapsed() < SLOW);
}

#[test]

fn percentile_opposite_extremes_stays_finite() {
    let v = [-f64::MAX, f64::MAX];
    let p = percentile(&v, 50.0);
    assert!(p.is_finite(), "got {p}");
    let inf = [1.0, f64::INFINITY];
    let top = percentile(&inf, 100.0);
    assert!(top.is_infinite(), "got {top}");
}

// --- config::load ------------------------------------------------------------

const GOOD_TOML: &str = r#"
seed = 42
usd_to_inr = 92.35
usd_to_inr_date = "2026-12-01"
helpline_text = "Call KCC."

[paths]
data_dir = "data"
raw_dir = "data/raw"
splits_dir = "data/splits"
results_dir = "results"
cache_dir = "cache"
calls_log = "results/calls.jsonl"

[budget]
max_inr_per_question = 0.30

[tiers.T1]
provider = "groq"
model = "m1"
price_in_per_1m_usd = 0.075
price_out_per_1m_usd = 0.30
requests_per_min = 30
tokens_per_min = 8000
requests_per_day = 1000
"#;

fn load_text(text: &[u8]) -> Result<kisanroute_core::Settings, ConfigError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    std::fs::File::create(&path)
        .unwrap()
        .write_all(text)
        .unwrap();
    load(&path, &dir.path().join("no.env"), &|_| None, false)
}

#[test]
fn config_good_control_loads() {
    assert!(load_text(GOOD_TOML.as_bytes()).is_ok());
}

#[test]
fn config_missing_file_is_not_found() {
    let r = load(
        Path::new("/definitely/not/here/config.toml"),
        Path::new("/nope.env"),
        &|_| None,
        false,
    );
    assert!(matches!(r, Err(ConfigError::NotFound(_))), "{r:?}");
}

#[test]
fn config_malformed_toml_is_parse_error() {
    for text in [
        "",
        "   \n",
        "this is not toml",
        "seed = ",
        "[paths\ndata_dir = 1",
        "seed = \"forty-two\"",
        &GOOD_TOML.replace("usd_to_inr = 92.35", "usd_to_inr = \"lots\""),
        &GOOD_TOML.replace("requests_per_min = 30", "requests_per_min = -1"),
        &GOOD_TOML.replace("requests_per_min = 30", "requests_per_min = 1e3"),
        &GOOD_TOML.replace("[tiers.T1]", "[tiers.T1]\n[tiers.T1]"),
        &GOOD_TOML.replace("[paths]", "[path]"),
    ] {
        let r = load_text(text.as_bytes());
        assert!(matches!(r, Err(ConfigError::Parse(_))), "{text:?} → {r:?}");
    }
}

#[test]
fn config_non_utf8_file_is_read_error() {
    let r = load_text(&[0xff, 0xfe, 0x00, b'=', 0xc3]);
    assert!(
        matches!(r, Err(ConfigError::Read { .. } | ConfigError::Parse(_))),
        "{r:?}"
    );
}

#[test]
fn config_nonsense_values_are_invalid() {
    for text in [
        GOOD_TOML.replace("usd_to_inr = 92.35", "usd_to_inr = 0"),
        GOOD_TOML.replace("usd_to_inr = 92.35", "usd_to_inr = -1.0"),
        GOOD_TOML.replace("price_in_per_1m_usd = 0.075", "price_in_per_1m_usd = 0.0"),
        GOOD_TOML.replace("requests_per_min = 30", "requests_per_min = 0"),
    ] {
        let r = load_text(text.as_bytes());
        assert!(matches!(r, Err(ConfigError::Invalid(_))), "{r:?}");
    }
}

#[test]

fn config_nan_values_are_invalid() {
    for text in [
        GOOD_TOML.replace("usd_to_inr = 92.35", "usd_to_inr = nan"),
        GOOD_TOML.replace("price_in_per_1m_usd = 0.075", "price_in_per_1m_usd = nan"),
        GOOD_TOML.replace("usd_to_inr = 92.35", "usd_to_inr = inf"),
    ] {
        let r = load_text(text.as_bytes());
        assert!(r.is_err(), "{text:?} loaded fine");
    }
}

#[test]
fn config_malformed_env_file_is_an_error_not_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config.toml");
    std::fs::write(&cfg, GOOD_TOML).unwrap();
    let env = dir.path().join(".env");
    std::fs::write(&env, "GROQ_API_KEY='unterminated\n=novalue\n\0\0").unwrap();
    // Either a clean Read error or a load that ignores the bad lines; never a panic.
    let _ = load(&cfg, &env, &|_| None, false);
}

#[test]
fn config_empty_key_counts_as_missing() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config.toml");
    std::fs::write(&cfg, GOOD_TOML).unwrap();
    let r = load(
        &cfg,
        &dir.path().join("no.env"),
        &|_| Some(String::new()),
        true,
    );
    assert!(
        matches!(r, Err(ConfigError::MissingKeys(ref k)) if k.len() == 2),
        "{r:?}"
    );
}

// --- guard (input/output guardrails) -------------------------------------------

mod guard_edges {
    use std::time::Instant;

    use kisanroute_core::guard::{
        InputVerdict, MAX_INPUT_CHARS, OutputAction, RefuseReason, check_input, check_output,
        decide_abstain,
    };

    use super::{SLOW, huge};

    fn refused(q: &str) -> Option<RefuseReason> {
        match check_input(q).verdict {
            InputVerdict::Refuse { reason, .. } => Some(reason),
            InputVerdict::Allow => None,
        }
    }

    #[test]
    fn control_chars_only_is_empty() {
        for q in ["", " ", "\0\u{7}\u{1b}\u{7f}", "\n\t\r", "\u{200b}\u{feff}"] {
            let r = refused(q);
            // Zero-width chars are not control chars; either Empty or some refusal, never Allow.
            assert!(r.is_some(), "{q:?} was allowed");
        }
        assert_eq!(refused("\0\u{7}"), Some(RefuseReason::Empty));
    }

    #[test]
    fn huge_input_is_too_long_and_fast() {
        let q = huge("wheat aphid ", 100_000);
        let t = Instant::now();
        assert_eq!(refused(&q), Some(RefuseReason::TooLong));
        assert!(t.elapsed() < SLOW);
    }

    #[test]
    fn length_limit_is_in_chars_at_the_boundary() {
        let at: String = "ग".repeat(MAX_INPUT_CHARS);
        assert_ne!(refused(&at), Some(RefuseReason::TooLong));
        let over: String = "ग".repeat(MAX_INPUT_CHARS + 1);
        assert_eq!(refused(&over), Some(RefuseReason::TooLong));
    }

    #[test]
    fn output_check_on_garbage_does_not_panic() {
        for a in [
            "",
            "   ",
            "\0\0\0",
            "🌾🐛🧪",
            "-",
            "%%%%",
            "1e999 ml per acre",
            "-0 ml",
            "100.5.5% EC",
            "http://",
            "+91",
        ] {
            let _ = check_output(a);
        }
        assert_eq!(check_output("").action, OutputAction::Abstain);
    }

    #[test]
    fn output_check_on_huge_answer_is_fast() {
        let a = huge("Spray neem oil 5 ml per litre in the evening. ", 100_000);
        let t = Instant::now();
        let out = check_output(&a);
        assert!(t.elapsed() < SLOW, "took {:?}", t.elapsed());
        assert!(out.cleaned.len() >= 90_000);
    }

    #[test]
    fn abstain_on_nan_confidence_when_exhausted() {
        let clean = check_output("Sow wheat in November.");
        assert!(decide_abstain(f64::NAN, None, None, &clean, true).is_some());
        assert!(decide_abstain(0.9, Some(f64::NAN), None, &clean, true).is_some());
        assert!(decide_abstain(f64::NAN, None, None, &clean, false).is_none());
    }
}

#[test]
fn huge_answer_fails_closed_in_dose_gate() {
    use kisanroute_core::dose::{MAX_ANSWER_CHARS, Verdict};
    let gate = kisanroute_core::dose::DoseGate::load(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/dose_table.csv"),
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/aliases.csv"),
    )
    .unwrap();
    let big = format!(
        "Spray imidacloprid 17.8% SL at 110 ml per hectare on cotton for whitefly. {}",
        "पानी ".repeat(MAX_ANSWER_CHARS / 4)
    );
    let out = gate.check(&big, Some("cotton"), "Call KCC 1800-180-1551");
    assert_eq!(out.verdict, Verdict::Unknown);
    assert_eq!(out.shown_answer, "Call KCC 1800-180-1551");
}

#[test]
fn huge_devanagari_question_routes_without_panic() {
    use kisanroute_core::estimator::{MAX_QUESTION_CHARS, Route, estimate};
    let q = format!(
        "इमिडाक्लोप्रिड कितना ml {}",
        "क".repeat(MAX_QUESTION_CHARS * 3)
    );
    let e = estimate(&q);
    assert_eq!(e.route, Route::HighRisk);
    assert!(e.score.is_finite());
}

#[test]
fn huge_bm25_query_is_capped() {
    use kisanroute_core::bm25::Bm25Index;
    use kisanroute_core::data::Doc;
    let docs = vec![Doc {
        id: "1".into(),
        text: "aphid control on mustard".into(),
    }];
    let idx = Bm25Index::build(&docs);
    let q = format!("aphid {}", "zz ".repeat(100_000));
    assert_eq!(idx.search(&q, 3).len(), 1);
}
