//! Yang–Zhang volatility: a weighted sum of the overnight, open-to-close
//! and Rogers–Satchell variances, independent of the drift and of opening
//! jumps (D. Yang, Q. Zhang, *J. of Business* 73(3), 2000).
//!
//! The formula is as printed in P. J. Kempthorne, *Case Study: Estimating
//! Historical Volatility of the S&P 500*, MIT OpenCourseWare 18.642, Fall
//! 2024, §1.6 (Unverified: a secondary source, read 2026-12-14; the paper
//! was not read). `tests/estimate_range.rs` checks it against
//! `tests/vectors/range_volatility.py`, a decimal evaluation of the same
//! formula, within `1e-12` relative, and against GBM bars simulated with a
//! known volatility within `SIMULATED_TOLERANCE`, `0.035` relative.

use super::range::{rogers_satchell_term, valid_bar};
use super::{Bar, Welford};
use crate::error::Error;
use crate::math;

/// Yang–Zhang's `α`, from which the weight `k` follows; `1.34` is the
/// value the source prints as the default, chosen in the paper to
/// minimize the estimator's variance.
const ALPHA: f64 = 1.34;

/// Fewest bars [`yang_zhang`] accepts: the first supplies the previous
/// close of the second, and two periods give the sample variances their
/// `n − 1 > 0`.
const MIN_BARS: usize = 3;

/// Yang–Zhang volatility of `bars`, per sampling period.
///
/// `bars` are oldest first: the first bar supplies only its close, the
/// previous close of the second; each later bar `i` gives one
/// period, `n` in all, with the overnight return `oᵢ = ln(Oᵢ/Cᵢ₋₁)`, the
/// open-to-close return `cᵢ = ln(Cᵢ/Oᵢ)` and the Rogers–Satchell term
/// `rsᵢ` of [`super::rogers_satchell`]:
///
/// ```text
/// σ² = V(o) + k·V(c) + (1 − k)·(1/n)·Σ rsᵢ,   k = (α − 1) / (α + (n + 1)/(n − 1))
/// ```
///
/// with `V` the sample variance (`n − 1`) and `α = 1.34`. It estimates the
/// variance from one close to the next, overnight jump included; the
/// variance is unbiased for a geometric Brownian motion with any drift,
/// and its square root, the volatility returned, is biased low, as every
/// square root of an unbiased variance is.
///
/// Each log return carries an absolute error of a few `f64::EPSILON`
/// times the larger of `1` and itself, and the variances a relative error
/// of a few `n·f64::EPSILON`; the sample variances accumulate by Welford's
/// method, as in [`super::close_to_close`].
///
/// # Errors
///
/// - [`Error::TooFewObservations`] if `bars` has fewer than three bars
///   (`required` and `actual` count bars);
/// - [`Error::InvalidPrice`] and [`Error::InconsistentBar`] as for
///   [`super::garman_klass`]; every field of the first bar is checked too.
///
/// The length is checked first, then each bar in order.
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
/// let bars = [
///     Bar { open: 99.5, high: 100.4, low: 99.2, close: 100.0 },
///     Bar { open: 100.3, high: 101.5, low: 99.8, close: 100.8 },
///     Bar { open: 100.6, high: 101.0, low: 99.6, close: 99.9 },
/// ];
/// let daily = estimate::yang_zhang(&bars)?;
/// assert!(daily > 0.0 && daily < 0.02);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn yang_zhang(bars: &[Bar]) -> Result<f64, Error> {
    if bars.len() < MIN_BARS {
        return Err(Error::TooFewObservations {
            required: MIN_BARS,
            actual: bars.len(),
        });
    }
    let mut previous_close = valid_bar(0, bars[0])?.close;
    let (mut overnight, mut open_to_close) = (Welford::default(), Welford::default());
    let mut rogers_satchell = 0.0;
    for (offset, bar) in bars[1..].iter().enumerate() {
        let bar = valid_bar(offset + 1, *bar)?;
        overnight.push(math::ln_ratio(bar.open, previous_close));
        open_to_close.push(math::ln_ratio(bar.close, bar.open));
        rogers_satchell += rogers_satchell_term(bar);
        previous_close = bar.close;
    }
    let periods = math::count_as_f64(bars.len() - 1);
    let weight = (ALPHA - 1.0) / (ALPHA + (periods + 1.0) / (periods - 1.0));
    let variance = overnight.sample_variance()
        + weight * open_to_close.sample_variance()
        + (1.0 - weight) * rogers_satchell / periods;
    Ok(variance.sqrt())
}
