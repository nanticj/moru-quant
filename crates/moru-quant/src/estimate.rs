//! Volatility estimators over price series: close-to-close over closes,
//! and Parkinson, Garman–Klass, Rogers–Satchell and Yang–Zhang over
//! open / high / low / close [`Bar`]s.
//!
//! Estimators return the volatility **per sampling period** of the series
//! (daily closes give a daily volatility). [`annualize`] scales it by an
//! annualization basis the caller chooses: the basis depends on the market
//! (trading days, calendar days) and is never a constant here.

mod close_to_close;
mod range;
mod yang_zhang;

pub use close_to_close::close_to_close;
pub use range::{Bar, garman_klass, parkinson, rogers_satchell};
pub use yang_zhang::yang_zhang;

use crate::error::{self, Error, Input};

/// How an estimator treats the mean of the log returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Mean {
    /// Subtract the sample mean and divide by `n − 1` (Bessel's
    /// correction): the unbiased sample variance; the volatility, its
    /// square root, is still biased low.
    Sample,
    /// Assume a zero mean and divide by `n`: the usual choice for short
    /// sampling periods, where the drift is negligible next to the noise.
    Zero,
}

/// The quantity [`annualize`] names in its errors.
const ANNUALIZED: &str = "volatility·√periods_per_year";

/// Annualizes a per-period volatility: `sigma·√periods_per_year`.
///
/// A correctly rounded square root and one multiplication: relative error
/// at most `2·f64::EPSILON`. A non-zero `sigma` whose result falls below
/// the normal `f64` range, zero included, where that bound fails, is an
/// error; a zero `sigma` gives an exact zero. Tests (`tests/estimate.rs`)
/// check Hull's example to its printed precision.
///
/// # Errors
///
/// - [`Error::NotFinite`] if either input is `NaN` or infinite;
/// - [`Error::Negative`] if `sigma` is negative;
/// - [`Error::NotPositive`] if `periods_per_year` is zero or negative;
/// - [`Error::Overflow`] if the result is not a finite `f64`;
/// - [`Error::Underflow`] if `sigma` is non-zero but the result is below
///   `f64::MIN_POSITIVE`, zero included.
///
/// # Units
///
/// `sigma` per sampling period, as a decimal; `periods_per_year` the number
/// of sampling periods in one year (for example 252 trading days or 365
/// calendar days). The result is per year.
///
/// # Examples
///
/// ```
/// use moru_quant::estimate;
///
/// // A daily volatility of 1 % over a 252-trading-day year; closed form
/// // 0.01·√252.
/// let annual = estimate::annualize(0.01, 252.0)?;
/// assert!((annual - 0.158_745).abs() < 5e-7);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn annualize(sigma: f64, periods_per_year: f64) -> Result<f64, Error> {
    // `−0.0` passes the non-negative check; `abs` makes it `+0.0`, so the
    // result never carries a negative sign.
    let sigma = error::non_negative(Input::Volatility, sigma)?.abs();
    let periods_per_year = error::positive(Input::PeriodsPerYear, periods_per_year)?;
    error::scaled(sigma, periods_per_year.sqrt(), ANNUALIZED)
}

/// Running mean and sum of squared deviations of a series, by Welford's
/// update: one pass, without the cancellation of `Σx² − n·x̄²` when the
/// mean is large next to the spread.
#[derive(Debug, Clone, Copy, Default)]
struct Welford {
    count: f64,
    mean: f64,
    squared_deviations: f64,
}

impl Welford {
    fn push(&mut self, x: f64) {
        self.count += 1.0;
        let deviation = x - self.mean;
        self.mean += deviation / self.count;
        self.squared_deviations += deviation * (x - self.mean);
    }

    /// The sample variance, `Σ(x − x̄)² / (n − 1)`, for at least two values.
    fn sample_variance(&self) -> f64 {
        self.squared_deviations / (self.count - 1.0)
    }
}

/// `value`, the price at `index` of the series, if it is finite and greater
/// than zero.
fn valid_price(index: usize, value: f64) -> Result<f64, Error> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(Error::InvalidPrice { index, value })
    }
}
