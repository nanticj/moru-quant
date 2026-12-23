//! The market snapshot: the observables one underlying is priced from at
//! one valuation date (`docs/design/architecture.md#market-snapshot`).

use moru_types::time::Date;

use super::DiscountCurve;
use crate::analytic::bsm;
use crate::error::{Error, Input};
use crate::time::DiscountClock;

/// The parts of a [`Snapshot`], named so that the two curves, or the spot
/// and the volatility, cannot be swapped by position.
///
/// Built with a literal, so deliberately not `#[non_exhaustive]`: a new
/// part of the market comes as a new type or constructor
/// (`docs/design/architecture.md#api-stability`).
#[derive(Debug, Clone, PartialEq)]
pub struct SnapshotParameters {
    /// The date the snapshot is valued at, from which every time is
    /// measured.
    pub valuation_date: Date,
    /// The discount clock of both curves' node times.
    pub clock: DiscountClock,
    /// Price of the underlying on the valuation date.
    pub spot: f64,
    /// Volatility of the underlying, per year of variance time.
    pub volatility: f64,
    /// The curve that discounts cash flows: its zero rate is the
    /// risk-free rate `r(t)`.
    pub discount: DiscountCurve,
    /// The dividend curve, `e^(−q(t)·t)`: its zero rate is the continuous
    /// dividend yield `q(t)`, so the cost of carry is `r − q`.
    pub dividend: DiscountCurve,
}

/// What one underlying is priced from at one valuation date: spot, flat
/// volatility, a discount curve and a dividend curve, with the discount
/// clock their node times use.
///
/// # Invariants
///
/// Spot and volatility are in the domain of [`crate::analytic::bsm`];
/// immutable after construction, and `Send + Sync`.
///
/// # Units
///
/// Spot in the currency of the underlying; volatility as an annual
/// decimal per year of variance time; curve times in years of `clock`.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    parameters: SnapshotParameters,
}

impl Snapshot {
    /// A snapshot of `parameters`, validated.
    ///
    /// # Errors
    ///
    /// - [`Error::NotFinite`], [`Error::NotPositive`] or
    ///   [`Error::OutOfRange`] for [`Input::Spot`] if the spot is not in
    ///   `[`[`bsm::MIN_PRICE`]`, `[`bsm::MAX_PRICE`]`]`;
    /// - [`Error::NotFinite`], [`Error::Negative`] or
    ///   [`Error::OutOfRange`] for [`Input::Volatility`] if the volatility
    ///   is not in `[0, `[`bsm::MAX_VOLATILITY`]`]`.
    ///
    /// The spot is checked first. The curves are already valid.
    ///
    /// # Examples
    ///
    /// ```
    /// use moru_quant::market::{CurveInterpolation, DiscountCurve, Snapshot, SnapshotParameters};
    /// use moru_quant::time::DiscountClock;
    /// use moru_types::time::Date;
    ///
    /// let snapshot = Snapshot::new(SnapshotParameters {
    ///     valuation_date: Date::new(2024, 1, 2)?,
    ///     clock: DiscountClock::Actual365Fixed,
    ///     spot: 100.0,
    ///     volatility: 0.2,
    ///     discount: DiscountCurve::new(&[1.0], &[0.96], CurveInterpolation::LogLinearDiscount)?,
    ///     dividend: DiscountCurve::new(&[1.0], &[0.99], CurveInterpolation::LogLinearDiscount)?,
    /// })?;
    /// assert!((snapshot.spot() - 100.0).abs() < 1e-12);
    /// # Ok::<(), moru_quant::Error>(())
    /// ```
    pub fn new(parameters: SnapshotParameters) -> Result<Self, Error> {
        bsm::price_within(Input::Spot, parameters.spot)?;
        bsm::volatility_within(parameters.volatility)?;
        Ok(Self { parameters })
    }

    /// The valuation date.
    #[must_use]
    pub fn valuation_date(&self) -> Date {
        self.parameters.valuation_date
    }

    /// The discount clock of the curves' node times.
    #[must_use]
    pub fn clock(&self) -> DiscountClock {
        self.parameters.clock
    }

    /// Price of the underlying.
    #[must_use]
    pub fn spot(&self) -> f64 {
        self.parameters.spot
    }

    /// Volatility per year of variance time.
    #[must_use]
    pub fn volatility(&self) -> f64 {
        self.parameters.volatility
    }

    /// The discount curve.
    #[must_use]
    pub fn discount(&self) -> &DiscountCurve {
        &self.parameters.discount
    }

    /// The dividend curve.
    #[must_use]
    pub fn dividend(&self) -> &DiscountCurve {
        &self.parameters.dividend
    }
}
