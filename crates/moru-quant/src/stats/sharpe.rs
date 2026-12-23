//! Sharpe, probabilistic Sharpe and Sortino ratios.

use super::moments::{Central, STD_DEV};
use super::returns::MIN_RETURNS;
use super::{Returns, quotient};
use crate::error::{self, Error, Input};
use crate::math::count_as_f64;
use crate::math::normal;

/// The statistic [`sharpe_ratio`] names in its errors.
const SHARPE: &str = "Sharpe ratio";

/// The statistic [`probabilistic_sharpe_ratio`] names in its errors.
const PROBABILISTIC_SHARPE: &str = "probabilistic Sharpe ratio";

/// The statistic [`sortino_ratio`] names in its errors.
const SORTINO: &str = "Sortino ratio";

/// The denominator of [`sortino_ratio`], as its errors name it.
const DOWNSIDE: &str = "downside deviation";

/// Sharpe ratio of the returns, per period: `r̄ / s`, the mean over the
/// sample standard deviation ([`super::std_dev`]).
///
/// The series is taken as it is passed: with a risk-free rate or a
/// benchmark, pass excess returns. Accurate to a relative error of a few
/// `n·f64::EPSILON` of `max |rᵢ| / s`, plus the error the mean leaves in
/// `s`, which dominates for a series whose spread is a few ulps of its
/// level. Tests (`tests/stats.rs`) check it
/// against `tests/vectors/stats.py` within `STATS_TOLERANCE`.
///
/// # Errors
///
/// - [`Error::ZeroDenominator`] if the series is constant;
/// - [`Error::Underflow`] if its standard deviation is below the normal
///   `f64` range (deviations of about `1e-308` and smaller);
/// - [`Error::Overflow`] if the ratio is not a finite `f64`.
///
/// # Units
///
/// Per sampling period; annualize it with [`super::annualize_ratio`].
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
/// // Mean 0.02, standard deviation 0.01·√2.
/// let returns = Returns::new(&[0.01, 0.03], ReturnKind::Simple)?;
/// let sharpe = stats::sharpe_ratio(&returns)?;
/// assert!((sharpe - 1.414_213_562_373_095).abs() < 1e-14);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn sharpe_ratio(returns: &Returns<'_>) -> Result<f64, Error> {
    let central = Central::new(returns);
    sharpe_of(&central, SHARPE)
}

/// `r̄ / s` from the central sums, or the error naming `statistic` for a
/// constant series.
fn sharpe_of(central: &Central, statistic: &'static str) -> Result<f64, Error> {
    if central.scale > 0.0 {
        quotient(central.mean, central.std_dev(), statistic, STD_DEV)
    } else {
        Err(Error::ZeroDenominator {
            statistic,
            denominator: STD_DEV,
        })
    }
}

/// Probabilistic Sharpe ratio: the probability that the true Sharpe ratio
/// of the process behind the returns exceeds `benchmark`, from `0` to `1`.
///
/// `PSR = Φ((SR − SR*)·√(n − 1) / √(1 − g₁·SR + (g₂ + 2)/4·SR²))`, where
/// `SR` is [`sharpe_ratio`], `SR*` is `benchmark`, `n` the number of
/// returns, `g₁` the [`super::skewness`] and `g₂` the
/// [`super::excess_kurtosis`]. The source writes the kurtosis term as
/// `(γ₄ − 1)/4` with raw kurtosis `γ₄ = g₂ + 3`; it is converted here.
///
/// The radicand is `(1 − g₁·SR/2)² + (g₂ + 2 − g₁²)·SR²/4`, never negative
/// since every series has `g₂ + 2 ≥ g₁²`; it is zero only for a series of
/// two distinct values with `SR = 2/g₁`, where the ratio is not defined.
/// Accurate to the error of `SR` and the moments propagated through `Φ`,
/// whose own relative error is below `1e-14` ([`normal::cdf`]). Tests
/// (`tests/stats.rs`) check it against `tests/vectors/stats.py` within
/// `PSR_TOLERANCE`.
///
/// # Errors
///
/// - [`Error::NotFinite`] if `benchmark` is `NaN` or infinite;
/// - [`Error::ZeroDenominator`] if the series is constant, or the
///   standard error of its Sharpe ratio is zero;
/// - [`Error::Underflow`] or [`Error::Overflow`] where [`sharpe_ratio`]
///   returns them, and [`Error::Overflow`] if the variance term of its
///   standard error is not a finite `f64`.
///
/// # Units
///
/// `benchmark` is a Sharpe ratio per sampling period of the series, not an
/// annualized one; the result is a probability.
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
/// let returns = Returns::new(&[0.01, -0.004, 0.012, 0.003, -0.002, 0.008], ReturnKind::Log)?;
/// // A benchmark equal to the series' own Sharpe ratio gives exactly ½.
/// let sharpe = stats::sharpe_ratio(&returns)?;
/// let psr = stats::probabilistic_sharpe_ratio(&returns, sharpe)?;
/// assert!((psr - 0.5).abs() < 1e-16);
/// assert!(stats::probabilistic_sharpe_ratio(&returns, 0.0)? > 0.5);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn probabilistic_sharpe_ratio(returns: &Returns<'_>, benchmark: f64) -> Result<f64, Error> {
    let benchmark = error::finite(Input::BenchmarkSharpe, benchmark)?;
    let estimate = SharpeEstimate::from_returns(returns, PROBABILISTIC_SHARPE)?;
    probability_above(&estimate, benchmark, PROBABILISTIC_SHARPE)
}

/// Probabilistic Sharpe ratio of an estimate: [`probabilistic_sharpe_ratio`]
/// from a [`SharpeEstimate`], made from published figures
/// ([`SharpeEstimate::new`]) or once from a series ([`SharpeEstimate::of`])
/// and reused, for instance with [`super::deflated_sharpe_ratio`]. For the
/// estimate of a series it has the same bits as
/// [`probabilistic_sharpe_ratio`] of that series.
///
/// # Errors
///
/// - [`Error::NotFinite`] if `benchmark` is `NaN` or infinite;
/// - [`Error::ZeroDenominator`] if the standard error of the Sharpe ratio
///   is zero;
/// - [`Error::Overflow`] if the variance term of its standard error is
///   not a finite `f64`.
///
/// # Units
///
/// As [`probabilistic_sharpe_ratio`].
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, SharpeEstimate, SharpeFigures};
///
/// let estimate = SharpeEstimate::new(SharpeFigures {
///     sharpe: 0.1,
///     count: 250,
///     skewness: -0.5,
///     excess_kurtosis: 2.0,
/// })?;
/// let psr = stats::probabilistic_sharpe_ratio_of(&estimate, 0.05)?;
/// assert!(psr > 0.5 && psr < 1.0);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn probabilistic_sharpe_ratio_of(
    estimate: &SharpeEstimate,
    benchmark: f64,
) -> Result<f64, Error> {
    let benchmark = error::finite(Input::BenchmarkSharpe, benchmark)?;
    probability_above(estimate, benchmark, PROBABILISTIC_SHARPE)
}

/// A Sharpe ratio estimate with the sample statistics its standard error
/// depends on, for [`probabilistic_sharpe_ratio_of`] and
/// [`super::deflated_sharpe_ratio`], from either a series
/// ([`SharpeEstimate::of`]) or published figures ([`SharpeEstimate::new`]).
///
/// # Invariants
///
/// The figures are finite and `count ≥ 2`; the fields are private so that
/// no estimate breaks this after it is checked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SharpeEstimate {
    sharpe: f64,
    count: usize,
    skewness: f64,
    excess_kurtosis: f64,
}

/// Unvalidated figures of a Sharpe ratio estimate stated elsewhere, such
/// as a paper's or a report's, named so that no two can be swapped by
/// position; [`SharpeEstimate::new`] checks them.
///
/// Every field is required and the struct is built with a literal, so it is
/// deliberately not `#[non_exhaustive]`, as [`crate::analytic::bsm::Parameters`]
/// is not.
///
/// The figures are not checked to belong together: the moment estimators
/// of every series satisfy `g₂ + 2 ≥ g₁²`, but rounding takes the figures
/// of a series of two distinct values, which sit on that bound, below it by
/// an amount that grows with the length of the series, and bias-adjusted
/// estimators (`G₁`, `G₂`) are not bound this way at all. Figures that
/// leave no standard error are reported by the functions that use them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SharpeFigures {
    /// The Sharpe ratio, per sampling period.
    pub sharpe: f64,
    /// Number of returns it was estimated from.
    pub count: usize,
    /// Sample skewness `g₁` of the returns.
    pub skewness: f64,
    /// Sample excess kurtosis `g₂` of the returns: `0` for normal returns,
    /// the raw kurtosis less `3`.
    pub excess_kurtosis: f64,
}

impl SharpeEstimate {
    /// An estimate from stated figures.
    ///
    /// # Errors
    ///
    /// - [`Error::NotFinite`] if a figure is `NaN` or infinite;
    /// - [`Error::CountTooSmall`] if `count` is below `2`.
    pub fn new(figures: SharpeFigures) -> Result<Self, Error> {
        Ok(Self {
            sharpe: error::finite(Input::SharpeRatio, figures.sharpe)?,
            count: error::at_least(Input::ReturnCount, figures.count, MIN_RETURNS)?,
            skewness: error::finite(Input::Skewness, figures.skewness)?,
            excess_kurtosis: error::finite(Input::ExcessKurtosis, figures.excess_kurtosis)?,
        })
    }

    /// The estimate of a series: [`sharpe_ratio`], the number of returns,
    /// [`super::skewness`] and [`super::excess_kurtosis`], with the same
    /// bits as those functions give.
    ///
    /// # Errors
    ///
    /// [`Error::ZeroDenominator`], [`Error::Underflow`] or
    /// [`Error::Overflow`] where [`sharpe_ratio`] returns them.
    ///
    /// # Complexity
    ///
    /// Three passes over the series, no allocation.
    pub fn of(returns: &Returns<'_>) -> Result<Self, Error> {
        Self::from_returns(returns, SHARPE_ESTIMATE)
    }

    /// The Sharpe ratio, per sampling period.
    #[must_use]
    pub const fn sharpe(&self) -> f64 {
        self.sharpe
    }

    /// Number of returns it was estimated from, at least `2`.
    #[must_use]
    pub const fn count(&self) -> usize {
        self.count
    }

    /// Sample skewness `g₁` of the returns ([`super::skewness`]).
    #[must_use]
    pub const fn skewness(&self) -> f64 {
        self.skewness
    }

    /// Sample excess kurtosis `g₂` of the returns
    /// ([`super::excess_kurtosis`]): `0` for normal returns, the raw
    /// kurtosis less `3`.
    #[must_use]
    pub const fn excess_kurtosis(&self) -> f64 {
        self.excess_kurtosis
    }

    /// [`SharpeEstimate::of`], with errors naming `statistic`.
    fn from_returns(returns: &Returns<'_>, statistic: &'static str) -> Result<Self, Error> {
        let central = Central::new(returns);
        Ok(Self {
            sharpe: sharpe_of(&central, statistic)?,
            count: returns.values().len(),
            skewness: central.skewness(statistic)?,
            excess_kurtosis: central.excess_kurtosis(statistic)?,
        })
    }
}

/// The statistic [`SharpeEstimate::of`] names in its errors.
const SHARPE_ESTIMATE: &str = "Sharpe ratio estimate";

/// `Φ((SR − SR*)·√(n − 1) / √(1 − g₁·SR + (g₂ + 2)/4·SR²))`, or the error
/// naming `statistic` when the standard error is zero or not finite.
pub(super) fn probability_above(
    estimate: &SharpeEstimate,
    benchmark: f64,
    statistic: &'static str,
) -> Result<f64, Error> {
    let sharpe = estimate.sharpe;
    let radicand =
        1.0 - estimate.skewness * sharpe + (estimate.excess_kurtosis + 2.0) / 4.0 * sharpe * sharpe;
    // Stated figures of extreme size can overflow it, to infinity or NaN.
    if !radicand.is_finite() {
        return Err(Error::Overflow {
            quantity: "1 − g₁·SR + (g₂ + 2)/4·SR²",
        });
    }
    // `<=`, not `==`: rounding can leave a radicand that is zero in exact
    // arithmetic slightly negative.
    if radicand <= 0.0 {
        return Err(Error::ZeroDenominator {
            statistic,
            denominator: "standard error of the Sharpe ratio",
        });
    }
    let z = (sharpe - benchmark) * (count_as_f64(estimate.count) - 1.0).sqrt() / radicand.sqrt();
    Ok(normal::cdf(z))
}

/// Sortino ratio of the returns, per period: `r̄ / d`, the mean over the
/// downside deviation `d = √(Σ min(rᵢ, 0)² / n)`.
///
/// The target return is zero: with another target or a benchmark, pass
/// excess returns. Accurate to a relative error of a few `n·f64::EPSILON`
/// of `max |rᵢ| / d`. Tests (`tests/stats.rs`) check it against
/// `tests/vectors/stats.py` within `STATS_TOLERANCE`.
///
/// # Errors
///
/// - [`Error::ZeroDenominator`] if no return is below zero;
/// - [`Error::Underflow`] if the downside deviation is below the normal
///   `f64` range;
/// - [`Error::Overflow`] if the ratio is not a finite `f64`.
///
/// # Units
///
/// Per sampling period; annualize it with [`super::annualize_ratio`].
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
/// // Mean 0.01; downside deviation √(0.02² / 3).
/// let returns = Returns::new(&[0.03, -0.02, 0.02], ReturnKind::Simple)?;
/// let sortino = stats::sortino_ratio(&returns)?;
/// assert!((sortino - 0.866_025_403_784_438_6).abs() < 1e-14);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn sortino_ratio(returns: &Returns<'_>) -> Result<f64, Error> {
    let values = returns.values();
    // Scaled by the largest loss, as the moments are, so no square
    // overflows or underflows.
    let scale = values.iter().map(|&r| -r.min(0.0)).fold(0.0, f64::max);
    if scale <= 0.0 {
        return Err(Error::ZeroDenominator {
            statistic: SORTINO,
            denominator: DOWNSIDE,
        });
    }
    let squares: f64 = values
        .iter()
        .map(|&r| {
            let u = r.min(0.0) / scale;
            u * u
        })
        .sum();
    let downside = scale * (squares / count_as_f64(values.len())).sqrt();
    quotient(super::mean(returns), downside, SORTINO, DOWNSIDE)
}
