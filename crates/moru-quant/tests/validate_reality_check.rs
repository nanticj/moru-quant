//! `validate::reality_check` against `tests/vectors/reality_check.py` (an
//! independent exact-rational script from the source's procedure, with
//! its own Philox and bootstrap), for every thread count, and its error
//! paths.

use std::error::Error as StdError;
use std::num::NonZeroUsize;

use moru_quant::validate::{
    self, MAX_RELATIVE_PERFORMANCE, MAX_REPLICATIONS, RealityCheck, Scheme,
};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/reality_check.txt");

/// Thread counts every case runs with: one, a few, and more than the
/// `single` case has replications.
const THREADS: [usize; 5] = [1, 2, 3, 7, 100];

fn threads(n: usize) -> Result<NonZeroUsize, Box<dyn StdError>> {
    NonZeroUsize::new(n).ok_or_else(|| "zero threads".into())
}

/// The p-value a count of exceeding replications gives, computed as the
/// library documents it.
#[expect(
    clippy::cast_precision_loss,
    reason = "test counts are far below 2^53, so both convert exactly"
)]
fn share(exceeding: usize, replications: usize) -> f64 {
    exceeding as f64 / replications as f64
}

#[test]
fn test_reality_check_matches_reference_script_for_any_thread_count() -> TestResult {
    let mut cases = 0;
    for line in VECTORS.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (name, models, periods): (&str, usize, usize) = (f[1], f[2].parse()?, f[3].parse()?);
        let scheme = match f[4] {
            "stationary" => Scheme::Stationary {
                mean_block_length: f[5].parse()?,
            },
            "circular" => Scheme::CircularBlock {
                block_length: f[5].parse()?,
            },
            other => return Err(format!("{name}: unknown scheme {other}").into()),
        };
        let replications: usize = f[6].parse()?;
        let seed: u64 = f[7].parse()?;
        let exceeding: usize = f[8].parse()?;
        let values = f[9..]
            .iter()
            .map(|v| v.parse::<f64>())
            .collect::<Result<Vec<_>, _>>()?;
        let config = RealityCheck {
            relative_performance: &values,
            models,
            periods,
            scheme,
            replications,
            seed,
        };
        let expected = share(exceeding, replications);
        for n in THREADS {
            let p = validate::reality_check(&config, threads(n)?)?;
            assert_eq!(
                p.to_bits(),
                expected.to_bits(),
                "{name} with {n} threads: {p} != {exceeding}/{replications}"
            );
        }
        cases += 1;
    }
    assert_eq!(cases, 6, "every reference case ran");
    Ok(())
}

/// Two models over 10 periods, model-major, with every value distinct.
fn values() -> Vec<f64> {
    (0..20_i32).map(|i| f64::from(i - 7) * 1e-3).collect()
}

fn config(values: &[f64], models: usize, periods: usize, replications: usize) -> RealityCheck<'_> {
    RealityCheck {
        relative_performance: values,
        models,
        periods,
        scheme: Scheme::Stationary {
            mean_block_length: 3.0,
        },
        replications,
        seed: 7,
    }
}

#[test]
fn test_reality_check_rejects_bad_configurations() -> TestResult {
    let values = values();
    let run = |config: &RealityCheck<'_>| validate::reality_check(config, NonZeroUsize::MIN);
    assert!(matches!(
        run(&config(&values, 0, 10, 100)),
        Err(Error::CountTooSmall {
            input: Input::Models,
            ..
        })
    ));
    assert!(matches!(
        run(&config(&[], 2, 0, 100)),
        Err(Error::TooFewObservations { .. })
    ));
    let mut circular = config(&values, 2, 10, 100);
    circular.scheme = Scheme::CircularBlock { block_length: 11 };
    assert!(matches!(
        run(&circular),
        Err(Error::CountTooLarge {
            input: Input::BlockLength,
            ..
        })
    ));
    assert!(matches!(
        run(&config(&values, 2, 10, 0)),
        Err(Error::CountTooSmall {
            input: Input::Replications,
            ..
        })
    ));
    assert!(matches!(
        run(&config(&values, 2, 10, MAX_REPLICATIONS + 1)),
        Err(Error::CountTooLarge {
            input: Input::Replications,
            ..
        })
    ));
    assert!(matches!(
        run(&config(&values, 2, usize::MAX, 100)),
        Err(Error::Overflow { .. })
    ));
    assert!(matches!(
        run(&config(&values, 2, 9, 100)),
        Err(Error::LengthMismatch {
            expected: 18,
            actual: 20,
            ..
        })
    ));
    for (bad, index) in [
        (f64::NAN, 3),
        (f64::INFINITY, 12),
        (-MAX_RELATIVE_PERFORMANCE * 2.0, 19),
    ] {
        let mut broken = values.clone();
        broken[index] = bad;
        // A later bad value too: the first one is reported.
        if let Some(later) = broken.get_mut(index + 1) {
            *later = f64::NAN;
        }
        let result = run(&config(&broken, 2, 10, 100));
        assert!(
            matches!(
                result,
                Err(Error::InvalidElement {
                    input: Input::RelativePerformance,
                    index: i,
                    ..
                }) if i == index
            ),
            "{result:?} for {bad} at {index}"
        );
    }
    // The bound itself is accepted.
    let mut edge = values.clone();
    edge[0] = MAX_RELATIVE_PERFORMANCE;
    edge[1] = -MAX_RELATIVE_PERFORMANCE;
    run(&config(&edge, 2, 10, 10))?;
    Ok(())
}

#[test]
fn test_reality_check_of_a_dominant_model_is_zero_and_of_a_losing_one_is_one() -> TestResult {
    // A model that beats the benchmark in every period by far more than
    // its own variation: no resample's recentred mean reaches its mean.
    let dominant: Vec<f64> = (0..50_i32).map(|i| 1.0 + f64::from(i % 3) * 1e-3).collect();
    let p = validate::reality_check(&config(&dominant, 1, 50, 300), NonZeroUsize::MIN)?;
    assert_eq!(p.to_bits(), 0.0_f64.to_bits(), "dominant: {p}");
    // One that loses in every period: every recentred maximum, the
    // maximum of near-zero deviations, is above its negative mean.
    let losing: Vec<f64> = dominant.iter().map(|v| -v).collect();
    let p = validate::reality_check(&config(&losing, 1, 50, 300), NonZeroUsize::MIN)?;
    assert_eq!(p.to_bits(), 1.0_f64.to_bits(), "losing: {p}");
    // A model equal to the benchmark: every `V*` equals `V = 0`, and
    // White's p-value `1 − M/N` counts each in `M = #{i : V*ᵢ ≤ V}`
    // (H. White, *Econometrica* 68(5), 2000, p. 1110).
    let equal = [0.0; 50];
    let p = validate::reality_check(&config(&equal, 1, 50, 300), NonZeroUsize::MIN)?;
    assert_eq!(p.to_bits(), 0.0_f64.to_bits(), "equal: {p}");
    Ok(())
}

/// Whether replication `stream` of `seed` exceeds `V` for one model:
/// `V* > V` from the documented resample, `bootstrap` with stream id
/// `stream`, in integer units of the values, so ties are exact.
fn exceeds(units: &[i32; 24], scheme: Scheme, seed: u64, stream: u64) -> Result<bool, Error> {
    let sum: i32 = units.iter().sum();
    let mut indices = [0; 24];
    validate::bootstrap(24, scheme, seed, stream, &mut indices)?;
    let resampled = indices.iter().map(|&t| units[t]).sum::<i32>() - sum;
    Ok(resampled > sum)
}

#[test]
fn test_reality_check_uses_the_bootstrap_stream_of_each_replication() -> TestResult {
    // One model, so `V* > V` can be recomputed from the documented
    // resample of each replication: stream `i` of the seed.
    let mut units = [0; 24];
    for (i, unit) in (0_i32..).zip(units.iter_mut()) {
        *unit = (i * 7) % 11 - 5;
    }
    let values = units.map(|unit| f64::from(unit) * 1e-3);
    let scheme = Scheme::Stationary {
        mean_block_length: 2.0,
    };
    // A seed whose first two streams disagree, so a replication that
    // took its neighbour's stream changes the count even for one
    // replication, or an odd number of them.
    let mut seed = 0;
    while exceeds(&units, scheme, seed, 0)? == exceeds(&units, scheme, seed, 1)? {
        seed += 1;
        assert!(seed < 1000, "no seed whose first two streams disagree");
    }
    let mut exceeding = 0;
    for replications in 1..=9 {
        let stream = u64::try_from(replications - 1)?;
        exceeding += usize::from(exceeds(&units, scheme, seed, stream)?);
        let config = RealityCheck {
            relative_performance: &values,
            models: 1,
            periods: 24,
            scheme,
            replications,
            seed,
        };
        let p = validate::reality_check(&config, NonZeroUsize::MIN)?;
        assert_eq!(
            p.to_bits(),
            share(exceeding, replications).to_bits(),
            "{replications} replications of seed {seed}: {p}"
        );
    }
    assert!(exceeding > 0 && exceeding < 9, "{exceeding}");
    Ok(())
}
