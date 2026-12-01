use std::path::PathBuf;

use approx::assert_relative_eq;
use pretty_assertions::assert_eq;

use super::*;
use crate::config;
use crate::cost::cost_usd;

fn settings() -> Settings {
    let cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.toml");
    config::load(&cfg, &PathBuf::from("/nonexistent.env"), &|_| None, false).unwrap()
}

#[test]
fn fresh_budget_has_spent_nothing() {
    let b = QuestionBudget::new(0.30);
    assert_relative_eq!(b.limit_inr(), 0.30);
    assert_relative_eq!(b.spent_inr(), 0.0);
}

#[test]
fn call_that_fits_exactly_is_admitted() {
    let mut b = QuestionBudget::new(1.0);
    b.charge(0.25);
    assert_eq!(b.admit(0.75), Ok(()));
}

#[test]
fn call_that_would_overshoot_is_refused_with_the_numbers() {
    let mut b = QuestionBudget::new(1.0);
    b.charge(0.25);
    let err = b.admit(0.80).unwrap_err();
    assert_relative_eq!(err.spent_inr, 0.25);
    assert_relative_eq!(err.next_worst_inr, 0.80);
    assert_relative_eq!(err.limit_inr, 1.0);
    let text = err.to_string();
    assert!(text.contains("0.2500"), "{text}");
    assert!(text.contains("0.8000"), "{text}");
    assert!(text.contains("1.0000"), "{text}");
}

#[test]
fn charges_add_up() {
    let mut b = QuestionBudget::new(1.0);
    b.charge(0.1);
    b.charge(0.2);
    assert_relative_eq!(b.spent_inr(), 0.3, epsilon = 1e-12);
}

#[test]
fn nan_worst_case_fails_closed() {
    let b = QuestionBudget::new(1.0);
    assert!(b.admit(f64::NAN).is_err());
}

#[test]
fn negative_worst_case_fails_closed() {
    // A negative cost can only come from a bug; never let it make room.
    let mut b = QuestionBudget::new(1.0);
    b.charge(0.9);
    assert!(b.admit(-5.0).is_err());
}

#[test]
fn unreadable_charge_spends_the_whole_budget() {
    let mut b = QuestionBudget::new(1.0);
    b.charge(f64::NAN);
    assert!(b.admit(0.0).is_err());
    let mut b = QuestionBudget::new(1.0);
    b.charge(-1.0);
    assert!(b.admit(0.0).is_err());
}

#[test]
fn nan_limit_admits_nothing() {
    let b = QuestionBudget::new(f64::NAN);
    assert!(b.admit(0.0).is_err());
}

#[test]
fn worst_case_bills_every_prompt_byte_and_the_full_output_cap() {
    let s = settings();
    let model = s.tiers["T3"].model.clone();
    let worst = worst_case_call_usd(&s, &model, 3_000, 1_200).unwrap();
    let expected = cost_usd(&s, &model, 3_000, 1_200).unwrap();
    assert_relative_eq!(worst, expected, epsilon = 1e-15);
    // T3 at $0.15 in / $0.60 out: (3000 × 0.15 + 1200 × 0.60) / 1e6 = $0.00117.
    assert_relative_eq!(worst, 0.001_17, epsilon = 1e-12);
}

#[test]
fn worst_case_for_an_unpriced_model_is_an_error() {
    let s = settings();
    assert!(worst_case_call_usd(&s, "no/such-model", 10, 10).is_err());
}
