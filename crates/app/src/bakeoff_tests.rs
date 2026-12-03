use pretty_assertions::assert_eq;

use super::*;
use crate::calibrated::Calibrated;

fn c(letter: char, inr: f64, ms: f64) -> Call {
    Call {
        letter: Some(letter),
        inr,
        ms,
    }
}

/// The worked example from the module docs.
fn example() -> Item {
    Item {
        id: "q".into(),
        route: "easy".into(),
        gold: Some('B'),
        t1: c('B', 0.006, 500.0),
        t3: c('C', 0.012, 600.0),
        verify: c('A', 0.004, 400.0),
        ds: None,
    }
}

#[test]
fn legs_match_the_worked_example() {
    let it = example();
    assert_eq!(
        run_leg(Leg::T1, &it),
        (Shown::Answer(Some('B')), 0.006, 500.0)
    );
    assert_eq!(
        run_leg(Leg::T3, &it),
        (Shown::Answer(Some('C')), 0.012, 600.0)
    );
    let (s, i, m) = run_leg(Leg::T3Verify, &it);
    assert_eq!(s, Shown::Answer(Some('C')));
    assert!((i - 0.016).abs() < 1e-12 && (m - 1000.0).abs() < 1e-9);
    let (s, i, m) = run_leg(Leg::Agree, &it);
    assert_eq!(s, Shown::Abstain);
    assert!((i - 0.018).abs() < 1e-12 && (m - 600.0).abs() < 1e-9);
}

#[test]
fn verifier_rejection_abstains() {
    let mut it = example();
    it.verify.letter = Some('B');
    assert_eq!(run_leg(Leg::T3Verify, &it).0, Shown::Abstain);
}

#[test]
fn agree_needs_a_parsed_letter() {
    let mut it = example();
    it.t1.letter = None;
    it.t3.letter = None;
    assert_eq!(run_leg(Leg::Agree, &it).0, Shown::Abstain);
}

#[test]
fn router_uses_the_leg_for_each_route() {
    let mut easy = example();
    let mut high = example();
    high.route = "high_risk".into();
    let p = Policy::counterfactual();
    // Easy goes to T1 (right), high-risk to T3+verify (accepted C, wrong).
    let s = score(&p, &[easy.clone(), high.clone()], 1);
    assert_eq!(s.graded, 2);
    assert!((s.accuracy - 0.5).abs() < 1e-12);
    assert!((s.wrong_rate - 0.5).abs() < 1e-12);
    // KCC rows count for cost but not accuracy.
    easy.gold = None;
    high.gold = None;
    let s = score(&p, &[easy, high], 1);
    assert_eq!((s.n, s.graded), (2, 0));
    assert!((s.inr_per_1000 - (0.006 + 0.016) / 2.0 * 1000.0).abs() < 1e-9);
}

#[test]
fn names() {
    assert_eq!(Policy::fixed(Leg::T3).name(), "fixed T3");
    assert_eq!(
        Policy::counterfactual().name(),
        "routed T1 / T3 / T3+verify"
    );
}

#[test]
fn search_covers_all_64_policies() {
    assert_eq!(search(&[example()], 1).len(), 64);
}

#[test]
fn pick_never_costs_more_than_the_fixed_safe_pipeline() {
    let mut a = example();
    let mut b = example();
    b.id = "r".into();
    b.route = "high_risk".into();
    b.gold = Some('C');
    a.verify.letter = Some('B');
    let items = [a, b];
    let cap = score(&Policy::fixed(Leg::T3Verify), &items, 1).inr_per_1000;
    let p = pick(&items, 1).expect("fixed T3+verify itself is within the cap");
    assert!(p.inr_per_1000 <= cap);
}

/// Two items where a policy is cheaper than fixed T3 on both.
fn cheap_items() -> Vec<Item> {
    (0..20)
        .map(|i| Item {
            id: format!("q{i}"),
            route: "easy".into(),
            gold: Some('B'),
            t1: c('B', 0.001, 100.0),
            t3: c('B', 0.010, 200.0),
            verify: c('A', 0.002, 100.0),
            ds: None,
        })
        .collect()
}

#[test]
fn paired_ci_of_a_policy_against_itself_is_one_and_zero() {
    let items = cheap_items();
    let p = Policy::fixed(Leg::T3);
    let ci = paired_vs_t3(&p, &items, PAIRED_ITERS, 42);
    assert!((ci.cost_ratio - 1.0).abs() < 1e-12);
    assert!((ci.cost_ratio_ci.0 - 1.0).abs() < 1e-12 && (ci.cost_ratio_ci.1 - 1.0).abs() < 1e-12);
    assert!(ci.acc_delta_pts.abs() < 1e-12);
    assert_eq!(ci.cost_verdict(), "no significant cost gain");
}

#[test]
fn paired_ci_flags_a_clearly_cheaper_policy() {
    let items = cheap_items();
    let ci = paired_vs_t3(&Policy::fixed(Leg::T1), &items, PAIRED_ITERS, 42);
    assert!((ci.cost_ratio - 0.1).abs() < 1e-9);
    assert!(ci.cost_ratio_ci.1 < 1.0);
    assert_eq!(ci.cost_verdict(), "significantly cheaper");
}

#[test]
fn paired_ci_is_fixed_by_the_seed() {
    let mut items = cheap_items();
    // Make T1 wrong on some, so the accuracy delta has spread.
    for it in items.iter_mut().step_by(3) {
        it.t1.letter = Some('C');
        it.t1.inr = 0.02;
    }
    let p = Policy::fixed(Leg::T1);
    let a = paired_vs_t3(&p, &items, PAIRED_ITERS, 7);
    let b = paired_vs_t3(&p, &items, PAIRED_ITERS, 7);
    assert_eq!(a, b);
    assert!(a.acc_delta_ci.0 < a.acc_delta_pts && a.acc_delta_pts < 0.0);
}

#[test]
fn cost_ci_crossing_one_says_no_significant_gain() {
    let ci = PairedCi {
        policy: "x".into(),
        cost_ratio: 0.9,
        cost_ratio_ci: (0.7, 1.1),
        acc_delta_pts: 0.0,
        acc_delta_ci: (-1.0, 1.0),
    };
    assert_eq!(ci.cost_verdict(), "no significant cost gain");
    assert_eq!(ci.accuracy_verdict(), "no significant accuracy difference");
}

fn with_ds(t1: char, t3: char, ds: Option<char>, gold: char) -> Item {
    Item {
        id: "x".into(),
        route: "moderate".into(),
        gold: Some(gold),
        t1: c(t1, 0.01, 500.0),
        t3: c(t3, 0.02, 600.0),
        verify: c('A', 0.005, 300.0),
        ds: ds.map(|l| c(l, 0.2, 2000.0)),
    }
}

#[test]
fn vote3_does_not_pay_for_ds_when_t1_and_t3_agree() {
    let (shown, inr, ms) = run_leg(Leg::Vote3, &with_ds('B', 'B', Some('C'), 'B'));
    assert_eq!(shown, Shown::Answer(Some('B')));
    assert!((inr - 0.03).abs() < 1e-12);
    assert!((ms - 600.0).abs() < 1e-12);
}

#[test]
fn vote3_lets_ds_side_with_t1_or_t3_and_abstains_otherwise() {
    let (shown, inr, ms) = run_leg(Leg::Vote3, &with_ds('B', 'C', Some('B'), 'B'));
    assert_eq!(shown, Shown::Answer(Some('B')));
    assert!((inr - 0.23).abs() < 1e-12);
    assert!((ms - 2600.0).abs() < 1e-12);
    let (shown, _, _) = run_leg(Leg::Vote3, &with_ds('B', 'C', Some('C'), 'B'));
    assert_eq!(shown, Shown::Answer(Some('C')));
    let (shown, _, _) = run_leg(Leg::Vote3, &with_ds('B', 'C', Some('D'), 'B'));
    assert_eq!(shown, Shown::Abstain);
    let (shown, _, _) = run_leg(Leg::Tiebreak, &with_ds('B', 'C', Some('D'), 'B'));
    assert_eq!(shown, Shown::Answer(Some('C')));
}

#[test]
fn cross_legs_without_a_ds_call_abstain_instead_of_guessing() {
    let it = with_ds('B', 'C', None, 'B');
    assert_eq!(run_leg(Leg::Vote3, &it).0, Shown::Abstain);
    assert_eq!(run_leg(Leg::CrossAgree, &it).0, Shown::Abstain);
}

#[test]
fn cross_agree_runs_t3_and_ds_in_parallel() {
    let (shown, inr, ms) = run_leg(Leg::CrossAgree, &with_ds('A', 'C', Some('C'), 'C'));
    assert_eq!(shown, Shown::Answer(Some('C')));
    assert!((inr - 0.22).abs() < 1e-12);
    assert!((ms - 2000.0).abs() < 1e-12);
}

#[test]
fn cross_report_has_every_section() {
    let items = vec![
        with_ds('B', 'B', Some('B'), 'B'),
        with_ds('B', 'C', Some('B'), 'B'),
        with_ds('A', 'C', Some('D'), 'C'),
    ];
    let cal = Calibrated::fit(&items);
    let r = cross_report(&items, 1, &cal, "test");
    for want in [
        "| calibrated |",
        "| fixed vote3 |",
        "| fixed tiebreak |",
        "| fixed T3=DS |",
        "Pareto",
        "Risk-coverage dial",
        "ECE",
    ] {
        assert!(r.contains(want), "missing {want}:\n{r}");
    }
    // No blank line between a table's header and its first row.
    assert!(
        !r.contains("|---|\n\n|"),
        "table split by a blank line:\n{r}"
    );
}
