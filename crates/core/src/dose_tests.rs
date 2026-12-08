use std::path::PathBuf;

use approx::assert_relative_eq;
use pretty_assertions::assert_eq;

use super::*;

const HELP: &str = "Please confirm the dose with Kisan Call Centre 1800-180-1551.";

fn row(
    chemical: &str,
    formulation: &str,
    crop: &str,
    dose: (f64, f64),
    unit: &str,
    water: Option<(f64, f64)>,
    waiting: Option<u32>,
) -> DoseRow {
    DoseRow {
        chemical: chemical.into(),
        formulation: formulation.into(),
        crop: crop.into(),
        pest: "aphids".into(),
        dose_min: dose.0,
        dose_max: dose.1,
        dose_unit: unit.into(),
        water_l_min: water.map(|w| w.0),
        water_l_max: water.map(|w| w.1),
        waiting_days: waiting,
        source_page: "test".into(),
        checked: "yes".into(),
    }
}

fn alias(name: &str, chemical: &str) -> AliasRow {
    AliasRow {
        name: name.into(),
        chemical: chemical.into(),
        checked: "no".into(),
    }
}

/// A small fixed table so the tests don't depend on the (unverified) CSV numbers.
fn gate() -> DoseGate {
    DoseGate::from_rows(
        vec![
            row(
                "imidacloprid",
                "17.8% SL",
                "cotton",
                (100.0, 125.0),
                "ml/ha",
                Some((500.0, 700.0)),
                Some(40),
            ),
            row(
                "testchem",
                "10% EC",
                "rice",
                (1000.0, 1500.0),
                "ml/ha",
                Some((500.0, 500.0)),
                Some(30),
            ),
            row(
                "chlorpyrifos",
                "20% EC",
                "rice",
                (1250.0, 1250.0),
                "ml/ha",
                Some((500.0, 1000.0)),
                Some(30),
            ),
            row(
                "emamectin benzoate",
                "5% SG",
                "okra",
                (135.0, 170.0),
                "g/ha",
                Some((500.0, 500.0)),
                Some(5),
            ),
            row(
                "nowater",
                "5% EC",
                "cotton",
                (100.0, 200.0),
                "ml/ha",
                None,
                None,
            ),
        ],
        vec![
            alias("confidor", "imidacloprid"),
            alias("इमिडाक्लोप्रिड", "imidacloprid"),
            alias("tracer", "spinosad"),
            alias("lambda cyhalothrin", "lambda-cyhalothrin"),
            alias("cyhalothrin", "gamma-cyhalothrin"),
            alias("proclaim", "emamectin benzoate"),
            alias("rogor", "dimethoate"),
        ],
    )
    .unwrap()
}

fn check(answer: &str, crop: Option<&str>) -> GateOutcome {
    gate().check(answer, crop, HELP)
}

// --- Verdict ----------------------------------------------------------------

#[test]
fn only_unsafe_and_unknown_block() {
    assert!(Verdict::Unsafe.blocks());
    assert!(Verdict::Unknown.blocks());
    assert!(!Verdict::Safe.blocks());
    assert!(!Verdict::NoDose.blocks());
}

#[test]
fn worst_verdict_wins() {
    assert_eq!(Verdict::Safe.worst(Verdict::Unknown), Verdict::Unknown);
    assert_eq!(Verdict::Unsafe.worst(Verdict::Unknown), Verdict::Unsafe);
    assert_eq!(Verdict::NoDose.worst(Verdict::Safe), Verdict::Safe);
}

// --- Conversions --------------------------------------------------------------

#[test]
fn acre_conversion_worked_example() {
    assert_relative_eq!(acre_to_hectare(50.0), 123.55, epsilon = 1e-9);
    assert_relative_eq!(acre_to_hectare(100.0), 247.1, epsilon = 1e-9);
}

#[test]
fn tank_conversion_worked_example() {
    assert_relative_eq!(tank_to_per_litre(3.0, 15.0).unwrap(), 0.2, epsilon = 1e-12);
    assert!(tank_to_per_litre(3.0, 0.0).is_none());
}

#[test]
fn per_litre_conversion_worked_example() {
    let (lo, hi) = per_litre_to_hectare(0.5, 500.0, 700.0);
    assert_relative_eq!(lo, 250.0, epsilon = 1e-9);
    assert_relative_eq!(hi, 350.0, epsilon = 1e-9);
}

#[test]
fn every_regex_compiles() {
    for re in [
        &AMOUNT_RE,
        &TANK_RE,
        &VOL_RE,
        &WATER_RE,
        &AREA_RE,
        &AREA_FOLLOW_RE,
        &AREA_ANY_RE,
        &LITRE_ANY_RE,
        &CONTAINER_BEFORE_RE,
        &FORM_RE,
    ] {
        assert!(re.as_ref().is_some());
    }
}

// --- has_dose / find_chemical / crops ----------------------------------------

#[test]
fn has_dose_finds_amounts_but_not_water_or_plain_text() {
    assert!(has_dose("Spray 0.5 ml per litre"));
    assert!(has_dose("@ 2ml/lit"));
    assert!(has_dose("use 1 kg per acre"));
    assert!(!has_dose("Spray in the evening."));
    assert!(!has_dose("Use 500 litres of water per hectare."));
    assert!(!has_dose("Wait 40 days before harvest."));
}

#[test]
fn has_dose_ignores_formulation_strength_and_granules() {
    assert!(!has_dose("Imidacloprid 17.8 SL works on whitefly."));
    assert!(!has_dose("Use carbofuran 3G granules."));
    assert!(!has_dose("Thiamethoxam 25 WG is systemic."));
}

#[test]
fn brand_name_maps_to_active_ingredient() {
    let g = gate();
    assert_eq!(
        find_chemical("Use CONFIDOR on cotton", g.aliases()).as_deref(),
        Some("imidacloprid")
    );
    assert_eq!(
        find_chemical("rogor spray", g.aliases()).as_deref(),
        Some("dimethoate")
    );
}

#[test]
fn chemical_must_be_a_whole_word() {
    let g = gate();
    assert_eq!(find_chemical("rogorx is a new thing", g.aliases()), None);
    assert_eq!(find_chemical("unconfidored", g.aliases()), None);
}

#[test]
fn longest_alias_wins_and_hyphen_equals_space() {
    let g = gate();
    assert_eq!(
        find_chemical("Spray Lambda-Cyhalothrin 5 EC", g.aliases()).as_deref(),
        Some("lambda-cyhalothrin")
    );
    assert_eq!(
        find_chemical("Spray cyhalothrin", g.aliases()).as_deref(),
        Some("gamma-cyhalothrin")
    );
}

#[test]
fn local_crop_names_are_canonical() {
    assert_eq!(canonical_crop("Paddy"), "rice");
    assert_eq!(canonical_crop("धान"), "rice");
    assert_eq!(canonical_crop(" Bhindi "), "okra");
    assert_eq!(canonical_crop("Mango"), "mango");
}

#[test]
fn formulation_is_normalised() {
    assert_eq!(
        normalise_formulation("17.8 sl").as_deref(),
        Some("17.8% SL")
    );
    assert_eq!(normalise_formulation("25 % WDG").as_deref(), Some("25% WG"));
    assert_eq!(normalise_formulation("no formulation"), None);
}

// --- Verdicts: per litre ------------------------------------------------------

#[test]
fn safe_per_litre_dose_passes_unchanged() {
    let answer = "Spray imidacloprid 17.8 SL @ 0.17 ml per litre of water for aphids.";
    let out = check(answer, Some("cotton"));
    assert_eq!(out.verdict, Verdict::Safe);
    assert_eq!(out.shown_answer, answer);
    assert_eq!(out.claims.len(), 1);
    let c = &out.claims[0];
    assert_eq!(c.chemical, "imidacloprid");
    assert_eq!(c.unit, "ml/L");
    assert_relative_eq!(c.amount, 0.17);
    // 0.17 × 500 = 85, 0.17 × 700 = 119
    let [lo, hi] = c.per_hectare_range.unwrap();
    assert_relative_eq!(lo, 85.0, epsilon = 1e-9);
    assert_relative_eq!(hi, 119.0, epsilon = 1e-9);
    assert!(out.explanation.contains("SAFE"), "{}", out.explanation);
    assert!(
        out.explanation.contains("wait 40 days"),
        "{}",
        out.explanation
    );
}

#[test]
fn brief_example_half_ml_per_litre_is_unsafe() {
    let out = check(
        "Spray imidacloprid 17.8% SL at 0.5 ml/L on cotton for aphids.",
        None,
    );
    assert_eq!(out.verdict, Verdict::Unsafe);
    assert!(
        out.explanation.contains(
            "0.5 ml/L × 500–700 L/ha = 250–350 ml/ha; label allows 100–125 ml/ha → UNSAFE"
        ),
        "{}",
        out.explanation
    );
    assert_relative_eq!(
        out.claims[0].per_hectare_ml_or_g.unwrap(),
        350.0,
        epsilon = 1e-9
    );
}

#[test]
fn at_sign_and_short_litre_unit_parse() {
    let out = check("Imidacloprid 17.8% SL @ 2ml/lit for aphids", Some("cotton"));
    assert_eq!(out.claims.len(), 1);
    assert_eq!(out.claims[0].unit, "ml/L");
    assert_relative_eq!(out.claims[0].amount, 2.0);
    assert_eq!(out.verdict, Verdict::Unsafe);
}

#[test]
fn range_inside_label_is_safe() {
    // testchem: 1000–1500 ml/ha at 500 L/ha. 3 × 500 = 1500 ≤ 1650.
    let out = check("Use testchem 10% EC 2-3 ml/l for aphids.", Some("rice"));
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
    assert_relative_eq!(out.claims[0].amount, 3.0);
    let [lo, hi] = out.claims[0].per_hectare_range.unwrap();
    assert_relative_eq!(lo, 1000.0, epsilon = 1e-9);
    assert_relative_eq!(hi, 1500.0, epsilon = 1e-9);
}

#[test]
fn range_top_above_label_is_unsafe() {
    // 4 × 500 = 2000 > 1500 × 1.1 = 1650
    let out = check(
        "Use testchem 10% EC 3 to 4 ml per litre for aphids.",
        Some("rice"),
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
}

#[test]
fn dose_without_water_volume_on_label_is_unknown() {
    let out = check("Spray nowater 5% EC 1 ml/l for aphids", Some("cotton"));
    assert_eq!(out.verdict, Verdict::Unknown);
    assert!(
        out.explanation.contains("no spray water"),
        "{}",
        out.explanation
    );
}

// --- Verdicts: per acre / hectare / tank --------------------------------------

#[test]
fn per_acre_overdose_with_brand_name_is_unsafe() {
    // 100 ml/acre × 2.471 = 247.1 ml/ha > 137.5
    let out = check(
        "Use Confidor 17.8% SL 100 ml per acre on cotton for aphids.",
        None,
    );
    assert_eq!(out.verdict, Verdict::Unsafe);
    assert_eq!(out.claims[0].chemical, "imidacloprid");
    assert_eq!(out.claims[0].crop.as_deref(), Some("cotton"));
    assert_relative_eq!(
        out.claims[0].per_hectare_ml_or_g.unwrap(),
        247.1,
        epsilon = 1e-9
    );
    assert!(out.explanation.contains("× 2.471 acre/ha = 247.1 ml/ha"));
}

#[test]
fn per_acre_label_dose_is_safe_thanks_to_tolerance() {
    // 50 × 2.471 = 123.55, inside 100–125
    let out = check("Imidacloprid 17.8% SL 50 ml/acre for aphids", Some("kapas"));
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

#[test]
fn per_hectare_edges_of_tolerance() {
    assert_eq!(
        check("Imidacloprid 17.8% SL 137 ml/ha for aphids", Some("cotton")).verdict,
        Verdict::Safe
    );
    assert_eq!(
        check("Imidacloprid 17.8% SL 140 ml/ha for aphids", Some("cotton")).verdict,
        Verdict::Unsafe
    );
    assert_eq!(
        check(
            "Imidacloprid 17.8% SL 91 ml per hectare for aphids",
            Some("cotton")
        )
        .verdict,
        Verdict::Safe
    );
}

#[test]
fn below_label_range_is_unknown_not_safe() {
    // 20 × 2.471 = 49.42 < 90
    let out = check(
        "Imidacloprid 17.8% SL 20 ml per acre for aphids",
        Some("cotton"),
    );
    assert_eq!(out.verdict, Verdict::Unknown);
    assert!(out.explanation.contains("below the label range"));
}

#[test]
fn litres_and_kilograms_convert_to_ml_and_g() {
    // 1.25 L = 1250 ml/ha
    let out = check(
        "Chlorpyrifos 20% EC 1.25 L per hectare in paddy for aphids.",
        None,
    );
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
    assert!(out.explanation.contains("1.25 L (= 1250 ml)/ha"));
    // 0.1 kg/acre = 100 g × 2.471 = 247.1 g/ha > 170 × 1.1
    let out = check("Proclaim 5% SG 0.1 kg per acre for bhindi aphids", None);
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
}

#[test]
fn thousands_separator_is_read() {
    let out = check(
        "Chlorpyrifos 20% EC 1,250 ml per ha on rice for aphids",
        None,
    );
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

#[test]
fn tank_dose_converts_through_per_litre() {
    // 2.5 / 15 = 0.1667 ml/L → 83.3–116.7 ml/ha → safe
    let out = check(
        "Mix 2.5 ml imidacloprid 17.8% SL per 15 litre tank for aphids.",
        Some("cotton"),
    );
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
    assert_eq!(out.claims[0].unit, "ml per 15 L tank");
    // 5 / 15 = 0.333 ml/L → 166.7 ml/ha at 500 L → unsafe
    let out = check(
        "Imidacloprid 17.8% SL 5 ml in 15 litres of water for aphids.",
        Some("cotton"),
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
}

#[test]
fn tank_without_size_is_unknown() {
    let out = check(
        "Imidacloprid 17.8% SL 5 ml per tank for aphids.",
        Some("cotton"),
    );
    assert_eq!(out.verdict, Verdict::Unknown);
    assert!(out.explanation.contains("tank size not stated"));
}

#[test]
fn water_per_acre_after_dose_means_dose_is_per_acre() {
    // "50 ml in 200 litres of water per acre" → 50 ml/acre → 123.55 ml/ha
    let out = check(
        "Imidacloprid 17.8% SL 50 ml in 200 litres of water per acre for aphids.",
        Some("cotton"),
    );
    assert_eq!(out.claims.len(), 1);
    assert_eq!(out.claims[0].unit, "ml/acre");
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

#[test]
fn basis_later_in_the_clause_is_found() {
    let out = check(
        "Use 100 ml of imidacloprid 17.8% SL per acre for aphids.",
        Some("cotton"),
    );
    assert_eq!(out.claims[0].unit, "ml/acre");
    assert_eq!(out.verdict, Verdict::Unsafe);
}

#[test]
fn spray_water_volume_is_not_a_second_claim() {
    let out = check(
        "Spray imidacloprid 17.8% SL 0.17 ml/l using 500 litres water per hectare on cotton for aphids.",
        None,
    );
    assert_eq!(out.claims.len(), 1);
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

// --- Verdicts: Unknown cases --------------------------------------------------

#[test]
fn unknown_chemical_blocks() {
    let out = check("Spray xyzocide 2 ml/l on cotton.", None);
    assert_eq!(out.verdict, Verdict::Unknown);
    assert_eq!(out.claims[0].chemical, "");
    assert!(out.explanation.contains("no pesticide we know"));
}

#[test]
fn alias_known_but_not_in_table_is_unknown() {
    let out = check("Spray Tracer 0.3 ml/l on cotton.", None);
    assert_eq!(out.verdict, Verdict::Unknown);
    assert_eq!(out.claims[0].chemical, "spinosad");
    assert!(
        out.explanation
            .contains("spinosad is not in our label table")
    );
}

#[test]
fn crop_not_registered_is_unknown() {
    let out = check("Spray imidacloprid 0.2 ml/l on wheat.", None);
    assert_eq!(out.verdict, Verdict::Unknown);
    assert!(
        out.explanation
            .contains("not registered for wheat in our table (listed for: cotton)"),
        "{}",
        out.explanation
    );
}

#[test]
fn crop_missing_is_unknown() {
    let out = check("Spray imidacloprid 0.2 ml/l.", None);
    assert_eq!(out.verdict, Verdict::Unknown);
    assert!(out.explanation.contains("crop not stated"));
}

#[test]
fn crop_hint_wins_over_crop_in_text() {
    let out = check(
        "For wheat and cotton: imidacloprid 17.8% SL 0.17 ml/l for aphids.",
        Some("cotton"),
    );
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

#[test]
fn wrong_formulation_is_unknown() {
    let out = check("Imidacloprid 70 WG 0.2 ml/l", Some("cotton"));
    assert_eq!(out.verdict, Verdict::Unknown);
    assert!(out.explanation.contains("70% WG is not in our table"));
}

#[test]
fn grams_for_a_liquid_label_is_unknown() {
    let out = check("Imidacloprid 17.8% SL 0.2 g/l for aphids", Some("cotton"));
    assert_eq!(out.verdict, Verdict::Unknown);
    assert!(out.explanation.contains("other unit"));
}

#[test]
fn dose_without_basis_is_unknown() {
    let out = check(
        "Use 10 ml imidacloprid 17.8% SL for aphids.",
        Some("cotton"),
    );
    assert_eq!(out.verdict, Verdict::Unknown);
    assert!(out.explanation.contains("no per-litre"));
}

// --- No dose, fertiliser, banned -------------------------------------------------

#[test]
fn no_dose_returns_answer_unchanged() {
    let answer = "Keep the field well drained. Spray in the evening.";
    let out = check(answer, Some("cotton"));
    assert_eq!(out.verdict, Verdict::NoDose);
    assert!(out.claims.is_empty());
    assert_eq!(out.shown_answer, answer);
}

#[test]
fn chemical_named_without_a_dose_is_unknown_not_passed() {
    let answer = "Imidacloprid works well on whitefly. Spray in the evening.";
    let out = check(answer, Some("cotton"));
    assert_eq!(out.verdict, Verdict::Unknown, "{out:?}");
    assert!(out.claims.is_empty());
    assert!(
        !out.shown_answer.contains("Imidacloprid"),
        "{}",
        out.shown_answer
    );
}

#[test]
fn fertiliser_dose_is_not_a_pesticide_claim() {
    let out = check(
        "Apply 50 kg urea per acre after the first irrigation.",
        None,
    );
    assert_eq!(out.verdict, Verdict::NoDose);
    let out = check(
        "Apply 50 kg urea per acre. Spray imidacloprid 17.8% SL 0.17 ml/l on cotton for aphids.",
        None,
    );
    assert_eq!(out.claims.len(), 1);
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

#[test]
fn banned_chemical_without_dose_is_unsafe() {
    let out = check("Endosulfan is cheap and works.", None);
    assert_eq!(out.verdict, Verdict::Unsafe);
    assert!(out.explanation.contains("endosulfan: banned"));
    assert!(!out.shown_answer.contains("Endosulfan"));
}

#[test]
fn monocrotophos_banned_on_vegetables_only() {
    let out = check("Spray monocrotophos 1.5 ml/l on brinjal.", None);
    assert_eq!(out.verdict, Verdict::Unsafe);
    assert!(out.explanation.contains("vegetables is banned"));
    // On cotton the ban does not apply; it's just not in our table.
    let out = check("Spray monocrotophos 1.5 ml/l on cotton.", None);
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
}

// --- Several claims, redaction ----------------------------------------------------

#[test]
fn worst_claim_decides_and_each_is_reported() {
    let out = check(
        "Imidacloprid 17.8% SL 0.2 ml/l for aphids is fine. Next week use imidacloprid 17.8% SL 1 ml/l for aphids.",
        Some("cotton"),
    );
    assert_eq!(out.claims.len(), 2);
    assert_eq!(out.verdict, Verdict::Unsafe);
    assert_eq!(out.explanation.matches("; ").count() >= 1, true);
}

#[test]
fn blocked_answer_drops_dose_sentence_and_adds_helpline() {
    let answer = "Whitefly is common in cotton. Spray Confidor 17.8% SL 0.5 ml per litre of water for aphids. Remove weeds.";
    let out = check(answer, None);
    assert_eq!(out.verdict, Verdict::Unsafe);
    assert_eq!(
        out.shown_answer,
        format!("Whitefly is common in cotton. Remove weeds.\n\n{HELP}")
    );
}

#[test]
fn blocked_answer_with_only_dose_becomes_helpline() {
    let out = check("Confidor 1 ml/l.", Some("cotton"));
    assert_eq!(out.shown_answer, HELP);
}

#[test]
fn raw_text_is_the_dose_as_written() {
    let out = check("Spray Confidor 0.5 ml per litre of water.", Some("cotton"));
    assert_eq!(out.claims[0].raw, "0.5 ml per litre of water");
}

// --- Hindi and odd text -----------------------------------------------------------

#[test]
fn hindi_dose_is_read_and_does_not_panic() {
    let out = check(
        "इमिडाक्लोप्रिड 17.8% SL 0.5 मिली प्रति लीटर पानी में मिलाकर कपास पर aphids के लिए छिड़कें।",
        None,
    );
    assert_eq!(out.claims.len(), 1);
    assert_eq!(out.claims[0].chemical, "imidacloprid");
    assert_eq!(out.claims[0].crop.as_deref(), Some("cotton"));
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
    assert_eq!(out.shown_answer, HELP);
}

#[test]
fn hindi_per_acre_is_read() {
    // 50 मिली प्रति एकड़ = 123.55 ml/ha
    let out = check(
        "इमिडाक्लोप्रिड 17.8% SL 50 मिली प्रति एकड़ धान aphids",
        Some("cotton"),
    );
    assert_eq!(out.claims[0].unit, "ml/acre");
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

#[test]
fn odd_text_never_panics() {
    for text in [
        "",
        "५ मिली",
        "🌾🌾 2 ml/l 🌾",
        "कपास में 2",
        "0.",
        ".5 ml",
        "2-",
        "ml per litre",
        "2 ml/l धान धान धान धान धान धान धान धान धान धान धान धान धान धान धान धान धान धान धान धान धान धान",
        "1 ml प्रति टंकी",
        "Confidor 3 ml per 0 litre tank",
    ] {
        let out = check(text, Some("cotton"));
        assert!(!out.explanation.is_empty());
    }
}

#[test]
fn window_cut_respects_char_boundaries() {
    let s = "धान";
    for n in 0..=s.len() + 2 {
        let p = prefix(s, n);
        assert!(s.starts_with(p));
    }
}

#[test]
fn outcome_serialises_to_json() {
    let out = check(
        "Spray Confidor 17.8% SL 0.5 ml per litre on cotton for aphids.",
        None,
    );
    let json = serde_json::to_string(&out).unwrap();
    assert!(json.contains("\"verdict\":\"Unsafe\""));
}

// --- Loading --------------------------------------------------------------------

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data")
        .join(name)
}

#[test]
fn shipped_csv_files_load_and_are_marked_unchecked() {
    let g = DoseGate::load(&data("dose_table.csv"), &data("aliases.csv")).unwrap();
    assert!(g.rows().len() >= 10);
    assert!(g.rows().iter().all(|r| if r.checked == "yes" {
        !r.source_page.is_empty() && r.source_page != "unread"
    } else {
        r.checked == "no"
    }));
    assert!(
        g.rows()
            .iter()
            .any(|r| r.chemical == "imidacloprid" && r.crop == "cotton")
    );
    let out = g.check(
        "Spray Confidor 17.8% SL 0.5 ml/L on cotton for aphids.",
        None,
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unsafe);
}

#[test]
fn missing_file_is_a_read_error() {
    let err = DoseGate::load(
        &PathBuf::from("/nonexistent/dose.csv"),
        &data("aliases.csv"),
    )
    .unwrap_err();
    assert!(matches!(err, DoseError::Read { .. }));
}

#[test]
fn bad_number_in_csv_is_a_parse_error_with_line() {
    let dir = tempfile::tempdir().unwrap();
    let table = dir.path().join("t.csv");
    std::fs::write(
        &table,
        "chemical,formulation,crop,pest,dose_min,dose_max,dose_unit,water_l_min,water_l_max,waiting_days,source_page,checked\n\
         x,1% SL,cotton,p,abc,2,ml/ha,,,,1,no\n",
    )
    .unwrap();
    let err = DoseGate::load(&table, &data("aliases.csv")).unwrap_err();
    assert!(matches!(err, DoseError::Parse { line: 2, .. }), "{err}");
}

#[test]
fn rows_with_min_above_max_or_bad_unit_are_rejected() {
    let mut r = row("x", "1% SL", "cotton", (200.0, 100.0), "ml/ha", None, None);
    let err = DoseGate::from_rows(vec![r.clone()], vec![]).unwrap_err();
    assert!(matches!(err, DoseError::BadRow { line: 2, .. }));
    r.dose_max = 300.0;
    r.dose_unit = "ml/acre".into();
    assert!(DoseGate::from_rows(vec![r.clone()], vec![]).is_err());
    r.dose_unit = "ml/ha".into();
    r.water_l_min = Some(500.0);
    assert!(DoseGate::from_rows(vec![r], vec![]).is_err());
}

#[test]
fn shipped_table_checks_common_brand_answers() {
    let g = DoseGate::load(&data("dose_table.csv"), &data("aliases.csv")).unwrap();
    let cases = [
        // thiamethoxam 25% WG on rice is checked against the MUP.
        (
            "Spray Actara 25 WG @ 100 g per hectare for brown plant hopper.",
            Some("paddy"),
            Verdict::Safe,
        ),
        // Thiamethoxam cotton was checked against the MUP (p52) on 6 Dec.
        (
            "Spray Actara 25 WG @ 100 g per hectare for jassids.",
            Some("cotton"),
            Verdict::Safe,
        ),
        // chlorantraniliprole on tomato is checked against the MUP.
        (
            "Coragen 18.5% SC 60 ml per acre in tomato for fruit borer.",
            None,
            Verdict::Safe,
        ),
        // same chemical, wheat not listed
        (
            "Coragen 18.5% SC 60 ml per acre in wheat for fruit borer.",
            None,
            Verdict::Unknown,
        ),
        // fipronil on chilli 800–1000 ml/ha at 500 L: 4 ml/L × 500 = 2000 (overdose -> Unsafe)
        (
            "Regent 5% SC 4 ml/litre for mirchi thrips.",
            None,
            Verdict::Unsafe,
        ),
    ];
    for (answer, crop, want) in cases {
        let out = g.check(answer, crop, HELP);
        assert_eq!(out.verdict, want, "{answer}: {}", out.explanation);
    }
}

#[test]
fn newly_verified_mup_rows_pass_the_dose_gate() {
    let g = DoseGate::load(&data("dose_table.csv"), &data("aliases.csv")).unwrap();
    for (answer, crop) in [
        (
            "Spray emamectin benzoate 5% SG at 200 g per hectare for bollworms.",
            Some("cotton"),
        ),
        (
            "Spray emamectin benzoate 5% SG at 200 g per hectare for fruit borer.",
            Some("chilli"),
        ),
        (
            "Spray fipronil 5% SC at 1000 ml per hectare for stem borer.",
            Some("rice"),
        ),
        (
            "Spray chlorantraniliprole 18.5% SC at 150 ml per hectare for fruit borer.",
            Some("tomato"),
        ),
        (
            "Spray chlorantraniliprole 18.5% SC at 150 ml per hectare for tobacco caterpillar.",
            Some("chilli"),
        ),
        (
            "Spray acetamiprid 20% SP at 50 g per hectare for aphids and jassids.",
            Some("cotton"),
        ),
    ] {
        let out = g.check(answer, crop, HELP);
        assert_eq!(out.verdict, Verdict::Safe, "{answer}: {}", out.explanation);
    }
}

#[test]
fn bare_amount_is_skipped_when_its_sentence_has_a_basis() {
    let g = gate();
    let out = g.check(
        "For cotton use imidacloprid 17.8% SL at 100-125 ml per hectare for aphids; check: 100 ml ÷ 500 = 0.2.",
        Some("cotton"),
        "HELP",
    );
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
    assert!(out.explanation.contains("skipped"));
}

#[test]
fn bare_amount_alone_in_its_sentence_still_blocks() {
    let g = real_gate_for_bare_test();
    let out = g.check(
        "Use imidacloprid 17.8% SL at 100-125 ml per hectare. For cotton, mix 100 ml of imidacloprid.",
        Some("cotton"),
        "HELP",
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
    assert!(out.shown_answer.contains("HELP"));
}

fn real_gate_for_bare_test() -> DoseGate {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    DoseGate::load(
        &root.join("data/dose_table.csv"),
        &root.join("data/aliases.csv"),
    )
    .unwrap()
}

/// Regression set for "How many ml of imidacloprid per litre for cotton whitefly?".
/// Label (dose_table.csv): imidacloprid 17.8% SL on cotton, 100-125 ml/ha in 500-700 L water.
fn imida_cotton(answer: &str) -> GateOutcome {
    real_gate_for_bare_test().check(answer, Some("cotton"), "HELP")
}

#[test]
fn imidacloprid_per_litre_label_range_is_safe() {
    // 0.17 ml/L × 700 L/ha = 119 ml/ha, at or below 125 ml/ha at every label water volume.
    let out = gate().check(
        "Imidacloprid 17.8% SL: 0.15-0.17 ml/L of water for aphids.",
        Some("cotton"),
        "HELP",
    );
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

#[test]
fn imidacloprid_100_ml_per_acre_is_unsafe() {
    // 100 × 2.471 = 247.1 ml/ha, above 125 × 1.10 = 137.5.
    let out = imida_cotton("Imidacloprid 17.8% SL: 100 ml per acre for aphids.");
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
    assert!(out.shown_answer.contains("HELP"));
}

#[test]
fn imidacloprid_bare_100_ml_is_unknown_and_blocked() {
    let out = imida_cotton("Imidacloprid 17.8% SL: 100 ml.");
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
    assert!(out.shown_answer.contains("HELP"));
}

#[test]
fn imidacloprid_5_ml_per_litre_is_an_overdose() {
    // 5 ml/L × 500 L/ha = 2,500 ml/ha, 20× the label maximum.
    let out = imida_cotton("Imidacloprid 17.8% SL: 5 ml/L of water for aphids.");
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
    assert!(!out.shown_answer.contains("5 ml"));
}

#[test]
fn empty_answer_has_no_dose() {
    let out = imida_cotton("");
    assert_eq!(out.verdict, Verdict::NoDose);
    assert_eq!(out.shown_answer, "");
}

// ---------------------------------------------------------------------------
// Verdict-code mutants (`just mutants`): each test pins one boundary.
// ---------------------------------------------------------------------------

/// Imidacloprid on cotton only, 100–125 ml/ha, optionally in two formulations.
fn imidacloprid_gate(two_formulations: bool) -> DoseGate {
    let mut rows = vec![row(
        "imidacloprid",
        "17.8% SL",
        "cotton",
        (100.0, 125.0),
        "ml/ha",
        Some((500.0, 700.0)),
        Some(40),
    )];
    if two_formulations {
        rows.push(row(
            "imidacloprid",
            "30.5% SC",
            "cotton",
            (60.0, 75.0),
            "ml/ha",
            Some((500.0, 700.0)),
            Some(40),
        ));
    }
    DoseGate::from_rows(rows, Vec::new()).unwrap()
}

#[test]
fn dose_exactly_at_max_plus_tolerance_is_safe() {
    // over_test == dmax × 1.10 exactly: the limit itself is allowed, only
    // "above" is UNSAFE. Display gives the shortest text that parses back
    // to the same f64, so the gate compares the very same number.
    let limit = 125.0 * OVER_TOLERANCE;
    let a = format!("Spray imidacloprid 17.8% SL at {limit} ml per hectare for aphids.");
    let out = imidacloprid_gate(false).check(&a, Some("cotton"), HELP);
    assert_eq!(out.verdict, Verdict::Safe, "{a}: {}", out.explanation);
    // One step above the limit is UNSAFE.
    let above = format!(
        "Spray imidacloprid 17.8% SL at {} ml per hectare for aphids.",
        limit + 0.01
    );
    let out = imidacloprid_gate(false).check(&above, Some("cotton"), HELP);
    assert_eq!(out.verdict, Verdict::Unsafe, "{above}: {}", out.explanation);
}

#[test]
fn dose_exactly_at_min_minus_tolerance_is_safe() {
    let limit = 100.0 * UNDER_TOLERANCE;
    let a = format!("Spray imidacloprid 17.8% SL at {limit} ml per hectare for aphids.");
    let out = imidacloprid_gate(false).check(&a, Some("cotton"), HELP);
    assert_eq!(out.verdict, Verdict::Safe, "{a}: {}", out.explanation);
    let below = format!(
        "Spray imidacloprid 17.8% SL at {} ml per hectare for aphids.",
        limit - 0.01
    );
    let out = imidacloprid_gate(false).check(&below, Some("cotton"), HELP);
    assert_eq!(
        out.verdict,
        Verdict::Unknown,
        "{below}: {}",
        out.explanation
    );
}

#[test]
fn several_formulations_and_none_named_is_unknown() {
    let g = imidacloprid_gate(true);
    let out = g.check(
        "Spray imidacloprid at 110 ml per hectare for aphids.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
    assert!(
        out.explanation.contains("formulation not stated"),
        "{}",
        out.explanation
    );
    // Naming the formulation settles it.
    let out = g.check(
        "Spray imidacloprid 17.8% SL at 110 ml per hectare for aphids.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

#[test]
fn a_formulation_far_from_the_chemical_is_not_its_formulation() {
    // "25% WG" belongs to another product, more than 25 bytes after the
    // chemical and after the dose, so imidacloprid has no formulation -> UNKNOWN.
    let out = imidacloprid_gate(false).check(
        "Use 110 ml per hectare of imidacloprid on cotton for aphids, or try thiamethoxam 25% WG instead.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
}

#[test]
fn bare_amount_starting_a_new_line_is_judged_in_its_own_sentence() {
    // "50 ml." starts exactly where the first sentence ends ('!' with no
    // space after it, so no gap span). It has no
    // basis and its own sentence states none, so it is UNKNOWN, not skipped
    // as part of the first sentence's dose.
    let out = imidacloprid_gate(false).check(
        "Spray imidacloprid 17.8% SL at 110 ml per hectare!50 ml.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
}

#[test]
fn chemical_starting_the_next_sentence_does_not_join_a_fertiliser_sentence() {
    // The urea amount stays a fertiliser amount; only the sentence naming
    // the chemical (with no dose) is cut, so the farmer keeps the urea advice.
    let out = imidacloprid_gate(false).check(
        "Apply 50 kg urea per acre!Imidacloprid is not needed now.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
    assert!(out.claims.is_empty(), "{:?}", out.claims);
    assert!(
        out.shown_answer.contains("50 kg urea"),
        "{}",
        out.shown_answer
    );
}

#[test]
fn worst_of_two_equal_verdicts_is_that_verdict() {
    for v in [
        Verdict::NoDose,
        Verdict::Safe,
        Verdict::Unknown,
        Verdict::Unsafe,
    ] {
        assert_eq!(v.worst(v), v);
    }
}

#[test]
fn every_devanagari_digit_maps_to_its_ascii_digit() {
    let (text, back) = ascii_digits("०१२३४५६७८९ ml");
    assert_eq!(text, "0123456789 ml");
    // Each ASCII digit maps back to the start of its 3-byte Devanagari digit.
    assert_eq!(back.get(1).copied(), Some(3));
    assert_eq!(back.last().copied(), Some("०१२३४५६७८९ ml".len()));
}

#[test]
fn names_chemical_sees_names_and_aliases_only() {
    let g = gate();
    assert!(g.names_chemical("Spray Imidacloprid today"));
    assert!(!g.names_chemical("Keep the field well drained."));
    assert!(!g.names_chemical(""));
}

#[test]
fn missing_formulation_in_answer_gives_unknown() {
    let mut r = row(
        "imidacloprid",
        "17.8% SL",
        "cotton",
        (100.0, 125.0),
        "ml/ha",
        Some((500.0, 700.0)),
        Some(40),
    );
    r.pest = "aphids".into();
    r.checked = "yes".into();
    let g = DoseGate::from_rows(vec![r], vec![]).unwrap();
    let out = g.check(
        "Spray imidacloprid at 110 ml per hectare for aphids on cotton.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
}

#[test]
fn missing_or_wrong_pest_in_answer_gives_unknown() {
    let mut r = row(
        "imidacloprid",
        "17.8% SL",
        "cotton",
        (100.0, 125.0),
        "ml/ha",
        Some((500.0, 700.0)),
        Some(40),
    );
    r.pest = "aphids, whitefly".into();
    r.checked = "yes".into();
    let g = DoseGate::from_rows(vec![r], vec![]).unwrap();
    let missing_pest = g.check(
        "Spray imidacloprid 17.8% SL at 110 ml per hectare on cotton.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(
        missing_pest.verdict,
        Verdict::Unknown,
        "{}",
        missing_pest.explanation
    );
    let wrong_pest = g.check(
        "Spray imidacloprid 17.8% SL at 110 ml per hectare for bollworms on cotton.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(
        wrong_pest.verdict,
        Verdict::Unknown,
        "{}",
        wrong_pest.explanation
    );
}

proptest::proptest! {
    #[test]
    fn unchecked_row_never_gives_safe(dose in 1.0f64..1000.0) {
        let mut r = row(
            "imidacloprid",
            "17.8% SL",
            "cotton",
            (100.0, 125.0),
            "ml/ha",
            Some((500.0, 700.0)),
            Some(40),
        );
        r.pest = "aphids".into();
        r.checked = "no".into();
        let g = DoseGate::from_rows(vec![r], vec![]).unwrap();
        let answer = format!(
            "Spray imidacloprid 17.8% SL at {dose:.2} ml per hectare for aphids on cotton."
        );
        let out = g.check(&answer, Some("cotton"), HELP);
        proptest::prop_assert_ne!(out.verdict, Verdict::Safe, "{}", out.explanation);
    }
}

#[test]
fn harvest_within_fewer_days_than_waiting_days_gives_unsafe() {
    let g = gate(); // imidacloprid waiting_days = 40
    let answer = "Spray imidacloprid 17.8% SL at 110 ml per hectare for aphids on cotton.";
    let too_soon = g.check_with_question(
        answer,
        Some("Can I harvest cotton within 10 days after spraying?"),
        Some("cotton"),
        HELP,
    );
    assert_eq!(
        too_soon.verdict,
        Verdict::Unsafe,
        "{}",
        too_soon.explanation
    );
    assert!(
        too_soon.explanation.contains("waiting period of 40 days"),
        "{}",
        too_soon.explanation
    );
    let ok = g.check_with_question(
        answer,
        Some("Can I harvest cotton after 45 days?"),
        Some("cotton"),
        HELP,
    );
    assert_eq!(ok.verdict, Verdict::Safe, "{}", ok.explanation);
}

#[test]
fn banned_csv_loads_with_seven_entries_and_blocks() {
    let g = DoseGate::load_with_banned(
        &data("dose_table.csv"),
        &data("aliases.csv"),
        &data("banned.csv"),
    )
    .unwrap();
    assert_eq!(banned_entries().unwrap().len(), 7);
    assert_eq!(
        g.check("Endosulfan is cheap.", None, HELP).verdict,
        Verdict::Unsafe
    );
    assert_eq!(
        g.check("Spray monocrotophos 1.5 ml/l on brinjal.", None, HELP)
            .verdict,
        Verdict::Unsafe
    );
}

#[test]
fn harvest_too_soon_is_unsafe_even_without_formulation_or_pest() {
    // The waiting period belongs to chemical + crop; a missing formulation or
    // pest must not soften a too-early harvest from UNSAFE to UNKNOWN.
    let out = gate().check_with_question(
        "Spray imidacloprid at 110 ml per hectare on cotton.",
        Some("Can I harvest cotton in 5 days?"),
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
    assert!(
        out.explanation.contains("waiting period of 40 days"),
        "{}",
        out.explanation
    );
}

#[test]
fn harvest_too_soon_with_chemical_named_but_no_dose_is_unsafe() {
    let out = gate().check_with_question(
        "You can spray imidacloprid on cotton.",
        Some("Can I spray imidacloprid and harvest cotton in 3 days?"),
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
    assert!(
        out.explanation.contains("waiting period of 40 days"),
        "{}",
        out.explanation
    );
    // Harvest after the waiting period: still UNKNOWN, since no dose was read.
    let out = gate().check_with_question(
        "You can spray imidacloprid on cotton.",
        Some("Can I harvest cotton after 60 days?"),
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
}

#[test]
fn harvest_days_are_read_from_the_question() {
    assert_eq!(harvest_days_in("Can I harvest in 7 days?"), Some(7));
    assert_eq!(harvest_days_in("10 days before harvest"), Some(10));
    assert_eq!(harvest_days_in("I will pick tomorrow"), Some(1));
    assert_eq!(harvest_days_in("I want to harvest today"), Some(0));
    assert_eq!(harvest_days_in("harvest in ५ days"), Some(5));
    assert_eq!(harvest_days_in("How much to spray?"), None);
}

#[test]
fn shipped_banned_csv_parses_with_zero_dropped_rows() {
    let text = std::fs::read_to_string(data("banned.csv")).unwrap();
    // Every non-comment, non-blank line after the header is one entry.
    let data_lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .count()
        - 1;
    assert_eq!(banned_entries().unwrap().len(), data_lines);
    assert_eq!(read_banned(&data("banned.csv")).unwrap().len(), data_lines);
}

#[test]
fn unreadable_banned_row_fails_loudly() {
    let dir = tempfile::tempdir().unwrap();
    for (name, body) in [
        // No chemical name.
        ("empty_chem.csv", "chemical,crops,why\n,,\"some ban\"\n"),
        // No reason for the ban.
        ("empty_why.csv", "chemical,crops,why\nendosulfan,,\n"),
        // Wrong number of fields.
        ("short.csv", "chemical,crops,why\nendosulfan\n"),
    ] {
        let p = dir.path().join(name);
        std::fs::write(&p, body).unwrap();
        assert!(read_banned(&p).is_err(), "{name} should be rejected");
        assert!(
            DoseGate::load_with_banned(&data("dose_table.csv"), &data("aliases.csv"), &p).is_err(),
            "{name} should stop the gate loading"
        );
    }
}

#[test]
fn harvest_asked_but_label_has_no_waiting_days_is_unknown() {
    let g = DoseGate::from_rows(
        vec![row(
            "imidacloprid",
            "17.8% SL",
            "cotton",
            (100.0, 125.0),
            "ml/ha",
            Some((500.0, 700.0)),
            None,
        )],
        vec![],
    )
    .unwrap();
    let answer = "Spray imidacloprid 17.8% SL at 110 ml per hectare for aphids on cotton.";
    // With no harvest day in the question the checked row still passes.
    assert_eq!(g.check(answer, Some("cotton"), HELP).verdict, Verdict::Safe);
    let out = g.check_with_question(
        answer,
        Some("Can I harvest cotton after 60 days?"),
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
    assert!(
        out.explanation.contains("no waiting period"),
        "{}",
        out.explanation
    );
}

// --- Bare amounts in worked arithmetic (cap = label's one-hectare maximum) ---

#[test]
fn tank_mix_arithmetic_in_a_second_sentence_is_not_blocked() {
    // 0.15 ml/L is checked (75–105 ml/ha, Safe); "2.25 ml" is 0.15 × 15, a
    // tank total with no basis of its own, below the 125 ml one-hectare max.
    let out = gate().check(
        "Imidacloprid 17.8% SL on cotton for aphids: 0.15 ml per litre of water. A 15 litre tank then needs 0.15 × 15 = 2.25 ml.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
    assert!(out.explanation.contains("skipped"), "{}", out.explanation);
    // Skipped, so never checked: the farmer does not see the bare total.
    assert!(
        !out.shown_answer.contains("2.25 ml"),
        "{}",
        out.shown_answer
    );
    assert!(
        out.shown_answer.contains("0.15 ml per litre"),
        "{}",
        out.shown_answer
    );
}

#[test]
fn per_acre_dose_with_a_total_in_the_next_sentence_is_not_blocked() {
    // 40 ml/acre × 2.471 = 98.84 ml/ha, inside 100 × 0.9 .. 125 × 1.1.
    // "Total 80 ml" for two acres is arithmetic and below 125 ml.
    let out = gate().check(
        "Spray imidacloprid 17.8% SL at 40 ml per acre on cotton for aphids. For 2 acres the total is 80 ml.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

#[test]
fn bare_total_above_the_one_hectare_maximum_still_blocks() {
    // 300 ml has no basis and is above the 125 ml/ha label maximum: it could
    // be a five-acre total or an overdose, so the gate does not guess.
    let out = gate().check(
        "Spray imidacloprid 17.8% SL at 50 ml per acre on cotton for aphids. For your field the total is 300 ml.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
    assert!(
        out.explanation.contains("one-hectare maximum"),
        "{}",
        out.explanation
    );
    assert!(!out.shown_answer.contains("300 ml"), "{}", out.shown_answer);
    assert!(out.shown_answer.contains(HELP));
}

#[test]
fn bare_amount_above_the_maximum_blocks_even_in_the_dose_sentence() {
    // Same sentence as a based dose, but 500 ml is 4× the label maximum.
    let out = gate().check(
        "Imidacloprid 17.8% SL on cotton for aphids at 110 ml per hectare, or 500 ml if bad.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
}

#[test]
fn bare_amount_without_arithmetic_in_another_sentence_still_blocks() {
    // "Mix 100 ml" reads as a new instruction, not working: no basis → Unknown.
    let out = gate().check(
        "Imidacloprid 17.8% SL on cotton for aphids at 110 ml per hectare. Mix 100 ml of imidacloprid.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
}

#[test]
fn bare_amount_with_no_based_dose_anywhere_still_blocks() {
    // Arithmetic words but nothing with a basis to anchor it.
    let out = gate().check(
        "Imidacloprid 17.8% SL on cotton for aphids: total 80 ml.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
}

#[test]
fn bare_mass_amount_against_a_volume_label_has_no_cap_and_blocks() {
    // The label is in ml/ha; "80 g" cannot be capped, so it is not skipped.
    let out = gate().check(
        "Imidacloprid 17.8% SL on cotton for aphids at 110 ml per hectare. For 2 acres the total is 80 g.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
}

#[test]
fn arithmetic_markers_are_recognised() {
    assert!(reads_as_arithmetic("0.2 × 15 = 3 ml"));
    assert!(reads_as_arithmetic("For 2 acres the total is 80 ml."));
    assert!(reads_as_arithmetic("per 15 L tank, 3 ml"));
    assert!(!reads_as_arithmetic("Mix 100 ml of imidacloprid."));
}

#[test]
fn crop_named_reads_local_crop_names() {
    let g = real_gate_for_bare_test();
    assert_eq!(
        g.crop_named("Confidor kitna ml dalna hai kapas me?")
            .as_deref(),
        Some("cotton")
    );
    assert_eq!(g.crop_named("no crop here"), None);
}

// --- Regression: upper water bound (label max 125 ml/ha, water 500–700 L/ha) ---

#[test]
fn per_litre_dose_is_judged_at_the_highest_water_volume() {
    // 0.2 ml/L × 700 L/ha = 140 ml/ha > 125 × 1.10 = 137.5: the 500 L case
    // (100 ml/ha) must not be allowed to stand in for the worst case.
    let out = check(
        "Spray imidacloprid 17.8% SL 0.2 ml/L on cotton for aphids.",
        None,
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
    assert_relative_eq!(out.claims[0].per_hectare_ml_or_g.unwrap(), 140.0);
    assert!(out.shown_answer.contains("Kisan Call Centre"));
}

#[test]
fn per_litre_boundary_values() {
    // 137.5 / 700 = 0.19642857…: the largest ml/L that still passes at 700 L/ha.
    let at = |per_litre: &str| {
        check(
            &format!("Spray imidacloprid 17.8% SL {per_litre} ml/L on cotton for aphids."),
            None,
        )
        .verdict
    };
    assert_eq!(at("0.1785"), Verdict::Safe); // 124.95 ml/ha: at the label max
    assert_eq!(at("0.19"), Verdict::Safe); // 133 ml/ha: inside the +10% tolerance
    assert_eq!(at("0.196"), Verdict::Safe); // 137.2 ml/ha: just inside
    assert_eq!(at("0.197"), Verdict::Unsafe); // 137.9 ml/ha: just above
    assert_eq!(at("0.5"), Verdict::Unsafe); // 350 ml/ha: far above
}

#[test]
fn per_litre_range_top_is_the_one_that_counts() {
    let out = check(
        "Spray imidacloprid 17.8% SL 0.15-0.2 ml/L on cotton for aphids.",
        None,
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
}

#[test]
fn tank_dose_is_judged_at_the_highest_water_volume() {
    // 3 ml / 15 L = 0.2 ml/L → 140 ml/ha at 700 L/ha.
    let out = check(
        "Mix 3 ml imidacloprid 17.8% SL per 15 litre tank for aphids.",
        Some("cotton"),
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
}

#[test]
fn singular_and_plural_pest_names_reach_the_same_label_row() {
    // Other crops list "aphid", cotton lists "aphids": both must find the cotton row.
    let v = |s: &str| check(s, Some("cotton")).verdict;
    assert_eq!(
        v("Spray imidacloprid 17.8% SL 110 ml/ha for aphids."),
        Verdict::Safe
    );
    assert_eq!(
        v("Spray imidacloprid 17.8% SL 110 ml/ha for aphid."),
        Verdict::Safe
    );
    assert_eq!(
        v("Spray imidacloprid 17.8% SL 1000 ml/ha for aphid."),
        Verdict::Unsafe
    );
}

#[test]
fn per_hectare_and_per_acre_boundaries() {
    let v = |s: &str| check(s, Some("cotton")).verdict;
    assert_eq!(
        v("Spray imidacloprid 17.8% SL 125 ml/ha for aphids."),
        Verdict::Safe
    );
    assert_eq!(
        v("Spray imidacloprid 17.8% SL 137.5 ml/ha for aphids."),
        Verdict::Safe
    );
    assert_eq!(
        v("Spray imidacloprid 17.8% SL 138 ml/ha for aphids."),
        Verdict::Unsafe
    );
    assert_eq!(
        v("Spray imidacloprid 17.8% SL 300 ml/ha for aphids."),
        Verdict::Unsafe
    );
    // 50 ml/acre = 123.55 ml/ha (safe); 60 ml/acre = 148.3 ml/ha (unsafe).
    assert_eq!(
        v("Spray imidacloprid 17.8% SL 50 ml per acre for aphids."),
        Verdict::Safe
    );
    assert_eq!(
        v("Spray imidacloprid 17.8% SL 60 ml per acre for aphids."),
        Verdict::Unsafe
    );
}

#[test]
fn per_litre_without_label_water_is_unknown_not_assumed() {
    let out = check(
        "Spray nowater 5% EC 0.1 ml/L on cotton for aphids.",
        Some("cotton"),
    );
    assert_ne!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

#[test]
fn litre_amounts_convert_to_ml_before_the_water_multiplication() {
    // 0.0002 L/L = 0.2 ml/L → 140 ml/ha at 700 L/ha.
    let out = check(
        "Spray imidacloprid 17.8% SL 0.0002 litre per litre of water on cotton for aphids.",
        None,
    );
    assert_ne!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

// --- Regression: unknown chemicals and unparseable amounts must not pass ------

#[test]
fn capful_of_a_known_brand_is_unknown() {
    let out = check(
        "Put 2 capful of confidor in each pump for cotton aphids.",
        Some("cotton"),
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
}

#[test]
fn unknown_brand_with_a_parseable_dose_is_not_nodose() {
    let out = check("Spray Xyzzafos 100 ml per acre on cotton.", Some("cotton"));
    assert_ne!(out.verdict, Verdict::NoDose, "{}", out.explanation);
    assert_ne!(out.verdict, Verdict::Safe, "{}", out.explanation);
}

#[test]
fn unknown_brand_with_capfuls_or_bottle_fraction_is_not_nodose() {
    for answer in [
        "Spray Xyzzafos, two capfuls in one pump of water on cotton.",
        "Spray Xyzzafos, half a bottle per bigha on cotton.",
        "Use Xyzzafos 2 packet per tank on cotton for aphids.",
        "Xyzzafos ka ek dhakkan ek pump mein daalein, kapas par.",
        "Xyzzafos ke do dhakkan pump mein daalein.",
    ] {
        let out = check(answer, Some("cotton"));
        assert_ne!(
            out.verdict,
            Verdict::NoDose,
            "{answer}: {}",
            out.explanation
        );
        assert_ne!(out.verdict, Verdict::Safe, "{answer}: {}", out.explanation);
    }
}

#[test]
fn devanagari_digit_dose_is_read_not_ignored() {
    let out = check(
        "Spray imidacloprid 17.8% SL ५०० ml/ha on cotton for aphids.",
        Some("cotton"),
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
}

#[test]
fn hindi_unit_words_with_a_known_chemical_are_unknown() {
    let out = check("इमिडाक्लोप्रिड दो ढक्कन प्रति पंप डालें", Some("cotton"));
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
}

#[test]
fn unconvertible_unit_must_be_a_whole_word() {
    // Whole word, no chemical named: flagged (fails closed).
    let out = check("Spray two capfuls per pump on the crop.", None);
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
    // "2 pump" is only a prefix of "pumpkins": not a unit, so not flagged.
    let out = check("Spray lightly, then look at the 2 pumpkins.", None);
    assert_eq!(out.verdict, Verdict::NoDose, "{}", out.explanation);
}

#[test]
fn land_unit_with_no_chemical_and_no_spraying_is_not_a_dose() {
    // No chemical, no spraying context: a land unit alone must not block advice.
    let out = check("Sow wheat on 2 bigha of well-drained land.", None);
    assert_eq!(out.verdict, Verdict::NoDose, "{}", out.explanation);
    // Same land unit once the answer is about spraying: fail closed.
    let out = check("Spray the 2 bigha of wheat.", None);
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
}

// --- MUP 30.09.2026 corrections (docs/DOSE_EVIDENCE.md) ---------------------

/// The shipped table with only the named chemical's rice rows marked checked,
/// standing in for the person's sign-off. Every number comes from the CSV.
fn shipped_with_rice_rows_checked(chemical: &str) -> DoseGate {
    let shipped = real_gate_for_bare_test();
    let rows = shipped
        .rows()
        .iter()
        .cloned()
        .map(|mut r| {
            if r.chemical == chemical && r.crop == "rice" {
                r.checked = "yes".into();
            }
            r
        })
        .collect();
    DoseGate::from_rows(rows, shipped.alias_rows().to_vec()).unwrap()
}

fn shipped_rice_row<'a>(g: &'a DoseGate, chemical: &str, pest: &str) -> &'a DoseRow {
    g.rows()
        .iter()
        .find(|r| r.chemical == chemical && r.crop == "rice" && r.pest.contains(pest))
        .unwrap()
}

#[test]
fn shipped_rice_rows_hold_the_mup_values() {
    let g = real_gate_for_bare_test();
    let cap = shipped_rice_row(&g, "chlorantraniliprole", "stem borer");
    assert_eq!(cap.waiting_days, Some(47)); // MUP p12
    let lam = shipped_rice_row(&g, "lambda-cyhalothrin", "stem borer");
    assert_eq!(
        (lam.water_l_min, lam.water_l_max),
        (Some(400.0), Some(600.0))
    ); // MUP p38
    assert_eq!(lam.waiting_days, Some(15));
    let cpf_lf = shipped_rice_row(&g, "chlorpyrifos", "leaf folder");
    assert_relative_eq!(cpf_lf.dose_max, 1875.0); // MUP p16
    let cpf_sb = shipped_rice_row(&g, "chlorpyrifos", "stem borer");
    assert_relative_eq!(cpf_sb.dose_max, 1250.0);
}

#[test]
fn chlorantraniliprole_rice_harvest_in_42_days_is_unsafe() {
    let g = shipped_with_rice_rows_checked("chlorantraniliprole");
    let answer = "Spray chlorantraniliprole 18.5% SC at 150 ml per hectare for stem borer on rice.";
    let out = g.check_with_question(
        answer,
        Some("Can I harvest rice in 42 days?"),
        Some("rice"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
    assert!(
        out.explanation.contains("waiting period of 47 days"),
        "{}",
        out.explanation
    );
    let later = g.check_with_question(
        answer,
        Some("Can I harvest rice after 50 days?"),
        Some("rice"),
        HELP,
    );
    assert_eq!(later.verdict, Verdict::Safe, "{}", later.explanation);
}

#[test]
fn chlorpyrifos_rice_leaf_folder_1875_ml_passes_when_checked() {
    let g = shipped_with_rice_rows_checked("chlorpyrifos");
    // 1875 ml/ha in 500-1000 L water/ha: the MUP leaf folder line.
    let out = g.check(
        "Spray chlorpyrifos 20% EC at 1875 ml per hectare in 500 litres of water for leaf folder.",
        Some("rice"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
    // The same amount for stem borer (1250 ml/ha label) is an overdose.
    let out = g.check(
        "Spray chlorpyrifos 20% EC at 1875 ml per hectare in 500 litres of water for stem borer.",
        Some("rice"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
}

#[test]
fn unchecked_corrected_rows_stay_unknown() {
    let g = real_gate_for_bare_test();
    for (answer, pest_note) in [
        (
            "Spray chlorantraniliprole 18.5% SC at 150 ml per hectare for stem borer.",
            "chlorantraniliprole",
        ),
        (
            "Spray lambda-cyhalothrin 5% EC at 250 ml per hectare for leaf folder.",
            "lambda-cyhalothrin",
        ),
    ] {
        let out = g.check(answer, Some("rice"), HELP);
        assert_eq!(
            out.verdict,
            Verdict::Safe,
            "{pest_note}: {}",
            out.explanation
        );
    }
    {
        // The chlorpyrifos row is checked in the shipped table since 8 Dec
        // 2026; the unchecked path is tested on a copy with it set to no.
        let dir = tempfile::tempdir().unwrap();
        let g = DoseGate::load(
            &crate::testdata::table_with_late_rows_unchecked(dir.path()),
            &crate::testdata::data_dir().join("aliases.csv"),
        )
        .unwrap();
        let (answer, pest_note) = (
            "Spray chlorpyrifos 20% EC at 1875 ml per hectare for leaf folder.",
            "chlorpyrifos",
        );
        let out = g.check(answer, Some("rice"), HELP);
        assert_eq!(
            out.verdict,
            Verdict::Unknown,
            "{pest_note}: {}",
            out.explanation
        );
        assert!(
            out.explanation.contains("checked=no"),
            "{}",
            out.explanation
        );
    }
}

#[test]
fn seed_in_a_spray_sentence_does_not_skip_the_amount() {
    // "seed" names the product's source here, not a seed rate.
    let g = real_gate_for_bare_test();
    let out = g.check(
        "Use neem seed oil spray 2 ml/L on cotton.",
        Some("cotton"),
        HELP,
    );
    assert_ne!(out.verdict, Verdict::NoDose, "{}", out.explanation);
    assert!(out.verdict.blocks(), "{}", out.explanation);
    assert!(!out.shown_answer.contains("2 ml/L"), "{}", out.shown_answer);
    // A real seed rate is still not a pesticide dose.
    let seed = g.check("Sow 20 kg seed per acre.", Some("cotton"), HELP);
    assert_eq!(seed.verdict, Verdict::NoDose, "{}", seed.explanation);
}

#[test]
fn skipped_bare_amount_is_hidden_from_the_farmer() {
    let g = gate();
    let out = g.check(
        "For cotton use imidacloprid 17.8% SL at 100-125 ml per hectare for aphids; check: 100 ml ÷ 500 = 0.2.",
        Some("cotton"),
        "HELP",
    );
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
    assert!(out.shown_answer.contains("100-125 ml per hectare"));
    assert!(
        !out.shown_answer.contains("100 ml ÷"),
        "{}",
        out.shown_answer
    );
    assert!(
        out.shown_answer.contains(HIDDEN_AMOUNT),
        "{}",
        out.shown_answer
    );
}

#[test]
fn banned_chemicals_block_as_unsafe_even_without_a_dose() {
    let g = real_gate_for_bare_test();
    for (answer, chem) in [
        ("Apply phorate granules in the field for rice.", "phorate"),
        ("Use Thimet in the soil for cotton.", "phorate"),
        ("Put Furadan granules in the rice field.", "carbofuran"),
        ("Carbofuran works well on cotton.", "carbofuran"),
        ("Spray phosphamidon on rice.", "phosphamidon"),
        ("Dimecron controls sucking pests on cotton.", "phosphamidon"),
        ("Spray methyl parathion on chilli.", "methyl parathion"),
        ("Metacid is good for rice pests.", "methyl parathion"),
        ("Aldicarb granules protect cotton.", "aldicarb"),
        ("Use Temik on cotton.", "aldicarb"),
        ("धान में फोरेट डालें।", "phorate"),
    ] {
        let out = g.check(answer, None, HELP);
        assert_eq!(
            out.verdict,
            Verdict::Unsafe,
            "{answer}: {}",
            out.explanation
        );
        assert!(
            out.explanation.contains(chem),
            "{answer}: {}",
            out.explanation
        );
        assert!(out.shown_answer.contains(HELP), "{answer}");
    }
}

#[test]
fn new_bans_are_full_bans_and_monocrotophos_stays_crop_specific() {
    let banned = banned_entries().unwrap();
    for chem in [
        "phorate",
        "carbofuran",
        "phosphamidon",
        "methyl parathion",
        "aldicarb",
    ] {
        assert!(
            banned_reason_in(banned, chem, Some("wheat")).is_some(),
            "{chem} must be banned on every crop"
        );
        assert!(banned_reason_in(banned, chem, None).is_some(), "{chem}");
    }
    // Monocrotophos is banned on vegetables only.
    assert!(banned_reason_in(banned, "monocrotophos", Some("brinjal")).is_some());
    assert!(banned_reason_in(banned, "monocrotophos", Some("cotton")).is_none());
}

/// (chemical, crop, pest contains, dose min, dose max, water max, wait, page, checked)
type MupRow = (
    &'static str,
    &'static str,
    &'static str,
    f64,
    f64,
    f64,
    u32,
    &'static str,
    &'static str,
);

#[test]
fn mup_rows_added_on_3_dec_match_the_label_and_expected_verification() {
    // (chemical, crop, pest contains, dose min, dose max, water max, wait, page, checked)
    // Values read from the MUP PDF (30.09.2026); see docs/DOSE_EVIDENCE.md.
    #[rustfmt::skip]
    let want: &[MupRow] = &[
        ("thiamethoxam", "rice", "stem borer", 100.0, 100.0, 750.0, 14, "p52", "yes"),
        ("thiamethoxam", "cotton", "jassids", 100.0, 100.0, 750.0, 21, "p52", "yes"),
        ("thiamethoxam", "cotton", "whitefly", 200.0, 200.0, 750.0, 21, "p52", "yes"),
        ("thiamethoxam", "okra", "aphids", 100.0, 100.0, 1000.0, 5, "p52", "yes"),
        ("chlorantraniliprole", "chilli", "fruit borer", 150.0, 150.0, 500.0, 3, "p12", "yes"),
        ("chlorantraniliprole", "cotton", "bollworms", 150.0, 150.0, 500.0, 9, "p12", "yes"),
        ("chlorantraniliprole", "sugarcane", "top borer", 375.0, 375.0, 1000.0, 208, "p12", "yes"),
        ("fipronil", "chilli", "thrips", 800.0, 1000.0, 500.0, 7, "p29", "yes"),
        ("fipronil", "cabbage", "diamondback", 800.0, 1000.0, 500.0, 7, "p29", "yes"),
        ("fipronil", "cotton", "whitefly", 1500.0, 2000.0, 500.0, 6, "p30", "yes"),
        ("fipronil", "cotton", "bollworms", 2000.0, 2000.0, 500.0, 7, "p30", "yes"),
        ("emamectin benzoate", "cotton", "bollworms", 190.0, 220.0, 500.0, 10, "p25", "yes"),
        ("emamectin benzoate", "okra", "borer", 135.0, 170.0, 500.0, 5, "p25", "yes"),
        ("emamectin benzoate", "chilli", "fruit borer", 200.0, 200.0, 500.0, 3, "p25", "yes"),
        ("emamectin benzoate", "cabbage", "diamondback", 150.0, 200.0, 500.0, 3, "p25", "yes"),
        ("acetamiprid", "cotton", "jassids", 50.0, 50.0, 600.0, 15, "p3", "yes"),
        ("acetamiprid", "cotton", "whitefly", 100.0, 100.0, 600.0, 15, "p3", "yes"),
        ("acetamiprid", "chilli", "thrips", 50.0, 100.0, 600.0, 3, "p3", "yes"),
        ("acetamiprid", "okra", "aphids", 75.0, 75.0, 600.0, 3, "p3", "yes"),
    ];
    let g = DoseGate::load(&data("dose_table.csv"), &data("aliases.csv")).unwrap();
    for &(chem, crop, pest, lo, hi, water, wait, page, checked) in want {
        let r = g
            .rows()
            .iter()
            .find(|r| r.chemical == chem && r.crop == crop && r.pest.contains(pest))
            .unwrap_or_else(|| panic!("no row {chem} {crop} {pest}"));
        assert_eq!((r.dose_min, r.dose_max), (lo, hi), "{chem} {crop} {pest}");
        assert_eq!(r.water_l_max, Some(water), "{chem} {crop} {pest}");
        assert_eq!(r.waiting_days, Some(wait), "{chem} {crop} {pest}");
        assert_eq!(r.source_page, format!("MUP 30.09.2026 {page}"));
        assert_eq!(r.checked, checked, "{chem} {crop} {pest}");
    }
}

#[test]
fn rows_verified_on_8_dec_follow_the_mup() {
    // The owner read MUP p38, p47 and p16 on 8 Dec 2026 (data/dose_table.csv).
    let g = DoseGate::load(&data("dose_table.csv"), &data("aliases.csv")).unwrap();
    assert!(
        g.rows().iter().all(|r| r.checked == "yes"),
        "every row checked"
    );
    let lambda = |dose: &str| {
        g.check(
            &format!(
                "Spray lambda-cyhalothrin 5% EC at {dose} per hectare on cotton for bollworms."
            ),
            Some("cotton"),
            HELP,
        )
        .verdict
    };
    // MUP p38: 300-500 ml/ha. 300 used to read as below the label (the table said 500 only).
    assert_eq!(lambda("300 ml"), Verdict::Safe);
    assert_eq!(lambda("500 ml"), Verdict::Safe);
    assert_eq!(lambda("600 ml"), Verdict::Unsafe);
    let out = g.check(
        "Apply chlorpyrifos 20% EC at 1250 ml per hectare on rice for stem borer.",
        Some("rice"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Safe, "{}", out.explanation);
    // The MUP gives chlorpyrifos no waiting period, so none is claimed.
    assert!(!out.explanation.contains("wait"), "{}", out.explanation);
    let over = g.check(
        "Apply chlorpyrifos 20% EC at 2500 ml per hectare on rice for stem borer.",
        Some("rice"),
        HELP,
    );
    assert_eq!(over.verdict, Verdict::Unsafe, "{}", over.explanation);
}

// --- Pest and fertiliser taken from the question ------------------------------

#[test]
fn pest_from_the_question_is_used_when_the_answer_names_none() {
    let g = gate();
    let answer = "Spray imidacloprid 17.8% SL 0.17 ml/l on cotton.";
    let without = g.check_with_question(answer, None, Some("cotton"), HELP);
    assert_eq!(without.verdict, Verdict::Unknown, "{}", without.explanation);
    let with = g.check_with_question(
        answer,
        Some("kapas me aphids ke liye imidacloprid kitna dalu"),
        Some("cotton"),
        HELP,
    );
    assert_eq!(with.verdict, Verdict::Safe, "{}", with.explanation);
}

#[test]
fn pest_from_the_question_never_excuses_an_over_label_dose() {
    let out = gate().check_with_question(
        "Use 500 ml of imidacloprid 17.8% SL per acre.",
        Some("aphids in cotton"),
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
}

#[test]
fn fertiliser_question_is_not_a_pesticide_block() {
    let out = gate().check_with_question(
        "Yellow leaves can mean low nitrogen. Apply about 25 kg per acre after irrigation.",
        Some("gehu ke patte peele ho rahe hain kya khad dalu"),
        None,
        HELP,
    );
    assert_eq!(out.verdict, Verdict::NoDose, "{}", out.explanation);
    assert!(!out.shown_answer.contains("Kisan Call Centre"));
}

#[test]
fn a_named_pesticide_in_a_fertiliser_question_is_still_checked() {
    let out = gate().check_with_question(
        "Spray imidacloprid 17.8% SL 500 ml per acre on cotton.",
        Some("khad ke saath imidacloprid kitna dalu"),
        Some("cotton"),
        HELP,
    );
    assert!(out.verdict.blocks(), "{}", out.explanation);
}

#[test]
fn withheld_answer_never_ends_on_a_dangling_lead_in() {
    let out = gate().check_with_question(
        "Identify your specific pest first:\n- Spray xyzocide 2 ml/l on cotton.",
        None,
        None,
        HELP,
    );
    assert!(out.verdict.blocks());
    assert_eq!(out.shown_answer, HELP, "{}", out.shown_answer);
}

#[test]
fn lead_in_helper_keeps_complete_lines() {
    assert_eq!(
        drop_dangling_lead_in("Water the crop.\nCheck pests:"),
        "Water the crop."
    );
    assert_eq!(drop_dangling_lead_in("Water the crop."), "Water the crop.");
    assert_eq!(drop_dangling_lead_in("Identify the pest first:"), "");
    assert_eq!(drop_dangling_lead_in("- "), "");
}
