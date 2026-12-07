//! Proofs for the graph composer (`kisanroute_core::graph`).
//!
//! T1: three (input, cap) pairs give graphs that match none of the three
//!     route templates.
//! T2: thousands of generated (question, cap) pairs never break a hard rule.
//! T3: on the 183 frozen test_v5 questions the composer returns exactly the
//!     template graph, so the v5 numbers still describe the shipped graph.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use kisanroute_core::config::{self, Settings};
use kisanroute_core::estimator::{Route, estimate};
use kisanroute_core::graph::{compose, validate};
use kisanroute_core::plan::{NodeKind, Plan, plan_for};

const EASY_Q: &str = "What is the sowing time for wheat in Punjab?";
const MODERATE_Q: &str =
    "Leaves of my tomato are curling and yellow, what disease is it and how to manage?";
const HIGH_Q: &str = "How many ml of imidacloprid per litre for cotton whitefly?";

fn load(file: &str, cap: Option<f64>) -> Settings {
    let cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(file);
    let mut s = config::load(&cfg, &PathBuf::from("/nonexistent.env"), &|_| None, false).unwrap();
    if let Some(c) = cap {
        s.budget.max_inr_per_question = c;
    }
    s
}

fn kinds(p: &Plan) -> Vec<NodeKind> {
    p.nodes.iter().map(|n| n.kind.clone()).collect()
}

fn labels(p: &Plan) -> String {
    p.nodes
        .iter()
        .map(|n| n.kind.label())
        .collect::<Vec<_>>()
        .join(" -> ")
}

#[test]
fn t1_three_inputs_give_graphs_that_match_no_route_template() {
    // This proof pins the composer on the price-ordered HighRisk template
    // (T3 answers, T2 verifies), whose ₹2.20 floor sits between the two caps.
    let price_rule = |cap| {
        let mut s = load("config.live.toml", cap);
        s.routing.answer_by_dev_accuracy = false;
        s.routing.answer_tier.clear();
        s
    };
    let live = price_rule(None);
    let templates: Vec<Vec<NodeKind>> = [EASY_Q, MODERATE_Q, HIGH_Q]
        .iter()
        .map(|q| kinds(&plan_for(&estimate(q), &live)))
        .collect();

    let mut rows: Vec<(String, f64, Plan)> = Vec::new();
    let tight = price_rule(Some(0.5));
    rows.push((
        "dose question".into(),
        0.5,
        compose(&estimate(HIGH_Q), &tight).plan,
    ));
    let mid = price_rule(Some(2.0));
    rows.push((
        "dose question".into(),
        2.0,
        compose(&estimate(HIGH_Q), &mid).plan,
    ));
    rows.push((
        "voice note, dose question".into(),
        0.5,
        compose(&estimate(HIGH_Q), &tight)
            .plan
            .with_transcribe("whisper-large-v3-turbo", 0.01),
    ));

    println!("| Input | Cap (INR) | Graph |\n|---|--:|---|");
    for (name, cap, plan) in &rows {
        println!("| {name} | {cap:.2} | {} |", labels(plan));
    }
    for (name, cap, plan) in &rows {
        // Media nodes are in front of the composed graph; compare the rest.
        let core: Vec<NodeKind> = kinds(plan)
            .into_iter()
            .filter(|k| !matches!(k, NodeKind::Transcribe { .. } | NodeKind::Describe { .. }))
            .collect();
        assert!(
            !templates.contains(&core),
            "{name} at {cap} matches a route template"
        );
        assert!(
            kinds(plan).contains(&NodeKind::DoseGate),
            "{name}: gate kept"
        );
    }
    // Three different shapes, not one shape three times.
    assert_ne!(kinds(&rows[0].2), kinds(&rows[1].2));
    assert_ne!(kinds(&rows[0].2), kinds(&rows[2].2));
}

/// Small deterministic generator (SplitMix64 step); no extra dependency.
fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn pick<'a>(state: &mut u64, from: &[&'a str]) -> &'a str {
    from[(next(state) % from.len() as u64) as usize]
}

fn random_question(state: &mut u64) -> String {
    let crops = [
        "wheat",
        "cotton",
        "rice",
        "tomato",
        "gehu",
        "kapas",
        "धान",
        "sugarcane",
    ];
    let pests = [
        "whitefly",
        "aphid",
        "leaf curl",
        "yellow leaves",
        "सफेद मक्खी",
        "tiddi",
        "stem borer",
    ];
    let chems = [
        "imidacloprid",
        "confidor",
        "monocrotophos",
        "chlorpyrifos",
        "इमिडाक्लोप्रिड",
        "unknownchem",
        "",
        "",
    ];
    let asks = [
        "how many ml per litre",
        "kitna ml per acre",
        "when to sow",
        "best seed rate",
        "what disease is it and how to manage",
        "how many days before harvest",
        "which fertiliser",
    ];
    let extras = [
        "2 bigha",
        "15 litre pump",
        "also",
        "?",
        "",
        "100 ml",
        "?? ?",
    ];
    format!(
        "{} {} {} {} {}",
        pick(state, &asks),
        pick(state, &chems),
        pick(state, &crops),
        pick(state, &pests),
        pick(state, &extras)
    )
}

#[test]
fn t2_no_generated_question_at_any_cap_breaks_a_hard_rule() {
    let caps = [0.001, 0.05, 0.2, 0.5, 1.0, 2.0, 4.0, 150.0];
    let mut state = 20_261_207_u64;
    let mut checked = 0_u32;
    for _ in 0..1_500 {
        let q = random_question(&mut state);
        let est = estimate(&q);
        for cap in caps {
            let s = load("config.live.toml", Some(cap));
            let c = compose(&est, &s);
            validate(&est, &c.plan).unwrap_or_else(|e| panic!("{q:?} @ {cap}: {e}"));
            if est.route == Route::HighRisk {
                assert!(kinds(&c.plan).contains(&NodeKind::DoseGate), "{q:?}");
            }
            assert!(!c.decisions.is_empty(), "{q:?}");
            assert_eq!(c, compose(&est, &s), "{q:?} must be deterministic");
            checked += 1;
        }
    }
    assert_eq!(checked, 12_000);
}

fn frozen_questions() -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/splits/test_v5.jsonl");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let v: serde_json::Value = serde_json::from_str(l).unwrap();
            v["question"].as_str().unwrap().to_string()
        })
        .collect()
}

#[test]
fn t3_the_composer_reproduces_the_template_graph_on_all_183_frozen_questions() {
    let qs = frozen_questions();
    assert_eq!(qs.len(), 183);
    // The cap the live server runs at (fallback on), and the config v5 ran
    // with (fallback off, cap 0.50): the graph must be the template in both.
    for (file, cap) in [
        ("config.live.toml", Some(4.0)),
        ("config.v5.velona.toml", None),
    ] {
        let s = load(file, cap);
        let mut different = Vec::new();
        for q in &qs {
            let est = estimate(q);
            if compose(&est, &s).plan.nodes != plan_for(&est, &s).nodes {
                different.push(q.clone());
            }
        }
        assert!(
            different.is_empty(),
            "{file}: {} of 183 graphs differ from the template, first: {:?}",
            different.len(),
            different.first()
        );
    }
}
