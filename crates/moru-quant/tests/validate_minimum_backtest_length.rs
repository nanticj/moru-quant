//! `validate::minimum_backtest_length` against its source's worked
//! examples, `tests/vectors/stats.py` (an independent decimal script), the
//! source's upper bound, its scaling and monotonicity, and its error paths.

use std::error::Error as StdError;

use moru_quant::math::elementary;
use moru_quant::validate;
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/stats.txt");

/// Relative tolerance against the script: twice the `5e-14` the expected
/// maximum Sharpe ratio meets (`tests/deflated_sharpe.rs`), since the
/// length is its square, with room for the division and the square.
const LENGTH_TOLERANCE: f64 = 1.2e-13;

/// Half a unit in the last place the source prints (two decimals).
const PRINTED_PRECISION: f64 = 5e-3;

#[test]
fn test_minimum_backtest_length_matches_reference_script() -> TestResult {
    let mut checked = 0;
    for line in VECTORS
        .lines()
        .filter(|l| l.starts_with("minimum_backtest_length "))
    {
        let f: Vec<&str> = line.split(' ').collect();
        let expected: f64 = f[3].parse()?;
        let actual = validate::minimum_backtest_length(f[1].parse()?, f[2].parse()?)?;
        let error = (actual - expected).abs();
        assert!(
            error <= LENGTH_TOLERANCE * expected.abs(),
            "{line}: {actual:e}, error {error:e}"
        );
        checked += 1;
    }
    assert_eq!(checked, 6);
    Ok(())
}

/// D. H. Bailey, J. M. Borwein, M. López de Prado, Q. J. Zhu,
/// "Pseudo-mathematics and financial charlatanism", *Notices of the AMS*
/// 61(5), 2014, as the authors' copy of 2014-04-01 numbers its pages
/// (<https://carmamaths.org/jon/backtest.pdf>, read 2026-12-13; the AMS
/// copy was not read):
/// - p. 9: ten trials over one year are expected to show a Sharpe ratio of
///   1.57, so 1.57 is the target ten trials reach in exactly one year;
/// - p. 11: with 5 years, no more than 45 configurations for a target of 1;
/// - p. 12: with 2 years, no more than 7.
#[test]
fn test_minimum_backtest_length_matches_its_source_examples() -> TestResult {
    let ten = validate::minimum_backtest_length(10, 1.0)?;
    assert!(
        (ten.sqrt() - 1.57).abs() <= PRINTED_PRECISION,
        "{}",
        ten.sqrt()
    );
    for (years, most) in [(5.0, 45), (2.0, 7)] {
        let within = validate::minimum_backtest_length(most, 1.0)?;
        let beyond = validate::minimum_backtest_length(most + 1, 1.0)?;
        assert!(
            within <= years && beyond > years,
            "{most}: {within}, {beyond}"
        );
    }
    Ok(())
}

#[test]
fn test_minimum_backtest_length_bound_scaling_and_monotonicity() -> TestResult {
    let mut previous = validate::minimum_backtest_length(1, 1.0)?;
    assert_eq!(
        previous.to_bits(),
        0.0_f64.to_bits(),
        "one trial needs no length"
    );
    for exponent in 1..=18 {
        let trials = 10_usize.pow(exponent / 2) * if exponent % 2 == 0 { 1 } else { 3 };
        let unit = validate::minimum_backtest_length(trials, 1.0)?;
        assert!(unit > previous, "{trials}: {unit} not above {previous}");
        // The source's upper bound, 2·ln N / E[maxₙ]² (p. 11).
        let bound = 2.0 * elementary::ln(f64::from(u32::try_from(trials)?));
        assert!(unit < bound, "{trials}: {unit} not below {bound}");
        // A target `t` asks for `1/t²` of the years of a target of 1.
        let target = 0.7;
        let scaled = validate::minimum_backtest_length(trials, target)? * target * target;
        assert!(
            (scaled - unit).abs() <= 8.0 * f64::EPSILON * unit,
            "{trials}: {scaled} vs {unit}"
        );
        previous = unit;
    }
    Ok(())
}

#[test]
fn test_minimum_backtest_length_rejects_bad_inputs() -> TestResult {
    assert!(matches!(
        validate::minimum_backtest_length(0, 1.0),
        Err(Error::CountTooSmall {
            input: Input::Trials,
            ..
        })
    ));
    for target in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let result = validate::minimum_backtest_length(10, target);
        assert!(
            matches!(
                result,
                Err(Error::NotPositive {
                    input: Input::TargetSharpe,
                    ..
                } | Error::NotFinite {
                    input: Input::TargetSharpe,
                    ..
                })
            ),
            "{result:?} for {target}"
        );
    }
    assert!(matches!(
        validate::minimum_backtest_length(10, 1e-160),
        Err(Error::Overflow { .. })
    ));
    assert!(matches!(
        validate::minimum_backtest_length(10, 1e160),
        Err(Error::Underflow { .. })
    ));
    // One trial needs no length whatever the target: zero is no underflow.
    assert_eq!(
        validate::minimum_backtest_length(1, 1e300)?.to_bits(),
        0.0_f64.to_bits()
    );
    Ok(())
}
