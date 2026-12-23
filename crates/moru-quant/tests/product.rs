//! Market snapshot and European vanilla resolution: validation at the
//! boundary, times against hand counts on made-up calendars, and payoffs.
#![cfg(feature = "pricing")]

use moru_quant::analytic::OptionType;
use moru_quant::analytic::bsm::{MAX_PRICE, MAX_VOLATILITY, MIN_PRICE};
use moru_quant::market::{CurveInterpolation, DiscountCurve, Snapshot, SnapshotParameters};
use moru_quant::product::EuropeanVanilla;
use moru_quant::time::{Calendar, Clocks, DayCount, DiscountClock, Weekends};
use moru_quant::{Error, Input};
use moru_types::time::Date;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Made-up market parts on Friday 2024-03-01.
fn parameters(spot: f64, volatility: f64) -> Result<SnapshotParameters, Error> {
    Ok(SnapshotParameters {
        valuation_date: Date::new(2024, 3, 1)?,
        clock: DiscountClock::Actual365Fixed,
        spot,
        volatility,
        discount: DiscountCurve::new(
            &[0.5, 2.0],
            &[0.98, 0.93],
            CurveInterpolation::LogLinearDiscount,
        )?,
        dividend: DiscountCurve::new(&[2.0], &[0.97], CurveInterpolation::LinearZeroRate)?,
    })
}

#[test]
fn test_snapshot_refuses_spot_and_volatility_outside_the_bsm_domain() -> TestResult {
    for (spot, volatility) in [(MIN_PRICE, 0.0), (MAX_PRICE, MAX_VOLATILITY), (100.0, 0.2)] {
        assert!(
            Snapshot::new(parameters(spot, volatility)?).is_ok(),
            "{spot} {volatility}"
        );
    }
    let refused = |spot, volatility| parameters(spot, volatility).and_then(Snapshot::new).err();
    assert!(matches!(
        refused(0.0, 0.2),
        Some(Error::NotPositive {
            input: Input::Spot,
            ..
        })
    ));
    assert!(matches!(
        refused(f64::NAN, 0.2),
        Some(Error::NotFinite {
            input: Input::Spot,
            ..
        })
    ));
    assert!(matches!(
        refused(MIN_PRICE.next_down(), 0.2),
        Some(Error::OutOfRange {
            input: Input::Spot,
            ..
        })
    ));
    assert!(matches!(
        refused(MAX_PRICE.next_up(), 0.2),
        Some(Error::OutOfRange {
            input: Input::Spot,
            ..
        })
    ));
    assert!(matches!(
        refused(100.0, -0.1),
        Some(Error::Negative {
            input: Input::Volatility,
            ..
        })
    ));
    assert!(matches!(
        refused(100.0, MAX_VOLATILITY.next_up()),
        Some(Error::OutOfRange {
            input: Input::Volatility,
            ..
        })
    ));
    // The spot is checked first.
    assert!(matches!(
        refused(0.0, -0.1),
        Some(Error::NotPositive {
            input: Input::Spot,
            ..
        })
    ));
    Ok(())
}

#[test]
fn test_european_refuses_a_strike_outside_the_bsm_domain() -> TestResult {
    let expiry = Date::new(2024, 6, 3)?;
    for strike in [MIN_PRICE, 100.0, MAX_PRICE] {
        assert!(
            EuropeanVanilla::new(OptionType::Call, strike, expiry).is_ok(),
            "{strike}"
        );
    }
    let refused = |strike| EuropeanVanilla::new(OptionType::Put, strike, expiry).err();
    assert!(matches!(
        refused(0.0),
        Some(Error::NotPositive {
            input: Input::Strike,
            ..
        })
    ));
    assert!(matches!(
        refused(f64::INFINITY),
        Some(Error::NotFinite {
            input: Input::Strike,
            ..
        })
    ));
    assert!(matches!(
        refused(MAX_PRICE.next_up()),
        Some(Error::OutOfRange {
            input: Input::Strike,
            ..
        })
    ));
    Ok(())
}

#[test]
fn test_european_resolves_to_both_clocks_without_dates() -> TestResult {
    let market = Snapshot::new(parameters(100.0, 0.2)?)?;
    // A made-up holiday on Wednesday 2024-03-06.
    let calendar = Calendar::new(&[Date::new(2024, 3, 6)?], Weekends::Closed);
    let clocks = Clocks::new(
        DiscountClock::Actual365Fixed,
        DayCount::Business252(&calendar),
    );
    // Friday 2024-03-01 to Friday 2024-03-15: 14 days; business days in
    // [start, end), counted by hand: Mar 1, 4, 5, 7, 8, 11–14 = 9.
    let option = EuropeanVanilla::new(OptionType::Put, 95.0, Date::new(2024, 3, 15)?)?;
    let resolved = option.resolve(&market, &clocks)?;
    assert_eq!(
        resolved.expiry().years().to_bits(),
        (14.0_f64 / 365.0).to_bits()
    );
    assert_eq!(
        resolved.variance_time().years().to_bits(),
        (9.0_f64 / 252.0).to_bits()
    );
    assert_eq!(resolved.option_type(), OptionType::Put);
    assert_eq!(resolved.strike().to_bits(), 95.0_f64.to_bits());
    // Expiring on the valuation date: both times zero.
    let today = EuropeanVanilla::new(OptionType::Call, 95.0, market.valuation_date())?;
    let resolved = today.resolve(&market, &clocks)?;
    assert_eq!(resolved.expiry().years().to_bits(), 0.0_f64.to_bits());
    assert_eq!(
        resolved.variance_time().years().to_bits(),
        0.0_f64.to_bits()
    );
    Ok(())
}

#[test]
fn test_european_refuses_an_expiry_before_the_valuation_date() -> TestResult {
    let market = Snapshot::new(parameters(100.0, 0.2)?)?;
    let option = EuropeanVanilla::new(OptionType::Call, 95.0, Date::new(2024, 2, 29)?)?;
    assert!(matches!(
        option.resolve(&market, &Clocks::single(DiscountClock::Actual365Fixed)),
        Err(Error::OutOfRange {
            input: Input::DiscountTime,
            ..
        })
    ));
    Ok(())
}

#[test]
fn test_european_payoff_is_the_intrinsic_value_at_expiry() -> TestResult {
    let market = Snapshot::new(parameters(100.0, 0.2)?)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let expiry = Date::new(2024, 6, 3)?;
    let call = EuropeanVanilla::new(OptionType::Call, 95.0, expiry)?.resolve(&market, &clocks)?;
    let put = EuropeanVanilla::new(OptionType::Put, 95.0, expiry)?.resolve(&market, &clocks)?;
    for (spot, call_payoff, put_payoff) in [(80.0, 0.0, 15.0), (95.0, 0.0, 0.0), (110.5, 15.5, 0.0)]
    {
        assert_eq!(
            call.payoff(spot)?.to_bits(),
            f64::to_bits(call_payoff),
            "call at {spot}"
        );
        assert_eq!(
            put.payoff(spot)?.to_bits(),
            f64::to_bits(put_payoff),
            "put at {spot}"
        );
    }
    // A spot the payoff cannot use is reported, not turned into a number.
    for option in [call, put] {
        for spot in [f64::NAN, f64::INFINITY] {
            assert!(
                matches!(
                    option.payoff(spot),
                    Err(Error::NotFinite {
                        input: Input::Spot,
                        ..
                    })
                ),
                "{spot}"
            );
        }
        assert!(matches!(
            option.payoff(-1e-300),
            Err(Error::Negative {
                input: Input::Spot,
                ..
            })
        ));
    }
    assert_eq!(put.payoff(0.0)?.to_bits(), 95.0_f64.to_bits());
    Ok(())
}
