use pretty_assertions::assert_eq;

use super::*;
use crate::bakeoff::Call;

fn c(letter: char, inr: f64, ms: f64) -> Call {
    Call {
        letter: Some(letter),
        inr,
        ms,
    }
}

fn item(t1: char, t3: char, verify: char, gold: char) -> Item {
    Item {
        id: "q".into(),
        route: "moderate".into(),
        gold: Some(gold),
        t1: c(t1, 0.001, 300.0),
        t3: c(t3, 0.002, 500.0),
        verify: c(verify, 0.0005, 200.0),
        ds: None,
    }
}

fn ti(it: Item, points: u32, dose: bool) -> TuneItem {
    TuneItem {
        item: it,
        points,
        dose,
    }
}

/// Identity-like calibration: p(raw) is 0.1 at 0, 0.5 at 0.5, 0.9 at 1.
fn cal() -> Calib {
    let p = Platt {
        a: 2.0 * 9f64.ln(),
        b: -(9f64.ln()),
    };
    Calib { agree: p, full: p }
}

fn knobs(escalate_below: f64, abstain_below: f64) -> Knobs {
    Knobs {
        easy_below: 30,
        high_risk_at: 100,
        escalate_below,
        abstain_below,
    }
}

#[test]
fn dose_words_are_always_high_risk() {
    let k = knobs(0.5, 0.5);
    assert_eq!(route_of(&k, 0, true), Route::HighRisk);
    assert_eq!(route_of(&k, 0, false), Route::Easy);
    assert_eq!(route_of(&k, 30, false), Route::Moderate);
    assert_eq!(route_of(&k, 100, false), Route::HighRisk);
}

#[test]
fn easy_is_one_small_call() {
    let r = run_one(
        &knobs(0.5, 0.5),
        &cal(),
        &ti(item('B', 'C', 'B', 'B'), 0, false),
    );
    assert_eq!(r.shown, Shown::Answer(Some('B')));
    assert!((r.inr - 0.001).abs() < 1e-12 && (r.ms - 300.0).abs() < 1e-9);
    assert_eq!(r.calls, 1);
}

#[test]
fn confident_moderate_stops_without_the_verifier() {
    let r = run_one(
        &knobs(0.5, 0.5),
        &cal(),
        &ti(item('B', 'B', 'B', 'B'), 40, false),
    );
    assert_eq!(r.shown, Shown::Answer(Some('B')));
    assert_eq!(r.calls, 2);
    assert!((r.inr - 0.003).abs() < 1e-12);
    // Parallel: the slower of the two.
    assert!((r.ms - 500.0).abs() < 1e-9);
}

#[test]
fn unsure_moderate_escalates_then_abstains() {
    // T1 and T3 disagree: p = 0.1 < 0.5, so the verifier runs. It rejects:
    // raw (0 + 0) / 2 = 0, p = 0.1 < 0.5 abstain threshold.
    let r = run_one(
        &knobs(0.5, 0.5),
        &cal(),
        &ti(item('B', 'C', 'B', 'C'), 40, false),
    );
    assert_eq!(r.shown, Shown::Abstain);
    assert_eq!(r.calls, 3);
    assert!((r.inr - 0.0035).abs() < 1e-12);
    assert!((r.ms - 700.0).abs() < 1e-9);
}

#[test]
fn high_risk_abstains_when_the_verifier_rejects_whatever_the_threshold() {
    let r = run_one(
        &knobs(0.0, 0.0),
        &cal(),
        &ti(item('B', 'B', 'B', 'B'), 0, true),
    );
    assert_eq!(r.shown, Shown::Abstain);
    assert_eq!(r.calls, 3);
}

#[test]
fn high_risk_answers_when_verified_and_confident() {
    let r = run_one(
        &knobs(0.5, 0.5),
        &cal(),
        &ti(item('B', 'B', 'A', 'B'), 0, true),
    );
    assert_eq!(r.shown, Shown::Answer(Some('B')));
}

#[test]
fn refuses_the_test_split() {
    let tests = vec!["abc".to_string()];
    assert!(refuse_test("dev_v1.jsonl", "abc", &tests).is_err());
    assert!(refuse_test("dev_v1.jsonl", "def", &tests).is_ok());
    // Any test split by name, whatever its version or hash.
    for name in [
        "test_v1.jsonl",
        "test_v2.jsonl",
        "test_v9.jsonl",
        "TEST_v3.jsonl",
    ] {
        assert!(refuse_test(name, "def", &tests).is_err(), "{name}");
    }
    assert!(refuse_test("dev_v2.jsonl", "def", &tests).is_ok());
}

#[test]
fn grid_is_ordered_and_consistent() {
    let g = grid();
    assert!(g.len() > 1000);
    assert!(g.iter().all(|k| k.easy_below <= k.high_risk_at));
    assert!(
        g.iter()
            .any(|k| k.high_risk_at == 0 && k.abstain_below == 0.0)
    );
}

#[test]
fn all_high_risk_with_no_threshold_is_fixed_t3_verify() {
    let k = Knobs {
        easy_below: 0,
        high_risk_at: 0,
        escalate_below: 0.0,
        abstain_below: 0.0,
    };
    for (v, shown) in [('A', Shown::Answer(Some('C'))), ('B', Shown::Abstain)] {
        let r = run_one(&k, &cal(), &ti(item('B', 'C', v, 'C'), 5, false));
        assert_eq!(r.route, Route::HighRisk);
        assert_eq!(r.shown, shown);
    }
}

fn row(acc: f64, wrong: f64, per_correct: f64) -> TuneScore {
    TuneScore {
        accuracy: acc,
        wrong_rate: wrong,
        abstain_rate: 1.0 - acc - wrong,
        inr_per_correct: per_correct,
        inr_per_1000: 0.0,
        mean_ms: 0.0,
        correct: 1,
        graded: 1,
        n: 1,
    }
}

#[test]
fn choose_takes_the_cheapest_feasible() {
    let k = knobs(0.5, 0.5);
    let rows = vec![
        (k, row(0.80, 0.10, 0.05)),
        (k, row(0.76, 0.09, 0.03)),
        (k, row(0.76, 0.12, 0.01)),
    ];
    let c = choose(&rows, 0.75, 0.10).unwrap();
    assert!(c.feasible);
    assert!((c.score.inr_per_correct - 0.03).abs() < 1e-12);
}

#[test]
fn choose_falls_back_to_the_safe_set_when_nothing_is_feasible() {
    let k = knobs(0.5, 0.5);
    let rows = vec![
        (k, row(0.70, 0.09, 0.05)),
        (k, row(0.60, 0.05, 0.01)),
        (k, row(0.90, 0.20, 0.01)),
    ];
    let c = choose(&rows, 0.75, 0.10).unwrap();
    assert!(!c.feasible);
    assert!((c.score.accuracy - 0.70).abs() < 1e-12);
}

#[test]
fn choose_with_no_safe_row_is_none() {
    let k = knobs(0.5, 0.5);
    assert!(choose(&[(k, row(0.9, 0.2, 0.01))], 0.75, 0.10).is_none());
}

#[test]
fn tuned_config_round_trips_through_toml() {
    let t = TunedConfig {
        split: "dev_v1".into(),
        split_sha256: "x".into(),
        feasible: false,
        note: "n".into(),
        knobs: knobs(0.55, 0.4),
        calibration: cal(),
    };
    let s = toml::to_string(&t).unwrap();
    let back: TunedConfig = toml::from_str(&s).unwrap();
    assert_eq!(back, t);
}
