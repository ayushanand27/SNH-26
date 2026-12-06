use std::path::PathBuf;

use pretty_assertions::assert_eq;

use super::*;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn gate() -> DoseGate {
    DoseGate::load_with_banned(
        &repo().join("data/dose_table.csv"),
        &repo().join("data/aliases.csv"),
        &repo().join("data/banned.csv"),
    )
    .and_then(|g| kisanroute_core::safety::verified_only(&g))
    .unwrap()
}

fn row(q: &str, a: &str) -> RawRow {
    RawRow {
        questions: Some(q.into()),
        answers: Some(a.into()),
    }
}

#[test]
fn rows_without_an_answer_or_a_chemical_are_not_counted_as_dose_answers() {
    let rows = vec![
        row(
            "how to apply for kisan credit card",
            "consult the local bank branch.",
        ),
        row("anything", "   "),
        row(
            "aphid in mustard",
            "spray imidacloprid 17.8% SL at 0.5 ml per litre of water.",
        ),
    ];
    let r = audit(&gate(), &rows, "call 1800-180-1551");
    assert_eq!(r.rows, 2);
    assert_eq!(r.with_chemical_or_dose, 1);
    assert_eq!(r.verdicts.values().sum::<usize>(), 1);
}

#[test]
fn verdict_counts_add_up_and_examples_are_capped() {
    let rows: Vec<RawRow> = (0..20)
        .map(|i| {
            row(
                &format!("q{i}"),
                "spray monocrotophos 36% SL at 500 ml per acre.",
            )
        })
        .collect();
    let r = audit(&gate(), &rows, "call 1800-180-1551");
    assert_eq!(r.with_chemical_or_dose, 20);
    assert_eq!(r.verdicts.values().sum::<usize>(), 20);
    assert!(r.examples.values().all(|l| l.len() <= EXAMPLES_PER_KIND));
}

#[test]
fn null_fields_in_the_raw_file_are_read_as_empty() {
    let r: RawRow = serde_json::from_str(r#"{"questions": null, "answers": null}"#).unwrap();
    assert_eq!(audit(&gate(), &[r], "h").rows, 0);
}

#[test]
fn report_is_deterministic_and_percentages_use_integers() {
    let rows = vec![row("q", "spray imidacloprid at 1 ml per litre.")];
    let a = audit(&gate(), &rows, "h");
    let b = audit(&gate(), &rows, "h");
    assert_eq!(a, b);
    assert_eq!(pct(1, 3), "33.3");
    assert_eq!(pct(0, 0), "0.0");
}
