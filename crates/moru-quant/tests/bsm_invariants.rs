//! Randomized invariants of `analytic::bsm` over its whole input domain
//! (module docs, *Domain*; `docs/design/architecture.md#verification`).
//! Each failure message carries the drawn `Parameters`; an input that
//! exposed a bug becomes a fixed regression test.

#![expect(
    clippy::disallowed_methods,
    reason = "std exp and ln compute expected values independently of math::elementary"
)]

mod common;

use std::error::Error as StdError;

use common::bsm::greeks_are_finite;
use common::rng::Rng;
use moru_quant::Error;
use moru_quant::analytic::OptionType;
use moru_quant::analytic::bsm::{
    self, Inputs, MAX_PRICE, MAX_RATE, MAX_TIME, MAX_VOLATILITY, MIN_PRICE, MIN_STD_DEV, Parameters,
};
use moru_quant::math::elementary;

type TestResult = Result<(), Box<dyn StdError>>;

/// Fixed so that every run draws the same inputs.
const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

const DRAWS: usize = 250_000;

/// Each invariant is checked on at least this many in-domain inputs.
const MIN_CHECKED: usize = 100_000;

/// Draws reach this factor beyond the price, volatility and time bounds
/// (and `±(1 + RANGE_MARGIN)·MAX_RATE`), so that some fall outside the
/// domain.
const RANGE_MARGIN: f64 = 0.05;

/// Share of draws with a zero volatility, and separately a zero time.
const ZERO_SHARE: f64 = 0.1;

/// Share of the other draws of volatility and time spread over their whole
/// range down to far below `MIN_STD_DEV`; the rest stay in the typical
/// range from `TYPICAL_VOLATILITY` and `TYPICAL_TIME`, where options have
/// time value worth checking.
const WIDE_SHARE: f64 = 0.25;

const TYPICAL_VOLATILITY: f64 = 0.01;

const TYPICAL_TIME: f64 = 1e-3;

/// The smallest volatility and time of a wide draw.
const WIDE_VOLATILITY: f64 = 1e-9; // MIN_STD_DEV / 10

const WIDE_TIME: f64 = 1e-20;

/// Share of draws whose strike is near the forward (within a few `σ·√T`),
/// where every invariant is far from trivially satisfied.
const NEAR_SHARE: f64 = 0.75;

/// Relative bump of spot, volatility and strike for the monotonicity and
/// convexity checks.
const BUMP: f64 = 1e-3;

/// Absolute tolerance of every price relation, as a fraction of
/// `max(S·e^((b−r)T), K·e^(−rT))`: every relation here passes at 4 ε.
/// The rounding of the exponents (`bsm::price` docs) moves the price by
/// more than this, but it moves both sides of each relation alike.
const PRICE_TOLERANCE: f64 = 1.776_356_839_400_250_5e-15; // 8 ε

/// Relative tolerance of the parities of delta, `Δ_call − Δ_put =
/// e^((b−r)T)`, and of carry rho, `ρ_b,call − ρ_b,put = T·S·e^((b−r)T)`:
/// each side is one product with `N(±d1)`, and `N(x) + N(−x) = 1` holds
/// within 2 ε (`tests/normal.rs`, `SYMMETRY_TOLERANCE`).
const DELTA_TOLERANCE: f64 = 8.881_784_197_001_252e-16; // 4 ε

/// The domain predicate of the module docs, restated independently of
/// `Inputs::new`.
fn in_domain(p: &Parameters) -> bool {
    let price = |x: f64| (MIN_PRICE..=MAX_PRICE).contains(&x);
    let rate = |x: f64| (-MAX_RATE..=MAX_RATE).contains(&x);
    let std_dev = p.volatility * p.time.sqrt();
    let positive = p.volatility > 0.0 && p.time > 0.0;
    price(p.spot)
        && price(p.strike)
        && rate(p.rate)
        && rate(p.cost_of_carry)
        && (0.0..=MAX_VOLATILITY).contains(&p.volatility)
        && (0.0..=MAX_TIME).contains(&p.time)
        && !(positive && std_dev < MIN_STD_DEV)
}

/// Zero, a wide draw from `wide_low` or a typical one from `typical_low`,
/// up to `(1 + RANGE_MARGIN)·max`.
fn draw_scale(rng: &mut Rng, wide_low: f64, typical_low: f64, max: f64) -> f64 {
    let high = (1.0 + RANGE_MARGIN) * max;
    if rng.chance(ZERO_SHARE) {
        0.0
    } else if rng.chance(WIDE_SHARE) {
        rng.log_uniform(wide_low, high)
    } else {
        rng.log_uniform(typical_low, high)
    }
}

fn draw(rng: &mut Rng) -> Parameters {
    let wide = 1.0 + RANGE_MARGIN;
    let rate_bound = wide * MAX_RATE;
    let volatility = draw_scale(rng, WIDE_VOLATILITY, TYPICAL_VOLATILITY, MAX_VOLATILITY);
    let time = draw_scale(rng, WIDE_TIME, TYPICAL_TIME, MAX_TIME);
    let spot = rng.log_uniform(MIN_PRICE / wide, wide * MAX_PRICE);
    let rate = rng.uniform(-rate_bound, rate_bound);
    let cost_of_carry = rng.uniform(-rate_bound, rate_bound);
    let std_dev = volatility * time.sqrt();
    let strike = if std_dev > 0.0 && rng.chance(NEAR_SHARE) {
        // ln(F/K) within ±4 σ·√T of zero.
        let forward = spot * elementary::exp(cost_of_carry * time);
        forward * elementary::exp(rng.uniform(-4.0, 4.0) * std_dev)
    } else {
        rng.log_uniform(MIN_PRICE / wide, wide * MAX_PRICE)
    };
    Parameters {
        spot,
        strike,
        rate,
        cost_of_carry,
        volatility,
        time,
    }
}

/// `S·e^((b−r)T)` and `K·e^(−rT)`.
fn discounted(p: &Parameters) -> (f64, f64) {
    (
        p.spot * ((p.cost_of_carry - p.rate) * p.time).exp(),
        p.strike * (-p.rate * p.time).exp(),
    )
}

fn scale(p: &Parameters) -> f64 {
    let (spot, strike) = discounted(p);
    spot.max(strike)
}

/// Call and put prices, or `None` when `p` is outside the domain.
fn prices(p: &Parameters) -> Option<(f64, f64)> {
    let inputs = Inputs::new(*p).ok()?;
    Some((
        bsm::price(OptionType::Call, &inputs),
        bsm::price(OptionType::Put, &inputs),
    ))
}

/// Calls `check` on every drawn input inside the domain and asserts that
/// every other draw is rejected; `check` returns whether its invariants
/// applied to the input (a bumped input can leave the domain), and at
/// least `MIN_CHECKED` inputs must be checked.
fn for_each_input(
    mut check: impl FnMut(&Parameters, &Inputs) -> Result<bool, Box<dyn StdError>>,
) -> TestResult {
    let mut rng = Rng::new(SEED);
    let mut checked = 0;
    for _ in 0..DRAWS {
        let p = draw(&mut rng);
        match Inputs::new(p) {
            Ok(inputs) => {
                assert!(in_domain(&p), "accepted outside the domain: {p:?}");
                if check(&p, &inputs)? {
                    checked += 1;
                }
            }
            Err(error) => assert!(
                !in_domain(&p)
                    && matches!(
                        error,
                        Error::OutOfRange { .. } | Error::StdDevTooSmall { .. }
                    ),
                "{p:?}: {error:?}"
            ),
        }
    }
    assert!(checked >= MIN_CHECKED, "only {checked} inputs checked");
    Ok(())
}

#[test]
fn test_price_parity_bounds_and_sign_over_the_domain() -> TestResult {
    for_each_input(|p, inputs| {
        let call = bsm::price(OptionType::Call, inputs);
        let put = bsm::price(OptionType::Put, inputs);
        let (spot, strike) = discounted(p);
        let tolerance = PRICE_TOLERANCE * scale(p);
        // Hull, 8th ed., §10.3–10.4, with S replaced by the discounted
        // forward value S·e^((b−r)T).
        let holds = call >= 0.0
            && put >= 0.0
            && (call - put - (spot - strike)).abs() <= tolerance
            && call <= spot + tolerance
            && put <= strike + tolerance
            && call >= spot - strike - tolerance
            && put >= strike - spot - tolerance;
        assert!(holds, "{p:?}: call {call:e}, put {put:e}");
        Ok(true)
    })
}

/// Asserts that `bumped` moves the call price in the direction of
/// `call_sign` and the put price in that of `put_sign` (`1.0` up, `-1.0`
/// down), within the price tolerance; returns `false`, checking nothing,
/// when `bumped` leaves the domain.
fn assert_moves(p: &Parameters, bumped: &Parameters, call_sign: f64, put_sign: f64) -> bool {
    let (Some(before), Some(after)) = (prices(p), prices(bumped)) else {
        return false;
    };
    let tolerance = PRICE_TOLERANCE * scale(p).max(scale(bumped));
    assert!(
        call_sign * (after.0 - before.0) >= -tolerance
            && put_sign * (after.1 - before.1) >= -tolerance,
        "{p:?} -> {bumped:?}: call {:e} -> {:e}, put {:e} -> {:e}",
        before.0,
        after.0,
        before.1,
        after.1
    );
    true
}

#[test]
fn test_price_is_monotonic_in_spot_and_volatility() -> TestResult {
    for_each_input(|p, _| {
        let spot = Parameters {
            spot: p.spot * (1.0 + BUMP),
            ..*p
        };
        let spot_checked = assert_moves(p, &spot, 1.0, -1.0);
        let volatility = Parameters {
            volatility: p.volatility * (1.0 + BUMP),
            ..*p
        };
        let volatility_checked = assert_moves(p, &volatility, 1.0, 1.0);
        Ok(spot_checked && volatility_checked)
    })
}

#[test]
fn test_price_is_convex_in_strike() -> TestResult {
    for_each_input(|p, _| {
        let low = Parameters {
            strike: p.strike * (1.0 - BUMP),
            ..*p
        };
        let high = Parameters {
            strike: p.strike * (1.0 + BUMP),
            ..*p
        };
        let (Some(below), Some(mid), Some(above)) = (prices(&low), prices(p), prices(&high)) else {
            return Ok(false);
        };
        let tolerance = PRICE_TOLERANCE * scale(&high).max(scale(&low));
        assert!(
            below.0 + above.0 - 2.0 * mid.0 >= -tolerance
                && below.1 + above.1 - 2.0 * mid.1 >= -tolerance,
            "{p:?}: calls {:e} {:e} {:e}, puts {:e} {:e} {:e}",
            below.0,
            mid.0,
            above.0,
            below.1,
            mid.1,
            above.1
        );
        Ok(true)
    })
}

#[test]
fn test_greeks_are_finite_and_consistent_over_the_domain() -> TestResult {
    for_each_input(|p, inputs| {
        let (call, put) = match (
            bsm::greeks(OptionType::Call, inputs),
            bsm::greeks(OptionType::Put, inputs),
        ) {
            (Ok(call), Ok(put)) => (call, put),
            (call, put) => {
                // Only an option without time value has no Greeks.
                assert!(
                    p.volatility * p.time.sqrt() <= 0.0
                        && matches!(call, Err(Error::NoTimeValue))
                        && matches!(put, Err(Error::NoTimeValue)),
                    "{p:?}: {call:?}, {put:?}"
                );
                return Ok(false);
            }
        };
        let carry_factor = ((p.cost_of_carry - p.rate) * p.time).exp();
        let (spot, _) = discounted(p);
        let holds = greeks_are_finite(&call)
            && greeks_are_finite(&put)
            && call.gamma >= 0.0
            && call.vega >= 0.0
            && (call.delta - put.delta - carry_factor).abs() <= DELTA_TOLERANCE * carry_factor
            && (call.carry_rho - put.carry_rho - p.time * spot).abs()
                <= DELTA_TOLERANCE * p.time * spot;
        assert!(holds, "{p:?}: {call:?}, {put:?}");
        Ok(true)
    })
}

/// Absolute error of an implied volatility recovered by a round trip
/// where vega is at least `WELL_CONDITIONED` of the scale `M`. The price's
/// own error cancels in a round trip, so this holds the solver tighter than
/// the `2e-11` the `bsm::implied_volatility` docs give against exact prices.
const ROUND_TRIP_TOLERANCE: f64 = 1e-12;

/// Smallest `vega / M` at which a round trip is held to
/// `ROUND_TRIP_TOLERANCE`.
const WELL_CONDITIONED: f64 = 1e-3;

/// Absolute residual `|price(σ') − p|` of every implied volatility `σ'`,
/// as a fraction of `M`: the price error of `bsm::price` plus a last
/// step a few ulps wide.
const RESIDUAL_TOLERANCE: f64 = 1e-13;

#[test]
fn test_implied_volatility_round_trips_over_the_domain() -> TestResult {
    let mut recovered = 0;
    for_each_input(|p, inputs| {
        let mut solved = false;
        for option_type in [OptionType::Call, OptionType::Put] {
            let price = bsm::price(option_type, inputs);
            let quote = bsm::Quote {
                spot: p.spot,
                strike: p.strike,
                rate: p.rate,
                cost_of_carry: p.cost_of_carry,
                time: p.time,
                price,
            };
            let volatility = match bsm::implied_volatility(option_type, quote) {
                Ok(volatility) => volatility,
                // A price that rounds to a bound of its range, or whose
                // volatility the domain cannot hold, implies none.
                Err(
                    Error::NoTimeValue
                    | Error::OutOfRange { .. }
                    | Error::PriceOutsideBounds { .. },
                ) => continue,
                Err(error) => return Err(format!("{p:?} {option_type:?}: {error}").into()),
            };
            let solved_inputs = Inputs::new(Parameters { volatility, ..*p })?;
            let residual = (bsm::price(option_type, &solved_inputs) - price).abs();
            assert!(
                residual <= RESIDUAL_TOLERANCE * scale(p),
                "{p:?} {option_type:?}: {volatility} leaves {residual:e}"
            );
            let std_dev = p.volatility * p.time.sqrt();
            let d1 =
                (((p.spot / p.strike).ln() + p.cost_of_carry * p.time) / std_dev) + 0.5 * std_dev;
            let vega = discounted(p).0 * (-0.5 * d1 * d1).exp() * p.time.sqrt()
                / (2.0 * std::f64::consts::PI).sqrt();
            if vega >= WELL_CONDITIONED * scale(p) {
                assert!(
                    (volatility - p.volatility).abs() <= ROUND_TRIP_TOLERANCE,
                    "{p:?} {option_type:?}: {volatility}"
                );
                recovered += 1;
            }
            solved = true;
        }
        Ok(solved)
    })?;
    assert!(
        recovered >= MIN_CHECKED,
        "only {recovered} well-conditioned round trips"
    );
    Ok(())
}
