//! Market data for pricing (feature `pricing`): discount curves and the
//! market snapshot.
//!
//! [`DiscountCurve`] holds discount factors at node times and interpolates
//! between them; times are year fractions from the valuation date, the
//! discount time of the pricers. [`Snapshot`] holds what one underlying is
//! priced from at one valuation date.

mod discount_curve;
mod snapshot;

pub use discount_curve::{CurveInterpolation, DiscountCurve, MIN_NODE_TIME};
pub use snapshot::{Snapshot, SnapshotParameters};
