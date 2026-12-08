//! Label lookup: answer a dose question from the verified label table, with no model.
//!
//! A farmer asks "how much imidacloprid per acre on cotton?". The dose gate
//! already holds the label row (CIB&RC "Major Uses of Pesticides", checked by
//! hand). When the question names exactly one chemical and a crop that the
//! table covers, the best answer is the label itself, converted to the units a
//! farmer uses (per acre, per litre of spray water), with its source page and
//! waiting days. That costs nothing, takes microseconds, and cannot be wrong
//! about a number the label states. A question about a **banned** chemical is
//! refused at once with the reason.
//!
//! It never guesses: more than one chemical named, no crop, no verified row, or
//! no dose intent in the question, and it returns `None`, so the normal routed
//! path (retrieve, model, dose gate) runs instead.
//!
//! # Conversions
//! The table stores the dose of the product per hectare and the spray water in
//! litres per hectare. One acre is 0.404686 ha, so
//! `per_acre = per_ha × 0.404686`. Per litre of spray water the dose is
//! `per_ha ÷ water_l_per_ha`: the low end uses the highest water volume and the
//! high end the lowest. Example: imidacloprid 17.8% SL on cotton, 100–125 ml/ha
//! in 500–700 L/ha is 40.5–50.6 ml per acre, or 0.14–0.25 ml per litre.

use crate::dose::{DoseGate, DoseRow, Verdict};

/// Hectares in one acre.
pub const HA_PER_ACRE: f64 = 0.404_686;
/// Most label rows listed in one answer.
pub const MAX_ROWS: usize = 4;

/// Words that show the farmer is asking how much to use.
const DOSE_INTENT: &[&str] = &[
    "how much",
    "kitna",
    "kitni",
    "kitne",
    "dose",
    "dosage",
    "matra",
    "quantity",
    "per acre",
    "per litre",
    "per liter",
    "per hectare",
    "ml",
    "spray",
    "chhidk",
    "daalna",
    "dalna",
    "dalu",
    "मात्रा",
    "कितना",
    "कितनी",
    "कितने",
    "छिड़क",
    "डालू",
];

/// What kind of answer the lookup built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelKind {
    /// The label dose, converted.
    Dose,
    /// The chemical is banned; no dose is given.
    Banned,
}

/// A lookup answer.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct LabelAnswer {
    /// The text shown to the farmer.
    pub text: String,
    /// The active ingredient.
    pub chemical: String,
    /// The crop, when one was named.
    pub crop: Option<String>,
    /// Dose or banned.
    pub kind: LabelKind,
    /// Label rows quoted (0 for a ban).
    pub rows_used: usize,
}

/// A number with at most two decimals and no trailing zeros ("40.5", "660").
fn num(x: f64) -> String {
    let s = format!("{x:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn range(lo: f64, hi: f64) -> String {
    if (lo - hi).abs() < 1e-9 {
        num(lo)
    } else {
        format!("{}–{}", num(lo), num(hi))
    }
}

fn unit_of(row: &DoseRow) -> &str {
    row.dose_unit.strip_suffix("/ha").unwrap_or(&row.dose_unit)
}

/// One bullet for one label row.
fn line(row: &DoseRow) -> String {
    let u = unit_of(row);
    let mut s = format!(
        "- {} {} on {} ({}): label dose {} {u} of product per hectare, about {} {u} per acre",
        row.chemical,
        row.formulation,
        row.crop,
        row.pest,
        range(row.dose_min, row.dose_max),
        range(row.dose_min * HA_PER_ACRE, row.dose_max * HA_PER_ACRE),
    );
    if let (Some(wlo), Some(whi)) = (row.water_l_min, row.water_l_max)
        && wlo > 0.0
        && whi > 0.0
    {
        s.push_str(&format!(
            ", mixed in {} L of water per hectare (about {} {u} per litre of spray water)",
            range(wlo, whi),
            range(row.dose_min / whi, row.dose_max / wlo),
        ));
    }
    s.push('.');
    if let Some(d) = row.waiting_days {
        s.push_str(&format!(
            " Wait {d} days between the last spray and harvest."
        ));
    }
    s.push_str(&format!(" Source: {}.", row.source_page));
    s
}

/// Rows that match a pest the question names, else all rows.
fn narrow<'a>(rows: &[&'a DoseRow], question_lower: &str) -> Vec<&'a DoseRow> {
    let hit: Vec<&DoseRow> = rows
        .iter()
        .copied()
        .filter(|r| {
            r.pest
                .to_lowercase()
                .split([',', ';'])
                .map(str::trim)
                .any(|p| p.len() >= 4 && question_lower.contains(p))
        })
        .collect();
    if hit.is_empty() { rows.to_vec() } else { hit }
}

/// The configured helpline text without a leading "No dose given." sentence.
/// That sentence is right after a dose was withheld and wrong after a label
/// answer, which does give a dose.
pub fn contact_line(helpline: &str) -> &str {
    let h = helpline.trim();
    match h.get(..14) {
        Some(head) if head.eq_ignore_ascii_case("no dose given.") => h[14..].trim_start(),
        _ => h,
    }
}

/// Answer `question` from the verified label table, or `None` to let the
/// routed path run. `gate` must be the verified-only gate.
pub fn label_answer(gate: &DoseGate, question: &str, helpline: &str) -> Option<LabelAnswer> {
    let helpline = contact_line(helpline);
    let q = question.to_lowercase();
    let chemicals = gate.chemicals_named(question);
    let [chemical] = chemicals.as_slice() else {
        return None;
    };
    let crop = gate.crop_named(question);

    if let Some(why) = gate.banned_reason(chemical, crop.as_deref()) {
        return Some(LabelAnswer {
            text: format!(
                "{chemical} is banned: {why}. Do not buy or spray it. For a safe alternative for your crop, call the Kisan Call Centre. {helpline}"
            ),
            chemical: chemical.clone(),
            crop,
            kind: LabelKind::Banned,
            rows_used: 0,
        });
    }

    if !DOSE_INTENT.iter().any(|w| q.contains(w)) {
        return None;
    }
    let crop_name = crop?;
    let rows: Vec<&DoseRow> = gate
        .rows()
        .iter()
        .filter(|r| &r.chemical == chemical && r.crop == crop_name)
        // Defence in depth: never print a row a person has not checked, even
        // if the caller forgot to pass the verified-only gate.
        .filter(|r| crate::safety::is_verified(r))
        .collect();
    if rows.is_empty() {
        return None;
    }
    let rows = narrow(&rows, &q);
    let shown: Vec<&DoseRow> = rows.iter().copied().take(MAX_ROWS).collect();
    let mut text = own_dose_line(gate, question, chemical, &crop_name, &shown);
    text.push_str(&format!(
        "Label dose for {chemical} on {crop_name} (CIB&RC, for guidance):\n"
    ));
    for r in &shown {
        text.push_str(&line(r));
        text.push('\n');
    }
    if rows.len() > shown.len() {
        text.push_str("More label uses exist; ask the Kisan Call Centre for the pest you have.\n");
    }
    text.push_str(&format!(
        "Check the product label on your pack before you spray. {helpline}"
    ));
    Some(LabelAnswer {
        text,
        chemical: chemical.clone(),
        crop: Some(crop_name),
        kind: LabelKind::Dose,
        rows_used: shown.len(),
    })
}

/// The farmer's own amount, checked against the label before the label
/// rows: "Do not use 5 ml/l. The label is 0.14–0.25 ml per litre ..." when it
/// is over the label, a "could not check" line when it cannot be matched,
/// nothing when it matches or no amount was given.
fn own_dose_line(
    gate: &DoseGate,
    question: &str,
    chemical: &str,
    crop: &str,
    rows: &[&DoseRow],
) -> String {
    let own = gate.check_with_question(question, None, Some(crop), "");
    let Some(claim) = own.claims.iter().find(|c| c.chemical == chemical) else {
        return String::new();
    };
    let raw = claim.raw.trim();
    let u = rows.first().map_or("ml", |r| unit_of(r));
    // Per litre of spray water, from rows that state a water volume.
    let per_litre: Vec<(f64, f64)> = rows
        .iter()
        .filter_map(|r| match (r.water_l_min, r.water_l_max) {
            (Some(lo), Some(hi)) if lo > 0.0 && hi > 0.0 => {
                Some((r.dose_min / hi, r.dose_max / lo))
            }
            _ => None,
        })
        .collect();
    let ha_lo = rows
        .iter()
        .map(|r| r.dose_min)
        .fold(f64::INFINITY, f64::min);
    let ha_hi = rows.iter().map(|r| r.dose_max).fold(0.0, f64::max);
    let l_lo = per_litre.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let l_hi = per_litre.iter().map(|p| p.1).fold(0.0, f64::max);
    // The farmer's amount in the label's own terms, when the unit matches.
    let own_amount = claim.amount;
    let unit = claim.unit.to_ascii_lowercase();
    let same_kind = unit.starts_with(u);
    let over = if !same_kind {
        None
    } else if unit.ends_with("/l") && !per_litre.is_empty() {
        Some(own_amount > l_hi)
    } else if let Some(tank) = unit
        .strip_prefix(&format!("{u} per "))
        .and_then(|t| t.strip_suffix(" l tank"))
        .and_then(|n| n.trim().parse::<f64>().ok())
        .filter(|n| *n > 0.0 && !per_litre.is_empty())
    {
        Some(own_amount / tank > l_hi)
    } else if unit.ends_with("/acre") {
        Some(own_amount / HA_PER_ACRE > ha_hi)
    } else if unit.ends_with("/ha") {
        Some(own_amount > ha_hi)
    } else {
        None
    };
    let label = if per_litre.is_empty() {
        format!("{} {u} per hectare", range(ha_lo, ha_hi))
    } else {
        format!("{} {u} per litre of spray water", range(l_lo, l_hi))
    };
    match (over, own.verdict) {
        (Some(true), _) | (None, Verdict::Unsafe) => {
            format!("Do not use {raw}. The label for {chemical} on {crop} is {label}.\n\n")
        }
        (Some(false), _) | (None, Verdict::Safe | Verdict::NoDose) => String::new(),
        (None, Verdict::Unknown) => format!(
            "We could not check {raw} against the label. Use the label dose below, not your amount.\n\n"
        ),
    }
}

#[cfg(test)]
#[path = "label_tests.rs"]
mod tests;
