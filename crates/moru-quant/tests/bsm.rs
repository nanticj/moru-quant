//! `analytic::bsm` against published examples, limits and the error paths.

#![expect(
    clippy::disallowed_methods,
    reason = "std exp and ln compute expected values independently of math::elementary"
)]

mod common;

use std::error::Error as StdError;

use common::bsm::{Values, inputs, parameters};
use moru_quant::analytic::OptionType;
use moru_quant::analytic::bsm::{self, Inputs};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

/// Absolute tolerance of the zero-volatility and zero-time limits.
const LIMIT_TOLERANCE: f64 = 1e-12;

/// A published example: inputs, option type, printed price and the
/// half-unit of its last printed digit.
struct Published {
    source: &'static str,
    inputs: (f64, f64, f64, f64, f64, f64),
    option_type: OptionType,
    price: f64,
    half_unit: f64,
}

/// Inputs are `(S, K, r, b, σ, T)`. Haug's values are from E. G. Haug, *The
/// Complete Guide to Option Pricing Formulas*, 2nd ed., McGraw-Hill, 2007,
/// chapter 1, by section; inputs as printed. Hull's are from the example
/// each entry names (Unverified: the values of both books were not
/// rechecked against print, 2026-12-23). `tests/bsm_implied.rs`
/// checks the price's kernels against an independent reference too: the
/// solver inverts the decimal prices of `tests/vectors/implied_volatility.py`
/// through them.
const PUBLISHED: [Published; 6] = [
    Published {
        // Black–Scholes: b = r.
        source: "Haug (2007) §1.1.1 Black–Scholes",
        inputs: (60.0, 65.0, 0.08, 0.08, 0.30, 0.25),
        option_type: OptionType::Call,
        price: 2.1334,
        half_unit: 5e-5,
    },
    Published {
        // Merton, dividend yield q = 0.05: b = r − q.
        source: "Haug (2007) §1.1.2 Merton",
        inputs: (100.0, 95.0, 0.10, 0.05, 0.20, 0.5),
        option_type: OptionType::Put,
        price: 2.4648,
        half_unit: 5e-5,
    },
    Published {
        // Black-76 on a futures price: b = 0.
        source: "Haug (2007) §1.1.3 Black-76",
        inputs: (19.0, 19.0, 0.10, 0.0, 0.28, 0.75),
        option_type: OptionType::Call,
        price: 1.7011,
        half_unit: 5e-5,
    },
    Published {
        // Garman–Kohlhagen, r_f = 0.08: b = r − r_f (the printed symbols;
        // the prose swaps the two rates).
        source: "Haug (2007) §1.1.5 Garman–Kohlhagen",
        inputs: (1.56, 1.60, 0.06, -0.02, 0.12, 0.5),
        option_type: OptionType::Call,
        price: 0.0291,
        half_unit: 5e-5,
    },
    Published {
        // J. C. Hull, Options, Futures, and Other Derivatives, 8th ed.,
        // Pearson, 2012, Example 14.6 (pp. 315–316).
        source: "Hull (8th ed.) Example 14.6 (call)",
        inputs: (42.0, 40.0, 0.10, 0.10, 0.20, 0.5),
        option_type: OptionType::Call,
        price: 4.76,
        half_unit: 5e-3,
    },
    Published {
        source: "Hull (8th ed.) Example 14.6 (put)",
        inputs: (42.0, 40.0, 0.10, 0.10, 0.20, 0.5),
        option_type: OptionType::Put,
        price: 0.81,
        half_unit: 5e-3,
    },
];

#[test]
fn test_price_matches_published_examples() -> TestResult {
    for example in &PUBLISHED {
        let price = bsm::price(example.option_type, &inputs(example.inputs)?);
        assert!(
            (price - example.price).abs() <= example.half_unit,
            "{}: got {price}, published {}",
            example.source,
            example.price
        );
    }
    Ok(())
}

#[test]
fn test_price_zero_volatility_gives_discounted_intrinsic_value() -> TestResult {
    let (strike, time) = (100.0, 2.0);
    // The last case is S = K with b = 0, so ln(S/K) + b·T is exactly 0 and,
    // without the σ·√T = 0 branch, d1 would be 0/0.
    for (spot, rate, carry) in [(120.0, 0.05, 0.02), (80.0, 0.05, 0.02), (100.0, 0.03, 0.0)] {
        let inputs = Inputs::new(parameters(spot, strike, rate, carry, 0.0, time))?;
        let forward_value = spot * ((carry - rate) * time).exp();
        let strike_value = strike * (-rate * time).exp();
        let call = bsm::price(OptionType::Call, &inputs);
        let put = bsm::price(OptionType::Put, &inputs);
        let expected_call = (forward_value - strike_value).max(0.0);
        let expected_put = (strike_value - forward_value).max(0.0);
        assert!(
            (call - expected_call).abs() <= LIMIT_TOLERANCE,
            "call at S={spot}: {call}"
        );
        assert!(
            (put - expected_put).abs() <= LIMIT_TOLERANCE,
            "put at S={spot}: {put}"
        );
    }
    Ok(())
}

#[test]
fn test_price_zero_time_gives_intrinsic_value() -> TestResult {
    let strike = 100.0;
    for spot in [80.0, 100.0, 120.0] {
        let inputs = Inputs::new(parameters(spot, strike, 0.05, 0.02, 0.3, 0.0))?;
        let call = bsm::price(OptionType::Call, &inputs);
        let put = bsm::price(OptionType::Put, &inputs);
        let expected_call = f64::max(spot - strike, 0.0);
        let expected_put = f64::max(strike - spot, 0.0);
        assert!(
            (call - expected_call).abs() <= LIMIT_TOLERANCE,
            "call at S={spot}: {call}"
        );
        assert!(
            (put - expected_put).abs() <= LIMIT_TOLERANCE,
            "put at S={spot}: {put}"
        );
    }
    Ok(())
}

#[test]
fn test_new_rejects_invalid_inputs() {
    let valid = [100.0, 100.0, 0.05, 0.05, 0.2, 1.0];
    let cases = [
        (0, f64::NAN, Input::Spot, "not finite"),
        (0, f64::INFINITY, Input::Spot, "not finite"),
        (0, 0.0, Input::Spot, "not positive"),
        (0, -1.0, Input::Spot, "not positive"),
        (1, f64::NEG_INFINITY, Input::Strike, "not finite"),
        (1, 0.0, Input::Strike, "not positive"),
        (2, f64::NAN, Input::Rate, "not finite"),
        (3, f64::INFINITY, Input::CostOfCarry, "not finite"),
        (4, f64::NAN, Input::Volatility, "not finite"),
        (4, -0.2, Input::Volatility, "negative"),
        (5, f64::INFINITY, Input::Time, "not finite"),
        (5, -1.0, Input::Time, "negative"),
    ];
    for (index, bad, input, kind) in cases {
        let mut v = valid;
        v[index] = bad;
        let result = Inputs::new(parameters(v[0], v[1], v[2], v[3], v[4], v[5]));
        let matched = match (kind, result) {
            (
                "not finite",
                Err(Error::NotFinite {
                    input: i, value, ..
                }),
            ) => i == input && value.to_bits() == bad.to_bits(),
            (
                "not positive",
                Err(Error::NotPositive {
                    input: i, value, ..
                }),
            ) => i == input && value.to_bits() == bad.to_bits(),
            (
                "negative",
                Err(Error::Negative {
                    input: i, value, ..
                }),
            ) => i == input && value.to_bits() == bad.to_bits(),
            _ => false,
        };
        assert!(matched, "{input} = {bad}: expected {kind}, got {result:?}");
    }
}

#[test]
fn test_error_display_names_input_and_value() {
    let message = error_message((100.0, 100.0, 0.05, 0.05, -0.2, 1.0));
    assert!(
        message.contains("volatility") && message.contains("-0.2"),
        "{message}"
    );
    let message = error_message((100.0, 100.0, 0.05, f64::NAN, 0.2, 1.0));
    assert!(
        message.contains("cost of carry") && message.contains("NaN"),
        "{message}"
    );
    // A tiny value prints in exponent form, not as 320 digits.
    let message = error_message((-1e-320, 100.0, 0.05, 0.05, 0.2, 1.0));
    assert!(message.contains("e-320"), "{message}");
}

/// The message of the error `inputs` returns for `values`, or a note that
/// it returned none.
fn error_message(values: Values) -> String {
    match inputs(values) {
        Err(error) => error.to_string(),
        Ok(_) => format!("no error for {values:?}"),
    }
}

#[test]
fn test_price_is_never_negative_at_large_d_with_near_zero_std_dev() -> TestResult {
    // σ·√T near `bsm::MIN_STD_DEV` and |d| up to about 40, where two terms
    // that each round correctly cancel below zero: unclamped, the call
    // evaluates to −5.4e−323 and the put to −5e−324.
    let cases = [
        (
            OptionType::Call,
            (
                100.00670169883654,
                100.0,
                0.25072290416502474,
                -0.41288519165931215,
                2.747593571823185e-5,
                0.0001979113802382868,
            ),
        ),
        (
            OptionType::Put,
            (
                99.99990131616946,
                100.0,
                -0.46683366429330364,
                0.31082651048344523,
                7.830141465402553e-6,
                5.417148465822316e-6,
            ),
        ),
    ];
    for (option_type, values) in cases {
        let price = bsm::price(option_type, &inputs(values)?);
        assert!(price >= 0.0, "{option_type:?} at {values:?}: {price:e}");
    }
    Ok(())
}

#[test]
fn test_price_at_the_widest_spot_strike_ratio() -> TestResult {
    // σ·√T = 0.2 against |ln(S/K)| = 200·ln 10 ≈ 460.5 puts |d1| and |d2|
    // near 2300, so the price is the discounted intrinsic value (r = b = 0:
    // S − K or K − S).
    for (spot, strike) in [(1e100, 1e-100), (1e-100, 1e100)] {
        let inputs = Inputs::new(parameters(spot, strike, 0.0, 0.0, 0.2, 1.0))?;
        let call = bsm::price(OptionType::Call, &inputs);
        let put = bsm::price(OptionType::Put, &inputs);
        let intrinsic = (spot - strike).abs();
        let (in_the_money, out_of_the_money) = if spot > strike {
            (call, put)
        } else {
            (put, call)
        };
        assert!(
            (in_the_money / intrinsic - 1.0).abs() < LIMIT_TOLERANCE,
            "S = {spot}, K = {strike}: {in_the_money} vs {intrinsic}"
        );
        // A call is worth at most S, a put at most K (r = b = 0), so the
        // out-of-the-money side is bounded by the smaller of the two.
        assert!(
            out_of_the_money <= spot.min(strike),
            "S = {spot}, K = {strike}: {out_of_the_money}"
        );
    }
    Ok(())
}
