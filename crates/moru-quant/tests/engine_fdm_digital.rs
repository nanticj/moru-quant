//! European digitals on the finite-difference engine against their closed
//! forms through the analytic adaptor: accuracy at `DEFAULT_GRID`, the
//! order with the strike on a node and off it, and the zero-variance limit.
#![cfg(feature = "pricing")]

use moru_quant::analytic::OptionType;
use moru_quant::engine::{analytic, fdm};
use moru_quant::market::Snapshot;
use moru_quant::product::{DigitalPayout, EuropeanDigital, ResolvedDigital};
use moru_quant::time::{Clocks, DiscountClock};
use moru_types::time::Date;

mod common;

use common::fdm::{RATE, fdm_price, forward, grid, market};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Absolute error at `DEFAULT_GRID` for a one-year digital, per unit of
/// what it pays (1 for cash, the forward for the asset), above the
/// measured errors (`docs/design/architecture.md#finite-differences`).
const DEFAULT_GRID_ABSOLUTE: f64 = 4e-5;

/// Payouts and option types: every digital.
const KINDS: [(DigitalPayout, OptionType); 4] = [
    (DigitalPayout::Cash, OptionType::Call),
    (DigitalPayout::Cash, OptionType::Put),
    (DigitalPayout::Asset, OptionType::Call),
    (DigitalPayout::Asset, OptionType::Put),
];

fn clocks() -> Clocks<'static> {
    Clocks::single(DiscountClock::Actual365Fixed)
}

fn one_year(
    payout: DigitalPayout,
    option_type: OptionType,
    strike: f64,
    snapshot: &Snapshot,
) -> Result<ResolvedDigital, moru_quant::Error> {
    EuropeanDigital::new(option_type, payout, strike, Date::new(2025, 3, 1)?)
        .and_then(|digital| digital.resolve(snapshot, &clocks()))
}

/// A step count as a float, exact below 2^32.
fn count(steps: usize) -> f64 {
    f64::from(u32::try_from(steps).unwrap_or(u32::MAX))
}

/// What one unit of `payout` is worth at expiry, near the forward.
fn unit(payout: DigitalPayout) -> f64 {
    match payout {
        DigitalPayout::Cash => 1.0,
        // DigitalPayout is non-exhaustive; Asset is the other one.
        _ => forward(1.0),
    }
}

#[test]
fn test_fdm_digital_matches_the_closed_form() -> TestResult {
    let snapshot = market(Date::new(2024, 3, 1)?, 0.25)?;
    let default = fdm::FdmGrid::new(fdm::DEFAULT_GRID)?;
    for (payout, option_type) in KINDS {
        // Strikes 0.7 apart from 60.3 to 149.9 fall anywhere in their cells.
        for strike in (0..129_u32).map(|i| 60.3 + 0.7 * f64::from(i)) {
            let digital = one_year(payout, option_type, strike, &snapshot)?;
            let error = (fdm_price(&digital, &snapshot, &default)?
                - analytic::price_digital(&digital, &snapshot)?)
            .abs();
            assert!(
                error < DEFAULT_GRID_ABSOLUTE * unit(payout),
                "{payout:?} {option_type:?} {strike}: {error:e}"
            );
        }
    }
    Ok(())
}

#[test]
fn test_fdm_digital_converges_at_second_order_on_a_node() -> TestResult {
    // The strike at the forward, on the middle node at expiry: the jump
    // averaged over its cell (half the payout there) keeps the error smooth
    // in the step, and doubling both counts divides it by 4. At the node
    // alone the payoff is first order.
    let snapshot = market(Date::new(2024, 3, 1)?, 0.25)?;
    for (payout, option_type) in KINDS {
        let digital = one_year(payout, option_type, forward(1.0), &snapshot)?;
        let exact = analytic::price_digital(&digital, &snapshot)?;
        let mut errors = [0.0; 3];
        for (error, steps) in errors.iter_mut().zip([50, 100, 200]) {
            *error = fdm_price(&digital, &snapshot, &grid(steps)?)? - exact;
        }
        let [coarse, middle, fine] = errors;
        for (wide, narrow) in [(coarse, middle), (middle, fine)] {
            let ratio = wide / narrow;
            assert!(
                (3.8..4.2).contains(&ratio),
                "{payout:?} {option_type:?}: error ratio {ratio}"
            );
        }
    }
    Ok(())
}

#[test]
fn test_fdm_digital_converges_at_second_order_off_the_nodes() -> TestResult {
    // Forty strikes from 80 to 120 fall anywhere within their cells; the
    // largest error falls by 3.6 to 4.0 on each doubling (measured,
    // 2026-12-14), against about 2 for first order.
    let snapshot = market(Date::new(2024, 3, 1)?, 0.25)?;
    let mut largest = [0.0_f64; 3];
    for (error, steps) in largest.iter_mut().zip([50, 100, 200]) {
        let on = grid(steps)?;
        for i in 0..40_u32 {
            let strike = 80.0 + 1.0137 * f64::from(i);
            let digital = one_year(DigitalPayout::Cash, OptionType::Call, strike, &snapshot)?;
            let exact = analytic::price_digital(&digital, &snapshot)?;
            *error = error.max((fdm_price(&digital, &snapshot, &on)? - exact).abs());
        }
    }
    let [coarse, middle, fine] = largest;
    for (wide, narrow) in [(coarse, middle), (middle, fine)] {
        let ratio = wide / narrow;
        assert!(ratio > 3.4, "largest error ratio {ratio}");
    }
    Ok(())
}

#[test]
fn test_fdm_digital_with_no_variance_is_its_limit() -> TestResult {
    // Zero volatility: the payout discounted if the forward is in the
    // money, nothing if out of it, half at it, as the closed form's limit.
    // At the forward the closed form jumps, and a strike a few ulps off it
    // gives 0 or the whole; half of call and put together does not. The
    // grid only discounts, off by rannacher_steps·(r·Δt)²/4 of the value
    // (docs/design/architecture.md#finite-differences); at the forward the
    // asset's average over the strike's cell also carries S's growth over
    // its upper half, h/4 of the value, h the step in ln S; the bound
    // allows h/2.
    let snapshot = market(Date::new(2024, 3, 1)?, 0.0)?;
    let default = fdm::FdmGrid::new(fdm::DEFAULT_GRID)?;
    let grid = fdm::DEFAULT_GRID;
    let step = RATE / count(grid.time_steps);
    // The grid's half-width at the floor on the deviation, over its steps.
    let log_step = fdm::MIN_GRID_STD_DEV * grid.width / count(grid.space_steps);
    let rannacher = count(grid.rannacher_steps);
    for (payout, option_type) in KINDS {
        for (strike, at_the_forward) in [(90.0, false), (forward(1.0), true), (110.0, false)] {
            let digital = one_year(payout, option_type, strike, &snapshot)?;
            let exact = if at_the_forward {
                let opposite = match option_type {
                    OptionType::Call => OptionType::Put,
                    _ => OptionType::Call,
                };
                let other = one_year(payout, opposite, strike, &snapshot)?;
                0.5 * (analytic::price_digital(&digital, &snapshot)?
                    + analytic::price_digital(&other, &snapshot)?)
            } else {
                analytic::price_digital(&digital, &snapshot)?
            };
            let cell = if at_the_forward { log_step / 2.0 } else { 0.0 };
            let bound = (1.5 * rannacher * step * step / 4.0 + cell) * exact + 1e-12 * unit(payout);
            let price = fdm_price(&digital, &snapshot, &default)?;
            assert!(
                (price - exact).abs() <= bound,
                "{payout:?} {option_type:?} {strike}: {price} against {exact}"
            );
        }
    }
    Ok(())
}

#[test]
fn test_fdm_digital_refuses_another_valuation_date() -> TestResult {
    // Resolved on 2024-03-01, its times are not those of a snapshot three
    // days later.
    let digital = one_year(
        DigitalPayout::Cash,
        OptionType::Call,
        100.0,
        &market(Date::new(2024, 3, 1)?, 0.25)?,
    )?;
    let later = market(Date::new(2024, 3, 4)?, 0.25)?;
    let default = fdm::FdmGrid::new(fdm::DEFAULT_GRID)?;
    assert!(matches!(
        fdm_price(&digital, &later, &default),
        Err(moru_quant::Error::ValuationDateMismatch { .. })
    ));
    Ok(())
}
