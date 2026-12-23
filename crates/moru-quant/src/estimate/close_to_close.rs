//! Close-to-close volatility: the standard deviation of the log returns
//! `uᵢ = ln(Sᵢ / Sᵢ₋₁)` of a price series (J. C. Hull, *Options, Futures,
//! and Other Derivatives*, 8th ed., Pearson, 2012, §14.4, "Estimating
//! volatility from historical data", the edition the tests cite).

use super::{Mean, Welford, valid_price};
use crate::error::Error;
use crate::math;

/// Fewest prices [`Mean::Sample`] accepts: two returns, so `n − 1 > 0`.
const SAMPLE_MEAN_MIN_PRICES: usize = 3;

/// Fewest prices [`Mean::Zero`] accepts: one return, so `n > 0`.
const ZERO_MEAN_MIN_PRICES: usize = 2;

/// Close-to-close volatility of `closes`, per sampling period.
///
/// Every price in the slice is used, so a window is a subslice:
/// `close_to_close(&closes[closes.len() - (n + 1)..], mean)` estimates over
/// the last `n` returns.
///
/// - [`Mean::Sample`]: `√(Σ(uᵢ − ū)² / (n − 1))`, needs at least two
///   returns (three prices).
/// - [`Mean::Zero`]: `√(Σuᵢ² / n)`, needs at least one return (two
///   prices).
///
/// Every finite, positive series gives a finite estimate, however far apart
/// its prices. A constant series gives `0`, a valid estimate. Variance
/// accumulates by Welford's method, so a long series of nearly equal returns
/// loses no precision to the cancellation in `Σu² − n·ū²`.
///
/// Each return carries the rounding of the ratio `Sᵢ / Sᵢ₋₁`: an absolute
/// error of a few `f64::EPSILON` times the larger of `1` and `|uᵢ|`, which
/// is the input's own sensitivity (one ulp of a price moves `uᵢ` as much).
/// The estimate inherits that absolute error, plus a relative error of a
/// few `n·f64::EPSILON` from the accumulation. Its relative error is
/// therefore small for ordinary returns but grows as the estimate shrinks:
/// prices that move by about `1e-10` relative give an estimate near `1e-10`
/// with a relative error of a few `f64::EPSILON / 1e-10`, about `1e-5`.
/// Tests (`tests/estimate.rs`) check Hull's example to its printed
/// precision, exact identities within `IDENTITY_TOLERANCE` and scale
/// invariance within `SCALE_TOLERANCE`.
///
/// # Errors
///
/// - [`Error::TooFewObservations`] if `closes` is shorter than the
///   estimator needs (`required` and `actual` count prices);
/// - [`Error::InvalidPrice`] if a price is `NaN`, infinite, zero or
///   negative, with its index in `closes` (the first such price).
///
/// The length is checked first: a series too short for the estimator gives
/// [`Error::TooFewObservations`] even when it also holds an invalid price.
///
/// # Units
///
/// Prices in any one currency unit; the result is per sampling period of
/// the series, as a decimal. Annualize it with [`super::annualize`].
///
/// # Complexity
///
/// One pass over `closes`, no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::estimate::{self, Mean};
///
/// let closes = [100.0, 101.0, 99.5, 100.5, 102.0];
/// let daily = estimate::close_to_close(&closes, Mean::Sample)?;
/// let annual = estimate::annualize(daily, 252.0)?;
/// assert!(daily > 0.0 && annual > daily);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn close_to_close(closes: &[f64], mean: Mean) -> Result<f64, Error> {
    let required = match mean {
        Mean::Sample => SAMPLE_MEAN_MIN_PRICES,
        Mean::Zero => ZERO_MEAN_MIN_PRICES,
    };
    if closes.len() < required {
        return Err(Error::TooFewObservations {
            required,
            actual: closes.len(),
        });
    }
    valid_price(0, closes[0])?;
    let mut sample = Welford::default();
    let mut sum_of_squares = 0.0_f64;
    for (offset, pair) in closes.windows(2).enumerate() {
        let previous = pair[0];
        let current = valid_price(offset + 1, pair[1])?;
        let log_return = math::ln_ratio(current, previous);
        match mean {
            Mean::Sample => sample.push(log_return),
            Mean::Zero => sum_of_squares += log_return * log_return,
        }
    }
    let variance = match mean {
        Mean::Sample => sample.sample_variance(),
        Mean::Zero => sum_of_squares / math::count_as_f64(closes.len() - 1),
    };
    Ok(variance.sqrt())
}
