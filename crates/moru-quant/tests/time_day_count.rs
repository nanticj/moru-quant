//! `time::DayCount` against its definitions on counted examples, and its
//! sign and additivity.

#![cfg(feature = "pricing")]

use std::error::Error as StdError;

use moru_quant::time::{Calendar, DayCount, Weekends};
use moru_types::time::Date;

type TestResult = Result<(), Box<dyn StdError>>;

/// A few units in the last place of a year fraction near 1 (one is
/// `2.2e-16`).
const TOLERANCE: f64 = 1e-15;

#[test]
fn test_actual_365_fixed_counts_actual_days() -> TestResult {
    // Actual/365 (Fixed) as `DayCount::Actual365Fixed` defines it: the
    // actual number of days divided by 365. 2024 is a leap year (366
    // days), 2023 is not.
    let cases = [
        ((2024, 1, 1), (2025, 1, 1), 366.0),
        ((2023, 1, 1), (2024, 1, 1), 365.0),
        ((2024, 2, 28), (2024, 3, 1), 2.0),
        ((2024, 3, 1), (2024, 3, 1), 0.0),
    ];
    for ((y0, m0, d0), (y1, m1, d1), days) in cases {
        let start = Date::new(y0, m0, d0)?;
        let end = Date::new(y1, m1, d1)?;
        let t = DayCount::Actual365Fixed.year_fraction(start, end);
        assert!((t - days / 365.0).abs() <= TOLERANCE, "{start}–{end}: {t}");
        let back = DayCount::Actual365Fixed.year_fraction(end, start);
        assert!(
            (back + days / 365.0).abs() <= TOLERANCE,
            "{end}–{start}: {back}"
        );
    }
    Ok(())
}

#[test]
fn test_business_252_counts_business_days_from_start_to_end() -> TestResult {
    // Business/252 as `DayCount::Business252` defines it: business days
    // from the start, included, to the end, excluded, divided by 252.
    // Counted by hand from the 2024 calendar: January has 23 weekdays (it
    // starts on a Monday and has 31 days); 2024-01-01 and 2024-01-15 are
    // holidays here.
    let new_year = Date::new(2024, 1, 1)?;
    let mid_month = Date::new(2024, 1, 15)?;
    let calendar = Calendar::new(&[new_year, mid_month], Weekends::Closed);
    let bus = DayCount::Business252(&calendar);
    let february = Date::new(2024, 2, 1)?;
    let cases = [
        (new_year, february, 21.0),
        // Start on a holiday: not counted, as it is not a business day.
        (mid_month, february, 12.0),
        // Start on a Saturday, end on a Monday: Saturday and Sunday closed.
        (Date::new(2024, 1, 6)?, Date::new(2024, 1, 8)?, 0.0),
        // End on a business day: excluded.
        (Date::new(2024, 1, 8)?, Date::new(2024, 1, 9)?, 1.0),
    ];
    for (start, end, days) in cases {
        let t = bus.year_fraction(start, end);
        assert!((t - days / 252.0).abs() <= TOLERANCE, "{start}–{end}: {t}");
        let back = bus.year_fraction(end, start);
        assert!(
            (back + days / 252.0).abs() <= TOLERANCE,
            "{end}–{start}: {back}"
        );
    }
    // With an open start and end it agrees with the (after, until] count.
    let monday = Date::new(2024, 1, 8)?;
    let friday = Date::new(2024, 1, 26)?;
    let t = bus.year_fraction(monday, friday);
    let between = f64::from(calendar.business_days_between(monday, friday));
    assert!((t - between / 252.0).abs() <= TOLERANCE, "{t} vs {between}");
    Ok(())
}

#[test]
fn test_year_fractions_add_over_adjacent_periods() -> TestResult {
    let calendar = Calendar::new(&[Date::new(2024, 7, 4)?], Weekends::Closed);
    let a = Date::new(2024, 3, 17)?;
    let b = Date::new(2024, 7, 4)?;
    let c = Date::new(2025, 2, 2)?;
    for convention in [DayCount::Actual365Fixed, DayCount::Business252(&calendar)] {
        let whole = convention.year_fraction(a, c);
        let parts = convention.year_fraction(a, b) + convention.year_fraction(b, c);
        assert!(
            (whole - parts).abs() <= TOLERANCE,
            "{convention:?}: {whole} vs {parts}"
        );
    }
    Ok(())
}
