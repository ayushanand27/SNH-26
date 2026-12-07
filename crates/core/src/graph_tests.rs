use std::path::PathBuf;

use pretty_assertions::assert_eq;

use super::*;
use crate::config;
use crate::estimator::estimate;
use crate::plan::RETRIEVE_K;

const QUESTIONS: [&str; 6] = [
    "What is the sowing time for wheat in Punjab?",
    "Leaves of my tomato are curling and yellow, what disease is it and how to manage?",
    "How many ml of imidacloprid per litre for cotton whitefly?",
    "kapas me imidacloprid kitna ml per acre dalna hai",
    "कपास में इमिडाक्लोप्रिड कितना डालें",
    "also what is the best seed rate for rice? and when to irrigate?",
];

fn live(cap: f64) -> Settings {
    let cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.live.toml");
    let mut s = config::load(&cfg, &PathBuf::from("/nonexistent.env"), &|_| None, false).unwrap();
    assert!(
        s.routing.graph_fallback,
        "the live config turns the fallback on"
    );
    s.budget.max_inr_per_question = cap;
    // These tests pin the composer on the multi-tier ladder (D47). The live
    // single-answer-tier graphs (D48) have their own tests below.
    s.routing.answer_tier.clear();
    s
}

/// The live config exactly as shipped (D48: one answering tier).
fn pivot(cap: f64) -> Settings {
    let cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.live.toml");
    let mut s = config::load(&cfg, &PathBuf::from("/nonexistent.env"), &|_| None, false).unwrap();
    s.budget.max_inr_per_question = cap;
    s
}

fn kinds(plan: &Plan) -> Vec<NodeKind> {
    plan.nodes.iter().map(|n| n.kind.clone()).collect()
}

#[test]
fn at_the_live_cap_every_graph_is_the_route_template() {
    let s = live(4.0);
    for q in QUESTIONS {
        let est = estimate(q);
        let c = compose(&est, &s);
        assert_eq!(c.plan, plan_for(&est, &s), "{q}");
    }
}

#[test]
fn a_tight_cap_answers_on_the_strongest_tier_that_fits_and_keeps_the_gate() {
    let est = estimate(QUESTIONS[2]);

    let c = compose(&est, &live(0.5));
    assert_eq!(
        kinds(&c.plan),
        vec![
            NodeKind::Retrieve { k: RETRIEVE_K },
            NodeKind::Answer { tier: "T1".into() },
            NodeKind::DoseGate,
            NodeKind::Stop,
        ]
    );
    assert!(
        c.decisions
            .iter()
            .any(|d| d.starts_with("skipped route template"))
    );

    let c = compose(&est, &live(2.0));
    assert!(kinds(&c.plan).contains(&NodeKind::Answer { tier: "T2".into() }));
    assert!(kinds(&c.plan).contains(&NodeKind::DoseGate));
}

#[test]
fn when_nothing_fits_the_cheapest_graph_is_kept_and_the_gate_stays() {
    let est = estimate(QUESTIONS[2]);
    let c = compose(&est, &live(0.01));
    assert!(kinds(&c.plan).contains(&NodeKind::DoseGate));
    assert!(c.decisions.last().unwrap().contains("KCC"));
}

#[test]
fn a_graph_without_the_gate_or_with_a_self_verifier_is_rejected() {
    let s = live(4.0);
    let est = estimate(QUESTIONS[2]);
    let ladder = escalation_ladder(&s);

    let no_gate = assemble(
        est.route,
        &s,
        &ladder,
        vec![NodeKind::Answer { tier: "T1".into() }, NodeKind::Stop],
        0,
    );
    assert!(validate(&est, &no_gate).unwrap_err().contains("dose gate"));

    let self_check = assemble(
        est.route,
        &s,
        &ladder,
        vec![
            NodeKind::Answer { tier: "T2".into() },
            NodeKind::Verify { tier: "T2".into() },
            NodeKind::DoseGate,
            NodeKind::Stop,
        ],
        1,
    );
    assert!(
        validate(&est, &self_check)
            .unwrap_err()
            .contains("verifier")
    );

    let two_stops = assemble(
        est.route,
        &s,
        &ladder,
        vec![NodeKind::Stop, NodeKind::DoseGate, NodeKind::Stop],
        0,
    );
    assert!(validate(&est, &two_stops).is_err());
}

#[test]
fn every_composed_graph_obeys_the_hard_rules_at_every_cap() {
    for cap in [0.01, 0.1, 0.5, 1.0, 2.0, 4.0, 100.0] {
        let s = live(cap);
        for q in QUESTIONS {
            let est = estimate(q);
            let c = compose(&est, &s);
            validate(&est, &c.plan).unwrap_or_else(|e| panic!("{q} @ ₹{cap}: {e}"));
            assert_eq!(c, compose(&est, &s), "deterministic");
        }
    }
}

#[test]
fn the_planning_bounds_match_the_executor() {
    // Kept in the app crate's tests too; this pins the worked example.
    let mut s = live(4.0);
    // The worked example in the module docs is the price-ordered template.
    s.routing.answer_by_dev_accuracy = false;
    let plan = plan_for(&estimate(QUESTIONS[2]), &s);
    let f = floor_inr(&s, &plan);
    assert!((f - 2.198).abs() < 0.01, "{f}");
    // D47 and D48 both answer HighRisk on Gemini (₹0.517) with a DeepSeek
    // verifier (₹0.177).
    let mut d47 = live(4.0);
    d47.routing.answer_by_dev_accuracy = true;
    for settings in [d47, pivot(4.0)] {
        let p = plan_for(&estimate(QUESTIONS[2]), &settings);
        let f = floor_inr(&s, &p);
        assert!((f - 0.694).abs() < 0.01, "{f}");
    }
}

/// D50: `routing.retrieval` switches the Retrieve node; Verify stays on High risk.
#[test]
fn retrieval_switch_removes_the_retrieve_node_and_the_live_config_keeps_it() {
    let mut s = pivot(4.0);
    assert!(s.routing.retrieval, "live config retrieves");
    let has = |s: &_, q| {
        kinds(&decide(&estimate(q), s))
            .iter()
            .any(|k| matches!(k, NodeKind::Retrieve { .. }))
    };
    assert!(!has(&s, QUESTIONS[0]), "Easy never retrieves");
    assert!(has(&s, QUESTIONS[1]) && has(&s, QUESTIONS[2]));
    s.routing.retrieval = false;
    for q in QUESTIONS {
        assert!(!has(&s, q), "{q}");
    }
    assert!(
        kinds(&decide(&estimate(QUESTIONS[2]), &s))
            .iter()
            .any(|k| matches!(k, NodeKind::Verify { .. }))
    );
}

#[test]
fn the_live_graphs_route_checks_not_models_and_gate_every_route() {
    let s = pivot(4.0);
    let g = |q: &str| kinds(&decide(&estimate(q), &s));
    let t2 = || "T2".to_string();
    assert_eq!(
        g(QUESTIONS[0]),
        vec![
            NodeKind::Answer { tier: t2() },
            NodeKind::DoseGate,
            NodeKind::Stop
        ]
    );
    let k = s.routing.retrieve_k;
    assert_eq!(
        g(QUESTIONS[1]),
        vec![
            NodeKind::Retrieve { k },
            NodeKind::Answer { tier: t2() },
            NodeKind::DoseGate,
            NodeKind::Stop
        ]
    );
    assert_eq!(
        g(QUESTIONS[2]),
        vec![
            NodeKind::Retrieve { k },
            NodeKind::Answer { tier: t2() },
            NodeKind::Verify {
                tier: "T1".to_string()
            },
            NodeKind::DoseGate,
            NodeKind::Stop
        ]
    );
    for q in QUESTIONS {
        let est = estimate(q);
        let p = decide(&est, &s);
        validate(&est, &p).unwrap_or_else(|e| panic!("{q}: {e}"));
        assert!(kinds(&p).contains(&NodeKind::DoseGate), "{q}: no gate");
        assert!(
            kinds(&p)
                .iter()
                .all(|k| !matches!(k, NodeKind::Answer { tier } if tier != "T2")),
            "{q}: answered by another tier"
        );
    }
    assert!(infeasible_templates(&s).is_empty());
}

#[test]
fn with_the_fallback_off_the_template_is_always_kept() {
    let mut s = live(0.5);
    s.routing.graph_fallback = false;
    for q in QUESTIONS {
        let est = estimate(q);
        assert_eq!(compose(&est, &s).plan, plan_for(&est, &s), "{q}");
    }
}

#[test]
fn decide_stores_a_reason_for_every_node_and_every_pruned_node() {
    let s = live(4.0);

    let easy = decide(&estimate(QUESTIONS[0]), &s);
    let pruned: Vec<&str> = easy
        .graph_decisions
        .iter()
        .filter(|d| !d.included)
        .map(|d| d.node.as_str())
        .collect();
    assert_eq!(
        pruned,
        vec!["Retrieve", "Verify", "EvidenceCheck", "DoseGate"]
    );

    let high = decide(&estimate(QUESTIONS[2]), &s);
    assert!(high.graph_decisions.iter().all(|d| !d.reason.is_empty()));
    assert!(
        high.graph_decisions
            .iter()
            .any(|d| d.node == "DoseGate" && d.included)
    );
    assert_eq!(high.nodes, plan_for(&estimate(QUESTIONS[2]), &s).nodes);

    let json = serde_json::to_string(&high).unwrap();
    assert!(json.contains("graph_decisions"));
}

fn load_cfg(name: &str) -> Settings {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(name);
    config::load(&p, &PathBuf::from("/nonexistent.env"), &|_| None, false).unwrap()
}

#[test]
fn the_v5_run_1_config_is_flagged_as_unable_to_afford_high_risk() {
    let bad = infeasible_templates(&load_cfg("config.v5.velona.toml"));
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert_eq!(bad[0].route, Route::HighRisk);
    assert!((bad[0].cap_inr - 0.50).abs() < 1e-12);
    assert!(bad[0].floor_inr > 2.0, "{}", bad[0].floor_inr);
    let msg = bad[0].to_string();
    assert!(msg.contains("high_risk") && msg.contains("0.50"), "{msg}");
}

#[test]
fn the_live_config_can_afford_every_template() {
    assert!(infeasible_templates(&load_cfg("config.live.toml")).is_empty());
}
