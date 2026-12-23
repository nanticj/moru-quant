//! Forward price of an underlying with a continuously compounded cost of
//! carry `b`, and the cost of carry a forward price implies: the
//! cost-of-carry relation of J. C. Hull, *Options, Futures, and Other
//! Derivatives*, chapter on forward and futures prices (Unverified: from
//! the standard result, not rechecked against a printed copy,
//! 2026-12-14).
//!
//! ```text
//! F = S·e^(bT),   b = ln(F/S) / T
//! ```
//!
//! `b` selects the underlying as in [`crate::analytic::bsm`]'s table.
//!
//! # Domain
//!
//! Spot, cost of carry and time follow [`crate::analytic::bsm`]'s *Domain*:
//! spot in [`bsm::MIN_PRICE`]`..=`[`bsm::MAX_PRICE`], cost of carry within
//! `±`[`MAX_RATE`] and time up to [`MAX_TIME`], so that a forward and the
//! carry it implies can be passed on to [`crate::analytic::bsm`]. There
//! `|b·T| ≤ 100`, and every forward is a finite, normal `f64`.

mod batch;

pub use batch::{implied_cost_of_carry_batch, price_batch};

use crate::analytic::bsm::{self, MAX_RATE, MAX_TIME};
use crate::error::{self, Error, Input};
use crate::math::{self, elementary};

/// Inputs of [`price`], named so that no two can be swapped by position.
///
/// Every field is required and the struct is built with a literal, so it is
/// deliberately not `#[non_exhaustive]`, as
/// [`crate::analytic::bsm::Parameters`] is not.
///
/// # Units
///
/// Cost of carry annualized, as a decimal (`0.05` for 5 %); time in years.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parameters {
    /// Price of the underlying, `S`.
    pub spot: f64,
    /// Continuously compounded cost of carry, `b`.
    pub cost_of_carry: f64,
    /// Time to delivery, `T`.
    pub time: f64,
}

/// A forward price and the inputs other than the cost of carry, named so
/// that no two can be swapped by position.
///
/// Built with a literal, so deliberately not `#[non_exhaustive]`.
///
/// # Units
///
/// `forward` in the currency units of `spot`; time in years.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quote {
    /// Price of the underlying, `S`.
    pub spot: f64,
    /// Forward price for delivery at `time`, `F`.
    pub forward: f64,
    /// Time to delivery, `T`.
    pub time: f64,
}

/// The forward price `S·e^(bT)`.
///
/// The relative error is below `(2 + |b·T|)·ε`: `e^x` turns the rounding
/// of `x = b·T` into a relative error of `|x|·ε/2`, and the exponential
/// and the product each add at most one ulp.
///
/// # Errors
///
/// - [`Error::NotFinite`] if an input is `NaN` or infinite;
/// - [`Error::NotPositive`] if `spot` is zero or negative;
/// - [`Error::Negative`] if `time` is negative;
/// - [`Error::OutOfRange`] if an input is outside the module's *Domain*.
///
/// Fields are checked in declaration order; the first failure is returned.
///
/// # Examples
///
/// ```
/// use moru_quant::analytic::forward::{self, Parameters};
///
/// // A stock at 100 with a 3 % rate and a 1 % dividend yield, one year out:
/// // F = 100·e^0.02 = 102.020134 (the closed form, rounded).
/// let forward = forward::price(Parameters {
///     spot: 100.0,
///     cost_of_carry: 0.03 - 0.01,
///     time: 1.0,
/// })?;
/// assert!((forward - 102.020_134).abs() < 1e-6);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn price(parameters: Parameters) -> Result<f64, Error> {
    let Parameters {
        spot,
        cost_of_carry,
        time,
    } = parameters;
    let spot = bsm::price_within(Input::Spot, spot)?;
    let cost_of_carry = error::within(Input::CostOfCarry, cost_of_carry, -MAX_RATE, MAX_RATE)?;
    let time = error::non_negative(Input::Time, time)?;
    let time = error::within(Input::Time, time, 0.0, MAX_TIME)?;
    Ok(at(spot, cost_of_carry, time))
}

/// The cost of carry `ln(F/S)/T` at which [`price`] gives `forward`.
///
/// The absolute error is below `(6 + 2|b·T|)·ε/T`. It is below
/// `2ε·max(1, |b·T|)/T`, from the logarithm of `F/S` and the division,
/// except for a forward within [`price`]'s error of an edge, which returns
/// the edge (see *Errors*) up to `(4 + 2|b·T|)·ε/T` from its true carry. The
/// forward itself carries a relative error of up to half an ulp, which
/// moves `b` by up to `ε/(2T)`, so this is as accurate as `F` allows to
/// within a small factor. A round trip through [`price`] returns `forward`
/// within `(4 + 2|b·T|)·ε` relative.
///
/// # Errors
///
/// - [`Error::NotFinite`] if an input is `NaN` or infinite;
/// - [`Error::NotPositive`] if `spot`, `forward` or `time` is zero or
///   negative: at `T = 0` every carry gives `F = S`;
/// - [`Error::OutOfRange`] if `spot` or `time` is outside the module's
///   *Domain*, or for [`Input::ForwardPrice`] if `forward` is outside the
///   forwards [`price`] gives at `b = ±`[`MAX_RATE`], each widened by
///   [`price`]'s relative error bound there, `(2 + MAX_RATE·T)·ε`, so
///   that a forward at exactly the edge is accepted; its bounds are the
///   widened ones, and a forward between an edge and its widened bound
///   implies that edge.
///
/// `spot`, `forward` and `time` are checked in that order, then the range
/// of `forward`, which depends on the other two; the first failure is
/// returned.
///
/// # Examples
///
/// ```
/// use moru_quant::analytic::forward::{self, Quote};
///
/// // The forward of the `price` example implies its carry back.
/// let carry = forward::implied_cost_of_carry(Quote {
///     spot: 100.0,
///     forward: 102.020_134_002_675_58,
///     time: 1.0,
/// })?;
/// assert!((carry - 0.02).abs() < 1e-14);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn implied_cost_of_carry(quote: Quote) -> Result<f64, Error> {
    let Quote {
        spot,
        forward,
        time,
    } = quote;
    let spot = bsm::price_within(Input::Spot, spot)?;
    let forward = error::positive(Input::ForwardPrice, forward)?;
    let time = error::positive(Input::Time, time)?;
    let time = error::within(Input::Time, time, 0.0, MAX_TIME)?;
    let (min, max) = forward_bounds(spot, time);
    if forward < min || forward > max {
        return Err(Error::OutOfRange {
            input: Input::ForwardPrice,
            value: forward,
            min,
            max,
        });
    }
    Ok(carry_within(spot, forward, time))
}

/// The forwards [`price`] gives at `b = ±`[`MAX_RATE`] for a `spot` and a
/// positive `time` in the *Domain*, each widened by [`price`]'s relative
/// error bound there, `(2 + MAX_RATE·T)·ε`, so that a forward computed at
/// exactly an edge is inside.
pub(crate) fn forward_bounds(spot: f64, time: f64) -> (f64, f64) {
    let slack = (2.0 + MAX_RATE * time) * f64::EPSILON;
    (
        at(spot, -MAX_RATE, time) * (1.0 - slack),
        at(spot, MAX_RATE, time) * (1.0 + slack),
    )
}

/// The carry `ln(F/S)/T` for a `forward` within [`forward_bounds`] of
/// `spot` and `time`.
pub(crate) fn carry_within(spot: f64, forward: f64, time: f64) -> f64 {
    // A forward within the slack of an edge implies a carry up to
    // `(4 + 2·MAX_RATE·T)·ε/T` beyond `±MAX_RATE`, the computed edge's own
    // error included; it is returned as the edge, a carry the domain
    // accepts and within the documented bound of the true one.
    (math::ln_ratio(forward, spot) / time).clamp(-MAX_RATE, MAX_RATE)
}

/// `S·e^(bT)` for inputs in the *Domain*.
fn at(spot: f64, cost_of_carry: f64, time: f64) -> f64 {
    spot * elementary::exp(cost_of_carry * time)
}
