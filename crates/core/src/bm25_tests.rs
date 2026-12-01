use approx::assert_relative_eq;
use pretty_assertions::assert_eq;

use super::*;

fn doc(id: &str, text: &str) -> Doc {
    Doc {
        id: id.into(),
        text: text.into(),
    }
}

/// The 3-document corpus from the module docs.
fn tiny() -> Bm25Index {
    Bm25Index::build(&[
        doc("d1", "aphid aphid on mustard"),
        doc("d2", "mustard sowing time"),
        doc("d3", "wheat rust"),
    ])
}

#[test]
fn tokenize_lowercases_and_splits_on_punctuation() {
    assert_eq!(
        tokenize("Spray ROGOR@2ml/lit, at evening-time."),
        vec!["spray", "rogor", "2ml", "lit", "evening", "time"]
    );
}

#[test]
fn tokenize_drops_stopwords_and_empty_input() {
    assert_eq!(tokenize("what is the dose of urea"), vec!["dose", "urea"]);
    assert!(tokenize("").is_empty());
    assert!(tokenize("  ,.;  ").is_empty());
}

#[test]
fn tokenize_keeps_devanagari_words_whole() {
    // "स्प्रे" has a virama (्), which Unicode doesn't call alphanumeric.
    assert_eq!(
        tokenize("कपास में स्प्रे करें। ठीक"),
        vec!["कपास", "में", "स्प्रे", "करें", "ठीक"]
    );
}

#[test]
fn idf_matches_hand_calculation() {
    let idx = tiny();
    // ln(1 + (3 - 1 + 0.5) / (1 + 0.5)) = ln(2.666667) = 0.980829
    assert_relative_eq!(idx.idf("aphid"), 0.980_829_253, epsilon = 1e-6);
    // ln(1 + (3 - 2 + 0.5) / (2 + 0.5)) = ln(1.6) = 0.470004
    assert_relative_eq!(idx.idf("mustard"), 0.470_003_629, epsilon = 1e-6);
    // A word in no document: ln(1 + 3.5 / 0.5) = ln(8) = 2.079442
    assert_relative_eq!(idx.idf("zinc"), 8.0_f64.ln(), epsilon = 1e-12);
}

#[test]
fn search_scores_match_hand_calculation() {
    // Worked in the module docs:
    // avgdl = 8/3; norm(d1) = 0.25 + 0.75 × 3/(8/3) = 1.09375; k1 × norm = 1.640625
    // d1: 0.980829 × (2 × 2.5 / 3.640625) + 0.470004 × (2.5 / 2.640625)
    //   = 0.980829 × 1.373391 + 0.470004 × 0.946746 = 1.347061 + 0.444974 = 1.792035
    // d2: 0.470004 × 0.946746 = 0.444974; d3 shares no word, so it is not returned.
    let hits = tiny().search("aphid in mustard", 3);
    let ids: Vec<&str> = hits.iter().map(|h| h.doc_id.as_str()).collect();
    assert_eq!(ids, vec!["d1", "d2"]);
    assert_relative_eq!(hits[0].score, 1.792_035_485, epsilon = 1e-6);
    assert_relative_eq!(hits[1].score, 0.444_973_850, epsilon = 1e-6);
    assert_eq!(hits[0].text, "aphid aphid on mustard");
}

#[test]
fn repeated_query_words_count_once() {
    let idx = tiny();
    let once = idx.search("aphid mustard", 1);
    let twice = idx.search("aphid aphid mustard mustard", 1);
    assert_relative_eq!(once[0].score, twice[0].score, epsilon = 1e-12);
}

#[test]
fn k_limits_results_and_zero_gives_none() {
    let idx = tiny();
    assert_eq!(idx.search("mustard", 1).len(), 1);
    assert!(idx.search("mustard", 0).is_empty());
}

#[test]
fn no_matching_word_gives_no_hits() {
    assert!(tiny().search("potato blight", 5).is_empty());
    assert!(tiny().search("the of and", 5).is_empty());
}

#[test]
fn empty_index_is_safe() {
    let idx = Bm25Index::build(&[]);
    assert_eq!(idx.len(), 0);
    assert!(idx.is_empty());
    assert!(idx.search("aphid", 5).is_empty());
}

#[test]
fn equal_scores_keep_corpus_order() {
    let idx = Bm25Index::build(&[
        doc("b", "neem oil"),
        doc("a", "neem oil"),
        doc("c", "neem oil"),
    ]);
    let ids: Vec<String> = idx
        .search("neem", 3)
        .into_iter()
        .map(|h| h.doc_id)
        .collect();
    assert_eq!(ids, vec!["b", "a", "c"]);
}

#[test]
fn shorter_document_wins_on_equal_term_frequency() {
    let idx = Bm25Index::build(&[
        doc(
            "long",
            "whitefly cotton field village district state crop season",
        ),
        doc("short", "whitefly cotton"),
    ]);
    let hits = idx.search("whitefly", 2);
    assert_eq!(hits[0].doc_id, "short");
    assert!(hits[0].score > hits[1].score);
}

#[test]
fn rare_word_outweighs_common_word() {
    let idx = Bm25Index::build(&[
        doc("1", "paddy blast"),
        doc("2", "paddy water"),
        doc("3", "paddy seed"),
        doc("4", "wheat seed"),
    ]);
    assert!(idx.idf("blast") > idx.idf("paddy"));
    assert_eq!(idx.search("paddy blast", 1)[0].doc_id, "1");
}

#[test]
fn term_weight_never_passes_k1_plus_one() {
    let idx = Bm25Index::build(&[doc("x", &"urea ".repeat(1000))]);
    let hit = &idx.search("urea", 1)[0];
    // A single doc: idf = ln(1 + 0.5/1.5) = ln(4/3); weight < 2.5.
    assert!(hit.score < (4.0_f64 / 3.0).ln() * (K1 + 1.0));
}

#[test]
fn hindi_query_finds_hindi_document() {
    let idx = Bm25Index::build(&[
        doc("hi", "Q: कपास में सफेद मक्खी A: नीम तेल का स्प्रे करें"),
        doc("en", "Q: whitefly in cotton A: spray neem oil"),
    ]);
    let hits = idx.search("सफेद मक्खी", 2);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].doc_id, "hi");
}
