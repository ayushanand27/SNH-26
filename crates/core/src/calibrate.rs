//! Platt scaling: turn a raw confidence score into a probability of being right.
//!
//! ```text
//! p(right | raw) = 1 / (1 + exp(−(a × raw + b)))
//! ```
//!
//! `a` and `b` are fitted on the dev split by minimising log loss, with
//! Platt's smoothed targets so a perfectly separated or one-class set still
//! gives finite numbers:
//!
//! ```text
//! target(right) = (N₊ + 1) / (N₊ + 2)      target(wrong) = 1 / (N₋ + 2)
//! ```
//!
//! The fit is Newton's method on (a, b) with a step-halving line search,
//! started at a = 0, b = log((N₊ + 1) / (N₋ + 1)), at most 100 steps. It is
//! deterministic: the same input always gives the same (a, b).
//!
//! Worked example: 100 answers with raw 1.0 of which 80 are right and 100
//! with raw 0.0 of which 30 are right. The best sigmoid through two points
//! hits both group accuracies, so p(1.0) ≈ 0.80 and p(0.0) ≈ 0.30 (the
//! smoothed targets move them by under 0.01). Read raw as a probability and
//! ECE is 0.5 × |0.8 − 1.0| + 0.5 × |0.3 − 0.0| = 0.25; after the fit it is
//! close to 0.
//!
//! Reference: J. Platt, "Probabilistic outputs for support vector machines",
//! 1999; the Newton fit follows Lin, Lin and Weng, 2007.

use serde::{Deserialize, Serialize};

/// Fitted Platt parameters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Platt {
    /// Slope on the raw score.
    pub a: f64,
    /// Intercept.
    pub b: f64,
}

impl Platt {
    /// Calibrated probability for a raw score.
    pub fn prob(&self, raw: f64) -> f64 {
        1.0 / (1.0 + (-(self.a * raw + self.b)).exp())
    }
}

/// Log loss of `(a, b)` against smoothed targets, computed stably.
fn loss(raw: &[f64], t: &[f64], a: f64, b: f64) -> f64 {
    raw.iter()
        .zip(t)
        .map(|(x, t)| {
            let z = a * x + b;
            // −[t log σ(z) + (1 − t) log(1 − σ(z))] = log(1 + e^z) − t z
            let softplus = if z > 0.0 {
                z + (-z).exp().ln_1p()
            } else {
                z.exp().ln_1p()
            };
            softplus - t * z
        })
        .sum()
}

/// Fit Platt scaling to `raw` scores and whether each answer was `correct`.
/// Returns `None` for empty input or any non-finite score. Extra items in
/// the longer list are ignored. See the module docs for the method.
pub fn fit_platt(raw: &[f64], correct: &[bool]) -> Option<Platt> {
    let n = raw.len().min(correct.len());
    let raw = raw.get(..n)?;
    let correct = correct.get(..n)?;
    if n == 0 || raw.iter().any(|x| !x.is_finite()) {
        return None;
    }
    let pos = correct.iter().filter(|c| **c).count() as f64;
    let neg = n as f64 - pos;
    let hi = (pos + 1.0) / (pos + 2.0);
    let lo = 1.0 / (neg + 2.0);
    let t: Vec<f64> = correct.iter().map(|c| if *c { hi } else { lo }).collect();

    let (mut a, mut b) = (0.0, ((pos + 1.0) / (neg + 1.0)).ln());
    let mut f = loss(raw, &t, a, b);
    for _ in 0..100 {
        let (mut ga, mut gb, mut haa, mut hab, mut hbb) = (0.0, 0.0, 1e-12, 0.0, 1e-12);
        for (x, ti) in raw.iter().zip(&t) {
            let p = 1.0 / (1.0 + (-(a * x + b)).exp());
            let d = p - ti;
            let w = p * (1.0 - p);
            ga += d * x;
            gb += d;
            haa += w * x * x;
            hab += w * x;
            hbb += w;
        }
        if ga.abs() < 1e-9 && gb.abs() < 1e-9 {
            break;
        }
        let det = haa * hbb - hab * hab;
        if det.abs() < 1e-18 {
            break;
        }
        let da = (hbb * ga - hab * gb) / det;
        let db = (haa * gb - hab * ga) / det;
        let mut step = 1.0;
        let mut moved = false;
        while step > 1e-10 {
            let (na, nb) = (a - step * da, b - step * db);
            let nf = loss(raw, &t, na, nb);
            if nf < f - 1e-4 * step * (ga * da + gb * db) {
                (a, b, f) = (na, nb, nf);
                moved = true;
                break;
            }
            step /= 2.0;
        }
        if !moved {
            break;
        }
    }
    Some(Platt { a, b })
}

#[cfg(test)]
#[path = "calibrate_tests.rs"]
mod tests;
