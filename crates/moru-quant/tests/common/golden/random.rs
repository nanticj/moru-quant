//! Golden lines of the random draws and the resampling built on them:
//! Philox words, uniforms and bounded integers, bootstrap indices and
//! Reality Check p-values.

use std::error::Error as StdError;
use std::num::{NonZeroU64, NonZeroUsize};

use moru_quant::math::random::Philox;
use moru_quant::validate::{self, RealityCheck, Scheme};

use super::hex;

/// Seed of the Philox draws, bootstrap indices and Reality Check pinned
/// here.
const PHILOX_SEED: u64 = 0x7068_696c_6f78_6269;

/// Philox draws: words, uniform doubles and integers below bounds, from a
/// few streams.
pub(super) fn philox_lines() -> Result<Vec<String>, Box<dyn StdError>> {
    let mut out = Vec::new();
    for stream in [0_u64, 1, u64::MAX] {
        let mut philox = Philox::new(PHILOX_SEED, stream);
        let words: Vec<String> = (0..6)
            .map(|_| format!("{:016x}", philox.next_u64()))
            .collect();
        out.push(format!("philox_u64 {stream:x} {}", words.join(",")));
        let uniforms: Vec<f64> = (0..4).map(|_| philox.uniform()).collect();
        out.push(format!("philox_uniform {stream:x} {}", hex(&uniforms)));
        for bound in [1_u64, 7, 1 << 40, 3 << 62] {
            let bound = NonZeroU64::new(bound).ok_or("zero bound")?;
            let draws: Vec<String> = (0..4).map(|_| philox.below(bound).to_string()).collect();
            out.push(format!("philox_below {bound} {}", draws.join(",")));
        }
    }
    Ok(out)
}

/// Bootstrap indices of both schemes for a few series lengths, streams and
/// block lengths, with the configuration as inputs.
pub(super) fn bootstrap_lines() -> Result<Vec<String>, Box<dyn StdError>> {
    let mut out = Vec::new();
    for (observations, stream) in [(1_usize, 0_u64), (10, 1), (1000, u64::MAX)] {
        for mean_block_length in [1.0, 2.5, 20.0] {
            let mut indices = [0; 24];
            let scheme = Scheme::Stationary { mean_block_length };
            validate::bootstrap(observations, scheme, PHILOX_SEED, stream, &mut indices)?;
            out.push(format!(
                "bootstrap_stationary {observations} {stream:x} {} {}",
                hex(&[mean_block_length]),
                join(&indices)
            ));
        }
        let mut block_lengths = vec![1, observations.min(7), observations];
        block_lengths.dedup();
        for block_length in block_lengths {
            let mut indices = [0; 24];
            let scheme = Scheme::CircularBlock { block_length };
            validate::bootstrap(observations, scheme, PHILOX_SEED, stream, &mut indices)?;
            out.push(format!(
                "bootstrap_circular {observations} {stream:x} {block_length} {}",
                join(&indices)
            ));
        }
    }
    Ok(out)
}

/// Indices joined by commas.
fn join(indices: &[usize]) -> String {
    indices
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// Reality Check p-values of made-up relative performance under both
/// schemes, with the configuration as inputs.
pub(super) fn reality_check_lines() -> Result<Vec<String>, Box<dyn StdError>> {
    let mut out = Vec::new();
    let (models, periods) = (3, 40);
    let values: Vec<f64> = (0..models * periods)
        .map(|i| {
            let i = u32::try_from(i).unwrap_or(0);
            f64::from((i * 37 + 11) % 101) * 1e-4 - 5e-3
        })
        .collect();
    let schemes = [
        Scheme::Stationary {
            mean_block_length: 3.5,
        },
        Scheme::CircularBlock { block_length: 6 },
    ];
    for scheme in schemes {
        let config = RealityCheck {
            relative_performance: &values,
            models,
            periods,
            scheme,
            replications: 250,
            seed: PHILOX_SEED,
        };
        let p = validate::reality_check(&config, NonZeroUsize::MIN)?;
        out.push(format!("reality_check {scheme:?} {}", hex(&[p])));
    }
    Ok(out)
}
