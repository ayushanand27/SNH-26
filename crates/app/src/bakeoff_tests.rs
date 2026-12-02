use pretty_assertions::assert_eq;

use super::*;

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
    let p = Policy::shipped();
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
    assert_eq!(Policy::shipped().name(), "routed T1 / T3 / T3+verify");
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
