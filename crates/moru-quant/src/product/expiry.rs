//! The one event of a European product, resolved against a snapshot: its
//! expiry on both clocks, and the valuation date and discount clock it was
//! measured on.

use moru_types::time::Date;

use crate::error::Error;
use crate::market::Snapshot;
use crate::time::{Clocks, DiscountClock, DiscountTime, VarianceTime};

/// An expiry resolved against a snapshot.
///
/// # Invariants
///
/// The expiry is a valid discount and variance time. It records the
/// valuation date and discount clock of the snapshot it was resolved
/// against, so a pricer can refuse a snapshot whose times it was not
/// measured on; one with other curves or spot at the same date and clock
/// (a scenario) is accepted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ResolvedExpiry {
    /// The expiry on both clocks.
    event: (DiscountTime, VarianceTime),
    resolved_against: (Date, DiscountClock),
}

impl ResolvedExpiry {
    /// `expiry` resolved against `market` with `clocks`.
    ///
    /// # Errors
    ///
    /// - [`Error::ClockMismatch`] if the discount clock of `clocks` is not
    ///   the one of `market`'s curves;
    /// - the errors of [`Clocks::times`].
    ///
    /// The clocks are checked first.
    pub(crate) fn new(expiry: Date, market: &Snapshot, clocks: &Clocks<'_>) -> Result<Self, Error> {
        if clocks.discount() != market.clock() {
            return Err(Error::ClockMismatch {
                snapshot: market.clock(),
                clocks: clocks.discount(),
            });
        }
        Ok(Self {
            event: clocks.times(market.valuation_date(), expiry)?,
            resolved_against: (market.valuation_date(), market.clock()),
        })
    }

    /// The expiry on both clocks, as the one event of a grid product.
    pub(crate) fn event(&self) -> &(DiscountTime, VarianceTime) {
        &self.event
    }

    /// Whether `market` has the valuation date and discount clock this
    /// expiry was resolved against.
    ///
    /// # Errors
    ///
    /// - [`Error::ValuationDateMismatch`] if the valuation dates differ;
    /// - [`Error::ClockMismatch`] if the discount clocks differ.
    pub(crate) fn check_snapshot(&self, market: &Snapshot) -> Result<(), Error> {
        let (date, clock) = self.resolved_against;
        if market.valuation_date() != date {
            return Err(Error::ValuationDateMismatch {
                resolved: date,
                snapshot: market.valuation_date(),
            });
        }
        if market.clock() != clock {
            return Err(Error::ClockMismatch {
                snapshot: market.clock(),
                clocks: clock,
            });
        }
        Ok(())
    }
}
