use pretty_assertions::assert_eq;

use super::*;
use crate::estimator::{Route, estimate};

#[test]
fn embedded_alias_table_parses() {
    let t = parse_aliases(ALIASES_CSV).unwrap();
    assert!(t.len() >= 40, "{}", t.len());
    assert!(
        t.iter()
            .any(|(n, c)| n == "confidor" && c == "imidacloprid")
    );
    assert!(!aliases().is_empty());
}

#[test]
fn bad_alias_rows_are_errors() {
    assert!(parse_aliases("name,chemical,checked\nconfidor\n").is_err());
    assert!(parse_aliases("name,chemical,checked\n,imidacloprid,no\n").is_err());
}

#[test]
fn devanagari_digits_become_ascii() {
    assert_eq!(normalize("१०० मिली").text, "100 मिली");
}

#[test]
fn brand_hinglish_and_devanagari_names_map_to_the_ingredient() {
    for q in [
        "Confidor kitna dalna hai",
        "imida kitna dale",
        "कॉन्फिडोर कितना डालें",
        "imidaclorpid for cotton",
        "इमिडाक्लोरोप्रिड कितना",
    ] {
        let n = normalize(q);
        assert!(n.text.contains("imidacloprid"), "{q} -> {}", n.text);
        assert_eq!(
            n.hits.first().map(|h| h.1.as_str()),
            Some("imidacloprid"),
            "{q}"
        );
    }
}

#[test]
fn only_whole_words_match() {
    let n = normalize("unconfidored rogorx");
    assert!(n.hits.is_empty());
    assert_eq!(n.text, "unconfidored rogorx");
}

#[test]
fn hyphen_matches_like_a_space() {
    let n = normalize("Lambda cyhalothrin spray");
    assert_eq!(
        n.hits.first().map(|h| h.1.as_str()),
        Some("lambda-cyhalothrin")
    );
    assert!(n.text.contains("lambda-cyhalothrin"));
}

#[test]
fn hindi_imidacloprid_question_routes_high_risk() {
    let e = estimate("कपास में सफेद मक्खी के लिए इमिडाक्लोप्रिड कितना डालें?");
    assert_eq!(e.route, Route::HighRisk);
}

#[test]
fn hindi_brand_question_without_a_dose_word_routes_high_risk() {
    // No dose word, no unit, only a brand name written in Devanagari.
    let e = estimate("कपास की सफेद मक्खी के लिए कॉन्फिडोर ठीक है क्या");
    assert_eq!(e.route, Route::HighRisk);
    assert!(e.reasons.iter().any(|r| r.contains("imidacloprid")));
}

#[test]
fn misspelt_chemical_routes_high_risk() {
    assert_eq!(
        estimate("is imidaclorpid good for aphids").route,
        Route::HighRisk
    );
}

#[test]
fn plain_questions_are_unchanged() {
    let q = "What is the best sowing time for wheat in Punjab?";
    let n = normalize(q);
    assert_eq!(n.text, q);
    assert!(n.hits.is_empty());
}
