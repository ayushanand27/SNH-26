use pretty_assertions::assert_eq;

use super::*;
use crate::bakeoff::Call;

fn c(letter: Option<char>, inr: f64, ms: f64) -> Call {
    Call { letter, inr, ms }
}

fn item(route: &str, t1: char, t3: char, ds: Option<char>, gold: Option<char>) -> Item {
    Item {
        id: "q".into(),
        route: route.into(),
        gold,
        t1: c(Some(t1), 0.01, 500.0),
        t3: c(Some(t3), 0.02, 700.0),
        verify: c(Some('A'), 0.005, 300.0),
        ds: ds.map(|l| c(Some(l), 0.2, 2000.0)),
    }
}

#[test]
fn tau_follows_lambda_by_risk_class() {
    assert!((tau("easy") - 0.5).abs() < 1e-12);
    assert!((tau("moderate") - 2.0 / 3.0).abs() < 1e-12);
    assert!((tau("high_risk") - 0.8).abs() < 1e-12);
    // Unknown labels are treated as moderate.
    assert!((tau("other") - 2.0 / 3.0).abs() < 1e-12);
}

#[test]
fn fit_counts_cells_with_laplace_smoothing() {
    let dev = vec![
        item("easy", 'A', 'A', Some('A'), Some('A')), // agree right; agree+DS right
        item("easy", 'A', 'A', Some('B'), Some('B')), // agree wrong; agree−DS wrong
        item("easy", 'A', 'B', Some('A'), Some('A')), // split wrong(T3); split+DS shows A right
        item("easy", 'A', 'B', None, None),           // ungraded: ignored
    ];
    let cal = Calibrated::fit(&dev);
    assert_eq!((cal.stage1[0].right, cal.stage1[0].n), (1, 2));
    assert!((cal.stage1[0].p - 0.5).abs() < 1e-12);
    assert_eq!((cal.stage1[1].right, cal.stage1[1].n), (0, 1));
    assert!((cal.stage1[1].p - 1.0 / 3.0).abs() < 1e-12);
    assert_eq!((cal.stage2[2].right, cal.stage2[2].n), (1, 1));
    assert!((cal.stage2[2].p - 2.0 / 3.0).abs() < 1e-12);
    // Empty cell sits at 0.5.
    assert_eq!(cal.stage2[3].n, 0);
    assert!((cal.stage2[3].p - 0.5).abs() < 1e-12);
}

fn fixed_cal(p1: [f64; 2], p2: [f64; 4]) -> Calibrated {
    let cell = |p| Cell { p, n: 10, right: 0 };
    Calibrated {
        stage1: p1.map(cell),
        stage2: p2.map(cell),
    }
}

#[test]
fn confident_stage_one_answers_without_paying_for_ds() {
    let cal = fixed_cal([0.9, 0.3], [0.95, 0.4, 0.7, 0.2]);
    let (shown, inr, ms) = cal.run(&item("high_risk", 'B', 'B', Some('C'), Some('B')));
    assert_eq!(shown, Shown::Answer(Some('B')));
    assert!((inr - 0.03).abs() < 1e-12);
    assert!((ms - 700.0).abs() < 1e-12);
}

#[test]
fn the_worked_example_from_the_module_docs() {
    let cal = fixed_cal([0.78, 0.3], [0.86, 0.45, 0.7, 0.2]);
    // high_risk, all agree after DS: 0.86 ≥ 0.80 → shown, DS paid for.
    let (shown, inr, _) = cal.run(&item("high_risk", 'B', 'B', Some('B'), Some('B')));
    assert_eq!(shown, Shown::Answer(Some('B')));
    assert!((inr - 0.23).abs() < 1e-12);
    // DS dissents: 0.45 < 0.80 → abstain.
    let (shown, _, _) = cal.run(&item("high_risk", 'B', 'B', Some('C'), Some('B')));
    assert_eq!(shown, Shown::Abstain);
}

#[test]
fn split_shows_the_letter_ds_sides_with() {
    let cal = fixed_cal([0.9, 0.3], [0.9, 0.4, 0.7, 0.2]);
    // easy τ 0.5: split+DS p 0.7 → show T1's letter, which DS backed.
    let (shown, _, ms) = cal.run(&item("easy", 'A', 'C', Some('A'), Some('A')));
    assert_eq!(shown, Shown::Answer(Some('A')));
    assert!((ms - 2700.0).abs() < 1e-12);
    // moderate τ 0.67: split+DS 0.7 passes; split−DS 0.2 abstains.
    assert_eq!(
        cal.run(&item("moderate", 'A', 'C', Some('C'), None)).0,
        Shown::Answer(Some('C'))
    );
    assert_eq!(
        cal.run(&item("moderate", 'A', 'C', Some('D'), None)).0,
        Shown::Abstain
    );
}

#[test]
fn no_ds_call_means_abstain_below_threshold() {
    let cal = fixed_cal([0.6, 0.3], [0.9, 0.9, 0.9, 0.9]);
    assert_eq!(
        cal.run(&item("high_risk", 'B', 'B', None, Some('B'))).0,
        Shown::Abstain
    );
}

#[test]
fn ece_is_zero_when_cells_match_the_data_exactly() {
    // Two agree items, both right, p(agree) fitted would be 3/4; force 1.0.
    let cal = fixed_cal([1.0, 0.0], [1.0, 0.0, 0.0, 0.0]);
    let items = vec![
        item("easy", 'A', 'A', Some('A'), Some('A')),
        item("easy", 'B', 'B', Some('B'), Some('B')),
    ];
    let (e, n) = cal.ece_on(&items);
    assert_eq!(n, 2);
    assert!(e.abs() < 1e-12);
}

/// The committed live cells are exactly what `fit-calibrated` gives on the
/// committed dev_v2 split and replay, so the live policy cannot drift from
/// the bakeoff's held-out numbers.
#[test]
fn committed_cells_match_a_refit_on_dev_v2() {
    let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let settings = kisanroute_core::config::load(
        &repo.join("config.toml"),
        &std::path::PathBuf::from("/nonexistent.env"),
        &|_| None,
        false,
    )
    .unwrap();
    let (items, _) = crate::bakeoff::load(
        &settings,
        &repo.join("data/splits/dev_v2.jsonl"),
        &repo.join("results/replay_dev_v2.jsonl"),
    )
    .unwrap();
    let stored = CellsFile::read(&repo.join("data/calibrated_cells_dev_v2.json")).unwrap();
    assert_eq!(stored.cells, Calibrated::fit(&items));
    assert_eq!(stored.graded, 240);
    assert!(stored.fitted_on.contains("dev_v2"));
    // The same counts the test_v2 report prints for the held-out fit.
    assert_eq!(
        (stored.cells.stage1[0].n, stored.cells.stage1[0].right),
        (162, 122)
    );
    assert_eq!(
        (stored.cells.stage2[3].n, stored.cells.stage2[3].right),
        (28, 5)
    );
}

#[test]
fn cells_file_rejects_a_probability_above_one() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("c.json");
    let mut f = CellsFile::fit(&[item("easy", 'A', 'A', Some('A'), Some('A'))], "dev", "r");
    f.cells.stage1[0].p = 1.5;
    std::fs::write(&p, serde_json::to_string(&f).unwrap()).unwrap();
    assert!(CellsFile::read(&p).is_err());
    assert!(CellsFile::read(&dir.path().join("missing.json")).is_err());
}
