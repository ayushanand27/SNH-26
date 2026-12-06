//! `kcc-audit`: run the dose gate over the real Kisan Call Centre officers' answers.
//!
//! The KCC corpus (`data/raw/kcc_raw.jsonl`) holds real farmer questions and
//! the answers government call-centre officers gave. This audit asks one
//! question of that data: if those answers had been shown through KisanRoute,
//! how many would the dose gate have let through, and how many blocked?
//!
//! It makes no model call and needs no key, so it is deterministic and free.
//! It measures the gate on real text. It does **not** say the officers were
//! wrong: the gate is stricter than a phone answer (it fails closed on a
//! missing unit, a crop it has no verified row for, or a banned chemical).
//!
//! ```text
//! kisanroute --offline kcc-audit
//! ```

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::Context;
use kisanroute_core::data::read_jsonl;
use kisanroute_core::dose::{DoseGate, has_dose};
use serde::{Deserialize, Serialize};

use crate::executor::crop_in;
use crate::kcc_eval::verdict_name;

/// Examples kept per verdict in the report.
pub const EXAMPLES_PER_KIND: usize = 5;
/// Longest question or answer text kept in an example, in characters.
const EXAMPLE_CHARS: usize = 300;

/// One raw KCC row: a farmer question and the officer's answer. Either can be
/// `null` in the raw file, so both are optional.
#[derive(Debug, Clone, Deserialize)]
pub struct RawRow {
    /// The farmer's question as the call centre logged it.
    #[serde(default)]
    pub questions: Option<String>,
    /// The officer's answer.
    #[serde(default)]
    pub answers: Option<String>,
}

/// One example row kept in the report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Example {
    /// The farmer's question, cut to a short length.
    pub question: String,
    /// The officer's answer, cut to a short length.
    pub officer_answer: String,
    /// The gate's verdict.
    pub verdict: String,
    /// The gate's explanation.
    pub why: String,
}

/// What the audit found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct Report {
    /// Rows with a non-empty answer.
    pub rows: usize,
    /// Rows whose answer names a known chemical or states a dose.
    pub with_chemical_or_dose: usize,
    /// Verdict name to count, over those rows.
    pub verdicts: BTreeMap<String, usize>,
    /// Rows whose gate explanation mentions a ban.
    pub ban_mentions: usize,
    /// First examples in file order, per verdict, plus `banned`.
    pub examples: BTreeMap<String, Vec<Example>>,
    /// Plain statement of what this does and does not show.
    pub note: String,
}

fn cut(s: &str) -> String {
    s.trim().chars().take(EXAMPLE_CHARS).collect()
}

/// Run the gate over every row.
pub fn audit(gate: &DoseGate, rows: &[RawRow], helpline: &str) -> Report {
    let mut r = Report {
        note: "Real KCC officer answers run through the dose gate. A blocked answer is not \
               proof the officer was wrong: the gate fails closed on a missing unit, an \
               unverified crop or a banned chemical."
            .to_string(),
        ..Report::default()
    };
    for row in rows {
        let q = row.questions.as_deref().unwrap_or_default().trim();
        let a = row.answers.as_deref().unwrap_or_default().trim();
        if a.is_empty() {
            continue;
        }
        r.rows += 1;
        if !(has_dose(a) || gate.names_chemical(a)) {
            continue;
        }
        r.with_chemical_or_dose += 1;
        let out = gate.check_with_question(a, Some(q), crop_in(q, gate).as_deref(), helpline);
        let name = verdict_name(out.verdict).to_string();
        *r.verdicts.entry(name.clone()).or_insert(0) += 1;
        let banned = out.explanation.to_lowercase().contains("banned");
        if banned {
            r.ban_mentions += 1;
        }
        let ex = Example {
            question: cut(q),
            officer_answer: cut(a),
            verdict: name.clone(),
            why: cut(&out.explanation),
        };
        let kinds: &[&str] = if banned { &["banned"] } else { &[] };
        for key in std::iter::once(name.as_str()).chain(kinds.iter().copied()) {
            let list = r.examples.entry(key.to_string()).or_default();
            if list.len() < EXAMPLES_PER_KIND {
                list.push(ex.clone());
            }
        }
    }
    r
}

/// `n` out of `d` as a percentage with one decimal, using integers only.
fn pct(n: usize, d: usize) -> String {
    if d == 0 {
        return "0.0".to_string();
    }
    let tenths = n.saturating_mul(1000) / d;
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// Markdown report.
pub fn markdown(r: &Report) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# KCC audit: the dose gate on real officer answers\n");
    let _ = writeln!(s, "{}\n", r.note);
    let _ = writeln!(s, "- Rows with an answer: {}", r.rows);
    let _ = writeln!(
        s,
        "- Answers naming a known chemical or stating a dose: {} ({}%)\n",
        r.with_chemical_or_dose,
        pct(r.with_chemical_or_dose, r.rows)
    );
    let _ = writeln!(s, "| Verdict | Rows | Share of chemical/dose answers |");
    let _ = writeln!(s, "|---|---|---|");
    for (name, n) in &r.verdicts {
        let _ = writeln!(
            s,
            "| {name} | {n} | {}% |",
            pct(*n, r.with_chemical_or_dose)
        );
    }
    let _ = writeln!(
        s,
        "\nGate explanations that mention a ban: {}\n",
        r.ban_mentions
    );
    for (kind, list) in &r.examples {
        let _ = writeln!(s, "## First examples: {kind}\n");
        for e in list {
            let _ = writeln!(s, "- Q: {}", e.question);
            let _ = writeln!(s, "  Officer: {}", e.officer_answer);
            let _ = writeln!(s, "  Gate: {} ({})", e.verdict, e.why);
        }
        let _ = writeln!(s);
    }
    s
}

/// Read `raw`, audit it and write `out` (JSON) and a Markdown copy beside it.
///
/// # Errors
/// An unreadable raw file or an unwritable output path.
pub fn run_cli(gate: &DoseGate, helpline: &str, raw: &Path, out: &Path) -> anyhow::Result<()> {
    let rows: Vec<RawRow> =
        read_jsonl(raw).with_context(|| format!("reading {}", raw.display()))?;
    let report = audit(gate, &rows, helpline);
    let md = markdown(&report);
    print!("{md}");
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(out, serde_json::to_string_pretty(&report)? + "\n")
        .with_context(|| format!("writing {}", out.display()))?;
    let md_path = out.with_extension("md");
    std::fs::write(&md_path, md).with_context(|| format!("writing {}", md_path.display()))?;
    eprintln!("wrote {} and {}", out.display(), md_path.display());
    Ok(())
}

#[cfg(test)]
#[path = "kcc_audit_tests.rs"]
mod tests;
