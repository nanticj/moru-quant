//! `stats::historical_tail_risk` against `tests/vectors/tail_risk.txt` (an
//! independent exact script from Acerbi and Tasche's definitions),
//! invariants and the error paths.

mod common;

use std::error::Error as StdError;

use common::rng::Rng;
use common::vectors;
use moru_quant::Error;
use moru_quant::stats::{self, ReturnKind, Returns};

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/tail_risk.txt");

/// Slack for comparisons between expected shortfalls and values at risk
/// of one series: sums of up to 250 returns of magnitude at most 0.05
/// round by less than `250·f64::EPSILON·0.05 ≈ 3e-15`.
const ROUNDING: f64 = 1e-14;

#[test]
fn test_historical_tail_risk_matches_vectors() -> TestResult {
    let tolerance = vectors::tolerance(VECTORS, "absolute", "expected shortfall")?;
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
        let risk = stats::historical_tail_risk(&Returns::new(values, ReturnKind::Log)?, tail)?;
        // The value at risk is one of the returns, negated: exact.
        assert_eq!(
            risk.value_at_risk().to_bits(),
            value_at_risk.to_bits(),
            "{name} {tail}: VaR {} vs {value_at_risk}",
            risk.value_at_risk()
        );
        assert!(
            (risk.expected_shortfall() - expected_shortfall).abs() <= tolerance,
            "{name} {tail}: ES {} vs {expected_shortfall}",
            risk.expected_shortfall()
        );
        checked += 1;
    }
    assert_eq!(checked, 70, "lines checked");
    Ok(())
}

/// A tail written as a decimal `k/n` counts `k` returns, although its
/// double is not `k/n` and `n·α` can round just below `k` (`0.29·100` to
/// `28.999 999 999 999 996`): the value at risk is the next return, sorted
/// index `k`, and the expected shortfall the mean of the `k` worst.
#[test]
fn test_historical_tail_risk_counts_a_decimal_tail() -> TestResult {
    let hundred: Vec<f64> = (1..=100).map(|i| -0.001 * f64::from(i)).collect();
    let twenty_two: Vec<f64> = (1..=22).map(|i| 0.01 * f64::from(i) - 0.1).collect();
    for (values, tail, k) in [
        (vec![0.03, -0.01, 0.02, -0.04, 0.0], 0.6, 3),
        (vec![0.01, -0.02, 0.03], 1.0 / 3.0, 1),
        (hundred.clone(), 0.29, 29),
        (hundred, 0.57, 57),
        (twenty_two, 15.0 / 22.0, 15),
    ] {
        let mut sorted = values.clone();
        sorted.sort_by(f64::total_cmp);
        let risk = stats::historical_tail_risk(&Returns::new(&values, ReturnKind::Log)?, tail)?;
        assert_eq!(
            risk.value_at_risk().to_bits(),
            (-sorted[k]).to_bits(),
            "{tail}"
        );
        let mean: f64 = sorted[..k].iter().sum::<f64>() / f64::from(u8::try_from(k)?);
        assert!((risk.expected_shortfall() + mean).abs() < 1e-15, "{tail}");
    }
    Ok(())
}

/// Expected shortfall is at least the value at risk, both fall as the
/// tail widens, and neither depends on the order of the returns.
#[test]
fn test_historical_tail_risk_invariants() -> TestResult {
    let mut rng = Rng::new(31);
    for trial in 0..20 {
        let n = 2 + trial * 13;
        let mut values: Vec<f64> = (0..n).map(|_| rng.uniform(-0.05, 0.05)).collect();
        let returns = Returns::new(&values, ReturnKind::Log)?;
        let mut previous: Option<(f64, f64)> = None;
        for tail in [0.001, 0.01, 0.05, 0.2, 0.5, 0.9] {
            let risk = stats::historical_tail_risk(&returns, tail)?;
            let (var, es) = (risk.value_at_risk(), risk.expected_shortfall());
            // ES averages returns at most the boundary one; its rounding,
            // a few `n·f64::EPSILON` of the tail's magnitude (0.05), stays
            // below `ROUNDING`.
            assert!(es >= var - ROUNDING, "n {n} α {tail}: ES {es} < VaR {var}");
            if let Some((last_var, last_es)) = previous {
                assert!(
                    var <= last_var && es <= last_es + ROUNDING,
                    "n {n} α {tail}"
                );
            }
            previous = Some((var, es));
        }
        let original = stats::historical_tail_risk(&returns, 0.05)?;
        values.reverse();
        let reversed = stats::historical_tail_risk(&Returns::new(&values, ReturnKind::Log)?, 0.05)?;
        assert_eq!(original, reversed);
    }
    Ok(())
}

#[test]
fn test_historical_tail_risk_rejects_bad_tails() -> TestResult {
    let returns = Returns::new(&[0.01, -0.02, 0.03], ReturnKind::Simple)?;
    for tail in [0.0, 1.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
        assert!(
            matches!(
                stats::historical_tail_risk(&returns, tail),
                Err(Error::ProbabilityOutOfRange { .. })
            ),
            "{tail}"
        );
    }
    Ok(())
}

/// A zero loss has one sign, and the smallest tail keeps only the worst
/// return.
#[test]
fn test_historical_tail_risk_edges() -> TestResult {
    // A tail of zero returns: −(0 + 0)/1.5 is −0, reported as 0.
    let zeros = Returns::new(&[0.0, 0.0, 0.01], ReturnKind::Simple)?;
    let risk = stats::historical_tail_risk(&zeros, 0.5)?;
    assert_eq!(risk.expected_shortfall().to_bits(), 0.0_f64.to_bits());
    assert_eq!(risk.value_at_risk().to_bits(), 0.0_f64.to_bits());
    // A tail just below 1: n·α rounds to n, which is not snapped, so the
    // value at risk is the best return, not past the end of the series.
    let pair = Returns::new(&[0.01, -0.02], ReturnKind::Simple)?;
    let risk = stats::historical_tail_risk(&pair, 1.0 - f64::EPSILON / 2.0)?;
    assert_eq!(risk.value_at_risk().to_bits(), (-0.01_f64).to_bits());
    // The smallest tail keeps only the worst return.
    let returns = Returns::new(&[0.01, -0.02, 0.03], ReturnKind::Simple)?;
    let risk = stats::historical_tail_risk(&returns, f64::from_bits(1))?;
    assert_eq!(risk.expected_shortfall().to_bits(), 0.02_f64.to_bits());
    assert_eq!(risk.value_at_risk().to_bits(), 0.02_f64.to_bits());
    Ok(())
}
