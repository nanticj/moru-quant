//! Logarithm of a ratio of two positive numbers, over the full `f64` range.

use super::elementary;

/// `ln(numerator / denominator)` for finite, positive arguments; always
/// finite.
///
/// The absolute error is a few `f64::EPSILON` times the larger of `1` and
/// `|ln(numerator / denominator)|`.
pub(crate) fn ln_ratio(numerator: f64, denominator: f64) -> f64 {
    let ratio = numerator / denominator;
    // ln(a/b) rather than ln a − ln b: no cancellation when a and b are
    // close, as for the returns of a price series or near-the-money
    // moneyness. A ratio that overflows, underflows or is subnormal has
    // lost range or precision, while both logarithms are finite and far
    // apart, so their difference is accurate there.
    if ratio.is_normal() {
        elementary::ln(ratio)
    } else {
        elementary::ln(numerator) - elementary::ln(denominator)
    }
}
