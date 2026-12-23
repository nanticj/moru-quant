//! `stats` covariance and correlation matrices against
//! `tests/vectors/covariance.txt` (an independent decimal script from each
//! source's formula), RiskMetrics' published Table 5.3, invariants and the
//! error paths.

mod common;

use std::error::Error as StdError;

use common::rng::Rng;
use common::vectors;
use moru_quant::stats::{self, CovarianceMatrix, ReturnKind, Returns};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/covariance.txt");

/// A matrix function of the module under test.
type Sample = fn(&[Returns<'_>], &mut [f64]) -> Result<(), Error>;

/// An exponentially weighted matrix function of the module under test.
type Weighted = fn(&[Returns<'_>], f64, &mut [f64]) -> Result<(), Error>;

/// The expected-value lines of one panel, each split into its fields after
/// the panel's name.
type Expected = Vec<Vec<&'static str>>;

/// One panel of the vector file.
struct Panel {
    name: String,
    assets: Vec<Vec<f64>>,
}

impl Panel {
    fn returns(&self) -> Result<Vec<Returns<'_>>, Error> {
        self.assets
            .iter()
            .map(|a| Returns::new(a, ReturnKind::Log))
            .collect()
    }
}

/// The panels and the expected-value lines of the vector file, which
/// follow their panel's `asset` lines.
fn panels() -> Result<Vec<(Panel, Expected)>, Box<dyn StdError>> {
    let mut out: Vec<(Panel, Expected)> = Vec::new();
    for line in VECTORS.lines().filter(|l| !l.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        if fields[0] == "asset" {
            let values = fields[2..]
                .iter()
                .map(|v| v.parse::<f64>())
                .collect::<Result<Vec<_>, _>>()?;
            match out.last_mut() {
                Some((panel, expected)) if panel.name == fields[1] && expected.is_empty() => {
                    panel.assets.push(values);
                }
                _ => out.push((
                    Panel {
                        name: fields[1].to_owned(),
                        assets: vec![values],
                    },
                    Vec::new(),
                )),
            }
            continue;
        }
        let (panel, expected) = out.last_mut().ok_or("expected values before any panel")?;
        if fields[0] != panel.name {
            return Err(format!("line for {} after panel {}", fields[0], panel.name).into());
        }
        expected.push(fields[1..].to_vec());
    }
    Ok(out)
}

/// Checks `actual` against the expected fields (`undefined` or `k²`
/// values): covariances relative to the largest expected magnitude,
/// correlations absolutely.
fn check(what: &str, actual: Result<Vec<f64>, Error>, expected: &[&str]) -> TestResult {
    if expected == ["undefined"] {
        return match actual {
            Err(Error::ZeroDenominator { .. }) => Ok(()),
            other => Err(format!("{what}: expected ZeroDenominator, got {other:?}").into()),
        };
    }
    let actual = actual.map_err(|e| format!("{what}: {e}"))?;
    let expected = expected
        .iter()
        .map(|v| v.parse::<f64>())
        .collect::<Result<Vec<_>, _>>()?;
    let (tolerance, scale) = if what.contains("correlation") {
        (vectors::tolerance(VECTORS, "absolute", "correlation")?, 1.0)
    } else {
        let largest = expected.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        (
            vectors::tolerance(VECTORS, "relative", "covariance")?,
            largest,
        )
    };
    assert_eq!(actual.len(), expected.len(), "{what}: length");
    for (index, (a, e)) in actual.iter().zip(&expected).enumerate() {
        assert!(
            (a - e).abs() <= tolerance * scale,
            "{what}[{index}]: {a} vs {e}"
        );
    }
    Ok(())
}

fn sample(function: Sample, assets: &[Returns<'_>]) -> Result<Vec<f64>, Error> {
    let mut out = vec![0.0; assets.len() * assets.len()];
    function(assets, &mut out).map(|()| out)
}

fn weighted(function: Weighted, assets: &[Returns<'_>], decay: f64) -> Result<Vec<f64>, Error> {
    let mut out = vec![0.0; assets.len() * assets.len()];
    function(assets, decay, &mut out).map(|()| out)
}

#[test]
fn test_covariance_matches_vectors() -> TestResult {
    let panels = panels()?;
    assert_eq!(panels.len(), 9, "panels read");
    for (panel, lines) in &panels {
        let assets = panel.returns()?;
        for fields in lines {
            if fields[0] == "ledoit_wolf" {
                check_ledoit_wolf(&panel.name, &assets, &fields[1..])?;
                continue;
            }
            let what = format!("{} {}", panel.name, fields[0]);
            let actual = match fields[0] {
                "covariance" => sample(stats::covariance, &assets),
                "correlation" => sample(stats::correlation, &assets),
                "ewma_covariance" => weighted(stats::ewma_covariance, &assets, fields[1].parse()?),
                "ewma_correlation" => {
                    weighted(stats::ewma_correlation, &assets, fields[1].parse()?)
                }
                other => return Err(format!("unknown statistic {other}").into()),
            };
            let values = if fields[0].starts_with("ewma") {
                &fields[2..]
            } else {
                &fields[1..]
            };
            check(&what, actual, values)?;
        }
    }
    Ok(())
}

/// Checks [`stats::ledoit_wolf`] against `<intensity> <k² values>`.
fn check_ledoit_wolf(name: &str, assets: &[Returns<'_>], expected: &[&str]) -> TestResult {
    let mut out = vec![0.0; assets.len() * assets.len()];
    let intensity = stats::ledoit_wolf(assets, &mut out)?;
    let reference: f64 = expected[0].parse()?;
    let tolerance = vectors::tolerance(VECTORS, "absolute", "intensity")?;
    assert!(
        (intensity - reference).abs() <= tolerance,
        "{name} intensity: {intensity} vs {reference}"
    );
    check(&format!("{name} ledoit_wolf"), Ok(out), &expected[1..])
}

/// RiskMetrics — Technical Document, 4th ed., 1996, §5.2.1, Table 5.3:
/// daily USD/DEM returns (%) from 1996-03-28 to 1996-04-24 and the
/// recursive variance (%²) with `λ = 0.94`, seeded with the first return
/// squared, each printed to three decimals.
#[expect(
    clippy::approx_constant,
    reason = "-0.318 is a return printed in the table, not 1/π"
)]
const TABLE_5_3_RETURNS: [f64; 20] = [
    0.633, 0.115, -0.459, 0.093, 0.176, -0.087, -0.142, 0.324, -0.943, -0.528, -0.107, -0.159,
    -0.445, 0.053, 0.152, -0.318, 0.424, -0.708, -0.105, -0.257,
];
const TABLE_5_3_VARIANCE: [f64; 20] = [
    0.401, 0.378, 0.368, 0.346, 0.327, 0.308, 0.291, 0.280, 0.316, 0.314, 0.296, 0.280, 0.275,
    0.258, 0.244, 0.236, 0.232, 0.248, 0.234, 0.224,
];

/// The table's three-decimal rounding of the variance (5e-4), plus most of
/// that of the returns it starts from, which can move the recursion by up
/// to 6e-4 if every return rounds the same way (largest difference 5.6e-4).
const TABLE_TOLERANCE: f64 = 1e-3;

#[test]
fn test_ewma_covariance_matches_riskmetrics_table_5_3() -> TestResult {
    for (t, &expected) in TABLE_5_3_VARIANCE.iter().enumerate().skip(1) {
        let returns = Returns::new(&TABLE_5_3_RETURNS[..=t], ReturnKind::Log)?;
        let variance = weighted(stats::ewma_covariance, &[returns], 0.94)?[0];
        assert!(
            (variance - expected).abs() < TABLE_TOLERANCE,
            "day {t}: {variance} vs {expected}"
        );
    }
    Ok(())
}

/// A panel of `k` series of `n` returns with a common factor.
fn random_panel(rng: &mut Rng, k: usize, n: usize) -> Vec<Vec<f64>> {
    let factor: Vec<f64> = (0..n).map(|_| rng.uniform(-0.02, 0.02)).collect();
    (0..k)
        .map(|i| {
            let loading = 1.0 - 0.5 * f64::from(u32::try_from(i).unwrap_or(0));
            factor
                .iter()
                .map(|f| loading * f + rng.uniform(-0.01, 0.01))
                .collect()
        })
        .collect()
}

#[test]
fn test_covariance_is_symmetric_and_positive_semidefinite() -> TestResult {
    let mut rng = Rng::new(7);
    for trial in 0..20 {
        let k = 2 + trial % 5;
        let data = random_panel(&mut rng, k, 3 + trial * 7);
        let assets = data
            .iter()
            .map(|a| Returns::new(a, ReturnKind::Log))
            .collect::<Result<Vec<_>, _>>()?;
        for matrix in [
            sample(stats::covariance, &assets)?,
            weighted(stats::ewma_covariance, &assets, 0.9)?,
        ] {
            let largest = matrix.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
            for i in 0..k {
                for j in 0..k {
                    assert_eq!(matrix[i * k + j].to_bits(), matrix[j * k + i].to_bits());
                }
            }
            for _ in 0..50 {
                let w: Vec<f64> = (0..k).map(|_| rng.uniform(-1.0, 1.0)).collect();
                let quadratic: f64 = (0..k)
                    .flat_map(|i| (0..k).map(move |j| (i, j)))
                    .map(|(i, j)| w[i] * matrix[i * k + j] * w[j])
                    .sum();
                assert!(quadratic >= -1e-14 * largest, "wᵀΣw = {quadratic}");
            }
        }
    }
    Ok(())
}

#[test]
fn test_correlation_ignores_scale_and_flips_with_sign() -> TestResult {
    let mut rng = Rng::new(11);
    let data = random_panel(&mut rng, 2, 40);
    let scaled: Vec<f64> = data[0].iter().map(|r| -3.0 * r).collect();
    let base = [
        Returns::new(&data[0], ReturnKind::Log)?,
        Returns::new(&data[1], ReturnKind::Log)?,
    ];
    let flipped = [Returns::new(&scaled, ReturnKind::Log)?, base[1]];
    for (function, decay) in [
        (None, 0.0),
        (Some(stats::ewma_correlation as Weighted), 0.94),
    ] {
        let (a, b) = match function {
            None => (
                sample(stats::correlation, &base)?,
                sample(stats::correlation, &flipped)?,
            ),
            Some(f) => (weighted(f, &base, decay)?, weighted(f, &flipped, decay)?),
        };
        assert!(a[1].abs() > 0.1, "the panel is correlated: {}", a[1]);
        assert!((a[1] + b[1]).abs() < 1e-15, "{} vs {}", a[1], b[1]);
        assert!(a[1].abs() <= 1.0);
    }
    Ok(())
}

#[test]
fn test_covariance_rejects_bad_panels() -> TestResult {
    let a = Returns::new(&[0.01, 0.02, 0.03], ReturnKind::Log)?;
    let b = Returns::new(&[0.01, 0.02], ReturnKind::Log)?;
    let mut out = [0.0; 4];
    assert!(matches!(
        stats::covariance(&[], &mut []),
        Err(Error::CountTooSmall {
            input: Input::Assets,
            value: 0,
            min: 1,
            ..
        })
    ));
    assert_eq!(
        stats::covariance(&[], &mut []).map_err(|error| error.to_string()),
        Err("number of assets must be at least 1, got 0; pass a larger count".to_owned())
    );
    assert!(matches!(
        stats::covariance(&[a, b], &mut out),
        Err(Error::LengthMismatch {
            expected: 3,
            actual: 2,
            ..
        })
    ));
    assert!(matches!(
        stats::correlation(&[a, a], &mut [0.0; 3]),
        Err(Error::LengthMismatch {
            expected: 4,
            actual: 3,
            ..
        })
    ));
    for decay in [-0.1, 1.1, f64::NAN] {
        let result = stats::ewma_covariance(&[a, a], decay, &mut out);
        assert!(
            matches!(
                result,
                Err(Error::OutOfRange {
                    input: Input::DecayFactor,
                    ..
                } | Error::NotFinite {
                    input: Input::DecayFactor,
                    ..
                })
            ),
            "{decay}: {result:?}"
        );
    }
    Ok(())
}

#[test]
fn test_correlation_rejects_a_subnormal_variance() -> TestResult {
    let tiny = [1e-160, -1e-160, 1e-160];
    let normal = [0.01, -0.02, 0.03];
    let assets = [
        Returns::new(&tiny, ReturnKind::Log)?,
        Returns::new(&normal, ReturnKind::Log)?,
    ];
    assert!(matches!(
        sample(stats::correlation, &assets),
        Err(Error::Underflow { .. })
    ));
    assert!(matches!(
        weighted(stats::ewma_correlation, &assets, 0.5),
        Err(Error::Underflow { .. })
    ));
    Ok(())
}

#[test]
fn test_covariance_matrix_pivots_on_the_largest_diagonal_entry() -> TestResult {
    // Positive semi-definite of rank 2: assets 0 and 2 are perfectly
    // correlated, asset 1 uncorrelated with both. After the first pivot
    // one remaining diagonal entry is 0 and the other 1; pivoting on the
    // 0 would stop the factorization with the 1 still left.
    let rank_two = [1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0];
    let matrix = CovarianceMatrix::new(&rank_two, 3)?;
    assert_eq!(matrix.values().as_ptr(), rank_two.as_ptr());
    assert_eq!(matrix.values().len(), rank_two.len());
    // Indefinite: the determinant is 1 − 0.25 − 0.25 − 0.3025 − 0.275 =
    // −0.0775. Its second pivot is 0.75, so dividing by the pivot (and not
    // multiplying) is what leaves a negative diagonal entry.
    let indefinite = [1.0, 0.5, 0.5, 0.5, 1.0, -0.55, 0.5, -0.55, 1.0];
    assert!(matches!(
        CovarianceMatrix::new(&indefinite, 3),
        Err(Error::NotPositiveSemidefinite)
    ));
    Ok(())
}

#[test]
fn test_covariance_matrix_breaks_pivot_ties_by_the_first_index() -> TestResult {
    // Regression pin, not a reference: a correlation matrix within about
    // 1e-12 of singular, where the rounding of the factorization decides
    // the test. It is accepted with ties broken toward the first index,
    // as `semidefinite` states, and refused with ties broken toward
    // the last; the pin keeps the decision the same on every build (R7).
    let boundary = [
        1.0,
        0.1298814453535988,
        -0.7392177431511842,
        0.1298814453535988,
        1.0,
        0.5717512549135476,
        -0.7392177431511842,
        0.5717512549135476,
        1.0,
    ];
    assert!(CovarianceMatrix::new(&boundary, 3).is_ok());
    Ok(())
}

#[test]
fn test_covariances_of_proportional_series_are_accepted() -> TestResult {
    // Returns of one magnitude round the same way in every product: a plain
    // sum over 200,000 of them takes the correlation 4.6e-12 past 1, beyond
    // the tolerance of the semi-definiteness check.
    let x: Vec<f64> = [0.01, -0.01].repeat(100_000);
    for multiple in [0.1, 0.7, 2.001, 3.0] {
        let y: Vec<f64> = x.iter().map(|r| r * multiple).collect();
        let assets = [
            Returns::new(&x, ReturnKind::Log)?,
            Returns::new(&y, ReturnKind::Log)?,
        ];
        let matrix = sample(stats::covariance, &assets)?;
        CovarianceMatrix::new(&matrix, 2).map_err(|e| format!("{multiple}: {e}"))?;
        let mut shrunk = [0.0; 4];
        stats::ledoit_wolf(&assets, &mut shrunk)?;
        CovarianceMatrix::new(&shrunk, 2).map_err(|e| format!("shrunk {multiple}: {e}"))?;
        // The largest decay `CovarianceMatrix` documents.
        let mut uneven = [x.clone(), y.clone()];
        for series in &mut uneven {
            series[0] *= 3.0;
        }
        let assets = [
            Returns::new(&uneven[0], ReturnKind::Log)?,
            Returns::new(&uneven[1], ReturnKind::Log)?,
        ];
        let matrix = weighted(stats::ewma_covariance, &assets, 0.9995)?;
        CovarianceMatrix::new(&matrix, 2).map_err(|e| format!("EWMA {multiple}: {e}"))?;
    }
    Ok(())
}
