//! `validate::probability_of_backtest_overfitting` against
//! `tests/vectors/cscv.py` (an independent decimal script from the
//! source's procedure), for every thread count, and its error paths.

use std::error::Error as StdError;
use std::num::NonZeroUsize;

use moru_quant::validate::{self, Cscv, MAX_BLOCKS, Metric};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/cscv.txt");

/// Thread counts every case runs with: one, a few, and more than some
/// cases have combinations (2 for `minimal`, 6 for `reversal`).
const THREADS: [usize; 5] = [1, 2, 3, 7, 32];

fn threads(n: usize) -> Result<NonZeroUsize, Box<dyn StdError>> {
    NonZeroUsize::new(n).ok_or_else(|| "zero threads".into())
}

fn pbo(config: &Cscv<'_>, n: usize) -> Result<f64, Box<dyn StdError>> {
    Ok(validate::probability_of_backtest_overfitting(
        config,
        threads(n)?,
    )?)
}

#[test]
fn test_cscv_matches_reference_script_for_any_thread_count() -> TestResult {
    let mut cases = 0;
    for line in VECTORS.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split(' ').collect();
        let (name, trials, periods, blocks) = (f[1], f[2].parse()?, f[3].parse()?, f[4].parse()?);
        let overfit: u32 = f[5].parse()?;
        let combinations: u32 = f[6].parse()?;
        let returns = f[7..]
            .iter()
            .map(|v| v.parse::<f64>())
            .collect::<Result<Vec<_>, _>>()?;
        let config = Cscv {
            returns: &returns,
            trials,
            periods,
            blocks,
            metric: Metric::SharpeRatio,
        };
        // A ratio of two integers: the script's counts give it exactly.
        let expected = f64::from(overfit) / f64::from(combinations);
        for n in THREADS {
            let actual = pbo(&config, n)?;
            assert_eq!(
                actual.to_bits(),
                expected.to_bits(),
                "{name} with {n} threads: {actual}, expected {overfit}/{combinations}"
            );
        }
        cases += 1;
    }
    assert_eq!(cases, 8);
    Ok(())
}

/// Returns of `trials` trials over `periods` periods that are never
/// constant over a half.
fn varied(trials: usize, periods: usize) -> Vec<f64> {
    (0..trials * periods)
        .map(|i| {
            let i = u32::try_from(i).unwrap_or(u32::MAX);
            f64::from(i * 7919 % 101) / 101.0 - 0.5
        })
        .collect()
}

fn config(returns: &[f64], trials: usize, periods: usize, blocks: usize) -> Cscv<'_> {
    Cscv {
        returns,
        trials,
        periods,
        blocks,
        metric: Metric::SharpeRatio,
    }
}

#[test]
fn test_cscv_rejects_bad_configurations() -> TestResult {
    let returns = varied(3, 48);
    let run = |trials, periods, blocks| {
        validate::probability_of_backtest_overfitting(
            &config(&returns, trials, periods, blocks),
            NonZeroUsize::MIN,
        )
    };
    assert!(matches!(
        run(3, 48, 5),
        Err(Error::NotEven {
            input: Input::Blocks,
            value: 5,
            ..
        })
    ));
    assert!(matches!(
        run(3, 48, 0),
        Err(Error::CountTooSmall {
            input: Input::Blocks,
            min: 2,
            ..
        })
    ));
    assert!(matches!(
        run(3, 48, MAX_BLOCKS + 2),
        Err(Error::CountTooLarge {
            input: Input::Blocks,
            max: MAX_BLOCKS,
            ..
        })
    ));
    assert!(matches!(
        run(1, 144, 4),
        Err(Error::CountTooSmall {
            input: Input::Trials,
            min: 2,
            ..
        })
    ));
    assert!(matches!(
        run(6, 7, 4),
        Err(Error::CountTooSmall {
            input: Input::Periods,
            value: 7,
            min: 8,
            ..
        })
    ));
    assert!(run(18, 8, 4).is_ok());
    assert!(matches!(
        run(3, 47, 4),
        Err(Error::LengthMismatch {
            expected: 141,
            actual: 144,
            ..
        })
    ));
    assert!(matches!(
        run(2, usize::MAX / 2 + 1, 4),
        Err(Error::Overflow { .. })
    ));
    for (index, bad) in [(0, f64::NAN), (100, f64::INFINITY), (143, -1e51)] {
        let mut returns = varied(3, 48);
        returns[index] = bad;
        let result = validate::probability_of_backtest_overfitting(
            &config(&returns, 3, 48, 4),
            NonZeroUsize::MIN,
        );
        assert!(
            matches!(result, Err(Error::InvalidReturn { index: i, .. }) if i == index),
            "{index}: {result:?}"
        );
    }
    Ok(())
}

#[test]
fn test_cscv_reports_the_first_undefined_half_for_any_thread_count() -> TestResult {
    // S = 4, blocks of 4 periods. In lexicographic order the in-sample
    // halves are {0,1}, {0,2}, {0,3}, {1,2}, {1,3}, {2,3}. Trial 1 is
    // constant over blocks 0 and 3 (combinations 2 and 3), trial 2 over
    // blocks 1 and 3 (combinations 1 and 4): the first undefined half is
    // trial 2's, in combination 1, whichever thread meets it.
    let periods = 16;
    let mut returns = varied(4, periods);
    for p in (0..4).chain(12..16) {
        returns[periods + p] = 0.25;
    }
    for p in (4..8).chain(12..16) {
        returns[2 * periods + p] = -0.5;
    }
    let config = config(&returns, 4, periods, 4);
    for n in 1..=8 {
        let result = validate::probability_of_backtest_overfitting(&config, threads(n)?);
        assert!(
            matches!(result, Err(Error::ConstantTrial { trial: 2, .. })),
            "{n} threads: {result:?}"
        );
    }
    // Equal returns of opposite zero sign are equal.
    let mut zeros = varied(2, 8);
    for (p, r) in zeros[..4].iter_mut().enumerate() {
        *r = if p % 2 == 0 { 0.0 } else { -0.0 };
    }
    assert!(matches!(
        validate::probability_of_backtest_overfitting(&config_of(&zeros), NonZeroUsize::MIN),
        Err(Error::ConstantTrial { trial: 0, .. })
    ));
    Ok(())
}

#[test]
fn test_cscv_reports_a_half_whose_deviations_underflow() -> TestResult {
    // Returns near 1e-170 differ, but their squared deviations fall below
    // the normal `f64` range.
    let tiny: Vec<f64> = varied(2, 8).iter().map(|r| r * 1e-170).collect();
    assert!(matches!(
        validate::probability_of_backtest_overfitting(&config_of(&tiny), NonZeroUsize::MIN),
        Err(Error::Underflow { .. })
    ));
    Ok(())
}

fn config_of(returns: &[f64]) -> Cscv<'_> {
    config(returns, 2, 8, 2)
}

#[test]
fn test_cscv_of_a_dominant_trial_is_zero_and_of_a_reversal_is_one() -> TestResult {
    // Trial 2 beats the others by a margin in every period: it is
    // selected in-sample and ranks first out-of-sample every time.
    let periods = 40;
    let base = varied(4, periods);
    let mut dominant = base.clone();
    for r in &mut dominant[2 * periods..3 * periods] {
        *r += 2.0;
    }
    assert_eq!(
        pbo(&config(&dominant, 4, periods, 4), 3)?.to_bits(),
        0.0_f64.to_bits()
    );
    // With S = 2, trial 2 leads in the first half of the periods and lags
    // in the second, and the reverse for trial 3: whichever is selected
    // ranks last out-of-sample.
    let mut reversal = base;
    for p in 0..periods {
        let lead = if p < periods / 2 { 2.0 } else { -2.0 };
        reversal[2 * periods + p] += lead;
        reversal[3 * periods + p] -= lead;
    }
    assert_eq!(
        pbo(&config(&reversal, 4, periods, 2), 2)?.to_bits(),
        1.0_f64.to_bits()
    );
    Ok(())
}

#[test]
fn test_cscv_selects_the_lowest_index_among_equal_in_sample_metrics() -> TestResult {
    // S = 2 over 8 periods. Over block 0, trial 1 is trial 0 doubled, so
    // their Sharpe ratios there are equal to the bit (scaling by 2 is
    // exact); over block 1 trial 0 loses and trial 1 gains. Selecting on
    // block 0 picks trial 0, which ranks last on block 1: overfit.
    // Selecting on block 1 picks trial 1, which ties trial 0 on block 0
    // and, under the tie rule, shares the lower rank: overfit. Picking the highest index among equal
    // ones would give 1/2.
    let returns = [
        0.3, 0.5, 0.4, 0.6, -0.3, -0.1, -0.2, -0.4, // trial 0
        0.6, 1.0, 0.8, 1.2, 0.3, 0.5, 0.4, 0.6, // trial 1
        0.1, -0.1, 0.2, -0.2, 0.1, -0.1, 0.0, 0.05, // trial 2
    ];
    assert_eq!(
        pbo(&config(&returns, 3, 8, 2), 1)?.to_bits(),
        1.0_f64.to_bits()
    );
    Ok(())
}

#[test]
fn test_cscv_takes_deviations_from_the_mean_before_squaring() -> TestResult {
    // Returns a few ulps from 1, whose mean is not exactly a return: the
    // squared deviations are normal, while `Σ (x + mean)(x − mean)`, equal
    // in exact arithmetic, loses them to rounding and is negative.
    let ulp = f64::EPSILON;
    let mut returns: Vec<f64> = [-3.0, -3.0, -3.0, -2.0]
        .repeat(2)
        .iter()
        .map(|k| 1.0 + k * ulp)
        .collect();
    returns.extend(varied(1, 8));
    // Trial 0 leads in both halves by far: never overfit.
    assert_eq!(
        validate::probability_of_backtest_overfitting(&config_of(&returns), NonZeroUsize::MIN)?
            .to_bits(),
        0.0_f64.to_bits()
    );
    Ok(())
}

#[test]
fn test_cscv_divides_the_squares_by_the_count_less_one() -> TestResult {
    // Halves of 4 returns. Over [0, 0, 3, 3] the squares are 9, a multiple
    // of 3: the variance is 3, and only a remainder would be 0.
    let mut multiple = [0.0, 0.0, 3.0, 3.0].repeat(2);
    multiple.extend(varied(1, 8));
    assert!(
        validate::probability_of_backtest_overfitting(&config_of(&multiple), NonZeroUsize::MIN)
            .is_ok()
    );
    // Over [x, −x, x, −x] the squares are 4x². With x² = ¾·2⁻¹⁰²² and a
    // little above, the variance 4x²/3 is just normal, while divided by 4
    // or 5 it is below the normal range; with x² a little below it is an
    // underflow, though the standard deviation is a normal 1.5e-154 and
    // the squares (not divided) are in range.
    let edge = (0.75_f64).sqrt() * f64::from_bits(512 << 52); // 2⁻⁵¹¹
    for (x, defined) in [(edge * (1.0 + 1e-9), true), (edge * (1.0 - 1e-9), false)] {
        let mut returns = [x, -x, x, -x].repeat(2);
        returns.extend(varied(1, 8));
        let result =
            validate::probability_of_backtest_overfitting(&config_of(&returns), NonZeroUsize::MIN);
        match result {
            Ok(_) => assert!(defined, "{x:e} accepted"),
            Err(Error::Underflow { .. }) => assert!(!defined, "{x:e} refused"),
            other => return Err(format!("{x:e}: {other:?}").into()),
        }
    }
    Ok(())
}

#[test]
fn test_cscv_evaluates_the_in_sample_half_first() -> TestResult {
    // S = 2: the first combination takes block 0 in sample. Trial 0 is
    // constant over block 0 and its deviations underflow over block 1:
    // the in-sample error comes first.
    let mut returns = vec![0.25; 4];
    returns.extend(varied(1, 4).iter().map(|r| r * 1e-170));
    returns.extend(varied(1, 8));
    assert!(matches!(
        validate::probability_of_backtest_overfitting(&config_of(&returns), NonZeroUsize::MIN),
        Err(Error::ConstantTrial { trial: 0, .. })
    ));
    Ok(())
}
