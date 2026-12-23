//! `stats` allocation weights and `CovarianceMatrix` against
//! `tests/vectors/weights.txt` (an independent decimal script; ERC by
//! Newton's method), the defining property of equal risk contributions,
//! inverse volatility as ERC at equal correlations (a second method), and
//! the error paths.

mod common;

use std::error::Error as StdError;

use common::rng::Rng;
use common::vectors;
use moru_quant::stats::{
    self, CovarianceMatrix, DEFAULT_ERC_MAX_SWEEPS, MAX_COVARIANCE, ReturnKind, Returns,
};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/weights.txt");

/// Largest deviation of a normalized risk contribution from `1/k` the ERC
/// weights may show: the stopping tolerance plus the rounding of the
/// contributions computed here, a few `k·f64::EPSILON`.
const CONTRIBUTION_TOLERANCE: f64 = stats::ERC_TOLERANCE + 1e-13;

/// `ERC` against inverse volatility at equal correlations: both weight
/// vectors are accurate to `ERC_TOLERANCE` over the smallest relative
/// eigenvalue `1 − ρ` or `1 + (k − 1)·ρ`, at least `0.1` here, with a
/// margin of ten.
const SECOND_METHOD_TOLERANCE: f64 = 1e-10;

type Weights = fn(&CovarianceMatrix<'_>, &mut [f64]) -> Result<(), Error>;

/// ERC at the default sweep limit, with the signature of `Weights`.
fn erc(covariance: &CovarianceMatrix<'_>, out: &mut [f64]) -> Result<(), Error> {
    stats::equal_risk_contribution(covariance, DEFAULT_ERC_MAX_SWEEPS, out)
}

#[test]
fn test_weights_match_vectors() -> TestResult {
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
        if fields[0] != name {
            return Err(format!("line for {} after matrix {name}", fields[0]).into());
        }
        let function: Weights = match fields[1] {
            "inverse_volatility" => stats::inverse_volatility,
            "equal_risk_contribution" => erc,
            other => return Err(format!("unknown weights {other}").into()),
        };
        let covariance = CovarianceMatrix::new(values, *k)?;
        let mut weights = vec![0.0; *k];
        function(&covariance, &mut weights)?;
        for (i, (actual, expected)) in weights.iter().zip(&fields[2..]).enumerate() {
            let expected: f64 = expected.parse()?;
            assert!(
                (actual - expected).abs() <= tolerance,
                "{name} {} [{i}]: {actual} vs {expected}",
                fields[1]
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 14, "lines checked");
    Ok(())
}

/// A covariance matrix `B·Bᵀ + D` of `k` assets with `factors` factors,
/// some loadings negative, exactly symmetric.
fn factor_covariance(rng: &mut Rng, k: usize, factors: usize) -> Vec<f64> {
    let loadings: Vec<Vec<f64>> = (0..k)
        .map(|_| (0..factors).map(|_| rng.uniform(-0.05, 0.15)).collect())
        .collect();
    let mut matrix = vec![0.0; k * k];
    for i in 0..k {
        for j in i..k {
            let mut value: f64 = loadings[i]
                .iter()
                .zip(&loadings[j])
                .map(|(a, b)| a * b)
                .sum();
            if i == j {
                value += rng.uniform(0.0005, 0.01);
            }
            matrix[i * k + j] = value;
            matrix[j * k + i] = value;
        }
    }
    matrix
}

/// The normalized risk contributions `wᵢ·(Σw)ᵢ / wᵀΣw`.
fn contributions(matrix: &[f64], weights: &[f64]) -> Vec<f64> {
    let k = weights.len();
    let product: Vec<f64> = (0..k)
        .map(|i| (0..k).map(|j| matrix[i * k + j] * weights[j]).sum())
        .collect();
    let variance: f64 = weights.iter().zip(&product).map(|(w, p)| w * p).sum();
    weights
        .iter()
        .zip(&product)
        .map(|(w, p)| w * p / variance)
        .collect()
}

/// The defining property: positive weights summing to one, each asset's
/// share of the variance `1/k`; inverse-volatility weights are positive
/// and sum to one too.
#[test]
fn test_equal_risk_contribution_equalizes_contributions() -> TestResult {
    let mut rng = Rng::new(41);
    for trial in 0..30 {
        let k = 2 + trial;
        let matrix = factor_covariance(&mut rng, k, 1 + trial % 4);
        let covariance = CovarianceMatrix::new(&matrix, k)?;
        let budget = 1.0 / f64::from(u32::try_from(k)?);
        for function in [erc as Weights, stats::inverse_volatility] {
            let mut weights = vec![0.0; k];
            function(&covariance, &mut weights)?;
            assert!(weights.iter().all(|&w| w > 0.0), "k {k}: {weights:?}");
            let total: f64 = weights.iter().sum();
            assert!((total - 1.0).abs() < 1e-14, "k {k}: Σw = {total}");
        }
        let mut weights = vec![0.0; k];
        stats::equal_risk_contribution(&covariance, DEFAULT_ERC_MAX_SWEEPS, &mut weights)?;
        for (i, share) in contributions(&matrix, &weights).iter().enumerate() {
            assert!(
                (share - budget).abs() <= CONTRIBUTION_TOLERANCE,
                "k {k} asset {i}: {share} vs {budget}"
            );
        }
    }
    Ok(())
}

/// With one correlation `ρ` between every pair, ERC weights are the
/// inverse volatilities (their first-order conditions coincide): the two
/// functions agree for positive and negative `ρ`.
#[test]
fn test_equal_risk_contribution_is_inverse_volatility_at_equal_correlations() -> TestResult {
    let mut rng = Rng::new(43);
    for (k, rho) in [
        (2, 0.9),
        (3, -0.4),
        (5, 0.3),
        (8, 0.0),
        (12, -0.05),
        (20, 0.6),
    ] {
        let volatilities: Vec<f64> = (0..k).map(|_| rng.uniform(0.05, 0.5)).collect();
        let mut matrix = vec![0.0; k * k];
        for i in 0..k {
            for j in 0..k {
                let correlation = if i == j { 1.0 } else { rho };
                // Multiplied in one order for (i, j) and (j, i): symmetric.
                let (a, b) = (volatilities[i.min(j)], volatilities[i.max(j)]);
                matrix[i * k + j] = correlation * a * b;
            }
        }
        let covariance = CovarianceMatrix::new(&matrix, k)?;
        let (mut erc, mut inverse) = (vec![0.0; k], vec![0.0; k]);
        stats::equal_risk_contribution(&covariance, DEFAULT_ERC_MAX_SWEEPS, &mut erc)?;
        stats::inverse_volatility(&covariance, &mut inverse)?;
        for (a, b) in erc.iter().zip(&inverse) {
            assert!(
                (a - b).abs() <= SECOND_METHOD_TOLERANCE,
                "k {k} ρ {rho}: {a} vs {b}"
            );
        }
    }
    Ok(())
}

/// The matrices of the covariance estimators pass the checks, and their
/// ERC weights equalize contributions.
#[test]
fn test_estimated_covariances_are_accepted() -> TestResult {
    let mut rng = Rng::new(47);
    let data: Vec<Vec<f64>> = (0..6)
        .map(|_| (0..80).map(|_| rng.uniform(-0.03, 0.03)).collect())
        .collect();
    let assets = data
        .iter()
        .map(|a| Returns::new(a, ReturnKind::Log))
        .collect::<Result<Vec<_>, _>>()?;
    let mut matrix = vec![0.0; 36];
    stats::covariance(&assets, &mut matrix)?;
    CovarianceMatrix::new(&matrix, 6)?;
    stats::ewma_covariance(&assets, 0.94, &mut matrix)?;
    CovarianceMatrix::new(&matrix, 6)?;
    stats::ledoit_wolf(&assets, &mut matrix)?;
    let covariance = CovarianceMatrix::new(&matrix, 6)?;
    let mut weights = vec![0.0; 6];
    stats::equal_risk_contribution(&covariance, DEFAULT_ERC_MAX_SWEEPS, &mut weights)?;
    for share in contributions(&matrix, &weights) {
        assert!((share - 1.0 / 6.0).abs() <= CONTRIBUTION_TOLERANCE);
    }
    Ok(())
}

#[test]
fn test_covariance_matrix_rejects_bad_matrices() -> TestResult {
    assert!(matches!(
        CovarianceMatrix::new(&[], 0),
        Err(Error::CountTooSmall {
            input: Input::Assets,
            ..
        })
    ));
    assert!(matches!(
        CovarianceMatrix::new(&[0.04, 0.0, 0.0], 2),
        Err(Error::LengthMismatch {
            expected: 4,
            actual: 3,
            ..
        })
    ));
    for (values, index) in [
        ([0.04, f64::NAN, f64::NAN, 0.09], 1),
        ([0.04, 0.0, 0.0, f64::INFINITY], 3),
        ([0.04, 2.0 * MAX_COVARIANCE, 0.0, 0.09], 1),
        ([0.0, 0.0, 0.0, 0.09], 0),
        ([0.04, 0.0, 0.0, -0.09], 3),
        ([0.04, 0.0, 0.0, 1e-310], 3),
    ] {
        let result = CovarianceMatrix::new(&values, 2);
        assert!(
            matches!(
                result,
                Err(Error::InvalidElement {
                    input: Input::Covariance,
                    index: i,
                    ..
                }) if i == index
            ),
            "{values:?}: {result:?}"
        );
    }
    let skewed = [0.04, 0.01, 0.0, 0.01, 0.09, 0.02, 0.0, 0.03, 0.16];
    assert!(matches!(
        CovarianceMatrix::new(&skewed, 3),
        Err(Error::NotSymmetric {
            row: 1,
            column: 2,
            ..
        })
    ));
    // `0` and `−0` mirror each other.
    CovarianceMatrix::new(&[0.04, 0.0, -0.0, 0.09], 2)?;
    Ok(())
}

/// Matrices that are not positive semi-definite are refused once, at the
/// boundary: an indefinite pair, a matrix whose every equal-weight
/// sub-portfolio has positive variance (equal risk contribution's iterates
/// would reach a negative one), correlations all within `[−1, 1]` (they
/// would give hierarchical risk parity negative weights), and a 3 × 3 with
/// correlations `±0.9`. Singular semi-definite matrices are accepted: a
/// sample covariance of fewer observations than assets, a factor model
/// with no idiosyncratic variance, duplicated assets, at any scale.
#[test]
fn test_covariance_matrix_checks_semidefiniteness() -> TestResult {
    #[rustfmt::skip]
    let correlations = [
        1.0, 0.51, -0.92, 0.59, -0.36, -0.05, -0.17, 0.05,
        0.51, 1.0, -0.1, 0.44, 0.07, 0.36, 0.19, -0.33,
        -0.92, -0.1, 1.0, 0.07, -0.03, -0.79, -0.56, 0.02,
        0.59, 0.44, 0.07, 1.0, 0.74, -0.23, -0.18, 0.59,
        -0.36, 0.07, -0.03, 0.74, 1.0, 0.15, 0.11, -0.03,
        -0.05, 0.36, -0.79, -0.23, 0.15, 1.0, -0.06, 0.14,
        -0.17, 0.19, -0.56, -0.18, 0.11, -0.06, 1.0, -0.06,
        0.05, -0.33, 0.02, 0.59, -0.03, 0.14, -0.06, 1.0,
    ];
    let refused: [(&[f64], usize); 11] = [
        (&[1.0, -2.0, -2.0, 1.0], 2),
        (&[1.0, -1e10, 0.0, -1e10, 1.0, 0.0, 0.0, 0.0, 2e10 + 1.0], 3),
        (&correlations, 8),
        (&[1.0, 0.9, -0.9, 0.9, 1.0, 0.9, -0.9, 0.9, 1.0], 3),
        (&[1.0, 1.0 + 1.2e-12, 1.0 + 1.2e-12, 1.0], 2),
        // Indefinite at a tiny scale: the check is on the correlation scale.
        (&[1e-20, -2e-20, -2e-20, 1e-20], 2),
        // A correlation of 10 between two assets of far smaller variance
        // than the third.
        (&[1.0, 0.0, 0.0, 0.0, 1e-14, 1e-13, 0.0, 1e-13, 1e-14], 3),
        // Correlations near 1e400 overflow to infinity; a `NaN` pivot must
        // not end the factorization as success.
        (
            &[
                0.5e-300, 1e100, 1e100, 1e100, 1e-300, 1e-302, 1e100, 1e-302, 0.9e-300,
            ],
            3,
        ),
        (
            &[1.0, 1.0 + 1e-10, 0.0, 1.0 + 1e-10, 1.0, 0.0, 0.0, 0.0, 1.0],
            3,
        ),
        // A duplicated pair with a correlation of 1.5 to a third asset:
        // after the first pivot the excess is off the diagonal of the block.
        (&[1.0, 1.0, 1.0, 1.0, 1.0, 1.5, 1.0, 1.5, 1.0], 3),
        // Infinite correlations whose updates meet `∞·0` and `∞ − ∞`: a
        // `NaN` pivot must end the factorization as a failure.
        (
            &[
                1e-300, 1e100, 1e100, 0.0, 1e100, 1e-300, 0.0, 1e100, 1e100, 0.0, 1e-300, 0.0, 0.0,
                1e100, 0.0, 1.0,
            ],
            4,
        ),
    ];
    for (values, k) in refused {
        let result = CovarianceMatrix::new(values, k);
        assert!(
            matches!(result, Err(Error::NotPositiveSemidefinite)),
            "{values:?}: {result:?}"
        );
    }
    // Within `k·SEMIDEFINITE_TOLERANCE` = 2e-12: the `2 × 2` minor is
    // `−1.6e-12` (refused were the tolerance not times `k`), where
    // `1 + 1.2e-12` above gives `−2.4e-12`.
    CovarianceMatrix::new(&[1.0, 1.0 + 8e-13, 1.0 + 8e-13, 1.0], 2)?;
    // Duplicated assets first: the factorization must pivot past the zero
    // left by the duplicate.
    CovarianceMatrix::new(&[1.0, 1.0, 0.5, 1.0, 1.0, 0.5, 0.5, 0.5, 1.0], 3)?;
    // Rank-deficient at a huge scale.
    CovarianceMatrix::new(&[4e80, 2e80, 2e80, 1e80], 2)?;
    CovarianceMatrix::new(&[0.04, 0.06, 0.06, 0.09], 2)?;
    CovarianceMatrix::new(&[0.04, -0.06, -0.06, 0.09], 2)?;
    let mut rng = Rng::new(67);
    // 40 assets, 12 observations: rank 11.
    let data: Vec<Vec<f64>> = (0..40)
        .map(|_| (0..12).map(|_| rng.uniform(-0.03, 0.03)).collect())
        .collect();
    let assets = data
        .iter()
        .map(|a| Returns::new(a, ReturnKind::Log))
        .collect::<Result<Vec<_>, _>>()?;
    let mut matrix = vec![0.0; 1600];
    stats::covariance(&assets, &mut matrix)?;
    CovarianceMatrix::new(&matrix, 40)?;
    // Rank 2: `B·Bᵀ` with no idiosyncratic variance, some loadings negative.
    let loadings: Vec<[f64; 2]> = (0..30)
        .map(|_| [rng.uniform(0.05, 0.3), rng.uniform(-0.2, 0.2)])
        .collect();
    let mut factor = vec![0.0; 900];
    for i in 0..30 {
        for j in i..30 {
            let value = loadings[i][0] * loadings[j][0] + loadings[i][1] * loadings[j][1];
            factor[i * 30 + j] = value;
            factor[j * 30 + i] = value;
        }
    }
    CovarianceMatrix::new(&factor, 30)?;
    Ok(())
}

#[test]
fn test_weights_reject_bad_inputs() -> TestResult {
    let covariance = CovarianceMatrix::new(&[0.04, 0.0, 0.0, 0.09], 2)?;
    for function in [erc as Weights, stats::inverse_volatility] {
        assert!(matches!(
            function(&covariance, &mut [0.0; 3]),
            Err(Error::LengthMismatch {
                expected: 2,
                actual: 3,
                ..
            })
        ));
    }
    // Singular: the equal-weight portfolio of two assets at correlation −1
    // with equal variances has no variance.
    let singular = CovarianceMatrix::new(&[1.0, -1.0, -1.0, 1.0], 2)?;
    assert!(matches!(
        erc(&singular, &mut [0.0; 2]),
        Err(Error::NotPositiveSemidefinite)
    ));
    // Scaled to the larger, the smaller variance is subnormal.
    let apart = [1e50, 0.0, 0.0, 1e-265];
    assert!(matches!(
        erc(&CovarianceMatrix::new(&apart, 2)?, &mut [0.0; 2]),
        Err(Error::NotPositiveSemidefinite)
    ));
    Ok(())
}

/// The scale of the matrix does not change the weights: variances near
/// the subnormal range and entries near `MAX_COVARIANCE` give the weights
/// of the same matrix at unit scale, bit for bit (scaling by a power of two
/// is exact). Without the scaling, `1e-220` would give `NaN` weights as
/// `Ok`.
#[test]
fn test_equal_risk_contribution_is_scale_free() -> TestResult {
    let unit = [1.0, 0.6, 0.3, 0.6, 1.0, -0.2, 0.3, -0.2, 2.0];
    let mut reference = [0.0; 3];
    erc(&CovarianceMatrix::new(&unit, 3)?, &mut reference)?;
    // 2^-700, 2^-1000 and 2^300.
    for scale in [
        f64::from_bits(323 << 52),
        f64::from_bits(23 << 52),
        f64::from_bits(1323 << 52),
    ] {
        let scaled: Vec<f64> = unit.iter().map(|v| v * scale).collect();
        let mut weights = [0.0; 3];
        erc(&CovarianceMatrix::new(&scaled, 3)?, &mut weights)?;
        assert_eq!(
            weights.map(f64::to_bits),
            reference.map(f64::to_bits),
            "{scale:e}"
        );
    }
    for (values, k) in [(vec![1e-220], 1), (vec![1e-300, 0.0, 0.0, 1e-300], 2)] {
        let mut weights = vec![0.0; k];
        erc(&CovarianceMatrix::new(&values, k)?, &mut weights)?;
        for w in &weights {
            assert!(
                (w - 1.0 / f64::from(u32::try_from(k)?)).abs() <= stats::ERC_TOLERANCE,
                "{values:?}: {weights:?}"
            );
        }
    }
    Ok(())
}

/// 50 assets at correlation `0.99` and variance `1e100`: without scaling
/// the matrix, the update's denominator cancels to zero and gives `NaN`
/// and zero weights as `Ok`.
#[test]
fn test_equal_risk_contribution_handles_large_correlated_panels() -> TestResult {
    let k = 50;
    let mut matrix = vec![0.99e100; k * k];
    for i in 0..k {
        matrix[i * k + i] = 1e100;
    }
    let mut weights = vec![0.0; k];
    erc(&CovarianceMatrix::new(&matrix, k)?, &mut weights)?;
    for w in &weights {
        assert!((w - 0.02).abs() < 1e-12, "{weights:?}");
    }
    Ok(())
}

/// At the sweep limit the function reports the residual reached and never
/// returns the last iterate: one sweep is not enough for correlated
/// assets, and two assets at `ρ = −0.999` converge too slowly for the
/// default limit.
#[test]
fn test_equal_risk_contribution_reports_tolerance_not_reached() -> TestResult {
    let correlated =
        CovarianceMatrix::new(&[0.04, 0.03, 0.0, 0.03, 0.09, 0.01, 0.0, 0.01, 0.01], 3)?;
    let mut weights = [0.0; 3];
    let result = stats::equal_risk_contribution(&correlated, 1, &mut weights);
    let Err(Error::ToleranceNotReached {
        sweeps,
        residual,
        tolerance,
        ..
    }) = result
    else {
        return Err(format!("one sweep: {result:?}").into());
    };
    assert_eq!(sweeps, 1);
    assert!(residual > tolerance && residual.is_finite(), "{residual}");
    assert!(matches!(
        stats::equal_risk_contribution(&correlated, 0, &mut weights),
        Err(Error::ToleranceNotReached { sweeps: 0, .. })
    ));
    // The same matrix converges at the default limit.
    erc(&correlated, &mut weights)?;
    let (a, b) = (0.2, 0.3);
    let values = [a * a, -0.999 * a * b, -0.999 * a * b, b * b];
    let slow = CovarianceMatrix::new(&values, 2)?;
    let result = erc(&slow, &mut [0.0; 2]);
    assert!(
        matches!(
            result,
            Err(Error::ToleranceNotReached {
                sweeps: DEFAULT_ERC_MAX_SWEEPS,
                ..
            })
        ),
        "{result:?}"
    );
    Ok(())
}
