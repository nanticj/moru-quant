//! Corrections for testing many hypotheses at once: which of them to
//! reject so that an error rate over the whole family stays controlled.

use crate::error::{self, Error, Input};
use crate::math::count_as_f64;

/// Smallest and largest p-value and level accepted.
const PROBABILITY: (f64, f64) = (0.0, 1.0);

/// The Benjamini–Hochberg procedure: rejects hypotheses so that the false
/// discovery rate, the expected share of false rejections among all
/// rejections, is at most `level` for independent test statistics.
///
/// With the `m` p-values sorted, `P₍₁₎ ≤ … ≤ P₍ₘ₎`, `k` is the largest `i`
/// with `P₍ᵢ₎ ≤ (i/m)·q`, and the hypotheses of `P₍₁₎` to `P₍ₖ₎` are rejected
/// (Y. Benjamini, Y. Hochberg, "Controlling the false discovery rate: a
/// practical and powerful approach to multiple testing", *J. of the Royal
/// Statistical Society B* 57(1), 1995, procedure (1), p. 293; Verified: the
/// page rendered and read, 2026-12-13). It is a step-up procedure: a
/// p-value above its own threshold is still rejected when a larger one
/// meets its threshold.
///
/// Writes `rejected[j]`, for every `j`, as whether the hypothesis of
/// `p_values[j]` is rejected, and returns `k`. Equal p-values are rejected
/// together. The threshold of rank `i` is computed as `i·q/m` in `f64`, so
/// a p-value within a rounding of it may fall on either side.
///
/// # Errors
///
/// Nothing is written to `rejected` on error. Checked in this order:
///
/// - [`Error::NotFinite`] or [`Error::OutOfRange`] if `level` is not in
///   `[0, 1]`;
/// - [`Error::LengthMismatch`] if `rejected` is not as long as
///   `p_values`;
/// - [`Error::InvalidElement`] for the first p-value that is not in
///   `[0, 1]`.
///
/// # Complexity
///
/// `O(m log m)` time; allocates a sorted copy of the `m` p-values.
///
/// # Examples
///
/// The 15 p-values of the source's example (section 3.2, p. 295), at
/// `q = 0.05`: the procedure rejects four, where Bonferroni's `0.05/15`
/// rejects three.
///
/// ```
/// use moru_quant::validate;
///
/// let p = [
///     0.0001, 0.0004, 0.0019, 0.0095, 0.0201, 0.0278, 0.0298, 0.0344, 0.0459, 0.3240,
///     0.4262, 0.5719, 0.6528, 0.7590, 1.000,
/// ];
/// let mut rejected = [false; 15];
/// assert_eq!(validate::benjamini_hochberg(&p, 0.05, &mut rejected)?, 4);
/// assert_eq!(rejected.iter().filter(|&&r| r).count(), 4);
/// assert!(rejected[3] && !rejected[4]);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn benjamini_hochberg(
    p_values: &[f64],
    level: f64,
    rejected: &mut [bool],
) -> Result<usize, Error> {
    let (min, max) = PROBABILITY;
    let q = error::within(Input::FalseDiscoveryRate, level, min, max)?;
    error::same_length(&[p_values.len(), rejected.len()])?;
    error::elements_within(Input::PValue, p_values, min, max)?;
    let mut sorted = p_values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let m = count_as_f64(sorted.len());
    let cutoff = sorted
        .iter()
        .enumerate()
        .rev()
        .find(|&(i, &p)| p <= count_as_f64(i + 1) * q / m);
    let Some((last, &largest)) = cutoff else {
        rejected.fill(false);
        return Ok(0);
    };
    // Ties never straddle the cutoff: an equal p-value of a higher rank
    // would meet its larger threshold and be the cutoff itself, since
    // `i·q/m` rounds monotonically in `i`. So `p ≤ P₍ₖ₎` marks exactly `k`.
    for (flag, &p) in rejected.iter_mut().zip(p_values) {
        *flag = p <= largest;
    }
    Ok(last + 1)
}
