//! The finite-difference engine: Crank–Nicolson on a uniform grid in the
//! log spot over its forward, for one underlying under [`Gbm`], with
//! Rannacher steps at expiry and at each earlier event
//! (`docs/design/architecture.md#finite-differences`).

mod grid;

pub use grid::{
    DEFAULT_GRID, FdmGrid, GridParameters, MAX_GRID_WIDTH, MAX_SPACE_STEPS, MAX_TIME_STEPS,
    MIN_GRID_WIDTH, MIN_SPACE_STEPS, Workspace,
};

use super::GridProduct;
use crate::analytic::bsm::MAX_TIME;
use crate::error::{self, Error, Input};
use crate::math::{self, elementary, tridiagonal};
use crate::model::Gbm;
use crate::time::{DiscountTime, VarianceTime};

/// Smallest standard deviation the grid width is scaled by, so a product
/// with no variance left still gets a grid of finite width. With no
/// variance a continuous payoff's price is exact on any width (forward
/// coordinates), and a digital's unless the forward is within half a grid
/// step of the strike, where the jump is averaged over the cell; the floor
/// stays below the spread of short low-volatility options
/// (`docs/design/architecture.md#finite-differences`).
pub const MIN_GRID_STD_DEV: f64 = 1e-4;

/// Largest step of the grid in `ln S`: neighbouring spots at most `e`
/// apart. Beyond it the central differences resolve nothing and the result
/// is meaningless, not merely inaccurate
/// (`docs/design/architecture.md#finite-differences`).
pub const MAX_LOG_STEP: f64 = 1.0;

/// Largest `|r|·Δt` of a time step: the discounting over a step within
/// `e^(±1/2)`, where Crank–Nicolson's discount factor
/// `(1 − r·Δt/2)/(1 + r·Δt/2)` is within 1.1 % of `e^(−r·Δt)` and a
/// Rannacher half step's stays positive. Beyond it a strongly negative
/// rate turns the factor wild. It bounds each step, not the price: the
/// discounting error over all steps is in
/// `docs/design/architecture.md#finite-differences`.
pub const MAX_RATE_STEP: f64 = 0.5;

/// [`MAX_RATE_STEP`] with a margin for rounding: `r` and `Δt` of steps that
/// reach the limit exactly (30 % over 15 years in 9 steps) come out of the
/// curve and the step times a few roundings to either side of it, far less
/// than the margin. The check and the count a refusal names both use it, so
/// the count named is accepted.
const RATE_STEP_LIMIT: f64 = MAX_RATE_STEP * (1.0 + 1e-9);

/// Weight of the implicit side of a Crank–Nicolson step.
const CRANK_NICOLSON: f64 = 0.5;
/// Weight of the implicit side of a fully implicit (Rannacher) step.
const IMPLICIT: f64 = 1.0;
/// Fewest events of a product: its expiry.
const MIN_EVENTS: usize = 1;

/// The value of `product` under `model` by finite differences on `grid`.
///
/// The grid is uniform in `y = ln S − ln(F(t)/S(0))`, the log spot
/// over its forward, so its nodes move with the forward and the carry
/// `r − q` drops out of the equation: a step with no variance only
/// discounts. It is centred on the spot, `width` standard deviations of
/// the log spot at expiry wide on each side. Time runs in discount time
/// from expiry back to the valuation date. On each step the rate is the
/// discount curve's forward rate over it; the forward is taken from the
/// two curves' discount factors at each event; the variance rate is
/// `σ²·ΔT_v/ΔT_d` over the interval between two events, so the total
/// variance at every event is exact and a trading-day clock is averaged
/// between events. At the two outer nodes the value is
/// linear in the spot (zero gamma).
///
/// # Errors
///
/// - the product's own error from [`GridProduct::check_market`];
/// - [`Error::CountTooSmall`] for [`Input::Events`] if it has none;
/// - [`Error::InvalidElement`] for [`Input::EventTime`] if its discount
///   times are not strictly increasing or exceed
///   [`crate::analytic::bsm::MAX_TIME`], or for [`Input::VarianceTime`] if
///   its variance times decrease or an event at discount time zero has
///   variance;
/// - [`Error::LengthMismatch`] if `workspace` was made for another grid;
/// - [`Error::OutOfRange`] for [`Input::DiscountTime`] if the expiry is
///   past the last node of either curve;
/// - [`Error::CountTooSmall`] for [`Input::SpaceSteps`] if the grid's
///   step in `ln S` exceeds [`MAX_LOG_STEP`], with the fewest space steps
///   that would not;
/// - [`Error::CountTooSmall`] for [`Input::TimeSteps`] if a time step has
///   `|r|·Δt` above [`MAX_RATE_STEP`] (by more than rounding, 1e-9 of
///   it), with the fewest time steps that cut that step's interval between
///   events finely enough for its rate: another interval, or a finer step
///   on a steeper part of the discount curve, can need more;
/// - [`Error::Overflow`] or [`Error::Underflow`] if the grid's highest or
///   lowest spot leaves the normal `f64` range, and [`Error::Overflow`] if
///   the values overflow while stepping (a variance or drift far beyond
///   any market's);
/// - [`Error::NotFinite`] for [`Input::Payoff`] if the product returns a
///   value that is not finite.
///
/// # Accuracy
///
/// Second order in the space and time steps for a product whose event rules
/// are continuous in the spot: the error falls fourfold when both counts
/// double. An event rule that jumps (a knock-out) is sampled at the nodes
/// and is first order in the space step: halve the step and compare. The
/// size of the error at [`DEFAULT_GRID`] is measured in
/// `docs/design/architecture.md#finite-differences`. For a payoff that
/// grows like the spot (a call) at a total variance `σ²·T_v` of 10 or more,
/// the relative error approaches `x = σ²·T_v·h²/24`, with `h` the grid's
/// step in `ln S` (the half-width over `space_steps`), while `x` is well
/// below 1; past that the call loses its value on the grid (about
/// `1 − e^(−x)` of it), and no error is reported. A long or very volatile
/// call therefore needs more space steps; at lower variance other terms of
/// the same order dominate and the formula understates the error. Where
/// `σ·√T_v` is far below [`MIN_GRID_STD_DEV`] the grid keeps that floor's
/// width, so a time value much narrower than a grid step is resolved only
/// to the grid's absolute accuracy: no error is reported, and relative to
/// that time value the error can be large (Unverified: an audit probe at
/// `T = 1e-20`, `σ = 0.25`, at the money, priced `1.04e-14` against about
/// `1e-9`, below `1e-6` of the spot, 2026-12-23). Calendar dates give
/// expiries of a day or more, where `σ·√T_v` is above the floor at any
/// volatility of 0.2 % or more.
///
/// # Complexity
///
/// `O(space_steps · (time_steps + events))`: each event interval takes at
/// least one step. Allocates nothing.
pub fn price<P: GridProduct + ?Sized>(
    product: &P,
    model: &Gbm<'_>,
    grid: &FdmGrid,
    workspace: &mut Workspace,
) -> Result<f64, Error> {
    let market = model.market();
    product.check_market(market)?;
    let events = product.events();
    let (expiry, expiry_variance) = check_events(events)?;
    workspace.check(grid)?;
    let spot = market.spot();
    let parameters = grid.parameters();
    let middle = parameters.space_steps;

    let std_dev = market.volatility() * expiry_variance.years().sqrt();
    let half_width = parameters.width * std_dev.max(MIN_GRID_STD_DEV);
    let step = half_width / math::count_as_f64(middle);
    if step > MAX_LOG_STEP {
        return Err(Error::CountTooSmall {
            input: Input::SpaceSteps,
            value: middle,
            min: fewest(half_width, MAX_LOG_STEP),
        });
    }
    // The spots of the nodes at time 0; at time t each is scaled by
    // F(t)/S(0) (forward_factor).
    for (j, spot_j) in workspace.spots.iter_mut().enumerate() {
        let offset = math::count_as_f64(j) - math::count_as_f64(middle);
        *spot_j = if j == middle {
            spot
        } else {
            spot * elementary::exp(offset * step)
        };
    }
    check_spot_range(&workspace.spots, 1.0)?;
    let factor = forward_factor(model, expiry, &workspace.spots)?;
    for (spot_j, value) in workspace.spots.iter().zip(workspace.values.iter_mut()) {
        *value = finite_payoff(product.terminal_over_cell(spot_j * factor, 0.5 * step))?;
    }

    let total_steps = math::count_as_f64(parameters.time_steps);
    for (i, &(end, end_variance)) in events.iter().enumerate().rev() {
        if i + 1 < events.len() {
            let factor = forward_factor(model, end, &workspace.spots)?;
            for (spot_j, value) in workspace.spots.iter().zip(workspace.values.iter_mut()) {
                *value = finite_payoff(product.at_event(i, spot_j * factor, *value))?;
            }
        }
        let (start, start_variance) = match i.checked_sub(1).and_then(|k| events.get(k)) {
            Some(&(time, variance)) => (time.years(), variance.years()),
            None => (0.0, 0.0),
        };
        let length = end.years() - start;
        if length <= 0.0 {
            continue;
        }
        let variance_rate =
            market.volatility() * market.volatility() * (end_variance.years() - start_variance)
                / length;
        let steps = interval_steps(total_steps, length, expiry.years());
        // Exact at the interval's start (`k = 0`); at its end the sum can
        // round an ulp past the event, and so past a curve's last node.
        let time = |k: usize| {
            (start + length * math::count_as_f64(k) / math::count_as_f64(steps)).min(end.years())
        };
        for n in (0..steps).rev() {
            let (t0, t1) = (time(n), time(n + 1));
            let dt = t1 - t0;
            // An interval a few ulps long, near zero, cuts into steps that
            // round to no length: they change no value, and a curve has no
            // forward rate over them.
            if dt <= 0.0 {
                continue;
            }
            // Over the whole step even for its two Rannacher halves, so a
            // step a few ulps long never asks a curve for an empty range.
            let rate = model.rate_between(DiscountTime::trusted(t0), DiscountTime::trusted(t1))?;
            if fewest(rate.abs() * dt, RATE_STEP_LIMIT) > 1 {
                let needed = fewest(rate.abs() * length, RATE_STEP_LIMIT);
                return Err(Error::CountTooSmall {
                    input: Input::TimeSteps,
                    value: parameters.time_steps,
                    min: fewest_total(needed, length, expiry.years()),
                });
            }
            // After every event, not only expiry: a rule leaves a kink or a
            // jump in the values as the payoff does.
            if steps - 1 - n < parameters.rannacher_steps {
                for _ in 0..2 {
                    theta_step(workspace, step, variance_rate, rate, 0.5 * dt, IMPLICIT);
                }
            } else {
                theta_step(workspace, step, variance_rate, rate, dt, CRANK_NICOLSON);
            }
        }
    }
    // One value that overflowed in a step reaches every node through the
    // tridiagonal solve, so checking the result catches it.
    let value = workspace.values.get(middle).copied().unwrap_or(f64::NAN);
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::Overflow {
            quantity: "V(S, t), the value on the grid",
        })
    }
}

/// Checks a product's events: at least one, discount times strictly
/// increasing from 0, variance times non-decreasing and zero at a discount
/// time of zero (no interval carries variance accrued in no discount time).
/// Returns the last event, the expiry.
fn check_events(
    events: &[(DiscountTime, VarianceTime)],
) -> Result<(DiscountTime, VarianceTime), Error> {
    let (mut earliest, mut least_variance) = (0.0_f64, 0.0_f64);
    for (index, &(time, variance)) in events.iter().enumerate() {
        let time =
            error::element_within(Input::EventTime, index, time.years(), earliest, MAX_TIME)?;
        let most_variance = if time > 0.0 { MAX_TIME } else { 0.0 };
        least_variance = error::element_within(
            Input::VarianceTime,
            index,
            variance.years(),
            least_variance,
            most_variance,
        )?;
        earliest = time.next_up();
    }
    events.last().copied().ok_or(Error::CountTooSmall {
        input: Input::Events,
        value: 0,
        min: MIN_EVENTS,
    })
}

/// The fewest steps that cut `quantity` into parts of at most `limit`: the
/// space steps of a half-width within [`MAX_LOG_STEP`], or the time steps
/// of `|r|·T` within [`RATE_STEP_LIMIT`].
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the quotient is non-negative; a value past usize::MAX saturates, and is \
              far above the step bounds either way"
)]
fn fewest(quantity: f64, limit: f64) -> usize {
    (quantity / limit).ceil() as usize
}

/// The fewest time steps in all that give an interval of `length` out of
/// `expiry` at least `steps` of them: the inverse of [`interval_steps`].
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the product is non-negative; a value past usize::MAX saturates, and is \
              far above the step bounds either way"
)]
fn fewest_total(steps: usize, length: f64, expiry: f64) -> usize {
    let others = math::count_as_f64(steps.saturating_sub(1));
    let estimate = (others * expiry / length).floor() as usize;
    // In exact arithmetic the next integer; this quotient and the share in
    // `interval_steps` each round, which moves it by at most one.
    let last = estimate.saturating_add(2);
    (estimate..last)
        .find(|&total| interval_steps(math::count_as_f64(total), length, expiry) >= steps)
        .unwrap_or(last)
}

/// `F(t)/S(0)`, the factor from the nodes' spots at time 0 to their spots
/// at `time`, checked to keep them in range.
fn forward_factor(model: &Gbm<'_>, time: DiscountTime, spots: &[f64]) -> Result<f64, Error> {
    let factor = elementary::exp(model.log_forward_ratio(time)?);
    check_spot_range(spots, factor)?;
    Ok(factor)
}

/// Whether the grid's outer spots scaled by `factor` are normal finite
/// numbers, checked before any payoff sees one.
fn check_spot_range(spots: &[f64], factor: f64) -> Result<(), Error> {
    let at = |k: Option<&f64>| k.copied().unwrap_or(f64::NAN) * factor;
    if !at(spots.last()).is_finite() {
        return Err(Error::Overflow {
            quantity: "spot·e^(grid half-width)·F(t)/S(0), the grid's highest spot",
        });
    }
    if !at(spots.first()).is_normal() {
        return Err(Error::Underflow {
            quantity: "spot·e^(−grid half-width)·F(t)/S(0), the grid's lowest spot",
        });
    }
    Ok(())
}

/// A value a product returned, if finite.
fn finite_payoff(value: f64) -> Result<f64, Error> {
    error::finite(Input::Payoff, value)
}

/// Time steps of an interval of `length` out of `expiry`: its share of
/// `total`, rounded up, at least one.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the share is in [0, total] and total is at most MAX_TIME_STEPS, so the \
              ceiling is a small non-negative integer"
)]
fn interval_steps(total: f64, length: f64, expiry: f64) -> usize {
    ((total * length / expiry).ceil() as usize).max(1)
}

/// One θ-step back in time of `dt` on the interior nodes, then the two
/// outer nodes from the zero-gamma condition: `θ = ½` is Crank–Nicolson,
/// `θ = 1` fully implicit.
fn theta_step(
    workspace: &mut Workspace,
    step: f64,
    variance_rate: f64,
    rate: f64,
    dt: f64,
    theta: f64,
) {
    let Workspace {
        spots,
        values,
        rhs,
        lower,
        diagonal,
        upper,
        scratch,
    } = workspace;
    // dV/dτ = ½v·V_yy − ½v·V_y − r·V in y = ln S − ln(F(t)/S(0)), central
    // differences: the carry r − q is in the coordinate, not the equation,
    // so a step with no variance only discounts, and the drift −½v never
    // outweighs the diffusion on a step h ≤ 2 (MAX_LOG_STEP is 1).
    let drift = -0.5 * variance_rate;
    let diffusion = variance_rate / (step * step);
    let below = 0.5 * diffusion - 0.5 * drift / step;
    let above = 0.5 * diffusion + 0.5 * drift / step;
    let centre = -diffusion - rate;
    // Zero gamma: V_0 and V_last are linear in S through their two
    // interior neighbours.
    let (bottom, top) = (
        boundary(spots, 0, 1, 2),
        boundary(spots, spots.len() - 1, spots.len() - 2, spots.len() - 3),
    );

    let explicit = (1.0 - theta) * dt;
    for (j, value) in rhs.iter_mut().enumerate() {
        let (left, here, right) = (
            values.get(j).copied().unwrap_or(0.0),
            values.get(j + 1).copied().unwrap_or(0.0),
            values.get(j + 2).copied().unwrap_or(0.0),
        );
        *value = here + explicit * (below * left + centre * here + above * right);
    }
    let implicit = theta * dt;
    lower.fill(-implicit * below);
    upper.fill(-implicit * above);
    diagonal.fill(1.0 - implicit * centre);
    let last = diagonal.len() - 1;
    if let Some(first) = diagonal.first_mut() {
        *first -= implicit * below * bottom.0;
    }
    if let Some(first) = upper.first_mut() {
        *first -= implicit * below * bottom.1;
    }
    if let Some(end) = diagonal.get_mut(last) {
        *end -= implicit * above * top.0;
    }
    if let Some(end) = lower.last_mut() {
        *end -= implicit * above * top.1;
    }
    tridiagonal::solve(lower, diagonal, upper, rhs, scratch);

    for (value, &solved) in values.iter_mut().skip(1).zip(rhs.iter()) {
        *value = solved;
    }
    let n = values.len();
    let at = |values: &[f64], k: usize| values.get(k).copied().unwrap_or(0.0);
    let new_bottom = bottom.0 * at(values, 1) + bottom.1 * at(values, 2);
    let new_top = top.0 * at(values, n - 2) + top.1 * at(values, n - 3);
    if let Some(first) = values.first_mut() {
        *first = new_bottom;
    }
    if let Some(end) = values.last_mut() {
        *end = new_top;
    }
}

/// The weights `(α, β)` with `V_edge = α·V_near + β·V_far` for a value
/// linear in the spot through the nodes `near` and `far`.
fn boundary(spots: &[f64], edge: usize, near: usize, far: usize) -> (f64, f64) {
    let at = |k: usize| spots.get(k).copied().unwrap_or(0.0);
    let k = (at(edge) - at(near)) / (at(far) - at(near));
    (1.0 - k, k)
}
