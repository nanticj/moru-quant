//! Batch forms over slices: each element equals the scalar call on its row,
//! errors included, over random rows mixed with edge and invalid values;
//! and the output is checked for length before anything is written.

mod common;

use std::error::Error as StdError;
use std::fmt::Debug;

use common::rng::Rng;
use moru_quant::Error;
use moru_quant::analytic::OptionType;
use moru_quant::analytic::bsm::{self, Inputs, Parameters, Quote};
use moru_quant::analytic::forward;
use moru_quant::math::normal;

type TestResult = Result<(), Box<dyn StdError>>;

/// Rows per test: enough that every edge value meets every column many
/// times.
const ROWS: usize = 4000;

/// Chance that a column of a row takes an edge value instead of a random
/// one.
const EDGE_CHANCE: f64 = 0.05;

/// Values at and past the domain's edges, and values no column accepts.
const EDGES: [f64; 10] = [
    0.0,
    -0.0,
    -1.0,
    1e-300,
    1e300,
    f64::MIN_POSITIVE,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
    bsm::MAX_PRICE,
];

/// A random value in `low..high` on a log scale, or an edge value.
fn draw(rng: &mut Rng, low: f64, high: f64) -> f64 {
    if rng.chance(EDGE_CHANCE) {
        let index = usize::try_from(rng.below(EDGES.len() as u64)).unwrap_or(0);
        EDGES.get(index).copied().unwrap_or(f64::NAN)
    } else {
        rng.log_uniform(low, high)
    }
}

/// A random value in `low..high` on a linear scale, or an edge value.
fn draw_linear(rng: &mut Rng, low: f64, high: f64) -> f64 {
    if rng.chance(EDGE_CHANCE) {
        draw(rng, 1.0, 2.0)
    } else {
        rng.uniform(low, high)
    }
}

/// Asserts that two results are the same: `Debug` prints the shortest
/// decimal that round-trips, so equal text means equal bits for every
/// non-`NaN` value, `-0.0` included, and the same error variant and fields.
fn assert_same<T: Debug>(batch: &T, scalar: &T, what: &str, row: usize) {
    assert_eq!(
        format!("{batch:?}"),
        format!("{scalar:?}"),
        "{what}, row {row}"
    );
}

/// An error to fill outputs with before a batch writes them: the
/// rejection of a `NaN` probability.
fn sentinel<T>() -> Result<T, Error> {
    match normal::inverse_cdf(f64::NAN) {
        Err(error) => Err(error),
        Ok(_) => unreachable!("inverse_cdf rejects NaN"),
    }
}

/// A random `bsm` row; strikes near spot, so that most prices have a
/// volatility to find.
fn bsm_row(rng: &mut Rng) -> Parameters {
    let spot = draw(rng, 1e-3, 1e4);
    let strike = if rng.chance(EDGE_CHANCE) {
        draw(rng, 1.0, 2.0)
    } else {
        spot * rng.uniform(0.7, 1.4)
    };
    Parameters {
        spot,
        strike,
        rate: draw_linear(rng, -0.2, 0.2),
        cost_of_carry: draw_linear(rng, -0.2, 0.2),
        volatility: draw(rng, 1e-3, 5.0),
        time: draw(rng, 1e-4, 30.0),
    }
}

#[test]
fn test_bsm_batches_match_scalar_calls() -> TestResult {
    let mut rng = Rng::new(0x6261_7463_685f_6273);
    let rows: Vec<Parameters> = (0..ROWS).map(|_| bsm_row(&mut rng)).collect();
    let mut errors = 0;
    for option_type in [OptionType::Call, OptionType::Put] {
        let mut prices = vec![sentinel(); ROWS];
        bsm::price_batch(option_type, &rows, &mut prices)?;
        let mut greeks = vec![sentinel(); ROWS];
        bsm::greeks_batch(option_type, &rows, &mut greeks)?;
        for (i, &row) in rows.iter().enumerate() {
            let inputs = Inputs::new(row);
            errors += usize::from(inputs.is_err());
            let price = inputs.map(|inputs| bsm::price(option_type, &inputs));
            assert_same(&prices[i], &price, "price", i);
            let greek = inputs.and_then(|inputs| bsm::greeks(option_type, &inputs));
            assert_same(&greeks[i], &greek, "greeks", i);
        }
    }
    // Both outcomes are exercised, or the comparison proves little.
    assert!(
        errors > ROWS / 5 && errors < 2 * ROWS,
        "{errors} invalid rows of {}",
        2 * ROWS
    );
    Ok(())
}

#[test]
fn test_implied_volatility_batch_matches_scalar_calls() -> TestResult {
    let mut rng = Rng::new(0x6261_7463_685f_6976);
    for option_type in [OptionType::Call, OptionType::Put] {
        // Prices of valid rows, so that most searches run; the edge values
        // drawn into the inputs give the errors.
        let quotes: Vec<Quote> = (0..ROWS)
            .map(|_| {
                let row = bsm_row(&mut rng);
                let price = Inputs::new(row).map_or(draw(&mut rng, 1e-3, 1e3), |inputs| {
                    bsm::price(option_type, &inputs)
                });
                Quote {
                    spot: row.spot,
                    strike: row.strike,
                    rate: row.rate,
                    cost_of_carry: row.cost_of_carry,
                    time: row.time,
                    price,
                }
            })
            .collect();
        let mut out = vec![sentinel(); ROWS];
        bsm::implied_volatility_batch(option_type, &quotes, &mut out)?;
        let mut found = 0;
        for (i, &quote) in quotes.iter().enumerate() {
            let scalar = bsm::implied_volatility(option_type, quote);
            found += usize::from(scalar.is_ok());
            assert_same(&out[i], &scalar, "implied volatility", i);
        }
        // Both outcomes are exercised: most valid rows search, edge rows
        // and prices at a bound fail.
        assert!(
            found > ROWS / 4 && found < ROWS,
            "{found} volatilities of {ROWS}"
        );
    }
    Ok(())
}

#[test]
fn test_forward_batches_match_scalar_calls() -> TestResult {
    let mut rng = Rng::new(0x6261_7463_685f_6677);
    let rows: Vec<forward::Parameters> = (0..ROWS)
        .map(|_| forward::Parameters {
            spot: draw(&mut rng, 1e-3, 1e4),
            cost_of_carry: draw_linear(&mut rng, -1.5, 1.5),
            time: draw(&mut rng, 1e-4, 150.0),
        })
        .collect();
    let quotes: Vec<forward::Quote> = rows
        .iter()
        .map(|row| forward::Quote {
            spot: row.spot,
            forward: row.spot * draw_linear(&mut rng, 0.5, 2.0),
            time: row.time,
        })
        .collect();
    let mut prices = vec![sentinel(); ROWS];
    forward::price_batch(&rows, &mut prices)?;
    let mut carries = vec![sentinel(); ROWS];
    forward::implied_cost_of_carry_batch(&quotes, &mut carries)?;
    let (mut priced, mut implied) = (0, 0);
    for i in 0..ROWS {
        let price = forward::price(rows[i]);
        priced += usize::from(price.is_ok());
        assert_same(&prices[i], &price, "forward price", i);
        let carry = forward::implied_cost_of_carry(quotes[i]);
        implied += usize::from(carry.is_ok());
        assert_same(&carries[i], &carry, "implied carry", i);
    }
    for count in [priced, implied] {
        assert!(
            count > ROWS / 10 && count < ROWS,
            "{count} results of {ROWS}"
        );
    }
    Ok(())
}

#[test]
fn test_normal_batches_match_scalar_calls() -> TestResult {
    let mut rng = Rng::new(0x6261_7463_685f_6e6f);
    let x: Vec<f64> = (0..ROWS)
        .map(|_| draw_linear(&mut rng, -40.0, 40.0))
        .collect();
    let p: Vec<f64> = (0..ROWS).map(|_| draw(&mut rng, 1e-300, 1.0)).collect();
    let mut pdf = vec![f64::NAN; ROWS];
    normal::pdf_batch(&x, &mut pdf)?;
    let mut cdf = vec![f64::NAN; ROWS];
    normal::cdf_batch(&x, &mut cdf)?;
    let mut quantiles = vec![sentinel(); ROWS];
    normal::inverse_cdf_batch(&p, &mut quantiles)?;
    for i in 0..ROWS {
        assert_eq!(
            pdf[i].to_bits(),
            normal::pdf(x[i]).to_bits(),
            "pdf, row {i}"
        );
        assert_eq!(
            cdf[i].to_bits(),
            normal::cdf(x[i]).to_bits(),
            "cdf, row {i}"
        );
        assert_same(&quantiles[i], &normal::inverse_cdf(p[i]), "quantile", i);
    }
    Ok(())
}

/// Asserts that `result` is a length mismatch of `expected` against
/// `actual`.
fn assert_mismatch(result: Result<(), Error>, expected: usize, actual: usize, what: &str) {
    assert!(
        matches!(result, Err(Error::LengthMismatch { expected: e, actual: a, .. }) if e == expected && a == actual),
        "{what}: {result:?}"
    );
}

/// Asserts that every element of `out` is still the [`sentinel`].
fn assert_unwritten<T: Debug>(out: &[Result<T, Error>], what: &str) {
    assert!(
        out.iter()
            .all(|slot| matches!(slot, Err(Error::ProbabilityOutOfRange { .. }))),
        "{what}: out written"
    );
}

#[test]
fn test_batches_check_the_output_length_before_writing() {
    const N: usize = 3;
    let mut rng = Rng::new(0x6261_7463_685f_6c65);
    let rows: Vec<Parameters> = (0..N).map(|_| bsm_row(&mut rng)).collect();
    let quotes = [Quote {
        spot: 100.0,
        strike: 100.0,
        rate: 0.0,
        cost_of_carry: 0.0,
        time: 1.0,
        price: 10.0,
    }; N];
    let forwards = [forward::Parameters {
        spot: 100.0,
        cost_of_carry: 0.0,
        time: 1.0,
    }; N];
    let forward_quotes = [forward::Quote {
        spot: 100.0,
        forward: 101.0,
        time: 1.0,
    }; N];
    let x = [0.5; N];
    // A short and a long output, each against N inputs.
    for len in [N - 1, N + 1] {
        let what = format!("output of {len}");
        let mut out = vec![sentinel(); len];
        assert_mismatch(
            bsm::price_batch(OptionType::Call, &rows, &mut out),
            N,
            len,
            &what,
        );
        assert_mismatch(
            bsm::implied_volatility_batch(OptionType::Put, &quotes, &mut out),
            N,
            len,
            &what,
        );
        assert_mismatch(forward::price_batch(&forwards, &mut out), N, len, &what);
        assert_mismatch(
            forward::implied_cost_of_carry_batch(&forward_quotes, &mut out),
            N,
            len,
            &what,
        );
        assert_mismatch(normal::inverse_cdf_batch(&x, &mut out), N, len, &what);
        assert_unwritten(&out, &what);
        let mut greeks = vec![sentinel(); len];
        assert_mismatch(
            bsm::greeks_batch(OptionType::Call, &rows, &mut greeks),
            N,
            len,
            &what,
        );
        assert_unwritten(&greeks, &what);
        let mut values = vec![-7.0; len];
        assert_mismatch(normal::pdf_batch(&x, &mut values), N, len, &what);
        assert_mismatch(normal::cdf_batch(&x, &mut values), N, len, &what);
        assert!(
            values.iter().all(|&v| v.to_bits() == (-7.0_f64).to_bits()),
            "{what}: values written"
        );
    }
}
