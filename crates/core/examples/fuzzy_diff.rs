//! Re-route stored questions with `fuzzy_devanagari` off and on, offline.
//!
//! `cargo run -q -p kisanroute-core --example fuzzy_diff` prints, as JSON,
//! the 12 stored voice transcripts and every `dev_sweep` row whose route
//! changes. It makes no model call.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use kisanroute_core::estimator::{Cutoffs, estimate_with};
use serde_json::{Value, json};
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let off = Cutoffs::default();
    let on = Cutoffs {
        fuzzy_devanagari: true,
        latin_dose_cues: false,
        ..off
    };
    let mut voice = Vec::new();
    for n in 1..=12 {
        let p = root.join(format!("results/media_eval/voice_{n}.json"));
        let v: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        let q = v["question"].as_str().unwrap();
        let (a, b) = (estimate_with(q, off), estimate_with(q, on));
        voice.push(
            json!({"note": n, "transcript": q, "stored_route": v["estimate"]["route"],
            "off": a.route.as_str(), "on": b.route.as_str(),
            "off_score": a.score, "on_score": b.score,
            "on_reasons": b.reasons}),
        );
    }
    let mut changed = Vec::new();
    let mut rows = 0;
    let text = std::fs::read_to_string(root.join("data/splits/dev_sweep.jsonl")).unwrap();
    for line in text.lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let q = v["question"].as_str().unwrap();
        let (a, b) = (estimate_with(q, off), estimate_with(q, on));
        rows += 1;
        if a.route != b.route || (a.score - b.score).abs() > 1e-9 {
            changed.push(
                json!({"id": v["id"], "question": q, "off": a.route.as_str(),
                "on": b.route.as_str(), "off_score": a.score, "on_score": b.score}),
            );
        }
    }
    let n_route = changed.iter().filter(|c| c["off"] != c["on"]).count();
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({"voice": voice, "dev_sweep_rows": rows,
            "dev_sweep_route_changes": n_route, "dev_sweep_changed": changed}))
        .unwrap()
    );
}
