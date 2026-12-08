use approx::assert_relative_eq;
use pretty_assertions::assert_eq;

use super::*;

#[test]
fn easy_worked_example_scores_zero_and_routes_easy() {
    let e = estimate("What is the sowing time for wheat in Punjab?");
    assert_eq!(e.route, Route::Easy);
    assert_relative_eq!(e.score, 0.0);
    assert_eq!(
        e.features,
        Features {
            words: 9,
            has_devanagari: false,
            dose_or_chemical: false,
            multi_part: false,
            numeric: false,
            domain_terms: 0,
        }
    );
    // Only the final route line.
    assert_eq!(e.reasons.len(), 1);
}

#[test]
fn moderate_worked_example_scores_0_70() {
    let e = estimate(
        "Leaves of my tomato are curling and yellow, what disease is it and how to manage?",
    );
    assert_eq!(e.route, Route::Moderate);
    // 3 domain words × 0.15 = 0.45, plus multi-part 0.25 = 0.70
    assert_relative_eq!(e.score, 0.70, epsilon = 1e-12);
    assert_eq!(e.features.domain_terms, 3);
    assert!(e.features.multi_part);
    assert!(!e.features.dose_or_chemical);
}

#[test]
fn high_risk_worked_example_scores_1_15() {
    let e = estimate("How many ml of imidacloprid per litre for cotton whitefly?");
    assert_eq!(e.route, Route::HighRisk);
    // dose 1.00 + one pest word 0.15 = 1.15
    assert_relative_eq!(e.score, 1.15, epsilon = 1e-12);
    assert!(e.features.dose_or_chemical);
    assert!(e.reasons[0].contains("imidacloprid"));
    assert!(e.reasons[0].contains("ml"));
}

#[test]
fn a_short_dose_question_is_high_risk_through_the_safety_floor() {
    let e = estimate("spray kab karein?");
    assert_eq!(e.route, Route::HighRisk);
    assert!(e.reasons.last().is_some_and(|r| r.contains("high_risk")));
}

#[test]
fn every_pesticide_name_alone_triggers_the_floor() {
    for chem in CHEMICALS {
        let e = estimate(&format!("Is {chem} good?"));
        assert_eq!(e.route, Route::HighRisk, "{chem}");
    }
}

#[test]
fn romanised_hindi_dose_words_are_high_risk() {
    for q in [
        "gehu mein kaunsi dawai daalein",
        "keetnashak ka naam batao",
        "kitni matra mein daalna hai",
    ] {
        assert_eq!(estimate(q).route, Route::HighRisk, "{q}");
    }
}

#[test]
fn devanagari_dose_words_are_high_risk() {
    let e = estimate("कपास में कौन सी दवा डालें");
    assert_eq!(e.route, Route::HighRisk);
    assert!(e.features.has_devanagari);
}

#[test]
fn both_nukta_spellings_of_chhidkav_match() {
    // Precomposed ड़ (U+095C) and ड + nukta (U+0921 U+093C).
    let pre = "धान में छि\u{095C}काव कब करें";
    let dec = "धान में छि\u{0921}\u{093C}काव कब करें";
    assert_eq!(estimate(pre).route, Route::HighRisk);
    assert_eq!(estimate(dec).route, Route::HighRisk);
}

#[test]
fn a_number_with_a_unit_is_a_dose() {
    for q in [
        "Can I put 100ml per tank",
        "is 2 kg per acre ok",
        "use 1.5 l",
    ] {
        let e = estimate(q);
        assert!(e.features.dose_or_chemical, "{q}");
        assert_eq!(e.route, Route::HighRisk, "{q}");
    }
}

#[test]
fn a_number_without_a_unit_is_only_numeric() {
    let e = estimate("Best wheat variety for sowing in 2026");
    assert!(e.features.numeric);
    assert!(!e.features.dose_or_chemical);
    assert_relative_eq!(e.score, 0.10, epsilon = 1e-12);
    assert_eq!(e.route, Route::Easy);
}

#[test]
fn plural_and_ing_forms_match() {
    assert!(estimate("when spraying").features.dose_or_chemical);
    assert_eq!(estimate("whiteflies on cotton").features.domain_terms, 1);
    assert_eq!(estimate("aphids on mustard").features.domain_terms, 1);
}

#[test]
fn words_inside_other_words_do_not_match() {
    // "trust" contains "rust", "html" contains "ml": neither should fire.
    let e = estimate("I trust the html page");
    assert_eq!(e.features.domain_terms, 0);
    assert!(!e.features.dose_or_chemical);
}

#[test]
fn domain_points_are_capped_at_three_words() {
    let e = estimate("aphid thrips mite borer blight wilt");
    assert_eq!(e.features.domain_terms, 6);
    assert_relative_eq!(e.score, 0.45, epsilon = 1e-12);
    assert_eq!(e.route, Route::Moderate);
}

#[test]
fn two_question_marks_make_a_multi_part_question() {
    let e = estimate("Sowing time for wheat? Seed rate for wheat?");
    assert!(e.features.multi_part);
    assert_relative_eq!(e.score, 0.25, epsilon = 1e-12);
    assert_eq!(e.route, Route::Easy);
}

#[test]
fn also_makes_a_multi_part_question() {
    assert!(
        estimate("Tell me sowing time, also seed rate")
            .features
            .multi_part
    );
}

#[test]
fn long_question_adds_points() {
    let q = "word ".repeat(LONG_WORDS + 1);
    let e = estimate(&q);
    assert_eq!(e.features.words, LONG_WORDS + 1);
    assert_relative_eq!(e.score, 0.20, epsilon = 1e-12);
    let at_limit = estimate(&"word ".repeat(LONG_WORDS));
    assert_relative_eq!(at_limit.score, 0.0);
}

#[test]
fn devanagari_question_without_risk_words_gets_script_points() {
    let e = estimate("गेहूं की बुवाई का सही समय");
    assert!(e.features.has_devanagari);
    assert_relative_eq!(e.score, 0.10, epsilon = 1e-12);
    assert_eq!(e.route, Route::Easy);
}

#[test]
fn many_non_dose_signals_can_reach_high_risk_by_score() {
    // 3 pest words 0.45 + multi 0.25 + long 0.20 + number 0.10 = 1.00
    let mut q = String::from("aphid thrips mite on 2 crops what and how? ");
    q.push_str(&"more ".repeat(LONG_WORDS));
    let e = estimate(&q);
    assert!(!e.features.dose_or_chemical);
    assert_relative_eq!(e.score, 1.0, epsilon = 1e-12);
    assert_eq!(e.route, Route::HighRisk);
    assert!(e.reasons.last().is_some_and(|r| r.contains("1.00 or more")));
}

#[test]
fn empty_question_is_easy() {
    let e = estimate("");
    assert_eq!(e.route, Route::Easy);
    assert_eq!(e.features.words, 0);
}

#[test]
fn thresholds_are_exact_at_the_boundaries() {
    assert_eq!(route_for(29, false, Cutoffs::default()), Route::Easy);
    assert_eq!(route_for(30, false, Cutoffs::default()), Route::Moderate);
    assert_eq!(route_for(99, false, Cutoffs::default()), Route::Moderate);
    assert_eq!(route_for(100, false, Cutoffs::default()), Route::HighRisk);
    assert_eq!(route_for(0, true, Cutoffs::default()), Route::HighRisk);
}

#[test]
fn route_serialises_as_snake_case() {
    assert_eq!(
        serde_json::to_string(&Route::HighRisk).unwrap(),
        "\"high_risk\""
    );
    assert_eq!(Route::Moderate.to_string(), "moderate");
}

#[test]
fn points_format_with_two_decimals() {
    assert_eq!(fmt_points(115), "1.15");
    assert_eq!(fmt_points(70), "0.70");
    assert_eq!(fmt_points(5), "0.05");
}

#[test]
fn hindi_pesticide_questions_are_high_risk() {
    for q in [
        "कपास में सफेद मक्खी के लिए इमिडाक्लोप्रिड कितना डालें?",
        "धान में कितनी दवाई डालें?",
        "gehu me kaun si dawai daalein?",
        "टमाटर पर 2 मिली प्रति लीटर ठीक है?",
    ] {
        assert_eq!(estimate(q).route, Route::HighRisk, "{q}");
    }
}

#[test]
fn config_cutoffs_move_the_route_and_its_reason() {
    let q = "How to control leaf spot in tomato?";
    let base = estimate(q);
    assert_eq!(estimate_with(q, Cutoffs::default()), base);
    // Lower the Easy line to 0 points: every non-dose question is Moderate.
    let cut = Cutoffs {
        easy_below_points: 0,
        high_risk_at_points: 100,
        ..Cutoffs::default()
    };
    let e = estimate_with("When to sow wheat?", cut);
    assert_eq!(e.route, Route::Moderate);
    assert!(
        e.reasons.last().unwrap().contains("0.00 or more"),
        "{:?}",
        e.reasons
    );
    // The dose safety floor never moves.
    let high = Cutoffs {
        easy_below_points: 30,
        high_risk_at_points: 10_000,
        ..Cutoffs::default()
    };
    assert_eq!(
        estimate_with("How much imidacloprid per acre for cotton?", high).route,
        Route::HighRisk
    );
}

fn fuzzy() -> Cutoffs {
    Cutoffs {
        fuzzy_devanagari: true,
        latin_dose_cues: false,
        ..Cutoffs::default()
    }
}

fn toks(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_string).collect()
}

#[test]
fn fuzzy_devanagari_matches_asr_spellings() {
    use crate::estimator::fuzzy_devanagari_match as m;
    assert!(m(&toks("माटर"), "मटर"));
    assert!(m(&toks("बिमारी"), "बीमारी"));
    assert!(m(&toks("भसल"), "फसल"));
    assert!(m(&toks("लक्षन"), "लक्षण"));
    // A suffix on the token still matches.
    assert!(m(&toks("बिमारियां"), "बीमारी"));
    // Unrelated words do not.
    assert!(!m(&toks("गेहूँ"), "मटर"));
    assert!(!m(&toks("पानी"), "बीमारी"));
}

#[test]
fn fuzzy_devanagari_one_edit_needs_five_letters() {
    use crate::estimator::fuzzy_devanagari_match as m;
    // "रोग" is 3 letters: spelling folds are allowed, an extra edit is not.
    assert!(m(&toks("रोग"), "रोग"));
    assert!(!m(&toks("रोक"), "रोग"));
    // "फफूंद" is 5 letters once folded: one wrong letter still matches.
    assert!(m(&toks("फफुंदी"), "फफूंद"));
    assert!(m(&toks("फफंद"), "फफूंद"));
}

#[test]
fn fuzzy_flag_moves_a_misspelt_disease_word_only_when_on() {
    let q = "मेरी फसल में बिमारी लग गई है";
    let off = estimate_with(q, Cutoffs::default());
    let on = estimate_with(q, fuzzy());
    assert_eq!(off.features.domain_terms, 0);
    assert_eq!(on.features.domain_terms, 1);
    assert!(on.score > off.score);
    // The correct spelling scores the same with the flag on or off.
    let right = "मेरी फसल में बीमारी लग गई है";
    assert_eq!(
        estimate_with(right, Cutoffs::default()),
        estimate_with(right, fuzzy())
    );
}

#[test]
fn flag_off_matches_every_stored_split_route() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/splits");
    let mut rows = 0;
    for f in std::fs::read_dir(dir).unwrap() {
        let p = f.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        for line in std::fs::read_to_string(&p).unwrap().lines() {
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            let (q, stored) = (
                v["question"].as_str().unwrap(),
                v["route"].as_str().unwrap(),
            );
            let e = estimate_with(q, Cutoffs::default());
            assert_eq!(e, estimate(q));
            assert_eq!(e.route.as_str(), stored, "{} in {}", v["id"], p.display());
            rows += 1;
        }
    }
    assert!(rows > 500, "only {rows} rows read");
}
