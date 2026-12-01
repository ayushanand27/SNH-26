use approx::assert_relative_eq;
use pretty_assertions::assert_eq;

use super::*;
use crate::bm25::Hit;

fn hit(text: &str) -> Hit {
    Hit {
        doc_id: "d".to_string(),
        score: 1.0,
        text: text.to_string(),
    }
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_string()).collect()
}

#[test]
fn worked_example_from_the_module_docs() {
    let passages = [hit(
        "Spray imidacloprid 17.8 SL @ 0.3 ml/litre for cotton whitefly.",
    )];
    let s = support(
        "Spray imidacloprid at 0.3 ml per litre against whitefly.",
        &passages,
    );
    // 8 content terms, 6 found: 6 / 8 = 0.75
    assert_relative_eq!(s.score, 0.75, epsilon = 1e-12);
    assert_eq!(
        s.matched_terms,
        strings(&["0", "3", "imidacloprid", "litre", "spray", "whitefly"])
    );
}

#[test]
fn empty_answer_scores_zero() {
    let s = support("", &[hit("wheat rust")]);
    assert_relative_eq!(s.score, 0.0);
    assert!(s.matched_terms.is_empty());
}

#[test]
fn answer_with_only_stopwords_and_short_words_scores_zero() {
    let s = support("It is in the ok. B", &[hit("it is in the ok b")]);
    assert_relative_eq!(s.score, 0.0);
    assert!(s.matched_terms.is_empty());
}

#[test]
fn no_passages_scores_zero() {
    let s = support("Spray mancozeb for blight", &[]);
    assert_relative_eq!(s.score, 0.0);
    assert!(s.matched_terms.is_empty());
}

#[test]
fn fully_supported_answer_scores_one() {
    let passages = [hit("Late blight of potato: spray mancozeb.")];
    let s = support("Mancozeb spray for potato blight", &passages);
    assert_relative_eq!(s.score, 1.0, epsilon = 1e-12);
}

#[test]
fn unsupported_answer_scores_zero() {
    let s = support("Sow wheat in November", &[hit("Aphid control in mustard")]);
    assert_relative_eq!(s.score, 0.0);
}

#[test]
fn repeated_answer_terms_count_once() {
    // terms {aphid, mustard, neem}; aphid and mustard found → 2 / 3
    let s = support("aphid aphid aphid mustard neem", &[hit("aphid on mustard")]);
    assert_relative_eq!(s.score, 2.0 / 3.0, epsilon = 1e-12);
    assert_eq!(s.matched_terms, strings(&["aphid", "mustard"]));
}

#[test]
fn matching_ignores_case() {
    let s = support("MANCOZEB", &[hit("mancozeb")]);
    assert_relative_eq!(s.score, 1.0, epsilon = 1e-12);
}

#[test]
fn short_numbers_are_kept_but_short_words_are_dropped() {
    // "ml" (2 letters) is dropped, "2" (a digit) is kept.
    // terms {2, dimethoate}; only dimethoate found → 1 / 2
    let s = support("2 ml dimethoate", &[hit("dimethoate ml")]);
    assert_relative_eq!(s.score, 0.5, epsilon = 1e-12);
    assert_eq!(s.matched_terms, strings(&["dimethoate"]));
}

#[test]
fn filler_words_do_not_count() {
    // "use", "your" and "also" are filler; only "neem" is a content term.
    let s = support("Also use your neem", &[hit("neem oil")]);
    assert_relative_eq!(s.score, 1.0, epsilon = 1e-12);
}

#[test]
fn terms_found_across_several_passages_all_count() {
    let passages = [hit("mancozeb works"), hit("for potato blight")];
    let s = support("mancozeb potato blight", &passages);
    assert_relative_eq!(s.score, 1.0, epsilon = 1e-12);
}

#[test]
fn devanagari_words_match_whole() {
    let s = support("सफेद मक्खी", &[hit("कपास में सफेद मक्खी")]);
    assert_relative_eq!(s.score, 1.0, epsilon = 1e-12);
}

#[test]
fn huge_answer_stays_bounded() {
    let answer = "mancozeb blight ".repeat(10_000);
    let s = support(&answer, &[hit("mancozeb")]);
    assert_relative_eq!(s.score, 0.5, epsilon = 1e-12);
    assert_eq!(s.matched_terms, strings(&["mancozeb"]));
}

#[test]
fn same_input_same_output() {
    let passages = [hit("Spray imidacloprid for whitefly in cotton")];
    let a = support("imidacloprid whitefly cotton neem", &passages);
    let b = support("imidacloprid whitefly cotton neem", &passages);
    assert_eq!(a.matched_terms, b.matched_terms);
    assert_relative_eq!(a.score, b.score);
}

#[test]
fn support_serialises() {
    let s = support("neem", &[hit("neem")]);
    let json = serde_json::to_string(&s).unwrap();
    assert_eq!(json, r#"{"score":1.0,"matched_terms":["neem"]}"#);
}
