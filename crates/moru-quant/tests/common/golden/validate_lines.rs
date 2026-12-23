//! Golden lines of the `validate` statistics that draw no random stream:
//! the probability of backtest overfitting, Benjamini–Hochberg rejections
//! and minimum backtest lengths.

use std::error::Error as StdError;
use std::num::NonZeroUsize;

use moru_quant::validate::{self, Cscv, Metric};

use super::super::rng::Rng;
use super::{hex, result_line};

/// Probability of backtest overfitting of made-up returns, with the
/// configuration as inputs (the returns themselves follow from the seed).
pub(super) fn cscv_lines(rng: &mut Rng) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut out = Vec::new();
    for (trials, periods, blocks) in [(6_usize, 40_usize, 4_usize), (20, 96, 12), (4, 64, 16)] {
        let returns: Vec<f64> = (0..trials * periods)
            .map(|_| rng.uniform(-0.03, 0.031))
            .collect();
        let config = Cscv {
            returns: &returns,
            trials,
            periods,
            blocks,
            metric: Metric::SharpeRatio,
        };
        let pbo = validate::probability_of_backtest_overfitting(&config, NonZeroUsize::MIN);
        let inputs = [
            f64::from(u32::try_from(trials)?),
            f64::from(u32::try_from(periods)?),
            f64::from(u32::try_from(blocks)?),
        ];
        out.push(result_line("cscv_pbo", &inputs, pbo));
    }
    Ok(out)
}

/// Benjamini–Hochberg rejections of made-up p-values at a few levels:
/// the count and the rejected positions.
pub(super) fn multiple_testing_lines(rng: &mut Rng) -> Result<Vec<String>, Box<dyn StdError>> {
    // Cubes of uniforms: many small p-values among large ones, so the
    // levels below reject some but not all.
    let p: Vec<f64> = (0..20)
        .map(|_| {
            let u = rng.uniform(0.0, 1.0);
            u * u * u
        })
        .collect();
    let mut out = Vec::new();
    for level in [0.01, 0.05, 0.2, 0.25] {
        let mut rejected = [false; 20];
        let k = validate::benjamini_hochberg(&p, level, &mut rejected)?;
        let mask: String = rejected
            .iter()
            .map(|&r| if r { '1' } else { '0' })
            .collect();
        out.push(format!("benjamini_hochberg {} {k} {mask}", hex(&[level])));
    }
    Ok(out)
}

/// Minimum backtest lengths over a range of trial counts and targets, with
/// their errors at the ends.
pub(super) fn minimum_backtest_length_lines() -> Vec<String> {
    let mut out = Vec::new();
    for trials in [1, 2, 10, 1000, 1_000_000_000] {
        for target in [1e-160, 0.25, 1.0, 3.0, 1e160] {
            out.push(result_line(
                &format!("minimum_backtest_length {trials}"),
                &[target],
                validate::minimum_backtest_length(trials, target),
            ));
        }
    }
    out
}
