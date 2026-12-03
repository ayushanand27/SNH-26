use std::collections::HashSet;

use pretty_assertions::assert_eq;

use super::*;
use crate::data::{Difficulty, sha256_file, write_jsonl};

/// `n` synthetic candidates for every (route, source) cell.
fn candidates(n: usize) -> Vec<SplitRow> {
    let mut out = Vec::new();
    for route in ROUTES {
        for source in SOURCES {
            for i in 0..n {
                out.push(SplitRow {
                    id: format!("{source}-{}-{i}", route.as_str()),
                    question: format!("question {} {source} {i}", route.as_str()),
                    route,
                    gold: "A".into(),
                    source: source.into(),
                    options: Vec::new(),
                });
            }
        }
    }
    out
}

#[test]
fn share_splits_evenly_with_remainder_first() {
    assert_eq!(share(200, 3), vec![67, 67, 66]);
    assert_eq!(share(100, 3), vec![34, 33, 33]);
    assert_eq!(share(67, 2), vec![34, 33]);
    assert_eq!(share(66, 2), vec![33, 33]);
    assert_eq!(share(5, 0), Vec::<usize>::new());
}

#[test]
fn split_sizes_and_route_counts_are_exact() {
    let s = route_split(&candidates(60), TEST_V1_SIZE, DEV_V1_SIZE, 42).unwrap();
    assert_eq!(s.test.len(), 200);
    assert_eq!(s.dev.len(), 100);
    assert_eq!(
        route_counts(&s.test),
        "easy 67 (bbk 34, kcc 33)\nmoderate 67 (bbk 34, kcc 33)\nhigh_risk 66 (bbk 33, kcc 33)\ntotal 200"
    );
    assert_eq!(
        route_counts(&s.dev),
        "easy 34 (bbk 17, kcc 17)\nmoderate 33 (bbk 17, kcc 16)\nhigh_risk 33 (bbk 17, kcc 16)\ntotal 100"
    );
}

#[test]
fn dev_and_test_never_overlap() {
    let s = route_split(&candidates(60), TEST_V1_SIZE, DEV_V1_SIZE, 42).unwrap();
    let test_ids: HashSet<&str> = s.test.iter().map(|r| r.id.as_str()).collect();
    let test_qs: HashSet<&str> = s.test.iter().map(|r| r.question.as_str()).collect();
    assert_eq!(test_ids.len(), s.test.len());
    for r in &s.dev {
        assert!(!test_ids.contains(r.id.as_str()), "{}", r.id);
        assert!(!test_qs.contains(r.question.as_str()), "{}", r.question);
    }
}

#[test]
fn same_seed_gives_byte_identical_files() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, seed: u64| {
        let s = route_split(&candidates(60), TEST_V1_SIZE, DEV_V1_SIZE, seed).unwrap();
        let (t, d) = (
            dir.path().join(format!("{name}_test.jsonl")),
            dir.path().join(format!("{name}_dev.jsonl")),
        );
        write_jsonl(&t, &s.test).unwrap();
        write_jsonl(&d, &s.dev).unwrap();
        (sha256_file(&t).unwrap(), sha256_file(&d).unwrap())
    };
    let a = write("a", 42);
    let b = write("b", 42);
    assert_eq!(a, b);
    let c = write("c", 43);
    assert_ne!(a.0, c.0, "a different seed should pick other rows");
}

#[test]
fn input_order_does_not_change_the_split() {
    let rows = candidates(60);
    let mut reversed = rows.clone();
    reversed.reverse();
    let a = route_split(&rows, TEST_V1_SIZE, DEV_V1_SIZE, 42).unwrap();
    let b = route_split(&reversed, TEST_V1_SIZE, DEV_V1_SIZE, 42).unwrap();
    assert_eq!(a, b);
}

#[test]
fn growing_dev_never_moves_a_test_row() {
    let rows = candidates(60);
    let a = route_split(&rows, TEST_V1_SIZE, 100, 42).unwrap();
    let b = route_split(&rows, TEST_V1_SIZE, 50, 42).unwrap();
    assert_eq!(a.test, b.test);
}

#[test]
fn a_short_cell_is_an_error_not_a_smaller_split() {
    let mut rows = candidates(60);
    rows.retain(|r| !(r.route == Route::HighRisk && r.source == "bbk" && !r.id.ends_with("-0")));
    let e = route_split(&rows, TEST_V1_SIZE, DEV_V1_SIZE, 42).unwrap_err();
    match e {
        DataError::TooFewRows { level, have, need } => {
            assert_eq!(level, "high_risk/bbk");
            assert_eq!(have, 1);
            assert_eq!(need, 33 + 17);
        }
        other => panic!("expected TooFewRows, got {other:?}"),
    }
}

#[test]
fn duplicate_id_is_an_error_and_duplicate_text_is_dropped() {
    let mut rows = candidates(60);
    let first = rows.first().cloned().unwrap();
    rows.push(first);
    assert!(matches!(
        route_split(&rows, TEST_V1_SIZE, DEV_V1_SIZE, 42),
        Err(DataError::DuplicateId(_))
    ));
    let mut rows = candidates(60);
    let mut copy = rows.first().cloned().unwrap();
    copy.id = "kcc-copy".into();
    copy.source = "kcc".into();
    copy.question = format!("  {}  ", copy.question.to_uppercase());
    rows.push(copy);
    let s = route_split(&rows, TEST_V1_SIZE, DEV_V1_SIZE, 42).unwrap();
    assert!(s.test.iter().chain(&s.dev).all(|r| r.id != "kcc-copy"));
}

#[test]
fn mcq_and_kcc_rows_carry_gold_route_and_source() {
    let q = Mcq {
        id: "x1".into(),
        question: "Which crop is sown in rabi?".into(),
        options: vec![
            "Rice".into(),
            "Wheat".into(),
            "Maize".into(),
            "Cotton".into(),
        ],
        answer: 'B',
        difficulty: Difficulty::Easy,
        domain: String::new(),
    };
    let r = from_mcq(&q);
    assert_eq!(r.id, "bbk-x1");
    assert_eq!(r.gold, "B");
    assert_eq!(r.source, "bbk");
    assert_eq!(r.options.len(), 4);
    assert_eq!(r.route, estimate(&q.question).route);
    let k = KccRow {
        id: "kcc-7".into(),
        question: "dose of imidacloprid for whitefly in cotton".into(),
        answer: "spray imidacloprid 17.8 sl @ 100 ml per acre".into(),
        crop: None,
    };
    let r = from_kcc(&k);
    assert_eq!(r.id, "kcc-7");
    assert_eq!(r.source, "kcc");
    assert_eq!(r.gold, k.answer);
    assert_eq!(r.route, Route::HighRisk);
    // KCC rows have no options, and the JSON leaves the field out.
    let json = serde_json::to_string(&r).unwrap();
    assert!(!json.contains("options"), "{json}");
    assert!(json.contains("\"route\":\"high_risk\""), "{json}");
}

#[test]
fn fresh_split_excludes_old_rows_and_other_sources() {
    let rows = candidates(20);
    let old: HashSet<String> = rows
        .iter()
        .filter(|r| r.id.ends_with("-0"))
        .map(|r| r.id.clone())
        .collect();
    let old_text: HashSet<String> = [text_key("Question EASY bbk 1")].into_iter().collect();
    let (s, notes) = route_split_fresh(&rows, &old, &old_text, "bbk", 5, 8, 42);
    assert!(notes.is_empty());
    assert_eq!(s.test.len(), 15);
    assert_eq!(s.dev.len(), 24);
    let all: Vec<&SplitRow> = s.test.iter().chain(&s.dev).collect();
    assert!(all.iter().all(|r| r.source == "bbk"));
    assert!(all.iter().all(|r| !old.contains(&r.id)));
    assert!(all.iter().all(|r| r.id != "bbk-easy-1"));
    let ids: HashSet<&str> = all.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids.len(), all.len());
}

#[test]
fn fresh_split_shrinks_a_thin_route_in_proportion_and_says_so() {
    let rows = candidates(14);
    let (s, notes) = route_split_fresh(&rows, &HashSet::new(), &HashSet::new(), "bbk", 6, 8, 1);
    // 14 rows per route = 6 + 8 exactly: no note.
    assert!(notes.is_empty());
    assert_eq!(s.test.len(), 18);
    let (s, notes) = route_split_fresh(&rows, &HashSet::new(), &HashSet::new(), "bbk", 10, 10, 1);
    // 14 < 20: test = round(14 × 10 / 20) = 7, dev = 7, for each route.
    assert_eq!(notes.len(), 3);
    assert_eq!(notes[0], "easy: 14 rows < 20, test 7, dev 7");
    assert_eq!(s.test.len(), 21);
    assert_eq!(s.dev.len(), 21);
}

#[test]
fn fresh_split_is_stable_for_a_seed() {
    let rows = candidates(30);
    let none = HashSet::new();
    let a = route_split_fresh(&rows, &none, &none, "bbk", 5, 5, 7).0;
    let b = route_split_fresh(&rows, &none, &none, "bbk", 5, 5, 7).0;
    assert_eq!(a, b);
}
