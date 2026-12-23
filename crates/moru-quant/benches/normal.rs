//! Batch forms of `math::normal` against the loop of scalar calls, per
//! element (budgets: `docs/design/architecture.md#budgets`).

#![expect(clippy::print_stdout, reason = "a benchmark prints its results")]

mod common;

use std::hint::black_box;
use std::process::ExitCode;

use common::{ROWS, compare, uniform};
use moru_quant::math::normal;
use moru_quant::math::random::Philox;

/// Budget of [`normal::pdf_batch`], nanoseconds per element.
const PDF_BUDGET: f64 = 16.0;
/// Budget of [`normal::cdf_batch`], nanoseconds per element.
const CDF_BUDGET: f64 = 24.0;
/// Budget of [`normal::inverse_cdf_batch`], nanoseconds per element.
const INVERSE_CDF_BUDGET: f64 = 9.7;

fn main() -> ExitCode {
    let mut rng = Philox::new(0x6265_6e63_685f_6e6f, 0);
    let x: Vec<f64> = (0..ROWS).map(|_| uniform(&mut rng, -8.0, 8.0)).collect();
    let p: Vec<f64> = (0..ROWS)
        .map(|_| uniform(&mut rng, 1e-6, 1.0 - 1e-6))
        .collect();
    let mut values = vec![0.0; ROWS];
    let mut results = vec![Ok(0.0); ROWS];
    let mut pass = true;
    pass &= compare(
        "normal::pdf",
        PDF_BUDGET,
        &mut values,
        |out| {
            for (slot, &x) in out.iter_mut().zip(black_box(&x)) {
                *slot = normal::pdf(x);
            }
        },
        |out| {
            black_box(normal::pdf_batch(black_box(&x), out)).ok();
        },
    );
    pass &= compare(
        "normal::cdf",
        CDF_BUDGET,
        &mut values,
        |out| {
            for (slot, &x) in out.iter_mut().zip(black_box(&x)) {
                *slot = normal::cdf(x);
            }
        },
        |out| {
            black_box(normal::cdf_batch(black_box(&x), out)).ok();
        },
    );
    pass &= compare(
        "normal::inverse_cdf",
        INVERSE_CDF_BUDGET,
        &mut results,
        |out| {
            for (slot, &p) in out.iter_mut().zip(black_box(&p)) {
                *slot = normal::inverse_cdf(p);
            }
        },
        |out| {
            black_box(normal::inverse_cdf_batch(black_box(&p), out)).ok();
        },
    );
    black_box(&values);
    if pass {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
