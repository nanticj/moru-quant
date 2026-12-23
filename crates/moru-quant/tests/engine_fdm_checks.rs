//! The finite-difference engine's refusals: grids too coarse to resolve
//! anything or beyond the `f64` range, invalid products and workspaces, and
//! grid parameters outside their bounds.
#![cfg(feature = "pricing")]

use moru_quant::analytic::OptionType;
use moru_quant::engine::fdm;
use moru_quant::market::{Snapshot, SnapshotParameters};
use moru_quant::model::Gbm;
use moru_quant::product::EuropeanVanilla;
use moru_quant::time::{Clocks, DiscountClock, DiscountTime, VarianceTime};
use moru_quant::{Error, Input};
use moru_types::time::Date;

mod common;

use common::fdm::{coupon, fdm_price, flat, grid, market, market_at};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn test_fdm_refuses_a_grid_too_coarse_to_resolve_anything() -> TestResult {
    // Volatility 10 over 10 years on 200 steps 20 standard deviations wide
    // is a step of 3.2 in ln S, too coarse to price a call worth 81.9: an
    // error, not a wrong price.
    let snapshot = market(Date::new(2024, 3, 1)?, 10.0)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let option = EuropeanVanilla::new(OptionType::Call, 100.0, Date::new(2034, 3, 1)?)?
        .resolve(&snapshot, &clocks)?;
    let wide = fdm::FdmGrid::new(fdm::GridParameters {
        width: fdm::MAX_GRID_WIDTH,
        ..fdm::DEFAULT_GRID
    })?;
    // Half-width 20·σ√T in ln S, one step each at most.
    let years = option.expiry().years();
    let fewest = (20.0 * 10.0 * years.sqrt()).ceil();
    match fdm_price(&option, &snapshot, &wide) {
        Err(Error::CountTooSmall {
            input: Input::SpaceSteps,
            value: 200,
            min,
            ..
        }) => assert!(
            (f64::from(u32::try_from(min)?) - fewest).abs() < 1.5,
            "{min} against {fewest}"
        ),
        other => return Err(format!("expected CountTooSmall, got {other:?}").into()),
    }
    Ok(())
}

#[test]
fn test_fdm_accepts_a_step_of_exactly_max_log_step() -> TestResult {
    // Volatility 1 over 365 days (1 year on Actual/365 (Fixed)): a
    // half-width of exactly 6 in ln S, a step of exactly 1 on 6 steps,
    // accepted; 5 steps are refused, asking for 6.
    let curve = || flat(0.03);
    let snapshot = Snapshot::new(SnapshotParameters {
        valuation_date: Date::new(2024, 3, 1)?,
        clock: DiscountClock::Actual365Fixed,
        spot: 100.0,
        volatility: 1.0,
        discount: curve()?,
        dividend: curve()?,
    })?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let option = EuropeanVanilla::new(OptionType::Put, 100.0, Date::new(2025, 3, 1)?)?
        .resolve(&snapshot, &clocks)?;
    let on = |space_steps| {
        fdm::FdmGrid::new(fdm::GridParameters {
            space_steps,
            width: 6.0,
            ..fdm::DEFAULT_GRID
        })
    };
    fdm_price(&option, &snapshot, &on(6)?)?;
    assert!(matches!(
        fdm_price(&option, &snapshot, &on(5)?),
        Err(Error::CountTooSmall {
            input: Input::SpaceSteps,
            value: 5,
            min: 6,
            ..
        })
    ));
    Ok(())
}

#[test]
fn test_fdm_checks_the_spot_range_at_each_event() -> TestResult {
    // The highest spot finite at time 0 but past f64 at expiry, once
    // scaled by the forward F(T)/S = e^(0.03·T) ≈ e^0.30: a half-width of
    // 479.4 in ln S puts it at e^(ln(1e100) + 479.4) = e^709.66, below
    // f64::MAX = e^709.78. A put, so no value overflows.
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let snapshot = market_at(
        Date::new(2024, 3, 1)?,
        moru_quant::analytic::bsm::MAX_PRICE,
        10.0,
    )?;
    let option = EuropeanVanilla::new(OptionType::Put, 100.0, Date::new(2034, 3, 1)?)?
        .resolve(&snapshot, &clocks)?;
    let width = 479.4 / (10.0 * option.variance_time().years().sqrt());
    let near_max = fdm::FdmGrid::new(fdm::GridParameters {
        space_steps: 1000,
        width,
        ..fdm::DEFAULT_GRID
    })?;
    assert!(matches!(
        fdm_price(&option, &snapshot, &near_max),
        Err(Error::Overflow { .. })
    ));
    Ok(())
}

#[test]
fn test_fdm_checks_the_spot_range_at_time_zero() -> TestResult {
    // The lowest spot subnormal at time 0 but normal at expiry, once
    // scaled by the forward F(T)/S ≈ e^0.30: a half-width of 478.3 in ln S
    // puts it at e^(ln(1e-100) − 478.3) = e^−708.56, below
    // f64::MIN_POSITIVE = e^−708.40, and e^−708.26 at expiry. The
    // boundary weights come from the spots at time 0, which would lose
    // their precision.
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let snapshot = market_at(
        Date::new(2024, 3, 1)?,
        moru_quant::analytic::bsm::MIN_PRICE,
        10.0,
    )?;
    let option = EuropeanVanilla::new(OptionType::Put, 100.0, Date::new(2034, 3, 1)?)?
        .resolve(&snapshot, &clocks)?;
    let width = 478.3 / (10.0 * option.variance_time().years().sqrt());
    let near_min = fdm::FdmGrid::new(fdm::GridParameters {
        space_steps: 1000,
        width,
        ..fdm::DEFAULT_GRID
    })?;
    assert!(matches!(
        fdm_price(&option, &snapshot, &near_min),
        Err(Error::Underflow { .. })
    ));
    Ok(())
}

#[test]
fn test_fdm_refuses_time_steps_too_long_for_the_rate() -> TestResult {
    // At r = −0.3 over 10 years, 3 time steps would price a put worth 1912
    // far off. Steps of |r|·Δt above MAX_RATE_STEP = 0.5 are
    // refused: 6 steps of 1.67 years (0.5003) are, asking for
    // ceil(0.3·T/0.5) = 7; 7 steps of 1.43 years (0.43) are not.
    let snapshot = Snapshot::new(SnapshotParameters {
        valuation_date: Date::new(2024, 3, 1)?,
        clock: DiscountClock::Actual365Fixed,
        spot: 100.0,
        volatility: 0.25,
        discount: flat(-0.3)?,
        dividend: flat(0.0)?,
    })?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let option = EuropeanVanilla::new(OptionType::Put, 100.0, Date::new(2034, 3, 1)?)?
        .resolve(&snapshot, &clocks)?;
    let on = |time_steps| {
        fdm::FdmGrid::new(fdm::GridParameters {
            time_steps,
            ..fdm::DEFAULT_GRID
        })
    };
    assert!(matches!(
        fdm_price(&option, &snapshot, &on(6)?),
        Err(Error::CountTooSmall {
            input: Input::TimeSteps,
            value: 6,
            min: 7,
            ..
        })
    ));
    fdm_price(&option, &snapshot, &on(7)?)?;
    Ok(())
}

#[test]
fn test_fdm_accepts_a_step_of_exactly_max_rate_step() -> TestResult {
    // A flat curve at 50 % and one plain step over one year: the forward
    // rate over the step is exactly 0.5 (a regression pin of f64), so
    // |r|·Δt equals MAX_RATE_STEP and is accepted.
    let snapshot = Snapshot::new(SnapshotParameters {
        valuation_date: Date::new(2024, 3, 1)?,
        clock: DiscountClock::Actual365Fixed,
        spot: 100.0,
        volatility: 0.25,
        discount: flat(fdm::MAX_RATE_STEP)?,
        dividend: flat(0.0)?,
    })?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let option = EuropeanVanilla::new(OptionType::Put, 100.0, Date::new(2025, 3, 1)?)?
        .resolve(&snapshot, &clocks)?;
    let one_step = fdm::FdmGrid::new(fdm::GridParameters {
        time_steps: 1,
        rannacher_steps: 0,
        ..fdm::DEFAULT_GRID
    })?;
    fdm_price(&option, &snapshot, &one_step)?;
    Ok(())
}

#[test]
fn test_fdm_refuses_grids_beyond_the_f64_range() -> TestResult {
    // Volatility 10 over 10 years 20 standard deviations wide: a
    // half-width of about 633 in ln S, on steps of 0.63, which takes the
    // bounds of the spot range past f64's.
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let default = fdm::FdmGrid::new(fdm::GridParameters {
        space_steps: 1000,
        width: fdm::MAX_GRID_WIDTH,
        ..fdm::DEFAULT_GRID
    })?;
    let expiry = Date::new(2034, 3, 1)?;
    let high = market_at(
        Date::new(2024, 3, 1)?,
        moru_quant::analytic::bsm::MAX_PRICE,
        10.0,
    )?;
    let option = EuropeanVanilla::new(OptionType::Put, 100.0, expiry)?.resolve(&high, &clocks)?;
    assert!(matches!(
        fdm_price(&option, &high, &default),
        Err(Error::Overflow { .. })
    ));
    let low = market_at(
        Date::new(2024, 3, 1)?,
        moru_quant::analytic::bsm::MIN_PRICE,
        10.0,
    )?;
    let option = EuropeanVanilla::new(OptionType::Put, 100.0, expiry)?.resolve(&low, &clocks)?;
    assert!(matches!(
        fdm_price(&option, &low, &default),
        Err(Error::Underflow { .. })
    ));
    // Spot 1e33 keeps the highest spot finite, but a call's values
    // overflow while stepping: an error, not a `NaN` price.
    let edge = market_at(Date::new(2024, 3, 1)?, 1e33, 10.0)?;
    let option = EuropeanVanilla::new(OptionType::Call, 100.0, expiry)?.resolve(&edge, &clocks)?;
    assert!(matches!(
        fdm_price(&option, &edge, &default),
        Err(Error::Overflow { .. })
    ));
    Ok(())
}

#[test]
fn test_fdm_refuses_invalid_products_and_workspaces() -> TestResult {
    let snapshot = market(Date::new(2024, 3, 1)?, 0.25)?;
    let default = fdm::FdmGrid::new(fdm::DEFAULT_GRID)?;
    // Events out of order in discount time, or with variance going back.
    let unordered = coupon([2.0, 0.75], 1.0, 0.0)?;
    assert!(matches!(
        fdm_price(&unordered, &snapshot, &default),
        Err(Error::InvalidElement {
            input: Input::EventTime,
            index: 1,
            ..
        })
    ));
    let mut backwards = coupon([0.75, 2.0], 1.0, 0.0)?;
    backwards.events[1].1 = VarianceTime::new(0.5)?;
    assert!(matches!(
        fdm_price(&backwards, &snapshot, &default),
        Err(Error::InvalidElement {
            input: Input::VarianceTime,
            index: 1,
            ..
        })
    ));
    // A payoff that is not a number.
    let nan = coupon([0.75, 2.0], 1.0, f64::NAN)?;
    assert!(matches!(
        fdm_price(&nan, &snapshot, &default),
        Err(Error::NotFinite {
            input: Input::Payoff,
            ..
        })
    ));
    // Variance accrued in no discount time.
    let mut instant = coupon([0.75, 2.0], 1.0, 0.0)?;
    instant.events[0] = (DiscountTime::new(0.0)?, VarianceTime::new(0.01)?);
    assert!(matches!(
        fdm_price(&instant, &snapshot, &default),
        Err(Error::InvalidElement {
            input: Input::VarianceTime,
            index: 0,
            ..
        })
    ));
    instant.events[0].1 = VarianceTime::new(0.0)?;
    fdm_price(&instant, &snapshot, &default)?;
    // Past the curves' last node.
    let long = coupon([0.75, 12.5], 1.0, 0.0)?;
    assert!(matches!(
        fdm_price(&long, &snapshot, &default),
        Err(Error::OutOfRange {
            input: Input::DiscountTime,
            ..
        })
    ));
    // A workspace made for another grid.
    let product = coupon([0.75, 2.0], 1.0, 0.0)?;
    let mut small = fdm::Workspace::new(&grid(10)?);
    assert!(matches!(
        fdm::price(&product, &Gbm::new(&snapshot), &default, &mut small),
        Err(Error::LengthMismatch { .. })
    ));
    // A European resolved on another date.
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let option = EuropeanVanilla::new(OptionType::Put, 100.0, Date::new(2025, 3, 1)?)?
        .resolve(&snapshot, &clocks)?;
    let later = market(Date::new(2024, 3, 4)?, 0.25)?;
    assert!(matches!(
        fdm_price(&option, &later, &default),
        Err(Error::ValuationDateMismatch { .. })
    ));
    Ok(())
}

#[test]
fn test_fdm_grid_refuses_parameters_outside_its_bounds() {
    let with = |parameters| fdm::FdmGrid::new(parameters).err();
    let base = fdm::DEFAULT_GRID;
    assert!(matches!(
        with(fdm::GridParameters {
            space_steps: fdm::MIN_SPACE_STEPS - 1,
            ..base
        }),
        Some(Error::CountTooSmall {
            input: Input::SpaceSteps,
            ..
        })
    ));
    assert!(matches!(
        with(fdm::GridParameters {
            space_steps: fdm::MAX_SPACE_STEPS + 1,
            ..base
        }),
        Some(Error::CountTooLarge {
            input: Input::SpaceSteps,
            ..
        })
    ));
    assert!(matches!(
        with(fdm::GridParameters {
            time_steps: 0,
            ..base
        }),
        Some(Error::CountTooSmall {
            input: Input::TimeSteps,
            ..
        })
    ));
    assert!(matches!(
        with(fdm::GridParameters {
            time_steps: fdm::MAX_TIME_STEPS + 1,
            ..base
        }),
        Some(Error::CountTooLarge {
            input: Input::TimeSteps,
            ..
        })
    ));
    assert!(matches!(
        with(fdm::GridParameters {
            width: fdm::MIN_GRID_WIDTH.next_down(),
            ..base
        }),
        Some(Error::OutOfRange {
            input: Input::GridWidth,
            ..
        })
    ));
    assert!(matches!(
        with(fdm::GridParameters {
            width: fdm::MAX_GRID_WIDTH.next_up(),
            ..base
        }),
        Some(Error::OutOfRange {
            input: Input::GridWidth,
            ..
        })
    ));
    assert!(matches!(
        with(fdm::GridParameters {
            rannacher_steps: base.time_steps + 1,
            ..base
        }),
        Some(Error::CountTooLarge {
            input: Input::RannacherSteps,
            ..
        })
    ));
    for parameters in [
        fdm::GridParameters {
            space_steps: fdm::MIN_SPACE_STEPS,
            time_steps: 1,
            width: fdm::MIN_GRID_WIDTH,
            rannacher_steps: 1,
        },
        fdm::GridParameters {
            width: fdm::MAX_GRID_WIDTH,
            rannacher_steps: 0,
            ..base
        },
    ] {
        assert!(fdm::FdmGrid::new(parameters).is_ok(), "{parameters:?}");
    }
}
