//! Value at risk and expected shortfall of a return series.

use super::Returns;
use crate::error::Error;
use crate::math::count_as_f64;

/// Relative distance within which [`historical_tail_risk`] takes `n·α` as
/// the nearest integer: `4·f64::EPSILON`.
pub const TAIL_SNAP: f64 = 8.881_784_197_001_252e-16;

/// Value at risk and expected shortfall of a series at one tail
/// probability, as losses: a positive value is a loss.
///
/// # Units
///
/// The returns' units, per sampling period.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TailRisk {
    value_at_risk: f64,
    expected_shortfall: f64,
}

impl TailRisk {
    /// The pair as an estimator computed it.
    pub(super) fn new(value_at_risk: f64, expected_shortfall: f64) -> Self {
        Self {
            value_at_risk,
            expected_shortfall,
        }
    }

    /// Value at risk: the `α`-quantile of the returns, negated, as the
    /// function that returned it estimates the quantile
    /// ([`historical_tail_risk`]: the smallest loss that losses exceed with
    /// probability at most `α`; [`super::cornish_fisher_tail_risk`]: the
    /// Cornish–Fisher quantile).
    #[must_use]
    pub fn value_at_risk(&self) -> f64 {
        self.value_at_risk
    }

    /// Expected shortfall: the mean loss in the worst `α` share of the
    /// periods, as the function that returned it estimates it. At least
    /// [`TailRisk::value_at_risk`]: for [`historical_tail_risk`] up to
    /// rounding, since every return it averages is at most the one the
    /// value at risk negates; for [`super::cornish_fisher_tail_risk`] by
    /// construction.
    #[must_use]
    pub fn expected_shortfall(&self) -> f64 {
        self.expected_shortfall
    }
}

/// Historical value at risk and expected shortfall of `returns` at tail
/// probability `tail` (`α`, e.g. `0.05`), from the returns' empirical
/// distribution.
///
/// C. Acerbi, D. Tasche, "On the coherence of expected shortfall", *J. of
/// Banking & Finance* 26(7), 2002 (arXiv:cond-mat/0104295v5, read
/// 2026-12-14): Definition 2.2 gives `VaR_α = −x^(α)`, the upper
/// `α`-quantile negated, and Definition 2.6 gives
/// `ES_α = −(E[X·1{X ≤ x₍α₎}] + x₍α₎·(α − P[X ≤ x₍α₎])) / α`. On the
/// empirical distribution of `n` returns sorted `X₁:ₙ ≤ … ≤ Xₙ:ₙ`, with
/// `k = ⌊n·α⌋`, they are
///
/// - `VaR = −Xₖ₊₁:ₙ`;
/// - `ES = −(X₁:ₙ + … + Xₖ:ₙ + (n·α − k)·Xₖ₊₁:ₙ) / (n·α)`, the mean of the
///   `n·α` worst returns with the boundary one counted in part (their
///   Proposition 4.1 shows the plain mean of the `k` worst converges to the
///   same value).
///
/// `n·α` is the product rounded to an `f64`, taken as the nearest integer
/// below `n` when within [`TAIL_SNAP`] of it, relatively, and `k` its
/// floor: a tail written as a decimal `k/n` counts `k` returns, although
/// its double is not exactly `k/n` and the rounded product can fall just
/// below `k` (`0.29·100` rounds to `28.999 999 999 999 996`).
/// The expected shortfall is accurate to a few `k·f64::EPSILON` relative to
/// the mean magnitude of the tail (Inferred: a sum of `k` values); the
/// value at risk is one of the returns, exactly. Tests
/// (`tests/stats_tail_risk.rs`) check both against
/// `tests/vectors/tail_risk.py` within its stated tolerance.
///
/// # Errors
///
/// [`Error::ProbabilityOutOfRange`] if `tail` is not strictly between `0`
/// and `1`.
///
/// # Units
///
/// The returns' units, per sampling period; a loss is positive.
///
/// # Complexity
///
/// `O(n·log n)` time; one allocation of `n` values, sorted.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, ReturnKind, Returns};
///
/// let returns = Returns::new(
///     &[0.02, -0.05, 0.01, -0.01, 0.03, -0.03, 0.00, 0.04],
///     ReturnKind::Simple,
/// )?;
/// // n·α = 8 · 0.25 = 2: the two worst returns, −0.05 and −0.03, average
/// // a loss of 0.04; the next, −0.01, is the value at risk.
/// let risk = stats::historical_tail_risk(&returns, 0.25)?;
/// assert!((risk.expected_shortfall() - 0.04).abs() < 1e-17);
/// assert!((risk.value_at_risk() - 0.01).abs() < 1e-17);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn historical_tail_risk(returns: &Returns<'_>, tail: f64) -> Result<TailRisk, Error> {
    // A `NaN` fails both comparisons.
    if !(tail > 0.0 && tail < 1.0) {
        return Err(Error::ProbabilityOutOfRange { value: tail });
    }
    let mut sorted = returns.values().to_vec();
    // `total_cmp` orders every value, so the sorted order, and with it the
    // sum of the tail, is the same whatever the sorting algorithm.
    sorted.sort_unstable_by(f64::total_cmp);
    let n = sorted.len();
    let count = count_as_f64(n);
    let product = count * tail;
    let nearest = product.round();
    // `α` and the product each carry at most half an ulp of rounding, so a
    // decimal `k/n` lands within two ulps of `k`; `TAIL_SNAP` allows four.
    let size = if nearest < count && (product - nearest).abs() <= TAIL_SNAP * product {
        nearest
    } else {
        product
    };
    // `n·α < n` for `α < 1`, and rounding keeps it below `n` while `n` is
    // at most `2^53` (Inferred: `n·(1 − α) ≥ n·2^−53` is at least half an
    // ulp of `n`, and exact at a power of two), as every slice length
    // here is: `k < n`, and the boundary return exists.
    let k = tail_floor(size);
    let boundary = sorted.get(k).copied().unwrap_or(0.0);
    let expected_shortfall = if k == 0 {
        // The tail lies within the worst return: its mean is that return,
        // and dividing a part of it by `n·α`, possibly subnormal, would
        // lose precision.
        -boundary
    } else {
        // `size − k` is exact: `size` and `k` are within a factor of two.
        let part = size - count_as_f64(k);
        let worst: f64 = sorted.iter().take(k).sum();
        -(worst + part * boundary) / size
    };
    // Adding `+0` turns a loss of `−0`, the negation of a zero return, into
    // `0`, so a zero has one sign.
    Ok(TailRisk::new(-boundary + 0.0, expected_shortfall + 0.0))
}

/// `⌊size⌋` for a `size` of at least `0` and below a slice length.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "size is in [0, n) for n a usize: the floor fits"
)]
fn tail_floor(size: f64) -> usize {
    size.floor() as usize
}
