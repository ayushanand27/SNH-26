use std::collections::HashSet;

use pretty_assertions::assert_eq;
use serde_json::{Value, json};

use super::*;

// ---------- normalise_mcq ----------

/// A raw row in the four-column shape the Python reference used.
fn bbk_row(id: &str, level: &str) -> Value {
    json!({
        "id": id, "question": format!("Q {id}?"),
        "option_a": "a", "option_b": "b", "option_c": "c", "option_d": "d",
        "correct_answer": "B", "question_level": level,
        "question_type": "MCQ", "subject_domain": "Agronomy"
    })
}

fn mcq(id: &str, level: Difficulty) -> Mcq {
    Mcq {
        id: id.into(),
        question: format!("Q {id}?"),
        options: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        answer: 'B',
        difficulty: level,
        domain: "Agronomy".into(),
    }
}

/// `n` questions per level, ids like `easy-0`.
fn pool(n: usize) -> Vec<Mcq> {
    Difficulty::ALL
        .iter()
        .flat_map(|l| (0..n).map(move |i| mcq(&format!("{}-{i}", l.as_str()), *l)))
        .collect()
}

#[test]
fn four_column_row_becomes_a_clean_mcq() {
    let q = normalise_mcq(&bbk_row("e1", "Easy"), &McqFields::default()).unwrap();
    assert_eq!(q, mcq("e1", Difficulty::Easy));
}

#[test]
fn match_the_column_row_is_dropped() {
    let mut raw = bbk_row("bad", "Easy");
    raw["question_type"] = json!("Match the column");
    assert_eq!(normalise_mcq(&raw, &McqFields::default()), None);
}

#[test]
fn row_with_an_empty_option_is_dropped() {
    let mut raw = bbk_row("bad", "Easy");
    raw.as_object_mut().unwrap().remove("question_type");
    raw["option_d"] = json!("");
    assert_eq!(normalise_mcq(&raw, &McqFields::default()), None);
}

#[test]
fn list_column_with_zero_based_index_answer() {
    let raw = json!({
        "question_id": 12, "question": "Which is a nitrogen fertiliser?",
        "choices": ["MOP", "Urea", "SSP", "Gypsum"], "answer": 1,
        "difficulty": "hard", "domain": "Soil Science"
    });
    let q = normalise_mcq(&raw, &McqFields::default()).unwrap();
    assert_eq!(q.id, "12");
    assert_eq!(q.answer, 'B');
    assert_eq!(q.difficulty, Difficulty::Hard);
    assert_eq!(q.options[1], "Urea");
}

#[test]
fn options_given_as_a_json_string_are_parsed() {
    let raw = json!({
        "id": "s1", "question": "q", "options": "[\"w\", \"x\", \"y\", \"z\"]",
        "answer": "d", "difficulty": "medium"
    });
    let q = normalise_mcq(&raw, &McqFields::default()).unwrap();
    assert_eq!(q.options, vec!["w", "x", "y", "z"]);
    assert_eq!(q.answer, 'D');
    assert_eq!(q.domain, "");
}

#[test]
fn options_given_as_an_object_keep_letter_order() {
    let raw = json!({
        "id": "o1", "question": "q", "options": {"D": "z", "A": "w", "C": "y", "B": "x"},
        "answer": "C", "difficulty": "easy"
    });
    let q = normalise_mcq(&raw, &McqFields::default()).unwrap();
    assert_eq!(q.options, vec!["w", "x", "y", "z"]);
}

#[test]
fn letter_markers_are_stripped_only_when_all_four_have_them() {
    let raw = json!({
        "id": "m1", "question": "q",
        "options": ["A. Urea", "B. DAP", "C. MOP", "D. SSP"],
        "answer": "Option B", "difficulty": "easy"
    });
    let q = normalise_mcq(&raw, &McqFields::default()).unwrap();
    assert_eq!(q.options, vec!["Urea", "DAP", "MOP", "SSP"]);
    assert_eq!(q.answer, 'B');

    let raw = json!({
        "id": "m2", "question": "q", "options": ["A. Urea", "DAP", "MOP", "SSP"],
        "answer": "a", "difficulty": "easy"
    });
    let q = normalise_mcq(&raw, &McqFields::default()).unwrap();
    assert_eq!(q.options[0], "A. Urea");
}

#[test]
fn answer_forms_all_map_to_the_right_letter() {
    let opts: Vec<String> = ["MOP", "Urea", "SSP", "Gypsum"]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    let cases = [
        (json!("b"), Some('B')),
        (json!("(C)"), Some('C')),
        (json!("D."), Some('D')),
        (json!("option a"), Some('A')),
        (json!("2"), Some('B')),
        (json!("Option 4"), Some('D')),
        (json!("C: SSP"), Some('C')),
        (json!("urea"), Some('B')),
        (json!(0), Some('A')),
        (json!(3), Some('D')),
        (json!(4), None),
        (json!("E"), None),
        (json!("potash"), None),
        (json!(null), None),
    ];
    for (raw, want) in cases {
        assert_eq!(answer_letter(&raw, &opts), want, "answer {raw}");
    }
}

#[test]
fn answer_text_matching_two_options_is_rejected() {
    let opts: Vec<String> = ["Urea", "urea", "SSP", "MOP"]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    assert_eq!(answer_letter(&json!("UREA"), &opts), None);
}

#[test]
fn unknown_difficulty_is_dropped() {
    let mut raw = bbk_row("x", "Expert");
    raw["question_type"] = json!("mcq");
    assert_eq!(normalise_mcq(&raw, &McqFields::default()), None);
}

#[test]
fn missing_id_or_question_is_dropped() {
    let mut raw = bbk_row("x", "Easy");
    raw.as_object_mut().unwrap().remove("id");
    assert_eq!(normalise_mcq(&raw, &McqFields::default()), None);
    let mut raw = bbk_row("x", "Easy");
    raw["question"] = json!("   ");
    assert_eq!(normalise_mcq(&raw, &McqFields::default()), None);
}

#[test]
fn custom_field_names_are_honoured() {
    let f = McqFields {
        id: vec!["qno".into()],
        question: vec!["prashn".into()],
        option_columns: vec![],
        option_list: vec!["vikalp".into()],
        answer: vec!["uttar".into()],
        difficulty: vec!["star".into()],
        domain: vec![],
        qtype: vec![],
        mcq_types: vec![],
    };
    let raw = json!({
        "qno": "h1", "prashn": "गेहूं की बुवाई कब करें?",
        "vikalp": ["जून", "नवंबर", "मार्च", "अगस्त"], "uttar": "नवंबर", "star": "Easy"
    });
    let q = normalise_mcq(&raw, &f).unwrap();
    assert_eq!(q.answer, 'B');
}

#[test]
fn mcq_round_trips_through_json_with_lowercase_level() {
    let q = mcq("e1", Difficulty::Medium);
    let text = serde_json::to_string(&q).unwrap();
    assert!(text.contains("\"difficulty\":\"medium\""), "{text}");
    assert_eq!(serde_json::from_str::<Mcq>(&text).unwrap(), q);
}

// ---------- stratified_split ----------

#[test]
fn split_counts_per_level_and_no_overlap() {
    let rows = pool(170);
    let s = stratified_split(&rows, 67, 100, 42).unwrap();
    assert_eq!((s.test.len(), s.dev.len()), (300, 201));
    for l in Difficulty::ALL {
        assert_eq!(s.test.iter().filter(|q| q.difficulty == l).count(), 100);
        assert_eq!(s.dev.iter().filter(|q| q.difficulty == l).count(), 67);
    }
    let test_ids: HashSet<&str> = s.test.iter().map(|q| q.id.as_str()).collect();
    assert!(s.dev.iter().all(|q| !test_ids.contains(q.id.as_str())));
}

#[test]
fn split_is_deterministic_and_seed_dependent() {
    let rows = pool(30);
    let a = stratified_split(&rows, 5, 5, 42).unwrap();
    let b = stratified_split(&rows, 5, 5, 42).unwrap();
    assert_eq!(a, b);
    let c = stratified_split(&rows, 5, 5, 7).unwrap();
    assert!(a.test != c.test, "a new seed should pick other questions");
}

#[test]
fn split_ignores_input_order() {
    let rows = pool(30);
    let mut reversed = rows.clone();
    reversed.reverse();
    assert_eq!(
        stratified_split(&rows, 5, 5, 42).unwrap(),
        stratified_split(&reversed, 5, 5, 42).unwrap()
    );
}

#[test]
fn growing_dev_never_changes_test() {
    let rows = pool(50);
    let small = stratified_split(&rows, 5, 10, 42).unwrap();
    let big = stratified_split(&rows, 30, 10, 42).unwrap();
    assert_eq!(small.test, big.test);
}

#[test]
fn split_order_follows_the_hash_key() {
    let rows = pool(10);
    let s = stratified_split(&rows, 0, 3, 42).unwrap();
    let mut easy: Vec<&Mcq> = rows
        .iter()
        .filter(|q| q.difficulty == Difficulty::Easy)
        .collect();
    easy.sort_by_key(|q| split_key(42, Difficulty::Easy, &q.id));
    let want: Vec<&str> = easy.iter().take(3).map(|q| q.id.as_str()).collect();
    let got: Vec<&str> = s.test.iter().take(3).map(|q| q.id.as_str()).collect();
    assert_eq!(got, want);
}

#[test]
fn split_key_is_sha256_of_seed_level_id() {
    // The key is plain sha256 of the text "42|easy|q7"; "abc" checks the hex
    // encoding against the published FIPS 180-2 test vector.
    assert_eq!(
        split_key(42, Difficulty::Easy, "q7"),
        sha256_hex("42|easy|q7")
    );
    assert_eq!(
        sha256_hex("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn too_few_rows_in_a_level_is_an_error() {
    // 20 easy, 20 medium, but only 10 hard; the split needs 12 + 5 = 17 per level.
    let mut rows = pool(20);
    rows.truncate(50);
    let err = stratified_split(&rows, 5, 12, 42).unwrap_err();
    match err {
        DataError::TooFewRows { level, have, need } => {
            assert_eq!((level.as_str(), have, need), ("hard", 10, 17));
        }
        other => panic!("wrong error {other}"),
    }
}

#[test]
fn duplicate_ids_are_an_error() {
    let mut rows = pool(5);
    rows.push(mcq("easy-0", Difficulty::Hard));
    assert!(matches!(
        stratified_split(&rows, 1, 1, 42),
        Err(DataError::DuplicateId(id)) if id == "easy-0"
    ));
}

// ---------- KCC cleaning and corpus ----------

fn kcc_raw() -> Vec<Value> {
    let mut rows: Vec<Value> = (0..40)
        .map(|i| {
            json!({"questions": format!("Q {i} about pest"),
                   "answers": format!("to spray rogor@{}ml/lit in field", i % 3 + 1)})
        })
        .collect();
    rows.extend((0..200).map(|i| {
        json!({"questions": format!("variety question {i}"),
               "answers": "suitable varieties are jaya and ir-36"})
    }));
    rows.push(json!({"questions": "q 0 about  pest", "answers": "duplicate question row here"}));
    rows.push(json!({"questions": "short", "answers": "ok"}));
    rows.push(json!({"questions": null, "answers": "no question text at all here"}));
    rows
}

#[test]
fn clean_drops_short_empty_and_duplicate_rows() {
    let rows = clean_kcc_rows(&kcc_raw());
    assert_eq!(rows.len(), 240);
    let qs: HashSet<&str> = rows.iter().map(|r| r.question.as_str()).collect();
    assert_eq!(qs.len(), rows.len());
    assert!(
        rows.iter()
            .all(|r| r.answer.chars().count() >= MIN_KCC_ANSWER_CHARS)
    );
    assert!(rows.iter().all(|r| r.id.starts_with("kcc-")));
    assert_eq!(rows[0].question, "q 0 about pest");
}

#[test]
fn clean_accepts_data_gov_column_names_and_crop() {
    let raw = vec![json!({
        "QueryText": "  Whitefly  in\tCOTTON ", "KccAns": "Spray neem oil 5 ml per litre",
        "Crop": "Cotton"
    })];
    let rows = clean_kcc_rows(&raw);
    assert_eq!(
        rows,
        vec![KccRow {
            id: "kcc-0".into(),
            question: "whitefly in cotton".into(),
            answer: "spray neem oil 5 ml per litre".into(),
            crop: Some("cotton".into()),
        }]
    );
}

#[test]
fn hindi_answer_length_counts_characters_not_bytes() {
    // 12 characters but 35 UTF-8 bytes (each Devanagari char is 3 bytes): too short.
    let short = "नीम तेल डालो";
    assert!(short.len() >= MIN_KCC_ANSWER_CHARS);
    assert!(short.chars().count() < MIN_KCC_ANSWER_CHARS);
    let raw = vec![json!({"questions": "सफेद मक्खी", "answers": short})];
    assert!(clean_kcc_rows(&raw).is_empty());
}

#[test]
fn ids_point_back_to_the_raw_row() {
    let raw = vec![
        json!({"questions": "", "answers": "this row is skipped entirely"}),
        json!({"questions": "kept", "answers": "this row is kept as kcc-1"}),
    ];
    assert_eq!(clean_kcc_rows(&raw)[0].id, "kcc-1");
}

#[test]
fn corpus_excludes_ids_and_formats_text() {
    let rows = clean_kcc_rows(&kcc_raw());
    let exclude: HashSet<String> = rows.iter().take(30).map(|r| r.id.clone()).collect();
    let corpus = build_corpus(&rows, &exclude, 100, 42);
    assert_eq!(corpus.len(), 100);
    assert!(corpus.iter().all(|d| !exclude.contains(&d.id)));
    assert!(corpus.iter().all(|d| d.text.starts_with("Q: ")));
    assert!(corpus.iter().all(|d| d.text.contains(" A: ")));
}

#[test]
fn corpus_is_deterministic_and_caps_at_pool_size() {
    let rows = clean_kcc_rows(&kcc_raw());
    let none = HashSet::new();
    assert_eq!(
        build_corpus(&rows, &none, 50, 42),
        build_corpus(&rows, &none, 50, 42)
    );
    assert_eq!(build_corpus(&rows, &none, 10_000, 42).len(), rows.len());
    assert!(build_corpus(&rows, &none, 0, 42).is_empty());
}

// ---------- files ----------

#[test]
fn jsonl_round_trip_creates_folders() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a/b/test.jsonl");
    let rows = pool(2);
    write_jsonl(&path, &rows).unwrap();
    assert_eq!(read_jsonl::<Mcq>(&path).unwrap(), rows);
}

#[test]
fn read_jsonl_skips_blank_lines_and_names_the_bad_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.jsonl");
    std::fs::write(&path, "{\"id\":\"a\",\"text\":\"t\"}\n\n{not json}\n").unwrap();
    match read_jsonl::<Doc>(&path).unwrap_err() {
        DataError::Json { line, .. } => assert_eq!(line, 3),
        other => panic!("wrong error {other}"),
    }
}

#[test]
fn read_missing_file_is_io_error() {
    let dir = tempfile::tempdir().unwrap();
    let err = read_jsonl::<Doc>(&dir.path().join("none.jsonl")).unwrap_err();
    assert!(matches!(err, DataError::Io { .. }));
}

#[test]
fn sha256_file_matches_known_digest_and_changes_with_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.txt");
    std::fs::write(&path, "abc").unwrap();
    let h1 = sha256_file(&path).unwrap();
    assert_eq!(
        h1,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    std::fs::write(&path, "abd").unwrap();
    assert!(sha256_file(&path).unwrap() != h1);
}

#[test]
fn difficulty_parse_and_names() {
    assert_eq!(Difficulty::parse("EASY"), Some(Difficulty::Easy));
    assert_eq!(Difficulty::parse("difficult"), Some(Difficulty::Hard));
    assert_eq!(Difficulty::parse(""), None);
    let names: Vec<&str> = Difficulty::ALL.iter().map(|d| d.as_str()).collect();
    assert_eq!(names, vec!["easy", "medium", "hard"]);
}
