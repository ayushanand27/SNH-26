//! Small deterministic helpers shared by the limiter and the mock.
//!
//! We need "random-looking but repeatable" numbers (backoff jitter, mock
//! answers) without pulling in the `rand` crate. Hashing the inputs with
//! sha256 and reading the first 8 bytes gives exactly that.

use sha2::{Digest, Sha256};

/// A stable 64-bit hash of `parts`.
///
/// Each part is followed by the byte `0x1f` (unit separator), so
/// `["ab", "c"]` and `["a", "bc"]` hash differently. The first 8 bytes of the
/// sha256 digest are read big-endian into a `u64`.
pub(crate) fn stable_hash(parts: &[&str]) -> u64 {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update([0x1f]);
    }
    h.finalize()
        .iter()
        .take(8)
        .fold(0u64, |acc, b| (acc << 8) | u64::from(*b))
}

/// Map a hash to a number in `[0, 1)`.
///
/// Keeps the top 53 bits (the precision of an `f64` mantissa) and divides by
/// 2^53, so every result is exact and strictly below 1.
pub(crate) fn unit_interval(h: u64) -> f64 {
    (h >> 11) as f64 / (1u64 << 53) as f64
}

#[cfg(test)]
#[path = "util_tests.rs"]
mod tests;
