//! Models (feature `pricing`): dynamics and parameters built from a market
//! snapshot (`docs/design/architecture.md#market-and-model-are-separate`).
//!
//! [`Gbm`] is geometric Brownian motion for one underlying.

use crate::error::Error;
use crate::market::Snapshot;
use crate::math::elementary;
use crate::time::DiscountTime;

/// Geometric Brownian motion of one underlying under the risk-neutral
/// measure: `dS/S = (r(t) − q(t))·dt_d + σ·dW(t_v)`, with the rates of the
/// snapshot's discount and dividend curves accruing on the discount clock
/// and the snapshot's flat volatility on the variance clock.
///
/// It borrows the snapshot, so building one copies nothing.
#[derive(Debug, Clone, Copy)]
pub struct Gbm<'a> {
    market: &'a Snapshot,
}

impl<'a> Gbm<'a> {
    /// The model of `market`'s underlying.
    #[must_use]
    pub fn new(market: &'a Snapshot) -> Self {
        Self { market }
    }

    /// The snapshot the model is built from.
    #[must_use]
    pub fn market(&self) -> &'a Snapshot {
        self.market
    }

    /// The risk-free rate over `[start, end]`: the discount curve's
    /// forward rate.
    ///
    /// # Errors
    ///
    /// As [`crate::market::DiscountCurve::forward_rate`].
    pub(crate) fn rate_between(
        &self,
        start: DiscountTime,
        end: DiscountTime,
    ) -> Result<f64, Error> {
        self.market.discount().forward_rate(start, end)
    }

    /// `ln(F(t)/S(0))`, the log of the forward over the spot: `ln(D_q(t)/D_r(t))`
    /// from the two curves' discount factors, so it carries no error of a
    /// numerical integral of `r − q`.
    ///
    /// # Errors
    ///
    /// As [`crate::market::DiscountCurve::discount_factor`].
    pub(crate) fn log_forward_ratio(&self, t: DiscountTime) -> Result<f64, Error> {
        Ok(elementary::ln(self.market.dividend().discount_factor(t)?)
            - elementary::ln(self.market.discount().discount_factor(t)?))
    }
}
