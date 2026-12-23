//! Streaming indicators: state updated one observation at a time, as a
//! trading process fed by market data does: an EMA, EWMA volatility over
//! irregular time steps, the sum, mean, standard deviation and z-score of
//! the last `n` observations, and the sum and mean over a span of time.
//!
//! Each indicator is a state type with:
//!
//! - `update`, which takes one observation and returns the indicator's
//!   value: [`Rolling`] and [`EwmaVolatility`] return `None` until they
//!   have enough observations; [`Ema`] is seeded by its first observation,
//!   and [`TimeWindow`] covers the observations so far, less than its span
//!   early on;
//! - `update_all`, the slice form: the same update over a slice of
//!   observations, writing each value into a slice the caller supplies.
//!   It checks every input before it changes the state, so on an error
//!   the state is as it was. Streaming and slice forms give the same bits
//!   (R10, tested);
//! - `parts`, the state as plain values, and `from_parts`, which checks
//!   them and rebuilds the state exactly, so a caller can persist it and
//!   resume.
//!
//! Timestamps are `i64` in a unit the caller chooses (nanoseconds, seconds,
//! days), with half-lives and spans in the same unit, so differences of
//! timestamps are exact. A timestamp not later than the previous one is an
//! error. Decay over a step uses [`crate::math::elementary`], so values are the
//! same on every target.

mod ema;
mod ewma_volatility;
mod rolling;
mod time_window;

pub use ema::{Ema, EmaParts};
pub use ewma_volatility::{EwmaVolatility, EwmaVolatilityParts};
pub use rolling::{Rolling, RollingParts, RollingValue};
pub use time_window::{TimeWindow, TimeWindowParts, TimeWindowValue};

use crate::error::{self, Error, Input};

/// Largest magnitude of an observation [`Rolling`] and [`TimeWindow`]
/// accept: far beyond any price or indicator value, and small enough that
/// sums, and sums of squared deviations, over a window of any length a
/// slice can hold stay finite `f64`s.
pub const MAX_OBSERVATION: f64 = 1e100;

/// Whether `x` is a finite observation of magnitude at most
/// [`MAX_OBSERVATION`].
fn in_range(x: f64) -> bool {
    (-MAX_OBSERVATION..=MAX_OBSERVATION).contains(&x)
}

/// `x` if [`in_range`].
///
/// # Errors
///
/// [`Error::NotFinite`] or [`Error::OutOfRange`] for `input` otherwise.
fn checked_in_range(input: Input, x: f64) -> Result<f64, Error> {
    error::within(input, x, -MAX_OBSERVATION, MAX_OBSERVATION)
}

/// A count of time units as an `f64`, for decay exponents and rates.
#[expect(
    clippy::cast_precision_loss,
    reason = "exact up to 2^53 time units; above that the step rounds by a relative \
              2^-53 at most, below the error of the decay computed from it"
)]
fn time_as_f64(units: u64) -> f64 {
    units as f64
}
