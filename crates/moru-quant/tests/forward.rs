//! `analytic::forward`: forward prices and implied cost of carry against
//! the reference script, round trips over the domain, and errors.

mod common;

use std::error::Error as StdError;

use common::vectors;
use moru_quant::analytic::bsm::{MAX_PRICE, MAX_RATE, MAX_TIME, MIN_PRICE};
use moru_quant::analytic::forward::{self, Parameters, Quote};
use moru_quant::math::elementary;
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

const PRICES: &str = include_str!("vectors/forward_price.txt");
const CARRIES: &str = include_str!("vectors/implied_cost_of_carry.txt");

/// The cases of a vector file, as numbers.
fn cases(text: &str) -> Result<Vec<Vec<f64>>, Box<dyn StdError>> {
    let mut rows = Vec::new();
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let row: Result<Vec<f64>, _> = line.split(' ').map(str::parse).collect();
        rows.push(row?);
    }
    Ok(rows)
}

/// `forward::price`'s documented relative error bound, `(2 + |b·T|)·ε`.
fn price_bound(cost_of_carry: f64, time: f64) -> f64 {
    (2.0 + (cost_of_carry * time).abs()) * f64::EPSILON
}

/// `forward::implied_cost_of_carry`'s documented absolute error bound,
/// `(6 + 2|b·T|)·ε/T`.
fn carry_bound(cost_of_carry: f64, time: f64) -> f64 {
    (6.0 + 2.0 * (cost_of_carry * time).abs()) * f64::EPSILON / time
}

#[test]
fn test_forward_price_matches_reference_script() -> TestResult {
    let tolerance = vectors::tolerance(PRICES, "relative", "forward")?;
    let rows = cases(PRICES)?;
    for row in &rows {
        let [spot, cost_of_carry, time, expected] = row[..] else {
            return Err(format!("{row:?}: four columns expected").into());
        };
        let actual = forward::price(Parameters {
            spot,
            cost_of_carry,
            time,
        })?;
        let error = (actual / expected - 1.0).abs();
        assert!(
            error <= tolerance && error <= price_bound(cost_of_carry, time),
            "{row:?}: {actual}, relative error {error:e}"
        );
    }
    assert_eq!(rows.len(), 22);
    Ok(())
}

#[test]
fn test_implied_cost_of_carry_matches_reference_script() -> TestResult {
    let tolerance = vectors::tolerance(CARRIES, "absolute", "cost_of_carry")?;
    let rows = cases(CARRIES)?;
    for row in &rows {
        let [spot, forward, time, expected] = row[..] else {
            return Err(format!("{row:?}: four columns expected").into());
        };
        let actual = forward::implied_cost_of_carry(Quote {
            spot,
            forward,
            time,
        })?;
        let error = (actual - expected).abs();
        assert!(
            error <= tolerance && error <= carry_bound(expected, time),
            "{row:?}: {actual}, error {error:e}"
        );
    }
    assert_eq!(rows.len(), 21);
    Ok(())
}

#[test]
fn test_forward_round_trips_over_the_domain() -> TestResult {
    // A grid over spot, carry and time, the domain's edges included: the
    // carry a forward implies gives the forward back within the
    // documented `(4 + 2|b·T|)·ε`, and stays inside the domain, so a
    // forward from `price` at `b = ±MAX_RATE` is accepted.
    let mut checked = 0;
    for spot in [MIN_PRICE, 1e-3, 0.8, 100.0, 7.5e4, MAX_PRICE] {
        for step in 0..=80_u32 {
            let cost_of_carry = -MAX_RATE + f64::from(step) * 0.025;
            for exponent in 0..=24_u32 {
                let time = (1e-6 * elementary::exp(f64::from(exponent) * 0.75)).min(MAX_TIME);
                for time in [time, MAX_TIME] {
                    let forward = forward::price(Parameters {
                        spot,
                        cost_of_carry,
                        time,
                    })?;
                    let implied = forward::implied_cost_of_carry(Quote {
                        spot,
                        forward,
                        time,
                    })?;
                    assert!(implied.abs() <= MAX_RATE, "{spot} {cost_of_carry} {time}");
                    let back = forward::price(Parameters {
                        spot,
                        cost_of_carry: implied,
                        time,
                    })?;
                    let error = (back / forward - 1.0).abs();
                    let bound = (4.0 + 2.0 * (implied * time).abs()) * f64::EPSILON;
                    assert!(
                        error <= bound,
                        "{spot} {cost_of_carry} {time}: {error:e} > {bound:e}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 6 * 81 * 25 * 2);
    Ok(())
}

#[test]
fn test_forward_price_at_zero_time_is_the_spot() -> TestResult {
    for cost_of_carry in [-MAX_RATE, 0.0, 0.37, MAX_RATE] {
        let forward = forward::price(Parameters {
            spot: 123.25,
            cost_of_carry,
            time: 0.0,
        })?;
        assert_eq!(forward.to_bits(), 123.25_f64.to_bits(), "{cost_of_carry}");
    }
    Ok(())
}

/// Which check an error comes from, and the input it names.
#[derive(Debug, PartialEq)]
enum Check {
    NotFinite(Input),
    NotPositive(Input),
    Negative(Input),
    OutOfRange(Input),
}

fn check(result: Result<f64, Error>) -> Option<Check> {
    match result {
        Err(Error::NotFinite { input, .. }) => Some(Check::NotFinite(input)),
        Err(Error::NotPositive { input, .. }) => Some(Check::NotPositive(input)),
        Err(Error::Negative { input, .. }) => Some(Check::Negative(input)),
        Err(Error::OutOfRange { input, .. }) => Some(Check::OutOfRange(input)),
        _ => None,
    }
}

#[test]
fn test_forward_price_rejects_inputs_outside_the_domain() {
    let valid = Parameters {
        spot: 100.0,
        cost_of_carry: 0.02,
        time: 1.0,
    };
    let at = |spot, cost_of_carry, time| Parameters {
        spot,
        cost_of_carry,
        time,
    };
    let (spot, carry, time) = (valid.spot, valid.cost_of_carry, valid.time);
    let cases = [
        (at(f64::NAN, carry, time), Check::NotFinite(Input::Spot)),
        (at(0.0, carry, time), Check::NotPositive(Input::Spot)),
        (
            at(MIN_PRICE.next_down(), carry, time),
            Check::OutOfRange(Input::Spot),
        ),
        (
            at(MAX_PRICE * 1.5, carry, time),
            Check::OutOfRange(Input::Spot),
        ),
        (
            at(spot, f64::INFINITY, time),
            Check::NotFinite(Input::CostOfCarry),
        ),
        (
            at(spot, (-MAX_RATE).next_down(), time),
            Check::OutOfRange(Input::CostOfCarry),
        ),
        (
            at(spot, MAX_RATE.next_up(), time),
            Check::OutOfRange(Input::CostOfCarry),
        ),
        (at(spot, carry, -1e-300), Check::Negative(Input::Time)),
        (
            at(spot, carry, MAX_TIME.next_up()),
            Check::OutOfRange(Input::Time),
        ),
        // Checked in declaration order: the first failure is returned.
        (at(-1.0, 9.0, -1.0), Check::NotPositive(Input::Spot)),
        (at(spot, 9.0, -1.0), Check::OutOfRange(Input::CostOfCarry)),
    ];
    for (parameters, expected) in cases {
        assert_eq!(
            check(forward::price(parameters)),
            Some(expected),
            "{parameters:?}"
        );
    }
}

#[test]
fn test_implied_cost_of_carry_rejects_invalid_quotes() {
    let quote = |spot, forward, time| Quote {
        spot,
        forward,
        time,
    };
    let cases = [
        (quote(0.0, 102.0, 1.0), Check::NotPositive(Input::Spot)),
        (
            quote(MIN_PRICE.next_down(), 102.0, 1.0),
            Check::OutOfRange(Input::Spot),
        ),
        (
            quote(100.0, f64::NAN, 1.0),
            Check::NotFinite(Input::ForwardPrice),
        ),
        (
            quote(100.0, 0.0, 1.0),
            Check::NotPositive(Input::ForwardPrice),
        ),
        (
            quote(100.0, -102.0, 1.0),
            Check::NotPositive(Input::ForwardPrice),
        ),
        // At `T = 0` every carry gives `F = S`, so none is implied.
        (quote(100.0, 102.0, 0.0), Check::NotPositive(Input::Time)),
        (
            quote(100.0, 102.0, MAX_TIME.next_up()),
            Check::OutOfRange(Input::Time),
        ),
        // Spot, forward and time in that order, then the forward's range.
        (
            quote(100.0, 0.0, -1.0),
            Check::NotPositive(Input::ForwardPrice),
        ),
        (quote(100.0, 1e300, -1.0), Check::NotPositive(Input::Time)),
        (
            quote(100.0, 1e300, 1.0),
            Check::OutOfRange(Input::ForwardPrice),
        ),
    ];
    for (quote, expected) in cases {
        let result = forward::implied_cost_of_carry(quote);
        assert_eq!(check(result), Some(expected), "{quote:?}");
    }
}

#[test]
fn test_implied_cost_of_carry_returns_the_edge_within_its_slack() -> TestResult {
    // The forwards at `b = ±MAX_RATE`, widened by `price`'s error bound
    // there, `(2 + MAX_RATE·T)·ε`: a forward inside the widened range
    // implies the edge, within the documented carry bound of its true
    // carry; the widened bounds themselves are accepted; a forward beyond
    // them is out of range, with them as its bounds.
    let spot = 100.0;
    for time in [0.25, 1.0, 4.0, MAX_TIME] {
        let edge = |cost_of_carry| {
            forward::price(Parameters {
                spot,
                cost_of_carry,
                time,
            })
        };
        let (lowest, highest) = (edge(-MAX_RATE)?, edge(MAX_RATE)?);
        let slack = (2.0 + MAX_RATE * time) * f64::EPSILON;
        for (forward, carry) in [
            (lowest * (1.0 - 0.9 * slack), -MAX_RATE),
            (highest * (1.0 + 0.9 * slack), MAX_RATE),
        ] {
            let quote = Quote {
                spot,
                forward,
                time,
            };
            let implied = forward::implied_cost_of_carry(quote)?;
            assert_eq!(implied.to_bits(), carry.to_bits(), "{time} {forward}");
        }
        let quote = |forward| Quote {
            spot,
            forward,
            time,
        };
        let result = forward::implied_cost_of_carry(quote(1e300));
        let Err(Error::OutOfRange {
            input: Input::ForwardPrice,
            min,
            max,
            ..
        }) = result
        else {
            return Err(format!("{time}: {result:?}").into());
        };
        // The documented bounds, as `f64` computes them.
        assert_eq!(min.to_bits(), (lowest * (1.0 - slack)).to_bits(), "{time}");
        assert_eq!(max.to_bits(), (highest * (1.0 + slack)).to_bits(), "{time}");
        for (bound, beyond, carry) in [
            (min, min.next_down(), -MAX_RATE),
            (max, max.next_up(), MAX_RATE),
        ] {
            let implied = forward::implied_cost_of_carry(quote(bound))?;
            assert_eq!(implied.to_bits(), carry.to_bits(), "{time} {bound}");
            let result = forward::implied_cost_of_carry(quote(beyond));
            assert!(
                matches!(
                    result,
                    Err(Error::OutOfRange { input: Input::ForwardPrice, value, min: m, max: x, .. })
                        if value.to_bits() == beyond.to_bits()
                            && m.to_bits() == min.to_bits()
                            && x.to_bits() == max.to_bits()
                ),
                "{time} {beyond}: {result:?}"
            );
        }
    }
    Ok(())
}
