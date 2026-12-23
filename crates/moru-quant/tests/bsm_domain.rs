//! The input domain of `analytic::bsm` (module docs, *Domain*): inputs
//! outside it are rejected with typed errors, and at every corner of it
//! the price and every Greek are finite.

#![expect(
    clippy::disallowed_methods,
    reason = "std exp and ln compute expected values independently of math::elementary"
)]

mod common;

use std::error::Error as StdError;

use common::bsm::greeks_are_finite;
use moru_quant::analytic::OptionType;
use moru_quant::analytic::bsm::{
    self, Inputs, MAX_PRICE, MAX_RATE, MAX_TIME, MAX_VOLATILITY, MIN_PRICE, MIN_STD_DEV, Parameters,
};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

/// Relative slack on the price bounds for the rounding of the bound itself.
const BOUND_TOLERANCE: f64 = 1e-12;

const VALID: [f64; 6] = [100.0, 100.0, 0.05, 0.05, 0.2, 1.0];

fn new(v: [f64; 6]) -> Result<Inputs, Error> {
    Inputs::new(Parameters {
        spot: v[0],
        strike: v[1],
        rate: v[2],
        cost_of_carry: v[3],
        volatility: v[4],
        time: v[5],
    })
}

/// The next `f64` away from zero, or toward it for `toward_zero`.
fn beyond(bound: f64, toward_zero: bool) -> f64 {
    let bits = bound.to_bits();
    let away = if toward_zero { bits - 1 } else { bits + 1 };
    f64::from_bits(away)
}

#[test]
fn test_new_rejects_inputs_outside_the_domain() {
    let cases = [
        (0, Input::Spot, MIN_PRICE, MAX_PRICE),
        (1, Input::Strike, MIN_PRICE, MAX_PRICE),
        (2, Input::Rate, -MAX_RATE, MAX_RATE),
        (3, Input::CostOfCarry, -MAX_RATE, MAX_RATE),
        (4, Input::Volatility, 0.0, MAX_VOLATILITY),
        (5, Input::Time, 0.0, MAX_TIME),
    ];
    for (index, input, min, max) in cases {
        // Below a positive minimum and beyond either side of a signed range;
        // zero minima are covered by the `Negative` errors.
        let mut outside = vec![beyond(max, false)];
        if min > 0.0 {
            outside.push(beyond(min, true));
        } else if min < 0.0 {
            outside.push(beyond(min, false));
        }
        for bad in outside {
            let mut v = VALID;
            v[index] = bad;
            let result = new(v);
            let matched = matches!(
                result,
                Err(Error::OutOfRange { input: i, value, min: lo, max: hi, .. })
                    if i == input && value.to_bits() == bad.to_bits()
                        && lo.to_bits() == min.to_bits() && hi.to_bits() == max.to_bits()
            );
            assert!(matched, "{input} = {bad:e}: {result:?}");
            if let Err(error) = result {
                let message = error.to_string();
                assert!(message.contains(&input.to_string()), "{message}");
            }
        }
        for good in [min, max] {
            let mut v = VALID;
            v[index] = good;
            // σ = 0 and T = 0 are the intrinsic-value limits; T at its
            // maximum with σ = 0.2 is an ordinary option.
            assert!(new(v).is_ok(), "{input} = {good:e}: {:?}", new(v));
        }
    }
}

#[test]
fn test_new_rejects_a_tiny_positive_std_dev() {
    // σ·√T = σ with T = 1.
    let below = beyond(MIN_STD_DEV, true);
    let result = new([100.0, 100.0, 0.05, 0.05, below, 1.0]);
    assert!(
        matches!(result, Err(Error::StdDevTooSmall { value, min, .. })
            if value.to_bits() == below.to_bits() && min.to_bits() == MIN_STD_DEV.to_bits()),
        "{result:?}"
    );
    // σ·√T underflows to zero but σ and T are positive: still too small.
    let result = new([100.0, 100.0, 0.05, 0.05, 5e-324, 1e-10]);
    assert!(
        matches!(result, Err(Error::StdDevTooSmall { .. })),
        "{result:?}"
    );
    for volatility in [0.0, MIN_STD_DEV] {
        let result = new([100.0, 100.0, 0.05, 0.05, volatility, 1.0]);
        assert!(result.is_ok(), "σ = {volatility:e}: {result:?}");
    }
}

/// `σ`, `T` pairs at the edges of their ranges and of `σ·√T`.
const VOLATILITY_TIMES: [(f64, f64); 6] = [
    (MAX_VOLATILITY, MAX_TIME),
    // σ·√T = MIN_STD_DEV with the largest σ, so the smallest T.
    (MAX_VOLATILITY, 1e-18),
    (MIN_STD_DEV, 1.0),
    (1e-9, MAX_TIME),
    (1e-4, 1e-8),
    (0.2, 1.0),
];

#[test]
fn test_price_and_greeks_are_finite_at_the_domain_corners() -> TestResult {
    let prices = [MIN_PRICE, 1.0, MAX_PRICE];
    let rates = [-MAX_RATE, 0.0, MAX_RATE];
    for spot in prices {
        for strike in prices {
            for rate in rates {
                for carry in rates {
                    for (volatility, time) in VOLATILITY_TIMES {
                        let v = [spot, strike, rate, carry, volatility, time];
                        let inputs = new(v)?;
                        // Hull's no-arbitrage bounds c ≤ S and p ≤ K·e^(−rT)
                        // (8th ed., §10.3) with S replaced by the forward
                        // value S·e^((b−r)T) of the carry asset, and neither
                        // price below zero.
                        let bounds = [
                            (OptionType::Call, spot * ((carry - rate) * time).exp()),
                            (OptionType::Put, strike * (-rate * time).exp()),
                        ];
                        for (option_type, bound) in bounds {
                            let price = bsm::price(option_type, &inputs);
                            assert!(
                                price >= 0.0 && price <= bound * (1.0 + BOUND_TOLERANCE),
                                "{option_type:?} {v:?}: {price:e} vs {bound:e}"
                            );
                            let greeks = bsm::greeks(option_type, &inputs)?;
                            assert!(
                                greeks_are_finite(&greeks),
                                "{option_type:?} {v:?}: {greeks:?}"
                            );
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
