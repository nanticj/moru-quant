//! The analytic adaptor: European vanilla and digital prices against the
//! `bsm` closed forms on the same model inputs, the total-variance
//! identity of a trading-day clock, the zero-variance and zero-time limits
//! in closed form, and the snapshot checks.
#![cfg(feature = "pricing")]

use moru_quant::analytic::{OptionType, bsm};
use moru_quant::engine::analytic;
use moru_quant::market::{CurveInterpolation, DiscountCurve, Snapshot, SnapshotParameters};
use moru_quant::math::elementary;
use moru_quant::product::{DigitalPayout, EuropeanDigital, EuropeanVanilla};
use moru_quant::time::{Calendar, Clocks, DayCount, DiscountClock, Weekends};
use moru_quant::{Error, Input};
use moru_types::time::Date;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Relative agreement required with `bsm::price` on the same model inputs.
const RELATIVE: f64 = 1e-14;

/// A flat curve at continuously compounded `rate` with nodes to 3 years.
fn flat(rate: f64) -> Result<DiscountCurve, Error> {
    let times = [0.5, 1.0, 3.0];
    let factors = times.map(|t| elementary::exp(-rate * t));
    DiscountCurve::new(&times, &factors, CurveInterpolation::LogLinearDiscount)
}

/// A made-up snapshot on Friday 2024-03-01.
fn market(spot: f64, volatility: f64, rate: f64, dividend_yield: f64) -> Result<Snapshot, Error> {
    Snapshot::new(SnapshotParameters {
        valuation_date: Date::new(2024, 3, 1)?,
        clock: DiscountClock::Actual365Fixed,
        spot,
        volatility,
        discount: flat(rate)?,
        dividend: flat(dividend_yield)?,
    })
}

fn assert_relative(actual: f64, expected: f64, what: &str) {
    let error = (actual - expected).abs() / expected.abs();
    assert!(
        error <= RELATIVE,
        "{what}: {actual} vs {expected} ({error:e})"
    );
}

#[test]
fn test_adaptor_equals_bsm_price_on_a_single_clock() -> TestResult {
    let (spot, volatility, rate, dividend_yield) = (100.0, 0.25, 0.05, 0.02);
    let snapshot = market(spot, volatility, rate, dividend_yield)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    // 2024-03-01 to 2024-08-30: 182 days.
    let expiry = Date::new(2024, 8, 30)?;
    let time = 182.0 / 365.0;
    for option_type in [OptionType::Call, OptionType::Put] {
        for strike in [80.0, 100.0, 125.0] {
            let option =
                EuropeanVanilla::new(option_type, strike, expiry)?.resolve(&snapshot, &clocks)?;
            let inputs = bsm::Inputs::new(bsm::Parameters {
                spot,
                strike,
                rate,
                cost_of_carry: rate - dividend_yield,
                volatility,
                time,
            })?;
            let expected = bsm::price(option_type, &inputs);
            assert_relative(
                analytic::price(&option, &snapshot)?,
                expected,
                &format!("{option_type:?} {strike}"),
            );
        }
    }
    Ok(())
}

#[test]
fn test_trading_day_clock_prices_the_total_variance() -> TestResult {
    // With r = q = 0 a European price depends on σ and time only through
    // σ²·T, so on a trading-day clock it is `bsm::price` at T = T_v,
    // whatever the volatility mapping.
    let (spot, volatility) = (100.0, 0.3);
    let snapshot = market(spot, volatility, 0.0, 0.0)?;
    // A made-up holiday on Wednesday 2024-03-06; to Friday 2024-03-15 the
    // business days in [start, end), counted by hand, are 9.
    let calendar = Calendar::new(&[Date::new(2024, 3, 6)?], Weekends::Closed);
    let clocks = Clocks::new(
        DiscountClock::Actual365Fixed,
        DayCount::Business252(&calendar),
    );
    let expiry = Date::new(2024, 3, 15)?;
    for option_type in [OptionType::Call, OptionType::Put] {
        for strike in [95.0, 100.0, 104.0] {
            let option =
                EuropeanVanilla::new(option_type, strike, expiry)?.resolve(&snapshot, &clocks)?;
            let inputs = bsm::Inputs::new(bsm::Parameters {
                spot,
                strike,
                rate: 0.0,
                cost_of_carry: 0.0,
                volatility,
                time: 9.0 / 252.0,
            })?;
            let expected = bsm::price(option_type, &inputs);
            assert_relative(
                analytic::price(&option, &snapshot)?,
                expected,
                &format!("{option_type:?} {strike}"),
            );
        }
    }
    Ok(())
}

#[test]
fn test_zero_variance_time_gives_the_discounted_intrinsic_value() -> TestResult {
    let (spot, rate, dividend_yield) = (100.0, 0.05, 0.02);
    let snapshot = market(spot, 0.4, rate, dividend_yield)?;
    let calendar = Calendar::new(&[], Weekends::Closed);
    let clocks = Clocks::new(
        DiscountClock::Actual365Fixed,
        DayCount::Business252(&calendar),
    );
    // Valued on Saturday 2024-03-02, expiring Monday 2024-03-04: no
    // business day in between, so T_v = 0 while T_d = 2/365.
    let weekend = Snapshot::new(SnapshotParameters {
        valuation_date: Date::new(2024, 3, 2)?,
        clock: snapshot.clock(),
        spot,
        volatility: snapshot.volatility(),
        discount: snapshot.discount().clone(),
        dividend: snapshot.dividend().clone(),
    })?;
    let time = 2.0 / 365.0;
    let discounted_spot = spot * elementary::exp(-dividend_yield * time);
    for (option_type, strike) in [(OptionType::Call, 90.0), (OptionType::Put, 110.0)] {
        let option = EuropeanVanilla::new(option_type, strike, Date::new(2024, 3, 4)?)?
            .resolve(&weekend, &clocks)?;
        assert_eq!(option.variance_time().years().to_bits(), 0.0_f64.to_bits());
        let discounted_strike = strike * elementary::exp(-rate * time);
        let expected = match option_type {
            OptionType::Call => discounted_spot - discounted_strike,
            _ => discounted_strike - discounted_spot,
        };
        assert_relative(
            analytic::price(&option, &weekend)?,
            expected,
            &format!("{option_type:?}"),
        );
    }
    // Out of the money with no variance left: worth nothing.
    let option = EuropeanVanilla::new(OptionType::Call, 110.0, Date::new(2024, 3, 4)?)?
        .resolve(&weekend, &clocks)?;
    assert_eq!(
        analytic::price(&option, &weekend)?.to_bits(),
        0.0_f64.to_bits()
    );
    Ok(())
}

#[test]
fn test_expiry_on_the_valuation_date_gives_the_intrinsic_value() -> TestResult {
    let snapshot = market(100.0, 0.4, 0.05, 0.02)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let today = snapshot.valuation_date();
    for (option_type, strike, intrinsic) in [
        (OptionType::Call, 90.0, 10.0),
        (OptionType::Put, 90.0, 0.0),
        (OptionType::Put, 112.5, 12.5),
    ] {
        let option =
            EuropeanVanilla::new(option_type, strike, today)?.resolve(&snapshot, &clocks)?;
        let price = analytic::price(&option, &snapshot)?;
        assert_eq!(
            price.to_bits(),
            f64::to_bits(intrinsic),
            "{option_type:?} {strike}"
        );
    }
    Ok(())
}

#[test]
fn test_adaptor_reads_the_scenario_snapshot() -> TestResult {
    // A snapshot of the same date and clock with another spot or
    // volatility is a scenario: the resolved option prices on it.
    let base = market(100.0, 0.2, 0.03, 0.01)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let option = EuropeanVanilla::new(OptionType::Call, 100.0, Date::new(2024, 9, 2)?)?
        .resolve(&base, &clocks)?;
    let price = analytic::price(&option, &base)?;
    let higher_spot = analytic::price(&option, &market(110.0, 0.2, 0.03, 0.01)?)?;
    let higher_volatility = analytic::price(&option, &market(100.0, 0.3, 0.03, 0.01)?)?;
    assert!(higher_spot > price + 5.0, "{higher_spot} vs {price}");
    assert!(
        higher_volatility > price + 1.0,
        "{higher_volatility} vs {price}"
    );
    Ok(())
}

#[test]
fn test_adaptor_refuses_another_valuation_date_and_short_curves() -> TestResult {
    let snapshot = market(100.0, 0.2, 0.03, 0.01)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let option = EuropeanVanilla::new(OptionType::Put, 100.0, Date::new(2024, 9, 2)?)?
        .resolve(&snapshot, &clocks)?;
    let later = Snapshot::new(SnapshotParameters {
        valuation_date: Date::new(2024, 3, 4)?,
        clock: snapshot.clock(),
        spot: snapshot.spot(),
        volatility: snapshot.volatility(),
        discount: snapshot.discount().clone(),
        dividend: snapshot.dividend().clone(),
    })?;
    assert!(matches!(
        analytic::price(&option, &later),
        Err(Error::ValuationDateMismatch { resolved, snapshot: other, .. })
            if resolved == snapshot.valuation_date() && other == later.valuation_date()
    ));
    // The curves end at 3 years.
    let long = EuropeanVanilla::new(OptionType::Put, 100.0, Date::new(2027, 6, 1)?)?
        .resolve(&snapshot, &clocks)?;
    assert!(matches!(
        analytic::price(&long, &snapshot),
        Err(Error::OutOfRange {
            input: Input::DiscountTime,
            ..
        })
    ));
    Ok(())
}

#[test]
fn test_adaptor_prices_digitals_by_their_closed_forms() -> TestResult {
    let (spot, volatility, rate, dividend_yield) = (100.0, 0.25, 0.05, 0.02);
    let snapshot = market(spot, volatility, rate, dividend_yield)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    // 2024-03-01 to 2024-08-30: 182 days.
    let expiry = Date::new(2024, 8, 30)?;
    let inputs = |strike| {
        bsm::Inputs::new(bsm::Parameters {
            spot,
            strike,
            rate,
            cost_of_carry: rate - dividend_yield,
            volatility,
            time: 182.0 / 365.0,
        })
    };
    for option_type in [OptionType::Call, OptionType::Put] {
        for strike in [80.0, 100.0, 125.0] {
            for (payout, expected) in [
                (
                    DigitalPayout::Cash,
                    bsm::cash_or_nothing(option_type, &inputs(strike)?),
                ),
                (
                    DigitalPayout::Asset,
                    bsm::asset_or_nothing(option_type, &inputs(strike)?),
                ),
            ] {
                let option = EuropeanDigital::new(option_type, payout, strike, expiry)?
                    .resolve(&snapshot, &clocks)?;
                assert_relative(
                    analytic::price_digital(&option, &snapshot)?,
                    expected,
                    &format!("{payout:?} {option_type:?} {strike}"),
                );
            }
        }
    }
    // Priced only on the valuation date it was resolved against.
    let option = EuropeanDigital::new(OptionType::Call, DigitalPayout::Cash, 100.0, expiry)?
        .resolve(&snapshot, &clocks)?;
    let later = Snapshot::new(SnapshotParameters {
        valuation_date: Date::new(2024, 3, 4)?,
        clock: DiscountClock::Actual365Fixed,
        spot,
        volatility,
        discount: flat(rate)?,
        dividend: flat(dividend_yield)?,
    })?;
    assert!(matches!(
        analytic::price_digital(&option, &later),
        Err(Error::ValuationDateMismatch { .. })
    ));
    Ok(())
}
