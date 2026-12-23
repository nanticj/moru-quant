//! Generalized Black–Scholes–Merton price of European options, with a
//! continuously compounded cost of carry `b` (E. G. Haug, *The Complete
//! Guide to Option Pricing Formulas*, 2nd ed., McGraw-Hill, 2007, §1.1.6).
//!
//! ```text
//! call = S·e^((b−r)T)·N(d1) − K·e^(−rT)·N(d2)
//! put  = K·e^(−rT)·N(−d2) − S·e^((b−r)T)·N(−d1)
//! d1   = (ln(S/K) + (b + σ²/2)·T) / (σ·√T),   d2 = d1 − σ·√T
//! ```
//!
//! The choice of `b` selects the model:
//!
//! | Underlying | Cost of carry `b` |
//! |---|---|
//! | Non-dividend stock (Black–Scholes 1973) | `r` |
//! | Stock or index with dividend yield `q` (Merton 1973) | `r − q` |
//! | Futures (Black 1976) | `0` |
//! | Currency with foreign rate `r_f` (Garman–Kohlhagen 1983) | `r − r_f` |
//!
//! # Domain
//!
//! [`Inputs::new`] accepts spot and strike in [`MIN_PRICE`]`..=`[`MAX_PRICE`],
//! rate and cost of carry within `±`[`MAX_RATE`], volatility up to
//! [`MAX_VOLATILITY`], time up to [`MAX_TIME`], and either a zero
//! volatility or time, or a total standard deviation `σ·√T` of at least
//! [`MIN_STD_DEV`], as computed in `f64` (an exact product up to two ulps
//! below the bound can round up to it). Within these
//! bounds no intermediate of [`price`] or [`greeks`] overflows or divides
//! zero by zero: `e^((b−r)T) ≤ e^200`, `S·σ·√T ≥ 1e-108`,
//! `|d1| ≤ 7e10` and `T ≥ 1e-18`, so every result is a finite `f64`.

mod batch;
mod digital;
mod greeks;
mod implied;

pub use batch::{greeks_batch, implied_volatility_batch, price_batch};
pub use digital::{asset_or_nothing, cash_or_nothing};
pub use greeks::{Greeks, greeks};
pub use implied::{MAX_ITERATIONS, Quote, implied_volatility};

use crate::analytic::OptionType;
use crate::error::{self, Error, Input};
use crate::math::{self, elementary, normal};

/// Smallest spot or strike [`Inputs::new`] accepts (see *Domain*).
pub const MIN_PRICE: f64 = 1e-100;

/// Largest spot or strike [`Inputs::new`] accepts (see *Domain*).
pub const MAX_PRICE: f64 = 1e100;

/// Largest magnitude of the rate and of the cost of carry, per year, that
/// [`Inputs::new`] accepts (`1.0` = 100 %; see *Domain*).
pub const MAX_RATE: f64 = 1.0;

/// Largest volatility [`Inputs::new`] accepts (`10.0` = 1000 %; see
/// *Domain*).
pub const MAX_VOLATILITY: f64 = 10.0;

/// Longest time to expiry, in years, that [`Inputs::new`] accepts (see
/// *Domain*).
pub const MAX_TIME: f64 = 100.0;

/// Smallest total standard deviation `σ·√T` that [`Inputs::new`] accepts
/// when volatility and time are both positive; a zero volatility or time is
/// accepted as the intrinsic-value limit (see *Domain*).
pub const MIN_STD_DEV: f64 = 1e-8;

/// Unvalidated inputs of the generalized Black–Scholes–Merton formula, named
/// so that no two can be swapped by position.
///
/// Every field is required and the struct is built with a literal, so it is
/// deliberately not `#[non_exhaustive]`: a new model input would be a new
/// type or constructor, not a new field here.
///
/// # Units
///
/// Spot and strike in the same currency units; rate, cost of carry and
/// volatility annualized, as decimals (`0.05` for 5 %); time in years.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parameters {
    /// Price of the underlying, `S`.
    pub spot: f64,
    /// Strike price, `K`.
    pub strike: f64,
    /// Continuously compounded risk-free rate, `r`.
    pub rate: f64,
    /// Continuously compounded cost of carry, `b` (see the module table).
    pub cost_of_carry: f64,
    /// Volatility of the underlying, `σ`.
    pub volatility: f64,
    /// Time to expiry, `T`.
    pub time: f64,
}

/// Validated inputs of the generalized Black–Scholes–Merton formula.
///
/// Construction checks every input once; [`price`] and [`greeks`] then
/// trust them.
///
/// # Invariants
///
/// Every input is within the module's *Domain*, and so the discounted spot
/// `S·e^((b−r)T)`, the discounted strike `K·e^(−rT)`, the total standard
/// deviation `σ·√T` and `ln(S/K) + b·T` are finite.
///
/// # Units
///
/// See [`Parameters`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inputs {
    spot: f64,
    rate: f64,
    cost_of_carry: f64,
    volatility: f64,
    time: f64,
    discount_factor: f64,
    discounted_spot: f64,
    discounted_strike: f64,
    log_moneyness: f64,
    std_dev: f64,
}

impl Inputs {
    /// Validates the inputs of the generalized Black–Scholes–Merton formula.
    ///
    /// # Errors
    ///
    /// - [`Error::NotFinite`] if any input is `NaN` or infinite;
    /// - [`Error::NotPositive`] if `spot` or `strike` is zero or negative;
    /// - [`Error::Negative`] if `volatility` or `time` is negative;
    /// - [`Error::OutOfRange`] if an input is outside the module's
    ///   *Domain*;
    /// - [`Error::StdDevTooSmall`] if volatility and time are positive but
    ///   `σ·√T` is below [`MIN_STD_DEV`].
    ///
    /// Fields are checked in declaration order; the first failure is
    /// returned.
    ///
    /// # Units
    ///
    /// See [`Parameters`].
    ///
    /// # Examples
    ///
    /// ```
    /// use moru_quant::analytic::bsm::{self, Inputs, Parameters};
    /// use moru_quant::analytic::OptionType;
    ///
    /// // Stock with a 5 % dividend yield: b = r − q. Expected price from
    /// // E. G. Haug, The Complete Guide to Option Pricing Formulas,
    /// // 2nd ed., §1.1.2 (Unverified: not rechecked against print,
    /// // 2026-12-23).
    /// let (rate, dividend_yield) = (0.10, 0.05);
    /// let inputs = Inputs::new(Parameters {
    ///     spot: 100.0,
    ///     strike: 95.0,
    ///     rate,
    ///     cost_of_carry: rate - dividend_yield,
    ///     volatility: 0.20,
    ///     time: 0.5,
    /// })?;
    /// let put = bsm::price(OptionType::Put, &inputs);
    /// assert!((put - 2.4648).abs() < 5e-5);
    /// # Ok::<(), moru_quant::Error>(())
    /// ```
    pub fn new(parameters: Parameters) -> Result<Self, Error> {
        let Parameters {
            spot,
            strike,
            rate,
            cost_of_carry,
            volatility,
            time,
        } = parameters;
        let spot = price_within(Input::Spot, spot)?;
        let strike = price_within(Input::Strike, strike)?;
        let rate = error::within(Input::Rate, rate, -MAX_RATE, MAX_RATE)?;
        let cost_of_carry = error::within(Input::CostOfCarry, cost_of_carry, -MAX_RATE, MAX_RATE)?;
        let volatility = volatility_within(volatility)?;
        let time = error::non_negative(Input::Time, time)?;
        let time = error::within(Input::Time, time, 0.0, MAX_TIME)?;

        let std_dev = volatility * time.sqrt();
        // Tested on σ and T, not on σ·√T > 0: a product that underflows to
        // zero is a tiny positive deviation, not the intrinsic limit.
        if volatility > 0.0 && time > 0.0 && std_dev < MIN_STD_DEV {
            return Err(Error::StdDevTooSmall {
                value: std_dev,
                min: MIN_STD_DEV,
            });
        }
        let discounted_spot = spot * elementary::exp((cost_of_carry - rate) * time);
        let discount_factor = elementary::exp(-rate * time);
        let discounted_strike = strike * discount_factor;
        let log_moneyness = math::ln_ratio(spot, strike) + cost_of_carry * time;
        Ok(Self {
            spot,
            rate,
            cost_of_carry,
            volatility,
            time,
            discount_factor,
            discounted_spot,
            discounted_strike,
            log_moneyness,
            std_dev,
        })
    }
}

/// A spot or strike checked against the domain of [`Inputs::new`]: positive
/// and in `[MIN_PRICE, MAX_PRICE]`. Tier V validates its prices with it, so
/// a value it accepts is one `bsm` accepts.
pub(crate) fn price_within(input: Input, value: f64) -> Result<f64, Error> {
    let value = error::positive(input, value)?;
    error::within(input, value, MIN_PRICE, MAX_PRICE)
}

/// A volatility checked against the domain of [`Inputs::new`]:
/// `[0, MAX_VOLATILITY]`.
pub(crate) fn volatility_within(value: f64) -> Result<f64, Error> {
    let value = error::non_negative(Input::Volatility, value)?;
    error::within(Input::Volatility, value, 0.0, MAX_VOLATILITY)
}

/// Generalized Black–Scholes–Merton price of a European option.
///
/// With zero volatility or zero time the price is the discounted intrinsic
/// value of the forward: `max(S·e^((b−r)T) − K·e^(−rT), 0)` for a call,
/// `max(K·e^(−rT) − S·e^((b−r)T), 0)` for a put.
///
/// The price is never negative. With the scale
/// `M = max(S·e^((b−r)T), K·e^(−rT))`, the absolute error is within a few
/// `f64::EPSILON · (1 + |(b−r)T| + |r·T|) · M`: a few `f64::EPSILON · M`
/// from [`normal::cdf`] (measured; its documented bound allows up to about
/// `50·f64::EPSILON · M`), and the rounding of the exponents `(b−r)T` and
/// `−r·T`, which moves the discounted spot and strike by up to
/// `|(b−r)T|·f64::EPSILON` and `|r·T|·f64::EPSILON` relative, as one ulp
/// of `b`, `r` or `T` does (up to about `200·f64::EPSILON` inside the
/// domain). `tests/bsm.rs` checks published values to their printed
/// precision; `tests/bsm_invariants.rs` checks put–call parity, the
/// no-arbitrage bounds, monotonicity in spot and volatility and convexity
/// in strike over random inputs across the domain to `PRICE_TOLERANCE` of
/// `M`.
///
/// # Units
///
/// Currency units of [`Inputs`]' spot and strike.
///
/// # Examples
///
/// ```
/// use moru_quant::analytic::bsm::{self, Inputs, Parameters};
/// use moru_quant::analytic::OptionType;
///
/// // Non-dividend stock: b = r. Expected price from E. G. Haug, The Complete
/// // Guide to Option Pricing Formulas, 2nd ed., §1.1.1 (Unverified: not
/// // rechecked against print, 2026-12-23).
/// let inputs = Inputs::new(Parameters {
///     spot: 60.0,
///     strike: 65.0,
///     rate: 0.08,
///     cost_of_carry: 0.08,
///     volatility: 0.30,
///     time: 0.25,
/// })?;
/// let call = bsm::price(OptionType::Call, &inputs);
/// assert!((call - 2.1334).abs() < 5e-5);
/// # Ok::<(), moru_quant::Error>(())
/// ```
#[must_use]
pub fn price(option_type: OptionType, inputs: &Inputs) -> f64 {
    let Inputs {
        discounted_spot,
        discounted_strike,
        log_moneyness,
        std_dev,
        ..
    } = *inputs;
    // σ·√T = 0 makes d1 = ±∞, or 0/0 at the forward; the limit is the
    // discounted intrinsic value.
    if std_dev <= 0.0 {
        return match option_type {
            OptionType::Call => (discounted_spot - discounted_strike).max(0.0),
            OptionType::Put => (discounted_strike - discounted_spot).max(0.0),
        };
    }
    let (d1, d2) = d1_d2(log_moneyness, std_dev);
    let (n1, n2) = side_cdfs(option_type, d1, d2);
    value(option_type, discounted_spot, discounted_strike, n1, n2)
}

/// `d1` and `d2` from `ln(S/K) + b·T` and `σ·√T > 0`.
fn d1_d2(log_moneyness: f64, std_dev: f64) -> (f64, f64) {
    let d1 = log_moneyness / std_dev + 0.5 * std_dev;
    (d1, d1 - std_dev)
}

/// `N` of the option side's own `d1` and `d2`: `N(d1)`, `N(d2)` for a call
/// and `N(−d1)`, `N(−d2)` for a put. Each side uses its own `d` (not
/// put–call parity) so that a small price is not the difference of two large
/// ones, and deep in-the-money values are not formed as `1 − N(·)`.
fn side_cdfs(option_type: OptionType, d1: f64, d2: f64) -> (f64, f64) {
    match option_type {
        OptionType::Call => (normal::cdf(d1), normal::cdf(d2)),
        OptionType::Put => (normal::cdf(-d1), normal::cdf(-d2)),
    }
}

/// The price from [`side_cdfs`]: `S·e^((b−r)T)·n1 − K·e^(−rT)·n2` for a
/// call, its negative for a put, never below zero.
fn value(
    option_type: OptionType,
    discounted_spot: f64,
    discounted_strike: f64,
    n1: f64,
    n2: f64,
) -> f64 {
    let value = match option_type {
        OptionType::Call => discounted_spot * n1 - discounted_strike * n2,
        OptionType::Put => discounted_strike * n2 - discounted_spot * n1,
    };
    // At |d| ≫ 1 with a near-zero σ·√T both terms are tiny and nearly
    // equal, and their difference can come out a few ulps below zero; the
    // true price is non-negative, and the clamp stays within the error bound.
    value.max(0.0)
}
