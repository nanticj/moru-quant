//! The finite-difference engine: one European price at `DEFAULT_GRID`
//! (budget: `docs/design/architecture.md#budgets`).

#![expect(clippy::print_stdout, reason = "a benchmark prints its results")]

mod common;

use std::hint::black_box;
use std::process::ExitCode;

use common::measure;
use moru_quant::analytic::OptionType;
use moru_quant::engine::fdm;
use moru_quant::market::{CurveInterpolation, DiscountCurve, Snapshot, SnapshotParameters};
use moru_quant::model::Gbm;
use moru_quant::product::EuropeanVanilla;
use moru_quant::time::{Clocks, DiscountClock};
use moru_types::time::Date;

/// Budget of one price at `DEFAULT_GRID` (401 nodes, 200 steps),
/// nanoseconds: a regression guard at about 1.5 times the
/// recorded medians.
const PRICE_BUDGET: f64 = 920_000.0;

fn main() -> Result<ExitCode, moru_quant::Error> {
    let curve = |factors: [f64; 2]| {
        DiscountCurve::new(&[1.0, 2.0], &factors, CurveInterpolation::LogLinearDiscount)
    };
    let snapshot = Snapshot::new(SnapshotParameters {
        valuation_date: Date::new(2024, 3, 1)?,
        clock: DiscountClock::Actual365Fixed,
        spot: 100.0,
        volatility: 0.25,
        discount: curve([0.95, 0.90])?,
        dividend: curve([0.98, 0.96])?,
    })?;
    let option = EuropeanVanilla::new(OptionType::Put, 105.0, Date::new(2025, 3, 1)?)?
        .resolve(&snapshot, &Clocks::single(DiscountClock::Actual365Fixed))?;
    let grid = fdm::FdmGrid::new(fdm::DEFAULT_GRID)?;
    let model = Gbm::new(&snapshot);
    let mut workspace = fdm::Workspace::new(&grid);
    let mut price = Ok(0.0);
    let pass = measure(
        "fdm::price (DEFAULT_GRID)",
        PRICE_BUDGET,
        &mut price,
        |out| {
            *out = fdm::price(black_box(&option), &model, &grid, &mut workspace);
        },
    );
    price?;
    Ok(if pass {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
