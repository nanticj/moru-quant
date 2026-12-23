//! Minimum backtest length: how many years of data a backtest needs before
//! the best of many unskilled trials stops reaching a given Sharpe ratio
//! by chance.

use crate::error::{self, Error, Input};
use crate::stats::{self, Trials};

/// The quantity [`minimum_backtest_length`] names in its errors.
const MINIMUM_BACKTEST_LENGTH: &str = "minimum backtest length";

/// Variance of a Sharpe ratio estimated from one year of data, in the
/// source's annualized units: the years `y` of a backtest divide it,
/// `Var = 1/y`.
const UNIT_VARIANCE: f64 = 1.0;

/// The minimum backtest length (MinBTL), in years: the length below which
/// the best of `trials` independent strategies with an expected
/// out-of-sample Sharpe ratio of zero is expected to show an annualized
/// in-sample Sharpe ratio of `target_sharpe` or more.
///
/// `MinBTL ≈ ((1 − γ)·Φ⁻¹(1 − 1/N) + γ·Φ⁻¹(1 − 1/(N·e)))² / E[max_N]²`
/// (D. H. Bailey, J. M. Borwein, M. López de Prado, Q. J. Zhu,
/// "Pseudo-mathematics and financial charlatanism: the effects of backtest
/// overfitting on out-of-sample performance", *Notices of the AMS* 61(5),
/// 2014, Theorem 3.1, eq. (3.2); Verified: the authors' copy of
/// 2014-04-01, <https://carmamaths.org/jon/backtest.pdf>, p. 11, read in a
/// text extraction, 2026-12-13; the AMS copy was not read), with `N`
/// the number of trials and `E[max_N]` the target. The numerator is the
/// square of [`stats::expected_maximum_sharpe`] of `N` trials of unit
/// variance, so one trial needs no length: the result is `0`.
///
/// It is a necessary condition, not a sufficient one: a longer backtest
/// may still be overfit (same page). The source assumes independent
/// trials; correlated ones make `N` larger than the independent count,
/// which asks for more years, the conservative side.
///
/// Accurate to a relative error of `1.2e-13`: squaring doubles the `5e-14`
/// of [`stats::expected_maximum_sharpe`], and the division and the square
/// add a few roundings. Tests (`tests/validate_minimum_backtest_length.rs`)
/// check it against `tests/vectors/stats.py` to that tolerance.
///
/// # Errors
///
/// - [`Error::CountTooSmall`] if `trials` is zero;
/// - [`Error::NotFinite`] or [`Error::NotPositive`] if `target_sharpe` is
///   not a finite number greater than zero;
/// - [`Error::Overflow`] or [`Error::Underflow`] if the length is not a
///   finite, normal `f64`: a target so close to zero, or so large, that
///   the years cannot be represented.
///
/// # Units
///
/// `target_sharpe` is annualized; the result is in years.
///
/// # Examples
///
/// The source's example (p. 11): with 5 years of data, no more than 45
/// independent configurations should be tried for a target of 1.
///
/// ```
/// use moru_quant::validate;
///
/// assert!(validate::minimum_backtest_length(45, 1.0)? <= 5.0);
/// assert!(validate::minimum_backtest_length(46, 1.0)? > 5.0);
/// assert_eq!(validate::minimum_backtest_length(1, 1.0)?, 0.0);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn minimum_backtest_length(trials: usize, target_sharpe: f64) -> Result<f64, Error> {
    let trials = Trials::new(trials, UNIT_VARIANCE)?;
    let target = error::positive(Input::TargetSharpe, target_sharpe)?;
    let ratio = stats::expected_maximum_sharpe(&trials) / target;
    error::scaled(ratio, ratio, MINIMUM_BACKTEST_LENGTH)
}
