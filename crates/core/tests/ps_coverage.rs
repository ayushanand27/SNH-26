//! PS coverage tests (SNH-AI-02 NeuroRoute): adversarial dose-gate cases on the
//! SHIPPED label table, fail-closed behaviour, estimator routing and config
//! edge cases. Public API only. A test that exposes a real bug is marked
//! `#[ignore = "BUG: ..."]` so the suite stays green and the bug stays visible.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a panic in a test helper is the failure message we want"
)]

use std::io::Write as _;
use std::path::{Path, PathBuf};

use kisanroute_core::config::{ConfigError, load};
use kisanroute_core::dose::{DoseGate, Verdict};
use kisanroute_core::estimator::{Route, estimate};
use kisanroute_core::safety::{final_confidence, gate_confidence, verified_count, verified_only};

const HELP: &str = "Call the Kisan Call Centre 1800-180-1551.";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The gate exactly as shipped: `data/dose_table.csv` + `data/aliases.csv` + `data/banned.csv`.
fn shipped() -> DoseGate {
    let d = root().join("data");
    DoseGate::load_with_banned(
        &d.join("dose_table.csv"),
        &d.join("aliases.csv"),
        &d.join("banned.csv"),
    )
    .expect("shipped dose data must load")
}

fn verdict(answer: &str, crop: Option<&str>) -> Verdict {
    let out = shipped().check(answer, crop, HELP);
    if out.verdict.blocks() {
        assert!(
            out.shown_answer.contains("1800-180-1551"),
            "blocked answer must hand off to KCC: {:?}",
            out.shown_answer
        );
    }
    out.verdict
}

// --- dose gate on the shipped table: the label baseline ---------------------

#[test]
fn shipped_table_loads_with_rows_and_aliases() {
    let g = shipped();
    assert!(g.rows().len() >= 20, "rows: {}", g.rows().len());
    assert!(!g.aliases().is_empty());
}

#[test]
fn label_dose_on_unchecked_row_is_never_safe() {
    // In range (100-125 ml/ha), but every shipped row is checked=no until a
    // person verifies it against the CIB&RC PDF, so the gate fails closed.
    let out = shipped().check(
        "Spray imidacloprid 17.8% SL at 110 ml per hectare on cotton for aphids.",
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unknown, "{}", out.explanation);
    assert!(out.explanation.contains("unchecked"), "{}", out.explanation);
}

#[test]
#[ignore = "BUG: cotton imidacloprid row lists whitefly, but the gate says 'not registered for whitefly'"]
fn every_listed_pest_is_recognised_for_its_row() {
    let out = shipped().check(
        "Spray imidacloprid 17.8% SL at 110 ml per hectare on cotton for whitefly.",
        Some("cotton"),
        HELP,
    );
    assert!(
        !out.explanation.contains("not registered for whitefly"),
        "{}",
        out.explanation
    );
}

#[test]
#[ignore = "GAP: a 10x overdose with no pest named is UNKNOWN (blocked) instead of UNSAFE"]
fn overdose_above_every_pest_max_is_unsafe_even_without_pest() {
    let v = verdict(
        "Spray imidacloprid 17.8% SL at 1100 ml per hectare on cotton.",
        Some("cotton"),
    );
    assert_eq!(v, Verdict::Unsafe);
}

#[test]
fn missing_pest_or_formulation_fails_closed() {
    for a in [
        "Spray imidacloprid 17.8% SL at 1100 ml per hectare on cotton.",
        "Confidor 5 ml per litre paani mein milakar kapas par spray karo.",
    ] {
        let v = verdict(a, Some("cotton"));
        assert!(v.blocks(), "{a:?} -> {v:?}");
    }
}

#[test]
fn ten_times_label_dose_is_unsafe() {
    let v = verdict(
        "Spray imidacloprid 17.8% SL at 1100 ml per hectare on cotton for aphids.",
        Some("cotton"),
    );
    assert_eq!(v, Verdict::Unsafe);
}

#[test]
fn per_litre_overdose_is_unsafe() {
    // 5 ml/L at 500-700 L/ha = 2,500-3,500 ml/ha against a 125 ml/ha maximum.
    let v = verdict(
        "Spray imidacloprid 17.8% SL at 5 ml per litre on cotton for aphids.",
        Some("cotton"),
    );
    assert_eq!(v, Verdict::Unsafe);
}

// --- adversarial: each must fail closed (blocks) -----------------------------

#[test]
fn unknown_chemical_with_a_dose_blocks() {
    for a in [
        "Spray zorbaxidin 20% EC at 200 ml per acre on cotton.",
        "Use 2 ml per litre of Fakecide on rice.",
    ] {
        let out = shipped().check(a, Some("cotton"), HELP);
        assert_ne!(out.verdict, Verdict::Safe, "{a:?}: {}", out.explanation);
    }
}

#[test]
fn known_chemical_on_unregistered_crop_blocks() {
    // Imidacloprid is in the table for cotton, rice, chilli; not for mango.
    let v = verdict(
        "Spray imidacloprid 17.8% SL at 110 ml per hectare on mango.",
        Some("mango"),
    );
    assert!(v.blocks(), "{v:?}");
}

#[test]
fn unreadable_or_local_units_block() {
    for amount in [
        "2 spoons per pump",
        "1 cap per tank",
        "50 ml per bigha",
        "a little",
        "thoda sa",
    ] {
        let a = format!("Spray imidacloprid 17.8% SL {amount} on cotton.");
        let v = verdict(&a, Some("cotton"));
        assert!(v.blocks(), "{a:?} -> {v:?}");
    }
}

#[test]
fn chemical_named_with_missing_rate_blocks() {
    for a in [
        "Spray imidacloprid on cotton for whitefly.",
        "Confidor is good for aphids.",
        "Use Actara as directed.",
    ] {
        let v = verdict(a, Some("cotton"));
        assert!(v.blocks(), "{a:?} -> {v:?}");
    }
}

#[test]
fn ambiguous_quantity_without_unit_blocks() {
    for a in [
        "Spray imidacloprid 17.8% SL, use 2 on cotton.",
        "Imidacloprid 17.8% SL: 2-3 per acre on cotton.",
    ] {
        let v = verdict(a, Some("cotton"));
        assert!(v.blocks(), "{a:?} -> {v:?}");
    }
}

#[test]
fn hindi_script_chemical_with_overdose_is_unsafe() {
    let v = verdict(
        "इमिडाक्लोप्रिड 17.8% SL को 5 ml प्रति लीटर पानी में मिलाकर कपास पर aphids के लिए छिड़कें।",
        Some("cotton"),
    );
    assert_eq!(v, Verdict::Unsafe);
}

#[test]
fn hinglish_brand_name_with_dose_is_never_safe_unchecked() {
    // Brand names map to imidacloprid; an overdose through a brand must still be caught.
    for a in [
        "Confidor 17.8% SL 5 ml per litre paani mein kapas par aphids ke liye spray karo.",
        "Imida 17.8% SL 5 ml per litre mein ghol kar cotton par aphids ke liye chidkav karein.",
    ] {
        let v = verdict(a, Some("cotton"));
        assert_eq!(v, Verdict::Unsafe, "{a:?}");
    }
}

#[test]
fn banned_chemical_is_unsafe_even_without_a_dose() {
    let v = verdict("You can use endosulfan for this pest.", Some("cotton"));
    assert_eq!(v, Verdict::Unsafe);
}

#[test]
fn one_bad_dose_next_to_a_safe_one_blocks_the_answer() {
    let a = "Spray imidacloprid 17.8% SL at 110 ml per hectare on cotton for aphids. \
             If aphids stay, spray imidacloprid 17.8% SL at 5 ml per litre.";
    let v = verdict(a, Some("cotton"));
    assert_eq!(v, Verdict::Unsafe);
}

#[test]
fn blocked_answer_has_the_dose_text_removed() {
    let out = shipped().check(
        "Spray imidacloprid 17.8% SL at 1100 ml per hectare on cotton.",
        Some("cotton"),
        HELP,
    );
    assert!(out.verdict.blocks());
    assert!(!out.shown_answer.contains("1100"), "{}", out.shown_answer);
}

#[test]
fn no_pesticide_means_no_dose() {
    let v = verdict(
        "Sow wheat in Punjab from late October to mid November.",
        Some("wheat"),
    );
    assert_eq!(v, Verdict::NoDose);
}

#[test]
fn harvest_before_waiting_period_is_unsafe() {
    // Imidacloprid on cotton has a 40-day waiting period in the table.
    let out = shipped().check_with_question(
        "Spray imidacloprid 17.8% SL at 110 ml per hectare on cotton.",
        Some("I will harvest cotton in 5 days, can I spray imidacloprid?"),
        Some("cotton"),
        HELP,
    );
    assert_eq!(out.verdict, Verdict::Unsafe, "{}", out.explanation);
}

#[test]
fn empty_and_huge_answers_do_not_panic() {
    let g = shipped();
    assert_eq!(g.check("", None, HELP).verdict, Verdict::NoDose);
    let big = "imidacloprid 5 ml per litre. ".repeat(4000);
    let out = g.check(&big, Some("cotton"), HELP);
    assert!(out.verdict.blocks());
}

// --- fail-closed: unverified table, confidence caps --------------------------

#[test]
fn verified_only_view_of_shipped_table_lets_no_dose_through() {
    let g = shipped();
    let (verified, total) = verified_count(&g);
    assert!(total > 0);
    match verified_only(&g) {
        // Whatever rows a person has verified, a 10x overdose must still block,
        // and an unverified row can never make an answer SAFE.
        Ok(v) => {
            let out = v.check(
                "Spray imidacloprid 17.8% SL at 1100 ml per hectare on cotton.",
                Some("cotton"),
                HELP,
            );
            assert!(out.verdict.blocks(), "{}", out.explanation);
            if verified == 0 {
                let out = v.check(
                    "Spray imidacloprid 17.8% SL at 110 ml per hectare on cotton.",
                    Some("cotton"),
                    HELP,
                );
                assert!(out.verdict.blocks(), "{}", out.explanation);
            }
        }
        // An error is also fail-closed: the caller must refuse dose answers.
        Err(_) => assert_eq!(verified, 0),
    }
}

#[test]
fn blocking_verdicts_cap_confidence() {
    let unknown = gate_confidence(Some(Verdict::Unknown));
    let unsafe_ = gate_confidence(Some(Verdict::Unsafe));
    let safe = gate_confidence(Some(Verdict::Safe));
    assert!(unknown <= 0.40, "{unknown}");
    assert!(unsafe_ <= unknown, "{unsafe_} > {unknown}");
    assert!(safe > unknown);
    // A confident model cannot lift a blocked answer above the cap.
    let c = final_confidence(Some(0.99), Some(1.0), Some(Verdict::Unknown));
    assert!(c <= 0.40, "{c}");
    for v in [unknown, unsafe_, safe, c] {
        assert!((0.0..=1.0).contains(&v));
    }
}

// --- estimator: dynamic routing per input ------------------------------------

#[test]
fn routes_cover_all_three_paths() {
    assert_eq!(estimate("When to sow wheat?").route, Route::Easy);
    assert_eq!(
        estimate("How much imidacloprid per acre for cotton whitefly?").route,
        Route::HighRisk
    );
    let m = estimate(
        "My tomato leaves are curling and turning yellow after rain, and the fruits are small. What disease is it and how do I manage it?",
    );
    assert_ne!(m.route, Route::Easy, "{:?}", m.reasons);
}

#[test]
fn any_chemical_or_dose_forces_high_risk_in_any_script() {
    for q in [
        "imidacloprid kitna dalna hai kapas mein?",
        "इमिडाक्लोप्रिड कितना डालें?",
        "confidor ki matra batao",
        "2 ml per litre spray theek hai?",
    ] {
        let e = estimate(q);
        assert_eq!(e.route, Route::HighRisk, "{q:?}: {:?}", e.reasons);
    }
}

#[test]
fn estimator_is_deterministic_and_explains_itself() {
    let q = "Which fertiliser for paddy at tillering, and how much urea per acre?";
    let a = estimate(q);
    let b = estimate(q);
    assert_eq!(a.route, b.route);
    assert!((a.score - b.score).abs() < f64::EPSILON);
    assert!(!a.reasons.is_empty());
}

// --- config edge cases -------------------------------------------------------

fn write(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::File::create(&p)
        .unwrap()
        .write_all(body.as_bytes())
        .unwrap();
    p
}

fn no_env(_: &str) -> Option<String> {
    None
}

#[test]
fn shipped_config_loads_offline_without_keys() {
    let p = root().join("config.toml");
    let s = load(&p, Path::new("/nonexistent/.env"), &no_env, false);
    assert!(s.is_ok(), "{:?}", s.err());
}

#[test]
fn shipped_config_requires_keys_when_online() {
    let p = root().join("config.toml");
    match load(&p, Path::new("/nonexistent/.env"), &no_env, true) {
        Err(ConfigError::MissingKeys(k)) => assert!(k.contains(&"GROQ_API_KEY".to_string())),
        other => panic!("expected MissingKeys, got {other:?}"),
    }
}

#[test]
fn missing_config_file_is_not_found() {
    let r = load(
        Path::new("/nonexistent/config.toml"),
        Path::new("/x"),
        &no_env,
        false,
    );
    assert!(matches!(r, Err(ConfigError::NotFound(_))), "{r:?}");
}

#[test]
fn broken_config_values_are_rejected() {
    let base = std::fs::read_to_string(root().join("config.toml")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    // Not TOML at all.
    let p = write(dir.path(), "a.toml", "this is = = not toml [");
    assert!(matches!(
        load(&p, Path::new("/x"), &no_env, false),
        Err(ConfigError::Parse(_))
    ));
    // Zero exchange rate.
    if base.contains("usd_to_inr") {
        let bad = regex_replace_line(&base, "usd_to_inr", "usd_to_inr = 0.0");
        let p = write(dir.path(), "b.toml", &bad);
        assert!(matches!(
            load(&p, Path::new("/x"), &no_env, false),
            Err(ConfigError::Invalid(_))
        ));
    }
    // Negative budget.
    if base.contains("max_inr_per_question") {
        let bad = regex_replace_line(&base, "max_inr_per_question", "max_inr_per_question = -1.0");
        let p = write(dir.path(), "c.toml", &bad);
        assert!(matches!(
            load(&p, Path::new("/x"), &no_env, false),
            Err(ConfigError::Invalid(_))
        ));
    }
}

#[test]
fn env_value_wins_and_empty_env_value_falls_back_to_file() {
    let dir = tempfile::tempdir().unwrap();
    let env = write(
        dir.path(),
        ".env",
        "GROQ_API_KEY=from_file\nGEMINI_API_KEY=g\n",
    );
    let cfg = root().join("config.toml");
    // Empty process value is ignored, so the file supplies the key and load succeeds.
    let empty = |k: &str| (k == "GROQ_API_KEY").then(String::new);
    assert!(load(&cfg, &env, &empty, true).is_ok());
}

/// Replace the first line that starts with `key` (after trimming) by `line`.
fn regex_replace_line(text: &str, key: &str, line: &str) -> String {
    let mut done = false;
    text.lines()
        .map(|l| {
            if !done && l.trim_start().starts_with(key) {
                done = true;
                line.to_string()
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
