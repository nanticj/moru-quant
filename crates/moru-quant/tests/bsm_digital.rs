//! `analytic::bsm` digitals against published examples, the strike
//! derivative of the vanilla price, parities and the zero-deviation limits.

mod common;

use std::error::Error as StdError;

use common::bsm::{Values, inputs};
use moru_quant::analytic::OptionType;
use moru_quant::analytic::bsm;

type TestResult = Result<(), Box<dyn StdError>>;

/// Inputs `(S, K, r, b, σ, T)` across moneyness, carry and maturity.
const CASES: [Values; 6] = [
    (100.0, 100.0, 0.05, 0.02, 0.25, 1.0),
    (100.0, 80.0, 0.06, 0.0, 0.35, 0.75),
    (70.0, 65.0, 0.07, 0.02, 0.27, 0.5),
    (100.0, 130.0, -0.01, 0.03, 0.4, 3.0),
    (50.0, 20.0, 0.1, -0.05, 0.8, 0.1),
    (1.2, 1.1, 0.02, 0.01, 0.1, 10.0),
];

/// Relative bump of the strike in the central difference.
const STRIKE_BUMP: f64 = 1e-4;

/// Tolerance of the central difference: its truncation error
/// `(ΔK)²·∂³V/∂K³/6` and rounding `ε·V/ΔK` are both below 1e-8 here.
const DIFFERENCE_TOLERANCE: f64 = 1e-7;

#[test]
fn test_digital_matches_published_values() -> TestResult {
    // E. G. Haug, Option Pricing Formulas, McGraw-Hill, 1998, pp. 88 and
    // 90, as quoted in `quantlib:test-suite/digitaloption.cpp`
    // (https://github.com/lballabio/QuantLib, read 2026-12-14; Unverified
    // against the book). An independent evaluation of the closed form
    // (Python math.erfc, 2026-12-14) gives 2.671046 and 20.206947.
    let cash = inputs((100.0, 80.0, 0.06, 0.0, 0.35, 0.75))?;
    let cash_put = 10.0 * bsm::cash_or_nothing(OptionType::Put, &cash);
    assert!((cash_put - 2.6710).abs() < 5e-5, "{cash_put}");
    let asset = inputs((70.0, 65.0, 0.07, 0.02, 0.27, 0.5))?;
    let asset_put = bsm::asset_or_nothing(OptionType::Put, &asset);
    assert!((asset_put - 20.2069).abs() < 5e-5, "{asset_put}");
    Ok(())
}

#[test]
fn test_cash_or_nothing_is_minus_the_strike_derivative_of_the_vanilla() -> TestResult {
    // A cash-or-nothing call is −∂C/∂K and a put ∂P/∂K (Breeden and
    // Litzenberger, J. Business 51(4), 1978).
    for (spot, strike, rate, carry, volatility, time) in CASES {
        let bump = strike * STRIKE_BUMP;
        let up = inputs((spot, strike + bump, rate, carry, volatility, time))?;
        let down = inputs((spot, strike - bump, rate, carry, volatility, time))?;
        let at = inputs((spot, strike, rate, carry, volatility, time))?;
        for (option_type, sign) in [(OptionType::Call, -1.0), (OptionType::Put, 1.0)] {
            let slope =
                (bsm::price(option_type, &up) - bsm::price(option_type, &down)) / (2.0 * bump);
            let digital = bsm::cash_or_nothing(option_type, &at);
            assert!(
                (sign * slope - digital).abs() < DIFFERENCE_TOLERANCE,
                "{option_type:?} K {strike}: {} against {digital}",
                sign * slope
            );
        }
    }
    Ok(())
}

#[test]
fn test_digitals_satisfy_their_parities() -> TestResult {
    for values in CASES {
        let (_, strike, ..) = values;
        let at = inputs(values)?;
        let cash = [OptionType::Call, OptionType::Put].map(|t| bsm::cash_or_nothing(t, &at));
        let asset = [OptionType::Call, OptionType::Put].map(|t| bsm::asset_or_nothing(t, &at));
        // Call and put together pay the unit, or the underlying, always.
        let discount = cash[0] + cash[1];
        let forward = asset[0] + asset[1];
        let (call, put) = (
            bsm::price(OptionType::Call, &at),
            bsm::price(OptionType::Put, &at),
        );
        // A vanilla is an asset-or-nothing less K cash-or-nothing options.
        assert!((asset[0] - strike * cash[0] - call).abs() < 1e-12 * forward);
        assert!((strike * cash[1] - asset[1] - put).abs() < 1e-12 * forward);
        // Vanilla put–call parity C − P = S·e^((b−r)T) − K·e^(−rT).
        assert!((call - put - (forward - strike * discount)).abs() < 1e-12 * forward);
    }
    Ok(())
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "std exp computes the expected value independently of math::elementary"
)]
fn test_digital_parities_give_the_discount_factor_and_the_forward() -> TestResult {
    for (spot, strike, rate, carry, volatility, time) in CASES {
        let at = inputs((spot, strike, rate, carry, volatility, time))?;
        let cash = bsm::cash_or_nothing(OptionType::Call, &at)
            + bsm::cash_or_nothing(OptionType::Put, &at);
        let asset = bsm::asset_or_nothing(OptionType::Call, &at)
            + bsm::asset_or_nothing(OptionType::Put, &at);
        let discount = (-rate * time).exp();
        let forward = spot * ((carry - rate) * time).exp();
        assert!((cash - discount).abs() < 1e-14, "{cash} against {discount}");
        assert!(
            (asset - forward).abs() < 1e-14 * forward,
            "{asset} against {forward}"
        );
    }
    Ok(())
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "std exp computes the expected value independently of math::elementary"
)]
fn test_digital_at_zero_deviation_is_its_limit() -> TestResult {
    // σ·√T = 0: the payout discounted if the forward is in the money,
    // nothing if out of it, half at it, where N(d) → N(0) = ½.
    for (option_type, strike, cash, asset) in [
        (OptionType::Call, 90.0, 1.0, 1.0),
        (OptionType::Call, 110.0, 0.0, 0.0),
        (OptionType::Put, 90.0, 0.0, 0.0),
        (OptionType::Put, 110.0, 1.0, 1.0),
        (OptionType::Call, 100.0, 0.5, 0.5),
        (OptionType::Put, 100.0, 0.5, 0.5),
    ] {
        // b = 0: the forward is the spot, 100.
        for (volatility, time) in [(0.0, 2.0), (0.3, 0.0)] {
            let at = inputs((100.0, strike, 0.05, 0.0, volatility, time))?;
            let discount = (-0.05 * time).exp();
            let forward = 100.0 * discount;
            let (got_cash, got_asset) = (
                bsm::cash_or_nothing(option_type, &at),
                bsm::asset_or_nothing(option_type, &at),
            );
            assert!(
                (got_cash - cash * discount).abs() < 1e-15,
                "{option_type:?} K {strike}"
            );
            assert!(
                (got_asset - asset * forward).abs() < 1e-13,
                "{option_type:?} K {strike}"
            );
        }
    }
    Ok(())
}

#[test]
fn test_digital_approaches_its_limit_as_the_deviation_shrinks() -> TestResult {
    // Continuity at σ → 0 at the forward: at σ·√T = 1e-6, d2 = −5e-7 and
    // N(d2) is ½ within 2e-7.
    let at = inputs((100.0, 100.0, 0.05, 0.0, 1e-6, 1.0))?;
    let zero = inputs((100.0, 100.0, 0.05, 0.0, 0.0, 1.0))?;
    for option_type in [OptionType::Call, OptionType::Put] {
        let (small, limit) = (
            bsm::cash_or_nothing(option_type, &at),
            bsm::cash_or_nothing(option_type, &zero),
        );
        assert!(
            (small - limit).abs() < 2e-7,
            "{option_type:?}: {small} against {limit}"
        );
    }
    Ok(())
}
