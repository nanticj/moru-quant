//! Statistics of return series: moments, Sharpe, probabilistic and
//! deflated Sharpe and Sortino ratios, drawdown, Calmar ratio, hit rate;
//! and of several series together: sample and exponentially weighted
//! covariance and correlation matrices, Ledoit–Wolf shrinkage; historical
//! and Cornish–Fisher value at risk and expected shortfall;
//! inverse-volatility, equal-risk-contribution and hierarchical-risk-parity
//! weights from a [`CovarianceMatrix`]; volatility-targeting leverage.
//!
//! A series is validated once into [`Returns`], which states whether its
//! values are simple or log returns ([`ReturnKind`]); every statistic then
//! takes it by reference without checking its values again, and still
//! returns an error where the series leaves it undefined (a constant
//! series has no Sharpe ratio: [`Error::ZeroDenominator`]). A matrix of
//! several series takes a slice of [`Returns`] of one length (a panel, one
//! series per asset) and writes `k × k` values, row-major, into a buffer
//! the caller supplies.
//!
//! Every statistic is **per sampling period** of the series, as the
//! caller's data is (daily returns give a daily Sharpe ratio), except the
//! Calmar ratio, which is defined on annual growth and takes the
//! annualization basis as an argument. [`annualize_mean`] and
//! [`annualize_ratio`] scale a per-period statistic by a basis the caller
//! chooses: the basis depends on the market and is never a constant here.
//! A standard deviation annualizes like a volatility,
//! [`crate::estimate::annualize`].
//!
//! The ratios divide by a mean or a dispersion of the series as it is
//! passed: a caller with a risk-free rate or a benchmark passes excess
//! returns. A statistic that divides by a quantity that is zero for the
//! series (the standard deviation of a constant series) returns
//! [`Error::ZeroDenominator`] rather than an infinity or a `NaN`; one whose
//! denominator is non-zero but below the normal `f64` range returns
//! [`Error::Underflow`], and one whose result is too large for an `f64`
//! [`Error::Overflow`].
//!
//! Sources: each is Unverified (from memory of the publication, not
//! rechecked, 2026-12-13) unless its entry says when it was read. Each
//! formula is also stated at its function, and the tests check it against
//! an independent script
//! (`tests/vectors/stats.py` and the other generators under
//! `tests/vectors/`):
//!
//! - Sharpe ratio: W. F. Sharpe, "The Sharpe ratio", *J. of Portfolio
//!   Management* 21(1), 1994;
//! - probabilistic Sharpe ratio: D. H. Bailey, M. López de Prado, "The
//!   Sharpe ratio efficient frontier", *J. of Risk* 15(2), 2012;
//! - deflated Sharpe ratio: D. H. Bailey, M. López de Prado, "The deflated
//!   Sharpe ratio: correcting for selection bias, backtest overfitting and
//!   non-normality", *J. of Portfolio Management* 40(5), 2014 (the
//!   version of 2014-07-31 read for its worked example, 2026-12-13);
//! - Sortino ratio: F. A. Sortino, L. N. Price, "Performance measurement in
//!   a downside risk framework", *J. of Investing* 3(3), 1994;
//! - Calmar ratio: T. W. Young, "Calmar ratio: a smoother tool", *Futures*
//!   20(1), 1991;
//! - skewness and excess kurtosis as the moment estimators `g₁` and `g₂`:
//!   D. N. Joanes, C. A. Gill, "Comparing measures of sample skewness and
//!   kurtosis", *J. of the Royal Statistical Society D* 47(1), 1998;
//! - exponentially weighted covariance and correlation: J.P. Morgan/Reuters,
//!   *RiskMetrics — Technical Document*, 4th ed., 1996, §5.2.1 (read
//!   2026-12-14; its Table 5.3 is also a test reference,
//!   `tests/stats_covariance.rs`);
//! - Ledoit–Wolf shrinkage: O. Ledoit, M. Wolf, "A well-conditioned
//!   estimator for large-dimensional covariance matrices", *J. of
//!   Multivariate Analysis* 88(2), 2004 (read 2026-12-14);
//! - value at risk and expected shortfall: C. Acerbi, D. Tasche, "On the
//!   coherence of expected shortfall", *J. of Banking & Finance* 26(7),
//!   2002 (arXiv:cond-mat/0104295v5, read 2026-12-14);
//! - Cornish–Fisher value at risk and expected shortfall: K. Boudt,
//!   B. Peterson, C. Croux, "Estimation and decomposition of downside risk
//!   for portfolios with non-normal returns", *J. of Risk* 11(2), 2008/09
//!   (read 2026-12-15; its Table 1 is also a test reference);
//! - equal-risk-contribution weights: T. Griveau-Billion, J.-C. Richard,
//!   T. Roncalli, "A fast algorithm for computing high-dimensional risk
//!   parity portfolios", 2013 (arXiv:1311.4057v1, read 2026-12-14);
//! - hierarchical-risk-parity weights: M. López de Prado, "Building
//!   diversified portfolios that outperform out-of-sample", 2016 (SSRN
//!   2708678, read 2026-12-14);
//! - volatility targeting: its plain definition, target over estimated
//!   volatility, with no paper; the volatility is RiskMetrics' EWMA.

mod cornish_fisher;
mod covariance;
mod covariance_matrix;
mod deflated;
mod drawdown;
mod hrp;
mod moments;
mod returns;
mod sharpe;
mod shrinkage;
mod tail_risk;
mod volatility_target;
mod weights;

pub use cornish_fisher::cornish_fisher_tail_risk;
pub use covariance::{correlation, covariance, ewma_correlation, ewma_covariance};
pub use covariance_matrix::{CovarianceMatrix, MAX_COVARIANCE, SEMIDEFINITE_TOLERANCE};
pub use deflated::{Trials, deflated_sharpe_ratio, expected_maximum_sharpe};
pub use drawdown::{Drawdown, calmar_ratio, drawdown};
pub use hrp::hierarchical_risk_parity;
pub use moments::{excess_kurtosis, hit_rate, mean, skewness, std_dev};
pub use returns::{MAX_RETURN, ReturnKind, Returns};
pub use sharpe::{
    SharpeEstimate, SharpeFigures, probabilistic_sharpe_ratio, probabilistic_sharpe_ratio_of,
    sharpe_ratio, sortino_ratio,
};
pub use shrinkage::ledoit_wolf;
pub use tail_risk::{TAIL_SNAP, TailRisk, historical_tail_risk};
pub use volatility_target::{VolatilityTarget, volatility_target_leverage};
pub use weights::{
    DEFAULT_ERC_MAX_SWEEPS, ERC_TOLERANCE, equal_risk_contribution, inverse_volatility,
};

use crate::error::{self, Error, Input};

/// The quantity [`annualize_mean`] names in its errors.
const ANNUALIZED_MEAN: &str = "mean·periods_per_year";

/// The quantity [`annualize_ratio`] names in its errors.
const ANNUALIZED_RATIO: &str = "ratio·√periods_per_year";

/// Annualizes a per-period mean return: `mean·periods_per_year`.
///
/// One multiplication: relative error at most `f64::EPSILON / 2`. This is
/// the arithmetic annualization; compound growth is in [`calmar_ratio`].
/// Tests (`tests/stats.rs`) check it against the exact product within
/// `1e-16`.
///
/// # Errors
///
/// - [`Error::NotFinite`] if either input is `NaN` or infinite;
/// - [`Error::NotPositive`] if `periods_per_year` is zero or negative;
/// - [`Error::Overflow`] if the result is not a finite `f64`;
/// - [`Error::Underflow`] if `mean` is non-zero but the result is below
///   `f64::MIN_POSITIVE` in magnitude, zero included.
///
/// # Units
///
/// `mean` per sampling period, as a decimal; `periods_per_year` the number
/// of sampling periods in one year. The result is per year.
///
/// # Examples
///
/// ```
/// use moru_quant::stats;
///
/// // 0.1 % a day over a 252-trading-day year.
/// let annual = stats::annualize_mean(0.001, 252.0)?;
/// assert!((annual - 0.252).abs() < 1e-15);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn annualize_mean(mean: f64, periods_per_year: f64) -> Result<f64, Error> {
    let mean = error::finite(Input::MeanReturn, mean)?;
    let periods_per_year = error::positive(Input::PeriodsPerYear, periods_per_year)?;
    error::scaled(mean, periods_per_year, ANNUALIZED_MEAN)
}

/// Annualizes a per-period Sharpe or Sortino ratio:
/// `ratio·√periods_per_year`.
///
/// Exact for log returns independent and identically distributed across
/// periods, which add up over a year; for simple returns, which compound,
/// and for dependent returns it is the usual approximation. A correctly
/// rounded square root and one multiplication: relative error at most
/// `f64::EPSILON`. Tests (`tests/stats.rs`) check it against a closed form
/// within `1e-16`.
///
/// # Errors
///
/// - [`Error::NotFinite`] if either input is `NaN` or infinite;
/// - [`Error::NotPositive`] if `periods_per_year` is zero or negative;
/// - [`Error::Overflow`] if the result is not a finite `f64`;
/// - [`Error::Underflow`] if `ratio` is non-zero but the result is below
///   `f64::MIN_POSITIVE` in magnitude, zero included.
///
/// # Units
///
/// `ratio` per sampling period; `periods_per_year` the number of sampling
/// periods in one year. The result is per year.
///
/// # Examples
///
/// ```
/// use moru_quant::stats;
///
/// // A daily Sharpe ratio of 0.1 over a 252-trading-day year; closed form
/// // 0.1·√252.
/// let annual = stats::annualize_ratio(0.1, 252.0)?;
/// assert!((annual - 1.587_451).abs() < 5e-7);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn annualize_ratio(ratio: f64, periods_per_year: f64) -> Result<f64, Error> {
    let ratio = error::finite(Input::Ratio, ratio)?;
    let periods_per_year = error::positive(Input::PeriodsPerYear, periods_per_year)?;
    error::scaled(ratio, periods_per_year.sqrt(), ANNUALIZED_RATIO)
}

/// `numerator / denominator` for a statistic whose `denominator` is known to
/// be non-zero: [`Error::Underflow`] if the denominator has fallen below the
/// normal `f64` range, where it has lost precision, and [`Error::Overflow`]
/// if the quotient is not finite.
fn quotient(
    numerator: f64,
    denominator: f64,
    statistic: &'static str,
    denominator_name: &'static str,
) -> Result<f64, Error> {
    if !denominator.is_normal() {
        return Err(Error::Underflow {
            quantity: denominator_name,
        });
    }
    let value = numerator / denominator;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::Overflow {
            quantity: statistic,
        })
    }
}
