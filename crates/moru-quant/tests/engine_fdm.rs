//! The finite-difference engine against the closed forms: European
//! vanillas against `bsm` through the analytic adaptor with their measured
//! order, a trading-day clock, a weekend with no variance, and products
//! defined here through the public trait; its refusals are in
//! `engine_fdm_checks.rs`.
#![cfg(feature = "pricing")]

use moru_quant::Error;
use moru_quant::analytic::OptionType;
use moru_quant::engine::{GridProduct, analytic, fdm};
use moru_quant::market::Snapshot;
use moru_quant::math::elementary;
use moru_quant::model::Gbm;
use moru_quant::product::{EuropeanVanilla, ResolvedEuropean};
use moru_quant::time::{
    Calendar, Clocks, DayCount, DiscountClock, DiscountTime, VarianceTime, Weekends,
};
use moru_types::time::Date;

mod common;

use common::fdm::{
    DIVIDEND, RATE, SPOT, at_the_forward, coupon, fdm_price, forward, grid, market, relative,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Relative error at `DEFAULT_GRID` for a one-year option, above the
/// measured errors in `docs/design/architecture.md#finite-differences`.
const DEFAULT_GRID_RELATIVE: f64 = 2e-4;

/// Bound on the error of a price with no variance worth `value`, over
/// `years` on `DEFAULT_GRID`: the time steps' discounting alone. A
/// Rannacher half step discounts by 1/(1 + r·Δt/2), off e^(−r·Δt/2) by
/// (r·Δt)²/8 relative, so its steps leave rannacher_steps·(r·Δt)²/4 of the
/// value; Crank–Nicolson's steps are off at third order. Half as much
/// again for those, and 1e-12 of the forward for the rounding of a value
/// near zero.
fn discounting_bound(value: f64, years: f64, forward: f64) -> f64 {
    let grid = fdm::DEFAULT_GRID;
    let step = RATE * years / f64::from(u32::try_from(grid.time_steps).unwrap_or(u32::MAX));
    let rannacher = f64::from(u32::try_from(grid.rannacher_steps).unwrap_or(u32::MAX));
    1.5 * rannacher * step * step / 4.0 * value + 1e-12 * forward
}

#[test]
fn test_fdm_prices_europeans_at_the_default_grid() -> TestResult {
    let snapshot = market(Date::new(2024, 3, 1)?, 0.25)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let default = fdm::FdmGrid::new(fdm::DEFAULT_GRID)?;
    for (option_type, strike) in [
        (OptionType::Call, 100.0),
        (OptionType::Put, 100.0),
        (OptionType::Call, 87.3),
        (OptionType::Put, 113.1),
    ] {
        let option = EuropeanVanilla::new(option_type, strike, Date::new(2025, 3, 1)?)?
            .resolve(&snapshot, &clocks)?;
        let exact = analytic::price(&option, &snapshot)?;
        let error = relative(fdm_price(&option, &snapshot, &default)?, exact);
        assert!(
            error < DEFAULT_GRID_RELATIVE,
            "{option_type:?} {strike}: {error:e}"
        );
    }
    Ok(())
}

#[test]
fn test_fdm_converges_at_second_order() -> TestResult {
    // The strike at the forward, on the middle node at expiry, where the
    // error is smooth in the step: doubling both step counts divides it
    // by 4.
    let snapshot = market(Date::new(2024, 3, 1)?, 0.25)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let option = at_the_forward(OptionType::Call, Date::new(2025, 3, 1)?, &snapshot, &clocks)?;
    let exact = analytic::price(&option, &snapshot)?;
    let mut errors = [0.0; 3];
    for (error, steps) in errors.iter_mut().zip([50, 100, 200]) {
        *error = fdm_price(&option, &snapshot, &grid(steps)?)? - exact;
    }
    let [coarse, middle, fine] = errors;
    for (wide, narrow) in [(coarse, middle), (middle, fine)] {
        let ratio = wide / narrow;
        assert!((3.8..4.2).contains(&ratio), "error ratio {ratio}");
    }
    Ok(())
}

#[test]
fn test_fdm_follows_a_trading_day_clock() -> TestResult {
    // Five weeks with a made-up holiday: the total variance is the
    // adaptor's, so the two agree as on a single clock.
    let snapshot = market(Date::new(2024, 3, 1)?, 0.3)?;
    let calendar = Calendar::new(&[Date::new(2024, 3, 6)?], Weekends::Closed);
    let clocks = Clocks::new(
        DiscountClock::Actual365Fixed,
        DayCount::Business252(&calendar),
    );
    let default = fdm::FdmGrid::new(fdm::DEFAULT_GRID)?;
    for option_type in [OptionType::Call, OptionType::Put] {
        let option = EuropeanVanilla::new(option_type, 100.0, Date::new(2024, 4, 5)?)?
            .resolve(&snapshot, &clocks)?;
        let error = relative(
            fdm_price(&option, &snapshot, &default)?,
            analytic::price(&option, &snapshot)?,
        );
        assert!(error < DEFAULT_GRID_RELATIVE, "{option_type:?}: {error:e}");
    }
    // Saturday to Monday: no variance, the discounted intrinsic value on
    // the forward.
    let weekend = market(Date::new(2024, 3, 2)?, 0.3)?;
    let option = EuropeanVanilla::new(OptionType::Call, 95.0, Date::new(2024, 3, 4)?)?
        .resolve(&weekend, &clocks)?;
    let error = relative(
        fdm_price(&option, &weekend, &default)?,
        analytic::price(&option, &weekend)?,
    );
    assert!(error < DEFAULT_GRID_RELATIVE, "weekend: {error:e}");
    Ok(())
}

#[test]
fn test_fdm_is_exact_without_variance() -> TestResult {
    // With no variance, a log-spot grid that kept the carry r − q as a
    // pure drift under central differences would oscillate at the kink.
    // The price is the discounted intrinsic value on the forward,
    // e^(−rT)·max(F − K, 0), up to the time steps' discounting
    // (Crank–Nicolson's e^(−r·Δt) to third order, a Rannacher half step's
    // to second).
    let snapshot = market(Date::new(2024, 3, 1)?, 0.0)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let default = fdm::FdmGrid::new(fdm::DEFAULT_GRID)?;
    let expiry = Date::new(2025, 3, 1)?;
    let years = EuropeanVanilla::new(OptionType::Call, 100.0, expiry)?
        .resolve(&snapshot, &clocks)?
        .expiry()
        .years();
    let (forward, discount) = (forward(years), elementary::exp(-RATE * years));
    for strike in [50.0, forward, 103.0, 103.04, 103.1] {
        let option =
            EuropeanVanilla::new(OptionType::Call, strike, expiry)?.resolve(&snapshot, &clocks)?;
        let exact = discount * (forward - strike).max(0.0);
        let error = (fdm_price(&option, &snapshot, &default)? - exact).abs();
        assert!(
            error < discounting_bound(exact, years, forward),
            "strike {strike}: {error:e} against {exact}"
        );
    }
    Ok(())
}

#[test]
fn test_fdm_prices_a_trading_day_weekend() -> TestResult {
    // Saturday to Monday on a trading-day clock carries no variance; the
    // price is exact up to discounting, at the money and at the forward.
    let calendar = Calendar::new(&[], Weekends::Closed);
    let clocks = Clocks::new(
        DiscountClock::Actual365Fixed,
        DayCount::Business252(&calendar),
    );
    let default = fdm::FdmGrid::new(fdm::DEFAULT_GRID)?;
    let saturday = market(Date::new(2024, 3, 2)?, 0.3)?;
    let monday = Date::new(2024, 3, 4)?;
    for option in [
        EuropeanVanilla::new(OptionType::Call, SPOT, monday)?.resolve(&saturday, &clocks)?,
        at_the_forward(OptionType::Call, monday, &saturday, &clocks)?,
    ] {
        let exact = analytic::price(&option, &saturday)?;
        let error = (fdm_price(&option, &saturday, &default)? - exact).abs();
        assert!(
            error < discounting_bound(exact, option.expiry().years(), SPOT),
            "strike {}: {error:e}",
            option.strike()
        );
    }
    // Friday to Tuesday: two business days of variance (Friday and Monday,
    // counted in [start, end)), accrued evenly over four days of discount
    // time. Second order as both counts double, the strike at the forward.
    let friday = market(Date::new(2024, 3, 8)?, 0.3)?;
    let option = at_the_forward(OptionType::Call, Date::new(2024, 3, 12)?, &friday, &clocks)?;
    let exact = analytic::price(&option, &friday)?;
    let mut errors = [0.0; 3];
    for (error, steps) in errors.iter_mut().zip([50, 100, 200]) {
        *error = fdm_price(&option, &friday, &grid(steps)?)? - exact;
    }
    let [coarse, middle, fine] = errors;
    for (wide, narrow) in [(coarse, middle), (middle, fine)] {
        let ratio = wide / narrow;
        assert!((3.8..4.2).contains(&ratio), "error ratio {ratio}");
    }
    Ok(())
}

#[test]
fn test_fdm_prices_a_short_low_volatility_option() -> TestResult {
    // One day at volatility 1 % has a standard deviation of 5e-4 in ln S,
    // above the floor MIN_GRID_STD_DEV = 1e-4, so the grid's width follows
    // it; a floor of 0.01 would make the grid 20 times too wide.
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let default = fdm::FdmGrid::new(fdm::DEFAULT_GRID)?;
    for (volatility, strike) in [(0.01, SPOT), (0.07, SPOT)] {
        let snapshot = market(Date::new(2024, 3, 1)?, volatility)?;
        let option = EuropeanVanilla::new(OptionType::Call, strike, Date::new(2024, 3, 2)?)?
            .resolve(&snapshot, &clocks)?;
        let error = relative(
            fdm_price(&option, &snapshot, &default)?,
            analytic::price(&option, &snapshot)?,
        );
        assert!(
            error < DEFAULT_GRID_RELATIVE,
            "volatility {volatility}: {error:e}"
        );
    }
    Ok(())
}

#[test]
fn test_fdm_rannacher_steps_damp_the_kink_at_the_strike() -> TestResult {
    // A one-month call struck at the forward (its kink on a node) on 10
    // time steps, each far longer than the kink's diffusion over one space
    // step: plain Crank–Nicolson keeps its oscillation, two Rannacher steps
    // damp it.
    let snapshot = market(Date::new(2024, 3, 1)?, 0.25)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let option = at_the_forward(OptionType::Call, Date::new(2024, 4, 1)?, &snapshot, &clocks)?;
    let exact = analytic::price(&option, &snapshot)?;
    let error = |rannacher_steps| -> Result<f64, Error> {
        let coarse = fdm::FdmGrid::new(fdm::GridParameters {
            space_steps: 400,
            time_steps: 10,
            width: 6.0,
            rannacher_steps,
        })?;
        Ok(relative(fdm_price(&option, &snapshot, &coarse)?, exact))
    };
    let (plain, damped) = (error(0)?, error(2)?);
    assert!(plain > 1e-2, "plain Crank–Nicolson: {plain:e}");
    assert!(damped < 2e-3, "with Rannacher steps: {damped:e}");
    Ok(())
}

#[test]
fn test_fdm_prices_every_expiry_day() -> TestResult {
    // Step times measured back from the event can round a first step's
    // start below zero for some expiries (43, 77 and 86 days among them),
    // which the curves refuse. Few space steps: the time grid alone
    // decides.
    let snapshot = market(Date::new(2024, 3, 1)?, 0.25)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let coarse = fdm::FdmGrid::new(fdm::GridParameters {
        space_steps: 10,
        ..fdm::DEFAULT_GRID
    })?;
    let mut workspace = fdm::Workspace::new(&coarse);
    for days in 1..=400 {
        let expiry = Date::new(2024, 3, 1)?.add_days(days)?;
        let option =
            EuropeanVanilla::new(OptionType::Call, 100.0, expiry)?.resolve(&snapshot, &clocks)?;
        fdm::price(&option, &Gbm::new(&snapshot), &coarse, &mut workspace)?;
    }
    Ok(())
}

#[test]
fn test_fdm_call_error_follows_the_total_variance() -> TestResult {
    // Volatility 1 over 10 years at `DEFAULT_GRID`: the leading error
    // σ²·T·h²/24 of central differences on e^y (h the grid's step)
    // predicts 3.8e-3 relative; measured 4.1e-3.
    let snapshot = market(Date::new(2024, 3, 1)?, 1.0)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let option = EuropeanVanilla::new(OptionType::Call, 100.0, Date::new(2034, 3, 1)?)?
        .resolve(&snapshot, &clocks)?;
    let error = relative(
        fdm_price(&option, &snapshot, &fdm::FdmGrid::new(fdm::DEFAULT_GRID)?)?,
        analytic::price(&option, &snapshot)?,
    );
    let years = option.expiry().years();
    let step = fdm::DEFAULT_GRID.width * years.sqrt() / 200.0;
    let predicted = years * step * step / 24.0;
    let ratio = error / predicted;
    assert!(
        (0.85..1.15).contains(&ratio),
        "error {error:e}, predicted {predicted:e}"
    );
    Ok(())
}

/// A call spread defined outside the crate: long a call at the lower
/// strike, short one at the upper, on the public trait.
struct CallSpread {
    long: ResolvedEuropean,
    short: ResolvedEuropean,
}

impl GridProduct for CallSpread {
    fn check_market(&self, market: &Snapshot) -> Result<(), Error> {
        self.long.check_market(market)
    }

    fn events(&self) -> &[(DiscountTime, VarianceTime)] {
        self.long.events()
    }

    fn terminal(&self, spot: f64) -> f64 {
        // A grid spot is finite and positive, so neither payoff fails; a
        // NaN would be reported by the engine.
        self.long.terminal(spot) - self.short.terminal(spot)
    }
}

#[test]
fn test_fdm_prices_a_product_defined_outside_the_crate() -> TestResult {
    let snapshot = market(Date::new(2024, 3, 1)?, 0.25)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let expiry = Date::new(2024, 12, 2)?;
    let call = |strike| {
        EuropeanVanilla::new(OptionType::Call, strike, expiry)?.resolve(&snapshot, &clocks)
    };
    let default = fdm::FdmGrid::new(fdm::DEFAULT_GRID)?;
    let spread = CallSpread {
        long: call(95.0)?,
        short: call(110.0)?,
    };
    let exact =
        analytic::price(&spread.long, &snapshot)? - analytic::price(&spread.short, &snapshot)?;
    let error = relative(fdm_price(&spread, &snapshot, &default)?, exact);
    assert!(error < DEFAULT_GRID_RELATIVE, "spread: {error:e}");
    // Its short side alone, a negative payoff, prices as minus the call.
    let short = CallSpread {
        long: call(200.0)?,
        short: call(110.0)?,
    };
    let exact =
        analytic::price(&short.long, &snapshot)? - analytic::price(&short.short, &snapshot)?;
    assert!(exact < 0.0);
    let error = relative(fdm_price(&short, &snapshot, &default)?, exact);
    assert!(error < DEFAULT_GRID_RELATIVE, "short: {error:e}");
    Ok(())
}

/// A European with an extra event before expiry that keeps the default
/// rule: an event with no effect, which must price as the European.
struct Observed {
    option: ResolvedEuropean,
    events: [(DiscountTime, VarianceTime); 2],
}

impl GridProduct for Observed {
    fn check_market(&self, market: &Snapshot) -> Result<(), Error> {
        self.option.check_market(market)
    }

    fn events(&self) -> &[(DiscountTime, VarianceTime)] {
        &self.events
    }

    fn terminal(&self, spot: f64) -> f64 {
        self.option.terminal(spot)
    }
}

#[test]
fn test_fdm_keeps_the_value_through_an_event_with_the_default_rule() -> TestResult {
    // The extra event splits the variance unevenly (a third of it in the
    // first quarter of discount time), so each interval's variance rate
    // must come from its own two events.
    let snapshot = market(Date::new(2024, 3, 1)?, 0.25)?;
    let clocks = Clocks::single(DiscountClock::Actual365Fixed);
    let default = fdm::FdmGrid::new(fdm::DEFAULT_GRID)?;
    for option_type in [OptionType::Call, OptionType::Put] {
        let option = EuropeanVanilla::new(option_type, 100.0, Date::new(2025, 3, 1)?)?
            .resolve(&snapshot, &clocks)?;
        let expiry = (option.expiry(), option.variance_time());
        let first = (
            DiscountTime::new(0.25 * expiry.0.years())?,
            VarianceTime::new(expiry.1.years() / 3.0)?,
        );
        let observed = Observed {
            option,
            events: [first, expiry],
        };
        let exact = analytic::price(&observed.option, &snapshot)?;
        let error = relative(fdm_price(&observed, &snapshot, &default)?, exact);
        assert!(error < DEFAULT_GRID_RELATIVE, "{option_type:?}: {error:e}");
    }
    Ok(())
}

#[test]
fn test_fdm_applies_events_and_discounts_between_them() -> TestResult {
    let snapshot = market(Date::new(2024, 3, 1)?, 0.25)?;
    let product = coupon([0.75, 2.0], 7.0, 0.0)?;
    // 7 paid at 0.75 years at the flat 5 %: 7·e^(−0.0375).
    let exact = 7.0 * elementary::exp(-0.05 * 0.75);
    // Crank–Nicolson discounts a step by (1 − r·Δt/2)/(1 + r·Δt/2), off
    // e^(−r·Δt) by (r·Δt)³/12; over the coupon's 75 steps of 0.01 years
    // that is (r·Δt)²·r·t/12 ≈ 7.8e-10 relative.
    // Each Rannacher step back from the coupon adds (r·Δt)²/4.
    let plain = 0.05 * 0.05 * 0.05 * 0.01 * 0.01 * 0.75 / 12.0;
    for rannacher_steps in [0, 2] {
        let grid = fdm::FdmGrid::new(fdm::GridParameters {
            rannacher_steps,
            ..fdm::DEFAULT_GRID
        })?;
        let damping = f64::from(u32::try_from(rannacher_steps)?) * 0.05 * 0.05 * 0.01 * 0.01 / 4.0;
        let bound = plain + damping;
        let error = relative(fdm_price(&product, &snapshot, &grid)?, exact);
        assert!(error < 1.01 * bound, "coupon: {error:e} against {bound:e}");
    }
    Ok(())
}

#[test]
fn test_fdm_prices_an_event_at_the_smallest_time() -> TestResult {
    // Events at 5e-324 and 100 times that: the second interval, a few ulps
    // long, cuts into steps that round to no length; they are skipped, not
    // priced as an empty forward period.
    let snapshot = market(Date::new(2024, 3, 1)?, 0.25)?;
    let product = coupon([f64::from_bits(1), f64::from_bits(100)], 7.0, 0.0)?;
    let value = fdm_price(&product, &snapshot, &fdm::FdmGrid::new(fdm::DEFAULT_GRID)?)?;
    // 7 paid at once, discounted over 5e-324 years: 7 to the last bit.
    assert_eq!(value.to_bits(), 7.0_f64.to_bits(), "{value}");
    Ok(())
}

/// A linear payoff: `S − strike` at expiry (a forward contract), or the
/// share itself delivered at an earlier event (`deliver`, with nothing at
/// expiry).
struct Linear {
    events: [(DiscountTime, VarianceTime); 2],
    strike: f64,
    deliver: bool,
}

impl GridProduct for Linear {
    fn check_market(&self, _market: &Snapshot) -> Result<(), Error> {
        Ok(())
    }

    fn events(&self) -> &[(DiscountTime, VarianceTime)] {
        &self.events
    }

    fn terminal(&self, spot: f64) -> f64 {
        if self.deliver {
            0.0
        } else {
            spot - self.strike
        }
    }

    fn at_event(&self, _event: usize, spot: f64, continuation: f64) -> f64 {
        if self.deliver {
            continuation + spot
        } else {
            continuation
        }
    }
}

#[test]
fn test_fdm_prices_linear_payoffs_on_the_narrowest_grid() -> TestResult {
    // Closed forms on the flat curves: a forward contract is worth
    // S·e^(−qT) − K·e^(−rT), the share delivered at t is worth S·e^(−q·t).
    // One standard deviation wide, so the zero-gamma boundaries, exact for
    // a linear payoff, are where the value is, and the event sees each
    // node's spot at its time. Left: σ²·T·h²/24 of the share's value with
    // h = 0.25/200, 4e-9; the strike is far below the forward so the two
    // legs do not cancel.
    let snapshot = market(Date::new(2024, 3, 1)?, 0.25)?;
    let narrowest = fdm::FdmGrid::new(fdm::GridParameters {
        width: fdm::MIN_GRID_WIDTH,
        ..fdm::DEFAULT_GRID
    })?;
    let at = |t| Ok::<_, Error>((DiscountTime::new(t)?, VarianceTime::new(t)?));
    let events = [at(0.4)?, at(1.0)?];
    let forward_contract = Linear {
        events,
        strike: 50.0,
        deliver: false,
    };
    let exact = SPOT * elementary::exp(-DIVIDEND) - 50.0 * elementary::exp(-RATE);
    let error = relative(fdm_price(&forward_contract, &snapshot, &narrowest)?, exact);
    assert!(error < 1e-7, "forward contract: {error:e}");
    let delivery = Linear {
        events,
        strike: 0.0,
        deliver: true,
    };
    let exact = SPOT * elementary::exp(-DIVIDEND * 0.4);
    let error = relative(fdm_price(&delivery, &snapshot, &narrowest)?, exact);
    assert!(error < 1e-7, "delivery: {error:e}");
    Ok(())
}
