//! The trait a product implements to be priced by backward induction on a
//! grid (`docs/design/architecture.md#engines-price-products-through-small-traits`).

use crate::error::Error;
use crate::market::Snapshot;
use crate::time::{DiscountTime, VarianceTime};

/// A resolved product priced backward in time on a grid of spots: its
/// events, its payoff at expiry, and the rule applied at each earlier
/// event. A product defined in another crate prices on this crate's grid
/// engines by implementing it (R8).
///
/// The engine validates what the product returns: the event times, and
/// that every value is finite.
pub trait GridProduct {
    /// Whether the product's times were measured on `market`: an error if
    /// it was resolved against another valuation date or discount clock
    /// (as [`crate::product::ResolvedEuropean`] reports), so a product is
    /// never priced from the wrong date.
    ///
    /// # Errors
    ///
    /// The product's own, such as [`Error::ValuationDateMismatch`].
    fn check_market(&self, market: &Snapshot) -> Result<(), Error>;

    /// The events, at least one: discount times strictly increasing from
    /// `0` or later, variance times non-decreasing; the last is the
    /// expiry, where [`GridProduct::terminal`] applies.
    fn events(&self) -> &[(DiscountTime, VarianceTime)];

    /// The value at expiry when the underlying is at `spot`. The engine
    /// passes grid spots, finite and positive; the value may be any finite
    /// number, negative for a short position or a spread.
    fn terminal(&self, spot: f64) -> f64;

    /// The value at expiry averaged over the cell of the node at `spot`,
    /// uniformly in `ln S` within `half_step` of `ln spot`; the engine sets
    /// its values at expiry with it. A payoff that jumps at a spot between
    /// nodes (a digital) converges at second order only with the jump
    /// averaged over its cell (D. M. Pooley, K. R. Vetzal and P. A.
    /// Forsyth, Convergence remedies for non-smooth payoffs in option
    /// pricing, J. Computational Finance 6(4), 2003). The default is
    /// [`GridProduct::terminal`] at the node, enough for a continuous
    /// payoff such as a vanilla's.
    fn terminal_over_cell(&self, spot: f64, half_step: f64) -> f64 {
        let _ = half_step;
        self.terminal(spot)
    }

    /// The value just before event `event` (an index into
    /// [`GridProduct::events`], before the last) at `spot`, given the
    /// value `continuation` just after it: an early exercise, a coupon or
    /// a knock-out. The default keeps the continuation. A rule that jumps at
    /// a spot (a knock-out) is sampled at the nodes, which leaves an error
    /// of first order in the space step
    /// (`docs/design/architecture.md#finite-differences`).
    fn at_event(&self, event: usize, spot: f64, continuation: f64) -> f64 {
        let _ = (event, spot);
        continuation
    }
}
