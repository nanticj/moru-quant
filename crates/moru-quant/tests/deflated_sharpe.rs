//! `stats::deflated_sharpe_ratio` and `stats::expected_maximum_sharpe`
//! against the source's worked example, `tests/vectors/stats.py` (an
//! independent decimal script), the probabilistic Sharpe ratio it reduces
//! to, its monotonicity and the error paths. The deflated Sharpe ratio of
//! the script's series is checked with the other statistics in
//! `tests/stats.rs`.

use std::error::Error as StdError;

use moru_quant::stats::{self, ReturnKind, Returns, SharpeEstimate, SharpeFigures, Trials};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/stats.txt");

/// Relative tolerance of the expected maximum Sharpe ratio against the
/// script: the `1e-14` of each of the two `normal::inverse_cdf` quantiles
/// it adds, with room for the few roundings that combine them.
const THRESHOLD_TOLERANCE: f64 = 5e-14;

/// Half a unit in the last place the source prints (four decimals).
const PRINTED_PRECISION: f64 = 5e-5;

/// Observations per year in the source's worked example (daily returns).
const PERIODS_PER_YEAR: f64 = 250.0;

#[test]
fn test_expected_maximum_sharpe_matches_reference_script() -> TestResult {
    let mut checked = 0;
    for line in VECTORS
        .lines()
        .filter(|l| l.starts_with("expected_maximum_sharpe "))
    {
        let f: Vec<&str> = line.split(' ').collect();
        let trials = Trials::new(f[1].parse()?, f[2].parse()?)?;
        let expected: f64 = f[3].parse()?;
        let actual = stats::expected_maximum_sharpe(&trials);
        let error = (actual - expected).abs();
        assert!(
            error <= THRESHOLD_TOLERANCE * expected.abs(),
            "{line}: {actual:e}, error {error:e}"
        );
        checked += 1;
    }
    assert_eq!(checked, 12);
    Ok(())
}

/// The worked example of D. H. Bailey, M. López de Prado, "The deflated
/// Sharpe ratio" (version of 2014-07-31, section *A numerical example*,
/// pp. 9–10, pages rendered and read 2026-12-13): an annualized Sharpe
/// ratio of 2.5 over `T = 1250` daily observations, 250 a year,
/// `N = 100`, an annualized `V = ½`, skewness −3 and kurtosis 10. It
/// prints `SR₀ ≈ 0.1132` per period, a deflated Sharpe ratio of 0.9004,
/// 0.9505 with `N = 46`, and 0.9505 with normal returns (skewness 0,
/// kurtosis 3) at `N = 88`.
fn paper_estimate(skewness: f64, kurtosis: f64) -> Result<SharpeEstimate, Error> {
    SharpeEstimate::new(SharpeFigures {
        sharpe: 2.5 / PERIODS_PER_YEAR.sqrt(),
        count: 1250,
        skewness,
        excess_kurtosis: kurtosis - 3.0,
    })
}

/// Figures with the given excess kurtosis and the rest ordinary.
fn figures(excess_kurtosis: f64) -> SharpeFigures {
    SharpeFigures {
        sharpe: 0.1,
        count: 100,
        skewness: 0.0,
        excess_kurtosis,
    }
}

fn paper_trials(count: usize) -> Result<Trials, Error> {
    Trials::new(count, 0.5 / PERIODS_PER_YEAR)
}

#[test]
fn test_deflated_sharpe_ratio_matches_the_worked_example() -> TestResult {
    let threshold = stats::expected_maximum_sharpe(&paper_trials(100)?);
    assert!(
        (threshold - 0.1132).abs() <= PRINTED_PRECISION,
        "{threshold}"
    );
    let skewed = paper_estimate(-3.0, 10.0)?;
    let normal = paper_estimate(0.0, 3.0)?;
    for (estimate, count, printed) in [
        (&skewed, 100, 0.9004),
        (&skewed, 46, 0.9505),
        (&normal, 88, 0.9505),
    ] {
        let dsr = stats::deflated_sharpe_ratio(estimate, &paper_trials(count)?)?;
        assert!(
            (dsr - printed).abs() <= PRINTED_PRECISION,
            "N = {count}: {dsr}"
        );
    }
    Ok(())
}

fn sample() -> Vec<f64> {
    (0..40_u32)
        .map(|i| 0.002 + 0.01 * (f64::from(i * 37 % 23) / 23.0 - 0.45))
        .collect()
}

#[test]
fn test_deflated_sharpe_ratio_of_one_trial_is_the_probabilistic_one() -> TestResult {
    let values = sample();
    let returns = Returns::new(&values, ReturnKind::Log)?;
    let estimate = SharpeEstimate::of(&returns)?;
    for variance in [0.0, 0.01, 4.0] {
        let dsr = stats::deflated_sharpe_ratio(&estimate, &Trials::new(1, variance)?)?;
        let psr = stats::probabilistic_sharpe_ratio(&returns, 0.0)?;
        assert_eq!(dsr.to_bits(), psr.to_bits());
    }
    // So is the probabilistic Sharpe ratio of the estimate, at any benchmark.
    for benchmark in [0.0, 0.1, -0.05] {
        assert_eq!(
            stats::probabilistic_sharpe_ratio_of(&estimate, benchmark)?.to_bits(),
            stats::probabilistic_sharpe_ratio(&returns, benchmark)?.to_bits()
        );
    }
    assert!(matches!(
        stats::probabilistic_sharpe_ratio_of(&estimate, f64::NAN),
        Err(Error::NotFinite { .. })
    ));
    // The estimate of a series is made of the separate statistics' bits.
    assert_eq!(
        estimate.sharpe().to_bits(),
        stats::sharpe_ratio(&returns)?.to_bits()
    );
    assert_eq!(
        estimate.skewness().to_bits(),
        stats::skewness(&returns)?.to_bits()
    );
    assert_eq!(
        estimate.excess_kurtosis().to_bits(),
        stats::excess_kurtosis(&returns)?.to_bits()
    );
    assert_eq!(estimate.count(), values.len());
    Ok(())
}

#[test]
fn test_sharpe_estimate_takes_back_the_figures_of_any_series() -> TestResult {
    // Two-valued series sit on `g₂ + 2 = g₁²`, and rounding takes their
    // figures below it by an amount that grows with the length and with a
    // near-constant pair; stated figures are not held to that bound.
    for (ups, downs, up, down) in [
        (1_u32, 1_u32, 0.013, -0.007),
        (3, 59, 0.013, -0.007),
        (3000, 7000, 0.013, -0.007),
        (5, 5, 0.5, 0.4999),
        (400_000, 600_000, 0.013, -0.007),
        (7, 3, 0.001, 0.001_000_000_001),
    ] {
        let values: Vec<f64> = (0..ups + downs)
            .map(|i| if i < ups { up } else { down })
            .collect();
        let returns = Returns::new(&values, ReturnKind::Simple)?;
        let of = SharpeEstimate::of(&returns)?;
        let stated = SharpeEstimate::new(SharpeFigures {
            sharpe: of.sharpe(),
            count: of.count(),
            skewness: of.skewness(),
            excess_kurtosis: of.excess_kurtosis(),
        })?;
        assert_eq!(stated, of);
    }
    Ok(())
}

#[test]
fn test_deflated_sharpe_ratio_falls_with_more_and_more_varied_trials() -> TestResult {
    let estimate = paper_estimate(-1.0, 6.0)?;
    let mut previous = 1.0;
    for count in [1, 2, 5, 20, 100, 1000, 100_000, 1 << 40] {
        let dsr = stats::deflated_sharpe_ratio(&estimate, &paper_trials(count)?)?;
        assert!(dsr < previous, "{count}: {dsr} after {previous}");
        previous = dsr;
    }
    let mut previous = 1.0;
    for variance in [0.0, 1e-4, 1e-3, 1e-2] {
        let dsr = stats::deflated_sharpe_ratio(&estimate, &Trials::new(10, variance)?)?;
        assert!(dsr < previous, "{variance}: {dsr} after {previous}");
        previous = dsr;
    }
    // No variance across trials: nothing to deflate, and a negative zero
    // comes back positive.
    for zero in [0.0, -0.0] {
        let trials = Trials::new(1000, zero)?;
        assert_eq!(trials.sharpe_variance().to_bits(), 0.0_f64.to_bits());
        let none = stats::expected_maximum_sharpe(&trials);
        assert_eq!(none.to_bits(), 0.0_f64.to_bits(), "{zero}");
    }
    Ok(())
}

#[test]
fn test_deflated_sharpe_ratio_rejects_bad_inputs() -> TestResult {
    assert!(matches!(
        Trials::new(0, 0.1),
        Err(Error::CountTooSmall {
            input: Input::Trials,
            min: 1,
            ..
        })
    ));
    for variance in [-1e-12, f64::NAN, f64::INFINITY] {
        assert!(Trials::new(3, variance).is_err(), "{variance}");
    }
    let one_return = SharpeFigures {
        count: 1,
        ..figures(0.0)
    };
    assert!(matches!(
        SharpeEstimate::new(one_return),
        Err(Error::CountTooSmall {
            input: Input::ReturnCount,
            min: 2,
            ..
        })
    ));
    for bad in [
        SharpeFigures {
            sharpe: f64::NAN,
            ..figures(0.0)
        },
        SharpeFigures {
            skewness: f64::INFINITY,
            ..figures(0.0)
        },
        figures(f64::NEG_INFINITY),
    ] {
        assert!(
            matches!(SharpeEstimate::new(bad), Err(Error::NotFinite { .. })),
            "{bad:?}"
        );
    }
    // Two values with SR = 2/g₁: the standard error is zero.
    let pair = SharpeEstimate::new(SharpeFigures {
        sharpe: 1.0,
        count: 2,
        skewness: 2.0,
        excess_kurtosis: 2.0,
    })?;
    assert!(matches!(
        stats::deflated_sharpe_ratio(&pair, &Trials::new(5, 0.01)?),
        Err(Error::ZeroDenominator {
            statistic: "deflated Sharpe ratio",
            ..
        })
    ));
    // Finite figures of extreme size overflow the variance term (−∞ + ∞).
    let extreme = SharpeEstimate::new(SharpeFigures {
        sharpe: 1e155,
        count: 100,
        skewness: 1e154,
        excess_kurtosis: 1e308,
    })?;
    assert!(matches!(
        stats::deflated_sharpe_ratio(&extreme, &Trials::new(5, 0.01)?),
        Err(Error::Overflow { .. })
    ));
    let constant = Returns::new(&[0.01, 0.01, 0.01], ReturnKind::Simple)?;
    assert!(matches!(
        SharpeEstimate::of(&constant),
        Err(Error::ZeroDenominator {
            statistic: "Sharpe ratio estimate",
            ..
        })
    ));
    Ok(())
}

#[test]
fn test_probabilistic_sharpe_ratio_refuses_figures_without_a_standard_error() -> TestResult {
    // 1 − 0·1 + (−10 + 2)/4·1 = −1: no real series has these figures, and
    // the root of the negative number would be `NaN`.
    let estimate = SharpeEstimate::new(SharpeFigures {
        sharpe: 1.0,
        ..figures(-10.0)
    })?;
    assert!(matches!(
        stats::probabilistic_sharpe_ratio_of(&estimate, 0.0),
        Err(Error::ZeroDenominator { .. })
    ));
    // The caller passed figures, so the message does not speak of a series.
    let message = stats::probabilistic_sharpe_ratio_of(&estimate, 0.0)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(message.contains("for these inputs"), "{message}");
    Ok(())
}
