//! `stream::Rolling` against `tests/vectors/stream.txt` (an independent
//! decimal script), the drift of its running sum over 10⁶ updates, the
//! streaming / slice / state-parts agreement of R10, and the error paths.

use std::error::Error as StdError;

use moru_quant::stream::{MAX_OBSERVATION, Rolling, RollingParts, RollingValue};
use moru_quant::{Error, Input};

mod common;

use common::rng::Rng;

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/stream.txt");

/// Tolerance of the sum against the script, relative to `Σ|x|` of the
/// window (`Σ|x| / n` for the mean): the few `f64::EPSILON` `Rolling`'s
/// documentation states.
const SUM_TOLERANCE: f64 = 8.0 * f64::EPSILON;

/// Tolerance of the variance against the script, relative to the scale
/// `Rolling`'s documentation states: for the variance
/// `n / (n − 1)` times the square of the window's range, which bounds
/// `Σd² / (n − 1)` for a shift in the window.
const ROLLING_TOLERANCE: f64 = 8.0 * f64::EPSILON;

/// Fixed so that every run draws the same series.
const SEED: u64 = 0x726f_6c6c_696e_6701;

/// One named series of the vector file.
struct Series {
    name: String,
    window: usize,
    observations: Vec<f64>,
    expected: Vec<Option<[String; 4]>>,
}

fn series() -> Result<Vec<Series>, Box<dyn StdError>> {
    let mut out: Vec<Series> = Vec::new();
    for line in VECTORS.lines().filter(|l| l.starts_with("rolling ")) {
        let f: Vec<&str> = line.split(' ').collect();
        if out.last().is_none_or(|s| s.name != f[1]) {
            out.push(Series {
                name: f[1].to_owned(),
                window: f[2].parse()?,
                observations: Vec::new(),
                expected: Vec::new(),
            });
        }
        let s = out.last_mut().ok_or("no series")?;
        s.observations.push(f[3].parse()?);
        s.expected.push(match f[4] {
            "none" => None,
            _ => Some([f[4], f[5], f[6], f[7]].map(str::to_owned)),
        });
    }
    Ok(out)
}

fn check(what: &str, actual: f64, expected: f64, bound: f64) -> TestResult {
    if (actual - expected).abs() <= bound {
        Ok(())
    } else {
        Err(format!("{what}: {actual:e}, expected {expected:e}, bound {bound:e}").into())
    }
}

#[test]
fn test_rolling_matches_reference_script() -> TestResult {
    let all = series()?;
    assert_eq!(all.len(), 9);
    for s in &all {
        let mut buffer = vec![0.0; s.window];
        let mut rolling = Rolling::new(&mut buffer)?;
        for (t, (&x, expected)) in s.observations.iter().zip(&s.expected).enumerate() {
            let actual = rolling.update(x)?;
            let what = format!("{} at {t}", s.name);
            let (Some(a), Some(e)) = (actual, expected) else {
                if actual.is_some() || expected.is_some() {
                    return Err(format!("{what}: {actual:?} vs {expected:?}").into());
                }
                continue;
            };
            let window = &s.observations[t + 1 - s.window..=t];
            let n = f64::from(u32::try_from(s.window)?);
            let magnitude: f64 = window.iter().map(|x| x.abs()).sum();
            let low = window.iter().copied().fold(f64::INFINITY, f64::min);
            let high = window.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let spread = n / (n - 1.0) * (high - low) * (high - low);
            let [sum, mean, sd, z] = e;
            check(
                &format!("{what} sum"),
                a.sum,
                sum.parse()?,
                SUM_TOLERANCE * magnitude,
            )?;
            check(
                &format!("{what} mean"),
                a.mean,
                mean.parse()?,
                SUM_TOLERANCE * magnitude / n,
            )?;
            let sd: f64 = sd.parse()?;
            check(
                &format!("{what} variance"),
                a.std_dev * a.std_dev,
                sd * sd,
                ROLLING_TOLERANCE * spread,
            )?;
            match (a.z_score, z.as_str()) {
                (None, "none") => {}
                (Some(az), ez) if ez != "none" => {
                    // The variance's relative error, carried into z, plus
                    // that of the mean's deviation, which the window's
                    // range bounds, not its level.
                    let relative = ROLLING_TOLERANCE * spread / (sd * sd);
                    let ez: f64 = ez.parse()?;
                    let bound = ez.abs() * relative + SUM_TOLERANCE * (high - low) / sd;
                    check(&format!("{what} z"), az, ez, bound.max(f64::EPSILON))?;
                }
                (az, ez) => return Err(format!("{what} z: {az:?} vs {ez}").into()),
            }
        }
    }
    Ok(())
}

/// A compensated sum computed from scratch (two-sum accumulation).
fn fresh_sum(values: &[f64]) -> f64 {
    let (mut sum, mut error) = (0.0_f64, 0.0_f64);
    for &x in values {
        let total = sum + x;
        let virtual_x = total - sum;
        error += (sum - (total - virtual_x)) + (x - virtual_x);
        sum = total;
    }
    sum + error
}

#[test]
fn test_rolling_sum_does_not_drift_over_a_million_updates() -> TestResult {
    const WINDOW: usize = 100;
    const UPDATES: usize = 1_000_000;
    let mut rng = Rng::new(SEED);
    let mut history = vec![0.0; WINDOW];
    let mut buffer = [0.0; WINDOW];
    let mut rolling = Rolling::new(&mut buffer)?;
    let mut level = 0.0;
    for t in 0..UPDATES {
        // A slow drift plus noise of mixed magnitudes, so additions and
        // removals cancel unevenly.
        level += rng.uniform(-1.0, 1.01);
        let x = level + rng.uniform(-1e3, 1e3) * rng.unit();
        history[t % WINDOW] = x;
        let value = rolling.update(x)?;
        if t + 1 >= WINDOW && (t % 997 == 0 || t + 1 == UPDATES) {
            let value = value.ok_or("full window gave no value")?;
            let magnitude: f64 = history.iter().map(|v| v.abs()).sum();
            check(
                &format!("sum after {} updates", t + 1),
                value.sum,
                fresh_sum(&history),
                4.0 * f64::EPSILON * magnitude,
            )?;
        }
    }
    Ok(())
}

fn bits(values: &[Option<RollingValue>]) -> Vec<Option<[u64; 4]>> {
    values
        .iter()
        .map(|v| {
            v.map(|v| {
                [
                    v.sum.to_bits(),
                    v.mean.to_bits(),
                    v.std_dev.to_bits(),
                    v.z_score.map_or(u64::MAX, f64::to_bits),
                ]
            })
        })
        .collect()
}

#[test]
fn test_rolling_streaming_slice_and_parts_agree() -> TestResult {
    let mut rng = Rng::new(SEED ^ 1);
    for _ in 0..30 {
        let window = 2 + usize::try_from(rng.below(20))?;
        let n = 1 + usize::try_from(rng.below(300))?;
        let values: Vec<f64> = (0..n).map(|_| rng.uniform(-50.0, 150.0)).collect();
        let mut streaming_buffer = vec![0.0; window];
        let mut streaming = Rolling::new(&mut streaming_buffer)?;
        let expected: Vec<Option<RollingValue>> = values
            .iter()
            .map(|&x| streaming.update(x))
            .collect::<Result<_, _>>()?;
        let final_parts = streaming.parts();
        // Slice form up to a cut, then parts restored over a copy of
        // the buffer, as a caller that persists both would.
        let cut = 1 + usize::try_from(rng.below(u64::try_from(n)?))?;
        let mut out = vec![None; n];
        let mut buffer = vec![0.0; window];
        let parts = {
            let mut sliced = Rolling::new(&mut buffer)?;
            sliced.update_all(&values[..cut], &mut out[..cut])?;
            sliced.parts().ok_or("no state after observations")?
        };
        let mut copy = buffer.clone();
        let mut resumed = Rolling::from_parts(&mut copy, parts)?;
        resumed.update_all(&values[cut..], &mut out[cut..])?;
        assert_eq!(bits(&out), bits(&expected));
        assert_eq!(resumed.parts(), final_parts);
    }
    Ok(())
}

#[test]
fn test_rolling_z_score_does_not_lose_a_small_spread_on_a_high_level() -> TestResult {
    // The window {L, L, L + step} has z = (n − 1)/√n = 2/√3 at any level.
    let expected = 2.0 / 3.0_f64.sqrt();
    for (level, step) in [(1e15, 0.125), (1.8e9, 1.0), (7e4, 0.015_625)] {
        let mut buffer = [0.0; 3];
        let mut rolling = Rolling::new(&mut buffer)?;
        for x in [level, level] {
            rolling.update(x)?;
        }
        let value = rolling.update(level + step)?.ok_or("window not full")?;
        let z = value.z_score.ok_or("no z-score")?;
        check(&format!("{level:e}"), z, expected, 8.0 * f64::EPSILON)?;
    }
    Ok(())
}

#[test]
fn test_rolling_of_a_constant_window_has_no_z_score() -> TestResult {
    let mut buffer = [0.0; 4];
    let mut rolling = Rolling::new(&mut buffer)?;
    for _ in 0..3 {
        assert!(rolling.update(-7.5)?.is_none());
    }
    for _ in 0..5 {
        let value = rolling.update(-7.5)?.ok_or("no value")?;
        assert_eq!(value.std_dev.to_bits(), 0.0_f64.to_bits());
        assert_eq!(value.z_score, None);
        check("mean", value.mean, -7.5, 0.0)?;
    }
    Ok(())
}

#[test]
fn test_rolling_rejects_bad_inputs_without_changing_state() -> TestResult {
    for len in [0, 1] {
        let mut buffer = vec![0.0; len];
        assert!(matches!(
            Rolling::new(&mut buffer),
            Err(Error::CountTooSmall {
                input: Input::WindowLength,
                min: 2,
                ..
            })
        ));
    }
    let mut buffer = [0.0; 3];
    let mut rolling = Rolling::new(&mut buffer)?;
    rolling.update(1.0)?;
    rolling.update(2.0)?;
    let before = rolling.parts();
    let above = f64::from_bits(MAX_OBSERVATION.to_bits() + 1);
    for x in [f64::NAN, f64::INFINITY, above, -above] {
        assert!(rolling.update(x).is_err(), "{x}");
    }
    let mut out = [None; 3];
    assert!(matches!(
        rolling.update_all(&[3.0, 4.0], &mut out),
        Err(Error::LengthMismatch {
            expected: 2,
            actual: 3,
            ..
        })
    ));
    assert!(matches!(
        rolling.update_all(&[3.0, 4.0, f64::NAN], &mut out),
        Err(Error::InvalidObservation { index: 2, .. })
    ));
    assert_eq!(rolling.parts(), before);
    assert_eq!(out, [None; 3]);
    // The bounds themselves are accepted, and stay finite.
    for x in [
        MAX_OBSERVATION,
        -MAX_OBSERVATION,
        MAX_OBSERVATION,
        -MAX_OBSERVATION,
    ] {
        let value = rolling.update(x)?.ok_or("no value")?;
        assert!(
            value.sum.is_finite() && value.std_dev.is_finite(),
            "{value:?}"
        );
    }
    // The window lives in the caller's buffer: the last three observations,
    // the oldest overwritten in place.
    assert_eq!(
        buffer.map(f64::to_bits),
        [-MAX_OBSERVATION, MAX_OBSERVATION, -MAX_OBSERVATION].map(f64::to_bits)
    );
    Ok(())
}

#[test]
fn test_rolling_from_parts_rejects_invalid_state() -> TestResult {
    let valid = RollingParts {
        window: 3,
        next: 2,
        len: 2,
        shift: 1.0,
        total: 3.0,
        total_compensation: 0.0,
        deviations: 1.0,
        deviations_compensation: 0.0,
        squares: 1.0,
        squares_compensation: 0.0,
        magnitude: 1.0,
    };
    let mut buffer = [1.0, 2.0, 0.0];
    assert!(Rolling::from_parts(&mut buffer, valid).is_ok());
    for parts in [
        RollingParts { window: 4, ..valid },
        RollingParts { len: 0, ..valid },
        RollingParts { len: 4, ..valid },
        RollingParts { next: 1, ..valid },
        RollingParts {
            next: 3,
            len: 3,
            ..valid
        },
    ] {
        assert!(matches!(
            Rolling::from_parts(&mut buffer, parts),
            Err(Error::InvalidParts { .. })
        ));
    }
    let nan_shift = RollingParts {
        shift: f64::NAN,
        ..valid
    };
    // Named as the shift, not as an observation.
    let message = Rolling::from_parts(&mut buffer, nan_shift).map_err(|e| e.to_string());
    assert!(message.is_err_and(|m| m.starts_with("shift must be")));
    for parts in [
        RollingParts {
            deviations_compensation: f64::INFINITY,
            ..valid
        },
        RollingParts {
            total: f64::NAN,
            ..valid
        },
        RollingParts {
            squares: f64::NAN,
            ..valid
        },
        RollingParts {
            magnitude: f64::INFINITY,
            ..valid
        },
    ] {
        assert!(
            Rolling::from_parts(&mut buffer, parts).is_err(),
            "{parts:?}"
        );
    }
    let mut bad_buffer = [1.0, f64::NAN, 0.0];
    assert!(matches!(
        Rolling::from_parts(&mut bad_buffer, valid),
        Err(Error::InvalidObservation { index: 1, .. })
    ));
    // Unused slots of a window that is not full are not read.
    let mut unused_nan = [1.0, 2.0, f64::NAN];
    assert!(Rolling::from_parts(&mut unused_nan, valid).is_ok());
    let mut short = [1.0];
    assert!(matches!(
        Rolling::from_parts(&mut short, valid),
        Err(Error::CountTooSmall { .. })
    ));
    Ok(())
}

#[test]
fn test_rolling_values_from_unread_sums_stay_defined() -> TestResult {
    // Sums `parts` never reads out: the window [1, 2] with a sum of squares
    // equal to (Σd)²/n (no spread), and a total at the edge of the `f64` range.
    let full = RollingParts {
        window: 2,
        next: 0,
        len: 2,
        shift: 1.0,
        total: 3.0,
        total_compensation: 0.0,
        deviations: 1.0,
        deviations_compensation: 0.0,
        squares: 0.5,
        squares_compensation: 0.0,
        magnitude: 0.0,
    };
    // Window [2, 2]: deviations 2, squares 1.5, so Σd² − (Σd)²/n < 0.
    let mut buffer = [1.0, 2.0];
    let value = Rolling::from_parts(&mut buffer, full)?
        .update(2.0)?
        .ok_or("no value")?;
    assert_eq!(value.std_dev.to_bits(), 0.0_f64.to_bits());
    assert_eq!(value.z_score, None);
    // A total that overflows: the mean is infinite, while z, from the
    // deviations, is (4 − 5/2)/√(20 − 5²/2).
    let mut buffer = [1.0, 2.0];
    let overflowing = RollingParts {
        total: f64::MAX,
        total_compensation: f64::MAX,
        squares: 4.0,
        ..full
    };
    let value = Rolling::from_parts(&mut buffer, overflowing)?
        .update(5.0)?
        .ok_or("no value")?;
    assert!(value.mean.is_infinite(), "{value:?}");
    let z = value.z_score.ok_or("no z-score")?;
    check("z", z, 1.5 / 7.5_f64.sqrt(), f64::EPSILON)?;
    // A window still filling, with a magnitude that forces a
    // recomputation: it reads the slots written, not the unused ones.
    let mut buffer = [1.0, 2.0, f64::NAN, f64::NAN];
    let filling = RollingParts {
        window: 4,
        next: 2,
        total: 3.0,
        squares: 1.0,
        magnitude: 1e300,
        ..full
    };
    let mut rolling = Rolling::from_parts(&mut buffer, filling)?;
    assert_eq!(rolling.update(3.0)?, None);
    let parts = rolling.parts().ok_or("no state")?;
    assert_eq!(parts.shift.to_bits(), 3.0_f64.to_bits());
    assert!(
        parts.total.is_finite() && parts.squares.is_finite(),
        "{parts:?}"
    );
    Ok(())
}

#[test]
fn test_rolling_recomputes_when_the_sum_of_squares_cancels() -> TestResult {
    // Window [0, 1] around shift 0, then 1 replaces 0 without a wrap: the
    // sum of squares becomes 2, and the sums are recomputed around the
    // newest observation (shift 1) exactly when 6n·eps·magnitude exceeds
    // it, magnitude being 1 more than the one restored.
    let threshold = 2.0 / (6.0 * 2.0 * f64::EPSILON);
    // At equality it is not: with 11 restored, the sum of squares becomes
    // 12, exactly 6·2·2^-52·2^52 (2^52 − 1 restored, 1 added).
    let equal = (4_503_599_627_370_495.0, 11.0, false);
    for (magnitude, squares, recomputed) in [
        (threshold * 1.01, 1.0, true),
        (threshold * 0.99, 1.0, false),
        equal,
    ] {
        let mut buffer = [0.0, 1.0];
        let mut rolling = Rolling::from_parts(
            &mut buffer,
            RollingParts {
                window: 2,
                next: 0,
                len: 2,
                shift: 0.0,
                total: 1.0,
                total_compensation: 0.0,
                deviations: 1.0,
                deviations_compensation: 0.0,
                squares,
                squares_compensation: 0.0,
                magnitude,
            },
        )?;
        rolling.update(1.0)?;
        let shift = rolling.parts().ok_or("no state")?.shift;
        assert_eq!(
            shift.to_bits() == 1.0_f64.to_bits(),
            recomputed,
            "{magnitude:e}"
        );
    }
    // A fresh state has no parts to read out.
    let mut buffer = [0.0; 2];
    assert_eq!(Rolling::new(&mut buffer)?.parts(), None);
    Ok(())
}
