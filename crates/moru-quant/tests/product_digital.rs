//! European digital: strike validation, payoffs at and around the strike,
//! and the cell averages the grid engine starts from.
#![cfg(feature = "pricing")]
#![expect(
    clippy::disallowed_methods,
    reason = "std exp and ln compute expected values independently of math::elementary"
)]

use moru_quant::analytic::OptionType;
use moru_quant::engine::GridProduct;
use moru_quant::market::{CurveInterpolation, DiscountCurve, Snapshot, SnapshotParameters};
use moru_quant::product::{DigitalPayout, EuropeanDigital, ResolvedDigital};
use moru_quant::time::{Clocks, DiscountClock};
use moru_quant::{Error, Input};
use moru_types::time::Date;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const STRIKE: f64 = 95.0;

/// A made-up snapshot on Friday 2024-03-01.
fn market() -> Result<Snapshot, Error> {
    Snapshot::new(SnapshotParameters {
        valuation_date: Date::new(2024, 3, 1)?,
        clock: DiscountClock::Actual365Fixed,
        spot: 100.0,
        volatility: 0.2,
        discount: DiscountCurve::new(&[2.0], &[0.93], CurveInterpolation::LogLinearDiscount)?,
        dividend: DiscountCurve::new(&[2.0], &[0.97], CurveInterpolation::LogLinearDiscount)?,
    })
}

fn digital(payout: DigitalPayout, option_type: OptionType) -> Result<ResolvedDigital, Error> {
    EuropeanDigital::new(option_type, payout, STRIKE, Date::new(2024, 6, 3)?)?
        .resolve(&market()?, &Clocks::single(DiscountClock::Actual365Fixed))
}

#[test]
fn test_digital_refuses_a_strike_outside_the_bsm_domain() -> TestResult {
    let expiry = Date::new(2024, 6, 3)?;
    for (strike, check) in [
        (f64::NAN, "not finite"),
        (0.0, "not positive"),
        (1e101, "out of range"),
    ] {
        let result = EuropeanDigital::new(OptionType::Call, DigitalPayout::Cash, strike, expiry);
        assert!(
            matches!(
                result,
                Err(Error::NotFinite {
                    input: Input::Strike,
                    ..
                } | Error::NotPositive {
                    input: Input::Strike,
                    ..
                } | Error::OutOfRange {
                    input: Input::Strike,
                    ..
                })
            ),
            "{check}: {result:?}"
        );
    }
    Ok(())
}

#[test]
fn test_digital_pays_strictly_in_the_money() -> TestResult {
    // Below, at and above the strike; at it neither side pays.
    for (payout, option_type, paid) in [
        (DigitalPayout::Cash, OptionType::Call, [0.0_f64, 0.0, 1.0]),
        (DigitalPayout::Cash, OptionType::Put, [1.0, 0.0, 0.0]),
        (DigitalPayout::Asset, OptionType::Call, [0.0, 0.0, 110.5]),
        (DigitalPayout::Asset, OptionType::Put, [80.0, 0.0, 0.0]),
    ] {
        let option = digital(payout, option_type)?;
        for (spot, expected) in [80.0, STRIKE, 110.5].into_iter().zip(paid) {
            assert_eq!(
                option.payoff(spot)?.to_bits(),
                expected.to_bits(),
                "{payout:?} {option_type:?} {spot}"
            );
            // The grid trait's payoff is the same cash flow.
            assert_eq!(
                option.terminal(spot).to_bits(),
                expected.to_bits(),
                "terminal {payout:?} {option_type:?} {spot}"
            );
        }
        assert!(matches!(
            option.payoff(f64::NAN),
            Err(Error::NotFinite {
                input: Input::Spot,
                ..
            })
        ));
        assert!(matches!(
            option.payoff(-1e-300),
            Err(Error::Negative {
                input: Input::Spot,
                ..
            })
        ));
    }
    Ok(())
}

#[test]
fn test_digital_averages_the_cell_that_holds_the_strike() -> TestResult {
    // The node at ln S = ln K + 0.1 with half-step 0.3: its cell runs from
    // ln K − 0.2 to ln K + 0.4, two thirds of it above the strike. The
    // averages are uniform in ln S: the share above ln K for cash, and
    // (1/0.6)·∫ e^y dy over the share for the asset.
    let (spot, half) = (STRIKE * 0.1_f64.exp(), 0.3);
    let high = STRIKE * 0.4_f64.exp();
    let low = STRIKE * (-0.2_f64).exp();
    for (payout, option_type, expected) in [
        (DigitalPayout::Cash, OptionType::Call, 2.0 / 3.0),
        (DigitalPayout::Cash, OptionType::Put, 1.0 / 3.0),
        (
            DigitalPayout::Asset,
            OptionType::Call,
            (high - STRIKE) / 0.6,
        ),
        (DigitalPayout::Asset, OptionType::Put, (STRIKE - low) / 0.6),
    ] {
        let option = digital(payout, option_type)?;
        let average = option.terminal_over_cell(spot, half);
        assert!(
            (average - expected).abs() < 1e-13 * expected,
            "{payout:?} {option_type:?}: {average} against {expected}"
        );
        // A cell clear of the strike keeps the payoff at its node.
        for node in [STRIKE * 1.5, STRIKE / 1.5] {
            assert_eq!(
                option.terminal_over_cell(node, half).to_bits(),
                option.payoff(node)?.to_bits(),
                "{payout:?} {option_type:?} {node}"
            );
        }
    }
    Ok(())
}
