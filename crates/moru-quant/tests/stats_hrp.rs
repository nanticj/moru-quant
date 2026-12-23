//! `stats::hierarchical_risk_parity` against `tests/vectors/hrp.txt` (the
//! source's reference code, Appendix A.3, with scipy's single linkage), the
//! inverse-variance weights it gives a diagonal matrix (the source's
//! Appendix A.2), invariance to scale, and the error paths.

mod common;

use std::error::Error as StdError;

use common::rng::Rng;
use common::vectors;
use moru_quant::Error;
use moru_quant::stats::{self, CovarianceMatrix};

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/hrp.txt");

#[test]
fn test_hierarchical_risk_parity_matches_vectors() -> TestResult {
    let tolerance = vectors::tolerance(VECTORS, "absolute", "weights")?;
    let mut matrix: Option<(String, usize, Vec<f64>)> = None;
    let mut checked = 0;
    for line in VECTORS.lines().filter(|l| !l.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        if fields[0] == "matrix" {
            let values = fields[3..]
                .iter()
                .map(|v| v.parse::<f64>())
                .collect::<Result<_, _>>()?;
            matrix = Some((fields[1].to_owned(), fields[2].parse()?, values));
            continue;
        }
        let (name, k, values) = matrix.as_ref().ok_or("weights before any matrix")?;
        if fields[0] != name || fields[1] != "hierarchical_risk_parity" {
            return Err(format!("unexpected line {line}").into());
        }
        let mut weights = vec![0.0; *k];
        stats::hierarchical_risk_parity(&CovarianceMatrix::new(values, *k)?, &mut weights)?;
        assert_eq!(fields.len() - 2, *k, "{name}");
        for (i, (actual, expected)) in weights.iter().zip(&fields[2..]).enumerate() {
            let expected: f64 = expected.parse()?;
            assert!(
                (actual - expected).abs() <= tolerance,
                "{name} [{i}]: {actual} vs {expected}"
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 6, "lines checked");
    Ok(())
}

/// With a diagonal matrix every split gives each half its share of the
/// inverse variances, so the weights are the inverse-variance portfolio
/// (the source's Appendix A.2), whatever the clustering.
#[test]
fn test_hierarchical_risk_parity_of_diagonal_is_inverse_variance() -> TestResult {
    let mut rng = Rng::new(53);
    for k in 1..=17 {
        let variances: Vec<f64> = (0..k).map(|_| rng.uniform(0.001, 0.2)).collect();
        let mut matrix = vec![0.0; k * k];
        for (i, v) in variances.iter().enumerate() {
            matrix[i * k + i] = *v;
        }
        let mut weights = vec![0.0; k];
        stats::hierarchical_risk_parity(&CovarianceMatrix::new(&matrix, k)?, &mut weights)?;
        let total: f64 = variances.iter().map(|v| 1.0 / v).sum();
        for (w, v) in weights.iter().zip(&variances) {
            assert!(
                (w - 1.0 / v / total).abs() < 1e-14,
                "k {k}: {w} vs {}",
                1.0 / v / total
            );
        }
    }
    Ok(())
}

/// Positive weights summing to one for factor models with negative
/// loadings, and the same bits at power-of-two scales of the matrix.
#[test]
fn test_hierarchical_risk_parity_is_scale_free() -> TestResult {
    let mut rng = Rng::new(59);
    for k in [2, 3, 7, 16, 31] {
        let loadings: Vec<f64> = (0..k).map(|_| rng.uniform(-0.1, 0.2)).collect();
        let mut matrix = vec![0.0; k * k];
        for i in 0..k {
            for j in 0..k {
                matrix[i * k + j] = loadings[i.min(j)] * loadings[i.max(j)];
            }
            matrix[i * k + i] += rng.uniform(0.001, 0.02);
        }
        let mut reference = vec![0.0; k];
        stats::hierarchical_risk_parity(&CovarianceMatrix::new(&matrix, k)?, &mut reference)?;
        assert!(reference.iter().all(|&w| w > 0.0), "k {k}: {reference:?}");
        let total: f64 = reference.iter().sum();
        assert!((total - 1.0).abs() < 1e-14, "k {k}: Σw = {total}");
        // 2^-1000 and 2^300.
        for scale in [f64::from_bits(23 << 52), f64::from_bits(1323 << 52)] {
            let scaled: Vec<f64> = matrix.iter().map(|v| v * scale).collect();
            let mut weights = vec![0.0; k];
            stats::hierarchical_risk_parity(&CovarianceMatrix::new(&scaled, k)?, &mut weights)?;
            let bits = |w: &[f64]| w.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
            assert_eq!(bits(&weights), bits(&reference), "k {k} scale {scale:e}");
        }
    }
    Ok(())
}

/// Five assets with equal variances `v` and one correlation `0.5` between
/// every pair: all distances of distances tie. The documented rule merges
/// (0, 1) into 5, (2, 3) into 6, then (4, 5) into 7, before (4, 6) and
/// (5, 6), and (6, 7) last, so the order is `[2, 3, 4, 0, 1]`. The halves `{2, 3}` and
/// `{4, 0, 1}` have variances `0.75·v` and `v·(1 + 2·0.5)/3`, then `{4}` and
/// `{0, 1}` have `v` and `0.75·v`. Another tie rule gives another order and
/// other weights.
#[test]
fn test_hierarchical_risk_parity_breaks_ties_by_smallest_ids() -> TestResult {
    let mut matrix = [0.02; 25];
    for i in 0..5 {
        matrix[i * 5 + i] = 0.04;
    }
    let mut weights = [0.0; 5];
    stats::hierarchical_risk_parity(&CovarianceMatrix::new(&matrix, 5)?, &mut weights)?;
    let (pair, triple) = (0.75, 2.0 / 3.0);
    let first = triple / (pair + triple);
    let alone = (1.0 - first) * pair / (1.0 + pair);
    let rest = (1.0 - first - alone) / 2.0;
    let expected = [rest, rest, first / 2.0, first / 2.0, alone];
    for (w, e) in weights.iter().zip(expected) {
        assert!((w - e).abs() < 1e-15, "{weights:?} vs {expected:?}");
    }
    Ok(())
}

/// Assets 1 and 2 duplicate each other, their covariance rounded to
/// `1 + 2^-45` of their variance: the correlation is clamped to `1`, so
/// they merge first and asset 0 is split from them. Unclamped, the
/// distances are `NaN` and assets 0 and 1 merge first.
#[test]
fn test_hierarchical_risk_parity_clamps_rounded_correlations() -> TestResult {
    let over = 1.0 + f64::EPSILON * 128.0;
    let matrix = [1.0, 0.3, 0.3, 0.3, 1.0, over, 0.3, over, 1.0];
    let mut weights = [0.0; 3];
    stats::hierarchical_risk_parity(&CovarianceMatrix::new(&matrix, 3)?, &mut weights)?;
    // Order [0, 1, 2]: `{0}` against the pair, whose inverse-variance
    // portfolio (½, ½) has variance `(1 + over)/2`.
    let pair = (1.0 + over) / 2.0;
    let alone = pair / (1.0 + pair);
    let expected = [alone, (1.0 - alone) / 2.0, (1.0 - alone) / 2.0];
    for (w, e) in weights.iter().zip(expected) {
        assert!((w - e).abs() < 1e-15, "{weights:?} vs {expected:?}");
    }
    Ok(())
}

/// Each weight is accurate relative to its own size, also when variances
/// differ by many orders: for `diag(1, 1/r)` the weights are
/// `1/(1 + r)` and `r/(1 + r)`. Splitting as `1 − V₁/(V₁ + V₂)` would lose
/// the small weight's accuracy (relative error `9e-5` at `r = 1e12`) and
/// give it exactly zero at `r = 1e17`.
#[test]
fn test_hierarchical_risk_parity_small_weights_are_accurate() -> TestResult {
    for r in [1e4, 1e8, 1e12, 1e17, 1e30] {
        let matrix = [1.0, 0.0, 0.0, 1.0 / r];
        let mut weights = [0.0; 2];
        stats::hierarchical_risk_parity(&CovarianceMatrix::new(&matrix, 2)?, &mut weights)?;
        let small = 1.0 / (1.0 + r);
        assert!(
            ((weights[0] - small) / small).abs() < 1e-15,
            "r {r:e}: {weights:?}"
        );
        assert!(
            (weights[1] - r * small).abs() < 1e-15,
            "r {r:e}: {weights:?}"
        );
    }
    Ok(())
}

/// Variances just above the smallest normal `f64`, whose inverses sum past
/// `f64::MAX` for 17 assets unless the matrix is scaled first: the weights
/// are those of the same matrix at unit scale, bit for bit.
#[test]
fn test_hierarchical_risk_parity_scales_tiny_variances() -> TestResult {
    let k = 17;
    let mut rng = Rng::new(61);
    let mut unit = vec![0.0; k * k];
    for i in 0..k {
        unit[i * k + i] = rng.uniform(0.5, 1.0);
    }
    // 2^-1021: every variance stays normal, so the scaling is exact.
    let tiny: Vec<f64> = unit.iter().map(|v| v * f64::from_bits(2 << 52)).collect();
    let (mut expected, mut weights) = (vec![0.0; k], vec![0.0; k]);
    stats::hierarchical_risk_parity(&CovarianceMatrix::new(&unit, k)?, &mut expected)?;
    stats::hierarchical_risk_parity(&CovarianceMatrix::new(&tiny, k)?, &mut weights)?;
    let bits = |w: &[f64]| w.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&weights), bits(&expected));
    Ok(())
}

#[test]
fn test_hierarchical_risk_parity_rejects_bad_inputs() -> TestResult {
    let covariance = CovarianceMatrix::new(&[0.04, 0.0, 0.0, 0.09], 2)?;
    assert!(matches!(
        stats::hierarchical_risk_parity(&covariance, &mut [0.0; 3]),
        Err(Error::LengthMismatch {
            expected: 2,
            actual: 3,
            ..
        })
    ));
    // A variance that underflows when the matrix is scaled must not give
    // `NaN` weights as `Ok`.
    let spread = CovarianceMatrix::new(&[1e100, 0.0, 0.0, 1e-300], 2)?;
    let result = stats::hierarchical_risk_parity(&spread, &mut [0.0; 2]);
    assert!(
        matches!(result, Err(Error::NotPositiveSemidefinite)),
        "{result:?}"
    );
    // A correlation that rounds to `1 + 2^-45` (about `2.8e-14`) is taken
    // as `1`.
    let covariance = 1e-3 * (1.0 + f64::EPSILON * 128.0);
    let values = [1.0, covariance, covariance, 1e-6];
    stats::hierarchical_risk_parity(&CovarianceMatrix::new(&values, 2)?, &mut [0.0; 2])?;
    // A correlation of exactly −1 is accepted: positive semi-definite.
    let opposite = CovarianceMatrix::new(&[0.04, -0.06, -0.06, 0.09], 2)?;
    let mut weights = [0.0; 2];
    stats::hierarchical_risk_parity(&opposite, &mut weights)?;
    assert!((weights[0] - 0.09 / 0.13).abs() < 1e-15, "{weights:?}");
    Ok(())
}
