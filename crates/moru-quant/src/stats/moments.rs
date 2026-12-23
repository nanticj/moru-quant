//! Mean, standard deviation, skewness and excess kurtosis of a return
//! series, and its hit rate.
//!
//! Every moment is computed from the deviations `dᵢ = rᵢ − r̄` divided by
//! their largest magnitude, so no square or fourth power overflows or
//! underflows, and a constant series gives deviations of exactly zero.

use super::Returns;
use crate::error::Error;
use crate::math::count_as_f64;

/// The standard deviation, as [`Error::ZeroDenominator`] names it.
pub(super) const STD_DEV: &str = "standard deviation";

/// The mean of a series and the sums of powers of its scaled deviations.
pub(super) struct Central {
    /// Number of returns.
    pub(super) count: f64,
    /// Arithmetic mean.
    pub(super) mean: f64,
    /// `max |dᵢ|`; zero exactly when the series is constant.
    pub(super) scale: f64,
    /// `Σ(dᵢ / scale)²`, at least `1` unless the series is constant.
    pub(super) squares: f64,
    /// `Σ(dᵢ / scale)³`.
    pub(super) cubes: f64,
    /// `Σ(dᵢ / scale)⁴`.
    pub(super) fourth_powers: f64,
}

impl Central {
    /// The central sums of `returns`.
    pub(super) fn new(returns: &Returns<'_>) -> Self {
        let values = returns.values();
        let count = count_as_f64(values.len());
        let mean = mean_of(values);
        let scale = values.iter().map(|&r| (r - mean).abs()).fold(0.0, f64::max);
        let mut central = Self {
            count,
            mean,
            scale,
            squares: 0.0,
            cubes: 0.0,
            fourth_powers: 0.0,
        };
        if scale > 0.0 {
            for &r in values {
                let u = (r - mean) / scale;
                let square = u * u;
                central.squares += square;
                central.cubes += square * u;
                central.fourth_powers += square * square;
            }
        }
        central
    }

    /// Sample standard deviation, `√(Σdᵢ² / (n − 1))`.
    pub(super) fn std_dev(&self) -> f64 {
        self.scale * (self.squares / (self.count - 1.0)).sqrt()
    }

    /// `√m₂ = √(Σdᵢ² / n)`, the moment (divisor `n`) standard deviation.
    pub(super) fn moment_std_dev(&self) -> f64 {
        self.scale * (self.squares / self.count).sqrt()
    }

    /// `m₂ = Σ(dᵢ / scale)² / n`, or the error naming `statistic` for a
    /// constant series.
    fn second_moment(&self, statistic: &'static str) -> Result<f64, Error> {
        if self.scale > 0.0 {
            Ok(self.squares / self.count)
        } else {
            Err(Error::ZeroDenominator {
                statistic,
                denominator: STD_DEV,
            })
        }
    }

    /// `g₁ = m₃ / m₂^{3/2}` (scale-free, so the scaled sums give it
    /// directly).
    pub(super) fn skewness(&self, statistic: &'static str) -> Result<f64, Error> {
        let m2 = self.second_moment(statistic)?;
        Ok(self.cubes / self.count / (m2 * m2.sqrt()))
    }

    /// `g₂ = m₄ / m₂² − 3`.
    pub(super) fn excess_kurtosis(&self, statistic: &'static str) -> Result<f64, Error> {
        let m2 = self.second_moment(statistic)?;
        Ok(self.fourth_powers / self.count / (m2 * m2) - NORMAL_KURTOSIS)
    }
}

/// Kurtosis of the normal distribution, subtracted to give excess kurtosis.
const NORMAL_KURTOSIS: f64 = 3.0;

/// Arithmetic mean of the returns, `r̄ = Σrᵢ / n`, per period.
///
/// Accurate to a relative error of a few `n·f64::EPSILON` of the largest
/// return. Tests (`tests/stats.rs`) check it against
/// `tests/vectors/stats.py` within `STATS_TOLERANCE`.
///
/// # Complexity
///
/// One pass over the series, no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, ReturnKind, Returns};
///
/// let returns = Returns::new(&[0.01, 0.03], ReturnKind::Simple)?;
/// assert!((stats::mean(&returns) - 0.02).abs() < 1e-17);
/// # Ok::<(), moru_quant::Error>(())
/// ```
#[must_use]
pub fn mean(returns: &Returns<'_>) -> f64 {
    mean_of(returns.values())
}

/// Mean of a non-empty slice.
pub(super) fn mean_of(values: &[f64]) -> f64 {
    // Summing offsets from the first value keeps a constant series exact:
    // every offset is zero, so the mean is that value and every deviation
    // from it is zero, not a rounding residue that would give a finite
    // Sharpe ratio for a series without variance.
    let first = values[0];
    let offsets: f64 = values.iter().map(|&r| r - first).sum();
    first + offsets / count_as_f64(values.len())
}

/// Sample standard deviation of the returns, `√(Σ(rᵢ − r̄)² / (n − 1))`,
/// per period (Bessel's correction).
///
/// `0` exactly for a constant series. Accurate to a relative error of a few
/// `n·f64::EPSILON`, plus the error of the mean the deviations are taken
/// from. Tests (`tests/stats.rs`) check it against `tests/vectors/stats.py`
/// within `STATS_TOLERANCE`.
///
/// # Units
///
/// The units of the returns, per sampling period. Annualize it like a
/// volatility, with [`crate::estimate::annualize`].
///
/// # Complexity
///
/// Three passes over the series, no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, ReturnKind, Returns};
///
/// // Deviations ±0.01 from the mean 0.02: √(2·0.0001 / 1).
/// let returns = Returns::new(&[0.01, 0.03], ReturnKind::Simple)?;
/// assert!((stats::std_dev(&returns) - 0.014_142_135_623_731).abs() < 1e-15);
/// # Ok::<(), moru_quant::Error>(())
/// ```
#[must_use]
pub fn std_dev(returns: &Returns<'_>) -> f64 {
    Central::new(returns).std_dev()
}

/// Skewness of the returns, the moment estimator
/// `g₁ = m₃ / m₂^{3/2}` with `mₖ = Σ(rᵢ − r̄)ᵏ / n`.
///
/// `g₁` is the biased estimator, the one the probabilistic Sharpe ratio is
/// stated with; it is `0` for a symmetric series. The deviations are
/// divided by the largest of them, so each of the `n` terms summed is at
/// most `1` in magnitude and the sums carry an absolute error of a few
/// `n·f64::EPSILON`; dividing by `m₂^{3/2}`, which is at least `n^{-3/2}`
/// in those units, can magnify it for a series dominated by one outlier
/// (Inferred: from the bounds of the terms). The deviations also carry the
/// error of the mean, which dominates for a series whose spread is a few
/// ulps of its level. Tests (`tests/stats.rs`)
/// check it against `tests/vectors/stats.py` within `STATS_TOLERANCE`.
///
/// # Errors
///
/// [`Error::ZeroDenominator`] if the series is constant.
///
/// # Complexity
///
/// Three passes over the series, no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, ReturnKind, Returns};
///
/// let symmetric = Returns::new(&[-0.02, 0.0, 0.02], ReturnKind::Log)?;
/// assert!(stats::skewness(&symmetric)?.abs() < 1e-15);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn skewness(returns: &Returns<'_>) -> Result<f64, Error> {
    Central::new(returns).skewness("skewness")
}

/// Excess kurtosis of the returns, the moment estimator
/// `g₂ = m₄ / m₂² − 3` with `mₖ = Σ(rᵢ − r̄)ᵏ / n`.
///
/// Excess over the normal distribution's kurtosis of `3`, so a normal
/// series gives about `0`; raw kurtosis is never returned. Its error
/// follows from the same bounds as [`skewness`]'s, with `m₂²`, at least
/// `n^{-2}`, as the divisor, plus the error of the mean (Inferred). Tests
/// (`tests/stats.rs`) check it against `tests/vectors/stats.py` within
/// `STATS_TOLERANCE`.
///
/// # Errors
///
/// [`Error::ZeroDenominator`] if the series is constant.
///
/// # Complexity
///
/// Three passes over the series, no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, ReturnKind, Returns};
///
/// // Two values: m₄ = m₂², the smallest kurtosis there is, so g₂ = −2.
/// let returns = Returns::new(&[-0.01, 0.01], ReturnKind::Log)?;
/// assert!((stats::excess_kurtosis(&returns)? + 2.0).abs() < 1e-15);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn excess_kurtosis(returns: &Returns<'_>) -> Result<f64, Error> {
    Central::new(returns).excess_kurtosis("excess kurtosis")
}

/// Hit rate: the share of periods with a return above zero, from `0` to
/// `1`.
///
/// A return of exactly zero is not a hit. Exact up to the rounding of one
/// division. Tests (`tests/stats.rs`) check it against
/// `tests/vectors/stats.py` within `f64::EPSILON`.
///
/// # Complexity
///
/// One pass over the series, no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, ReturnKind, Returns};
///
/// let returns = Returns::new(&[0.01, -0.02, 0.0, 0.03], ReturnKind::Simple)?;
/// assert!((stats::hit_rate(&returns) - 0.5).abs() < 1e-16);
/// # Ok::<(), moru_quant::Error>(())
/// ```
#[must_use]
pub fn hit_rate(returns: &Returns<'_>) -> f64 {
    let values = returns.values();
    let hits = values.iter().filter(|&&r| r > 0.0).count();
    count_as_f64(hits) / count_as_f64(values.len())
}
