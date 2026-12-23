//! Business-day calendars and day-count conventions (feature `pricing`),
//! over the civil dates of `moru_types::time::Date`.
//!
//! [`Calendar`] counts and steps business days over a weekend rule and
//! holidays the caller supplies; no exchange calendar is built in.
//! [`DayCount`] turns two dates into a time in years for the pricers.
//! [`Clocks`] gives the two model times of a date: [`DiscountTime`] and
//! [`VarianceTime`].

mod calendar;
mod clock;
mod day_count;

pub use calendar::{Calendar, Weekends};
pub use clock::{Clocks, DiscountClock, DiscountTime, VarianceTime};
pub use day_count::DayCount;
