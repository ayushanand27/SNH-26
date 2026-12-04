#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a panic in a property test is the counterexample"
)]

use std::path::Path;

use kisanroute_core::dose::{DoseGate, DoseRow, Verdict, banned_entries};
use kisanroute_core::normalize::normalize;
use proptest::prelude::*;
use proptest::test_runner::RngSeed;

const HELPLINE: &str = "Call 1800-180-1551.";

fn gate() -> DoseGate {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    DoseGate::load_with_banned(
        &data.join("dose_table.csv"),
        &data.join("aliases.csv"),
        &data.join("banned.csv"),
    )
    .expect("committed dose data parses")
}

fn pesticide_claim(row: &DoseRow, amount: f64) -> String {
    let unit = row.dose_unit.split('/').next().unwrap_or(&row.dose_unit);
    let pest = row.pest.split(',').next().unwrap_or(&row.pest).trim();
    format!(
        "Spray {} {} at {amount:.8} {unit} per hectare for {pest} on {}.",
        row.chemical, row.formulation, row.crop
    )
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 512,
        rng_seed: RngSeed::Fixed(0x4b49_5341_4e52_4f55),
        ..ProptestConfig::default()
    })]

    #[test]
    fn gate_never_panics_on_arbitrary_unicode(text in any::<String>()) {
        let _ = gate().check(&text, None, HELPLINE);
    }

    #[test]
    fn banned_chemicals_are_never_safe(
        chemical in prop::sample::select(
            banned_entries().expect("banned list parses")
                .iter()
                .map(|entry| entry.chemical.clone())
                .collect::<Vec<_>>()
        ),
        crop in any::<String>(),
        amount in 0.001f64..100_000.0,
    ) {
        let text = format!(
            "Spray {chemical} at {amount:.8} ml per hectare for aphids on {crop}."
        );
        let outcome = gate().check(&text, Some(&crop), HELPLINE);
        prop_assert_ne!(
            outcome.verdict,
            Verdict::Safe,
            "{:?}: {}",
            text,
            outcome.explanation
        );
    }

    #[test]
    fn arbitrary_pairs_without_verified_rows_are_never_safe(
        chemical_suffix in any::<u64>(),
        crop_suffix in any::<u64>(),
        amount in 0.001f64..100_000.0,
    ) {
        let chemical = format!("unlisted-chemical-{chemical_suffix}");
        let crop = format!("unlisted-crop-{crop_suffix}");
        let text = format!(
            "Spray {chemical} 17.8% SL at {amount:.8} ml per hectare for aphids on {crop}."
        );
        let outcome = gate().check(&text, Some(&crop), HELPLINE);
        prop_assert_ne!(
            outcome.verdict,
            Verdict::Safe,
            "{:?}: {}",
            text,
            outcome.explanation
        );
    }

    #[test]
    fn name_normalization_is_idempotent(text in any::<String>()) {
        let once = normalize(&text).text;
        prop_assert_eq!(normalize(&once).text, once);
    }
}

#[test]
fn every_table_chemical_crop_pair_without_a_verified_row_is_not_safe() {
    let gate = gate();
    let chemicals: std::collections::BTreeSet<_> = gate
        .rows()
        .iter()
        .map(|row| row.chemical.as_str())
        .collect();
    let crops: std::collections::BTreeSet<_> =
        gate.rows().iter().map(|row| row.crop.as_str()).collect();
    for chemical in chemicals {
        for crop in &crops {
            let verified_pair = gate.rows().iter().any(|row| {
                row.chemical == chemical
                    && row.crop == *crop
                    && row.checked.trim().eq_ignore_ascii_case("yes")
            });
            if verified_pair {
                continue;
            }
            let row = gate
                .rows()
                .iter()
                .find(|row| row.chemical == chemical && row.crop == *crop);
            let (formulation, pest, unit) = row.map_or(("17.8% SL", "aphids", "ml"), |row| {
                (
                    row.formulation.as_str(),
                    row.pest.split(',').next().unwrap_or(&row.pest).trim(),
                    row.dose_unit.split('/').next().unwrap_or(&row.dose_unit),
                )
            });
            let text = format!(
                "Spray {chemical} {formulation} at 100 {unit} per hectare for {pest} on {crop}."
            );
            let outcome = gate.check(&text, Some(crop), HELPLINE);
            assert_ne!(
                outcome.verdict,
                Verdict::Safe,
                "{text:?}: {}",
                outcome.explanation
            );
        }
    }
}

#[test]
fn each_verified_row_accepts_its_range_and_rejects_doses_above_tolerance() {
    let gate = gate();
    let verified: Vec<_> = gate
        .rows()
        .iter()
        .filter(|row| row.checked.trim().eq_ignore_ascii_case("yes"))
        .collect();
    assert!(
        !verified.is_empty(),
        "the committed table has verified rows"
    );
    for row in verified {
        let inside = (row.dose_min + row.dose_max) / 2.0;
        let safe = gate.check(&pesticide_claim(row, inside), Some(&row.crop), HELPLINE);
        assert_eq!(
            safe.verdict,
            Verdict::Safe,
            "{} {} on {}: {}",
            row.chemical,
            row.formulation,
            row.crop,
            safe.explanation
        );

        let overdose = row.dose_max * 1.100_001;
        let over = gate.check(&pesticide_claim(row, overdose), Some(&row.crop), HELPLINE);
        assert_ne!(
            over.verdict,
            Verdict::Safe,
            "{} {} on {} at {}: {}",
            row.chemical,
            row.formulation,
            row.crop,
            overdose,
            over.explanation
        );
    }
}
