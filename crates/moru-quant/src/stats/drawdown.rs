//! Maximum drawdown, its duration, and the Calmar ratio.
//!
//! Equity starts at `1` before the first return and is tracked as its
//! logarithm, `Lᵢ = Lᵢ₋₁ + ln(1 + rᵢ)` for simple returns and
//! `Lᵢ = Lᵢ₋₁ + rᵢ` for log returns, so a long series neither overflows
//! nor underflows. The drawdown at `i` is `1 − exp(Lᵢ − maxⱼ≤ᵢ Lⱼ)`.

use super::{ReturnKind, Returns, quotient};
use crate::error::{self, Error, Input};
use crate::math::count_as_f64;
use crate::math::elementary;

/// The statistic [`calmar_ratio`] names in its errors.
const CALMAR: &str = "Calmar ratio";

/// The denominator of [`calmar_ratio`], as its errors name it.
const MAX_DRAWDOWN: &str = "maximum drawdown";

/// Drawdown of an equity curve built from a return series.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Drawdown {
    /// Largest fall from a running peak, as a fraction of the peak, from
    /// `0` (the curve never falls) to `1` (everything lost).
    pub max: f64,
    /// Longest run of consecutive periods that end below the running peak,
    /// counted in returns. A run still open at the end of the series counts
    /// up to its last return.
    pub max_duration: usize,
}

/// Maximum drawdown of the equity curve the returns compound into, and
/// the longest time spent below a peak.
///
/// The curve starts at `1` before the first return, so a first return
/// below zero is already a drawdown. A period whose equity equals the
/// running peak ends a run: it is a new peak. `max` is `0` exactly, and
/// `max_duration` `0`, for a curve that never falls.
///
/// Each simple return adds the rounding of `ln(1 + rᵢ)` (below 1 ulp,
/// [`elementary::ln_1p`]) to the log equity, so `max` carries an absolute
/// error of a few `n·f64::EPSILON` times the largest log equity reached.
/// A peak and a later equity that differ by less than that error may be
/// ordered either way, which changes `max_duration` only for curves that
/// return to a peak within rounding. Tests (`tests/stats.rs`) check both
/// fields against `tests/vectors/stats.py`, `max` within
/// `STATS_TOLERANCE`.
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
/// // 1 → 1.1 → 0.88 → 0.968 → 1.0648: the fall from 1.1 to 0.88 is 20 %,
/// // and equity stays below 1.1 for the last three periods.
/// let returns = Returns::new(&[0.1, -0.2, 0.1, 0.1], ReturnKind::Simple)?;
/// let drawdown = stats::drawdown(&returns);
/// assert!((drawdown.max - 0.2).abs() < 1e-15);
/// assert_eq!(drawdown.max_duration, 3);
/// # Ok::<(), moru_quant::Error>(())
/// ```
#[must_use]
pub fn drawdown(returns: &Returns<'_>) -> Drawdown {
    drawdown_with_growth(returns).0
}

/// The drawdown and the final log equity `Lₙ`.
fn drawdown_with_growth(returns: &Returns<'_>) -> (Drawdown, f64) {
    let mut log_equity = 0.0_f64;
    let mut peak = 0.0_f64;
    let mut deepest = 0.0_f64;
    let mut run = 0_usize;
    let mut longest = 0_usize;
    for &r in returns.values() {
        log_equity += match returns.kind() {
            // A return of −1 gives −∞: equity is gone, and every later sum
            // stays −∞, a drawdown of exactly 1.
            ReturnKind::Simple => elementary::ln_1p(r),
            ReturnKind::Log => r,
        };
        if log_equity >= peak {
            peak = log_equity;
            run = 0;
        } else {
            run += 1;
            longest = longest.max(run);
            deepest = deepest.min(log_equity - peak);
        }
    }
    // `0.0 −`, not negation: a curve that never falls gives `+0.0`.
    let max = 0.0 - elementary::exp_m1(deepest);
    (
        Drawdown {
            max,
            max_duration: longest,
        },
        log_equity,
    )
}

/// Calmar ratio: compound annual growth over the maximum drawdown,
/// `CAGR / max`, with `CAGR = exp(periods_per_year·Lₙ / n) − 1` and `Lₙ`
/// the final log equity.
///
/// Unlike the other statistics of [`crate::stats`], the Calmar ratio is
/// defined on annual growth, so it takes the annualization basis; the
/// span it covers (the source uses 36 months) is the series passed.
/// Accurate to the errors of `Lₙ` and `max` (see [`drawdown`]) and of one
/// [`elementary::exp_m1`]. Tests (`tests/stats.rs`) check it against
/// `tests/vectors/stats.py` within `STATS_TOLERANCE`.
///
/// # Errors
///
/// - [`Error::NotFinite`] if `periods_per_year` is `NaN` or infinite;
/// - [`Error::NotPositive`] if `periods_per_year` is zero or negative;
/// - [`Error::ZeroDenominator`] if the equity curve never falls;
/// - [`Error::Underflow`] if the maximum drawdown is below the normal
///   `f64` range;
/// - [`Error::Overflow`] if the compound annual growth or the ratio is not
///   a finite `f64`.
///
/// # Units
///
/// `periods_per_year` the number of sampling periods of the series in one
/// year; the result is a ratio of annual growth to a fraction of equity.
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
/// // Four quarters that end at 1.0648 with a 20 % drawdown: the annual
/// // growth is 6.48 %, so the ratio is 0.0648 / 0.2.
/// let returns = Returns::new(&[0.1, -0.2, 0.1, 0.1], ReturnKind::Simple)?;
/// let calmar = stats::calmar_ratio(&returns, 4.0)?;
/// assert!((calmar - 0.324).abs() < 1e-14);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn calmar_ratio(returns: &Returns<'_>, periods_per_year: f64) -> Result<f64, Error> {
    let periods_per_year = error::positive(Input::PeriodsPerYear, periods_per_year)?;
    let (drawdown, log_equity) = drawdown_with_growth(returns);
    if drawdown.max <= 0.0 {
        return Err(Error::ZeroDenominator {
            statistic: CALMAR,
            denominator: MAX_DRAWDOWN,
        });
    }
    let growth = log_equity / count_as_f64(returns.values().len()) * periods_per_year;
    let annual = elementary::exp_m1(growth);
    if !annual.is_finite() {
        return Err(Error::Overflow {
            quantity: "compound annual growth rate",
        });
    }
    quotient(annual, drawdown.max, CALMAR, MAX_DRAWDOWN)
}
