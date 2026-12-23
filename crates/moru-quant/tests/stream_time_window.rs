//! `stream::TimeWindow` against `tests/vectors/stream.txt` (an independent
//! decimal script), the drift of its running sum over 10⁶ updates, the
//! streaming / slice / state-parts agreement of R10, a full buffer, and the
//! error paths.

use std::error::Error as StdError;
use std::num::NonZeroU64;

use moru_quant::stream::{TimeWindow, TimeWindowParts, TimeWindowValue};
use moru_quant::{Error, Input};

mod common;

use common::rng::Rng;

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/stream.txt");

/// Tolerance of the sum against the script, relative to `Σ|x|` of the
/// window (`Σ|x| / count` for the mean): the few `f64::EPSILON`
/// `TimeWindow`'s documentation states.
const SUM_TOLERANCE: f64 = 8.0 * f64::EPSILON;

/// Buffer length for the reference series: above the densest window any
/// of them has.
const CAPACITY: usize = 256;

/// Fixed so that every run draws the same series.
const SEED: u64 = 0x7469_6d65_7769_6e01;

fn span_of(units: u64) -> Result<NonZeroU64, Box<dyn StdError>> {
    Ok(NonZeroU64::new(units).ok_or("zero span")?)
}

/// One named series of the vector file.
struct Series {
    name: String,
    span: u64,
    times: Vec<i64>,
    observations: Vec<f64>,
    expected: Vec<(f64, f64, usize)>,
}

fn series() -> Result<Vec<Series>, Box<dyn StdError>> {
    let mut out: Vec<Series> = Vec::new();
    for line in VECTORS.lines().filter(|l| l.starts_with("time_window ")) {
        let f: Vec<&str> = line.split(' ').collect();
        if out.last().is_none_or(|s| s.name != f[1]) {
            out.push(Series {
                name: f[1].to_owned(),
                span: f[2].parse()?,
                times: Vec::new(),
                observations: Vec::new(),
                expected: Vec::new(),
            });
        }
        let s = out.last_mut().ok_or("no series")?;
        s.times.push(f[3].parse()?);
        s.observations.push(f[4].parse()?);
        s.expected
            .push((f[5].parse()?, f[6].parse()?, f[7].parse()?));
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
fn test_time_window_matches_reference_script() -> TestResult {
    let all = series()?;
    assert_eq!(all.len(), 6);
    for s in &all {
        let mut buffer = [(0, 0.0); CAPACITY];
        let mut window = TimeWindow::new(&mut buffer, span_of(s.span)?)?;
        for (t, (&time, &x)) in s.times.iter().zip(&s.observations).enumerate() {
            let value = window.update(time, x)?;
            let (sum, mean, count) = s.expected[t];
            let what = format!("{} at {t}", s.name);
            assert_eq!(value.count, count, "{what}");
            let magnitude: f64 = s.observations[t + 1 - count..=t]
                .iter()
                .map(|x| x.abs())
                .sum();
            check(
                &format!("{what} sum"),
                value.sum,
                sum,
                SUM_TOLERANCE * magnitude,
            )?;
            let n = f64::from(u32::try_from(count)?);
            check(
                &format!("{what} mean"),
                value.mean,
                mean,
                SUM_TOLERANCE * magnitude / n,
            )?;
        }
    }
    Ok(())
}

/// A compensated sum computed from scratch (two-sum accumulation).
fn fresh_sum(values: impl Iterator<Item = f64>) -> f64 {
    let (mut sum, mut error) = (0.0_f64, 0.0_f64);
    for x in values {
        let total = sum + x;
        let virtual_x = total - sum;
        error += (sum - (total - virtual_x)) + (x - virtual_x);
        sum = total;
    }
    sum + error
}

#[test]
fn test_time_window_sum_does_not_drift_over_a_million_updates() -> TestResult {
    const SPAN: u64 = 300;
    const UPDATES: usize = 1_000_000;
    let mut rng = Rng::new(SEED);
    let mut history: Vec<(i64, f64)> = Vec::with_capacity(UPDATES);
    let mut buffer = [(0, 0.0); 512];
    let mut window = TimeWindow::new(&mut buffer, span_of(SPAN)?)?;
    let (mut time, mut level) = (0_i64, 0.0);
    for t in 0..UPDATES {
        time += i64::try_from(1 + rng.below(3))?;
        // A slow drift plus noise of mixed magnitudes, so additions and
        // removals cancel unevenly.
        level += rng.uniform(-1.0, 1.01);
        let x = level + rng.uniform(-1e3, 1e3) * rng.unit();
        history.push((time, x));
        let value = window.update(time, x)?;
        if t % 997 == 0 || t + 1 == UPDATES {
            let start = history.len() - value.count;
            let in_window = &history[start..];
            assert!(in_window.iter().all(|&(s, _)| time.abs_diff(s) < SPAN));
            assert!(start == 0 || time.abs_diff(history[start - 1].0) >= SPAN);
            let magnitude: f64 = in_window.iter().map(|(_, x)| x.abs()).sum();
            check(
                &format!("sum after {} updates", t + 1),
                value.sum,
                fresh_sum(in_window.iter().map(|&(_, x)| x)),
                4.0 * f64::EPSILON * magnitude,
            )?;
        }
    }
    Ok(())
}

fn bits(values: &[TimeWindowValue]) -> Vec<(u64, u64, usize)> {
    values
        .iter()
        .map(|v| (v.sum.to_bits(), v.mean.to_bits(), v.count))
        .collect()
}

#[test]
fn test_time_window_streaming_slice_and_parts_agree() -> TestResult {
    let mut rng = Rng::new(SEED ^ 1);
    for _ in 0..40 {
        // Steps of at least one unit, so a span of `s` holds at most `s`
        // observations and a buffer of `s` or more never fills.
        let span = 1 + rng.below(20);
        let capacity = usize::try_from(span + rng.below(4))?;
        let n = 1 + usize::try_from(rng.below(300))?;
        let mut time = 0_i64;
        let mut times = Vec::with_capacity(n);
        let mut values = Vec::with_capacity(n);
        for _ in 0..n {
            time += i64::try_from(1 + rng.below(4))?;
            times.push(time);
            // Occasional large values, so recomputations on cancellation
            // happen between scheduled ones.
            values.push(if rng.below(30) == 0 {
                rng.uniform(-1e30, 1e30)
            } else {
                rng.uniform(-50.0, 150.0)
            });
        }
        let mut streaming_buffer = vec![(0, 0.0); capacity];
        let mut streaming = TimeWindow::new(&mut streaming_buffer, span_of(span)?)?;
        let expected: Vec<TimeWindowValue> = times
            .iter()
            .zip(&values)
            .map(|(&t, &x)| streaming.update(t, x))
            .collect::<Result<_, _>>()?;
        let final_parts = streaming.parts();
        let cut = 1 + usize::try_from(rng.below(u64::try_from(n)?))?;
        let mut out = vec![TimeWindowValue::default(); n];
        let mut buffer = vec![(0, 0.0); capacity];
        let parts = {
            let mut sliced = TimeWindow::new(&mut buffer, span_of(span)?)?;
            sliced.update_all(&times[..cut], &values[..cut], &mut out[..cut])?;
            sliced.parts().ok_or("no state after observations")?
        };
        let mut copy = buffer.clone();
        let mut resumed = TimeWindow::from_parts(&mut copy, parts)?;
        resumed.update_all(&times[cut..], &values[cut..], &mut out[cut..])?;
        assert_eq!(bits(&out), bits(&expected));
        assert_eq!(resumed.parts(), final_parts);
    }
    Ok(())
}

#[test]
fn test_time_window_full_buffer_is_an_error_that_changes_nothing() -> TestResult {
    let mut buffer = [(0, 0.0); 3];
    let mut window = TimeWindow::new(&mut buffer, span_of(100)?)?;
    for t in [0, 50, 60] {
        window.update(t, 1.0)?;
    }
    let before = window.parts();
    assert!(matches!(
        window.update(70, 1.0),
        Err(Error::WindowFull {
            capacity: 3,
            time: 70,
            ..
        })
    ));
    // In a slice, the first observation that does not fit is named: 100
    // fits once the one at 0 has left (100 − 0 is not below 100), 101
    // does not.
    let mut out = [TimeWindowValue::default(); 2];
    assert!(matches!(
        window.update_all(&[100, 101], &[2.0, 3.0], &mut out),
        Err(Error::WindowFull { time: 101, .. })
    ));
    assert_eq!(window.parts(), before);
    assert_eq!(out, [TimeWindowValue::default(); 2]);
    // At 150 the one at 50 has left too: both fit.
    window.update_all(&[100, 150], &[2.0, 3.0], &mut out)?;
    assert_eq!(out[1].count, 3);
    check("sum", out[1].sum, 6.0, 0.0)?;
    Ok(())
}

#[test]
fn test_time_window_rejects_bad_inputs_without_changing_state() -> TestResult {
    let mut empty: [(i64, f64); 0] = [];
    assert!(matches!(
        TimeWindow::new(&mut empty, span_of(1)?),
        Err(Error::CountTooSmall {
            input: Input::WindowCapacity,
            ..
        })
    ));
    let mut buffer = [(0, 0.0); 4];
    let mut window = TimeWindow::new(&mut buffer, span_of(10)?)?;
    window.update(5, 1.0)?;
    let before = window.parts();
    assert!(matches!(
        window.update(5, 1.0),
        Err(Error::TimeNotIncreasing {
            previous: 5,
            time: 5,
            ..
        })
    ));
    assert!(window.update(6, f64::NAN).is_err());
    assert!(window.update(6, 1e101).is_err());
    let mut out = [TimeWindowValue::default(); 2];
    let cases: [(&[i64], &[f64], usize); 5] = [
        (&[6, 7], &[1.0], 2),
        (&[6, 7], &[1.0, 2.0], 1),
        (&[6, 7], &[1.0, f64::INFINITY], 2),
        (&[5, 7], &[1.0, 2.0], 2),
        (&[7, 7], &[1.0, 2.0], 2),
    ];
    for (times, values, len) in cases {
        let result = window.update_all(times, values, &mut out[..len]);
        assert!(result.is_err(), "{times:?} {values:?} {len}");
    }
    assert_eq!(window.parts(), before);
    assert_eq!(out, [TimeWindowValue::default(); 2]);
    Ok(())
}

#[test]
fn test_time_window_from_parts_rejects_invalid_state() -> TestResult {
    // A wrapped window: the oldest at index 1, the newest at index 0.
    let valid = TimeWindowParts {
        capacity: 3,
        span: span_of(10)?,
        next: 1,
        len: 3,
        total: 6.0,
        total_compensation: 0.0,
        absolute: 6.0,
        absolute_compensation: 0.0,
        magnitude: 6.0,
    };
    let mut buffer = [(9, 3.0), (2, 1.0), (5, 2.0)];
    assert!(TimeWindow::from_parts(&mut buffer, valid).is_ok());
    // Read from index 1, the times 9, 2, 7 do not increase.
    let mut unordered = [(7, 3.0), (9, 1.0), (2, 2.0)];
    assert!(matches!(
        TimeWindow::from_parts(&mut unordered, valid),
        Err(Error::InvalidParts { .. })
    ));
    for parts in [
        TimeWindowParts {
            capacity: 4,
            ..valid
        },
        TimeWindowParts { len: 0, ..valid },
        TimeWindowParts { len: 4, ..valid },
        TimeWindowParts { next: 3, ..valid },
        // Equal to the valid `next` modulo the capacity, so only the bound
        // on `next` refuses it.
        TimeWindowParts { next: 4, ..valid },
    ] {
        assert!(matches!(
            TimeWindow::from_parts(&mut buffer, parts),
            Err(Error::InvalidParts { .. })
        ));
    }
    // The oldest (2) is 7 units before the newest (9): outside a span of 7.
    let narrow = TimeWindowParts {
        span: span_of(7)?,
        ..valid
    };
    assert!(matches!(
        TimeWindow::from_parts(&mut buffer, narrow),
        Err(Error::InvalidParts { .. })
    ));
    for parts in [
        TimeWindowParts {
            total: f64::NAN,
            ..valid
        },
        TimeWindowParts {
            absolute_compensation: f64::INFINITY,
            ..valid
        },
        TimeWindowParts {
            magnitude: f64::NAN,
            ..valid
        },
    ] {
        assert!(TimeWindow::from_parts(&mut buffer, parts).is_err());
    }
    let mut bad_value = [(9, 3.0), (2, f64::NAN), (5, 2.0)];
    assert!(matches!(
        TimeWindow::from_parts(&mut bad_value, valid),
        Err(Error::InvalidObservation { index: 1, .. })
    ));
    // Slots outside a window that is not full are not read.
    let mut unused = [(9, 3.0), (2, f64::NAN), (5, 2.0)];
    let short = TimeWindowParts {
        len: 2,
        total: 5.0,
        absolute: 5.0,
        magnitude: 5.0,
        ..valid
    };
    assert!(TimeWindow::from_parts(&mut unused, short).is_ok());
    let fresh = TimeWindow::new(&mut unused, span_of(1)?)?;
    assert_eq!(fresh.parts(), None);
    Ok(())
}

#[test]
fn test_time_window_recomputes_when_magnitudes_cancel() -> TestResult {
    // Window [1, 1] at times 0 and 1 in a buffer of 4; adding 1 at time 2
    // makes Σ|x| = 3, and the sums are recomputed (the magnitude becoming
    // Σ|x| of the window) exactly when 8c·eps·magnitude exceeds it,
    // magnitude being 1 more than the one restored.
    let threshold = 3.0 / (8.0 * 4.0 * f64::EPSILON);
    // At equality it is not: with 31 restored, Σ|x| becomes 32, exactly
    // 8·4·2^-52·2^52 (2^52 = 4_503_599_627_370_496).
    let equal = (4_503_599_627_370_496.0, 31.0, false);
    for (magnitude, absolute, recomputed) in [
        (threshold * 1.01, 2.0, true),
        (threshold * 0.99, 2.0, false),
        equal,
    ] {
        let mut buffer = [(0, 1.0), (1, 1.0), (0, 0.0), (0, 0.0)];
        let mut window = TimeWindow::from_parts(
            &mut buffer,
            TimeWindowParts {
                capacity: 4,
                span: span_of(10)?,
                next: 2,
                len: 2,
                total: 2.0,
                total_compensation: 0.0,
                absolute,
                absolute_compensation: 0.0,
                magnitude: magnitude - 1.0,
            },
        )?;
        window.update(2, 1.0)?;
        let after = window.parts().ok_or("no state")?.magnitude;
        assert_eq!(
            after.to_bits() == 3.0_f64.to_bits(),
            recomputed,
            "{magnitude:e}"
        );
    }
    Ok(())
}

#[test]
fn test_time_window_recomputes_when_the_buffer_wraps() -> TestResult {
    // Buffer of 3, span 2: each update leaves two observations. Without a
    // recomputation `magnitude` would add up every |x| written (1 + 2 + 4
    // after three updates); the third write wraps the buffer, and the
    // recomputation sets it to Σ|x| of the window, 2 + 4.
    let mut buffer = [(0, 0.0); 3];
    let mut window = TimeWindow::new(&mut buffer, span_of(2)?)?;
    for (time, x) in [(0, 1.0), (1, -2.0)] {
        window.update(time, x)?;
    }
    assert_eq!(window.parts().ok_or("no state")?.magnitude, 3.0);
    window.update(2, 4.0)?;
    assert_eq!(window.parts().ok_or("no state")?.magnitude, 6.0);
    Ok(())
}
