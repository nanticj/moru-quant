//! `market::DiscountCurve` against the reference script's closed forms,
//! node values, the flat first interval, and its errors.

#![cfg(feature = "pricing")]

mod common;

use std::error::Error as StdError;

use common::vectors;
use moru_quant::analytic::bsm::{MAX_RATE, MAX_TIME};
use moru_quant::analytic::forward;
use moru_quant::market::{CurveInterpolation, DiscountCurve, MIN_NODE_TIME};
use moru_quant::math::elementary;
use moru_quant::time::DiscountTime;
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

const POINTS: &str = include_str!("vectors/discount_curve.txt");
const FORWARDS: &str = include_str!("vectors/forward_rate.txt");

const BOTH: [CurveInterpolation; 2] = [
    CurveInterpolation::LinearZeroRate,
    CurveInterpolation::LogLinearDiscount,
];

/// Made-up nodes: times and discount factors. The last has `|ln P| ≈ 92`,
/// where `e^(ln P)` is no longer `P` to the bit, so a node answered through
/// the interpolation instead of its own factor shows.
const TIMES: [f64; 6] = [0.25, 1.0, 2.0, 5.0, 10.0, 100.0];
const FACTORS: [f64; 6] = [0.9925, 0.9701, 0.9418, 0.8607, 0.7408, 1e-40];

/// The interpolation a vector line names.
fn interpolation(name: &str) -> Result<CurveInterpolation, Box<dyn StdError>> {
    match name {
        "linear_zero_rate" => Ok(CurveInterpolation::LinearZeroRate),
        "log_linear_discount" => Ok(CurveInterpolation::LogLinearDiscount),
        _ => Err(format!("unknown interpolation `{name}`").into()),
    }
}

/// A comma-separated list of numbers.
fn numbers(field: &str) -> Result<Vec<f64>, Box<dyn StdError>> {
    Ok(field.split(',').map(str::parse).collect::<Result<_, _>>()?)
}

/// The curve's queries at plain `f64` times, as the vectors write them.
fn df(curve: &DiscountCurve, t: f64) -> Result<f64, Error> {
    curve.discount_factor(DiscountTime::new(t)?)
}

fn zr(curve: &DiscountCurve, t: f64) -> Result<f64, Error> {
    curve.zero_rate(DiscountTime::new(t)?)
}

fn fwd(curve: &DiscountCurve, start: f64, end: f64) -> Result<f64, Error> {
    curve.forward_rate(DiscountTime::new(start)?, DiscountTime::new(end)?)
}

fn last_time(curve: &DiscountCurve) -> f64 {
    curve.last_time().years()
}

/// A vector line's curve, its nodes, and the remaining numbers.
struct Case {
    curve: DiscountCurve,
    times: Vec<f64>,
    factors: Vec<f64>,
    rest: Vec<f64>,
}

fn parse(line: &str) -> Result<Case, Box<dyn StdError>> {
    let fields: Vec<&str> = line.split(' ').collect();
    let [kind, times, factors, rest @ ..] = &fields[..] else {
        return Err(format!("{line}: too few fields").into());
    };
    let (times, factors) = (numbers(times)?, numbers(factors)?);
    let curve = DiscountCurve::new(&times, &factors, interpolation(kind)?)?;
    let rest = rest.iter().map(|f| f.parse()).collect::<Result<_, _>>()?;
    Ok(Case {
        curve,
        times,
        factors,
        rest,
    })
}

/// `DiscountCurve`'s documented bound on the relative error of a discount
/// factor at `t`, `(4 + 4M)·ε`, with `M` the largest `|r_i·t|` and
/// `|ln P_i|` of the nodes bracketing `t` (the first alone before it, the
/// node itself at one).
fn factor_bound(times: &[f64], factors: &[f64], t: f64) -> f64 {
    let next = times.partition_point(|&node| node < t);
    let near: Vec<usize> = match times.get(next) {
        Some(&node) if node <= t || next == 0 => vec![next],
        _ => vec![next - 1, next],
    };
    let m = near
        .iter()
        .map(|&i| {
            let log = elementary::ln(factors[i]).abs();
            log.max(log / times[i] * t)
        })
        .fold(0.0, f64::max);
    (4.0 + 4.0 * m) * f64::EPSILON
}

#[test]
fn test_discount_curve_matches_reference_script() -> TestResult {
    let factor_tolerance = vectors::tolerance(POINTS, "relative", "discount_factor")?;
    let rate_tolerance = vectors::tolerance(POINTS, "absolute", "zero_rate")?;
    let mut checked = 0;
    for line in POINTS.lines().filter(|l| !l.starts_with('#')) {
        let Case {
            curve,
            times,
            factors,
            rest,
        } = parse(line)?;
        let [t, factor, rate] = rest[..] else {
            return Err(format!("{line}: three numbers expected").into());
        };
        // Each query against its own documented bound, then the file's.
        let bound = factor_bound(&times, &factors, t);
        let error = (df(&curve, t)? / factor - 1.0).abs();
        assert!(
            error <= bound && error <= factor_tolerance,
            "{line}: factor error {error:e}"
        );
        let error = (zr(&curve, t)? - rate).abs();
        if t > 0.0 {
            let rate_bound = bound / t;
            assert!(
                error <= rate_bound && error <= rate_tolerance,
                "{line}: rate error {error:e}"
            );
        } else {
            // At 0 the rate is the first node's, held to the file's bound.
            assert!(error <= rate_tolerance, "{line}: rate error {error:e}");
        }
        checked += 1;
    }
    assert!(checked > 100, "{checked} cases");
    Ok(())
}

#[test]
fn test_forward_rate_matches_reference_script() -> TestResult {
    let tolerance = vectors::tolerance(FORWARDS, "absolute", "forward_rate")?;
    let mut checked = 0;
    for line in FORWARDS.lines().filter(|l| !l.starts_with('#')) {
        let Case {
            curve,
            times,
            factors,
            rest,
        } = parse(line)?;
        let [start, end, expected] = rest[..] else {
            return Err(format!("{line}: three numbers expected").into());
        };
        // Against its own documented bound, then the file's.
        let worst = factor_bound(&times, &factors, start).max(factor_bound(&times, &factors, end));
        let bound = 2.0 * worst / (end - start);
        let error = (fwd(&curve, start, end)? - expected).abs();
        assert!(
            error <= bound && error <= tolerance,
            "{line}: error {error:e}"
        );
        checked += 1;
    }
    assert!(checked > 100, "{checked} cases");
    Ok(())
}

#[test]
fn test_discount_curve_returns_node_values_exactly() -> TestResult {
    let rates: Vec<f64> = {
        let curve = DiscountCurve::new(&TIMES, &FACTORS, CurveInterpolation::LinearZeroRate)?;
        TIMES
            .iter()
            .map(|&t| zr(&curve, t))
            .collect::<Result<_, _>>()?
    };
    for interpolation in BOTH {
        let curve = DiscountCurve::new(&TIMES, &FACTORS, interpolation)?;
        // The steepest forward rate over any interval; for these nodes
        // twice it bounds the slope of `ln P` next to every node, under
        // both interpolations.
        let mut steepest = fwd(&curve, 0.0, TIMES[0])?.abs();
        for pair in TIMES.windows(2) {
            steepest = steepest.max(fwd(&curve, pair[0], pair[1])?.abs());
        }
        for ((&t, &factor), &rate) in TIMES.iter().zip(&FACTORS).zip(&rates) {
            // At a node both interpolations, and the intervals on either
            // side, give the node's own values.
            assert_eq!(
                df(&curve, t)?.to_bits(),
                factor.to_bits(),
                "{interpolation:?} at {t}"
            );
            assert_eq!(
                zr(&curve, t)?.to_bits(),
                rate.to_bits(),
                "{interpolation:?} at {t}"
            );
            // Next to it, the interpolation is continuous: it moves by the
            // slope over one ulp of time, within `(4 + 2|r·t|)·ε`, inside the
            // documented `(4 + 4M)·ε`.
            let bound = (4.0 + 2.0 * (rate * t).abs()) * f64::EPSILON;
            for near in [t.next_down(), t.next_up()]
                .into_iter()
                .filter(|&x| x <= last_time(&curve))
            {
                let bound = bound + 2.0 * steepest * (near - t).abs();
                let error = (df(&curve, near)? / factor - 1.0).abs();
                assert!(error <= bound, "{interpolation:?} next to {t}: {error:e}");
            }
        }
    }
    Ok(())
}

#[test]
fn test_discount_curve_is_flat_before_the_first_node() -> TestResult {
    for interpolation in BOTH {
        let curve = DiscountCurve::new(&TIMES, &FACTORS, interpolation)?;
        let first = zr(&curve, TIMES[0])?;
        assert_eq!(df(&curve, 0.0)?.to_bits(), 1.0_f64.to_bits());
        // zero_rate(0) is the limit, the flat rate up to the first node.
        for t in [0.0, 1e-300, TIMES[0] / 3.0, TIMES[0].next_down()] {
            assert_eq!(
                zr(&curve, t)?.to_bits(),
                first.to_bits(),
                "{interpolation:?} at {t}"
            );
        }
        let error = (fwd(&curve, 0.0, TIMES[0])? - first).abs();
        assert!(error < 1e-14, "{interpolation:?}: forward {error:e}");
    }
    Ok(())
}

#[test]
fn test_single_node_curve_is_flat_up_to_its_node() -> TestResult {
    for interpolation in BOTH {
        let curve = DiscountCurve::new(&[2.0], &[0.95], interpolation)?;
        let rate = zr(&curve, 2.0)?;
        for t in [0.0, 0.5, 1.999] {
            assert_eq!(
                zr(&curve, t)?.to_bits(),
                rate.to_bits(),
                "{interpolation:?} at {t}"
            );
        }
        assert_eq!(df(&curve, 2.0)?.to_bits(), 0.95_f64.to_bits());
        assert!(matches!(
            df(&curve, 2.0_f64.next_up()),
            Err(Error::OutOfRange { .. })
        ));
    }
    Ok(())
}

/// Asserts that `result` is an `OutOfRange` error on `Input::DiscountTime`
/// with these bounds.
fn assert_time_out_of_range(result: Result<f64, Error>, min: f64, max: f64, what: &str) {
    assert!(
        matches!(
            result,
            Err(Error::OutOfRange { input: Input::DiscountTime, min: low, max: high, .. })
                if low.to_bits() == min.to_bits() && high.to_bits() == max.to_bits()
        ),
        "{what}: {result:?}"
    );
}

#[test]
fn test_discount_curve_refuses_times_off_the_curve() -> TestResult {
    // Without the deep node at `MAX_TIME`, so that the times past the last
    // node are discount times the curve itself must refuse.
    let curve = DiscountCurve::new(
        &TIMES[..5],
        &FACTORS[..5],
        CurveInterpolation::LogLinearDiscount,
    )?;
    let last = last_time(&curve);
    assert!(last < MAX_TIME);
    // Past the last node; a negative or non-finite time is not a
    // `DiscountTime` (`tests/time_clock.rs`).
    let t = last.next_up();
    assert_time_out_of_range(df(&curve, t), 0.0, last, "factor");
    assert_time_out_of_range(zr(&curve, t), 0.0, last, "rate");
    assert_time_out_of_range(fwd(&curve, t, last), 0.0, last.next_down(), "forward start");
    // A start at the last node leaves no period, so the start is refused
    // with a range that is not empty.
    assert_time_out_of_range(fwd(&curve, last, last), 0.0, last.next_down(), "last start");
    // A forward rate needs `start < end`.
    for (start, end) in [(1.0, 1.0), (2.0, 1.0), (0.0, 0.0)] {
        assert_time_out_of_range(fwd(&curve, start, end), start.next_up(), last, "forward");
    }
    assert_time_out_of_range(
        fwd(&curve, 1.0, last.next_up()),
        1.0_f64.next_up(),
        last,
        "end",
    );
    Ok(())
}

/// Asserts that `result` is an `InvalidElement` error on `input` at `index`.
fn assert_invalid(result: Result<DiscountCurve, Error>, input: Input, index: usize, what: &str) {
    assert!(
        matches!(result, Err(Error::InvalidElement { input: i, index: j, .. }) if i == input && j == index),
        "{what}: {result:?}"
    );
}

#[test]
fn test_discount_curve_refuses_invalid_nodes() {
    let new = |times: &[f64], factors: &[f64]| {
        DiscountCurve::new(times, factors, CurveInterpolation::LinearZeroRate)
    };
    assert!(matches!(
        new(&[1.0, 2.0], &[0.99]),
        Err(Error::LengthMismatch {
            expected: 2,
            actual: 1,
            ..
        })
    ));
    assert!(matches!(
        new(&[], &[]),
        Err(Error::CountTooSmall {
            input: Input::CurveNodes,
            value: 0,
            min: 1,
            ..
        })
    ));
    for (times, index) in [
        ([0.0, 1.0], 0),
        ([-1.0, 1.0], 0),
        ([1.0, 1.0], 1),
        ([2.0, 1.0], 1),
        ([1.0, f64::NAN], 1),
        ([1.0, MAX_TIME.next_up()], 1),
        // A node time near the smallest f64 would let the exact rate
        // escape MAX_RATE without bound (a factor of 1 + ε at 1e-300).
        ([1e-300, 1.0], 0),
        ([MIN_NODE_TIME.next_down(), 1.0], 0),
    ] {
        assert_invalid(
            new(&times, &[0.99, 0.98]),
            Input::NodeTime,
            index,
            &format!("{times:?}"),
        );
    }
    assert!(new(&[MIN_NODE_TIME, 1.0], &[1.0, 0.98]).is_ok());
    // Times are checked before any factor.
    assert_invalid(new(&[1.0, 1.0], &[-1.0, 0.98]), Input::NodeTime, 1, "order");
    for (factor, what) in [
        (0.0, "zero"),
        (-0.5, "negative"),
        (f64::NAN, "NaN"),
        (f64::INFINITY, "infinite"),
    ] {
        assert_invalid(
            new(&[1.0, 2.0], &[0.99, factor]),
            Input::DiscountFactor,
            1,
            what,
        );
    }
}

#[test]
fn test_discount_curve_accepts_factors_at_the_rate_bound() -> TestResult {
    for time in [0.01, 1.0, 37.5, MAX_TIME] {
        for carry in [-MAX_RATE, MAX_RATE] {
            // A factor computed at exactly zero rate `±MAX_RATE`.
            let factor = forward::price(forward::Parameters {
                spot: 1.0,
                cost_of_carry: carry,
                time,
            })?;
            let curve = DiscountCurve::new(&[time], &[factor], CurveInterpolation::LinearZeroRate)?;
            let rate = zr(&curve, time)?;
            assert!(rate.abs() <= MAX_RATE, "{time} {carry}: rate {rate}");
            assert!(
                (rate + carry).abs() < 1e-13 / time,
                "{time} {carry}: rate {rate}"
            );
            // Well past the widened bound, refused.
            let beyond = factor
                * if carry < 0.0 {
                    1.0 - 1e-12
                } else {
                    1.0 + 1e-12
                };
            assert_invalid(
                DiscountCurve::new(&[time], &[beyond], CurveInterpolation::LinearZeroRate),
                Input::DiscountFactor,
                0,
                &format!("{time} {carry}"),
            );
        }
    }
    Ok(())
}
