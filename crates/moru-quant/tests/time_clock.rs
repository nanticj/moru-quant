//! Model clocks: `DiscountTime` and `VarianceTime` bounds, and the two
//! times `Clocks` gives a date, against business days counted by hand on
//! made-up calendars.
#![cfg(feature = "pricing")]

use moru_quant::analytic::bsm::MAX_TIME;
use moru_quant::time::{
    Calendar, Clocks, DayCount, DiscountClock, DiscountTime, VarianceTime, Weekends,
};
use moru_quant::{Error, Input};
use moru_types::time::Date;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn test_model_times_accept_only_the_bsm_time_domain() {
    for years in [0.0, 1e-300, 1.0, MAX_TIME] {
        assert!(DiscountTime::new(years).is_ok(), "{years}");
        assert!(VarianceTime::new(years).is_ok(), "{years}");
    }
    for years in [-1e-300, -1.0, MAX_TIME.next_up()] {
        assert!(
            matches!(
                DiscountTime::new(years),
                Err(Error::OutOfRange {
                    input: Input::DiscountTime,
                    ..
                })
            ),
            "{years}"
        );
        assert!(
            matches!(
                VarianceTime::new(years),
                Err(Error::OutOfRange {
                    input: Input::VarianceTime,
                    ..
                })
            ),
            "{years}"
        );
    }
    for years in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(
            matches!(
                DiscountTime::new(years),
                Err(Error::NotFinite {
                    input: Input::DiscountTime,
                    ..
                })
            ),
            "{years}"
        );
        assert!(
            matches!(
                VarianceTime::new(years),
                Err(Error::NotFinite {
                    input: Input::VarianceTime,
                    ..
                })
            ),
            "{years}"
        );
    }
}

#[test]
fn test_trading_day_variance_clock_counts_the_calendars_business_days() -> TestResult {
    // A made-up holiday on Wednesday 2024-03-06.
    let calendar = Calendar::new(&[Date::new(2024, 3, 6)?], Weekends::Closed);
    let clocks = Clocks::new(
        DiscountClock::Actual365Fixed,
        DayCount::Business252(&calendar),
    );
    // From Friday 2024-03-01 to Friday 2024-03-15: 14 days; business days
    // in [start, end), counted by hand: Mar 1, 4, 5, 7, 8, 11–14 = 9.
    let (discount, variance) = clocks.times(Date::new(2024, 3, 1)?, Date::new(2024, 3, 15)?)?;
    assert_eq!(discount.years().to_bits(), (14.0_f64 / 365.0).to_bits());
    assert_eq!(variance.years().to_bits(), (9.0_f64 / 252.0).to_bits());
    // Saturday to Monday: two calendar days, no business day, so variance
    // time is zero while discount time is not.
    let (discount, variance) = clocks.times(Date::new(2024, 3, 2)?, Date::new(2024, 3, 4)?)?;
    assert_eq!(discount.years().to_bits(), (2.0_f64 / 365.0).to_bits());
    assert_eq!(variance.years().to_bits(), 0.0_f64.to_bits());
    Ok(())
}

#[test]
fn test_single_clock_gives_equal_times() -> TestResult {
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let (discount, variance) = clocks.times(Date::new(2024, 1, 1)?, Date::new(2025, 7, 1)?)?;
    assert_eq!(discount.years().to_bits(), (547.0_f64 / 365.0).to_bits());
    assert_eq!(discount.years().to_bits(), variance.years().to_bits());
    Ok(())
}

#[test]
fn test_clocks_refuse_dates_off_the_time_domain() -> TestResult {
    let valuation = Date::new(2024, 1, 1)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    // The day before the valuation date: a negative discount time.
    assert!(matches!(
        clocks.times(valuation, Date::new(2023, 12, 31)?),
        Err(Error::OutOfRange {
            input: Input::DiscountTime,
            ..
        })
    ));
    // 2124-01-01 is 36 524 days later, past MAX_TIME years of 365 days.
    assert!(matches!(
        clocks.times(valuation, Date::new(2124, 1, 1)?),
        Err(Error::OutOfRange {
            input: Input::DiscountTime,
            ..
        })
    ));
    // Every day open: 365 or 366 business days a year, so the variance
    // clock passes MAX_TIME before the discount clock: 70 years is
    // 25 568 days, 101.5 variance years.
    let open = Calendar::new(&[], Weekends::Open);
    let trading = Clocks::new(DiscountClock::Actual365Fixed, DayCount::Business252(&open));
    assert!(matches!(
        trading.times(valuation, Date::new(2094, 1, 1)?),
        Err(Error::OutOfRange {
            input: Input::VarianceTime,
            ..
        })
    ));
    Ok(())
}
