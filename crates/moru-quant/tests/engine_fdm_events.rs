//! The finite-difference engine around a product's events: an event rule
//! that jumps in the spot, against a quadrature of the closed form; the
//! fewest time steps a refusal names; and curves that end at the expiry.
#![cfg(feature = "pricing")]

use moru_quant::analytic::OptionType;
use moru_quant::analytic::bsm::{self, Inputs, Parameters};
use moru_quant::engine::{GridProduct, fdm};
use moru_quant::market::{CurveInterpolation, DiscountCurve, Snapshot, SnapshotParameters};
use moru_quant::math::{elementary, normal};
use moru_quant::product::EuropeanVanilla;
use moru_quant::time::{Clocks, DiscountClock, DiscountTime, VarianceTime};
use moru_quant::{Error, Input};
use moru_types::time::Date;

mod common;

use common::fdm::{DIVIDEND, RATE, SPOT, coupon, fdm_price, flat, grid, market, relative};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const VOLATILITY: f64 = 0.25;
const STRIKE: f64 = 100.0;

/// A one-year call that is worth nothing if the spot is at or above the
/// barrier at its one earlier event.
struct KnockOut {
    events: [(DiscountTime, VarianceTime); 2],
    barrier: f64,
}

impl GridProduct for KnockOut {
    fn check_market(&self, _market: &Snapshot) -> Result<(), Error> {
        Ok(())
    }

    fn events(&self) -> &[(DiscountTime, VarianceTime)] {
        &self.events
    }

    fn terminal(&self, spot: f64) -> f64 {
        (spot - STRIKE).max(0.0)
    }

    fn at_event(&self, _event: usize, spot: f64, continuation: f64) -> f64 {
        if spot >= self.barrier {
            0.0
        } else {
            continuation
        }
    }
}

fn knock_out(time: f64, barrier: f64) -> Result<KnockOut, Error> {
    let at = |t| Ok::<_, Error>((DiscountTime::new(t)?, VarianceTime::new(t)?));
    Ok(KnockOut {
        events: [at(time)?, at(1.0)?],
        barrier,
    })
}

/// The knock-out's value without a grid: the closed-form call at the event,
/// integrated over the lognormal spot below the barrier by Simpson's rule
/// from 10 standard deviations down.
fn by_quadrature(time: f64, barrier: f64) -> Result<f64, Error> {
    const INTERVALS: u32 = 4000;
    let deviation = VOLATILITY * time.sqrt();
    let drift = (RATE - DIVIDEND) * time - 0.5 * deviation * deviation;
    let top = (elementary::ln(barrier / SPOT) - drift) / deviation;
    let (bottom, width) = (-10.0, (top + 10.0) / f64::from(INTERVALS));
    let mut sum = 0.0;
    for i in 0..=INTERVALS {
        let z = bottom + f64::from(i) * width;
        let call = bsm::price(
            OptionType::Call,
            &Inputs::new(Parameters {
                spot: SPOT * elementary::exp(drift + deviation * z),
                strike: STRIKE,
                rate: RATE,
                cost_of_carry: RATE - DIVIDEND,
                volatility: VOLATILITY,
                time: 1.0 - time,
            })?,
        );
        let weight = match i {
            0 | INTERVALS => 1.0,
            _ if i % 2 == 1 => 4.0,
            _ => 2.0,
        };
        sum += weight * call * normal::pdf(z);
    }
    Ok(elementary::exp(-RATE * time) * sum * width / 3.0)
}

#[test]
fn test_fdm_damps_the_jump_an_event_rule_leaves() -> TestResult {
    // An early knock-out at the spot, the hardest place: without Rannacher
    // steps after the event, Crank–Nicolson keeps the jump's oscillation,
    // and 200 time steps are 10 % off what 4,000 give on the same nodes.
    let snapshot = market(Date::new(2024, 3, 1)?, VOLATILITY)?;
    let product = knock_out(0.02, 100.0)?;
    let on = |time_steps| -> Result<f64, Error> {
        let grid = fdm::FdmGrid::new(fdm::GridParameters {
            time_steps,
            ..fdm::DEFAULT_GRID
        })?;
        fdm_price(&product, &snapshot, &grid)
    };
    let error = relative(on(200)?, on(4000)?);
    assert!(error < 2e-3, "200 against 4,000 time steps: {error:e}");
    Ok(())
}

#[test]
fn test_fdm_knock_out_approaches_the_quadrature() -> TestResult {
    // The jump is sampled at nodes: first order in the space step, so the
    // error is bounded by a multiple of the step h in ln S, 1.5/steps here.
    let snapshot = market(Date::new(2024, 3, 1)?, VOLATILITY)?;
    for (time, barrier, multiple) in [(0.5, 120.0, 2.0), (0.02, 100.0, 16.0)] {
        let exact = by_quadrature(time, barrier)?;
        let product = knock_out(time, barrier)?;
        for steps in [100, 200, 400, 800] {
            let h = 1.5 / f64::from(u32::try_from(steps)?);
            let error = relative(fdm_price(&product, &snapshot, &grid(steps)?)?, exact);
            assert!(
                error < multiple * h,
                "{time} {barrier} at {steps}: {error:e}, {:e} of h",
                error / h
            );
        }
    }
    Ok(())
}

#[test]
fn test_fdm_names_the_fewest_time_steps_over_several_events() -> TestResult {
    // Each row: r, the two events, and the fewest time steps in all.
    // r = 0.8 with events at 1.2 and 3 years: the first interval needs
    // ⌈0.8·1.2/0.5⌉ = 2 steps and the second ⌈0.8·1.8/0.5⌉ = 3; shared by
    // length and rounded up, 4 in all give the second ⌈2.4⌉ = 3 and the
    // first ⌈1.6⌉ = 2, while 3 give the second only 2.
    // r = 0.9 with events at 3.6 and 9 years: the first needs ⌈6.48⌉ = 7,
    // and 15 in all give it 15·0.4 = 6 exactly, a quotient that rounds
    // to just below 15 on the way back.
    // r = 0.1 with events at 0.3 and 10.3 years: two steps of 5 years in
    // the second reach the limit of 0.5 exactly, and are accepted although
    // rounding takes one past it.
    // r = 0.6 with events at 3.2 and 6.4 years: each needs ⌈3.84⌉ = 4, and
    // 6 in all give the second 3.0000000000000004, rounded up.
    for (rate, events, fewest) in [
        (0.8, [1.2, 3.0], 4),
        (0.9, [3.6, 9.0], 16),
        (0.1, [0.3, 10.3], 2),
        (0.6, [3.2, 6.4], 6),
    ] {
        let snapshot = Snapshot::new(SnapshotParameters {
            valuation_date: Date::new(2024, 3, 1)?,
            clock: DiscountClock::Actual365Fixed,
            spot: SPOT,
            volatility: VOLATILITY,
            discount: flat(rate)?,
            dividend: flat(0.0)?,
        })?;
        let product = coupon(events, 1.0, 1.0)?;
        let on = |time_steps| -> Result<f64, Error> {
            let grid = fdm::FdmGrid::new(fdm::GridParameters {
                time_steps,
                rannacher_steps: 0,
                ..fdm::DEFAULT_GRID
            })?;
            fdm_price(&product, &snapshot, &grid)
        };
        let result = on(fewest - 1);
        assert!(
            matches!(
                result,
                Err(Error::CountTooSmall {
                    input: Input::TimeSteps,
                    min,
                    ..
                }) if min == fewest
            ),
            "{rate}: {result:?}"
        );
        on(fewest)?;
    }
    Ok(())
}

#[test]
fn test_fdm_names_an_accepted_time_step_count_from_any_coarser_grid() -> TestResult {
    // One interval at a flat rate: every refusal names the same count, which
    // is accepted, also where its steps reach |r|·Δt = 0.5 exactly (30 % over
    // 15 years in 9 steps).
    let mut refusals = 0;
    for (percent, half_years) in (1..=100).flat_map(|p| (1..=60).map(move |t| (p, t))) {
        let (rate, years) = (f64::from(percent) / 100.0, f64::from(half_years) / 2.0);
        // |r|·T/0.5 = percent·half_years/100, rounded up.
        let fewest = usize::try_from((percent * half_years + 99) / 100)?;
        let curve = |rate: f64| {
            DiscountCurve::new(
                &[years],
                &[elementary::exp(-rate * years)],
                CurveInterpolation::LogLinearDiscount,
            )
        };
        let snapshot = Snapshot::new(SnapshotParameters {
            valuation_date: Date::new(2024, 3, 1)?,
            clock: DiscountClock::Actual365Fixed,
            spot: SPOT,
            volatility: VOLATILITY,
            discount: curve(rate)?,
            dividend: curve(0.0)?,
        })?;
        let product = coupon([0.0, years], 0.0, 1.0)?;
        let on = |time_steps| -> Result<f64, Error> {
            let grid = fdm::FdmGrid::new(fdm::GridParameters {
                space_steps: 10,
                time_steps,
                rannacher_steps: 0,
                ..fdm::DEFAULT_GRID
            })?;
            fdm_price(&product, &snapshot, &grid)
        };
        for time_steps in 1..fewest {
            let result = on(time_steps);
            assert!(
                matches!(result, Err(Error::CountTooSmall { min, .. }) if min == fewest),
                "{percent} % over {years} years on {time_steps}, not {fewest}: {result:?}"
            );
            refusals += 1;
        }
        on(fewest)?;
    }
    assert!(refusals > 10_000, "only {refusals} refusals tried");
    Ok(())
}

#[test]
fn test_fdm_refusal_always_asks_for_more_time_steps() -> TestResult {
    // A caller that retries with the count a refusal names gets a price
    // after a few tries, never the same refusal again.
    let mut refusals = 0;
    for tenths in 1..=10 {
        let rate = f64::from(tenths) / 10.0;
        let snapshot = Snapshot::new(SnapshotParameters {
            valuation_date: Date::new(2024, 3, 1)?,
            clock: DiscountClock::Actual365Fixed,
            spot: SPOT,
            volatility: VOLATILITY,
            discount: flat(rate)?,
            dividend: flat(0.0)?,
        })?;
        for (first, second) in (1..=40)
            .step_by(3)
            .flat_map(|a| (a + 1..=110).map(move |b| (a, b)))
        {
            let product = coupon(
                [f64::from(first) / 10.0, f64::from(second) / 10.0],
                1.0,
                1.0,
            )?;
            let mut time_steps = 1;
            loop {
                let grid = fdm::FdmGrid::new(fdm::GridParameters {
                    space_steps: 10,
                    time_steps,
                    rannacher_steps: 0,
                    ..fdm::DEFAULT_GRID
                })?;
                match fdm_price(&product, &snapshot, &grid) {
                    Err(Error::CountTooSmall { min, .. }) => {
                        assert!(
                            min > time_steps,
                            "{rate}, {first}, {second}: {time_steps} refused, {min} asked for"
                        );
                        refusals += 1;
                        time_steps = min;
                    }
                    result => {
                        result?;
                        break;
                    }
                }
            }
        }
    }
    assert!(refusals > 1000, "only {refusals} refusals tried");
    Ok(())
}

#[test]
fn test_fdm_prices_on_curves_that_end_at_the_expiry() -> TestResult {
    // The last step ends at the curves' last node: a step time rounded an
    // ulp past it would be refused.
    let date = Date::new(2024, 3, 1)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    for days in 1..=800_i32 {
        let expiry = date.add_days(i64::from(days))?;
        let years = f64::from(days) / 365.0;
        let curve = |rate: f64| {
            DiscountCurve::new(
                &[years],
                &[elementary::exp(-rate * years)],
                CurveInterpolation::LogLinearDiscount,
            )
        };
        let snapshot = Snapshot::new(SnapshotParameters {
            valuation_date: date,
            clock: DiscountClock::Actual365Fixed,
            spot: SPOT,
            volatility: VOLATILITY,
            discount: curve(RATE)?,
            dividend: curve(DIVIDEND)?,
        })?;
        let option =
            EuropeanVanilla::new(OptionType::Call, STRIKE, expiry)?.resolve(&snapshot, &clocks)?;
        for time_steps in [7, 49] {
            let grid = fdm::FdmGrid::new(fdm::GridParameters {
                space_steps: 10,
                time_steps,
                ..fdm::DEFAULT_GRID
            })?;
            fdm_price(&option, &snapshot, &grid)
                .map_err(|e| format!("{days} days, {time_steps} steps: {e}"))?;
        }
    }
    Ok(())
}
