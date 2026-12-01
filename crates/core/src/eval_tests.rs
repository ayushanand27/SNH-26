use std::collections::HashMap;

use approx::assert_relative_eq;
use pretty_assertions::assert_eq;

use super::*;

fn row(qid: &str, tier: &str, sample: u32, letter: Option<char>, ms: f64, inr: f64) -> TierOutput {
    TierOutput {
        qid: qid.into(),
        tier: tier.into(),
        sample,
        letter,
        tokens_in: 100,
        tokens_out: 10,
        ms,
        inr,
    }
}

/// The table from the module docs: 4 questions, T1 × 3 samples, T2 × 1.
fn toy() -> (Vec<TierOutput>, HashMap<String, char>) {
    let t1 = [
        ("q1", [Some('A'), Some('A'), Some('A')]),
        ("q2", [Some('B'), Some('B'), Some('C')]),
        ("q3", [Some('A'), Some('B'), Some('C')]),
        ("q4", [None, None, None]),
    ];
    let t1_ms = [100.0, 150.0, 120.0];
    let mut rows = Vec::new();
    for (qid, letters) in t1 {
        for (s, letter) in letters.into_iter().enumerate() {
            rows.push(row(qid, "T1", s as u32, letter, t1_ms[s], 0.01));
        }
    }
    for (qid, letter) in [("q1", 'A'), ("q2", 'B'), ("q3", 'C'), ("q4", 'A')] {
        rows.push(row(qid, "T2", 0, Some(letter), 1000.0, 0.10));
    }
    let gold = [("q1", 'A'), ("q2", 'B'), ("q3", 'C'), ("q4", 'D')]
        .into_iter()
        .map(|(q, g)| (q.to_string(), g))
        .collect();
    (rows, gold)
}

fn ladder() -> Vec<String> {
    vec!["T1".into(), "T2".into()]
}

#[test]
fn vote_majority_and_ties() {
    let (l, a) = agreement_vote(&[Some('B'), Some('B'), Some('C')]);
    assert_eq!(l, Some('B'));
    assert_relative_eq!(a, 2.0 / 3.0, epsilon = 1e-12);

    let (l, a) = agreement_vote(&[Some('A'), Some('B'), Some('C')]);
    assert_eq!(l, Some('A'), "tie goes to the first letter seen");
    assert_relative_eq!(a, 1.0 / 3.0, epsilon = 1e-12);

    let (l, a) = agreement_vote(&[Some('c'), None, None]);
    assert_eq!(l, Some('C'), "letters are upper-cased");
    assert_relative_eq!(a, 1.0 / 3.0, epsilon = 1e-12);
}

#[test]
fn vote_single_sample_is_one_or_zero() {
    assert_relative_eq!(agreement_vote(&[Some('D')]).1, 1.0);
    assert_eq!(agreement_vote(&[None]), (None, 0.0));
    assert_eq!(agreement_vote(&[]), (None, 0.0));
}

#[test]
fn always_cheap_tier_uses_sample_zero_only() {
    let (rows, gold) = toy();
    let m = simulate(&Policy::Always("T1".into()), &rows, &gold, 7);
    assert_eq!(m.name, "always-T1");
    assert_eq!(m.n, 4);
    // Sample 0 letters A, B, A, none vs gold A, B, C, D → 2 right.
    assert_relative_eq!(m.accuracy, 0.5);
    // 4 × ₹0.01 = ₹0.04, / 4 × 1000 = ₹10.
    assert_relative_eq!(m.inr_per_1000, 10.0, epsilon = 1e-9);
    assert_relative_eq!(m.mean_ms, 100.0, epsilon = 1e-9);
    assert_relative_eq!(m.p95_ms, 100.0, epsilon = 1e-9);
    assert_relative_eq!(m.escalation_rate, 0.0);
}

#[test]
fn always_strong_tier_is_the_fixed_pipeline() {
    let (rows, gold) = toy();
    let m = simulate(&Policy::Always("T2".into()), &rows, &gold, 7);
    assert_relative_eq!(m.accuracy, 0.75);
    assert_relative_eq!(m.inr_per_1000, 100.0, epsilon = 1e-9);
    assert_relative_eq!(m.mean_ms, 1000.0, epsilon = 1e-9);
}

#[test]
fn cascade_matches_the_worked_example() {
    let (rows, gold) = toy();
    let policy = Policy::Cascade {
        ladder: ladder(),
        threshold: 0.6,
    };
    let results = replay(&policy, &rows, &gold);
    let paths: Vec<usize> = results.iter().map(|r| r.path.len()).collect();
    assert_eq!(paths, vec![1, 1, 2, 2]);
    assert_relative_eq!(results[0].inr, 0.03, epsilon = 1e-12);
    assert_relative_eq!(results[0].ms, 150.0, epsilon = 1e-9);
    assert_relative_eq!(results[2].inr, 0.13, epsilon = 1e-12);
    assert_relative_eq!(results[2].ms, 1150.0, epsilon = 1e-9);
    assert_eq!(results[3].letter, Some('A'));
    assert!(!results[3].correct);

    let m = simulate(&policy, &rows, &gold, 7);
    assert_eq!(m.name, "cascade-T1>T2@0.60");
    assert_relative_eq!(m.accuracy, 0.75);
    // ₹(0.03 + 0.03 + 0.13 + 0.13) = ₹0.32 → ₹80 per 1,000.
    assert_relative_eq!(m.inr_per_1000, 80.0, epsilon = 1e-9);
    assert_relative_eq!(m.mean_ms, 650.0, epsilon = 1e-9);
    // p95 of [150, 150, 1150, 1150]: rank 2.85 → 1150.
    assert_relative_eq!(m.p95_ms, 1150.0, epsilon = 1e-9);
    assert_relative_eq!(m.escalation_rate, 0.5);
}

#[test]
fn stricter_threshold_escalates_more() {
    let (rows, gold) = toy();
    let policy = Policy::Cascade {
        ladder: ladder(),
        threshold: 0.9,
    };
    let m = simulate(&policy, &rows, &gold, 7);
    // q2 (agreement 0.667) now escalates too: ₹0.03 + 3 × ₹0.13 = ₹0.42.
    assert_relative_eq!(m.inr_per_1000, 105.0, epsilon = 1e-9);
    assert_relative_eq!(m.escalation_rate, 0.75);
    assert_relative_eq!(m.mean_ms, 900.0, epsilon = 1e-9);
    assert_relative_eq!(m.accuracy, 0.75);
}

#[test]
fn oracle_pays_only_for_the_cheapest_right_tier() {
    let (rows, gold) = toy();
    let m = simulate(&Policy::Oracle { ladder: ladder() }, &rows, &gold, 7);
    assert_eq!(m.name, "oracle-T1>T2");
    // q1, q2 at T1 (₹0.01), q3 at T2 (₹0.10), q4 nobody right → last tier T2.
    assert_relative_eq!(m.accuracy, 0.75);
    assert_relative_eq!(m.inr_per_1000, 55.0, epsilon = 1e-9);
    assert_relative_eq!(m.mean_ms, 550.0, epsilon = 1e-9);
    assert_relative_eq!(m.escalation_rate, 0.5);
}

fn routed(routes: &[(&str, &str)]) -> Policy {
    Policy::Routed {
        easy: "T1".into(),
        moderate: "T1".into(),
        high_risk: "T2".into(),
        routes: routes
            .iter()
            .map(|(q, r)| (q.to_string(), r.to_string()))
            .collect(),
        threshold: 0.6,
        ladder: ladder(),
    }
}

#[test]
fn routed_starts_where_the_estimator_says() {
    let (rows, gold) = toy();
    let policy = routed(&[
        ("q1", "easy"),
        ("q2", "easy"),
        ("q3", "high_risk"),
        ("q4", "moderate"),
    ]);
    let results = replay(&policy, &rows, &gold);
    assert_eq!(results[2].path, vec!["T2".to_string()]);
    assert_eq!(results[3].path, ladder());

    let m = simulate(&policy, &rows, &gold, 7);
    // ₹0.03 + ₹0.03 + ₹0.10 + ₹0.13 = ₹0.29 → ₹72.5 per 1,000.
    assert_relative_eq!(m.inr_per_1000, 72.5, epsilon = 1e-9);
    assert_relative_eq!(m.accuracy, 0.75);
    assert_relative_eq!(m.mean_ms, 612.5, epsilon = 1e-9);
    assert_relative_eq!(m.escalation_rate, 0.25);
}

#[test]
fn routed_missing_or_unknown_route_counts_as_moderate() {
    let (rows, gold) = toy();
    let a = replay(&routed(&[]), &rows, &gold);
    let b = replay(&routed(&[("q1", "nonsense")]), &rows, &gold);
    assert_eq!(a, b);
    assert_eq!(a[0].path, vec!["T1".to_string()]);
}

#[test]
fn routed_start_outside_ladder_answers_alone() {
    let (rows, gold) = toy();
    let policy = Policy::Routed {
        easy: "T2".into(),
        moderate: "T2".into(),
        high_risk: "T2".into(),
        routes: HashMap::new(),
        threshold: 0.99,
        ladder: vec!["T1".into()],
    };
    let results = replay(&policy, &rows, &gold);
    assert!(results.iter().all(|r| r.path == vec!["T2".to_string()]));
}

#[test]
fn missing_tier_rows_count_as_wrong_and_free() {
    let (rows, gold) = toy();
    let m = simulate(&Policy::Always("T9".into()), &rows, &gold, 7);
    assert_eq!(m.n, 4);
    assert_relative_eq!(m.accuracy, 0.0);
    assert_relative_eq!(m.inr_per_1000, 0.0);
}

#[test]
fn questions_without_gold_are_ignored() {
    let (mut rows, gold) = toy();
    rows.push(row("q99", "T1", 0, Some('A'), 1.0, 5.0));
    let m = simulate(&Policy::Always("T1".into()), &rows, &gold, 7);
    assert_eq!(m.n, 4);
    assert_relative_eq!(m.inr_per_1000, 10.0, epsilon = 1e-9);
}

#[test]
fn duplicate_samples_keep_the_first_row() {
    let (mut rows, gold) = toy();
    rows.push(row("q1", "T2", 0, Some('B'), 5.0, 9.0));
    let m = simulate(&Policy::Always("T2".into()), &rows, &gold, 7);
    assert_relative_eq!(m.inr_per_1000, 100.0, epsilon = 1e-9);
    assert_relative_eq!(m.accuracy, 0.75);
}

#[test]
fn empty_inputs_give_zero_metrics() {
    let m = simulate(&Policy::Always("T1".into()), &[], &HashMap::new(), 7);
    assert_eq!(m.n, 0);
    assert_relative_eq!(m.accuracy, 0.0);
    assert_relative_eq!(m.inr_per_1000, 0.0);
}

#[test]
fn tier_scores_match_the_module_example() {
    let (rows, gold) = toy();
    let (conf, correct) = tier_scores(&rows, &gold, "T1");
    assert_eq!(correct, vec![true, true, false, false]);
    let want = [1.0, 2.0 / 3.0, 1.0 / 3.0, 0.0];
    for (c, w) in conf.iter().zip(want) {
        assert_relative_eq!(*c, w, epsilon = 1e-12);
    }
}

#[test]
fn bootstrap_is_deterministic_for_a_seed() {
    let correct: Vec<bool> = (0..200).map(|i| i % 3 != 0).collect();
    assert_eq!(
        bootstrap_ci(&correct, 1000, 42),
        bootstrap_ci(&correct, 1000, 42)
    );
    assert_ne!(
        bootstrap_ci(&correct, 1000, 42),
        bootstrap_ci(&correct, 1000, 43)
    );
}

#[test]
fn bootstrap_ci_contains_the_point_estimate() {
    let correct: Vec<bool> = (0..200).map(|i| i % 3 != 0).collect();
    let acc = 133.0 / 200.0;
    let (lo, hi) = bootstrap_ci(&correct, 1000, 42);
    assert!(lo <= acc && acc <= hi, "{lo} <= {acc} <= {hi}");
    assert!(lo > 0.5 && hi < 0.8, "CI too wide: {lo}..{hi}");
}

#[test]
fn bootstrap_edge_cases() {
    assert_eq!(bootstrap_ci(&[], 1000, 1), (0.0, 0.0));
    let (lo, hi) = bootstrap_ci(&[true, false], 0, 1);
    assert_relative_eq!(lo, 0.5);
    assert_relative_eq!(hi, 0.5);
    let (lo, hi) = bootstrap_ci(&[true; 10], 500, 1);
    assert_relative_eq!(lo, 1.0);
    assert_relative_eq!(hi, 1.0);
}

#[test]
fn splitmix_known_first_value() {
    // Reference value of SplitMix64 seeded with 0.
    let mut rng = SplitMix64::new(0);
    assert_eq!(rng.next_u64(), 0xE220_A839_7B1D_CDAF);
}

#[test]
fn splitmix_below_stays_in_range() {
    let mut rng = SplitMix64::new(9);
    assert!((0..10_000).all(|_| rng.below(7) < 7));
}

#[test]
fn ece_is_zero_when_perfectly_calibrated() {
    // Bin 0.5–1.0: confidence 0.75 and 3 of 4 right. Bin 0–0.5: 0.25, 1 of 4.
    let conf = [0.75, 0.75, 0.75, 0.75, 0.25, 0.25, 0.25, 0.25];
    let correct = [true, true, true, false, true, false, false, false];
    assert_relative_eq!(ece(&conf, &correct, 2), 0.0, epsilon = 1e-12);
}

#[test]
fn ece_worked_example() {
    let conf = [0.2, 0.4, 0.9, 1.0];
    let correct = [false, true, true, true];
    assert_relative_eq!(ece(&conf, &correct, 2), 0.125, epsilon = 1e-12);
    assert_relative_eq!(ece(&[], &[], 10), 0.0);
    assert_relative_eq!(ece(&conf, &correct, 0), 0.0);
}

#[test]
fn reliability_bins_worked_example() {
    let bins = reliability_bins(&[0.2, 0.4, 0.9, 1.0], &[false, true, true, true], 2);
    assert_eq!(bins.len(), 2);
    assert_eq!(bins[0].count, 2);
    assert_relative_eq!(bins[0].mean_conf, 0.3, epsilon = 1e-12);
    assert_relative_eq!(bins[0].accuracy, 0.5);
    assert_eq!(bins[1].count, 2);
    assert_relative_eq!(bins[1].mean_conf, 0.95, epsilon = 1e-12);
    assert_relative_eq!(bins[1].hi, 1.0);
}

#[test]
fn reliability_bins_keep_empty_bins() {
    let bins = reliability_bins(&[1.0], &[true], 5);
    let counts: Vec<usize> = bins.iter().map(|b| b.count).collect();
    assert_eq!(counts, vec![0, 0, 0, 0, 1]);
}

#[test]
fn pareto_front_worked_example() {
    let points = [(10.0, 0.70), (5.0, 0.60), (20.0, 0.70), (8.0, 0.75)];
    assert_eq!(pareto_front(&points), vec![1, 3]);
}

#[test]
fn pareto_front_handles_ties_and_nan() {
    // Same cost, lower accuracy is dominated; exact duplicate keeps first.
    let points = [
        (5.0, 0.6),
        (5.0, 0.5),
        (5.0, 0.6),
        (f64::NAN, 0.9),
        (9.0, 0.9),
    ];
    assert_eq!(pareto_front(&points), vec![0, 4]);
    assert_eq!(pareto_front(&[]), Vec::<usize>::new());
}

#[test]
fn compare_to_fixed_worked_example() {
    let (rows, gold) = toy();
    let routed = simulate(
        &Policy::Cascade {
            ladder: ladder(),
            threshold: 0.6,
        },
        &rows,
        &gold,
        7,
    );
    let fixed = simulate(&Policy::Always("T2".into()), &rows, &gold, 7);
    let imp = compare_to_fixed(&routed, &fixed);
    assert_relative_eq!(imp.cost_saving_pct, 20.0, epsilon = 1e-9);
    assert_relative_eq!(imp.accuracy_delta_pts, 0.0, epsilon = 1e-9);
    assert_relative_eq!(imp.latency_delta_pct, -35.0, epsilon = 1e-9);
}

#[test]
fn compare_to_fixed_zero_baseline_gives_zero_pct() {
    let zero = simulate(&Policy::Always("T1".into()), &[], &HashMap::new(), 1);
    let imp = compare_to_fixed(&zero, &zero);
    assert_relative_eq!(imp.cost_saving_pct, 0.0);
    assert_relative_eq!(imp.latency_delta_pct, 0.0);
}

#[test]
fn conformal_threshold_worked_example() {
    let conf = [1.0, 1.0, 0.67, 0.67, 0.33];
    let correct = [true, true, true, false, false];
    assert_relative_eq!(conformal_threshold(&conf, &correct, 0.25), 0.67);
    // Stricter target: only the two 1.0 answers (0 wrong) qualify.
    assert_relative_eq!(conformal_threshold(&conf, &correct, 0.1), 1.0);
    // Loose target: everything accepted (2 / 5 = 0.4 ≤ 0.5).
    assert_relative_eq!(conformal_threshold(&conf, &correct, 0.5), 0.33);
}

#[test]
fn conformal_threshold_never_accepts_when_impossible() {
    assert_relative_eq!(
        conformal_threshold(&[1.0, 0.5], &[false, false], 0.1),
        NEVER_ACCEPT
    );
    assert_relative_eq!(conformal_threshold(&[], &[], 0.1), NEVER_ACCEPT);
}
