//! Business-day calendars over caller-supplied holidays.

use moru_types::time::Date;

use crate::error::Error;

/// `days_since_epoch` plus this is 0 on a Monday: 1970-01-01, day 0, is a
/// Thursday.
const EPOCH_WEEKDAY: i64 = 3;
/// Mondays to Fridays in a week; also the index of Saturday, counted from
/// Monday as 0.
const WEEKDAYS_PER_WEEK: i64 = 5;

/// Which days of the week a [`Calendar`] closes by itself, before its
/// holidays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Weekends {
    /// Saturday and Sunday are closed.
    Closed,
    /// Every day of the week is open (a market that trades every day,
    /// such as one for crypto assets); only the holidays are closed.
    Open,
}

/// A business-day calendar: a weekend rule and a list of holidays, both
/// supplied by the caller. A **business day** is a day the calendar does
/// not close. No exchange calendar is built in.
///
/// Every operation counts business days from two prefix counts, so none
/// walks day by day: each takes `O(log h)` time for `h` holidays (a search
/// for a date, `O(log(days) · log h)`), however long a closed run is.
///
/// # Examples
///
/// ```
/// use moru_quant::time::{Calendar, Weekends};
/// use moru_types::time::Date;
///
/// let holiday = Date::new(2024, 1, 1)?; // a Monday
/// let calendar = Calendar::new(&[holiday], Weekends::Closed);
/// let friday = Date::new(2023, 12, 29)?;
/// // Saturday, Sunday and the holiday are skipped.
/// assert_eq!(calendar.add_business_days(friday, 1)?, Date::new(2024, 1, 2)?);
/// assert_eq!(calendar.business_days_between(friday, Date::new(2024, 1, 5)?), 4);
/// # Ok::<(), moru_quant::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calendar {
    weekends: Weekends,
    /// The holidays that fall on a day the weekend rule leaves open, sorted
    /// and without duplicates, so a closed day is counted once.
    holidays: Vec<Date>,
}

impl Calendar {
    /// A calendar closed on `holidays`, in any order and with repeats
    /// allowed, and on the days `weekends` closes.
    ///
    /// # Complexity
    ///
    /// `O(h log h)` time and `O(h)` memory for `h` holidays.
    #[must_use]
    pub fn new(holidays: &[Date], weekends: Weekends) -> Self {
        let mut days: Vec<Date> = holidays
            .iter()
            .copied()
            .filter(|holiday| !closes_by_weekend(weekends, holiday.days_since_epoch()))
            .collect();
        days.sort_unstable();
        days.dedup();
        Self {
            weekends,
            holidays: days,
        }
    }

    /// Whether `date` is a business day.
    #[must_use]
    pub fn is_business_day(&self, date: Date) -> bool {
        !closes_by_weekend(self.weekends, date.days_since_epoch())
            && self.holidays.binary_search(&date).is_err()
    }

    /// The number of business days after `after` up to and including
    /// `until`; zero when `until` is not after `after`.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the count is between 0 and the 3 652 059 days of \
                  Date::MIN..=Date::MAX"
    )]
    pub fn business_days_between(&self, after: Date, until: Date) -> u32 {
        let count = self.through(until.days_since_epoch()) - self.through(after.days_since_epoch());
        count.max(0) as u32
    }

    /// The business day `count` business days after `start`, `start` not
    /// counted; `start` itself when `count` is zero, business day or not.
    ///
    /// # Errors
    ///
    /// [`Error::DateOutOfRange`] if fewer than `count` business days follow
    /// `start` up to [`Date::MAX`].
    pub fn add_business_days(&self, start: Date, count: u32) -> Result<Date, Error> {
        if count == 0 {
            return Ok(start);
        }
        // `start`'s own count is below the target, so the search may begin
        // at `start`.
        let day = start.days_since_epoch();
        self.first_reaching(self.through(day) + i64::from(count), day)
            .ok_or(Error::DateOutOfRange {
                operation: "Calendar::add_business_days",
            })
    }

    /// The business day `count` business days before `end`, `end` not
    /// counted: with `count = 1`, the last business day strictly before
    /// `end`. `end` itself when `count` is zero, business day or not.
    ///
    /// # Errors
    ///
    /// [`Error::DateOutOfRange`] if fewer than `count` business days
    /// precede `end` from [`Date::MIN`].
    pub fn sub_business_days(&self, end: Date, count: u32) -> Result<Date, Error> {
        if count == 0 {
            return Ok(end);
        }
        let out_of_range = Error::DateOutOfRange {
            operation: "Calendar::sub_business_days",
        };
        let before_end = self.through(end.days_since_epoch() - 1);
        let before_min = self.through(Date::MIN.days_since_epoch() - 1);
        if before_end - before_min < i64::from(count) {
            return Err(out_of_range);
        }
        // The earliest day whose count reaches this is the `count`-th
        // business day before `end`.
        let target = before_end - i64::from(count) + 1;
        self.first_reaching(target, Date::MIN.days_since_epoch())
            .ok_or(out_of_range)
    }

    /// The number of business days up to and including day `day`, counted
    /// from an arbitrary origin: only differences mean anything. It never
    /// decreases, and rises by one exactly on a business day.
    pub(crate) fn through(&self, day: i64) -> i64 {
        let open_by_weekend = match self.weekends {
            Weekends::Closed => weekdays_before(day + 1),
            // Every day counts; the origin is arbitrary.
            Weekends::Open => day,
        };
        let holidays = self
            .holidays
            .partition_point(|holiday| holiday.days_since_epoch() <= day);
        open_by_weekend - count_to_i64(holidays)
    }

    /// The earliest date, from day `from` (in range) onward, whose count
    /// reaches `target`; `None` if no date up to [`Date::MAX`] does. That
    /// date is a business day when `target` is above the count of the day
    /// before `from`.
    fn first_reaching(&self, target: i64, from: i64) -> Option<Date> {
        let mut low = from;
        let mut high = Date::MAX.days_since_epoch();
        if self.through(high) < target {
            return None;
        }
        // Invariant: the answer is in low..=high.
        while low < high {
            let middle = low + (high - low) / 2;
            if self.through(middle) < target {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        Date::from_days_since_epoch(low).ok()
    }
}

/// Whether the weekend rule closes day `day`.
fn closes_by_weekend(weekends: Weekends, day: i64) -> bool {
    match weekends {
        Weekends::Closed => is_weekend(day),
        Weekends::Open => false,
    }
}

/// A holiday count as `i64`.
#[expect(
    clippy::cast_possible_wrap,
    reason = "a count of distinct dates is at most the 3 652 059 days of \
              Date::MIN..=Date::MAX"
)]
fn count_to_i64(count: usize) -> i64 {
    count as i64
}

/// Whether day `day` (days since 1970-01-01) is a Saturday or a Sunday.
fn is_weekend(day: i64) -> bool {
    (day + EPOCH_WEEKDAY).rem_euclid(7) >= WEEKDAYS_PER_WEEK
}

/// The number of Mondays to Fridays among the days before `day`, counted
/// from an arbitrary Monday: only differences between two values mean
/// anything.
fn weekdays_before(day: i64) -> i64 {
    // From the Monday 1969-12-29, so `rem` is the weekday index.
    let from_monday = day + EPOCH_WEEKDAY;
    let weeks = from_monday.div_euclid(7);
    let rem = from_monday.rem_euclid(7);
    weeks * WEEKDAYS_PER_WEEK + rem.min(WEEKDAYS_PER_WEEK)
}
