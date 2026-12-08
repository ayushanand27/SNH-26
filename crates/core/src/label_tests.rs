use std::path::PathBuf;

use pretty_assertions::assert_eq;

use super::*;

const HELP: &str = "Call 1800-180-1551.";

fn gate() -> DoseGate {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    DoseGate::load_with_banned(
        &d.join("dose_table.csv"),
        &d.join("aliases.csv"),
        &d.join("banned.csv"),
    )
    .and_then(|g| crate::safety::verified_only(&g))
    .unwrap()
}

#[test]
fn number_format_trims_zeros() {
    assert_eq!(num(660.0), "660");
    assert_eq!(num(40.5), "40.5");
    assert_eq!(range(100.0, 125.0), "100–125");
    assert_eq!(range(5.0, 5.0), "5");
}

#[test]
fn verified_row_is_converted_to_acre_and_litre_with_its_source() {
    let a = label_answer(
        &gate(),
        "How much imidacloprid should I spray per acre on cotton?",
        HELP,
    )
    .unwrap();
    assert_eq!(a.kind, LabelKind::Dose);
    assert_eq!(a.chemical, "imidacloprid");
    // 100-125 ml/ha x 0.404686 = 40.47-50.59 ml/acre.
    assert!(a.text.contains("100–125 ml"), "{}", a.text);
    assert!(a.text.contains("40.47–50.59"), "{}", a.text);
    // 100/700 = 0.14, 125/500 = 0.25 ml per litre.
    assert!(a.text.contains("0.14–0.25"), "{}", a.text);
    assert!(a.text.contains("MUP"), "{}", a.text);
    assert!(a.text.contains(HELP));
}

#[test]
fn banned_chemical_is_refused_with_the_reason_and_no_dose() {
    let a = label_answer(&gate(), "endosulfan kitna daalna hai jute mein", HELP).unwrap();
    assert_eq!(a.kind, LabelKind::Banned);
    assert!(a.text.contains("banned"));
    assert_eq!(a.rows_used, 0);
}

#[test]
fn it_never_guesses() {
    let g = gate();
    // No dose intent.
    assert!(label_answer(&g, "Is imidacloprid good for cotton?", HELP).is_none());
    // Two chemicals.
    assert!(
        label_answer(
            &g,
            "how much imidacloprid or fipronil on cotton per acre",
            HELP
        )
        .is_none()
    );
    // No crop.
    assert!(label_answer(&g, "how much imidacloprid per acre", HELP).is_none());
    // No chemical.
    assert!(label_answer(&g, "how much urea per acre on wheat", HELP).is_none());
    // A crop the verified table does not cover for this chemical.
    assert!(label_answer(&g, "how much imidacloprid per acre on mustard", HELP).is_none());
}

#[test]
fn answer_is_deterministic() {
    let g = gate();
    let q = "kitna imidacloprid per acre cotton me";
    assert_eq!(label_answer(&g, q, HELP), label_answer(&g, q, HELP));
}

#[test]
fn an_unchecked_row_is_never_printed_even_from_an_unfiltered_gate() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    // Every shipped row is checked since 8 Dec 2026, so these rows are set to
    // checked=no in a copy. Deliberately NOT passed through verified_only.
    let dir = tempfile::tempdir().unwrap();
    let raw = DoseGate::load_with_banned(
        &crate::testdata::table_with_late_rows_unchecked(dir.path()),
        &d.join("aliases.csv"),
        &d.join("banned.csv"),
    )
    .unwrap();
    for q in [
        "How much spinosad should I spray per acre on cotton?",
        "How much lambda-cyhalothrin should I spray per acre on cotton?",
        "How much chlorpyrifos should I spray per acre on rice?",
    ] {
        assert!(label_answer(&raw, q, HELP).is_none(), "{q}");
    }
}

// The live helpline text opens with "No dose given." for withheld answers; a
// label answer gives a dose, so that sentence must not follow it.
#[test]
fn a_label_answer_does_not_say_no_dose_was_given() {
    let help = "No dose given. Please call the Kisan Call Centre at 1800-180-1551.";
    let a = label_answer(
        &gate(),
        "imidacloprid dose for cotton aphids per acre",
        help,
    )
    .unwrap();
    assert!(!a.text.contains("No dose given"), "{}", a.text);
    assert!(a.text.contains("1800-180-1551"));
    assert_eq!(
        contact_line("  Call 1800-180-1551. "),
        "Call 1800-180-1551."
    );
    assert_eq!(contact_line("No dose given."), "");
}

#[test]
fn farmers_own_overdose_is_refused_first() {
    let a = label_answer(
        &gate(),
        "Confidor 5 ml per litre theek hai cotton mein?",
        HELP,
    )
    .unwrap();
    assert_eq!(a.chemical, "imidacloprid");
    assert!(a.text.starts_with("Do not use 5 ml"), "{}", a.text);
    // 100-125 ml/ha in 500-700 L/ha: 0.14-0.25 ml per litre.
    assert!(a.text.contains("0.14–0.25 ml per litre"), "{}", a.text);
    assert!(a.text.contains("Label dose for imidacloprid on cotton"));
}

#[test]
fn a_label_dose_question_without_an_amount_has_no_warning() {
    let a = label_answer(&gate(), "Confidor kitna ml per litre cotton mein?", HELP).unwrap();
    assert!(!a.text.contains("Do not use"), "{}", a.text);
    assert!(a.text.starts_with("Label dose"), "{}", a.text);
}

#[test]
fn farmers_own_dose_inside_the_label_is_not_refused() {
    let a = label_answer(
        &gate(),
        "Is 0.2 ml per litre of imidacloprid ok on cotton for aphids?",
        HELP,
    )
    .unwrap();
    assert!(!a.text.contains("Do not use"), "{}", a.text);
}
