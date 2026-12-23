//! `stats::ledoit_wolf` invariants and error paths; its values against the
//! reference script are checked in `tests/stats_covariance.rs`.

mod common;

use std::error::Error as StdError;

use common::rng::Rng;
use moru_quant::stats::{self, ReturnKind, Returns};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

/// Relative tolerance of an identity between two computations of a
/// matrix: sums of up to 60 rounded products, a few `n·f64::EPSILON`.
const IDENTITY_TOLERANCE: f64 = 1e-13;

/// `k` series of `n` returns, each with its own scale, sharing a factor.
fn random_panel(rng: &mut Rng, k: usize, n: usize) -> Vec<Vec<f64>> {
    let factor: Vec<f64> = (0..n).map(|_| rng.uniform(-0.02, 0.02)).collect();
    (0..k)
        .map(|_| {
            let loading = rng.uniform(-1.0, 1.0);
            let scale = rng.log_uniform(0.002, 0.05);
            factor
                .iter()
                .map(|f| loading * f + rng.uniform(-scale, scale))
                .collect()
        })
        .collect()
}

fn returns(data: &[Vec<f64>]) -> Result<Vec<Returns<'_>>, Error> {
    data.iter()
        .map(|a| Returns::new(a, ReturnKind::Log))
        .collect()
}

/// The shrunk matrix is `δ·m·I + (1 − δ)·S`, with `S` the sample
/// covariance with divisor `n` and `m` its mean variance: checked entry by
/// entry against [`stats::covariance`], and positive definite, with
/// `wᵀΣw ≥ δ·m·|w|²` since `S` is positive semi-definite.
#[test]
fn test_ledoit_wolf_is_a_convex_combination_with_the_target() -> TestResult {
    let mut rng = Rng::new(23);
    for trial in 0..30 {
        let (k, n) = (1 + trial % 7, 2 + (trial * 5) % 60);
        let data = random_panel(&mut rng, k, n);
        let assets = returns(&data)?;
        let mut shrunk = vec![0.0; k * k];
        let mut sample = vec![0.0; k * k];
        let intensity = stats::ledoit_wolf(&assets, &mut shrunk)?;
        stats::covariance(&assets, &mut sample)?;
        assert!((0.0..=1.0).contains(&intensity), "δ = {intensity}");
        if k == 1 {
            assert!(
                intensity.abs() < f64::MIN_POSITIVE,
                "one asset: δ = {intensity}"
            );
        }

        let (count, dimension) = (f64::from(u32::try_from(n)?), f64::from(u32::try_from(k)?));
        let bessel = (count - 1.0) / count;
        let s: Vec<f64> = sample.iter().map(|v| v * bessel).collect();
        let m = (0..k).map(|i| s[i * k + i]).sum::<f64>() / dimension;
        let largest = s.iter().fold(0.0_f64, |a, v| a.max(v.abs()));
        for i in 0..k {
            for j in 0..k {
                let target = if i == j { m } else { 0.0 };
                let expected = intensity * target + (1.0 - intensity) * s[i * k + j];
                let actual = shrunk[i * k + j];
                assert!(
                    (actual - expected).abs() <= IDENTITY_TOLERANCE * largest,
                    "trial {trial} ({i}, {j}): {actual} vs {expected}"
                );
                assert_eq!(actual.to_bits(), shrunk[j * k + i].to_bits());
            }
        }
        for _ in 0..20 {
            let w: Vec<f64> = (0..k).map(|_| rng.uniform(-1.0, 1.0)).collect();
            let norm: f64 = w.iter().map(|x| x * x).sum();
            let quadratic: f64 = (0..k)
                .flat_map(|i| (0..k).map(move |j| (i, j)))
                .map(|(i, j)| w[i] * shrunk[i * k + j] * w[j])
                .sum();
            let floor = intensity * m * norm;
            assert!(
                quadratic >= floor - IDENTITY_TOLERANCE * largest * norm,
                "trial {trial}: wᵀΣw = {quadratic} < δ·m·|w|² = {floor}"
            );
        }
    }
    Ok(())
}

/// The smallest pivot of the Cholesky factorization of the `k × k`
/// matrix `a`, the pivots being the factor's squared diagonal: zero or
/// below for a singular matrix, at least its smallest eigenvalue for a
/// positive definite one.
fn smallest_pivot(a: &[f64], k: usize) -> f64 {
    let mut l = vec![0.0; k * k];
    let mut smallest = f64::INFINITY;
    for j in 0..k {
        let pivot = a[j * k + j] - (0..j).map(|p| l[j * k + p] * l[j * k + p]).sum::<f64>();
        smallest = smallest.min(pivot);
        if pivot <= 0.0 {
            return smallest;
        }
        l[j * k + j] = pivot.sqrt();
        for i in j + 1..k {
            let dot: f64 = (0..j).map(|p| l[i * k + p] * l[j * k + p]).sum();
            l[i * k + j] = (a[i * k + j] - dot) / l[j * k + j];
        }
    }
    smallest
}

/// The intensity does not depend on the returns' scale: the same panel at
/// `2^−900`, `2^−300`, `1` and `2^150` gives the same bits (the deviations
/// are scaled by a power of two, exactly), and at `1e-170`, where every
/// product of returns is below the `f64` range, the same value to
/// rounding; the matrix scales by the square, while it stays normal.
#[test]
fn test_ledoit_wolf_intensity_is_scale_free() -> TestResult {
    let mut rng = Rng::new(37);
    let base = random_panel(&mut rng, 3, 12);
    let reference = {
        let assets = returns(&base)?;
        let mut out = vec![0.0; 9];
        (stats::ledoit_wolf(&assets, &mut out)?, out)
    };
    assert!(
        reference.0 > 0.0 && reference.0 < 1.0,
        "δ = {}",
        reference.0
    );
    for (factor, exact) in [
        (f64::from_bits(123 << 52), true),  // 2^-900
        (f64::from_bits(723 << 52), true),  // 2^-300
        (f64::from_bits(1173 << 52), true), // 2^150
        (1e-170, false),
    ] {
        let scaled: Vec<Vec<f64>> = base
            .iter()
            .map(|a| a.iter().map(|r| r * factor).collect())
            .collect();
        let assets = returns(&scaled)?;
        let mut out = vec![0.0; 9];
        let intensity = stats::ledoit_wolf(&assets, &mut out)?;
        if exact {
            assert_eq!(intensity.to_bits(), reference.0.to_bits(), "{factor:e}");
        } else {
            assert!(
                (intensity - reference.0).abs() < 1e-13,
                "{factor:e}: {intensity}"
            );
        }
        let squared = factor * factor;
        if squared.is_normal() {
            for (a, b) in out.iter().zip(&reference.1) {
                assert!(
                    (a / squared - b).abs() <= 1e-13 * b.abs().max(1e-6),
                    "{factor:e}"
                );
            }
        }
    }
    Ok(())
}

/// More assets than returns: the sample covariance is singular (rank at
/// most `n − 1`), the shrunk one positive definite with every eigenvalue
/// at least `δ·m`.
#[test]
fn test_ledoit_wolf_shrinks_a_singular_sample() -> TestResult {
    let mut rng = Rng::new(29);
    let data = random_panel(&mut rng, 10, 4);
    let assets = returns(&data)?;
    let mut shrunk = vec![0.0; 100];
    let mut sample = vec![0.0; 100];
    let intensity = stats::ledoit_wolf(&assets, &mut shrunk)?;
    stats::covariance(&assets, &mut sample)?;
    let largest = sample.iter().fold(0.0_f64, |a, v| a.max(v.abs()));
    let mean_variance = (0..10).map(|i| sample[i * 10 + i]).sum::<f64>() * 0.75 / 10.0;
    assert!(
        smallest_pivot(&sample, 10) < 1e-12 * largest,
        "sample not singular"
    );
    assert!(intensity > 0.0, "δ = {intensity}");
    let pivot = smallest_pivot(&shrunk, 10);
    assert!(
        pivot >= intensity * mean_variance * (1.0 - 1e-9),
        "smallest pivot {pivot} below δ·m = {}",
        intensity * mean_variance
    );
    Ok(())
}

#[test]
fn test_ledoit_wolf_rejects_bad_panels() -> TestResult {
    assert!(matches!(
        stats::ledoit_wolf(&[], &mut []),
        Err(Error::CountTooSmall {
            input: Input::Assets,
            ..
        })
    ));
    let a = Returns::new(&[0.01, 0.02, 0.03], ReturnKind::Log)?;
    assert!(matches!(
        stats::ledoit_wolf(&[a, a], &mut [0.0; 3]),
        Err(Error::LengthMismatch {
            expected: 4,
            actual: 3,
            ..
        })
    ));
    // The largest deviation subnormal: the intensity has lost precision.
    let subnormal = Returns::new(&[1e-310, -1e-310, 0.0], ReturnKind::Log)?;
    assert!(matches!(
        stats::ledoit_wolf(&[subnormal, subnormal], &mut [0.0; 4]),
        Err(Error::Underflow { .. })
    ));
    // Normal returns one ulp apart: the deviations from the mean, not the
    // returns, are subnormal.
    let close_values = [1e-307, 1e-307_f64.next_up(), 1e-307];
    let close = Returns::new(&close_values, ReturnKind::Log)?;
    assert!(matches!(
        stats::ledoit_wolf(&[close, close], &mut [0.0; 4]),
        Err(Error::Underflow { .. })
    ));
    // Every return zero: S is m·I exactly, and δ = 0.
    let zero = Returns::new(&[0.0, 0.0, 0.0], ReturnKind::Log)?;
    assert!(stats::ledoit_wolf(&[zero, zero], &mut [0.0; 4])?.abs() < f64::MIN_POSITIVE);
    Ok(())
}

#[test]
fn test_ledoit_wolf_recognizes_a_scaled_identity() -> TestResult {
    // Orthogonal series of one magnitude (rows of a Hadamard matrix): the
    // computed sample covariance is m·I exactly, so δ = 0. With the first
    // four the means are exactly 0; a later one's can round away from it.
    let signs = |row: u32| (0..8_u32).map(move |t| (row & t).count_ones().is_multiple_of(2));
    for magnitude in [0.007, 0.01, 0.013, 0.017, 0.02, 0.03] {
        let data: Vec<Vec<f64>> = (1..5)
            .map(|row| {
                signs(row)
                    .map(|plus| if plus { magnitude } else { -magnitude })
                    .collect()
            })
            .collect();
        for k in 1..=4 {
            let assets = returns(&data[..k])?;
            let intensity = stats::ledoit_wolf(&assets, &mut vec![0.0; k * k])?;
            assert_eq!(
                intensity.to_bits(),
                0.0_f64.to_bits(),
                "{magnitude}, {k} assets: {intensity}"
            );
        }
    }
    Ok(())
}

#[test]
fn test_ledoit_wolf_reports_a_dispersion_that_underflows() -> TestResult {
    // Equal variances up to rounding and a covariance near 1e-170: S
    // differs from m·I, but its squared distance is below the `f64` range.
    let a = Returns::new(&[0.5, -0.5, 1e-170, -1e-170], ReturnKind::Log)?;
    let b = Returns::new(&[0.0, 0.0, 0.5, -0.5], ReturnKind::Log)?;
    assert!(matches!(
        stats::ledoit_wolf(&[a, b], &mut [0.0; 4]),
        Err(Error::Underflow { .. })
    ));
    Ok(())
}
