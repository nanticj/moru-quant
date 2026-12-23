//! Range-based volatility estimators over open / high / low / close bars:
//! Parkinson, Garman–Klass and Rogers–Satchell, each an average over the
//! bars of a per-bar estimate of the variance within the bar.
//!
//! The formulas are as printed in P. J. Kempthorne, *Case Study:
//! Estimating Historical Volatility of the S&P 500*, MIT OpenCourseWare
//! 18.642, Fall 2024, §§1.2–1.4 (Unverified: a secondary source, read
//! 2026-12-14; the original papers, cited at each function, were not
//! read). `tests/estimate_range.rs` checks them against
//! `tests/vectors/range_volatility.py`, a decimal evaluation of the same
//! formulas, within `1e-12` relative, and against GBM bars simulated with a
//! known volatility within `SIMULATED_TOLERANCE`, `0.035` relative.

use super::valid_price;
use crate::error::Error;
use crate::math;

/// `4·ln 2`, Parkinson's normalization: `E[ln²(H/L)] = 4·ln 2·σ²` for a
/// driftless Brownian motion over one unit of time.
const FOUR_LN_2: f64 = 2.772_588_722_239_781; // 4 ln 2

/// `2·ln 2 − 1`, Garman–Klass's weight on the squared open-to-close
/// return.
const TWO_LN_2_MINUS_1: f64 = 0.386_294_361_119_890_6; // 2 ln 2 − 1

/// Fewest bars the estimators of this module accept.
const MIN_BARS: usize = 1;

/// One price bar of a series: the open, high, low and close of one
/// sampling period, named so that no two can be swapped by position.
///
/// Every field is required and the struct is built with a literal, so it is
/// deliberately not `#[non_exhaustive]`, as
/// [`crate::analytic::bsm::Parameters`] is not.
///
/// # Invariants
///
/// The estimators check each bar: every price finite and positive, and
/// `low ≤ open, close ≤ high`.
///
/// # Units
///
/// Prices in any one currency unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    /// First price of the period.
    pub open: f64,
    /// Highest price of the period.
    pub high: f64,
    /// Lowest price of the period.
    pub low: f64,
    /// Last price of the period.
    pub close: f64,
}

/// Parkinson volatility of `bars`, per sampling period:
/// `√(Σ ln²(Hᵢ/Lᵢ) / (4·ln 2·n))` (M. Parkinson, *J. of Business* 53(1),
/// 1980).
///
/// Unbiased for the variance of a driftless geometric Brownian motion
/// monitored continuously; a drift, or a high and low sampled from
/// discrete trades, biases it. It uses only the high and the low, but
/// every field of every bar is checked.
///
/// Each log range carries an absolute error of a few `f64::EPSILON` times
/// the larger of `1` and itself (the input's own sensitivity), and the
/// average a relative error of a few `n·f64::EPSILON`.
///
/// # Errors
///
/// See [`garman_klass`].
///
/// # Units
///
/// As [`Bar`]; the result is per sampling period, as a decimal.
/// Annualize it with [`super::annualize`].
///
/// # Complexity
///
/// One pass over `bars`, no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::estimate::{self, Bar};
///
/// use moru_quant::math::elementary;
///
/// // One bar whose high is e^0.02 times its low: √(0.02² / (4 ln 2)).
/// let high = 100.0 * elementary::exp(0.02);
/// let bars = [Bar { open: 100.0, high, low: 100.0, close: high }];
/// let daily = estimate::parkinson(&bars)?;
/// assert!((daily - 0.012_011_224).abs() < 1e-9);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn parkinson(bars: &[Bar]) -> Result<f64, Error> {
    let sum = sum_over(bars, |bar| {
        let range = math::ln_ratio(bar.high, bar.low);
        range * range
    })?;
    Ok((sum / (FOUR_LN_2 * math::count_as_f64(bars.len()))).sqrt())
}

/// Garman–Klass volatility of `bars`, per sampling period:
/// `√((1/n)·Σ [½·ln²(Hᵢ/Lᵢ) − (2·ln 2 − 1)·ln²(Cᵢ/Oᵢ)])` (M. B. Garman,
/// M. J. Klass, *J. of Business* 53(1), 1980), the paper's practical form.
///
/// Unbiased for the variance of a driftless geometric Brownian motion
/// without opening jumps; a drift biases it. Each term is non-negative,
/// since `|ln(C/O)| ≤ ln(H/L)` in a consistent bar; as computed, the body's
/// ratio never exceeds the range's, and the gap between the weights `½`
/// and `2·ln 2 − 1 ≈ 0.386` absorbs a logarithm's rounding. Accuracy as
/// [`parkinson`].
///
/// # Errors
///
/// - [`Error::TooFewObservations`] if `bars` is empty (`required` and
///   `actual` count bars);
/// - [`Error::InvalidPrice`] if a price is `NaN`, infinite, zero or
///   negative, with the index of its bar (the first such bar, its fields
///   in the order open, high, low, close);
/// - [`Error::InconsistentBar`] if a bar's low is above its open or
///   close, or its high below one of them.
///
/// The length is checked first, then each bar in order.
///
/// # Units
///
/// As [`parkinson`].
///
/// # Complexity
///
/// One pass over `bars`, no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::estimate::{self, Bar};
///
/// let bars = [
///     Bar { open: 100.0, high: 101.5, low: 99.0, close: 100.8 },
///     Bar { open: 100.8, high: 101.0, low: 99.6, close: 99.9 },
/// ];
/// let daily = estimate::garman_klass(&bars)?;
/// assert!(daily > 0.0 && daily < 0.02);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn garman_klass(bars: &[Bar]) -> Result<f64, Error> {
    let sum = sum_over(bars, |bar| {
        let range = math::ln_ratio(bar.high, bar.low);
        // `|ln(C/O)|` as `ln(max/min)`: the rounded ratio of two prices
        // inside `[L, H]` is then at most the rounded `H/L`, so the body
        // never exceeds the range and the term stays non-negative. As
        // `ln(C/O)` with `C < O` it can round past the range in a bar a
        // few ulps wide just above `1`, where the spacing of `f64` doubles.
        let body = math::ln_ratio(bar.open.max(bar.close), bar.open.min(bar.close));
        0.5 * range * range - TWO_LN_2_MINUS_1 * body * body
    })?;
    Ok((sum / math::count_as_f64(bars.len())).sqrt())
}

/// Rogers–Satchell volatility of `bars`, per sampling period:
/// `√((1/n)·Σ [ln(Hᵢ/Cᵢ)·ln(Hᵢ/Oᵢ) + ln(Lᵢ/Cᵢ)·ln(Lᵢ/Oᵢ)])`
/// (L. C. G. Rogers, S. E. Satchell, *Annals of Applied Probability*
/// 1(4), 1991).
///
/// Unbiased for the variance of a geometric Brownian motion with any
/// drift, without opening jumps. Each term is non-negative in a consistent
/// bar. Accuracy as [`parkinson`].
///
/// # Errors
///
/// See [`garman_klass`].
///
/// # Units
///
/// As [`parkinson`].
///
/// # Complexity
///
/// One pass over `bars`, no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::estimate::{self, Bar};
///
/// let bars = [Bar { open: 100.0, high: 101.5, low: 99.0, close: 100.8 }];
/// let daily = estimate::rogers_satchell(&bars)?;
/// assert!(daily > 0.0 && daily < 0.02);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn rogers_satchell(bars: &[Bar]) -> Result<f64, Error> {
    let sum = sum_over(bars, rogers_satchell_term)?;
    Ok((sum / math::count_as_f64(bars.len())).sqrt())
}

/// Rogers–Satchell's estimate of the variance within one bar.
pub(super) fn rogers_satchell_term(bar: Bar) -> f64 {
    math::ln_ratio(bar.high, bar.close) * math::ln_ratio(bar.high, bar.open)
        + math::ln_ratio(bar.low, bar.close) * math::ln_ratio(bar.low, bar.open)
}

/// `Σ term(bar)` over `bars`, each checked by [`valid_bar`], after checking
/// that there is at least one.
fn sum_over(bars: &[Bar], term: impl Fn(Bar) -> f64) -> Result<f64, Error> {
    if bars.len() < MIN_BARS {
        return Err(Error::TooFewObservations {
            required: MIN_BARS,
            actual: bars.len(),
        });
    }
    let mut sum = 0.0;
    for (index, bar) in bars.iter().enumerate() {
        sum += term(valid_bar(index, *bar)?);
    }
    Ok(sum)
}

/// `bar`, at `index` of the series, if its prices are finite and positive
/// and `low ≤ open, close ≤ high`.
pub(super) fn valid_bar(index: usize, bar: Bar) -> Result<Bar, Error> {
    for price in [bar.open, bar.high, bar.low, bar.close] {
        valid_price(index, price)?;
    }
    let Bar {
        open,
        high,
        low,
        close,
    } = bar;
    if low > open.min(close) || high < open.max(close) {
        return Err(Error::InconsistentBar {
            index,
            open,
            high,
            low,
            close,
        });
    }
    Ok(bar)
}
