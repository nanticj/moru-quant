//! `validate::bootstrap`: block structure, block-length distribution and
//! start uniformity within stated statistical tolerances, determinism per
//! seed and stream, and the error paths. The draws come from fixed seeds,
//! so each statistical check is deterministic; its tolerance is five
//! standard errors, or a chi-square quantile, of the stated distribution.

use std::error::Error as StdError;

use moru_quant::validate::{self, Scheme};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

/// Whether `b` follows `a` in a series of `n` observations, wrapping.
fn follows(a: usize, b: usize, n: usize) -> bool {
    b == (a + 1) % n
}

fn count_f64(n: usize) -> Result<f64, Box<dyn StdError>> {
    Ok(f64::from(u32::try_from(n)?))
}

#[test]
fn test_stationary_bootstrap_block_lengths_are_geometric() -> TestResult {
    // A long series, so a new block starts right after the previous index
    // only with probability 10⁻⁶ and barely merges blocks.
    let n = 1_000_000;
    let mean_block_length = 5.0;
    let p: f64 = 1.0 / mean_block_length;
    let mut indices = vec![0; 200_000];
    validate::bootstrap(
        n,
        Scheme::Stationary { mean_block_length },
        3,
        1,
        &mut indices,
    )?;
    assert!(indices.iter().all(|&i| i < n));
    let transitions = indices.len() - 1;
    let continued = indices
        .windows(2)
        .filter(|w| follows(w[0], w[1], n))
        .count();
    // Each transition continues with probability 1 − p.
    let share = count_f64(continued)? / count_f64(transitions)?;
    let standard_error = (p * (1.0 - p) / count_f64(transitions)?).sqrt();
    assert!((share - (1.0 - p)).abs() < 5.0 * standard_error, "{share}");
    // Lengths of the complete blocks (the last may be cut): P(1) = p and
    // mean 1/p, with variance (1 − p)/p².
    let mut lengths = Vec::new();
    let mut length = 1;
    for w in indices.windows(2) {
        if follows(w[0], w[1], n) {
            length += 1;
        } else {
            lengths.push(length);
            length = 1;
        }
    }
    let blocks = count_f64(lengths.len())?;
    let ones = count_f64(lengths.iter().filter(|&&l| l == 1).count())?;
    assert!((ones / blocks - p).abs() < 5.0 * (p * (1.0 - p) / blocks).sqrt());
    let mean = count_f64(lengths.iter().sum())? / blocks;
    let mean_error = ((1.0 - p) / (p * p) / blocks).sqrt();
    assert!(
        (mean - mean_block_length).abs() < 5.0 * mean_error,
        "{mean}"
    );
    Ok(())
}

#[test]
fn test_circular_block_bootstrap_draws_whole_wrapping_blocks() -> TestResult {
    let n = 1000;
    let block_length = 7;
    let mut indices = vec![0; 10_000];
    validate::bootstrap(
        n,
        Scheme::CircularBlock { block_length },
        5,
        2,
        &mut indices,
    )?;
    let mut starts = [0_u32; 10];
    for block in indices.chunks(block_length) {
        assert!(
            block.windows(2).all(|w| follows(w[0], w[1], n)),
            "{block:?}"
        );
        starts[block[0] * 10 / n] += 1;
    }
    // 10,000 = 1,428·7 + 4: the last block is cut to 4 indices.
    assert_eq!(
        indices.chunks(block_length).last().map(<[usize]>::len),
        Some(4)
    );
    // Starts uniform over ten equal bins: chi-square with 9 degrees of
    // freedom below its 0.999 quantile, 27.88.
    let expected = f64::from(starts.iter().sum::<u32>()) / 10.0;
    let chi_square: f64 = starts
        .iter()
        .map(|&c| {
            let excess = f64::from(c) - expected;
            excess * excess / expected
        })
        .sum();
    assert!(chi_square < 27.88, "{starts:?} {chi_square}");
    // A block as long as the series is a rotation of it.
    let mut rotation = [0; 5];
    validate::bootstrap(
        5,
        Scheme::CircularBlock { block_length: 5 },
        9,
        0,
        &mut rotation,
    )?;
    let mut sorted = rotation;
    sorted.sort_unstable();
    assert_eq!(sorted, [0, 1, 2, 3, 4]);
    Ok(())
}

#[test]
fn test_bootstrap_depends_only_on_seed_and_stream() -> TestResult {
    let schemes = [
        Scheme::Stationary {
            mean_block_length: 4.5,
        },
        Scheme::CircularBlock { block_length: 4 },
    ];
    for scheme in schemes {
        let draw = |seed, stream| -> Result<[usize; 64], Error> {
            let mut out = [0; 64];
            validate::bootstrap(250, scheme, seed, stream, &mut out)?;
            Ok(out)
        };
        let first = draw(17, 4)?;
        assert_eq!(draw(17, 4)?, first);
        assert_ne!(draw(17, 5)?, first);
        assert_ne!(draw(18, 4)?, first);
        assert!(first.iter().all(|&i| i < 250));
    }
    // One observation: every index is 0.
    let mut single = [9; 6];
    validate::bootstrap(
        1,
        Scheme::Stationary {
            mean_block_length: 2.0,
        },
        1,
        1,
        &mut single,
    )?;
    assert_eq!(single, [0; 6]);
    // Mean block length 1: no index continues the one before except by
    // chance (probability 1/n each).
    let mut independent = vec![0; 10_000];
    let scheme = Scheme::Stationary {
        mean_block_length: 1.0,
    };
    validate::bootstrap(1_000_000, scheme, 2, 2, &mut independent)?;
    let continued = independent
        .windows(2)
        .filter(|w| follows(w[0], w[1], 1_000_000))
        .count();
    assert!(continued <= 2, "{continued}");
    Ok(())
}

#[test]
fn test_bootstrap_rejects_bad_inputs_and_writes_nothing() {
    let cases = [
        (0, Scheme::CircularBlock { block_length: 1 }),
        (
            10,
            Scheme::Stationary {
                mean_block_length: 0.5,
            },
        ),
        (
            10,
            Scheme::Stationary {
                mean_block_length: f64::NAN,
            },
        ),
        (
            10,
            Scheme::Stationary {
                mean_block_length: f64::INFINITY,
            },
        ),
        (10, Scheme::CircularBlock { block_length: 0 }),
        (10, Scheme::CircularBlock { block_length: 11 }),
    ];
    for (observations, scheme) in cases {
        let mut out = [usize::MAX; 4];
        let result = validate::bootstrap(observations, scheme, 1, 1, &mut out);
        assert!(result.is_err(), "{observations} {scheme:?}");
        assert_eq!(out, [usize::MAX; 4], "{observations} {scheme:?}");
    }
    let mut out = [0; 4];
    assert!(matches!(
        validate::bootstrap(0, Scheme::CircularBlock { block_length: 1 }, 1, 1, &mut out),
        Err(Error::TooFewObservations {
            required: 1,
            actual: 0,
            ..
        })
    ));
    assert!(matches!(
        validate::bootstrap(
            10,
            Scheme::CircularBlock { block_length: 11 },
            1,
            1,
            &mut out
        ),
        Err(Error::CountTooLarge {
            input: Input::BlockLength,
            max: 10,
            ..
        })
    ));
    assert!(matches!(
        validate::bootstrap(
            10,
            Scheme::Stationary {
                mean_block_length: 0.5
            },
            1,
            1,
            &mut out
        ),
        Err(Error::OutOfRange {
            input: Input::MeanBlockLength,
            ..
        })
    ));
}
