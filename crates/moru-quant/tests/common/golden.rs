//! Golden bit vectors: the crate's public floating-point functions on a
//! fixed set of inputs, written as the bits of their inputs and outputs
//! (`docs/design/architecture.md#determinism`). Left out are these, which
//! use only correctly rounded IEEE 754 operations (`+ − × ÷ √`,
//! comparisons, and `min` and `max` where no bit of the result depends on
//! which of two zeros of opposite sign they return, which `std` leaves
//! open), on their own or on the results of covered
//! functions, and so give the same bits on every target: the batch forms,
//! `risk::scenario`, `engine::analytic`, the products' `payoff`,
//! `stats::probabilistic_sharpe_ratio_of` and `stats::SharpeEstimate::of`.
//!
//! These pin determinism, not correctness: the expected bits are this
//! crate's own output (`.moru/rules/testing.md`), and accuracy is tested
//! against independent references elsewhere. `tests/golden_bits.rs`
//! compares [`lines`] with `tests/vectors/golden_bits.txt`, and
//! `examples/golden_bits.rs` (`just golden`) rewrites that file from them.

use std::error::Error as StdError;

use moru_quant::analytic::bsm::Parameters;
use moru_quant::estimate::{self, Mean};
use moru_quant::math::{elementary, normal};

use super::rng::Rng;

mod bsm_lines;
#[cfg(feature = "pricing")]
mod curve_lines;
#[cfg(feature = "pricing")]
mod fdm_lines;
mod random;
mod range_lines;
mod stats_lines;
mod stream_lines;
mod validate_lines;

/// Seed of the input draws; changing it changes every vector.
const SEED: u64 = 0x6f6c_6465_6e5f_6269;

/// Seed of the `stats` draws: a stream of their own, so adding statistics
/// leaves the inputs of every other function unchanged.
const STATS_SEED: u64 = 0x7374_6174_735f_6269;

/// Seed of the `stream` draws, a stream of their own for the same reason.
const STREAM_SEED: u64 = 0x7374_7265_616d_6269;

/// Seed of the CSCV draws, a stream of their own for the same reason.
const CSCV_SEED: u64 = 0x6373_6376_5f5f_6269;

/// Seed of the multiple-testing draws, a stream of their own.
const MULTIPLE_TESTING_SEED: u64 = 0x6d75_6c74_6970_6c65;

/// Seed of the draws within each code path of `math::elementary`, a stream
/// of their own.
const ELEMENTARY_SEED: u64 = 0x656c_656d_656e_7462;

/// Draws per code path of `math::elementary`: enough that the last term of
/// each series changes some result's last bit.
const PATH_DRAWS: usize = 256;

/// Observations per `stream` series.
const STREAM_LENGTH: u64 = 48;

/// Draws per scalar function.
const DRAWS: usize = 64;

/// `bsm` input sets.
const BSM_DRAWS: usize = 24;

/// Price series for `estimate`, and their length.
const SERIES: usize = 8;
const SERIES_LENGTH: usize = 32;

/// Prefixes of the lines of `pricing`'s year fractions and curves, and
/// all the lines that need the feature.
const YEAR_FRACTION_PREFIX: &str = "year_fraction";
pub(crate) const CURVE_PREFIX: &str = "discount_curve";
pub(crate) const FDM_PREFIX: &str = "fdm_price";
pub(crate) const PRICING_PREFIXES: [&str; 3] = [YEAR_FRACTION_PREFIX, CURVE_PREFIX, FDM_PREFIX];

fn hex(values: &[f64]) -> String {
    values
        .iter()
        .map(|v| format!("{:016x}", v.to_bits()))
        .collect::<Vec<_>>()
        .join(",")
}

fn line(name: &str, inputs: &[f64], outputs: &[f64]) -> String {
    format!("{name} {} {}", hex(inputs), hex(outputs))
}

/// An error result, written by its message so a changed error shows too.
fn error_line(name: &str, inputs: &[f64], error: &moru_quant::Error) -> String {
    format!("{name} {} error:{error}", hex(inputs))
}

/// Inputs of a scalar function: the `edges`, then uniform draws over
/// `[low, high)`.
fn scalar_inputs(rng: &mut Rng, edges: &[f64], low: f64, high: f64) -> Vec<f64> {
    let mut out = edges.to_vec();
    out.extend((0..DRAWS).map(|_| rng.uniform(low, high)));
    out
}

/// A function of `math::elementary`, its name and the range of one of its
/// code paths.
type PathCase = (&'static str, fn(f64) -> f64, f64, f64);

/// Draws within each code path of `math::elementary`: the reduction of
/// `exp` near zero, the series and the table of `exp_m1`, the series near 1
/// and the table of `ln`, and those of `ln_1p`.
fn elementary_path_lines() -> Vec<String> {
    let mut rng = Rng::new(ELEMENTARY_SEED);
    let paths: [PathCase; 7] = [
        ("exp", elementary::exp, -1.0, 1.0),
        ("exp_m1", elementary::exp_m1, -0.25, 0.25),
        ("exp_m1", elementary::exp_m1, -2.0, 2.0),
        ("ln", elementary::ln, 0.9375, 1.0625),
        ("ln", elementary::ln, 0.5, 2.0),
        ("ln_1p", elementary::ln_1p, -0.0625, 0.0625),
        ("ln_1p", elementary::ln_1p, -0.5, 1.0),
    ];
    let mut out = Vec::new();
    for (name, f, low, high) in paths {
        for _ in 0..PATH_DRAWS {
            let x = rng.uniform(low, high);
            out.push(line(name, &[x], &[f(x)]));
        }
    }
    out
}

/// A scalar function, its name and its inputs.
type ScalarCase = (&'static str, fn(f64) -> f64, Vec<f64>);

/// The golden lines, in a fixed order.
pub(crate) fn lines() -> Result<Vec<String>, Box<dyn StdError>> {
    let mut rng = Rng::new(SEED);
    let mut out = Vec::new();

    let elementary_cases: [ScalarCase; 4] = [
        (
            "exp",
            elementary::exp,
            scalar_inputs(
                &mut rng,
                &[-745.0, -1.0, 0.0, 1e-20, 1.0, 709.0],
                -745.0,
                709.0,
            ),
        ),
        (
            "exp_m1",
            elementary::exp_m1,
            scalar_inputs(
                &mut rng,
                &[-40.0, -0.7, -0.25, -1e-10, 1e-10, 0.25, 0.4, 40.0, 50.0],
                -40.0,
                709.0,
            ),
        ),
        (
            "ln",
            elementary::ln,
            scalar_inputs(
                &mut rng,
                &[5e-324, 1e-300, 0.5, 0.9375, 1.0, 1.0625, 2.0, 1e300],
                1e-3,
                1e3,
            ),
        ),
        (
            "ln_1p",
            elementary::ln_1p,
            scalar_inputs(
                &mut rng,
                &[
                    -0.999,
                    -0.0625,
                    -1e-10,
                    1e-10,
                    0.0625,
                    0.4,
                    // 1 + x rounds: the correction term is not zero.
                    2_047.000_000_000_000_2,
                    9_007_202_439_042_444.0,
                    1e300,
                ],
                -0.999,
                1e3,
            ),
        ),
    ];
    for (name, f, inputs) in elementary_cases {
        out.extend(inputs.into_iter().map(|x| line(name, &[x], &[f(x)])));
    }
    out.extend(elementary_path_lines());

    for x in scalar_inputs(&mut rng, &[-38.0, -5.0, 0.0, 5.0, 8.0], -38.0, 38.0) {
        out.push(line("normal_pdf", &[x], &[normal::pdf(x)]));
        out.push(line("normal_cdf", &[x], &[normal::cdf(x)]));
    }
    let mut probabilities = vec![1e-300, 1e-10, 0.02, 0.5, 0.98, 1.0 - 1e-10];
    probabilities.extend((0..DRAWS).map(|_| rng.log_uniform(1e-300, 0.5)));
    probabilities.extend((0..DRAWS).map(|_| rng.uniform(0.0, 1.0)));
    for p in probabilities {
        out.push(match normal::inverse_cdf(p) {
            Ok(x) => line("normal_inverse_cdf", &[p], &[x]),
            Err(e) => error_line("normal_inverse_cdf", &[p], &e),
        });
    }

    for _ in 0..BSM_DRAWS {
        let spot = rng.log_uniform(1.0, 1000.0);
        let parameters = Parameters {
            spot,
            strike: spot * rng.log_uniform(0.5, 2.0),
            rate: rng.uniform(-0.05, 0.2),
            cost_of_carry: rng.uniform(-0.1, 0.2),
            volatility: rng.uniform(0.05, 1.0),
            time: rng.uniform(0.01, 5.0),
        };
        out.extend(bsm_lines::bsm_lines(parameters));
    }

    for _ in 0..SERIES {
        let mut price = rng.log_uniform(1.0, 1000.0);
        let mut closes = Vec::with_capacity(SERIES_LENGTH);
        for _ in 0..SERIES_LENGTH {
            price *= elementary::exp(rng.uniform(-0.05, 0.05));
            closes.push(price);
        }
        for (name, mean) in [
            ("close_to_close_sample", Mean::Sample),
            ("close_to_close_zero", Mean::Zero),
        ] {
            out.push(match estimate::close_to_close(&closes, mean) {
                Ok(sigma) => line(name, &closes, &[sigma]),
                Err(e) => error_line(name, &closes, &e),
            });
        }
    }
    for periods in [12.0, 52.0, 252.0, 365.0] {
        let sigma = rng.uniform(0.001, 0.1);
        out.push(match estimate::annualize(sigma, periods) {
            Ok(v) => line("annualize", &[sigma, periods], &[v]),
            Err(e) => error_line("annualize", &[sigma, periods], &e),
        });
    }
    out.extend(stats_lines::stats_lines(&mut Rng::new(STATS_SEED))?);
    out.extend(stream_lines::stream_lines(&mut Rng::new(STREAM_SEED))?);
    out.extend(validate_lines::cscv_lines(&mut Rng::new(CSCV_SEED))?);
    out.extend(random::philox_lines()?);
    out.extend(random::bootstrap_lines()?);
    out.extend(random::reality_check_lines()?);
    out.extend(validate_lines::multiple_testing_lines(&mut Rng::new(
        MULTIPLE_TESTING_SEED,
    ))?);
    out.extend(validate_lines::minimum_backtest_length_lines());
    out.extend(range_lines::range_lines());

    // Drawn last, so builds without the feature draw the same inputs above.
    #[cfg(feature = "pricing")]
    out.extend(year_fraction_lines(&mut rng)?);
    #[cfg(feature = "pricing")]
    out.extend(curve_lines::curve_lines()?);
    #[cfg(feature = "pricing")]
    out.extend(fdm_lines::fdm_lines()?);
    Ok(out)
}

/// A statistic's line, or its error's.
pub(super) fn result_line(
    name: &str,
    inputs: &[f64],
    result: Result<f64, moru_quant::Error>,
) -> String {
    match result {
        Ok(v) => line(name, inputs, &[v]),
        Err(e) => error_line(name, inputs, &e),
    }
}

#[cfg(feature = "pricing")]
fn year_fraction_lines(rng: &mut Rng) -> Result<Vec<String>, Box<dyn StdError>> {
    use moru_quant::time::{Calendar, DayCount, Weekends};
    use moru_types::time::Date;

    let origin = Date::new(2000, 1, 1)?;
    let holidays = (0..40)
        .map(|i| origin.add_days(i * 97))
        .collect::<Result<Vec<_>, _>>()?;
    let calendar = Calendar::new(&holidays, Weekends::Closed);
    let mut out = Vec::new();
    for _ in 0..16 {
        let start_offset = u32::try_from(rng.below(9000))?;
        let end_offset = u32::try_from(rng.below(9000))?;
        let start = origin.add_days(i64::from(start_offset))?;
        let end = origin.add_days(i64::from(end_offset))?;
        let outputs = [
            DayCount::Actual365Fixed.year_fraction(start, end),
            DayCount::Business252(&calendar).year_fraction(start, end),
        ];
        let days = [f64::from(start_offset), f64::from(end_offset)];
        out.push(line(YEAR_FRACTION_PREFIX, &days, &outputs));
    }
    Ok(out)
}
