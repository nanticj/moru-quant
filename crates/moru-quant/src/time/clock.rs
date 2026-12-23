//! Model clocks: the discount time and the variance time of a date
//! (`docs/design/architecture.md#products-are-resolved-before-pricing`).

use moru_types::time::Date;

use super::day_count::DayCount;
use crate::analytic::bsm::MAX_TIME;
use crate::error::{self, Error, Input};

/// A time in years on the discount clock: the clock of discounting and of
/// curve node times. A distinct type from [`VarianceTime`], so the two
/// cannot be passed one for the other.
///
/// # Invariants
///
/// Finite and in `[0, `[`MAX_TIME`]`]`, the time domain of
/// [`crate::analytic::bsm`].
///
/// # Units
///
/// Years of the discount clock's convention.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct DiscountTime(f64);

impl DiscountTime {
    /// A discount time of `years`.
    ///
    /// # Errors
    ///
    /// - [`Error::NotFinite`] for [`Input::DiscountTime`] if `years` is
    ///   `NaN` or infinite;
    /// - [`Error::OutOfRange`] for [`Input::DiscountTime`] if it is not in
    ///   `[0, MAX_TIME]`.
    ///
    /// # Examples
    ///
    /// ```
    /// use moru_quant::time::DiscountTime;
    ///
    /// let t = DiscountTime::new(0.5)?;
    /// assert!((t.years() - 0.5).abs() < 1e-15);
    /// assert!(DiscountTime::new(-0.1).is_err());
    /// # Ok::<(), moru_quant::Error>(())
    /// ```
    pub fn new(years: f64) -> Result<Self, Error> {
        error::within(Input::DiscountTime, years, 0.0, MAX_TIME).map(Self)
    }

    /// The time in years.
    #[must_use]
    pub fn years(self) -> f64 {
        self.0
    }

    /// A discount time the caller has already checked against the
    /// invariants: a validated curve's node time.
    pub(crate) fn trusted(years: f64) -> Self {
        Self(years)
    }
}

/// A time in years on the variance clock, over which volatility accrues.
/// A distinct type from [`DiscountTime`].
///
/// # Invariants
///
/// Finite and in `[0, `[`MAX_TIME`]`]`.
///
/// # Units
///
/// Years of the variance clock's convention.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct VarianceTime(f64);

impl VarianceTime {
    /// A variance time of `years`.
    ///
    /// # Errors
    ///
    /// - [`Error::NotFinite`] for [`Input::VarianceTime`] if `years` is
    ///   `NaN` or infinite;
    /// - [`Error::OutOfRange`] for [`Input::VarianceTime`] if it is not in
    ///   `[0, MAX_TIME]`.
    pub fn new(years: f64) -> Result<Self, Error> {
        error::within(Input::VarianceTime, years, 0.0, MAX_TIME).map(Self)
    }

    /// The time in years.
    #[must_use]
    pub fn years(self) -> f64 {
        self.0
    }
}

/// A day-count convention that can serve as the discount clock. It names
/// no calendar, so a market snapshot can record the convention its curves'
/// node times use, and resolution can check that a product's clocks match
/// it, without a lifetime.
///
/// Business/252 is not a discount clock: recording it would need the
/// identity of its calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DiscountClock {
    /// Actual/365 (Fixed).
    Actual365Fixed,
}

impl DiscountClock {
    /// The day count this clock measures time with.
    #[must_use]
    pub fn day_count(self) -> DayCount<'static> {
        match self {
            Self::Actual365Fixed => DayCount::Actual365Fixed,
        }
    }
}

/// The two clocks a product is resolved with: discount time by a
/// [`DiscountClock`], variance time by any [`DayCount`], such as
/// Business/252 over the caller's calendar for a trading-day clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clocks<'a> {
    discount: DiscountClock,
    variance: DayCount<'a>,
}

impl<'a> Clocks<'a> {
    /// Clocks with the given discount and variance conventions.
    #[must_use]
    pub fn new(discount: DiscountClock, variance: DayCount<'a>) -> Self {
        Self { discount, variance }
    }

    /// Both clocks on one convention: variance accrues in discount time.
    #[must_use]
    pub fn single(clock: DiscountClock) -> Self {
        Self::new(clock, clock.day_count())
    }

    /// The discount clock.
    #[must_use]
    pub fn discount(&self) -> DiscountClock {
        self.discount
    }

    /// The discount time and the variance time from `valuation` to `date`.
    ///
    /// # Errors
    ///
    /// - [`Error::OutOfRange`] for [`Input::DiscountTime`] if `date` is
    ///   before `valuation` (a negative time) or more than [`MAX_TIME`]
    ///   years after it;
    /// - [`Error::OutOfRange`] for [`Input::VarianceTime`] likewise on the
    ///   variance clock.
    ///
    /// The discount time is checked first.
    ///
    /// # Examples
    ///
    /// ```
    /// use moru_quant::time::{Calendar, Clocks, DayCount, DiscountClock, Weekends};
    /// use moru_types::time::Date;
    ///
    /// // A trading-day variance clock over a calendar with no holidays.
    /// let calendar = Calendar::new(&[], Weekends::Closed);
    /// let clocks = Clocks::new(DiscountClock::Actual365Fixed, DayCount::Business252(&calendar));
    /// // Friday to the next Monday: three days, one business day.
    /// let (discount, variance) =
    ///     clocks.times(Date::new(2024, 1, 5)?, Date::new(2024, 1, 8)?)?;
    /// assert!((discount.years() - 3.0 / 365.0).abs() < 1e-15);
    /// assert!((variance.years() - 1.0 / 252.0).abs() < 1e-15);
    /// # Ok::<(), moru_quant::Error>(())
    /// ```
    pub fn times(
        &self,
        valuation: Date,
        date: Date,
    ) -> Result<(DiscountTime, VarianceTime), Error> {
        let discount = DiscountTime::new(self.discount.day_count().year_fraction(valuation, date))?;
        let variance = VarianceTime::new(self.variance.year_fraction(valuation, date))?;
        Ok((discount, variance))
    }
}
