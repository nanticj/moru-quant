//! `stream` against `tests/vectors/stream.txt` (an independent decimal
//! script), the streaming / slice / state-parts agreement of R10, the evenly
//! spaced limit, and the error paths.

use std::error::Error as StdError;
use std::f64::consts::LN_2;
use std::num::NonZeroU64;

use moru_quant::math::elementary;
use moru_quant::stream::{Ema, EmaParts, EwmaVolatility, EwmaVolatilityParts};
use moru_quant::{Error, Input};

mod common;

use common::rng::Rng;

type TestResult = Result<(), Box<dyn StdError>>;

/// Slice inputs, the length of `out`, and the error they must give.
type SliceCase = (&'static [i64], &'static [f64], usize, fn(&Error) -> bool);

const VECTORS: &str = include_str!("vectors/stream.txt");

/// Relative tolerance of an EWMA variance against the script: each update
/// rounds a few times, and earlier errors decay with the weights.
const EWMA_TOLERANCE: f64 = 1e-13;

/// Bound, in `f64::EPSILON`, on the absolute error of one log return
/// (`math::ln_ratio`'s few ulps, with margin); it enters the variance as
/// `2·RETURN_ERROR_ULPS·f64::EPSILON·|r| / Δt`.
const RETURN_ERROR_ULPS: f64 = 8.0;

/// Tolerance of an EMA against the script, relative to the largest
/// observation in magnitude: tighter than the documented `ε/α` at the
/// smallest `α` of the vectors, whose series has only 300 observations.
const EMA_TOLERANCE: f64 = 1e-14;

/// Relative tolerance of a volatility that one update makes from a single
/// return after the earlier variance has decayed away: a few roundings of
/// `ln_1p`, the square, the division and the root.
const LONG_GAP_TOLERANCE: f64 = 1e-14;

/// Relative tolerance of a volatility whose decay underflowed to zero, so
/// that only the new rate `|ln 1.5|/√Δt` remains: the few roundings of
/// that one rate.
const UNDERFLOWED_DECAY_TOLERANCE: f64 = 1e-15;

/// Fixed so that every run draws the same series.
const SEED: u64 = 0x7374_7265_616d_2101;

/// One named series of the vector file: its parameter and its rows.
struct Group {
    kind: String,
    name: String,
    parameter: String,
    rows: Vec<Vec<String>>,
}

fn groups() -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for line in VECTORS.lines().filter(|l| !l.starts_with('#')) {
        let fields: Vec<String> = line.split(' ').map(str::to_owned).collect();
        let same = groups
            .last()
            .is_some_and(|g| g.kind == fields[0] && g.name == fields[1]);
        if !same {
            groups.push(Group {
                kind: fields[0].clone(),
                name: fields[1].clone(),
                parameter: fields[2].clone(),
                rows: Vec::new(),
            });
        }
        if let Some(group) = groups.last_mut() {
            group.rows.push(fields[3..].to_vec());
        }
    }
    groups
}

fn half_life(text: &str) -> Result<NonZeroU64, Box<dyn StdError>> {
    Ok(NonZeroU64::new(text.parse()?).ok_or("zero half-life")?)
}

#[test]
fn test_ewma_volatility_matches_reference_script() -> TestResult {
    let groups: Vec<Group> = groups().into_iter().filter(|g| g.kind == "ewma").collect();
    assert_eq!(groups.len(), 5);
    for group in &groups {
        let mut volatility = EwmaVolatility::new(half_life(&group.parameter)?);
        // The largest `|r| / Δt` so far bounds the return errors' share.
        let mut return_error = 0.0_f64;
        let mut previous: Option<(i64, f64)> = None;
        for row in &group.rows {
            let (time, price): (i64, f64) = (row[0].parse()?, row[1].parse()?);
            if let Some((t, p)) = previous {
                // Through text: exact for the steps of the vectors (< 2^53),
                // with no lossy cast.
                let step: f64 = (time - t).to_string().parse()?;
                let r = elementary::ln(price / p).abs();
                return_error = return_error.max(RETURN_ERROR_ULPS * f64::EPSILON * r / step);
            }
            previous = Some((time, price));
            let actual = volatility.update(time, price)?;
            let what = format!("{} at {}", group.name, row[0]);
            match (actual, row[2].as_str()) {
                (None, "none") => {}
                (Some(a), e) if e != "none" => {
                    let e: f64 = e.parse()?;
                    let error = (a * a - e * e).abs();
                    assert!(
                        error <= EWMA_TOLERANCE * e * e + 2.0 * return_error,
                        "{what}: {a:e}, expected {e:e}"
                    );
                }
                (a, e) => return Err(format!("{what}: got {a:?}, expected {e}").into()),
            }
        }
    }
    Ok(())
}

#[test]
fn test_ema_matches_reference_script() -> TestResult {
    let groups: Vec<Group> = groups().into_iter().filter(|g| g.kind == "ema").collect();
    assert_eq!(groups.len(), 4);
    for group in &groups {
        let mut ema = Ema::new(group.parameter.parse()?)?;
        let mut largest = 0.0_f64;
        for row in &group.rows {
            let x: f64 = row[0].parse()?;
            largest = largest.max(x.abs());
            let actual = ema.update(x)?;
            let expected: f64 = row[1].parse()?;
            assert!(
                (actual - expected).abs() <= EMA_TOLERANCE * largest,
                "{}: {actual:e}, expected {expected:e}",
                group.name
            );
        }
    }
    Ok(())
}

/// Random irregular observations: increasing times and positive prices.
fn random_walk(rng: &mut Rng, n: usize) -> (Vec<i64>, Vec<f64>) {
    let mut time = 0_i64;
    let mut price = 100.0;
    let (mut times, mut prices) = (Vec::new(), Vec::new());
    for _ in 0..n {
        time += i64::try_from(1 + rng.below(50)).unwrap_or(1);
        price *= elementary::exp(rng.uniform(-0.03, 0.03));
        times.push(time);
        prices.push(price);
    }
    (times, prices)
}

fn bits(values: &[Option<f64>]) -> Vec<Option<u64>> {
    values.iter().map(|v| v.map(f64::to_bits)).collect()
}

#[test]
fn test_ewma_volatility_streaming_slice_and_parts_agree() -> TestResult {
    let mut rng = Rng::new(SEED);
    for _ in 0..20 {
        let n = 2 + usize::try_from(rng.below(200))?;
        let (times, prices) = random_walk(&mut rng, n);
        let half_life = half_life(&(1 + rng.below(100)).to_string())?;
        let mut streaming = EwmaVolatility::new(half_life);
        let mut expected = Vec::new();
        for (&t, &p) in times.iter().zip(&prices) {
            expected.push(streaming.update(t, p)?);
        }
        // Slice form, split at a random point and resumed from its parts.
        let cut = 1 + usize::try_from(rng.below(u64::try_from(n - 1)?))?;
        let mut sliced = EwmaVolatility::new(half_life);
        let mut out = vec![None; n];
        sliced.update_all(&times[..cut], &prices[..cut], &mut out[..cut])?;
        let parts = sliced.parts().ok_or("no state after observations")?;
        let mut resumed = EwmaVolatility::from_parts(parts)?;
        resumed.update_all(&times[cut..], &prices[cut..], &mut out[cut..])?;
        assert_eq!(bits(&out), bits(&expected));
        assert_eq!(resumed.parts(), streaming.parts());
        assert_eq!(
            resumed.value().map(f64::to_bits),
            streaming.value().map(f64::to_bits)
        );
        // `value` is the last update's result.
        assert_eq!(
            streaming.value().map(f64::to_bits),
            expected.last().copied().flatten().map(f64::to_bits)
        );
    }
    Ok(())
}

#[test]
fn test_ema_streaming_slice_and_parts_agree() -> TestResult {
    let mut rng = Rng::new(SEED ^ 1);
    for _ in 0..20 {
        let n = 1 + usize::try_from(rng.below(200))?;
        let values: Vec<f64> = (0..n).map(|_| rng.uniform(-1e3, 1e3)).collect();
        let alpha = rng.uniform(0.001, 1.0);
        let mut streaming = Ema::new(alpha)?;
        let expected: Vec<u64> = values
            .iter()
            .map(|&x| streaming.update(x).map(f64::to_bits))
            .collect::<Result<_, _>>()?;
        let cut = usize::try_from(rng.below(u64::try_from(n)?))? + 1;
        let mut sliced = Ema::new(alpha)?;
        let mut out = vec![0.0; n];
        sliced.update_all(&values[..cut], &mut out[..cut])?;
        let mut resumed = Ema::from_parts(sliced.parts().ok_or("no state")?)?;
        resumed.update_all(&values[cut..], &mut out[cut..])?;
        assert_eq!(
            out.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            expected
        );
        assert_eq!(resumed, streaming);
        // `value` is the last update's result.
        assert_eq!(
            streaming.value().map(f64::to_bits),
            expected.last().copied()
        );
    }
    Ok(())
}

#[test]
fn test_ewma_volatility_with_unit_steps_is_the_evenly_spaced_ewma() -> TestResult {
    let mut rng = Rng::new(SEED ^ 2);
    let half_life = 12_u64;
    let lambda = elementary::exp(-LN_2 / 12.0);
    let mut volatility = EwmaVolatility::new(half_life_of(half_life)?);
    let mut price = 10.0;
    volatility.update(0, price)?;
    let mut variance = None;
    for time in 1..=500 {
        let next = price * elementary::exp(rng.uniform(-0.02, 0.02));
        let r = elementary::ln(next / price);
        price = next;
        let v = variance.map_or(r * r, |v: f64| lambda * v + (1.0 - lambda) * r * r);
        variance = Some(v);
        let actual = volatility.update(time, price)?.ok_or("no value")?;
        assert!(
            (actual - v.sqrt()).abs() <= EWMA_TOLERANCE * v.sqrt(),
            "at {time}: {actual:e} vs {:e}",
            v.sqrt()
        );
    }
    Ok(())
}

fn half_life_of(units: u64) -> Result<NonZeroU64, Box<dyn StdError>> {
    Ok(NonZeroU64::new(units).ok_or("zero half-life")?)
}

#[test]
fn test_ewma_volatility_keeps_a_small_rate_after_a_long_gap() -> TestResult {
    // A variance of 1e-4 per unit, then a gap of 1000 half-lives with a
    // tiny return: the decayed variance (2^-1000·1e-4) is far below the new
    // rate, which must come through to its own precision.
    let mut volatility = EwmaVolatility::from_parts(EwmaVolatilityParts {
        half_life: half_life_of(1000)?,
        last_time: 0,
        last_price: 1.0,
        variance: Some(1e-4),
    })?;
    let gap = 1_000_000_i64;
    let price = 1.000_001;
    let value = volatility.update(gap, price)?.ok_or("no value")?;
    let r = elementary::ln_1p(price - 1.0);
    let expected = (r * r / 1e6).sqrt();
    assert!(
        (value - expected).abs() <= LONG_GAP_TOLERANCE * expected,
        "{value:e} vs {expected:e}"
    );
    Ok(())
}

#[test]
fn test_ewma_volatility_of_a_constant_price_is_zero() -> TestResult {
    let mut volatility = EwmaVolatility::new(half_life_of(3)?);
    assert_eq!(volatility.update(-5, 42.0)?, None);
    for time in [-4, 0, 7, 1_000_000] {
        let value = volatility.update(time, 42.0)?.ok_or("no value")?;
        assert_eq!(value.to_bits(), 0.0_f64.to_bits());
    }
    Ok(())
}

#[test]
fn test_ewma_volatility_rejects_bad_observations_without_changing_state() -> TestResult {
    let mut volatility = EwmaVolatility::new(half_life_of(10)?);
    volatility.update(100, 50.0)?;
    volatility.update(110, 51.0)?;
    let before = volatility;
    for time in [110, 109, i64::MIN] {
        assert!(matches!(
            volatility.update(time, 52.0),
            Err(Error::TimeNotIncreasing { previous: 110, .. })
        ));
    }
    for price in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(matches!(
            volatility.update(120, price),
            Err(Error::NotFinite {
                input: Input::Price,
                ..
            } | Error::NotPositive {
                input: Input::Price,
                ..
            })
        ));
    }
    assert_eq!(volatility, before);
    // A step of 2^63, from `i64::MIN`, as the seed return: exact and finite.
    let mut extreme = EwmaVolatility::new(half_life_of(1)?);
    extreme.update(i64::MIN, 1.0)?;
    assert!(extreme.update(0, 2.0)?.is_some_and(f64::is_finite));
    // Then over a step of `i64::MAX`, with a variance to decay: the decay
    // underflows to zero and the new rate alone remains.
    let value = extreme.update(i64::MAX, 3.0)?.ok_or("no value")?;
    let rate = elementary::ln(1.5) / (i64::MAX.to_string().parse::<f64>()?).sqrt();
    assert!(
        (value - rate).abs() <= UNDERFLOWED_DECAY_TOLERANCE * rate,
        "{value:e} vs {rate:e}"
    );

    let mut out = [Some(1.0); 3];
    let checks: [SliceCase; 5] = [
        (&[120, 130], &[1.0, 1.0, 1.0], 3, |e| {
            matches!(
                e,
                Error::LengthMismatch {
                    expected: 2,
                    actual: 3,
                    ..
                }
            )
        }),
        (&[120, 130, 140], &[1.0, 1.0, 1.0], 2, |e| {
            matches!(
                e,
                Error::LengthMismatch {
                    expected: 3,
                    actual: 2,
                    ..
                }
            )
        }),
        (&[120, 130, 140], &[1.0, -0.0, 1.0], 3, |e| {
            matches!(e, Error::InvalidPrice { index: 1, .. })
        }),
        (&[120, 140, 130], &[1.0, 1.0, 1.0], 3, |e| {
            matches!(
                e,
                Error::TimeNotIncreasing {
                    previous: 140,
                    time: 130,
                    ..
                }
            )
        }),
        (&[105, 130, 140], &[1.0, 1.0, 1.0], 3, |e| {
            matches!(
                e,
                Error::TimeNotIncreasing {
                    previous: 110,
                    time: 105,
                    ..
                }
            )
        }),
    ];
    for (times, prices, out_len, expected) in checks {
        let result = volatility.update_all(times, prices, &mut out[..out_len]);
        assert!(
            result.as_ref().is_err_and(expected),
            "{times:?}: {result:?}"
        );
        assert_eq!(volatility, before);
        assert_eq!(out, [Some(1.0); 3]);
    }
    Ok(())
}

#[test]
fn test_from_parts_rejects_invalid_state() -> TestResult {
    let valid = EwmaVolatilityParts {
        half_life: half_life_of(5)?,
        last_time: 0,
        last_price: 1.0,
        variance: Some(0.01),
    };
    assert!(EwmaVolatility::from_parts(valid).is_ok());
    for parts in [
        EwmaVolatilityParts {
            last_price: 0.0,
            ..valid
        },
        EwmaVolatilityParts {
            last_price: f64::NAN,
            ..valid
        },
        EwmaVolatilityParts {
            variance: Some(-1e-300),
            ..valid
        },
        EwmaVolatilityParts {
            variance: Some(f64::INFINITY),
            ..valid
        },
    ] {
        assert!(EwmaVolatility::from_parts(parts).is_err(), "{parts:?}");
    }
    for parts in [
        EmaParts {
            alpha: 0.0,
            value: 1.0,
        },
        EmaParts {
            alpha: 1.000_000_000_000_000_2,
            value: 1.0,
        },
    ] {
        assert!(Ema::from_parts(parts).is_err(), "{parts:?}");
    }
    // The stored average is named as such, not as an observation.
    assert!(matches!(
        Ema::from_parts(EmaParts {
            alpha: 0.5,
            value: f64::NEG_INFINITY,
        }),
        Err(Error::NotFinite {
            input: Input::Average,
            ..
        })
    ));
    Ok(())
}

#[test]
fn test_ema_rejects_bad_inputs_and_stays_finite() -> TestResult {
    for alpha in [0.0, -0.1, 1.5, f64::NAN, 1e-310] {
        assert!(Ema::new(alpha).is_err(), "{alpha}");
    }
    let mut ema = Ema::new(0.3)?;
    assert!(ema.value().is_none());
    assert!(matches!(
        ema.update(f64::NAN),
        Err(Error::NotFinite {
            input: Input::Observation,
            ..
        })
    ));
    assert!(ema.value().is_none());
    let mut out = [7.0; 3];
    assert!(matches!(
        ema.update_all(&[1.0, f64::INFINITY, 2.0], &mut out),
        Err(Error::InvalidObservation { index: 1, .. })
    ));
    assert!(matches!(
        ema.update_all(&[1.0, 2.0], &mut out),
        Err(Error::LengthMismatch {
            expected: 2,
            actual: 3,
            ..
        })
    ));
    assert!(ema.value().is_none());
    assert_eq!(out, [7.0; 3]);
    // Alternating extremes: the convex update never overflows.
    for x in [f64::MAX, -f64::MAX, f64::MAX, -f64::MAX] {
        assert!(ema.update(x)?.is_finite());
    }
    Ok(())
}

#[test]
fn test_ema_of_a_long_constant_series_stays_within_its_documented_error() -> TestResult {
    // The exact average is the constant; each step's rounding decays over
    // about 1/α steps, so the error settles below ε/α, relative.
    for (alpha, steps) in [(2.0 / 21.0, 10_000), (2.0 / 1001.0, 100_000)] {
        for x in [0.7, 1.3, -101.1] {
            let mut ema = Ema::new(alpha)?;
            let mut worst = 0.0_f64;
            for _ in 0..steps {
                worst = worst.max((ema.update(x)? - x).abs());
            }
            let bound = f64::EPSILON / alpha * x.abs();
            assert!(worst <= bound, "α {alpha}, {x}: {worst:e} above {bound:e}");
        }
    }
    Ok(())
}
