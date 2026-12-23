//! The European vanilla option: one exercise at expiry, its payoff paid
//! then.

use moru_types::time::Date;

use crate::analytic::{OptionType, bsm};
use crate::engine::GridProduct;
use crate::error;
use crate::error::{Error, Input};
use crate::market::Snapshot;
use crate::product::expiry::ResolvedExpiry;
use crate::time::{Clocks, DiscountTime, VarianceTime};

/// A European call or put on the snapshot's underlying: the right to buy
/// (call) or sell (put) it at the strike on the expiry date, the payoff
/// paid on that date.
///
/// # Invariants
///
/// The strike is in the domain of [`crate::analytic::bsm`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EuropeanVanilla {
    option_type: OptionType,
    strike: f64,
    expiry: Date,
}

impl EuropeanVanilla {
    /// A European `option_type` at `strike`, expiring on `expiry`.
    ///
    /// # Errors
    ///
    /// [`Error::NotFinite`], [`Error::NotPositive`] or
    /// [`Error::OutOfRange`] for [`Input::Strike`] if the strike is not in
    /// `[`[`bsm::MIN_PRICE`]`, `[`bsm::MAX_PRICE`]`]`.
    pub fn new(option_type: OptionType, strike: f64, expiry: Date) -> Result<Self, Error> {
        let strike = bsm::price_within(Input::Strike, strike)?;
        Ok(Self {
            option_type,
            strike,
            expiry,
        })
    }

    /// The option resolved against `market` with `clocks`: its expiry as a
    /// discount time and a variance time from the valuation date.
    ///
    /// # Errors
    ///
    /// - [`Error::ClockMismatch`] if the discount clock of `clocks` is not
    ///   the one of `market`'s curves;
    /// - [`Error::OutOfRange`] for [`Input::DiscountTime`] or
    ///   [`Input::VarianceTime`] if the expiry is before the valuation
    ///   date or further after it than [`bsm::MAX_TIME`] years
    ///   ([`Clocks::times`]).
    ///
    /// The clocks are checked first.
    ///
    /// # Examples
    ///
    /// ```
    /// use moru_quant::analytic::OptionType;
    /// use moru_quant::market::{CurveInterpolation, DiscountCurve, Snapshot, SnapshotParameters};
    /// use moru_quant::product::EuropeanVanilla;
    /// use moru_quant::time::{Clocks, DiscountClock};
    /// use moru_types::time::Date;
    ///
    /// let market = Snapshot::new(SnapshotParameters {
    ///     valuation_date: Date::new(2024, 1, 2)?,
    ///     clock: DiscountClock::Actual365Fixed,
    ///     spot: 100.0,
    ///     volatility: 0.2,
    ///     discount: DiscountCurve::new(&[1.0], &[0.96], CurveInterpolation::LogLinearDiscount)?,
    ///     dividend: DiscountCurve::new(&[1.0], &[0.99], CurveInterpolation::LogLinearDiscount)?,
    /// })?;
    /// let option = EuropeanVanilla::new(OptionType::Call, 105.0, Date::new(2024, 7, 1)?)?;
    /// let resolved = option.resolve(&market, &Clocks::single(DiscountClock::Actual365Fixed))?;
    /// // 2024-01-02 to 2024-07-01: 181 days.
    /// assert!((resolved.expiry().years() - 181.0 / 365.0).abs() < 1e-15);
    /// assert!((resolved.payoff(110.0)? - 5.0).abs() < 1e-12);
    /// # Ok::<(), moru_quant::Error>(())
    /// ```
    pub fn resolve(
        &self,
        market: &Snapshot,
        clocks: &Clocks<'_>,
    ) -> Result<ResolvedEuropean, Error> {
        Ok(ResolvedEuropean {
            option_type: self.option_type,
            strike: self.strike,
            expiry: ResolvedExpiry::new(self.expiry, market, clocks)?,
        })
    }
}

/// A [`EuropeanVanilla`] resolved: one event, the exercise at expiry, and
/// one cash flow, the payoff paid then. Its times hold no date.
///
/// # Invariants
///
/// As [`EuropeanVanilla`]; the expiry is a valid discount and variance
/// time. It records, privately, the valuation date and discount clock of
/// the snapshot it was resolved against, so a pricer can refuse a snapshot
/// whose times it was not measured on; one with other curves or spot at
/// the same date and clock (a scenario) is accepted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedEuropean {
    option_type: OptionType,
    strike: f64,
    expiry: ResolvedExpiry,
}

impl ResolvedEuropean {
    /// Call or put.
    #[must_use]
    pub fn option_type(&self) -> OptionType {
        self.option_type
    }

    /// The strike.
    #[must_use]
    pub fn strike(&self) -> f64 {
        self.strike
    }

    /// The time of the exercise and of the payment, on the discount clock.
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
    /// `max(S − K, 0)` for a call, `max(K − S, 0)` for a put.
    ///
    /// # Errors
    ///
    /// - [`Error::NotFinite`] for [`Input::Spot`] if `spot` is `NaN` or
    ///   infinite;
    /// - [`Error::Negative`] for [`Input::Spot`] if it is negative. A spot
    ///   of zero, an underlying worth nothing, is accepted.
    pub fn payoff(&self, spot: f64) -> Result<f64, Error> {
        Ok(self.exercise(error::non_negative(Input::Spot, spot)?))
    }

    /// The payoff at a spot already known to be finite and non-negative.
    fn exercise(&self, spot: f64) -> f64 {
        match self.option_type {
            OptionType::Call => (spot - self.strike).max(0.0),
            OptionType::Put => (self.strike - spot).max(0.0),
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

impl GridProduct for ResolvedEuropean {
    fn check_market(&self, market: &Snapshot) -> Result<(), Error> {
        self.expiry.check_snapshot(market)
    }

    fn events(&self) -> &[(DiscountTime, VarianceTime)] {
        std::slice::from_ref(self.expiry.event())
    }

    fn terminal(&self, spot: f64) -> f64 {
        self.exercise(spot)
    }
}
