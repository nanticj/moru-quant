//! EWMA volatility of a price stream over irregular time steps.

use std::f64::consts::LN_2;
use std::num::NonZeroU64;

use super::time_as_f64;
use crate::error::{self, Error, Input};
use crate::math::{self, elementary};

/// Exponentially weighted volatility of a price stream whose observations
/// arrive at irregular times, per square root of the caller's time unit.
///
/// Each price after the first gives a log return `r = ln(Pₜ / Pₜ₋₁)` over
/// the step `Δt = t − tₜ₋₁` and a variance rate `r² / Δt`, so a return over
/// a longer step counts for its length. The variance follows
/// `vₜ = 2^(−Δt / h)·vₜ₋₁ + w·r² / Δt` with the weight `w = 1 − 2^(−Δt / h)`
/// for half-life `h`: an observation's weight halves every `h` time units,
/// whatever the steps between observations. The first return seeds the
/// variance. The mean return is taken as zero (RiskMetrics' convention:
/// J.P. Morgan/Reuters, *RiskMetrics — Technical Document*, 4th ed., 1996,
/// §5.2.1; Verified: read 2026-12-14).
///
/// With equal steps of `1`, this is the evenly spaced EWMA of squared
/// returns with decay `λ = 2^(−1/h)`; a decay `λ` per step, as
/// [`crate::stats::ewma_covariance`] and
/// [`crate::stats::volatility_target_leverage`] take it, is the half-life
/// `h = ln 2 / −ln λ` steps. RiskMetrics' daily `λ = 0.94` is
/// `h ≈ 11.2` days, not a whole number: in hours, `h = 269` gives
/// `λ ≈ 0.94003` per 24 hours. A constant price gives `0`. The
/// value is the square root of the variance, per `√unit`: annualize it
/// with [`crate::estimate::annualize`] and the number of time units in a
/// year.
///
/// Each return carries the absolute error of `ln(Pₜ / Pₜ₋₁)`, a few
/// `f64::EPSILON` (as in [`crate::estimate::close_to_close`]), which is the
/// input's own sensitivity; it enters the variance as an absolute error of
/// a few `f64::EPSILON·|r| / Δt`. The weight is computed as
/// `−expm1(−ln 2·Δt / h)` and the decay `2^(−Δt / h)` as `exp(−ln 2·Δt / h)`,
/// each accurate where it is small, and the update is the convex
/// combination `decay·vₜ₋₁ + weight·r² / Δt` of non-negative terms, so each
/// adds a relative error of a few `f64::EPSILON` and earlier errors decay
/// with the weights (Inferred: from the form). With steps much shorter than
/// the half-life, the per-step errors can add up to a relative
/// `f64::EPSILON / w` at worst, about `f64::EPSILON·h / (ln 2·Δt)`
/// (Inferred). The decay of a long step is a power of two that can leave
/// the `f64` range: after a gap of about a thousand half-lives the
/// variance underflows, gradually and then to `0`, and the volatility
/// reads `0` where the exact value is a tiny positive number (Unverified:
/// an audit probe gave `0` for an exact `6.2e-166` at a half-life of
/// `2^40` and a gap of `2^50`, 2026-12-23). Tests (`tests/stream.rs`)
/// check it against `tests/vectors/stream.py` within `EWMA_TOLERANCE` and
/// that return error, on series of at most 300 returns.
///
/// # Units
///
/// Times and the half-life in the caller's time unit; prices in any unit,
/// since only their ratios enter; the volatility per square root of the
/// time unit, and the variance of [`EwmaVolatilityParts`] per time unit.
///
/// # Examples
///
/// ```
/// use std::num::NonZeroU64;
///
/// use moru_quant::stream::EwmaVolatility;
///
/// let half_life = NonZeroU64::new(10).ok_or("zero half-life")?;
/// let mut volatility = EwmaVolatility::new(half_life);
/// assert_eq!(volatility.update(0, 100.0)?, None);
/// // ln(101/100)² over 4 units seeds the variance: √(r²/4) = r/2.
/// let first = volatility.update(4, 101.0)?.ok_or("no value")?;
/// assert!((first - 0.004_975_165_4).abs() < 1e-10);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EwmaVolatility {
    half_life: NonZeroU64,
    last: Option<(i64, f64)>,
    variance: Option<f64>,
}

/// The state of an [`EwmaVolatility`] after its first observation, as
/// plain values.
///
/// Every field is required and the struct is built with a literal when a
/// state is restored, so it is deliberately not `#[non_exhaustive]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EwmaVolatilityParts {
    /// Half-life of an observation's weight, in time units.
    pub half_life: NonZeroU64,
    /// Timestamp of the last observation.
    pub last_time: i64,
    /// The last price.
    pub last_price: f64,
    /// The variance rate, per time unit, or `None` before the second
    /// observation.
    pub variance: Option<f64>,
}

impl EwmaVolatility {
    /// A volatility whose observations' weights halve every `half_life`
    /// time units, before any observation.
    #[must_use]
    pub fn new(half_life: NonZeroU64) -> Self {
        Self {
            half_life,
            last: None,
            variance: None,
        }
    }

    /// Adds the price observed at `time` and returns the volatility, or
    /// `None` for the first observation, which has no return yet.
    ///
    /// # Errors
    ///
    /// - [`Error::NotFinite`] or [`Error::NotPositive`] if `price` is not a
    ///   finite number greater than zero;
    /// - [`Error::TimeNotIncreasing`] if `time` is not later than the
    ///   previous observation's: two prices at one time have no step to
    ///   divide their return by.
    ///
    /// On an error the state is unchanged.
    pub fn update(&mut self, time: i64, price: f64) -> Result<Option<f64>, Error> {
        let price = error::positive(Input::Price, price)?;
        self.check_time(time)?;
        Ok(self.step(time, price))
    }

    /// Adds every observation in order, writing the volatility after each
    /// into `out`: the same bits as calling [`EwmaVolatility::update`] on
    /// each.
    ///
    /// # Errors
    ///
    /// - [`Error::LengthMismatch`] if `prices` or `out` is not as long as
    ///   `times`;
    /// - [`Error::InvalidPrice`] with the index of the first price that is
    ///   not a finite number greater than zero;
    /// - [`Error::TimeNotIncreasing`] for the first timestamp not later
    ///   than the one before it (the state's last, for the first); the
    ///   error names the two timestamps, not an index.
    ///
    /// In this order: every price is checked before any timestamp, so a
    /// bad price is reported even after an out-of-order timestamp.
    ///
    /// Inputs are checked before the state changes: on an error the state
    /// is unchanged and `out` is not written.
    ///
    /// # Complexity
    ///
    /// Two passes over the inputs, no allocation.
    pub fn update_all(
        &mut self,
        times: &[i64],
        prices: &[f64],
        out: &mut [Option<f64>],
    ) -> Result<(), Error> {
        error::same_length(&[times.len(), prices.len(), out.len()])?;
        if let Some((index, &value)) = prices
            .iter()
            .enumerate()
            .find(|&(_, &p)| !(p.is_finite() && p > 0.0))
        {
            return Err(Error::InvalidPrice { index, value });
        }
        let mut previous = self.last.map(|(t, _)| t);
        for &time in times {
            if let Some(previous) = previous
                && time <= previous
            {
                return Err(Error::TimeNotIncreasing { previous, time });
            }
            previous = Some(time);
        }
        for ((slot, &time), &price) in out.iter_mut().zip(times).zip(prices) {
            *slot = self.step(time, price);
        }
        Ok(())
    }

    /// The current volatility, or `None` before the second observation.
    #[must_use]
    pub fn value(&self) -> Option<f64> {
        self.variance.map(f64::sqrt)
    }

    /// The state, or `None` before the first observation (rebuild that
    /// state with [`EwmaVolatility::new`]).
    #[must_use]
    pub fn parts(&self) -> Option<EwmaVolatilityParts> {
        self.last.map(|(time, price)| EwmaVolatilityParts {
            half_life: self.half_life,
            last_time: time,
            last_price: price,
            variance: self.variance,
        })
    }

    /// Rebuilds the state [`EwmaVolatility::parts`] read out; continuing
    /// from it gives the same bits as the original.
    ///
    /// # Errors
    ///
    /// - [`Error::NotFinite`] or [`Error::NotPositive`] if the last price
    ///   is not a finite number greater than zero;
    /// - [`Error::NotFinite`] or [`Error::Negative`] if the variance is
    ///   not a finite number of zero or more.
    pub fn from_parts(parts: EwmaVolatilityParts) -> Result<Self, Error> {
        let price = error::positive(Input::Price, parts.last_price)?;
        let variance = parts
            .variance
            // `abs`: `−0.0` passes the check, and would read out as a
            // volatility of `−0.0`.
            .map(|v| error::non_negative(Input::Variance, v).map(f64::abs))
            .transpose()?;
        Ok(Self {
            half_life: parts.half_life,
            last: Some((parts.last_time, price)),
            variance,
        })
    }

    /// [`Error::TimeNotIncreasing`] unless `time` is later than the last
    /// observation's.
    fn check_time(&self, time: i64) -> Result<(), Error> {
        match self.last {
            Some((previous, _)) if time <= previous => {
                Err(Error::TimeNotIncreasing { previous, time })
            }
            _ => Ok(()),
        }
    }

    /// One step with a valid price at a time later than the last.
    fn step(&mut self, time: i64, price: f64) -> Option<f64> {
        let (previous_time, previous_price) = self.last.replace((time, price))?;
        // `abs_diff`: exact for any two `i64`, where `time − previous`
        // could overflow.
        let step = time_as_f64(time.abs_diff(previous_time));
        let log_return = math::ln_ratio(price, previous_price);
        let rate = log_return * log_return / step;
        let exponent = -LN_2 * step / time_as_f64(self.half_life.get());
        let variance = match self.variance {
            None => rate,
            // The convex form, each weight computed directly: with
            // `previous + w·(rate − previous)`, a weight that rounds to 1
            // after a long gap leaves an absolute error of about
            // `f64::EPSILON·previous`, which swamps a much smaller rate.
            Some(previous) => {
                elementary::exp(exponent) * previous - elementary::exp_m1(exponent) * rate
            }
        };
        self.variance = Some(variance);
        Some(variance.sqrt())
    }
}
