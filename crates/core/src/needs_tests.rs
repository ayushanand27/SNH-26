use pretty_assertions::assert_eq;

use super::*;
use crate::estimator::Route;
use crate::plan::{Node, NodeKind, Plan};

fn node(id: usize, kind: NodeKind) -> Node {
    Node {
        id,
        kind,
        deps: Vec::new(),
    }
}

fn high_risk_plan() -> Plan {
    Plan {
        route: Route::HighRisk,
        nodes: vec![
            node(0, NodeKind::Retrieve { k: 5 }),
            node(1, NodeKind::Answer { tier: "T3".into() }),
            node(2, NodeKind::Verify { tier: "T1".into() }),
            node(3, NodeKind::DoseGate),
            node(4, NodeKind::Stop),
        ],
        budget_inr: 0.01,
        graph_decisions: Vec::new(),
    }
}

#[test]
fn text_needs_come_from_the_plan() {
    let n = Needs::for_plan(InputKind::Text, &high_risk_plan(), 0.5);
    assert_eq!(
        n,
        Needs {
            vision: false,
            audio: false,
            retrieval: true,
            tool: true,
            verify: true,
            budget_inr: 0.5,
            max_steps: 5,
        }
    );
    assert_eq!(n.unsupported(), None);
}

#[test]
fn easy_plan_needs_no_retrieval_tool_or_verifier() {
    let p = Plan {
        route: Route::Easy,
        nodes: vec![
            node(0, NodeKind::Answer { tier: "T1".into() }),
            node(1, NodeKind::Stop),
        ],
        budget_inr: 0.001,
        graph_decisions: Vec::new(),
    };
    let n = Needs::for_plan(InputKind::Text, &p, 0.5);
    assert!(!n.retrieval && !n.tool && !n.verify);
    assert_eq!(n.max_steps, 2);
}

#[test]
fn image_and_voice_are_unsupported_with_a_reason() {
    let img = Needs::for_plan(InputKind::Image, &high_risk_plan(), 0.5);
    assert!(img.vision && !img.audio);
    assert!(img.unsupported().is_some_and(|r| r.contains("vision")));
    let voice = Needs::for_plan(InputKind::Voice, &high_risk_plan(), 0.5);
    assert!(voice.audio && !voice.vision);
    assert!(voice.unsupported().is_some_and(|r| r.contains("speech")));
}

#[test]
fn input_kind_parses_and_defaults_to_text() {
    assert_eq!("image".parse::<InputKind>(), Ok(InputKind::Image));
    assert_eq!("VOICE".parse::<InputKind>(), Ok(InputKind::Voice));
    assert!("video".parse::<InputKind>().is_err());
    assert_eq!(InputKind::default(), InputKind::Text);
    let k: InputKind = serde_json::from_str("\"voice\"").unwrap();
    assert_eq!(k, InputKind::Voice);
}
