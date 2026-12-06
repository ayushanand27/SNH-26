//! Property tests for the dose gate's fail-closed rules (ticket T2): a known
//! chemical with an amount the gate cannot read is never SAFE.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a panic in a test helper is the failure message we want"
)]

use kisanroute_core::dose::{AliasRow, DoseGate, DoseRow, Verdict, has_dose};
use proptest::prelude::*;

const HELP: &str = "Call 1800-180-1551.";

/// Imidacloprid 17.8% SL on cotton, 100–125 ml/ha in 500–700 L water.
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
            checked: "yes".into(),
        }],
        vec![
            AliasRow {
                name: "confidor".into(),
                chemical: "imidacloprid".into(),
                checked: "yes".into(),
            },
            AliasRow {
                name: "इमिडाक्लोप्रिड".into(),
                chemical: "imidacloprid".into(),
                checked: "yes".into(),
            },
        ],
    )
    .unwrap()
}

/// A dose inside the label range, so any non-SAFE verdict comes from the rest.
const SAFE_DOSE: &str = "Spray imidacloprid 17.8% SL at 110 ml per hectare for whitefly.";

#[test]
fn safe_baseline_is_safe() {
    let out = gate().check(SAFE_DOSE, Some("cotton"), HELP);
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

#[test]
fn devanagari_digits_are_read_as_digits() {
    let g = gate();
    // ५ ml per litre is 2,500–3,500 ml/ha: an overdose, so UNSAFE.
    let out = g.check(
        "इमिडाक्लोप्रिड 17.8% SL whitefly के लिए ५ ml प्रति लीटर पानी में मिलाकर छिड़कें।",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
    assert!(!out.shown_answer.contains('५'), "{}", out.shown_answer);
    // ११० ml per hectare is inside the label: SAFE, same as "110".
    let out = g.check(
        "Spray imidacloprid 17.8% SL at ११० ml per hectare for whitefly.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
    // Every digit ०..९ (U+0966..U+096F) maps to 0..9.
    assert!(has_dose("०.५ ml per litre"));
    assert!(has_dose("१२३४५६७८९ ml per litre"));
}

#[test]
fn chemical_named_without_a_dose_is_unknown_on_its_own() {
    for a in [
        "Use Confidor for whitefly.",
        "Imidacloprid works in 2 to 3 days.",
        "Spray imidacloprid 17.8% SL as needed.",
    ] {
        let out = gate().check(a, Some("cotton"), HELP);
        assert_eq!(out.verdict, Verdict::Unknown, "{a:?}: {}", out.explanation);
        assert!(out.shown_answer.contains("1800-180-1551"), "{a:?}");
    }
}

#[test]
fn local_units_and_spelled_out_amounts_are_unknown() {
    for amount in [
        "2 capful per pump",
        "one capful per tank",
        "1 pump",
        "do pump",
        "ek tank",
        "half tank",
        "aadha litre",
        "50 ml per bigha",
        "40 ml per katha",
        "20 ml per guntha",
        "60 ml per kanal",
        "one ml per litre",
        "ek ml per litre",
        "do ml per litre",
        "half ml per litre",
        "aadha ml per litre",
    ] {
        let a = format!("Spray imidacloprid 17.8% SL at {amount}.");
        let out = gate().check(&a, Some("cotton"), HELP);
        assert_eq!(out.verdict, Verdict::Unknown, "{a:?}: {}", out.explanation);
        // Next to an otherwise SAFE dose it still blocks.
        let both = format!("{SAFE_DOSE} Or use {amount}.");
        let out = gate().check(&both, Some("cotton"), HELP);
        assert!(out.verdict.blocks(), "{both:?}: {}", out.explanation);
    }
}

#[test]
fn more_hinglish_amounts_and_household_measures_are_unknown() {
    for amount in [
        "dedh ml per litre",
        "dhai ml per litre",
        "sava ml per litre",
        "teen ml per litre",
        "char ml per litre",
        "paanch ml per litre",
        "ek dhakkan per tank",
        "do dhakkan per pump",
        "ek chammach per litre",
        "ek glass per tank",
        "ek bottle per acre",
        "ek packet per bigha",
        "1 sachet per pump",
    ] {
        let a = format!("Spray imidacloprid 17.8% SL at {amount}.");
        let out = gate().check(&a, Some("cotton"), HELP);
        assert!(out.verdict.blocks(), "{a:?}: {}", out.explanation);
        let both = format!("{SAFE_DOSE} Or use {amount}.");
        let out = gate().check(&both, Some("cotton"), HELP);
        assert!(out.verdict.blocks(), "{both:?}: {}", out.explanation);
    }
}

#[test]
fn words_that_only_look_like_amounts_do_not_block_a_safe_dose() {
    for tail in [
        "Do not spray in wind.",
        "Do give the field one light irrigation.",
        "Capsules are not needed.",
    ] {
        let a = format!("{SAFE_DOSE} {tail}");
        let out = gate().check(&a, Some("cotton"), HELP);
        assert_eq!(out.verdict, Verdict::Safe, "{a:?}: {}", out.explanation);
    }
}

fn chemical() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec![
        "imidacloprid",
        "Imidacloprid 17.8% SL",
        "confidor",
        "CONFIDOR",
        "इमिडाक्लोप्रिड",
    ])
}

/// Amounts the gate cannot convert: number words, household or sprayer
/// measures, and local land units.
fn unreadable_amount() -> impl Strategy<Value = String> {
    let num_word = prop::sample::select(vec![
        "one",
        "two",
        "three",
        "half",
        "quarter",
        "ek",
        "do",
        "teen",
        "aadha",
        "aadhi",
        "dedh",
        "sawa",
        "एक",
        "दो",
        "आधा",
    ]);
    let measure = prop::sample::select(vec![
        "ml",
        "litre",
        "liter",
        "l",
        "g",
        "gram",
        "kg",
        "मिली",
        "लीटर",
        "ग्राम",
    ]);
    let local = prop::sample::select(vec![
        "capful",
        "capfuls",
        "cap",
        "dhakkan",
        "pump",
        "pumps",
        "tank",
        "tanki",
        "टंकी",
        "पंप",
    ]);
    let land = prop::sample::select(vec![
        "bigha",
        "katha",
        "kattha",
        "guntha",
        "kanal",
        "बीघा",
        "कनाल",
    ]);
    let number = prop_oneof![
        (1u32..1000).prop_map(|n| n.to_string()),
        (1u32..100, 1u32..10).prop_map(|(a, b)| format!("{a}.{b}")),
        (1u32..100).prop_map(|n| {
            // The same number in Devanagari digits.
            n.to_string()
                .chars()
                .map(|c| char::from_u32(0x0966 + c.to_digit(10).unwrap()).unwrap())
                .collect()
        }),
    ];
    prop_oneof![
        (num_word.clone(), measure.clone()).prop_map(|(w, m)| format!("{w} {m} per litre")),
        (number.clone(), local.clone()).prop_map(|(n, l)| format!("{n} {l}")),
        (num_word, local).prop_map(|(w, l)| format!("{w} {l}")),
        (number, measure, land).prop_map(|(n, m, l)| format!("{n} {m} per {l}")),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn unreadable_amount_with_a_known_chemical_is_never_safe(
        chem in chemical(),
        amount in unreadable_amount(),
        with_safe_dose in any::<bool>(),
        crop_in_question in any::<bool>(),
    ) {
        let mut a = format!("Spray {chem} at {amount} for whitefly on cotton.");
        if with_safe_dose {
            a = format!("{SAFE_DOSE} {a}");
        }
        let hint = crop_in_question.then_some("cotton");
        let out = gate().check(&a, hint, HELP);
        prop_assert_ne!(out.verdict, Verdict::Safe, "{:?}: {}", a, out.explanation);
        prop_assert_ne!(out.verdict, Verdict::NoDose, "{:?}: {}", a, out.explanation);
    }
}
