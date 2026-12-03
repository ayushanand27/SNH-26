//! The frozen route-stratified evaluation splits (`test_v1`, `dev_v1`).
//!
//! Candidates come from two sources already downloaded by `scripts/`:
//! BhashaBench-Krishi MCQs (`bbk`, gold = the correct letter) and Kisan Call
//! Centre Q&A (`kcc`, gold = the call-centre answer). Each candidate is
//! labelled with the route the estimator gives its question text.
//!
//! # How rows are picked
//! Each split's size is shared across the three routes as evenly as possible
//! (earlier routes take the remainder: 200 → 67 / 67 / 66, 100 → 34 / 33 / 33),
//! and each route's share across the two sources the same way (67 → 34 bbk
//! + 33 kcc). Inside one (route, source) cell, rows are sorted by
//!
//! ```text
//! key(row) = hex(sha256("{seed}|{route}|{source}|{id}"))   (ties: by id)
//! ```
//!
//! The first rows of that order go to test, the next ones to dev, so the two
//! splits can never share a row, and changing the dev size never moves a
//! test row. A cell with too few rows is an error, never a smaller split.
//! Two candidates with the same id, or the same question text, are an error
//! or dropped (first copy wins) so one question cannot land in both splits.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::data::{DataError, KccRow, LETTERS, Mcq};
use crate::estimator::{Route, estimate};

/// Questions in the frozen test split `test_v1`.
pub const TEST_V1_SIZE: usize = 200;
/// Questions in the dev split `dev_v1`, disjoint from test.
pub const DEV_V1_SIZE: usize = 100;

/// Routes in split order. A remainder goes to the earlier routes.
pub const ROUTES: [Route; 3] = [Route::Easy, Route::Moderate, Route::HighRisk];
/// Sources in split order. A remainder goes to the earlier source.
pub const SOURCES: [&str; 2] = ["bbk", "kcc"];

/// One evaluation question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplitRow {
    /// `bbk-{dataset id}` or `kcc-{raw row index}`.
    pub id: String,
    /// The question as the router sees it.
    pub question: String,
    /// The route the estimator gives `question`.
    pub route: Route,
    /// MCQ: the correct letter `A`–`D`. KCC: the call-centre answer.
    pub gold: String,
    /// `bbk` or `kcc`.
    pub source: String,
    /// MCQ options in A–D order; empty (and left out of the JSON) for KCC.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

/// The two frozen splits.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteSplit {
    /// 200 questions, scored once.
    pub test: Vec<SplitRow>,
    /// 100 questions for tuning.
    pub dev: Vec<SplitRow>,
}

/// An MCQ as a split candidate, routed on its question text (as `run-tiers` does).
pub fn from_mcq(q: &Mcq) -> SplitRow {
    SplitRow {
        id: format!("bbk-{}", q.id),
        question: q.question.clone(),
        route: estimate(&q.question).route,
        gold: LETTERS
            .iter()
            .find(|l| **l == q.answer)
            .map(char::to_string)
            .unwrap_or_default(),
        source: SOURCES[0].to_string(),
        options: q.options.clone(),
    }
}

/// A cleaned KCC row as a split candidate. Its id (`kcc-{i}`) is kept.
pub fn from_kcc(r: &KccRow) -> SplitRow {
    SplitRow {
        id: r.id.clone(),
        question: r.question.clone(),
        route: estimate(&r.question).route,
        gold: r.answer.clone(),
        source: SOURCES[1].to_string(),
        options: Vec::new(),
    }
}

/// Share `total` across `parts` as evenly as possible, earlier parts first.
///
/// # Examples
/// ```
/// use kisanroute_core::route_split::share;
/// assert_eq!(share(200, 3), vec![67, 67, 66]);
/// assert_eq!(share(67, 2), vec![34, 33]);
/// ```
pub fn share(total: usize, parts: usize) -> Vec<usize> {
    if parts == 0 {
        return Vec::new();
    }
    let (base, extra) = (total / parts, total % parts);
    (0..parts).map(|i| base + usize::from(i < extra)).collect()
}

/// The sort key inside one cell: `hex(sha256("{seed}|{route}|{source}|{id}"))`.
pub fn row_key(seed: u64, route: Route, source: &str, id: &str) -> String {
    hex::encode(Sha256::digest(
        format!("{seed}|{}|{source}|{id}", route.as_str()).as_bytes(),
    ))
}

/// Build the test and dev splits. See the module docs for the rule.
///
/// Candidates whose question text repeats an earlier one are dropped.
///
/// # Errors
/// - [`DataError::DuplicateId`] if two candidates share an id.
/// - [`DataError::TooFewRows`] (level = `"{route}/{source}"`) if a cell has
///   fewer rows than its test + dev share.
pub fn route_split(
    candidates: &[SplitRow],
    test_total: usize,
    dev_total: usize,
    seed: u64,
) -> Result<RouteSplit, DataError> {
    let mut ids = HashSet::new();
    let mut texts = HashSet::new();
    let mut cells: BTreeMap<(&str, &str), Vec<&SplitRow>> = BTreeMap::new();
    for r in candidates {
        if !ids.insert(r.id.as_str()) {
            return Err(DataError::DuplicateId(r.id.clone()));
        }
        let text = r
            .question
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        if !texts.insert(text) {
            continue;
        }
        cells
            .entry((r.route.as_str(), r.source.as_str()))
            .or_default()
            .push(r);
    }
    let mut out = RouteSplit {
        test: Vec::new(),
        dev: Vec::new(),
    };
    let test_routes = share(test_total, ROUTES.len());
    let dev_routes = share(dev_total, ROUTES.len());
    for (ri, route) in ROUTES.iter().enumerate() {
        let t_src = share(test_routes.get(ri).copied().unwrap_or(0), SOURCES.len());
        let d_src = share(dev_routes.get(ri).copied().unwrap_or(0), SOURCES.len());
        for (si, source) in SOURCES.iter().enumerate() {
            let (t, d) = (
                t_src.get(si).copied().unwrap_or(0),
                d_src.get(si).copied().unwrap_or(0),
            );
            let pool = cells.remove(&(route.as_str(), *source)).unwrap_or_default();
            if pool.len() < t + d {
                return Err(DataError::TooFewRows {
                    level: format!("{}/{source}", route.as_str()),
                    have: pool.len(),
                    need: t + d,
                });
            }
            let mut keyed: Vec<(String, &SplitRow)> = pool
                .into_iter()
                .map(|r| (row_key(seed, *route, source, &r.id), r))
                .collect();
            keyed.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
            let mut ordered = keyed.into_iter().map(|(_, r)| r.clone());
            out.test.extend(ordered.by_ref().take(t));
            out.dev.extend(ordered.take(d));
        }
    }
    Ok(out)
}

/// Normalised question text used to spot repeats: words joined by one space, lower case.
pub fn text_key(question: &str) -> String {
    question
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// A fresh split pair (`test_v2` / `dev_v2`) from one source only, with every
/// row of earlier splits left out.
///
/// Why: `test_v1` has been scored, so it can no longer judge a change made
/// after looking at it, and `dev_v1` (51 graded MCQs) was too small to pick a
/// policy. This builds new, larger, disjoint splits:
///
/// - candidates whose id or question text ([`text_key`]) is in `exclude_ids`
///   / `exclude_texts` are dropped, and so are repeats of the same text;
/// - only rows of `source` are kept (`bbk` for gradable MCQs);
/// - per route, rows are ordered by [`row_key`] and the first `test_per_route`
///   go to test, the next `dev_per_route` to dev.
///
/// A route with fewer than `test_per_route + dev_per_route` rows is shared in
/// the same proportion, test first (`test = round(have × t / (t + d))`), and
/// a note saying so is returned, so a thin route shrinks visibly instead of
/// failing a long run.
///
/// Worked example: high_risk has 90 rows, t = 60, d = 80 → test = round(90 ×
/// 60 / 140) = 39, dev = 51, note `high_risk: 90 rows < 140, test 39, dev 51`.
pub fn route_split_fresh(
    candidates: &[SplitRow],
    exclude_ids: &HashSet<String>,
    exclude_texts: &HashSet<String>,
    source: &str,
    test_per_route: usize,
    dev_per_route: usize,
    seed: u64,
) -> (RouteSplit, Vec<String>) {
    let mut texts: HashSet<String> = HashSet::new();
    let mut ids: HashSet<&str> = HashSet::new();
    let mut by_route: BTreeMap<&str, Vec<&SplitRow>> = BTreeMap::new();
    for r in candidates.iter().filter(|r| r.source == source) {
        let text = text_key(&r.question);
        if exclude_ids.contains(&r.id) || exclude_texts.contains(&text) || !ids.insert(&r.id) {
            continue;
        }
        if texts.insert(text) {
            by_route.entry(r.route.as_str()).or_default().push(r);
        }
    }
    let mut out = RouteSplit {
        test: Vec::new(),
        dev: Vec::new(),
    };
    let mut notes = Vec::new();
    for route in ROUTES {
        let pool = by_route.remove(route.as_str()).unwrap_or_default();
        let need = test_per_route + dev_per_route;
        let (t, d) = if pool.len() >= need {
            (test_per_route, dev_per_route)
        } else {
            let t = (pool.len() * test_per_route + need / 2)
                .checked_div(need)
                .unwrap_or(0);
            let d = pool.len() - t;
            notes.push(format!(
                "{}: {} rows < {need}, test {t}, dev {d}",
                route.as_str(),
                pool.len()
            ));
            (t, d)
        };
        let mut keyed: Vec<(String, &SplitRow)> = pool
            .into_iter()
            .map(|r| (row_key(seed, route, source, &r.id), r))
            .collect();
        keyed.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
        let mut ordered = keyed.into_iter().map(|(_, r)| r.clone());
        out.test.extend(ordered.by_ref().take(t));
        out.dev.extend(ordered.take(d));
    }
    (out, notes)
}

/// One line per route and source, e.g. `easy 67 (bbk 34, kcc 33)`, then the total.
pub fn route_counts(rows: &[SplitRow]) -> String {
    let mut lines = Vec::new();
    for route in ROUTES {
        let n = |src: Option<&str>| {
            rows.iter()
                .filter(|r| r.route == route && src.is_none_or(|s| r.source == s))
                .count()
        };
        let by_source: Vec<String> = SOURCES
            .iter()
            .map(|s| format!("{s} {}", n(Some(s))))
            .collect();
        lines.push(format!(
            "{} {} ({})",
            route.as_str(),
            n(None),
            by_source.join(", ")
        ));
    }
    lines.push(format!("total {}", rows.len()));
    lines.join("\n")
}

#[cfg(test)]
#[path = "route_split_tests.rs"]
mod tests;
