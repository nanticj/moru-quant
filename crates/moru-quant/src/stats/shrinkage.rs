//! Ledoit–Wolf shrinkage of a sample covariance matrix toward a scaled
//! identity.

use super::Returns;
use super::covariance::{panel, series, symmetric};
use super::moments::mean_of;
use crate::error::Error;
use crate::math::{count_as_f64, neumaier};

/// Name of the shrinkage intensity in its errors.
const INTENSITY: &str = "shrinkage intensity";

/// Name of the largest deviation in its errors.
const DEVIATION: &str = "largest deviation of a return from its mean";

/// Name of the intensity's denominator in its errors.
const DISPERSION: &str = "dispersion d² of the sample covariance";

/// Ledoit–Wolf shrinkage of the covariance matrix of `assets` toward a
/// scaled identity, written to `out` (`k × k`, row-major); returns the
/// shrinkage intensity `δ ∈ [0, 1]`.
///
/// O. Ledoit, M. Wolf, "A well-conditioned estimator for large-dimensional
/// covariance matrices", *J. of Multivariate Analysis* 88(2), 2004,
/// pp. 365–411, §3.2, Lemmas 3.2–3.5 and eq. (14) (read 2026-12-14). With
/// `y` the returns less their sample means (the paper's observations have
/// mean zero), `S = Σₜ yₜyₜᵀ / n` the sample covariance with divisor `n`,
/// and the norm `‖A‖² = tr(AAᵀ) / k`:
///
/// - `m = tr(S) / k`, the target's scale;
/// - `d² = ‖S − m·I‖²`;
/// - `b̄² = Σₜ ‖yₜyₜᵀ − S‖² / n²` and `b² = min(b̄², d²)`;
/// - `δ = b² / d²`, and the estimate `δ·m·I + (1 − δ)·S`.
///
/// The returns' deviations are scaled by a power of two, exactly, so the
/// largest is in `[½, 1)`, and the result scaled back: `δ` does not depend
/// on the returns' scale, and the products of the largest deviations stay
/// in the normal range for returns of any size (an asset far smaller than
/// the largest can lose its own products, below the stated accuracy).
/// When the computed sample covariance equals `m·I` exactly (one asset, for
/// one) `d² = 0` and `δ = 0`; a covariance that equals it only up to
/// rounding can give any `δ`, and the same matrix.
///
/// The result is exactly symmetric, and in exact arithmetic positive
/// definite when `δ > 0` and `m > 0`. While `S` is in the normal `f64`
/// range, each entry is accurate to a few `f64::EPSILON` relative to the
/// largest entry of `S`, plus the product of the errors of the two means
/// and the error of `δ` (Inferred: compensated sums of rounded products, as
/// in [`super::covariance`]); below it the entries are rounded to the
/// subnormal range or to zero, while `δ` keeps its accuracy (Inferred: `δ`
/// is computed on the scaled deviations). The intensity is accurate to
/// about `f64::EPSILON·(n + m² / d²)` absolute (Inferred: the plain sum of
/// `b̄²`, and the rounding of `S` over the dispersion it is divided by):
/// poorly where `S` is near `m·I`, where the matrix is near `m·I` whatever
/// `δ`. Tests check it against
/// `tests/vectors/covariance.py` within its stated tolerances
/// (`tests/stats_covariance.rs`), and its invariants
/// (`tests/stats_shrinkage.rs`).
///
/// # Errors
///
/// - [`Error::CountTooSmall`] for [`crate::Input::Assets`] if `assets` is
///   empty;
/// - [`Error::LengthMismatch`] if the series differ in length, or `out`
///   does not hold `k²` values;
/// - [`Error::Underflow`] if the largest deviation of a return from its
///   mean is non-zero but below the normal `f64` range, or if `d²` is,
///   relative to the scaled deviations, below that range while `S`
///   differs from `m·I`: in both the intensity has lost precision.
///
/// `out` holds intermediate values after an error.
///
/// # Units
///
/// Products of the returns' units, per sampling period; the intensity has
/// none.
///
/// # Complexity
///
/// `O(n·k²)` time; no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, ReturnKind, Returns};
///
/// let a = Returns::new(&[0.01, 0.03, -0.01, 0.02], ReturnKind::Log)?;
/// let b = Returns::new(&[0.02, 0.00, 0.01, -0.01], ReturnKind::Log)?;
/// let mut matrix = [0.0; 4];
/// let intensity = stats::ledoit_wolf(&[a, b], &mut matrix)?;
/// // In exact arithmetic δ = 0.664 023 785 926 660…, and the matrix
/// // δ·m·I + (1 − δ)·S has the off-diagonal entry −2.939 791 873 1…e-5.
/// assert!((intensity - 0.664_023_785_926_660).abs() < 1e-14);
/// assert!((matrix[1] + 2.939_791_873_1e-5).abs() < 1e-15);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn ledoit_wolf(assets: &[Returns<'_>], out: &mut [f64]) -> Result<f64, Error> {
    let (k, n) = panel(assets, out)?;
    let largest = (0..k)
        .map(|i| {
            let x = series(assets, i);
            let mean = mean_of(x);
            x.iter().fold(0.0_f64, |m, &a| m.max((a - mean).abs()))
        })
        .fold(0.0_f64, f64::max);
    if largest <= 0.0 {
        // Every series is constant: `S = 0 = m·I`.
        out.fill(0.0);
        return Ok(0.0);
    }
    if !largest.is_normal() {
        return Err(Error::Underflow {
            quantity: DEVIATION,
        });
    }
    let (inverse, scale) = binary_scale(largest);
    let count = count_as_f64(n);
    let dimension = count_as_f64(k);
    // `S` of the scaled deviations, `S / scale²`.
    symmetric(out, k, |i, j| {
        let products = scaled_deviations(series(assets, i), inverse)
            .zip(scaled_deviations(series(assets, j), inverse))
            .map(|(a, b)| a * b);
        // Compensated, as `super::covariance::co_deviation` says why.
        neumaier::sum(products) / count
    });
    // The mean as an offset from the first variance, so equal variances
    // give exactly their value and `S = m·I` is recognized.
    let first = entry(out, k, 0, 0);
    let offsets = (0..k).map(|i| entry(out, k, i, i) - first).sum::<f64>();
    let target = first + offsets / dimension;

    let mut dispersion = 0.0;
    let mut off_target = false;
    let mut spread = 0.0;
    for i in 0..k {
        for j in 0..k {
            let sample = entry(out, k, i, j);
            let gap = sample - if i == j { target } else { 0.0 };
            off_target |= gap != 0.0;
            dispersion += gap * gap;
            spread += scaled_deviations(series(assets, i), inverse)
                .zip(scaled_deviations(series(assets, j), inverse))
                .map(|(a, b)| {
                    let gap = a * b - sample;
                    gap * gap
                })
                .sum::<f64>();
        }
    }
    let dispersion = dispersion / dimension;
    let spread = spread / dimension / (count * count);

    // A zero d² from squares that rounded away is lost precision, not a
    // sample that already equals its target.
    let intensity = if off_target {
        super::quotient(spread.min(dispersion), dispersion, INTENSITY, DISPERSION)?
    } else {
        0.0
    };
    let keep = 1.0 - intensity;
    let squared = scale * scale;
    for i in 0..k {
        for j in 0..k {
            if let Some(value) = out.get_mut(i * k + j) {
                let shrunk = keep * *value + if i == j { intensity * target } else { 0.0 };
                *value = shrunk * squared;
            }
        }
    }
    Ok(intensity)
}

/// The deviations of `x` from its mean, times `inverse`.
fn scaled_deviations(x: &[f64], inverse: f64) -> impl Iterator<Item = f64> + '_ {
    let mean = mean_of(x);
    x.iter().map(move |&a| (a - mean) * inverse)
}

/// `(1/s, s)` for the power of two `s` with `largest / s` in `[½, 1)`, for
/// a normal positive `largest`, and `s = 2^−1022` for zero or a subnormal
/// one; both are exact powers of two, so scaling by them is exact while the
/// results stay normal.
pub(super) fn binary_scale(largest: f64) -> (f64, f64) {
    // `largest` lies in `[2^(e−1023), 2^(e−1022))` for its biased exponent
    // `e`, so `s = 2^(e−1022)`, biased `e + 1`, and `1/s` biased
    // `2045 − e`; any normal `largest` up to `MAX_COVARIANCE` (biased
    // exponent at most 1355) keeps both in range.
    let biased = (largest.to_bits() >> 52) & 0x7ff; // the 11 exponent bits
    (
        f64::from_bits((2045 - biased) << 52),
        f64::from_bits((biased + 1) << 52),
    )
}

/// Entry `(i, j)` of the `k × k` matrix `matrix`.
fn entry(matrix: &[f64], k: usize, i: usize, j: usize) -> f64 {
    matrix.get(i * k + j).copied().unwrap_or(0.0)
}
