//! Deflated Sharpe ratio: the probabilistic Sharpe ratio against the Sharpe
//! ratio the best of many unskilled trials would reach by chance.

use super::sharpe::{SharpeEstimate, probability_above};
use crate::error::{self, Error, Input};
use crate::math::count_as_f64;
use crate::math::normal;
use std::f64::consts::{E, EULER_GAMMA};

/// The statistic [`deflated_sharpe_ratio`] names in its errors.
const DEFLATED_SHARPE: &str = "deflated Sharpe ratio";

/// Fewest trials: the selected strategy itself.
const MIN_TRIALS: usize = 1;

/// The trials a strategy was selected from: how many, and how much their
/// Sharpe ratios varied.
///
/// The source's `N` is the number of independent trials. Count every
/// configuration that was tried, failed ones included: correlated
/// configurations make the count larger than the independent `N`, which
/// deflates more, the conservative side, while leaving trials out deflates
/// too little.
///
/// # Invariants
///
/// `count ≥ 1` and a finite `sharpe_variance ≥ 0`; the fields are private
/// so that no value breaks this after it is checked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trials {
    count: usize,
    sharpe_variance: f64,
}

impl Trials {
    /// `count` trials whose Sharpe ratios have variance `sharpe_variance`.
    ///
    /// # Errors
    ///
    /// - [`Error::CountTooSmall`] if `count` is zero;
    /// - [`Error::NotFinite`] or [`Error::Negative`] if `sharpe_variance`
    ///   is not a finite number of zero or more.
    ///
    /// # Units
    ///
    /// `sharpe_variance` is the variance of per-period Sharpe ratios, in the
    /// sampling period of the returns: an annualized variance divided by
    /// the periods per year.
    ///
    /// No function here computes it: take the variance across the trials
    /// of their Sharpe ratios, each estimated over the same periods, at the
    /// same sampling period and over the same length as the selected
    /// strategy's [`SharpeEstimate`]. The divisor (`N` or `N − 1`) changes
    /// it by the factor `(N − 1)/N`, small for many trials; `N − 1` is the
    /// larger, so it deflates more.
    pub fn new(count: usize, sharpe_variance: f64) -> Result<Self, Error> {
        Ok(Self {
            count: error::at_least(Input::Trials, count, MIN_TRIALS)?,
            // `+ 0.0` turns an accepted `-0.0` into `+0.0`, so the variance
            // and the threshold it gives are never negative zero.
            sharpe_variance: error::non_negative(Input::SharpeVariance, sharpe_variance)? + 0.0,
        })
    }

    /// Number of trials `N`, at least `1`.
    #[must_use]
    pub const fn count(&self) -> usize {
        self.count
    }

    /// Variance `V` of the trials' Sharpe ratios, per sampling period
    /// squared, never negative.
    #[must_use]
    pub const fn sharpe_variance(&self) -> f64 {
        self.sharpe_variance
    }
}

/// The expected maximum Sharpe ratio of `N` unskilled trials,
/// `SR₀ = √V·((1 − γ)·Φ⁻¹(1 − 1/N) + γ·Φ⁻¹(1 − 1/(N·e)))`, the threshold
/// [`deflated_sharpe_ratio`] tests against; `0` for one trial, which has no
/// selection to correct for. The formula is that of the deflated Sharpe
/// ratio's source ([`deflated_sharpe_ratio`]); its worked example checks
/// it (`tests/deflated_sharpe.rs`).
///
/// `γ` is the Euler–Mascheroni constant (`std::f64::consts::EULER_GAMMA`)
/// and `Φ⁻¹` [`normal::inverse_cdf`].
/// The upper quantiles are computed as `−Φ⁻¹(1/N)` and `−Φ⁻¹(1/(N·e))`,
/// which are exact by symmetry and keep their precision for large `N`,
/// where `1 − 1/N` would round. Accurate to a relative error of `5e-14`:
/// each quantile carries the `1e-14` of [`normal::inverse_cdf`], and a few
/// roundings combine them. Tests (`tests/deflated_sharpe.rs`) check it
/// against `tests/vectors/stats.py` to that tolerance,
/// `THRESHOLD_TOLERANCE`.
///
/// # Units
///
/// Per sampling period, as `Trials::sharpe_variance` is.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, Trials};
///
/// let one = Trials::new(1, 0.002)?;
/// assert_eq!(stats::expected_maximum_sharpe(&one), 0.0);
/// let many = Trials::new(100, 0.002)?;
/// assert!((stats::expected_maximum_sharpe(&many) - 0.113_172).abs() < 1e-6);
/// # Ok::<(), moru_quant::Error>(())
/// ```
#[must_use]
pub fn expected_maximum_sharpe(trials: &Trials) -> f64 {
    if trials.count() == 1 {
        return 0.0;
    }
    // One trial returned above, so `count ≥ 2` and both probabilities lie
    // in (0, ½].
    let n = count_as_f64(trials.count());
    let lower = (1.0 - EULER_GAMMA) * normal::quantile(1.0 / n)
        + EULER_GAMMA * normal::quantile(1.0 / (n * E));
    -lower * trials.sharpe_variance().sqrt()
}

/// Deflated Sharpe ratio: the probability that the true Sharpe ratio of the
/// selected strategy exceeds what the best of `trials` would show by
/// chance, from `0` to `1`.
///
/// `DSR = PSR(SR₀)`: the probabilistic Sharpe ratio
/// ([`super::probabilistic_sharpe_ratio`]) of `estimate`, with
/// [`expected_maximum_sharpe`] of `trials` as the benchmark (D. H. Bailey,
/// M. López de Prado, "The deflated Sharpe ratio", *J. of Portfolio
/// Management* 40(5), 2014, which writes the kurtosis term with raw
/// kurtosis `γ₄ = g₂ + 3` and the square root of `T − 1`). With one trial
/// it is the probabilistic Sharpe ratio against `0`, to the bit.
///
/// Accurate to the error of the estimate's figures and of `SR₀` propagated
/// through `Φ` ([`normal::cdf`], relative error below `1e-14`). Tests
/// (`tests/deflated_sharpe.rs`) check it against the source's worked
/// example to its printed precision.
///
/// # Errors
///
/// - [`Error::ZeroDenominator`] if the standard error of the Sharpe ratio
///   is zero for the estimate's figures;
/// - [`Error::Overflow`] if its variance term is not a finite `f64`, for
///   stated figures of extreme size.
///
/// # Units
///
/// `estimate` and `trials` per sampling period of the same returns: a
/// paper's annualized Sharpe ratio is divided by `√(periods per year)` and
/// its annualized variance by the periods per year. The result is a
/// probability.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, SharpeEstimate, SharpeFigures, Trials};
///
/// // An annualized Sharpe ratio of 2.5 over 5 years of daily returns,
/// // skewness −3 and excess kurtosis 7, the best of 46 trials whose
/// // annualized Sharpe ratios have variance ½.
/// let estimate = SharpeEstimate::new(SharpeFigures {
///     sharpe: 2.5 / 250_f64.sqrt(),
///     count: 1250,
///     skewness: -3.0,
///     excess_kurtosis: 7.0,
/// })?;
/// let trials = Trials::new(46, 0.5 / 250.0)?;
/// let dsr = stats::deflated_sharpe_ratio(&estimate, &trials)?;
/// assert!((dsr - 0.9505).abs() < 5e-5);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn deflated_sharpe_ratio(estimate: &SharpeEstimate, trials: &Trials) -> Result<f64, Error> {
    probability_above(estimate, expected_maximum_sharpe(trials), DEFLATED_SHARPE)
}
