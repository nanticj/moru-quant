//! Batch forms of `analytic::bsm` and `analytic::forward` against the loop
//! of scalar calls, per element, each input checked as the batch checks it
//! (budgets: `docs/design/architecture.md#budgets`).

#![expect(clippy::print_stdout, reason = "a benchmark prints its results")]

mod common;

use std::hint::black_box;
use std::process::ExitCode;

use common::{ROWS, compare, uniform};
use moru_quant::Error;
use moru_quant::analytic::bsm::{self, Inputs, Parameters, Quote};
use moru_quant::analytic::{OptionType, forward};
use moru_quant::math::random::Philox;

/// Budget of [`bsm::price_batch`], nanoseconds per element.
const PRICE_BUDGET: f64 = 72.0;
/// Budget of [`bsm::greeks_batch`], nanoseconds per element.
const GREEKS_BUDGET: f64 = 94.0;
/// Budget of [`bsm::implied_volatility_batch`], nanoseconds per element.
const IMPLIED_VOLATILITY_BUDGET: f64 = 690.0;
/// Budget of [`forward::price_batch`], nanoseconds per element.
const FORWARD_BUDGET: f64 = 5.1;
/// Budget of [`forward::implied_cost_of_carry_batch`], nanoseconds per
/// element.
const CARRY_BUDGET: f64 = 27.0;

/// Typical listed options: strikes within 30 % of spot, rates and carries
/// of a few percent, volatilities 5–80 %, one week to five years.
fn rows(rng: &mut Philox) -> Vec<Parameters> {
    (0..ROWS)
        .map(|_| {
            let spot = uniform(rng, 50.0, 150.0);
            Parameters {
                spot,
                strike: spot * uniform(rng, 0.7, 1.3),
                rate: uniform(rng, 0.0, 0.08),
                cost_of_carry: uniform(rng, -0.04, 0.08),
                volatility: uniform(rng, 0.05, 0.8),
                time: uniform(rng, 0.02, 5.0),
            }
        })
        .collect()
}

fn main() -> ExitCode {
    let mut rng = Philox::new(0x6265_6e63_685f_616e, 0);
    let rows = rows(&mut rng);
    let mut results: Vec<Result<f64, Error>> = vec![Ok(0.0); ROWS];
    let mut pass = true;
    pass &= compare(
        "bsm::price",
        PRICE_BUDGET,
        &mut results,
        |out| {
            for (slot, &row) in out.iter_mut().zip(black_box(&rows)) {
                *slot = Inputs::new(row).map(|x| bsm::price(OptionType::Call, &x));
            }
        },
        |out| {
            black_box(bsm::price_batch(OptionType::Call, black_box(&rows), out)).ok();
        },
    );
    let mut greeks =
        vec![Inputs::new(rows[0]).and_then(|x| bsm::greeks(OptionType::Call, &x)); ROWS];
    pass &= compare(
        "bsm::greeks",
        GREEKS_BUDGET,
        &mut greeks,
        |out| {
            for (slot, &row) in out.iter_mut().zip(black_box(&rows)) {
                *slot = Inputs::new(row).and_then(|x| bsm::greeks(OptionType::Call, &x));
            }
        },
        |out| {
            black_box(bsm::greeks_batch(OptionType::Call, black_box(&rows), out)).ok();
        },
    );
    let quotes: Vec<Quote> = rows
        .iter()
        .map(|&row| Quote {
            spot: row.spot,
            strike: row.strike,
            rate: row.rate,
            cost_of_carry: row.cost_of_carry,
            time: row.time,
            price: Inputs::new(row).map_or(0.0, |x| bsm::price(OptionType::Call, &x)),
        })
        .collect();
    pass &= compare(
        "bsm::implied_volatility",
        IMPLIED_VOLATILITY_BUDGET,
        &mut results,
        |out| {
            for (slot, &quote) in out.iter_mut().zip(black_box(&quotes)) {
                *slot = bsm::implied_volatility(OptionType::Call, quote);
            }
        },
        |out| {
            black_box(bsm::implied_volatility_batch(
                OptionType::Call,
                black_box(&quotes),
                out,
            ))
            .ok();
        },
    );
    let forwards: Vec<forward::Parameters> = rows
        .iter()
        .map(|row| forward::Parameters {
            spot: row.spot,
            cost_of_carry: row.cost_of_carry,
            time: row.time,
        })
        .collect();
    pass &= compare(
        "forward::price",
        FORWARD_BUDGET,
        &mut results,
        |out| {
            for (slot, &row) in out.iter_mut().zip(black_box(&forwards)) {
                *slot = forward::price(row);
            }
        },
        |out| {
            black_box(forward::price_batch(black_box(&forwards), out)).ok();
        },
    );
    // Forwards from the carries, so every quote implies one.
    let carries: Vec<forward::Quote> = forwards
        .iter()
        .map(|&row| forward::Quote {
            spot: row.spot,
            forward: forward::price(row).unwrap_or(row.spot),
            time: row.time,
        })
        .collect();
    pass &= compare(
        "forward::implied_cost_of_carry",
        CARRY_BUDGET,
        &mut results,
        |out| {
            for (slot, &quote) in out.iter_mut().zip(black_box(&carries)) {
                *slot = forward::implied_cost_of_carry(quote);
            }
        },
        |out| {
            black_box(forward::implied_cost_of_carry_batch(
                black_box(&carries),
                out,
            ))
            .ok();
        },
    );
    if pass {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
