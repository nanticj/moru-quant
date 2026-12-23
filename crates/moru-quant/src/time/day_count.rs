//! Day-count conventions: the year fraction between two dates.

use moru_types::time::Date;

use super::calendar::Calendar;

/// Actual/365 (Fixed): the denominator, days per year.
const ACTUAL_365_FIXED_DAYS: f64 = 365.0;
/// Business/252: the denominator, business days per year.
const BUSINESS_252_DAYS: f64 = 252.0;

/// A day-count convention: how [`DayCount::year_fraction`] turns two dates
/// into a time in years, the unit of the `time` input of the pricers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DayCount<'a> {
    /// Actual/365 (Fixed): the actual number of days from the start to the
    /// end, divided by 365.
    Actual365Fixed,
    /// Business/252: the business days of the calendar from the start,
    /// included, to the end, excluded, divided by 252: the definition this
    /// crate implements. When both dates are business days and
    /// `start <= end` it equals
    /// [`Calendar::business_days_between`]`(start, end) / 252`.
    Business252(&'a Calendar),
}

impl DayCount<'_> {
    /// The year fraction from `start` to `end`: negative when `end` is
    /// before `start`, and zero when they are equal; Business/252 is also
    /// zero when no business day lies between them.
    ///
    /// The day count is exact; the result is it divided by the
    /// convention's denominator, correctly rounded (relative error at most
    /// `f64::EPSILON / 2`).
    ///
    /// # Units
    ///
    /// Years, in the convention's own year.
    ///
    /// # Examples
    ///
    /// ```
    /// use moru_quant::time::{Calendar, DayCount, Weekends};
    /// use moru_types::time::Date;
    ///
    /// let start = Date::new(2024, 1, 1)?;
    /// let end = Date::new(2025, 1, 1)?;
    /// // 2024 is a leap year: 366 days.
    /// let t = DayCount::Actual365Fixed.year_fraction(start, end);
    /// assert!((t - 366.0 / 365.0).abs() < 1e-15);
    ///
    /// // January 2024 has 23 weekdays; New Year's Day is a holiday.
    /// let calendar = Calendar::new(&[start], Weekends::Closed);
    /// let february = Date::new(2024, 2, 1)?;
    /// let t = DayCount::Business252(&calendar).year_fraction(start, february);
    /// assert!((t - 22.0 / 252.0).abs() < 1e-15);
    /// # Ok::<(), moru_quant::Error>(())
    /// ```
    #[must_use]
    pub fn year_fraction(&self, start: Date, end: Date) -> f64 {
        match self {
            Self::Actual365Fixed => exact(end.days_since(start)) / ACTUAL_365_FIXED_DAYS,
            Self::Business252(calendar) => {
                // Business days in [start, end): the counts through the day
                // before each; the same difference, negated, when end < start.
                let days = calendar.through(end.days_since_epoch() - 1)
                    - calendar.through(start.days_since_epoch() - 1);
                exact(days) / BUSINESS_252_DAYS
            }
        }
    }
}

/// A day count as `f64`, exactly.
#[expect(
    clippy::cast_precision_loss,
    reason = "a count of days between two dates is at most 3 652 058 in \
              magnitude, far below 2^53"
)]
fn exact(days: i64) -> f64 {
    days as f64
}
