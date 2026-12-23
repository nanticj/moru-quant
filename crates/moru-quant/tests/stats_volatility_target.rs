//! `stats::volatility_target_leverage` against
//! `tests/vectors/volatility_target.txt` (exact rational EWMA variances),
//! closed forms at `λ = 0` and `λ = 1` and for returns of one magnitude,
//! the absence of look-ahead, invariance to scale, and the error paths.

mod common;

use std::error::Error as StdError;

use common::rng::Rng;
use common::vectors;
use moru_quant::stats::{self, ReturnKind, Returns, VolatilityTarget};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/volatility_target.txt");

/// Relative error the closed-form checks allow: the `1e-14` that
/// `volatility_target_leverage`'s documentation states.
const CLOSED_FORM: f64 = 1e-14;

fn config(decay: f64, target: f64, max_leverage: f64) -> VolatilityTarget {
    VolatilityTarget {
        decay,
        target,
        max_leverage,
    }
}

fn leverage(returns: &[f64], decay: f64, target: f64, cap: f64) -> Result<Vec<f64>, Error> {
    let returns = Returns::new(returns, ReturnKind::Log)?;
    let mut out = vec![0.0; returns.values().len()];
    stats::volatility_target_leverage(&returns, &config(decay, target, cap), &mut out)?;
    Ok(out)
}

#[test]
fn test_volatility_target_leverage_matches_vectors() -> TestResult {
    let tolerance = vectors::tolerance(VECTORS, "relative", "leverage")?;
    let mut checked = 0;
    for line in VECTORS.lines().filter(|l| !l.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        let name = fields[0];
        let (decay, target, cap): (f64, f64, f64) =
            (fields[1].parse()?, fields[2].parse()?, fields[3].parse()?);
        let split = fields
            .iter()
            .position(|f| *f == "leverage")
            .ok_or("no leverage")?;
        let returns = fields[5..split]
            .iter()
            .map(|v| v.parse::<f64>())
            .collect::<Result<Vec<_>, _>>()?;
        let expected = fields[split + 1..]
            .iter()
            .map(|v| v.parse::<f64>())
            .collect::<Result<Vec<_>, _>>()?;
        assert_eq!(returns.len(), expected.len(), "{name}");
        let actual = leverage(&returns, decay, target, cap)?;
        for (t, (a, e)) in actual.iter().zip(&expected).enumerate() {
            assert!((a - e).abs() <= tolerance * e, "{name} [{t}]: {a} vs {e}");
        }
        checked += 1;
    }
    assert_eq!(checked, 8, "lines checked");
    Ok(())
}

/// At `λ = 0` the volatility is the last return's magnitude, at `λ = 1`
/// the first's; returns of one magnitude `c` give `c` for every `λ`.
#[test]
fn test_volatility_target_leverage_closed_forms() -> TestResult {
    let mut rng = Rng::new(71);
    let returns: Vec<f64> = (0..40).map(|_| rng.uniform(-0.05, 0.05)).collect();
    let (target, cap) = (0.01, 1e6);
    for (t, l) in leverage(&returns, 0.0, target, cap)?.iter().enumerate() {
        let expected = target / returns[t].abs();
        assert!((l - expected).abs() <= CLOSED_FORM * expected, "λ 0 [{t}]");
    }
    let first = target / returns[0].abs();
    for (t, l) in leverage(&returns, 1.0, target, cap)?.iter().enumerate() {
        assert!((l - first).abs() <= CLOSED_FORM * first, "λ 1 [{t}]");
    }
    let alternating: Vec<f64> = (0..50)
        .map(|t| if t % 3 == 0 { 0.03 } else { -0.03 })
        .collect();
    for decay in [0.3, 0.94, 0.999] {
        for (t, l) in leverage(&alternating, decay, 0.012, 5.0)?
            .iter()
            .enumerate()
        {
            assert!((l - 0.4).abs() <= CLOSED_FORM * 0.4, "λ {decay} [{t}]: {l}");
        }
    }
    Ok(())
}

/// The leverage after return `t` depends on no later return: changing the
/// tail leaves the prefix bit for bit.
#[test]
fn test_volatility_target_leverage_has_no_look_ahead() -> TestResult {
    let mut rng = Rng::new(73);
    let mut returns: Vec<f64> = (0..30).map(|_| rng.uniform(-0.04, 0.04)).collect();
    let before = leverage(&returns, 0.94, 0.01, 3.0)?;
    for r in &mut returns[20..] {
        *r *= 7.0;
    }
    let after = leverage(&returns, 0.94, 0.01, 3.0)?;
    for t in 0..20 {
        assert_eq!(before[t].to_bits(), after[t].to_bits(), "[{t}]");
    }
    assert_ne!(before[25].to_bits(), after[25].to_bits());
    Ok(())
}

/// Returns and target scaled by the same power of two give the same bits,
/// down to returns whose squares would underflow unscaled.
#[test]
fn test_volatility_target_leverage_is_scale_free() -> TestResult {
    let mut rng = Rng::new(79);
    let returns: Vec<f64> = (0..30).map(|_| rng.uniform(-0.04, 0.04)).collect();
    let reference = leverage(&returns, 0.94, 0.01, 1e6)?;
    // 2^-600 and 2^100.
    for scale in [f64::from_bits(423 << 52), f64::from_bits(1123 << 52)] {
        let scaled: Vec<f64> = returns.iter().map(|r| r * scale).collect();
        let actual = leverage(&scaled, 0.94, 0.01 * scale, 1e6)?;
        let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&actual), bits(&reference), "{scale:e}");
    }
    Ok(())
}

/// The cap binds where the volatility is small, and where it is zero: all
/// zero returns, or leading zeros before the first non-zero return.
#[test]
fn test_volatility_target_leverage_caps() -> TestResult {
    assert_eq!(leverage(&[0.0, 0.0, 0.0], 0.94, 0.01, 2.5)?, vec![2.5; 3]);
    let out = leverage(&[0.0, 0.0, 0.02, 0.001], 0.5, 0.01, 2.5)?;
    assert_eq!(out[..2], [2.5, 2.5]);
    // The zeros seed the average: σ̂₂² = ½·0.02², σ̂₃² = ½·σ̂₂² + ½·0.001².
    let variance = 0.5 * 0.0004;
    for (t, variance) in [(2, variance), (3, 0.5 * variance + 0.5 * 0.000_001)] {
        let expected = 0.01 / f64::sqrt(variance);
        assert!(
            (out[t] - expected).abs() <= CLOSED_FORM * expected,
            "{out:?}"
        );
    }
    // With λ = 0 only the last return counts, a zero one after others too.
    let last = leverage(&[0.02, 0.0, 0.02], 0.0, 0.01, 10.0)?;
    assert_eq!(last[1].to_bits(), 10.0_f64.to_bits(), "{last:?}");
    let small = leverage(&[0.001, -0.001], 0.94, 0.01, 2.5)?;
    assert_eq!(small, vec![2.5; 2]);
    Ok(())
}

#[test]
fn test_volatility_target_leverage_rejects_bad_inputs() -> TestResult {
    let returns = Returns::new(&[0.01, -0.02, 0.015], ReturnKind::Log)?;
    assert!(matches!(
        stats::volatility_target_leverage(&returns, &config(0.94, 0.01, 2.0), &mut [0.0; 2]),
        Err(Error::LengthMismatch {
            expected: 3,
            actual: 2,
            ..
        })
    ));
    let check = |decay: f64, target: f64, cap: f64| {
        let mut out = [7.0; 3];
        let result =
            stats::volatility_target_leverage(&returns, &config(decay, target, cap), &mut out);
        assert_eq!(out, [7.0; 3], "out changed after an error");
        result
    };
    for (decay, input) in [(1.5, Input::DecayFactor), (-0.1, Input::DecayFactor)] {
        let result = check(decay, 0.01, 2.0);
        assert!(
            matches!(result, Err(Error::OutOfRange { input: i, .. }) if i == input),
            "{result:?}"
        );
    }
    for (decay, target, cap, input) in [
        (f64::NAN, 0.01, 2.0, Input::DecayFactor),
        (0.94, f64::INFINITY, 2.0, Input::TargetVolatility),
        (0.94, 0.01, f64::NAN, Input::MaxLeverage),
    ] {
        let result = check(decay, target, cap);
        assert!(
            matches!(result, Err(Error::NotFinite { input: i, .. }) if i == input),
            "{result:?}"
        );
    }
    for (target, cap, input) in [
        (0.0, 2.0, Input::TargetVolatility),
        (-0.01, 2.0, Input::TargetVolatility),
        (0.01, 0.0, Input::MaxLeverage),
    ] {
        let result = check(0.94, target, cap);
        assert!(
            matches!(result, Err(Error::NotPositive { input: i, .. }) if i == input),
            "{result:?}"
        );
    }
    // A return whose square is lost against a later, far larger one is an
    // underflow, not the cap chosen through the later return.
    let mixed = Returns::new(&[1e-130, 1e40], ReturnKind::Log)?;
    let mut out = [7.0; 2];
    let result = stats::volatility_target_leverage(&mixed, &config(0.94, 1e-130, 5.0), &mut out);
    assert!(matches!(result, Err(Error::Underflow { .. })), "{result:?}");
    assert_eq!(out, [7.0; 2]);
    // A target that scaled to the largest return leaves the normal range is
    // an underflow, not a leverage computed from a subnormal: here the
    // exact leverage 1e-180 would come out 4.9e-5 off.
    let wide = Returns::new(&[1e50, 1e-90], ReturnKind::Log)?;
    let result = stats::volatility_target_leverage(&wide, &config(0.0, 1e-270, 1.0), &mut out);
    assert!(
        matches!(result, Err(Error::Underflow { quantity, .. }) if quantity.starts_with("σ*")),
        "{result:?}"
    );
    assert_eq!(out, [7.0; 2]);
    // The same return before a moderate one keeps its leverage.
    assert!((leverage(&[1e-130, 0.01], 0.94, 1e-130, 5.0)?[0] - 1.0).abs() <= CLOSED_FORM);
    Ok(())
}
