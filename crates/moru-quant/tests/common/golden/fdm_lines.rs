//! Golden lines of `engine::fdm::price` over made-up Europeans on a small
//! grid, on a single clock and on a trading-day clock, and over digitals
//! whose strikes fall between nodes.

use moru_quant::analytic::OptionType;
use moru_quant::engine::fdm;
use moru_quant::market::{CurveInterpolation, DiscountCurve, Snapshot, SnapshotParameters};
use moru_quant::model::Gbm;
use moru_quant::product::{DigitalPayout, EuropeanDigital, EuropeanVanilla};
use moru_quant::time::{Calendar, Clocks, DayCount, DiscountClock, Weekends};
use moru_types::time::Date;

use super::{FDM_PREFIX, line};

/// A grid small enough that the lines cost little: every step of the
/// engine still runs, Rannacher steps included.
const GRID: fdm::GridParameters = fdm::GridParameters {
    space_steps: 40,
    time_steps: 30,
    width: 5.0,
    rannacher_steps: 2,
};

/// The smallest grid: one interior node each side of the spot, so a wrong
/// node count moves the spot off the middle node.
const SMALLEST: fdm::GridParameters = fdm::GridParameters {
    space_steps: fdm::MIN_SPACE_STEPS,
    time_steps: 3,
    width: 2.0,
    rannacher_steps: 1,
};

pub(crate) fn fdm_lines() -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let curve = |factors: [f64; 2]| {
        DiscountCurve::new(&[0.5, 2.0], &factors, CurveInterpolation::LinearZeroRate)
    };
    let snapshot = Snapshot::new(SnapshotParameters {
        valuation_date: Date::new(2024, 3, 1)?,
        clock: DiscountClock::Actual365Fixed,
        spot: 100.0,
        volatility: 0.3,
        discount: curve([0.98, 0.91])?,
        dividend: curve([0.995, 0.97])?,
    })?;
    let calendar = Calendar::new(&[Date::new(2024, 3, 29)?], Weekends::Closed);
    let grid = fdm::FdmGrid::new(GRID)?;
    let mut workspace = fdm::Workspace::new(&grid);
    let model = Gbm::new(&snapshot);
    let mut out = Vec::new();
    for clocks in [
        Clocks::single(DiscountClock::Actual365Fixed),
        Clocks::new(
            DiscountClock::Actual365Fixed,
            DayCount::Business252(&calendar),
        ),
    ] {
        for (option_type, strike, expiry) in [
            (OptionType::Call, 100.0, Date::new(2024, 9, 2)?),
            (OptionType::Put, 92.5, Date::new(2025, 6, 2)?),
        ] {
            let option =
                EuropeanVanilla::new(option_type, strike, expiry)?.resolve(&snapshot, &clocks)?;
            let price = fdm::price(&option, &model, &grid, &mut workspace)?;
            out.push(line(
                FDM_PREFIX,
                &[
                    strike,
                    option.expiry().years(),
                    option.variance_time().years(),
                ],
                &[price],
            ));
        }
    }
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    for (payout, option_type, strike) in [
        (DigitalPayout::Cash, OptionType::Call, 103.7),
        (DigitalPayout::Asset, OptionType::Put, 96.1),
    ] {
        let option = EuropeanDigital::new(option_type, payout, strike, Date::new(2024, 9, 2)?)?
            .resolve(&snapshot, &clocks)?;
        let price = fdm::price(&option, &model, &grid, &mut workspace)?;
        out.push(line(
            FDM_PREFIX,
            &[
                strike,
                option.expiry().years(),
                option.variance_time().years(),
            ],
            &[price],
        ));
    }
    let smallest = fdm::FdmGrid::new(SMALLEST)?;
    let option = EuropeanVanilla::new(OptionType::Put, 100.0, Date::new(2024, 9, 2)?)?
        .resolve(&snapshot, &clocks)?;
    let price = fdm::price(
        &option,
        &model,
        &smallest,
        &mut fdm::Workspace::new(&smallest),
    )?;
    out.push(line(
        FDM_PREFIX,
        &[
            100.0,
            option.expiry().years(),
            option.variance_time().years(),
        ],
        &[price],
    ));
    Ok(out)
}
