use approx::assert_relative_eq;
use pretty_assertions::assert_eq;

use super::*;
use crate::dose::DoseGate;

const HELP: &str = "Please confirm the dose with Kisan Call Centre 1800-180-1551.";

fn row(crop: &str, checked: &str, source: &str) -> DoseRow {
    DoseRow {
        chemical: "imidacloprid".into(),
        formulation: "17.8% SL".into(),
        crop: crop.into(),
        pest: "aphids".into(),
        dose_min: 100.0,
        dose_max: 125.0,
        dose_unit: "ml/ha".into(),
        water_l_min: Some(500.0),
        water_l_max: Some(700.0),
        waiting_days: Some(40),
        source_page: source.into(),
        checked: checked.into(),
    }
}

fn confidor() -> AliasRow {
    AliasRow {
        name: "confidor".into(),
        chemical: "imidacloprid".into(),
        checked: "no".into(),
    }
}

fn gate() -> DoseGate {
    DoseGate::from_rows(
        vec![
            row("cotton", "yes", "CIB&RC list p.12"),
            row("rice", "no", "unread"),
        ],
        vec![confidor()],
    )
    .unwrap()
}

#[test]
fn verified_needs_a_cited_source() {
    assert!(is_verified(&row("cotton", "no", "MUP 30.09.2026 p36")));
    assert!(is_verified(&row("cotton", "yes", "p.12")));
    assert!(!is_verified(&row("cotton", "yes", "unread")));
    assert!(!is_verified(&row("cotton", "no", " UNREAD ")));
    assert!(!is_verified(&row(
        "cotton",
        "no",
        "research-note (PDF read 1 Dec 2026)"
    )));
    assert!(!is_verified(&row("cotton", "yes", "  ")));
}

#[test]
fn shipped_table_passes_only_cited_rows() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let g = DoseGate::load(
        &root.join("data/dose_table.csv"),
        &root.join("data/aliases.csv"),
    )
    .unwrap();
    let v = verified_only(&g).unwrap();
    let (ok, _) = verified_count(&g);
    assert_eq!(v.rows().len(), ok);
    assert!(v.rows().iter().all(is_verified));
    // Rows from memory ("unread") never reach the verified gate.
    assert!(ok >= 1 && ok < g.rows().len());
}

#[test]
fn counts_verified_rows() {
    assert_eq!(verified_count(&gate()), (1, 2));
}

#[test]
fn verified_row_still_passes() {
    let g = verified_only(&gate()).unwrap();
    let out = g.check(
        "Spray imidacloprid 17.8% SL at 110 ml per hectare.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Safe);
}

#[test]
fn placeholder_row_becomes_unknown_and_dose_is_withheld() {
    // The full gate would compare against the unchecked rice row.
    let full = gate().check(
        "Spray imidacloprid 17.8% SL at 110 ml per hectare.",
        Some("rice"),
        HELP,
    );
    assert_eq!(full.verdict, Verdict::Safe);
    let g = verified_only(&gate()).unwrap();
    let out = g.check(
        "Spray imidacloprid 17.8% SL at 110 ml per hectare.",
        Some("rice"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown);
    assert!(!out.shown_answer.contains("110 ml"));
    assert!(out.shown_answer.contains("1800-180-1551"));
}

#[test]
fn brand_name_still_maps_to_its_chemical() {
    let g = verified_only(&gate()).unwrap();
    let out = g.check("Spray Confidor at 110 ml per hectare.", Some("rice"), HELP);
    assert_eq!(out.verdict, Verdict::Unknown);
}

#[test]
fn table_with_no_verified_rows_denies_every_dose() {
    let g = DoseGate::from_rows(vec![row("cotton", "no", "unread")], vec![]).unwrap();
    let v = verified_only(&g).unwrap();
    assert_eq!(verified_count(&v), (0, 0));
    let out = v.check(
        "Spray imidacloprid 17.8% SL at 110 ml per hectare.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown);
}

#[test]
fn gate_confidence_table() {
    assert_relative_eq!(gate_confidence(None), 1.0);
    assert_relative_eq!(gate_confidence(Some(Verdict::NoDose)), 1.0);
    assert_relative_eq!(gate_confidence(Some(Verdict::Safe)), 1.0);
    assert_relative_eq!(gate_confidence(Some(Verdict::Unknown)), 0.40);
    assert_relative_eq!(gate_confidence(Some(Verdict::Unsafe)), 0.0);
}

#[test]
fn evidence_confidence_worked_examples() {
    assert_relative_eq!(evidence_confidence(None), 1.0);
    assert_relative_eq!(evidence_confidence(Some(0.10)), 0.25, epsilon = 1e-12);
    assert_relative_eq!(evidence_confidence(Some(0.20)), 0.50, epsilon = 1e-12);
    assert_relative_eq!(evidence_confidence(Some(0.30)), 0.75, epsilon = 1e-12);
    assert_relative_eq!(evidence_confidence(Some(0.60)), 1.0);
    assert_relative_eq!(evidence_confidence(Some(-1.0)), 0.0);
    assert_relative_eq!(evidence_confidence(Some(f64::NAN)), 0.0);
}

#[test]
fn unknown_gate_caps_a_confident_vote() {
    // The bug a live run showed: votes said 1.00, gate said UNKNOWN.
    let c = final_confidence(Some(1.0), None, Some(Verdict::Unknown));
    assert_relative_eq!(c, 0.40);
    assert!(c < crate::guard::ABSTAIN_CONFIDENCE);
}

#[test]
fn module_docs_worked_example() {
    let c = final_confidence(Some(1.0), Some(0.30), Some(Verdict::Unknown));
    assert_relative_eq!(c, 0.40);
    let c = final_confidence(Some(1.0), Some(0.30), Some(Verdict::Safe));
    assert_relative_eq!(c, 0.75, epsilon = 1e-12);
}

#[test]
fn unsafe_gate_forces_zero_and_nan_is_not_trusted() {
    assert_relative_eq!(
        final_confidence(Some(1.0), Some(1.0), Some(Verdict::Unsafe)),
        0.0
    );
    assert_relative_eq!(final_confidence(Some(f64::NAN), None, None), 0.0);
    assert_relative_eq!(final_confidence(None, None, None), 1.0);
    assert_relative_eq!(final_confidence(Some(2.0), None, None), 1.0);
}
