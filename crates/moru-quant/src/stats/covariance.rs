//! Covariance and correlation matrices of several return series: sample
//! (equally weighted) and exponentially weighted (RiskMetrics).

use super::Returns;
use super::moments::mean_of;
use crate::error::{self, Error, Input};
use crate::math::{count_as_f64, neumaier};

/// Fewest assets a covariance takes.
pub(super) const MIN_ASSETS: usize = 1;

/// Name of the sample correlation in its errors.
const CORRELATION: &str = "correlation";

/// Name of the exponentially weighted correlation in its errors.
const EWMA_CORRELATION: &str = "exponentially weighted correlation";

/// The variance a correlation divides by, in its errors.
const VARIANCE: &str = "variance of an asset";

/// The number of assets and of returns per asset of a panel whose matrix
/// is written to `out`, `k × k`, row-major.
///
/// # Errors
///
/// [`Error::CountTooSmall`] for [`Input::Assets`] if `assets` is empty;
/// [`Error::LengthMismatch`] if the series differ in length (the first
/// length expected) or `out` does not hold `k²` values.
pub(super) fn panel(assets: &[Returns<'_>], out: &[f64]) -> Result<(usize, usize), Error> {
    let k = error::at_least(Input::Assets, assets.len(), MIN_ASSETS)?;
    let mut lengths = assets.iter().map(|a| a.values().len());
    let n = lengths.next().unwrap_or(0);
    if let Some(actual) = lengths.find(|&length| length != n) {
        return Err(Error::LengthMismatch {
            expected: n,
            actual,
        });
    }
    // `k` assets fit in memory, so `k²` overflows only for a matrix no
    // buffer can hold; `usize::MAX` then mismatches every `out`.
    let expected = k.saturating_mul(k);
    if out.len() != expected {
        return Err(Error::LengthMismatch {
            expected,
            actual: out.len(),
        });
    }
    Ok((k, n))
}

/// Fills the upper triangle of the `k × k` matrix `out` with `entry(i, j)`
/// for `i <= j`, and mirrors it, so the matrix is exactly symmetric.
pub(super) fn symmetric(out: &mut [f64], k: usize, mut entry: impl FnMut(usize, usize) -> f64) {
    for i in 0..k {
        for j in i..k {
            let value = entry(i, j);
            if let Some(slot) = out.get_mut(i * k + j) {
                *slot = value;
            }
            if let Some(slot) = out.get_mut(j * k + i) {
                *slot = value;
            }
        }
    }
}

/// `Σₜ (xₜ − x̄)(yₜ − ȳ)` over two series of one length, compensated:
/// products of one magnitude round the same way, so the error of a plain
/// sum grows with `n` and differs between `x·y`, `x·x` and `y·y`, which
/// takes the correlation of two proportional series past the tolerance of
/// [`super::CovarianceMatrix::new`].
fn co_deviation(x: &[f64], y: &[f64]) -> f64 {
    let (x_mean, y_mean) = (mean_of(x), mean_of(y));
    neumaier::sum(x.iter().zip(y).map(|(&a, &b)| (a - x_mean) * (b - y_mean)))
}

/// Sample covariance matrix of `assets`, written to `out` (`k × k`,
/// row-major, `k` the number of assets):
/// `Σᵢⱼ = Σₜ (rᵢₜ − r̄ᵢ)(rⱼₜ − r̄ⱼ) / (n − 1)` (Bessel's correction).
///
/// Exactly symmetric; its diagonal is the sample variance, the square of
/// [`super::std_dev`] up to rounding, so a constant series has a zero row
/// and column. Each entry is accurate to a few `f64::EPSILON` relative to
/// `Σₜ |rᵢₜ − r̄ᵢ|·|rⱼₜ − r̄ⱼ| / (n − 1)`, plus the product of the errors of
/// the two means (Inferred: a compensated sum of rounded products). Tests
/// (`tests/stats_covariance.rs`) check it against
/// `tests/vectors/covariance.py` within the tolerance stated in its
/// output, `tests/vectors/covariance.txt`, relative to the largest entry
/// of the matrix.
///
/// # Errors
///
/// - [`Error::CountTooSmall`] for [`Input::Assets`] if `assets` is empty;
/// - [`Error::LengthMismatch`] if the series differ in length, or `out`
///   does not hold `k²` values.
///
/// # Units
///
/// Products of the returns' units, per sampling period.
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
/// let a = Returns::new(&[0.01, 0.03, -0.01], ReturnKind::Simple)?;
/// let b = Returns::new(&[0.02, 0.00, 0.01], ReturnKind::Simple)?;
/// let mut matrix = [0.0; 4];
/// stats::covariance(&[a, b], &mut matrix)?;
/// // Deviations (0, 0.02, −0.02) and (0.01, −0.01, 0):
/// // Σ₀₀ = 0.0008 / 2 and Σ₀₁ = −0.0002 / 2.
/// assert!((matrix[0] - 0.0004).abs() < 1e-17);
/// assert!((matrix[1] + 0.0001).abs() < 1e-17);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn covariance(assets: &[Returns<'_>], out: &mut [f64]) -> Result<(), Error> {
    let (k, n) = panel(assets, out)?;
    let divisor = count_as_f64(n - 1);
    symmetric(out, k, |i, j| {
        co_deviation(series(assets, i), series(assets, j)) / divisor
    });
    Ok(())
}

/// Sample correlation matrix of `assets`, written to `out` (`k × k`,
/// row-major): the [`covariance`] over the product of the two standard
/// deviations, `ρᵢⱼ = Σᵢⱼ / √(Σᵢᵢ·Σⱼⱼ)`, with an exact `1` on the
/// diagonal.
///
/// Accurate to a few `f64::EPSILON`, as [`covariance`]; a value within that
/// of `±1` can round past it.
///
/// # Errors
///
/// - as [`covariance`];
/// - [`Error::ZeroDenominator`] if an asset's variance is zero: its
///   returns are constant, or their deviations so small (below about
///   `1e-162`) that the squares round to zero;
/// - [`Error::Underflow`] if an asset's variance, non-zero, is below the
///   normal `f64` range.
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
/// let a = Returns::new(&[0.01, 0.03, -0.01], ReturnKind::Simple)?;
/// let b = Returns::new(&[-0.01, -0.05, 0.03], ReturnKind::Simple)?;
/// let mut matrix = [0.0; 4];
/// stats::correlation(&[a, b], &mut matrix)?;
/// // b = 0.01 − 2a exactly: perfectly negatively correlated.
/// assert!((matrix[1] + 1.0).abs() < 1e-15);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn correlation(assets: &[Returns<'_>], out: &mut [f64]) -> Result<(), Error> {
    covariance(assets, out)?;
    normalize(out, assets.len(), CORRELATION)
}

/// Exponentially weighted covariance matrix of `assets` with decay
/// `decay` (RiskMetrics' `λ`), written to `out` (`k × k`, row-major): the
/// recursion `Σᵢⱼ,ₜ = λ·Σᵢⱼ,ₜ₋₁ + (1 − λ)·rᵢₜ·rⱼₜ` seeded with the first
/// products `rᵢ₁·rⱼ₁`, the mean taken as zero. The result follows the last
/// returns: RiskMetrics' forecast for the period after them.
///
/// J.P. Morgan/Reuters, *RiskMetrics — Technical Document*, 4th ed., 1996,
/// §5.2.1, eq. [5.3] and Table 5.3 (the seed), and §5.2.1.1 for the
/// covariance (read 2026-12-14). Each step adds a rounding error of about
/// `f64::EPSILON`, which decays with the weights, so each entry is accurate
/// to about `f64::EPSILON / (1 − λ)` at worst (and a few `n·f64::EPSILON`
/// for a short series), relative to the same recursion over `|rᵢₜ·rⱼₜ|`
/// (Inferred: from the recursion). Tests (`tests/stats_covariance.rs`)
/// check it as [`covariance`]. `λ = 0` gives the last products; `λ = 1`
/// keeps the first. For the half-life equivalent to `λ`, see
/// [`crate::stream::EwmaVolatility`].
///
/// # Errors
///
/// - as [`covariance`];
/// - [`Error::NotFinite`] or [`Error::OutOfRange`] for
///   [`Input::DecayFactor`] if `decay` is not within `[0, 1]`.
///
/// # Units
///
/// Products of the returns' units, per sampling period.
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
/// let a = Returns::new(&[0.01, 0.02], ReturnKind::Log)?;
/// let mut variance = [0.0];
/// stats::ewma_covariance(&[a], 0.94, &mut variance)?;
/// // 0.94·0.01² + 0.06·0.02².
/// assert!((variance[0] - 0.000_118).abs() < 1e-18);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn ewma_covariance(assets: &[Returns<'_>], decay: f64, out: &mut [f64]) -> Result<(), Error> {
    let decay = error::within(Input::DecayFactor, decay, 0.0, 1.0)?;
    let (k, _) = panel(assets, out)?;
    symmetric(out, k, |i, j| {
        let products = series(assets, i)
            .iter()
            .zip(series(assets, j))
            .map(|(a, b)| a * b);
        ewma(decay, products).last().unwrap_or(0.0)
    });
    Ok(())
}

/// The running exponentially weighted average of `products`: the first
/// product, then `λ·previous + (1 − λ)·product` for each later one
/// (RiskMetrics 1996, §5.2.1, with its zero mean), one value per product.
pub(super) fn ewma(decay: f64, products: impl Iterator<Item = f64>) -> impl Iterator<Item = f64> {
    let weight = 1.0 - decay;
    products.scan(None, move |state: &mut Option<f64>, product| {
        let value = state.map_or(product, |previous| decay * previous + weight * product);
        *state = Some(value);
        Some(value)
    })
}

/// Exponentially weighted correlation matrix of `assets`, written to
/// `out`: the [`ewma_covariance`] over the product of the two exponentially
/// weighted volatilities, with an exact `1` on the diagonal (RiskMetrics,
/// §5.2.1.1). As accurate as [`ewma_covariance`]; a value within that of
/// `±1` can round past it.
///
/// # Errors
///
/// - as [`ewma_covariance`];
/// - [`Error::ZeroDenominator`] if an asset's weighted variance is zero:
///   every return it weights is zero (with `λ = 0` only the last, with
///   `λ = 1` only the first), or the squares round to zero;
/// - [`Error::Underflow`] if it is non-zero but below the normal `f64`
///   range.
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
/// let a = Returns::new(&[0.01, 0.02], ReturnKind::Log)?;
/// let b = Returns::new(&[0.03, -0.01], ReturnKind::Log)?;
/// let mut matrix = [0.0; 4];
/// stats::ewma_correlation(&[a, b], 0.5, &mut matrix)?;
/// // Covariance 0.5·0.0003 + 0.5·(−0.0002) = 0.00005 over
/// // √(0.00025·0.0005).
/// let expected = 0.000_05 / (0.000_25_f64 * 0.000_5).sqrt();
/// assert!((matrix[1] - expected).abs() < 1e-15);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn ewma_correlation(assets: &[Returns<'_>], decay: f64, out: &mut [f64]) -> Result<(), Error> {
    ewma_covariance(assets, decay, out)?;
    normalize(out, assets.len(), EWMA_CORRELATION)
}

/// The returns of asset `i`; empty past the last asset, which no caller
/// asks for.
pub(super) fn series<'a>(assets: &[Returns<'a>], i: usize) -> &'a [f64] {
    assets.get(i).map_or(&[], Returns::values)
}

/// Turns the covariance matrix in `matrix` (`k × k`) into its correlation
/// matrix in place.
fn normalize(matrix: &mut [f64], k: usize, statistic: &'static str) -> Result<(), Error> {
    for i in 0..k {
        let variance = matrix.get(i * k + i).copied().unwrap_or(0.0);
        if variance <= 0.0 {
            return Err(Error::ZeroDenominator {
                statistic,
                denominator: VARIANCE,
            });
        }
        if !variance.is_normal() {
            return Err(Error::Underflow { quantity: VARIANCE });
        }
    }
    // Each deviation's own square root, not the root of the product of
    // two variances, which can underflow where both variances are normal.
    let deviation = |matrix: &[f64], i: usize| matrix.get(i * k + i).copied().unwrap_or(1.0).sqrt();
    for i in 0..k {
        for j in 0..k {
            if i == j {
                continue;
            }
            let scale = deviation(matrix, i) * deviation(matrix, j);
            if let Some(entry) = matrix.get_mut(i * k + j) {
                *entry /= scale;
            }
        }
    }
    for i in 0..k {
        if let Some(entry) = matrix.get_mut(i * k + i) {
            *entry = 1.0;
        }
    }
    Ok(())
}
