use super::*;
use crate::eval::ece;

/// 100 answers at raw 1.0 (80 right) and 100 at raw 0.0 (30 right).
fn two_groups() -> (Vec<f64>, Vec<bool>) {
    let mut raw = Vec::new();
    let mut ok = Vec::new();
    for i in 0..100 {
        raw.push(1.0);
        ok.push(i < 80);
        raw.push(0.0);
        ok.push(i < 30);
    }
    (raw, ok)
}

#[test]
fn fit_recovers_group_accuracies() {
    let (raw, ok) = two_groups();
    let p = fit_platt(&raw, &ok).unwrap();
    assert!((p.prob(1.0) - 0.80).abs() < 0.02, "{}", p.prob(1.0));
    assert!((p.prob(0.0) - 0.30).abs() < 0.02, "{}", p.prob(0.0));
}

#[test]
fn fit_lowers_ece_on_miscalibrated_scores() {
    let (raw, ok) = two_groups();
    let p = fit_platt(&raw, &ok).unwrap();
    let cal: Vec<f64> = raw.iter().map(|r| p.prob(*r)).collect();
    assert!(ece(&cal, &ok, 10) < ece(&raw, &ok, 10));
    assert!(ece(&cal, &ok, 10) < 0.03);
}

#[test]
fn prob_is_monotone_for_positive_slope() {
    let p = Platt { a: 2.0, b: -1.0 };
    assert!(p.prob(0.0) < p.prob(0.5) && p.prob(0.5) < p.prob(1.0));
    assert!((p.prob(0.5) - 0.5).abs() < 1e-12);
}

#[test]
fn one_class_stays_finite() {
    let p = fit_platt(&[1.0, 0.0, 1.0], &[true, true, true]).unwrap();
    assert!(p.a.is_finite() && p.b.is_finite());
    assert!(p.prob(1.0) < 1.0);
}

#[test]
fn empty_or_nan_input_is_none() {
    assert_eq!(fit_platt(&[], &[]), None);
    assert_eq!(fit_platt(&[f64::NAN], &[true]), None);
}

#[test]
fn fit_is_deterministic() {
    let (raw, ok) = two_groups();
    assert_eq!(fit_platt(&raw, &ok), fit_platt(&raw, &ok));
}
