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
fn lite_high_risk_plan_is_one_t3_call_then_dose_gate() {
    let mut s = settings();
    s.routing.lite = true;
    let plan = plan_for(&estimate(HIGH_Q), &s);
    assert_eq!(plan.route, Route::HighRisk);
    assert_eq!(
        kinds(&plan),
        vec![
            NodeKind::Retrieve { k: RETRIEVE_K },
            NodeKind::Answer { tier: tier("T3") },
            NodeKind::DoseGate,
            NodeKind::Stop,
        ]
    );
    // One T3 call, no check, so no reserve.
    assert_relative_eq!(
        plan.budget_inr,
        call_estimate_inr(&s, "T3"),
        epsilon = 1e-12
    );
}

#[test]
fn lite_leaves_easy_and_moderate_plans_unchanged() {
    let base = settings();
    let mut lite = settings();
    lite.routing.lite = true;
    for q in [EASY_Q, MODERATE_Q] {
        assert_eq!(
            kinds(&plan_for(&estimate(q), &base)),
            kinds(&plan_for(&estimate(q), &lite))
        );
    }
}

#[test]
fn direct_plans_make_one_call_per_route_and_never_escalate() {
    let mut s = settings();
    s.routing.direct = true;
    assert_eq!(
        kinds(&plan_for(&estimate(EASY_Q), &s)),
        vec![NodeKind::Answer { tier: tier("T1") }, NodeKind::Stop]
    );
    for q in [MODERATE_Q, HIGH_Q] {
        let plan = plan_for(&estimate(q), &s);
        assert_eq!(
            kinds(&plan),
            vec![
                NodeKind::Retrieve { k: RETRIEVE_K },
                NodeKind::Answer { tier: tier("T3") },
                NodeKind::DoseGate,
                NodeKind::Stop,
            ]
        );
        // One call, no check node, so no reserve or recheck.
        assert_relative_eq!(
            plan.budget_inr,
            call_estimate_inr(&s, "T3"),
            epsilon = 1e-12
        );
    }
}

#[test]
fn easy_plan_is_one_t1_call_then_stop() {
    let s = settings();
    let plan = plan_for(&estimate(EASY_Q), &s);
    assert_eq!(plan.route, Route::Easy);
    assert_eq!(
        kinds(&plan),
        vec![NodeKind::Answer { tier: tier("T1") }, NodeKind::Stop]
    );
    // Exactly one T1 call, no check, no escalation reserve.
    let expected = call_estimate_inr(&s, "T1");
    assert_relative_eq!(plan.budget_inr, expected, epsilon = 1e-12);
    assert_relative_eq!(plan.budget_inr, 0.015_238, epsilon = 1e-6);
}

#[test]
fn moderate_plan_retrieves_answers_and_evidence_checks() {
    let s = settings();
    let plan = plan_for(&estimate(MODERATE_Q), &s);
    assert_eq!(
        kinds(&plan),
        vec![
            NodeKind::Retrieve { k: RETRIEVE_K },
            NodeKind::Answer { tier: tier("T1") },
            NodeKind::EvidenceCheck,
            NodeKind::Stop,
        ]
    );
    // 1 call on T1 + reserve T3 + recheck T1
    let expected = 2.0 * call_estimate_inr(&s, "T1") + call_estimate_inr(&s, "T3");
    assert_relative_eq!(plan.budget_inr, expected, epsilon = 1e-12);
    assert_relative_eq!(plan.budget_inr, 0.060_951, epsilon = 1e-6);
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
        graph_decisions: Vec::new(),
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
        "graph LR\n  n0[\"Answer T1\"]\n  n1[\"Stop\"]\n  n0 --> n1\n"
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

fn three_tier_settings() -> Settings {
    let cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.three_tier.toml");
    config::load(&cfg, &PathBuf::from("/nonexistent.env"), &|_| None, false).unwrap()
}

#[test]
fn live_ladder_high_risk_is_answered_by_t3_and_checked_by_t2_under_the_price_rule() {
    // config.live.toml has T1, T2, T3 with `three_tier` off. Under the price
    // rule the strongest tier answers HighRisk and the middle one checks it.
    let cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.live.toml");
    let mut s = config::load(&cfg, &PathBuf::from("/nonexistent.env"), &|_| None, false).unwrap();
    assert!(!s.routing.three_tier);
    s.routing.answer_by_dev_accuracy = false;
    s.routing.answer_tier.clear();
    let p = plan_for(&estimate(HIGH_Q), &s);
    assert!(kinds(&p).contains(&NodeKind::Answer { tier: tier("T3") }));
    assert!(kinds(&p).contains(&NodeKind::Verify { tier: tier("T2") }));
}

#[test]
fn live_ladder_high_risk_answers_on_the_best_measured_tier() {
    // D47: T2 has the best dev accuracy with enough rows (0.86, 90 rows);
    // T3's 0.93 rests on 15 rows and is not ranked. The cheapest other tier
    // (T1) verifies, a different family from T2.
    let cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.live.toml");
    let mut s = config::load(&cfg, &PathBuf::from("/nonexistent.env"), &|_| None, false).unwrap();
    // D47 rule, as it ran before D48 replaced it in the live config.
    s.routing.answer_tier.clear();
    s.routing.answer_by_dev_accuracy = true;
    let ladder = escalation_ladder(&s);
    assert_eq!(ladder, vec!["T1", "T2", "T3"]);
    assert_eq!(best_dev_rung(&s, &ladder), Some(1));
    let p = plan_for(&estimate(HIGH_Q), &s);
    assert!(kinds(&p).contains(&NodeKind::Answer { tier: tier("T2") }));
    assert!(kinds(&p).contains(&NodeKind::Verify { tier: tier("T1") }));
    assert!(kinds(&p).contains(&NodeKind::DoseGate));
}

#[test]
fn a_tier_with_too_few_dev_rows_is_never_ranked() {
    let cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.live.toml");
    let mut s = config::load(&cfg, &PathBuf::from("/nonexistent.env"), &|_| None, false).unwrap();
    s.routing.answer_tier.clear();
    s.routing.answer_by_dev_accuracy = true;
    let ladder = escalation_ladder(&s);
    // Even a perfect score on too few rows does not win.
    if let Some(t3) = s.tiers.get_mut("T3") {
        t3.dev_accuracy = Some(1.0);
        t3.dev_rows = MIN_DEV_ROWS_TO_RANK - 1;
    }
    assert_eq!(best_dev_rung(&s, &ladder), Some(1));
    // No tier qualifies: the price rule applies (T3 answers).
    for t in s.tiers.values_mut() {
        t.dev_rows = 0;
    }
    assert_eq!(best_dev_rung(&s, &ladder), None);
    let p = plan_for(&estimate(HIGH_Q), &s);
    assert!(kinds(&p).contains(&NodeKind::Answer { tier: tier("T3") }));
}

#[test]
fn default_config_keeps_the_two_tier_ladder() {
    // Voice and photo are on in config.toml but key-gated (no key: KCC);
    // they add a node in front of a plan, never change a text plan.
    let s = settings();
    assert!(!s.routing.three_tier);
    assert!(s.media.voice && s.media.image && s.vision.is_some());
    assert!(!s.tiers.contains_key("T2"));
}

#[test]
fn three_tier_ladder_is_t1_t2_t3_by_name() {
    assert_eq!(
        escalation_ladder(&three_tier_settings()),
        vec!["T1", "T2", "T3"]
    );
}

#[test]
fn three_tier_templates_follow_the_spec() {
    let s = three_tier_settings();
    let easy = plan_for(&estimate(EASY_Q), &s);
    assert_eq!(
        kinds(&easy),
        vec![
            NodeKind::Answer { tier: tier("T1") },
            NodeKind::SelfCheck {
                tier: tier("T1"),
                samples: EASY_CHECK_SAMPLES
            },
            NodeKind::Stop
        ]
    );
    let moderate = plan_for(&estimate(MODERATE_Q), &s);
    assert_eq!(
        kinds(&moderate),
        vec![
            NodeKind::Retrieve { k: RETRIEVE_K },
            NodeKind::Answer { tier: tier("T2") },
            NodeKind::SelfCheck {
                tier: tier("T2"),
                samples: SELF_CHECK_SAMPLES
            },
            NodeKind::Stop
        ]
    );
    let high = plan_for(&estimate(HIGH_Q), &s);
    assert_eq!(
        kinds(&high),
        vec![
            NodeKind::Retrieve { k: RETRIEVE_K },
            NodeKind::Answer { tier: tier("T3") },
            NodeKind::Verify {
                tier: tier("GEMINI")
            },
            NodeKind::DoseGate,
            NodeKind::Stop
        ]
    );
    // The Gemini judge is priced from its second_opinion table, not ₹0.
    assert!(call_estimate_inr(&s, "GEMINI") > 0.0);
    assert!(high.budget_inr > call_estimate_inr(&s, "T3"));
}

#[test]
fn flag_off_plans_are_unchanged_by_the_new_tables() {
    // Flag-off contract: the default config.toml plans have no media node
    // and no T2 (the 2-tier ladder that frozen replays were recorded with).
    let base = settings();
    for q in [EASY_Q, MODERATE_Q, HIGH_Q] {
        let p = plan_for(&estimate(q), &base);
        assert!(p.nodes.iter().all(|n| !matches!(
            n.kind,
            NodeKind::Transcribe { .. } | NodeKind::Describe { .. }
        )));
        assert!(
            p.nodes
                .iter()
                .all(|n| n.kind.model_calls().is_none_or(|(t, _)| t != "T2"))
        );
    }
}

#[test]
fn media_node_goes_first_and_everything_waits_on_it() {
    let s = settings();
    let plain = plan_for(&estimate(HIGH_Q), &s);
    let voice = plain
        .clone()
        .with_transcribe("whisper-large-v3-turbo", 0.01);
    assert_eq!(voice.nodes.len(), plain.nodes.len() + 1);
    assert_eq!(
        voice.nodes[0].kind,
        NodeKind::Transcribe {
            model: "whisper-large-v3-turbo".into()
        }
    );
    let first = voice.nodes[0].id;
    assert_eq!(voice.topo_order().unwrap()[0], first);
    assert_eq!(voice.nodes[1].deps, vec![first]);
    assert_relative_eq!(voice.budget_inr, plain.budget_inr + 0.01);
    // The dose gate is still in the graph, after the answer.
    assert!(voice.nodes.iter().any(|n| n.kind == NodeKind::DoseGate));
    let photo = plain.with_describe("vision-model", 0.0);
    assert_eq!(photo.nodes[0].kind.label(), "Describe vision-model");
    assert!(photo.nodes[0].kind.model_calls().is_none());
}

#[test]
fn graph_decisions_explain_every_node_and_do_not_change_the_plan() {
    let cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config.live.toml");
    let s = config::load(&cfg, &PathBuf::from("/nonexistent.env"), &|_| None, false).unwrap();
    let est = estimate(HIGH_Q);
    let plan = plan_for(&est, &s);
    let before = plan.clone();
    let lines = graph_decisions(&est, &plan);
    assert_eq!(lines.len(), plan.nodes.len());
    assert!(lines.iter().all(|l| l.contains("signals:")));
    assert!(
        lines
            .iter()
            .any(|l| l.contains("never print an unverified"))
    );
    assert_eq!(plan, before);
    assert_eq!(lines, graph_decisions(&est, &plan));
}
