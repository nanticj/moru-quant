//! `stats::cornish_fisher_tail_risk` against
//! `tests/vectors/cornish_fisher.txt` (an independent script that
//! integrates the Edgeworth density numerically), the Gaussian limit, the
//! location-scale property and the error paths.

mod common;

use std::error::Error as StdError;

use common::vectors;
use moru_quant::Error;
use moru_quant::math::normal;
use moru_quant::stats::{self, ReturnKind, Returns};

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/cornish_fisher.txt");

/// Relative slack for identities between two computations of the same
/// value through different roundings.
const ROUNDING: f64 = 1e-13;

/// Relative tolerance against the Gaussian closed forms: the rounding of
/// `σ`, `Φ⁻¹(α)` and `φ(z)` (each within `1e-14` relative) and of the
/// moments of the series, with a margin. Also the absolute bound on the
/// series' excess kurtosis, whose rounding enters the closed forms the
/// same way.
const GAUSSIAN_TOLERANCE: f64 = 1e-12;

#[test]
fn test_cornish_fisher_tail_risk_matches_vectors() -> TestResult {
    let tolerance =
        vectors::tolerance(VECTORS, "relative", "value at risk and expected shortfall")?;
    let mut series: Option<(String, Vec<f64>)> = None;
    let mut checked = 0;
    for line in VECTORS.lines().filter(|l| !l.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        if fields[0] == "series" {
            let values = fields[2..]
                .iter()
                .map(|v| v.parse::<f64>())
                .collect::<Result<_, _>>()?;
            series = Some((fields[1].to_owned(), values));
            continue;
        }
        let (name, values) = series.as_ref().ok_or("a line before any series")?;
        if fields[0] != name {
            return Err(format!("line for {} after series {name}", fields[0]).into());
        }
        let tail: f64 = fields[1].parse()?;
        let value_at_risk: f64 = fields[2].parse()?;
        let expected_shortfall: f64 = fields[3].parse()?;
        let risk = stats::cornish_fisher_tail_risk(&Returns::new(values, ReturnKind::Log)?, tail)?;
        // A loss near zero is `−μ − σ·g` with its terms cancelling: its
        // error is relative to the returns' magnitude, not to the loss.
        let largest = values.iter().fold(0.0_f64, |m, r| m.max(r.abs()));
        for (what, actual, expected) in [
            ("VaR", risk.value_at_risk(), value_at_risk),
            ("ES", risk.expected_shortfall(), expected_shortfall),
        ] {
            assert!(
                (actual - expected).abs() <= tolerance * expected.abs().max(largest),
                "{name} {tail}: {what} {actual} vs {expected}"
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 35, "lines checked");
    Ok(())
}

/// A series with zero skewness and zero excess kurtosis gives the
/// Gaussian value at risk `−μ − σ·z` and expected shortfall
/// `−μ + σ·φ(z)/α` (Boudt, Peterson and Croux, eq. 7).
#[test]
fn test_cornish_fisher_tail_risk_is_gaussian_without_higher_moments() -> TestResult {
    // −c and c once each with four zeros: m₂ = 2c²/6 and m₄ = 2c⁴/6, so
    // s = 0 and m₄/m₂² = 3, k = 0. c = 0.015 with mean 0.002.
    let mean = 0.002;
    let c = 0.015;
    let values = [mean - c, mean, mean, mean, mean, mean + c];
    let returns = Returns::new(&values, ReturnKind::Log)?;
    assert!(stats::skewness(&returns)?.abs() < ROUNDING);
    assert!(stats::excess_kurtosis(&returns)?.abs() < GAUSSIAN_TOLERANCE);
    let sigma = c * (1.0_f64 / 3.0).sqrt();
    for tail in [0.01, 0.05, 0.1, 0.3] {
        let z = normal::inverse_cdf(tail)?;
        let risk = stats::cornish_fisher_tail_risk(&returns, tail)?;
        let var = -mean - sigma * z;
        let es = -mean + sigma * normal::pdf(z) / tail;
        assert!(
            (risk.value_at_risk() - var).abs() <= GAUSSIAN_TOLERANCE * var.abs(),
            "{tail}: VaR"
        );
        assert!(
            (risk.expected_shortfall() - es).abs() <= GAUSSIAN_TOLERANCE * es.abs(),
            "{tail}: ES"
        );
    }
    Ok(())
}

/// Shifting the returns by `c` lowers both losses by `c`; scaling them by
/// `λ > 0` scales the losses by `λ` (the location-scale form, eq. 9).
#[test]
fn test_cornish_fisher_tail_risk_is_location_scale() -> TestResult {
    let values = [0.02, -0.05, 0.01, -0.01, 0.03, -0.03, 0.0, 0.04, -0.02];
    let base = stats::cornish_fisher_tail_risk(&Returns::new(&values, ReturnKind::Log)?, 0.05)?;
    let shifted: Vec<f64> = values.iter().map(|r| r + 0.01).collect();
    let scaled: Vec<f64> = values.iter().map(|r| r * 4.0).collect();
    let shift = stats::cornish_fisher_tail_risk(&Returns::new(&shifted, ReturnKind::Log)?, 0.05)?;
    let scale = stats::cornish_fisher_tail_risk(&Returns::new(&scaled, ReturnKind::Log)?, 0.05)?;
    for (moved, expected) in [
        (shift.value_at_risk(), base.value_at_risk() - 0.01),
        (shift.expected_shortfall(), base.expected_shortfall() - 0.01),
        (scale.value_at_risk(), 4.0 * base.value_at_risk()),
        (scale.expected_shortfall(), 4.0 * base.expected_shortfall()),
    ] {
        assert!(
            (moved - expected).abs() <= ROUNDING * expected.abs(),
            "{moved} vs {expected}"
        );
    }
    Ok(())
}

/// Where the Edgeworth tail mean falls above the Cornish–Fisher quantile,
/// the expected shortfall is the value at risk (eq. 19's minimum); in
/// every case it is at least the value at risk.
#[test]
fn test_cornish_fisher_expected_shortfall_is_at_least_value_at_risk() -> TestResult {
    // Strong positive skew: the tail mean exceeds g at small tails.
    let mut values = vec![0.0; 40];
    for (i, v) in values.iter_mut().enumerate() {
        *v = 0.001 * f64::from(u8::try_from(i % 7)?) - 0.003;
    }
    values[0] = 0.2;
    let returns = Returns::new(&values, ReturnKind::Log)?;
    let mut equal = 0;
    for tail in [0.0001, 0.001, 0.01, 0.05, 0.2, 0.5, 0.9] {
        let risk = stats::cornish_fisher_tail_risk(&returns, tail)?;
        assert!(risk.expected_shortfall() >= risk.value_at_risk(), "{tail}");
        if risk.expected_shortfall().to_bits() == risk.value_at_risk().to_bits() {
            equal += 1;
        }
    }
    assert!(equal > 0, "no tail reached the minimum");
    Ok(())
}

#[test]
fn test_cornish_fisher_tail_risk_refuses_bad_inputs() -> TestResult {
    let returns = Returns::new(&[0.01, -0.02, 0.03], ReturnKind::Log)?;
    for tail in [0.0, 1.0, -0.1, 1.5, f64::NAN] {
        assert!(matches!(
            stats::cornish_fisher_tail_risk(&returns, tail),
            Err(Error::ProbabilityOutOfRange { .. })
        ));
    }
    let constant = Returns::new(&[0.01, 0.01, 0.01], ReturnKind::Log)?;
    assert!(matches!(
        stats::cornish_fisher_tail_risk(&constant, 0.05),
        Err(Error::ZeroDenominator { .. })
    ));
    Ok(())
}

/// A symmetric series with mean `+0` and excess kurtosis `27` at tail
/// `0.5`: `z = g = +0` and `E > 0`, so both losses are `−0 − σ·0`, which
/// is `−0` before the sign of a zero is fixed.
#[test]
fn test_cornish_fisher_tail_risk_gives_an_unsigned_zero() -> TestResult {
    let mut values = vec![0.0; 60];
    // After a leading zero: the mean sums offsets from the first value,
    // and these cancel exactly.
    values[1] = -0.01;
    values[2] = 0.01;
    let risk = stats::cornish_fisher_tail_risk(&Returns::new(&values, ReturnKind::Log)?, 0.5)?;
    assert_eq!(risk.value_at_risk().to_bits(), 0, "VaR");
    assert_eq!(risk.expected_shortfall().to_bits(), 0, "ES");
    Ok(())
}

/// Deviations near `1e-310` give a subnormal standard deviation, which has
/// lost precision.
#[test]
fn test_cornish_fisher_tail_risk_reports_an_underflowing_deviation() -> TestResult {
    let returns = Returns::new(&[0.0, 1e-310, 3e-310, -2e-310], ReturnKind::Log)?;
    assert!(matches!(
        stats::cornish_fisher_tail_risk(&returns, 0.05),
        Err(Error::Underflow { .. })
    ));
    Ok(())
}

/// A sub-normal tail is refused: `E` would divide a `φ(g)` that has lost
/// precision by it, a wrong value that is still finite. At `1e-322` the
/// Gaussian series below would be off by about `4e-4` (Inferred: the
/// Gaussian expected shortfall `σ·φ(z)/α` evaluated with a sub-normal
/// `φ(z)`).
#[test]
fn test_cornish_fisher_tail_risk_reports_an_underflowing_tail() -> TestResult {
    let values = [-0.013, 0.002, 0.002, 0.002, 0.002, 0.017];
    let returns = Returns::new(&values, ReturnKind::Log)?;
    assert!(stats::cornish_fisher_tail_risk(&returns, f64::MIN_POSITIVE).is_ok());
    for tail in [1e-322, 5e-324] {
        assert!(
            matches!(
                stats::cornish_fisher_tail_risk(&returns, tail),
                Err(Error::Underflow { quantity, .. }) if quantity.contains('α')
            ),
            "{tail}"
        );
    }
    Ok(())
}

/// At the smallest normal tail, `E` of this series is about `−1e284`,
/// finite, but `σ·E` with `σ ≈ 5e49` is not: the expected shortfall is
/// refused rather than returned as infinite.
#[test]
fn test_cornish_fisher_tail_risk_reports_an_overflowing_expected_shortfall() -> TestResult {
    let values: Vec<f64> = [
        -2.0, -3.0, -1.0, 3.0, 0.0, 0.0, 0.0, 0.0, -1.0, -2.0, 0.0, 1.0,
    ]
    .iter()
    .map(|r| r * stats::MAX_RETURN / 3.0)
    .collect();
    let returns = Returns::new(&values, ReturnKind::Log)?;
    let result = stats::cornish_fisher_tail_risk(&returns, f64::MIN_POSITIVE);
    assert!(
        matches!(
            result,
            Err(Error::Overflow { quantity, .. }) if quantity.contains("expected shortfall")
        ),
        "{result:?}"
    );
    Ok(())
}
