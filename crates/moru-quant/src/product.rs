//! Products (feature `pricing`): contract terms in dates, resolved against
//! a market snapshot and clocks into event times and cash flows that hold
//! no date (`docs/design/architecture.md#products-are-resolved-before-pricing`).
//!
//! [`EuropeanVanilla`] resolves into a [`ResolvedEuropean`], and
//! [`EuropeanDigital`] into a [`ResolvedDigital`].

mod digital;
mod european;
mod expiry;

pub use digital::{DigitalPayout, EuropeanDigital, ResolvedDigital};
pub use european::{EuropeanVanilla, ResolvedEuropean};
