//! Finite-difference test helpers: made-up snapshots on flat curves, grids,
//! pricing in a fresh workspace, and a coupon product defined through the
//! public grid trait.

use moru_quant::Error;
use moru_quant::analytic::OptionType;
use moru_quant::engine::{GridProduct, fdm};
use moru_quant::market::{CurveInterpolation, DiscountCurve, Snapshot, SnapshotParameters};
use moru_quant::math::elementary;
use moru_quant::model::Gbm;
use moru_quant::product::{EuropeanVanilla, ResolvedEuropean};
use moru_quant::time::Clocks;
use moru_quant::time::{DiscountClock, DiscountTime, VarianceTime};
use moru_types::time::Date;

/// The made-up snapshots' spot, risk-free rate and dividend yield.
pub(crate) const SPOT: f64 = 100.0;
pub(crate) const RATE: f64 = 0.05;
pub(crate) const DIVIDEND: f64 = 0.02;

/// The forward of the made-up snapshots `years` ahead on their flat
/// curves: `S·e^((r − q)·t)`.
pub(crate) fn forward(years: f64) -> f64 {
    SPOT * elementary::exp((RATE - DIVIDEND) * years)
}

/// A European on `market` and `clocks` struck at the forward to `expiry`,
/// where the grid's middle node lies at expiry, so its kink is on a node.
pub(crate) fn at_the_forward(
    option_type: OptionType,
    expiry: Date,
    market: &Snapshot,
    clocks: &Clocks<'_>,
) -> Result<ResolvedEuropean, Error> {
    let years = EuropeanVanilla::new(option_type, SPOT, expiry)?
        .resolve(market, clocks)?
        .expiry()
        .years();
    EuropeanVanilla::new(option_type, forward(years), expiry)?.resolve(market, clocks)
}

/// A flat curve at continuously compounded `rate` with nodes to 12 years.
pub(crate) fn flat(rate: f64) -> Result<DiscountCurve, Error> {
    let times = [0.5, 1.0, 3.0, 12.0];
    DiscountCurve::new(
        &times,
        &times.map(|t| elementary::exp(-rate * t)),
        CurveInterpolation::LogLinearDiscount,
    )
}

/// A made-up snapshot on `date`.
pub(crate) fn market(date: Date, volatility: f64) -> Result<Snapshot, Error> {
    market_at(date, SPOT, volatility)
}

/// A made-up snapshot on `date` at `spot`.
pub(crate) fn market_at(date: Date, spot: f64, volatility: f64) -> Result<Snapshot, Error> {
    Snapshot::new(SnapshotParameters {
        valuation_date: date,
        clock: DiscountClock::Actual365Fixed,
        spot,
        volatility,
        discount: flat(RATE)?,
        dividend: flat(DIVIDEND)?,
    })
}

pub(crate) fn grid(steps: usize) -> Result<fdm::FdmGrid, Error> {
    fdm::FdmGrid::new(fdm::GridParameters {
        space_steps: steps,
        time_steps: steps,
        ..fdm::DEFAULT_GRID
    })
}

pub(crate) fn fdm_price(
    product: &(impl GridProduct + ?Sized),
    snapshot: &Snapshot,
    grid: &fdm::FdmGrid,
) -> Result<f64, Error> {
    fdm::price(
        product,
        &Gbm::new(snapshot),
        grid,
        &mut fdm::Workspace::new(grid),
    )
}

pub(crate) fn relative(actual: f64, expected: f64) -> f64 {
    (actual - expected).abs() / expected.abs()
}

/// A cash amount paid at an intermediate event, nothing at expiry: its
/// value is the amount discounted to the event.
pub(crate) struct Coupon {
    pub(crate) events: [(DiscountTime, VarianceTime); 2],
    pub(crate) amount: f64,
    pub(crate) payoff: f64,
}

impl GridProduct for Coupon {
    fn check_market(&self, _market: &Snapshot) -> Result<(), Error> {
        Ok(())
    }

    fn events(&self) -> &[(DiscountTime, VarianceTime)] {
        &self.events
    }

    fn terminal(&self, _spot: f64) -> f64 {
        self.payoff
    }

    fn at_event(&self, _event: usize, _spot: f64, continuation: f64) -> f64 {
        continuation + self.amount
    }
}

pub(crate) fn coupon(times: [f64; 2], amount: f64, payoff: f64) -> Result<Coupon, Error> {
    let at = |t| Ok::<_, Error>((DiscountTime::new(t)?, VarianceTime::new(t)?));
    Ok(Coupon {
        events: [at(times[0])?, at(times[1])?],
        amount,
        payoff,
    })
}
