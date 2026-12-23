//! The European digital option: one unit of currency or of the underlying,
//! paid at expiry if the option expires in the money.

use moru_types::time::Date;

use crate::analytic::{OptionType, bsm};
use crate::engine::GridProduct;
use crate::error;
use crate::error::{Error, Input};
use crate::market::Snapshot;
use crate::math::{self, elementary};
use crate::product::expiry::ResolvedExpiry;
use crate::time::{Clocks, DiscountTime, VarianceTime};

/// What a [`EuropeanDigital`] pays when it expires in the money.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DigitalPayout {
    /// One unit of currency (cash-or-nothing).
    Cash,
    /// One unit of the underlying, worth the spot at expiry
    /// (asset-or-nothing).
    Asset,
}

/// A European digital call or put on the snapshot's underlying: it pays
/// its [`DigitalPayout`] on the expiry date if the spot is then strictly
/// above the strike (call) or strictly below it (put), and nothing
/// otherwise. A digital paying `n` units is worth `n` times its price.
///
/// # Invariants
///
/// The strike is in the domain of [`crate::analytic::bsm`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EuropeanDigital {
    option_type: OptionType,
    payout: DigitalPayout,
    strike: f64,
    expiry: Date,
}

impl EuropeanDigital {
    /// A European digital `option_type` paying `payout` at `strike`,
    /// expiring on `expiry`.
    ///
    /// # Errors
    ///
    /// [`Error::NotFinite`], [`Error::NotPositive`] or
    /// [`Error::OutOfRange`] for [`Input::Strike`] if the strike is not in
    /// `[`[`bsm::MIN_PRICE`]`, `[`bsm::MAX_PRICE`]`]`.
    pub fn new(
        option_type: OptionType,
        payout: DigitalPayout,
        strike: f64,
        expiry: Date,
    ) -> Result<Self, Error> {
        Ok(Self {
            option_type,
            payout,
            strike: bsm::price_within(Input::Strike, strike)?,
            expiry,
        })
    }

    /// The option resolved against `market` with `clocks`, as
    /// [`crate::product::EuropeanVanilla::resolve`] resolves a vanilla.
    ///
    /// # Errors
    ///
    /// As [`crate::product::EuropeanVanilla::resolve`].
    pub fn resolve(
        &self,
        market: &Snapshot,
        clocks: &Clocks<'_>,
    ) -> Result<ResolvedDigital, Error> {
        Ok(ResolvedDigital {
            option_type: self.option_type,
            payout: self.payout,
            strike: self.strike,
            expiry: ResolvedExpiry::new(self.expiry, market, clocks)?,
        })
    }
}

/// A [`EuropeanDigital`] resolved: one event, the expiry, and one cash
/// flow, the payout paid then. Its times hold no date.
///
/// # Invariants
///
/// As [`crate::product::ResolvedEuropean`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedDigital {
    option_type: OptionType,
    payout: DigitalPayout,
    strike: f64,
    expiry: ResolvedExpiry,
}

impl ResolvedDigital {
    /// Call or put.
    #[must_use]
    pub fn option_type(&self) -> OptionType {
        self.option_type
    }

    /// Cash or the underlying.
    #[must_use]
    pub fn payout(&self) -> DigitalPayout {
        self.payout
    }

    /// The strike.
    #[must_use]
    pub fn strike(&self) -> f64 {
        self.strike
    }

    /// The time of the expiry and of the payment, on the discount clock.
    #[must_use]
    pub fn expiry(&self) -> DiscountTime {
        self.expiry.event().0
    }

    /// The variance time from the valuation date to expiry.
    #[must_use]
    pub fn variance_time(&self) -> VarianceTime {
        self.expiry.event().1
    }

    /// The cash flow paid at expiry when the underlying is at `spot` then:
    /// the payout (`1`, or `spot` for [`DigitalPayout::Asset`]) if `spot`
    /// is above the strike for a call or below it for a put, else `0`.
    ///
    /// # Errors
    ///
    /// - [`Error::NotFinite`] for [`Input::Spot`] if `spot` is `NaN` or
    ///   infinite;
    /// - [`Error::Negative`] for [`Input::Spot`] if it is negative.
    pub fn payoff(&self, spot: f64) -> Result<f64, Error> {
        Ok(self.exercise(error::non_negative(Input::Spot, spot)?))
    }

    /// The payoff at a spot already known to be finite and non-negative.
    fn exercise(&self, spot: f64) -> f64 {
        let in_the_money = match self.option_type {
            OptionType::Call => spot > self.strike,
            OptionType::Put => spot < self.strike,
        };
        if !in_the_money {
            return 0.0;
        }
        match self.payout {
            DigitalPayout::Cash => 1.0,
            DigitalPayout::Asset => spot,
        }
    }

    /// Whether `market` has the valuation date and discount clock this
    /// product was resolved against.
    ///
    /// # Errors
    ///
    /// As [`ResolvedExpiry::check_snapshot`].
    pub(crate) fn check_snapshot(&self, market: &Snapshot) -> Result<(), Error> {
        self.expiry.check_snapshot(market)
    }
}

impl GridProduct for ResolvedDigital {
    fn check_market(&self, market: &Snapshot) -> Result<(), Error> {
        self.expiry.check_snapshot(market)
    }

    fn events(&self) -> &[(DiscountTime, VarianceTime)] {
        std::slice::from_ref(self.expiry.event())
    }

    fn terminal(&self, spot: f64) -> f64 {
        self.exercise(spot)
    }

    /// The exact average over the cell when the strike is inside it, the
    /// payoff at the node otherwise.
    fn terminal_over_cell(&self, spot: f64, half_step: f64) -> f64 {
        let (low, high) = (
            spot * elementary::exp(-half_step),
            spot * elementary::exp(half_step),
        );
        if self.strike <= low || self.strike >= high {
            return self.exercise(spot);
        }
        let width = 2.0 * half_step;
        // Uniform in ln S over [ln low, ln high]: the share of the cell
        // above ln K, and the integral of S over that share.
        match (self.payout, self.option_type) {
            (DigitalPayout::Cash, OptionType::Call) => {
                (half_step + math::ln_ratio(spot, self.strike)) / width
            }
            (DigitalPayout::Cash, OptionType::Put) => {
                (half_step - math::ln_ratio(spot, self.strike)) / width
            }
            (DigitalPayout::Asset, OptionType::Call) => (high - self.strike) / width,
            (DigitalPayout::Asset, OptionType::Put) => (self.strike - low) / width,
        }
    }
}
