//! Statistics that tie in exact arithmetic and come out of `f64` sums a few
//! roundings apart: `validate::reality_check` and
//! `validate::probability_of_backtest_overfitting` count them as ties.

mod common;

use std::num::NonZeroUsize;

use common::rng::Rng;
use moru_quant::Error;
use moru_quant::validate::{self, Cscv, Metric, RealityCheck, Scheme};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Periods of the long series: enough for the error of a plain sum of equal
/// values to pass the tie tolerance.
const LONG: usize = 800_000;

/// `count` integers from `low` to `high`.
fn ticks(rng: &mut Rng, count: usize, low: i32, high: i32) -> Vec<i32> {
    let span = u64::from(high.abs_diff(low)) + 1;
    (0..count)
        .map(|_| low + i32::try_from(rng.below(span)).unwrap_or(0))
        .collect()
}

#[test]
fn test_reality_check_counts_ties_of_tick_values_exactly() -> TestResult {
    // Values on a grid, at scales far below and above 1 too, since a tie is
    // relative to them: the reference counts `V* > V` on the same bootstrap
    // indices in integers, `n` times each mean.
    const REPLICATIONS: usize = 200;
    let mut rng = Rng::new(20_261_219);
    let mut ties = 0;
    for seed in 0..40 {
        let (models, periods) = (1 + usize::try_from(seed % 3)?, 10 + usize::try_from(seed)?);
        let scheme = if seed % 2 == 0 {
            Scheme::Stationary {
                mean_block_length: 3.0,
            }
        } else {
            Scheme::CircularBlock { block_length: 4 }
        };
        let units = ticks(&mut rng, models * periods, -1, 2);
        let sum = |row: &[i32]| row.iter().sum::<i32>();
        let best = units.chunks_exact(periods).map(sum).max().ok_or("empty")?;
        let mut exceeding = 0;
        let mut indices = vec![0; periods];
        for stream in 0..REPLICATIONS {
            validate::bootstrap(periods, scheme, seed, u64::try_from(stream)?, &mut indices)?;
            let resampled = units
                .chunks_exact(periods)
                .map(|row| indices.iter().map(|&t| row[t]).sum::<i32>() - sum(row))
                .max()
                .ok_or("empty")?;
            exceeding += u32::from(resampled > best);
            ties += u32::from(resampled == best);
        }
        let expected = f64::from(exceeding) / 200.0;
        for tick in [1e-8, 0.01, 1e12] {
            let values: Vec<f64> = units.iter().map(|&u| f64::from(u) * tick).collect();
            let p = validate::reality_check(
                &RealityCheck {
                    relative_performance: &values,
                    models,
                    periods,
                    scheme,
                    replications: REPLICATIONS,
                    seed,
                },
                NonZeroUsize::MIN,
            )?;
            assert_eq!(p.to_bits(), expected.to_bits(), "seed {seed}, {tick}: {p}");
        }
    }
    assert!(ties > 100, "only {ties} ties tried");
    Ok(())
}

fn pbo(returns: &[f64], periods: usize) -> Result<f64, Error> {
    validate::probability_of_backtest_overfitting(
        &Cscv {
            returns,
            trials: returns.len() / periods,
            periods,
            blocks: 8,
            metric: Metric::SharpeRatio,
        },
        NonZeroUsize::MIN,
    )
}

#[test]
fn test_cscv_ties_a_trial_with_itself_at_another_leverage() -> TestResult {
    // Two trials of one strategy tie in every half, so the selected one
    // always ranks first from the bottom: overfit in every combination.
    let mut rng = Rng::new(20_261_220);
    for _ in 0..20 {
        let base: Vec<f64> = (0..80).map(|_| rng.uniform(-0.02, 0.021)).collect();
        for leverage in [0.1, 0.7, 1.5, 2.0, 3.0, 1e6] {
            let mut returns = base.clone();
            returns.extend(base.iter().map(|r| r * leverage));
            let p = pbo(&returns, 80)?;
            assert_eq!(p.to_bits(), 1.0_f64.to_bits(), "{leverage}: {p}");
        }
    }
    Ok(())
}

#[test]
fn test_cscv_ties_a_trial_with_itself_reordered_and_leveraged() -> TestResult {
    let mut rng = Rng::new(20_261_221);
    for _ in 0..20 {
        let base: Vec<f64> = ticks(&mut rng, 64, -2, 3)
            .iter()
            .map(|&u| f64::from(u) * 0.01)
            .collect();
        let mut returns = base.clone();
        for block in base.as_chunks::<8>().0 {
            returns.extend(block.iter().rev().map(|r| r * 3.0));
        }
        let p = pbo(&returns, 64)?;
        assert_eq!(p.to_bits(), 1.0_f64.to_bits(), "{p}");
    }
    Ok(())
}

#[test]
fn test_cscv_ties_relative_to_high_metrics() -> TestResult {
    // Sharpe ratios of about 1,000: their rounding is relative to them.
    let mut rng = Rng::new(20_261_224);
    for _ in 0..20 {
        let base: Vec<f64> = (0..80).map(|_| rng.uniform(0.01, 0.010_04)).collect();
        let mut returns = base.clone();
        returns.extend(base.iter().map(|r| r * 3.0));
        let p = pbo(&returns, 80)?;
        assert_eq!(p.to_bits(), 1.0_f64.to_bits(), "{p}");
    }
    Ok(())
}

#[test]
fn test_cscv_ties_long_trials_of_one_tick() -> TestResult {
    // Most returns are one value, so a plain sum over a block rounds the same
    // way at every step and its error grows with the length, past the
    // tolerance.
    let mut rng = Rng::new(20_261_223);
    let base: Vec<f64> = (0..LONG)
        .map(|_| if rng.below(50) == 0 { -0.01 } else { 0.01 })
        .collect();
    for leverage in [0.7, 3.0] {
        let mut returns = base.clone();
        returns.extend(base.iter().map(|r| r * leverage));
        let p = pbo(&returns, LONG)?;
        assert_eq!(p.to_bits(), 1.0_f64.to_bits(), "{leverage}: {p}");
    }
    Ok(())
}

#[test]
fn test_reality_check_ties_rotations_of_a_long_series() -> TestResult {
    // Blocks as long as the series only rotate it, so V* = 0 = V in every
    // replication; a plain sum's error depends on where the rotation starts.
    let mut values = vec![-0.1; LONG / 4 * 3];
    values.resize(LONG, 0.3);
    let p = validate::reality_check(
        &RealityCheck {
            relative_performance: &values,
            models: 1,
            periods: LONG,
            scheme: Scheme::CircularBlock { block_length: LONG },
            replications: 10,
            seed: 1,
        },
        NonZeroUsize::MIN,
    )?;
    assert_eq!(p.to_bits(), 0.0_f64.to_bits(), "{p}");
    Ok(())
}

#[test]
fn test_cscv_still_separates_metrics_a_little_apart() -> TestResult {
    // Trial 1 is trial 0 plus 1e-9 of its size in every period: a higher
    // Sharpe ratio in every half, so it is selected and ranks above trial
    // 0 everywhere, never overfit.
    let mut rng = Rng::new(20_261_222);
    let base: Vec<f64> = (0..80).map(|_| rng.uniform(-0.02, 0.02)).collect();
    let mut returns = base.clone();
    returns.extend(base.iter().map(|r| r + 2e-11));
    let p = pbo(&returns, 80)?;
    assert_eq!(p.to_bits(), 0.0_f64.to_bits(), "{p}");
    Ok(())
}
