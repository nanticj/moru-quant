//! Implied volatility: the volatility at which [`price`] equals a given
//! option price.

use super::{Inputs, MAX_VOLATILITY, Parameters, d1_d2, price, side_cdfs, value};
use crate::analytic::OptionType;
use crate::error::{self, Error, Input};
use crate::math::normal;

/// Most iterations [`implied_volatility`] takes before it reports
/// [`Error::NotConverged`]. Geometric bisection alone narrows the widest
/// bracket the domain allows, a ratio below `1e11`, to adjacent `f64`s in
/// about 60 iterations, and every iteration that is not a bisection halves
/// the step of the one before, so the bound leaves a wide margin.
pub const MAX_ITERATIONS: u32 = 200;

/// Relative size of a Newton or bisection step at which the search stops,
/// and the pull-in of the upper end of its bracket: a few ulps, below
/// which the price no longer tells volatilities apart.
const BRACKET_TOLERANCE: f64 = 8.881_784_197_001_252e-16; // 4 ε

/// Lower end of the bracket on `σ·√T`: `MIN_STD_DEV` pulled in by about
/// 4.5 ε, so that `σ = s/√T` passes `Inputs::new` after rounding.
const LOWEST_STD_DEV: f64 = 1.000_000_000_000_001e-8; // MIN_STD_DEV·(1 + 4.47 ε)

/// An option price and the inputs other than volatility, named so that no
/// two can be swapped by position.
///
/// Every field is required and the struct is built with a literal, so it is
/// deliberately not `#[non_exhaustive]`, as [`Parameters`] is not.
///
/// # Units
///
/// As [`Parameters`]; `price` in the currency units of spot and strike.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quote {
    /// Price of the underlying, `S`.
    pub spot: f64,
    /// Strike price, `K`.
    pub strike: f64,
    /// Continuously compounded risk-free rate, `r`.
    pub rate: f64,
    /// Continuously compounded cost of carry, `b`.
    pub cost_of_carry: f64,
    /// Time to expiry, `T`.
    pub time: f64,
    /// Price of the option whose volatility is sought.
    pub price: f64,
}

/// Implied volatility: the `σ` at which [`price`] of `option_type` equals
/// `quote.price`, within the module's *Domain*.
///
/// The returned volatility always passes [`Inputs::new`]. The price is
/// strictly increasing in `σ` for `T > 0`, so the volatility is unique. The
/// search stops on the volatility, not on the price residual
/// (`docs/design/architecture.md#implied-volatility`), once a Newton or
/// bisection step in `σ·√T` is a few ulps of it, or at a price hit exactly;
/// its result is then as accurate as the price allows: a price error `δ`
/// moves it by `δ/vega`. It is accurate to `2e-11` absolute wherever `vega`
/// is at least `1e-3` of the larger of the discounted spot and strike and
/// `|r·T|` and `|(b − r)·T|` are at most `10`; beyond, the error of
/// [`price`], which grows with both, moves it further (the tests allow
/// `2e-11` up to `|(b − r)·T| = 72` at their vega).
/// Tests check it against an independent decimal script
/// (`tests/bsm_implied.rs`), quotes at the edge of these bounds included,
/// and by round trips through [`price`] over
/// random inputs across the domain (`tests/bsm_invariants.rs`), which also
/// hold the price residual of every result within `1e-13` of that scale.
///
/// # Errors
///
/// Checked in this order:
///
/// - any error of [`Inputs::new`] for the quote's inputs with a zero
///   volatility, in its order;
/// - [`Error::NotFinite`] or [`Error::Negative`] if `price` is not a
///   finite number of zero or more;
/// - [`Error::PriceOutsideBounds`] if `price` is outside the no-arbitrage
///   range: below the discounted intrinsic value `max(S·e^((b−r)T) −
///   K·e^(−rT), 0)` of a call (`max(K·e^(−rT) − S·e^((b−r)T), 0)` of a
///   put) or at or above `S·e^((b−r)T)` (`K·e^(−rT)` for a put);
/// - [`Error::NoTimeValue`] if `T` is zero, or so short that the searched
///   range below is empty, or `price` is the discounted intrinsic value;
/// - [`Error::OutOfRange`] for [`Input::OptionPrice`] if `price` is within
///   the no-arbitrage range but outside the prices of the searched range:
///   `σ·√T` from `MIN_STD_DEV` and `σ` up to `MAX_VOLATILITY`, each pulled
///   in by 4–4.5 ε so that every result passes [`Inputs::new`] after
///   rounding;
/// - [`Error::NotConverged`] if the search takes more than
///   [`MAX_ITERATIONS`]; not reached inside the domain (Inferred: the
///   bisection bound in [`MAX_ITERATIONS`]).
///
/// # Units
///
/// See [`Quote`]; the result is annualized, as a decimal.
///
/// # Examples
///
/// ```
/// use moru_quant::analytic::OptionType;
/// use moru_quant::analytic::bsm::{self, Inputs, Parameters, Quote};
///
/// let parameters = Parameters {
///     spot: 100.0,
///     strike: 110.0,
///     rate: 0.03,
///     cost_of_carry: 0.01,
///     volatility: 0.25,
///     time: 0.75,
/// };
/// let price = bsm::price(OptionType::Call, &Inputs::new(parameters)?);
/// let quote = Quote {
///     spot: 100.0,
///     strike: 110.0,
///     rate: 0.03,
///     cost_of_carry: 0.01,
///     time: 0.75,
///     price,
/// };
/// let volatility = bsm::implied_volatility(OptionType::Call, quote)?;
/// assert!((volatility - 0.25).abs() < 1e-12);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn implied_volatility(option_type: OptionType, quote: Quote) -> Result<f64, Error> {
    let Quote {
        spot,
        strike,
        rate,
        cost_of_carry,
        time,
        price: target,
    } = quote;
    let inputs = Inputs::new(Parameters {
        spot,
        strike,
        rate,
        cost_of_carry,
        volatility: 0.0,
        time,
    })?;
    let target = error::non_negative(Input::OptionPrice, target)?;
    // With a zero volatility `price` is the discounted intrinsic value.
    let intrinsic = price(option_type, &inputs);
    let upper = match option_type {
        OptionType::Call => inputs.discounted_spot,
        OptionType::Put => inputs.discounted_strike,
    };
    if target < intrinsic || target >= upper {
        return Err(Error::PriceOutsideBounds {
            value: target,
            min: intrinsic,
            max: upper,
        });
    }
    let root_time = time.sqrt();
    // The bracket on `s = σ·√T`: the domain's bounds pulled in by 4–4.5
    // ε, so that every `s` in it gives a `σ = s/√T` that `Inputs::new`
    // accepts. With the unit roundoff `u = ε/2`, `σ·√T` as `f64` is at
    // least `s·(1 − u)² > MIN_STD_DEV` and `σ` at most
    // `MAX_VOLATILITY·(1 − 4ε)·(1 + u)³ < MAX_VOLATILITY`.
    let low = LOWEST_STD_DEV;
    let high = MAX_VOLATILITY * root_time * (1.0 - BRACKET_TOLERANCE);
    if target <= intrinsic || low >= high {
        return Err(Error::NoTimeValue);
    }
    let (at_low, at_high) = (
        at(option_type, &inputs, low),
        at(option_type, &inputs, high),
    );
    if target < at_low || target > at_high {
        return Err(Error::OutOfRange {
            input: Input::OptionPrice,
            value: target,
            min: at_low,
            max: at_high,
        });
    }
    Ok(solve(option_type, &inputs, target, low, high)? / root_time)
}

/// [`price`] at the total standard deviation `s > 0`, and its derivative
/// in `s`, `S·e^((b−r)T)·φ(d1)`, the same for a call and a put.
fn at_with_slope(option_type: OptionType, inputs: &Inputs, s: f64) -> (f64, f64) {
    let (d1, d2) = d1_d2(inputs.log_moneyness, s);
    let (n1, n2) = side_cdfs(option_type, d1, d2);
    let price = value(
        option_type,
        inputs.discounted_spot,
        inputs.discounted_strike,
        n1,
        n2,
    );
    (price, inputs.discounted_spot * normal::pdf(d1))
}

/// [`price`] at the total standard deviation `s > 0`.
fn at(option_type: OptionType, inputs: &Inputs, s: f64) -> f64 {
    at_with_slope(option_type, inputs, s).0
}

/// The `s` in `[low, high]` with price `target`, given that the price at
/// `low` is at most `target` and at `high` at least `target`: Newton steps
/// kept inside the bracket, with a geometric bisection whenever a step
/// would leave it or does not halve the step before. It stops once a step
/// is a few ulps of `s`: once the bracket is two adjacent `f64`s, its
/// geometric mean rounds to one of them, a step of at most one ulp.
fn solve(
    option_type: OptionType,
    inputs: &Inputs,
    target: f64,
    mut low: f64,
    mut high: f64,
) -> Result<f64, Error> {
    let mut s = (low * high).sqrt();
    let mut previous_step = f64::INFINITY;
    for _ in 0..MAX_ITERATIONS {
        let (price, slope) = at_with_slope(option_type, inputs, s);
        let residual = price - target;
        // An exact root returns at once. The Newton step from it is zero,
        // except where the slope underflows to zero in a flat stretch of
        // the price: there it is 0/0, and a bisection would move away from
        // a root already found.
        if residual > 0.0 {
            high = s;
        } else if residual < 0.0 {
            low = s;
        } else {
            return Ok(s);
        }
        let newton = s - residual / slope;
        // The bracket's ends are accepted: at convergence the step is below
        // half an ulp and lands on the end just set to `s`, and stopping
        // there beats bisecting away from the root.
        let next = if newton >= low && newton <= high && (newton - s).abs() * 2.0 <= previous_step {
            newton
        } else {
            (low * high).sqrt()
        };
        previous_step = (next - s).abs();
        s = next;
        if previous_step <= BRACKET_TOLERANCE * s {
            return Ok(s);
        }
    }
    Err(Error::NotConverged {
        iterations: MAX_ITERATIONS,
    })
}
