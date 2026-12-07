use std::path::PathBuf;

use kisanroute_core::config;

use super::*;

fn load(name: &str) -> kisanroute_core::Settings {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(name);
    config::load(&path, &PathBuf::from("/nonexistent.env"), &|_| None, false).unwrap()
}

#[test]
fn the_live_second_opinion_is_flagged_as_the_same_model_as_t1() {
    let s = load("config.live.toml");
    let ds = s.second_opinion.get("DS").map(|t| t.model.clone()).unwrap();
    assert_eq!(tiers_sharing_model(&s, &ds), vec!["T1".to_string()]);
}

#[test]
fn the_reference_second_opinion_is_independent_of_the_groq_ladder() {
    let s = load("config.toml");
    let ds = s.second_opinion.get("DS").map(|t| t.model.clone()).unwrap();
    assert!(tiers_sharing_model(&s, &ds).is_empty());
}
