//! `stats` against `tests/vectors/stats.txt` (an independent decimal script
//! from each source's formula), its closed forms, invariants and the error
//! paths.

use std::error::Error as StdError;

use moru_quant::stats::{self, MAX_RETURN, ReturnKind, Returns, SharpeEstimate, Trials};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/stats.txt");

/// Tolerance of each statistic against the script, unless its test says
/// otherwise, relative to the statistic's natural scale (the largest return
/// for the mean and the standard deviation, `max(|value|, 1)` otherwise):
/// the sums carry about `n·f64::EPSILON`, below `5e-13` for the 2,000
/// returns of the longest series.
const STATS_TOLERANCE: f64 = 1e-12;

/// Absolute tolerance of a probabilistic Sharpe ratio: the error of its
/// argument times `Φ′ ≤ 0.4`, plus `Φ`'s own relative `1e-14`.
const PSR_TOLERANCE: f64 = 1e-12;

/// One series of the vector file and its expected statistics.
struct Case {
    name: String,
    kind: ReturnKind,
    values: Vec<f64>,
    expected: Vec<(String, Option<f64>)>,
}

fn cases() -> Result<Vec<Case>, Box<dyn StdError>> {
    let mut cases: Vec<Case> = Vec::new();
    // `expected_maximum_sharpe` lines belong to `tests/deflated_sharpe.rs`,
    // `minimum_backtest_length` lines to
    // `tests/validate_minimum_backtest_length.rs`.
    for line in VECTORS.lines().filter(|l| {
        !l.starts_with('#')
            && !l.starts_with("expected_maximum_sharpe ")
            && !l.starts_with("minimum_backtest_length ")
    }) {
        let fields: Vec<&str> = line.split(' ').collect();
        if fields[0] == "series" {
            let kind = match fields[2] {
                "simple" => ReturnKind::Simple,
                "log" => ReturnKind::Log,
                other => return Err(format!("unknown kind {other}").into()),
            };
            let values = fields[3..]
                .iter()
                .map(|v| v.parse::<f64>())
                .collect::<Result<_, _>>()?;
            cases.push(Case {
                name: fields[1].to_owned(),
                kind,
                values,
                expected: Vec::new(),
            });
            continue;
        }
        let case = cases.last_mut().ok_or("statistic before any series")?;
        if case.name != fields[0] {
            return Err(format!("statistic of {} under {}", fields[0], case.name).into());
        }
        let (value, statistic) = fields[1..].split_last().ok_or("empty line")?;
        let value = match *value {
            "undefined" => None,
            v => Some(v.parse::<f64>()?),
        };
        case.expected.push((statistic.join(" "), value));
    }
    Ok(cases)
}

/// `actual` against `expected` within `tolerance·scale`.
fn check(what: &str, actual: f64, expected: f64, tolerance: f64, scale: f64) -> TestResult {
    let error = (actual - expected).abs();
    if error <= tolerance * scale {
        Ok(())
    } else {
        Err(format!("{what}: {actual:e}, expected {expected:e}, error {error:e}").into())
    }
}

/// The value a statistic returned, or `None` for the error a zero
/// denominator gives.
fn defined(result: Result<f64, Error>) -> Result<Option<f64>, Error> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(Error::ZeroDenominator { .. }) => Ok(None),
        Err(other) => Err(other),
    }
}

fn computed(returns: &Returns<'_>, statistic: &str) -> Result<Option<f64>, Box<dyn StdError>> {
    let words: Vec<&str> = statistic.split(' ').collect();
    let value = match words[..] {
        ["mean"] => Some(stats::mean(returns)),
        ["std_dev"] => Some(stats::std_dev(returns)),
        ["skewness"] => defined(stats::skewness(returns))?,
        ["excess_kurtosis"] => defined(stats::excess_kurtosis(returns))?,
        ["sharpe_ratio"] => defined(stats::sharpe_ratio(returns))?,
        ["probabilistic_sharpe_ratio", benchmark] => defined(stats::probabilistic_sharpe_ratio(
            returns,
            benchmark.parse()?,
        ))?,
        ["deflated_sharpe_ratio", trials, variance] => {
            let trials = Trials::new(trials.parse()?, variance.parse()?)?;
            defined(
                SharpeEstimate::of(returns)
                    .and_then(|estimate| stats::deflated_sharpe_ratio(&estimate, &trials)),
            )?
        }
        ["sortino_ratio"] => defined(stats::sortino_ratio(returns))?,
        ["max_drawdown"] => Some(stats::drawdown(returns).max),
        ["max_drawdown_duration"] => Some(f64::from(u32::try_from(
            stats::drawdown(returns).max_duration,
        )?)),
        ["calmar_ratio", periods] => defined(stats::calmar_ratio(returns, periods.parse()?))?,
        ["hit_rate"] => Some(stats::hit_rate(returns)),
        _ => return Err(format!("unknown statistic {statistic}").into()),
    };
    Ok(value)
}

#[test]
fn test_stats_match_reference_script() -> TestResult {
    let cases = cases()?;
    assert!(cases.len() >= 8, "only {} series", cases.len());
    for case in &cases {
        let returns = Returns::new(&case.values, case.kind)?;
        let largest = case.values.iter().fold(0.0_f64, |m, r| m.max(r.abs()));
        for (statistic, expected) in &case.expected {
            let what = format!("{} {statistic}", case.name);
            let actual = computed(&returns, statistic)?;
            match (actual, *expected) {
                (None, None) => {}
                (Some(a), Some(e)) => {
                    let (tolerance, scale) = match statistic.split(' ').next() {
                        Some("mean" | "std_dev") => (STATS_TOLERANCE, largest),
                        Some("probabilistic_sharpe_ratio" | "deflated_sharpe_ratio") => {
                            (PSR_TOLERANCE, 1.0)
                        }
                        Some("max_drawdown_duration") => (0.0, 1.0),
                        Some("hit_rate") => (f64::EPSILON, 1.0),
                        _ => (STATS_TOLERANCE, e.abs().max(1.0)),
                    };
                    check(&what, a, e, tolerance, scale)?;
                }
                _ => return Err(format!("{what}: got {actual:?}, expected {expected:?}").into()),
            }
        }
    }
    Ok(())
}

#[test]
fn test_returns_rejects_invalid_series() -> TestResult {
    assert!(matches!(
        Returns::new(&[0.01], ReturnKind::Log),
        Err(Error::TooFewObservations {
            required: 2,
            actual: 1,
            ..
        })
    ));
    // Too short is reported before an invalid value.
    assert!(matches!(
        Returns::new(&[f64::NAN], ReturnKind::Log),
        Err(Error::TooFewObservations { .. })
    ));
    let next_above = f64::from_bits(MAX_RETURN.to_bits() + 1);
    for (values, kind, index) in [
        (vec![0.01, f64::NAN, f64::NAN], ReturnKind::Log, 1),
        (vec![f64::INFINITY, 0.0], ReturnKind::Log, 0),
        (vec![0.0, f64::NEG_INFINITY], ReturnKind::Simple, 1),
        (
            vec![0.0, 0.1, -1.000_000_000_000_000_2],
            ReturnKind::Simple,
            2,
        ),
        (vec![0.0, next_above], ReturnKind::Log, 1),
        (vec![-next_above, 0.0], ReturnKind::Log, 0),
        (vec![0.0, next_above], ReturnKind::Simple, 1),
    ] {
        match Returns::new(&values, kind) {
            Err(Error::InvalidReturn { index: i, .. }) => assert_eq!(i, index, "{values:?}"),
            other => return Err(format!("{values:?}: {other:?}").into()),
        }
    }
    // The bounds themselves are accepted.
    for (values, kind) in [
        (vec![-1.0, MAX_RETURN], ReturnKind::Simple),
        (vec![-MAX_RETURN, MAX_RETURN], ReturnKind::Log),
    ] {
        assert!(Returns::new(&values, kind).is_ok(), "{values:?}");
    }
    Ok(())
}

#[test]
fn test_stats_at_the_return_bounds_are_finite() -> TestResult {
    let values = [-MAX_RETURN, MAX_RETURN, 0.0, MAX_RETURN];
    let returns = Returns::new(&values, ReturnKind::Log)?;
    for value in [
        stats::mean(&returns),
        stats::std_dev(&returns),
        stats::skewness(&returns)?,
        stats::excess_kurtosis(&returns)?,
        stats::sharpe_ratio(&returns)?,
        stats::sortino_ratio(&returns)?,
        stats::probabilistic_sharpe_ratio(&returns, 0.0)?,
    ] {
        assert!(value.is_finite(), "{value}");
    }
    // Deviations far below the square root of the smallest normal f64
    // still give a positive standard deviation, not a zero denominator.
    let tiny = [1e-300, 2e-300, 1e-300];
    let returns = Returns::new(&tiny, ReturnKind::Log)?;
    check(
        "tiny std_dev",
        stats::std_dev(&returns),
        5.773_502_691_896_258e-301,
        1e-15,
        1e-300,
    )?;
    assert!(stats::sharpe_ratio(&returns)?.is_finite());
    Ok(())
}

#[test]
fn test_drawdown_is_zero_for_non_decreasing_equity() -> TestResult {
    for (values, kind) in [
        (vec![0.0, 0.01, 0.0, 0.2, 1e-300], ReturnKind::Simple),
        (vec![0.0, 0.0], ReturnKind::Log),
        (vec![5.0, 0.0, 1e-17], ReturnKind::Log),
    ] {
        let returns = Returns::new(&values, kind)?;
        let drawdown = stats::drawdown(&returns);
        assert_eq!(drawdown.max.to_bits(), 0.0_f64.to_bits(), "{values:?}");
        assert_eq!(drawdown.max_duration, 0, "{values:?}");
        assert!(matches!(
            stats::calmar_ratio(&returns, 12.0),
            Err(Error::ZeroDenominator { .. })
        ));
    }
    Ok(())
}

#[test]
fn test_drawdown_of_a_total_loss_is_one() -> TestResult {
    let returns = Returns::new(&[0.5, -1.0, 2.0, 0.1], ReturnKind::Simple)?;
    let drawdown = stats::drawdown(&returns);
    check("max", drawdown.max, 1.0, f64::EPSILON, 1.0)?;
    assert_eq!(drawdown.max_duration, 3);
    // Equity is gone, so the compound annual growth is −100 %.
    check(
        "calmar",
        stats::calmar_ratio(&returns, 4.0)?,
        -1.0,
        f64::EPSILON,
        1.0,
    )?;
    Ok(())
}

#[test]
fn test_drawdown_duration_counts_the_longest_run() -> TestResult {
    // Log equity 0.1, 0, −0.1, 0.2 (peak), 0.1, 0.2 (peak again): runs of
    // 2 and 1.
    let values = [0.1, -0.1, -0.1, 0.3, -0.1, 0.1];
    let returns = Returns::new(&values, ReturnKind::Log)?;
    assert_eq!(stats::drawdown(&returns).max_duration, 2);
    // A first loss starts a run from the initial equity of 1.
    let returns = Returns::new(&[-0.1, -0.1, -0.1], ReturnKind::Log)?;
    assert_eq!(stats::drawdown(&returns).max_duration, 3);
    Ok(())
}

#[test]
fn test_probabilistic_sharpe_ratio_falls_as_the_benchmark_rises() -> TestResult {
    let values = [0.012, -0.007, 0.004, 0.019, -0.011, 0.002, -0.003, 0.008];
    let returns = Returns::new(&values, ReturnKind::Log)?;
    let sharpe = stats::sharpe_ratio(&returns)?;
    check(
        "PSR at its own Sharpe ratio",
        stats::probabilistic_sharpe_ratio(&returns, sharpe)?,
        0.5,
        f64::EPSILON,
        1.0,
    )?;
    let mut previous = 1.0;
    for step in -10..=10 {
        let psr = stats::probabilistic_sharpe_ratio(&returns, sharpe + f64::from(step) * 0.05)?;
        assert!(psr < previous, "step {step}: {psr} after {previous}");
        previous = psr;
    }
    assert!(matches!(
        stats::probabilistic_sharpe_ratio(&returns, f64::NAN),
        Err(Error::NotFinite {
            input: Input::BenchmarkSharpe,
            ..
        })
    ));
    Ok(())
}

#[test]
fn test_annualize_scales_and_reports_errors() -> TestResult {
    check(
        "mean",
        stats::annualize_mean(-0.001, 252.0)?,
        -0.252,
        1e-16,
        1.0,
    )?;
    check(
        "ratio",
        stats::annualize_ratio(-0.1, 4.0)?,
        -0.2,
        1e-16,
        1.0,
    )?;
    assert!(matches!(
        stats::annualize_mean(f64::NAN, 252.0),
        Err(Error::NotFinite {
            input: Input::MeanReturn,
            ..
        })
    ));
    assert!(matches!(
        stats::annualize_ratio(f64::INFINITY, 252.0),
        Err(Error::NotFinite {
            input: Input::Ratio,
            ..
        })
    ));
    for periods in [0.0, -1.0] {
        assert!(matches!(
            stats::annualize_ratio(0.1, periods),
            Err(Error::NotPositive {
                input: Input::PeriodsPerYear,
                ..
            })
        ));
    }
    assert!(matches!(
        stats::annualize_mean(1e300, 1e10),
        Err(Error::Overflow { .. })
    ));
    assert!(matches!(
        stats::annualize_mean(-1e-310, 0.5),
        Err(Error::Underflow { .. })
    ));
    assert!(matches!(
        stats::annualize_ratio(1e-300, 1e-20),
        Err(Error::Underflow { .. })
    ));
    // Zero stays zero.
    check("zero", stats::annualize_ratio(0.0, 1e-300)?, 0.0, 0.0, 1.0)?;
    Ok(())
}

#[test]
fn test_ratios_report_denominators_below_the_normal_range() -> TestResult {
    let is_underflow = |r: Result<f64, Error>| matches!(r, Err(Error::Underflow { .. }));
    // Deviations of one subnormal: the standard deviation underflows.
    let mut values = vec![0.0; 1000];
    values[0] = 5e-324;
    let returns = Returns::new(&values, ReturnKind::Log)?;
    assert!(is_underflow(stats::sharpe_ratio(&returns)));
    assert!(is_underflow(stats::probabilistic_sharpe_ratio(
        &returns, 0.0
    )));
    // One subnormal loss: the downside deviation underflows.
    let mut values = vec![1e-300; 1000];
    values[0] = -5e-324;
    let returns = Returns::new(&values, ReturnKind::Log)?;
    assert!(is_underflow(stats::sortino_ratio(&returns)));
    // A drawdown below the normal range.
    let returns = Returns::new(&[-1e-310, 50.0], ReturnKind::Log)?;
    assert!(is_underflow(stats::calmar_ratio(&returns, 12.0)));
    // A normal but tiny drawdown under a large growth: the ratio overflows.
    let returns = Returns::new(&[-1e-300, 50.0], ReturnKind::Log)?;
    assert!(matches!(
        stats::calmar_ratio(&returns, 12.0),
        Err(Error::Overflow { .. })
    ));
    Ok(())
}

#[test]
fn test_calmar_ratio_reports_overflow_and_bad_periods() -> TestResult {
    let returns = Returns::new(&[700.0, -1.0, 700.0], ReturnKind::Log)?;
    assert!(matches!(
        stats::calmar_ratio(&returns, 1e6),
        Err(Error::Overflow { .. })
    ));
    assert!(matches!(
        stats::calmar_ratio(&returns, f64::NAN),
        Err(Error::NotFinite {
            input: Input::PeriodsPerYear,
            ..
        })
    ));
    Ok(())
}
