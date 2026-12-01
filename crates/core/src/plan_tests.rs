use std::path::PathBuf;

use approx::assert_relative_eq;
use pretty_assertions::assert_eq;

use super::*;
use crate::config;
use crate::estimator::estimate;

fn settings() -> Settings {
    let cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.toml");
    config::load(&cfg, &PathBuf::from("/nonexistent.env"), &|_| None, false).unwrap()
}

const EASY_Q: &str = "What is the sowing time for wheat in Punjab?";
const MODERATE_Q: &str =
    "Leaves of my tomato are curling and yellow, what disease is it and how to manage?";
const HIGH_Q: &str = "How many ml of imidacloprid per litre for cotton whitefly?";

fn kinds(plan: &Plan) -> Vec<NodeKind> {
    plan.nodes.iter().map(|n| n.kind.clone()).collect()
}

fn tier(name: &str) -> String {
    name.to_string()
}

#[test]
fn ladder_is_cheapest_first_t1_t3() {
    assert_eq!(escalation_ladder(&settings()), vec!["T1", "T3"]);
}

#[test]
fn ladder_breaks_price_ties_by_name() {
    let mut s = settings();
    for t in s.tiers.values_mut() {
        t.price_in_per_1m_usd = 1.0;
        t.price_out_per_1m_usd = 1.0;
    }
    assert_eq!(escalation_ladder(&s), vec!["T1", "T3"]);
}

#[test]
fn call_estimate_worked_examples() {
    let s = settings();
    // (600 × 0.075 + 400 × 0.30) / 1e6 = 0.000165 USD
    assert_relative_eq!(
        call_estimate_inr(&s, "T1"),
        0.000_165 * s.usd_to_inr,
        epsilon = 1e-12
    );
    // (600 × 0.15 + 400 × 0.60) / 1e6 = 0.000330 USD
    assert_relative_eq!(
        call_estimate_inr(&s, "T3"),
        0.000_330 * s.usd_to_inr,
        epsilon = 1e-12
    );
    // T2 was dropped from config.toml, so it has no price.
    assert_relative_eq!(call_estimate_inr(&s, "T2"), 0.0);
    assert_relative_eq!(call_estimate_inr(&s, "T9"), 0.0);
}

#[test]
fn easy_plan_is_answer_one_vote_then_stop() {
    let s = settings();
    let plan = plan_for(&estimate(EASY_Q), &s);
    assert_eq!(plan.route, Route::Easy);
    assert_eq!(
        kinds(&plan),
        vec![
            NodeKind::Answer { tier: tier("T1") },
            NodeKind::SelfCheck {
                tier: tier("T1"),
                samples: EASY_CHECK_SAMPLES
            },
            NodeKind::Stop
        ]
    );
    // Answer T1 + 1 vote T1 + reserve T3 + recheck T1
    let expected = 3.0 * call_estimate_inr(&s, "T1") + call_estimate_inr(&s, "T3");
    assert_relative_eq!(plan.budget_inr, expected, epsilon = 1e-12);
    assert_relative_eq!(plan.budget_inr, 0.076_189, epsilon = 1e-6);
}

#[test]
fn moderate_plan_retrieves_answers_and_self_checks() {
    let s = settings();
    let plan = plan_for(&estimate(MODERATE_Q), &s);
    assert_eq!(
        kinds(&plan),
        vec![
            NodeKind::Retrieve { k: RETRIEVE_K },
            NodeKind::Answer { tier: tier("T1") },
            NodeKind::SelfCheck {
                tier: tier("T1"),
                samples: SELF_CHECK_SAMPLES
            },
            NodeKind::Stop,
        ]
    );
    // 2 calls on T1 + reserve T3 + recheck T1
    let expected = 3.0 * call_estimate_inr(&s, "T1") + call_estimate_inr(&s, "T3");
    assert_relative_eq!(plan.budget_inr, expected, epsilon = 1e-12);
    assert_relative_eq!(plan.budget_inr, 0.076_189, epsilon = 1e-6);
}

#[test]
fn high_risk_plan_verifies_with_a_second_model_and_gates_the_dose() {
    let s = settings();
    let plan = plan_for(&estimate(HIGH_Q), &s);
    assert_eq!(
        kinds(&plan),
        vec![
            NodeKind::Retrieve { k: RETRIEVE_K },
            NodeKind::Answer { tier: tier("T3") },
            NodeKind::Verify { tier: tier("T1") },
            NodeKind::DoseGate,
            NodeKind::Stop,
        ]
    );
    // Answer T3 + Verify T1 + one retry on T3 (no tier above T3) + recheck T1
    let expected = 2.0 * call_estimate_inr(&s, "T3") + 2.0 * call_estimate_inr(&s, "T1");
    assert_relative_eq!(plan.budget_inr, expected, epsilon = 1e-12);
    assert_relative_eq!(plan.budget_inr, 0.091_427, epsilon = 1e-6);
}

#[test]
fn easy_is_the_cheapest_budget() {
    let s = settings();
    let e = plan_for(&estimate(EASY_Q), &s).budget_inr;
    let m = plan_for(&estimate(MODERATE_Q), &s).budget_inr;
    let h = plan_for(&estimate(HIGH_Q), &s).budget_inr;
    assert!(e <= m && e < h);
}

#[test]
fn every_template_is_a_chain_in_topo_order() {
    let s = settings();
    for q in [EASY_Q, MODERATE_Q, HIGH_Q] {
        let plan = plan_for(&estimate(q), &s);
        let ids: Vec<usize> = (0..plan.nodes.len()).collect();
        assert_eq!(plan.topo_order().unwrap(), ids);
        assert_eq!(plan.nodes.last().map(|n| &n.kind), Some(&NodeKind::Stop));
    }
}

#[test]
fn single_tier_config_reuses_that_tier_and_reserves_one_retry() {
    let mut s = settings();
    s.tiers.retain(|name, _| name == "T1");
    let plan = plan_for(&estimate(HIGH_Q), &s);
    assert_eq!(plan.nodes[1].kind, NodeKind::Answer { tier: tier("T1") });
    assert_eq!(plan.nodes[2].kind, NodeKind::Verify { tier: tier("T1") });
    assert_relative_eq!(
        plan.budget_inr,
        4.0 * call_estimate_inr(&s, "T1"),
        epsilon = 1e-12
    );
}

fn node(id: usize, deps: &[usize]) -> Node {
    Node {
        id,
        kind: NodeKind::Stop,
        deps: deps.to_vec(),
    }
}

fn plan_of(nodes: Vec<Node>) -> Plan {
    Plan {
        route: Route::Easy,
        nodes,
        budget_inr: 0.0,
    }
}

#[test]
fn topo_order_diamond_worked_example() {
    let p = plan_of(vec![
        node(3, &[1, 2]),
        node(2, &[0]),
        node(1, &[0]),
        node(0, &[]),
    ]);
    assert_eq!(p.topo_order().unwrap(), vec![0, 1, 2, 3]);
}

#[test]
fn topo_order_finds_a_cycle() {
    let p = plan_of(vec![node(0, &[]), node(1, &[0, 2]), node(2, &[1])]);
    assert_eq!(p.topo_order(), Err(PlanError::Cycle(vec![1, 2])));
}

#[test]
fn topo_order_finds_a_self_loop() {
    let p = plan_of(vec![node(0, &[0])]);
    assert_eq!(p.topo_order(), Err(PlanError::Cycle(vec![0])));
}

#[test]
fn topo_order_rejects_an_unknown_dependency() {
    let p = plan_of(vec![node(0, &[]), node(1, &[7])]);
    assert_eq!(
        p.topo_order(),
        Err(PlanError::UnknownDep { node: 1, dep: 7 })
    );
}

#[test]
fn topo_order_rejects_duplicate_ids() {
    let p = plan_of(vec![node(0, &[]), node(0, &[])]);
    assert_eq!(p.topo_order(), Err(PlanError::DuplicateId(0)));
}

#[test]
fn topo_order_of_an_empty_plan_is_empty() {
    assert_eq!(
        plan_of(Vec::new()).topo_order().unwrap(),
        Vec::<usize>::new()
    );
}

#[test]
fn mermaid_lists_nodes_then_edges() {
    let plan = plan_for(&estimate(EASY_Q), &settings());
    assert_eq!(
        plan.mermaid(),
        "graph LR\n  n0[\"Answer T1\"]\n  n1[\"SelfCheck T1 ×1\"]\n  n2[\"Stop\"]\n  n0 --> n1\n  n1 --> n2\n"
    );
}

#[test]
fn mermaid_high_risk_has_four_edges() {
    let m = plan_for(&estimate(HIGH_Q), &settings()).mermaid();
    assert_eq!(m.matches("-->").count(), 4);
    assert!(m.contains("n2[\"Verify T1\"]"));
    assert!(m.contains("n3[\"DoseGate\"]"));
}

#[test]
fn labels_are_readable() {
    let k = NodeKind::SelfCheck {
        tier: tier("T1"),
        samples: 3,
    };
    assert_eq!(k.label(), "SelfCheck T1 ×3");
    assert_eq!(NodeKind::Retrieve { k: 5 }.label(), "Retrieve k=5");
}

#[test]
fn node_kind_serialises_with_a_type_tag() {
    let json = serde_json::to_string(&NodeKind::Verify { tier: tier("T2") }).unwrap();
    assert_eq!(json, r#"{"type":"verify","tier":"T2"}"#);
    let json = serde_json::to_string(&NodeKind::DoseGate).unwrap();
    assert_eq!(json, r#"{"type":"dose_gate"}"#);
}

#[test]
fn verifier_is_third_rung_else_cheapest() {
    let three: Vec<String> = vec!["A".into(), "B".into(), "C".into()];
    assert_eq!(verifier_tier(&three), "C");
    assert_eq!(verifier_tier(&three[..2]), "A");
    assert_eq!(verifier_tier(&[]), "");
}
