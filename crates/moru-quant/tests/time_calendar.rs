//! `time::Calendar` against a day-by-day walk over random calendars, long
//! closed runs, and the ends of the date range.

#![cfg(feature = "pricing")]

mod common;

use std::error::Error as StdError;

use common::rng::Rng;
use moru_quant::Error;
use moru_quant::time::{Calendar, Weekends};
use moru_types::time::{Date, Weekday};

type TestResult = Result<(), Box<dyn StdError>>;

/// Business days in `(after, until]`, by checking each day: the reference
/// the prefix counts are compared to.
fn walk_count(calendar: &Calendar, after: Date, until: Date) -> Result<u32, Error> {
    let mut count = 0;
    let mut day = after;
    while day < until {
        day = day.add_days(1)?;
        count += u32::from(calendar.is_business_day(day));
    }
    Ok(count)
}

/// `start` moved by `count` business days, one day at a time (`step` is +1
/// or −1), `start` not counted.
fn walk_step(calendar: &Calendar, start: Date, count: u32, step: i64) -> Result<Date, Error> {
    let mut day = start;
    let mut left = count;
    while left > 0 {
        day = day.add_days(step)?;
        if calendar.is_business_day(day) {
            left -= 1;
        }
    }
    Ok(day)
}

/// A random calendar over a window from `origin`: each day of the window is
/// a holiday with probability `density`, some repeated, in random order.
fn random_calendar(
    rng: &mut Rng,
    origin: Date,
    window: u64,
    density: f64,
    weekends: Weekends,
) -> Result<Calendar, Box<dyn StdError>> {
    let mut holidays = Vec::new();
    for offset in 0..window {
        if rng.chance(density) {
            let holiday = origin.add_days(i64::try_from(offset).unwrap_or(0))?;
            holidays.push(holiday);
            if rng.chance(0.1) {
                holidays.push(holiday);
            }
        }
    }
    let length = holidays.len();
    for i in (1..length).rev() {
        let j = usize::try_from(rng.below(u64::try_from(i + 1)?))?;
        holidays.swap(i, j);
    }
    Ok(Calendar::new(&holidays, weekends))
}

#[test]
fn test_calendar_matches_a_day_by_day_walk() -> TestResult {
    let mut rng = Rng::new(0x5EED_CA1E);
    // The second origin's window crosses 1970-01-01, where day numbers turn
    // negative.
    let origins = [Date::new(2024, 1, 1)?, Date::new(1969, 11, 1)?];
    let window = 400;
    for round in 0..40 {
        let origin = origins[round / 20];
        let weekends = if round % 2 == 0 {
            Weekends::Closed
        } else {
            Weekends::Open
        };
        let density = [0.0, 0.05, 0.3, 0.9][round % 4];
        let calendar = random_calendar(&mut rng, origin, window, density, weekends)?;
        if weekends == Weekends::Closed {
            // Without holidays, the open days are exactly Monday to Friday by
            // `Date::weekday`, which the walks below take on trust.
            let bare = Calendar::new(&[], Weekends::Closed);
            for offset in 0..i64::try_from(window)? {
                let day = origin.add_days(offset)?;
                let weekend = matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday);
                assert_eq!(bare.is_business_day(day), !weekend, "{day}");
            }
        }
        for _ in 0..50 {
            let a = origin.add_days(i64::try_from(rng.below(window))? - 20)?;
            let b = origin.add_days(i64::try_from(rng.below(window))? - 20)?;
            assert_eq!(
                calendar.business_days_between(a, b),
                walk_count(&calendar, a, b)?,
                "({a}, {b}] in round {round}"
            );
            let count = u32::try_from(rng.below(30))?;
            assert_eq!(
                calendar.add_business_days(a, count)?,
                walk_step(&calendar, a, count, 1)?,
                "{a} + {count} in round {round}"
            );
            assert_eq!(
                calendar.sub_business_days(b, count)?,
                walk_step(&calendar, b, count, -1)?,
                "{b} − {count} in round {round}"
            );
        }
    }
    Ok(())
}

#[test]
fn test_weekend_rule_and_holidays() -> TestResult {
    let saturday = Date::new(2024, 1, 6)?;
    let monday = Date::new(2024, 1, 8)?;
    assert_eq!(saturday.weekday(), Weekday::Saturday);
    // A holiday on a weekend day is not counted twice.
    let closed = Calendar::new(&[saturday, monday, monday], Weekends::Closed);
    assert!(!closed.is_business_day(saturday));
    assert!(!closed.is_business_day(monday));
    let friday = Date::new(2024, 1, 5)?;
    let tuesday = Date::new(2024, 1, 9)?;
    assert_eq!(closed.business_days_between(friday, tuesday), 1);
    let open = Calendar::new(&[saturday], Weekends::Open);
    assert!(!open.is_business_day(saturday));
    assert!(open.is_business_day(Date::new(2024, 1, 7)?));
    assert_eq!(open.business_days_between(friday, tuesday), 3);
    Ok(())
}

#[test]
fn test_zero_counts_and_empty_ranges() -> TestResult {
    let saturday = Date::new(2024, 1, 6)?;
    let calendar = Calendar::new(&[], Weekends::Closed);
    // A zero count returns the date itself, business day or not.
    assert_eq!(calendar.add_business_days(saturday, 0)?, saturday);
    assert_eq!(calendar.sub_business_days(saturday, 0)?, saturday);
    // (after, until] is empty when until is not after `after`.
    let monday = Date::new(2024, 1, 8)?;
    assert_eq!(calendar.business_days_between(monday, monday), 0);
    assert_eq!(calendar.business_days_between(monday, saturday), 0);
    // From a closed day, the next business day is one step.
    assert_eq!(calendar.add_business_days(saturday, 1)?, monday);
    assert_eq!(
        calendar.sub_business_days(saturday, 1)?,
        Date::new(2024, 1, 5)?
    );
    Ok(())
}

#[test]
fn test_long_closed_runs_are_crossed_without_a_walk() -> TestResult {
    // Every day of 2000 through 2399 closed: 146 097 holidays.
    let first = Date::new(2000, 1, 1)?;
    let days = Date::new(2400, 1, 1)?.days_since(first);
    let holidays = (0..days)
        .map(|offset| first.add_days(offset))
        .collect::<Result<Vec<_>, _>>()?;
    let calendar = Calendar::new(&holidays, Weekends::Open);
    let before = Date::new(1999, 12, 31)?;
    let after = Date::new(2400, 1, 1)?;
    assert_eq!(calendar.add_business_days(before, 1)?, after);
    assert_eq!(calendar.sub_business_days(after, 1)?, before);
    assert_eq!(calendar.business_days_between(before, after), 1);
    Ok(())
}

#[test]
fn test_steps_past_the_range_are_errors() -> TestResult {
    let out = |result: Result<Date, Error>| matches!(result, Err(Error::DateOutOfRange { .. }));
    let open = Calendar::new(&[], Weekends::Open);
    assert!(out(open.add_business_days(Date::MAX, 1)));
    assert!(out(open.sub_business_days(Date::MIN, 1)));
    assert!(out(open.add_business_days(Date::MIN, u32::MAX)));
    assert!(out(open.sub_business_days(Date::MAX, u32::MAX)));
    // Exactly to the ends.
    assert_eq!(
        open.add_business_days(Date::MAX.add_days(-1)?, 1)?,
        Date::MAX
    );
    assert_eq!(
        open.sub_business_days(Date::MIN.add_days(1)?, 1)?,
        Date::MIN
    );
    // 9999-12-31 is a Friday, 0001-01-01 a Monday: the weekend rule leaves
    // both open, and a holiday on either end leaves no business day there.
    let closed = Calendar::new(&[Date::MAX, Date::MIN], Weekends::Closed);
    assert!(out(closed.add_business_days(Date::MAX.add_days(-1)?, 1)));
    assert!(out(closed.sub_business_days(Date::MIN.add_days(1)?, 1)));
    let message = closed
        .add_business_days(Date::MAX, 1)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(message.contains("Calendar::add_business_days"), "{message}");
    Ok(())
}

#[test]
fn test_date_error_converts_with_its_message_once() -> TestResult {
    // 2023 is not a leap year, so February 29 does not exist.
    let date_error = Date::new(2023, 2, 29)
        .err()
        .ok_or("2023-02-29 was accepted")?;
    let error = Error::from(date_error);
    assert_eq!(error.to_string(), date_error.to_string());
    // An error chain printed whole shows the date message once.
    assert!(StdError::source(&error).is_none());
    Ok(())
}
