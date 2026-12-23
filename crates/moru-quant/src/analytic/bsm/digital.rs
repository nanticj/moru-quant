//! Digital (binary) options under the generalized Black–Scholes–Merton
//! model: a cash-or-nothing option pays one unit of currency, an
//! asset-or-nothing option one unit of the underlying, if it expires in
//! the money (E. G. Haug, *The Complete Guide to Option Pricing Formulas*,
//! 2nd ed., McGraw-Hill, 2007, binary options in chapter 4).
//!
//! ```text
//! cash-or-nothing   call  e^(−rT)·N(d2)          put  e^(−rT)·N(−d2)
//! asset-or-nothing  call  S·e^((b−r)T)·N(d1)     put  S·e^((b−r)T)·N(−d1)
//! ```
//!
//! with `d1` and `d2` as in [`super::price`]. A vanilla call is the
//! asset-or-nothing call less `K` cash-or-nothing calls.

use super::Inputs;
use crate::analytic::OptionType;

/// The price of a cash-or-nothing `option_type` paying one unit of
/// currency at expiry if the spot is then above the strike (call) or
/// below it (put).
///
/// At `σ·√T = 0` it is the limit as the deviation goes to zero: the
/// discount factor if the forward is in the money, zero if out of it, and
/// half of it at the forward.
/// A strike set to a computed forward can fall on either side of it by
/// rounding.
///
/// Accurate to about `f64::EPSILON·(1 + |(b − r)·T| + |r·T|)` relative, plus
/// the discount factor times `n(d)·δ`, with `δ` as in [`super::greeks`]
/// (Verified: within twice that against 130-bit values on 14,886 inputs
/// across the domain, 2026-12-19), wherever `N(±d)` is a normal `f64`.
/// Beyond about `|d| = 37.5` it underflows ([`crate::math::normal::cdf`]),
/// so the price loses precision gradually and reads `0` past about
/// `38.5`, even where a large discount factor would make the true price a
/// normal number. Tests (`tests/bsm_digital.rs`) check it
/// against published examples to their printed precision and against
/// [`super::price`].
///
/// # Units
///
/// Currency units per unit paid.
///
/// # Examples
///
/// ```
/// use moru_quant::analytic::bsm::{self, Inputs, Parameters};
/// use moru_quant::analytic::OptionType;
///
/// // Futures (b = 0), paying 10. Expected price from E. G. Haug, Option
/// // Pricing Formulas, McGraw-Hill, 1998, p. 88, as quoted in
/// // `quantlib:test-suite/digitaloption.cpp` (read 2026-12-14; Unverified
/// // against the book).
/// let inputs = Inputs::new(Parameters {
///     spot: 100.0,
///     strike: 80.0,
///     rate: 0.06,
///     cost_of_carry: 0.0,
///     volatility: 0.35,
///     time: 0.75,
/// })?;
/// let put = 10.0 * bsm::cash_or_nothing(OptionType::Put, &inputs);
/// assert!((put - 2.6710).abs() < 5e-5);
/// # Ok::<(), moru_quant::Error>(())
/// ```
#[must_use]
pub fn cash_or_nothing(option_type: OptionType, inputs: &Inputs) -> f64 {
    inputs.discount_factor * in_the_money(option_type, inputs).1
}

/// The price of an asset-or-nothing `option_type` paying one unit of the
/// underlying at expiry if the spot is then above the strike (call) or
/// below it (put).
///
/// At `σ·√T = 0` it is the limit as the deviation goes to zero: the
/// discounted spot `S·e^((b−r)T)` if the forward is in the money, zero if
/// out of it, and half of it at the forward.
/// A strike set to a computed forward can fall on either side of it by
/// rounding.
///
/// Accurate to about `f64::EPSILON·(1 + |(b − r)·T| + |r·T|)` relative, plus
/// the discounted spot times `n(d)·δ`, with `δ` as in [`super::greeks`]
/// (Verified: within twice that against 130-bit values on 14,886 inputs
/// across the domain, 2026-12-19), wherever `N(±d)` is a normal `f64`.
/// Beyond about `|d| = 37.5` it underflows ([`crate::math::normal::cdf`]),
/// so the price loses precision gradually and reads `0` past about
/// `38.5`, even where a large spot would make the true price a normal
/// number. Tests (`tests/bsm_digital.rs`) check it
/// against published examples to their printed precision and against
/// [`super::price`].
///
/// # Units
///
/// Currency units of [`Inputs`]' spot.
///
/// # Examples
///
/// ```
/// use moru_quant::analytic::bsm::{self, Inputs, Parameters};
/// use moru_quant::analytic::OptionType;
///
/// // Dividend yield 5 %: b = r − q. Expected price from E. G. Haug, Option
/// // Pricing Formulas, McGraw-Hill, 1998, p. 90, as quoted in
/// // `quantlib:test-suite/digitaloption.cpp` (read 2026-12-14; Unverified
/// // against the book).
/// let (rate, dividend_yield) = (0.07, 0.05);
/// let inputs = Inputs::new(Parameters {
///     spot: 70.0,
///     strike: 65.0,
///     rate,
///     cost_of_carry: rate - dividend_yield,
///     volatility: 0.27,
///     time: 0.5,
/// })?;
/// let put = bsm::asset_or_nothing(OptionType::Put, &inputs);
/// assert!((put - 20.2069).abs() < 5e-5);
/// # Ok::<(), moru_quant::Error>(())
/// ```
#[must_use]
pub fn asset_or_nothing(option_type: OptionType, inputs: &Inputs) -> f64 {
    inputs.discounted_spot * in_the_money(option_type, inputs).0
}

/// The option side's `N(±d1)` and `N(±d2)`, or at `σ·√T = 0` their common
/// limit: 1 for a forward in the money, 0 out of it, `½` at it (`d1` and
/// `d2` both tend to zero there).
fn in_the_money(option_type: OptionType, inputs: &Inputs) -> (f64, f64) {
    if inputs.std_dev <= 0.0 {
        let moneyness = match option_type {
            OptionType::Call => inputs.log_moneyness,
            OptionType::Put => -inputs.log_moneyness,
        };
        let limit = if moneyness > 0.0 {
            1.0
        } else if moneyness < 0.0 {
            0.0
        } else {
            0.5
        };
        return (limit, limit);
    }
    let (d1, d2) = super::d1_d2(inputs.log_moneyness, inputs.std_dev);
    super::side_cdfs(option_type, d1, d2)
}
