//! `validate::benjamini_hochberg` against its source's worked example,
//! exact thresholds, the step-up property and its error paths.

use std::error::Error as StdError;

use moru_quant::validate;
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

/// The ordered p-values of the source's example: Y. Benjamini, Y.
/// Hochberg, *J. of the Royal Statistical Society B* 57(1), 1995, section
/// 3.2, p. 295 (read 2026-12-13). At `q* = 0.05` the procedure rejects the
/// four smallest, `P₍₄₎ = 0.0095 ≤ (4/15)·0.05`.
const EXAMPLE: [f64; 15] = [
    0.0001, 0.0004, 0.0019, 0.0095, 0.0201, 0.0278, 0.0298, 0.0344, 0.0459, 0.3240, 0.4262, 0.5719,
    0.6528, 0.7590, 1.000,
];

fn run(p_values: &[f64], level: f64) -> Result<(usize, Vec<bool>), Error> {
    let mut rejected = vec![false; p_values.len()];
    let k = validate::benjamini_hochberg(p_values, level, &mut rejected)?;
    Ok((k, rejected))
}

#[test]
fn test_benjamini_hochberg_matches_its_source_example_in_any_order() -> TestResult {
    let (k, rejected) = run(&EXAMPLE, 0.05)?;
    assert_eq!(k, 4);
    assert_eq!(rejected, (0..15).map(|i| i < 4).collect::<Vec<_>>());
    // The same family in another order rejects the same hypotheses.
    let order = [14, 3, 9, 0, 7, 12, 1, 5, 10, 2, 13, 6, 8, 11, 4];
    let shuffled: Vec<f64> = order.iter().map(|&i| EXAMPLE[i]).collect();
    let (k, rejected) = run(&shuffled, 0.05)?;
    assert_eq!(k, 4);
    for (position, &i) in order.iter().enumerate() {
        assert_eq!(rejected[position], i < 4, "p-value {}", EXAMPLE[i]);
    }
    Ok(())
}

#[test]
fn test_benjamini_hochberg_thresholds_are_inclusive_and_step_up() -> TestResult {
    // m = 4, q = 0.5: thresholds 0.125, 0.25, 0.375, 0.5, all exact.
    assert_eq!(run(&[0.125, 1.0, 1.0, 1.0], 0.5)?.0, 1);
    let above = 0.125_f64.next_up();
    assert_eq!(run(&[above, 1.0, 1.0, 1.0], 0.5)?.0, 0);
    // Step-up: P₍₁₎ and P₍₂₎ miss their thresholds, yet P₍₃₎ meets its
    // own, so all three are rejected, and the ties together.
    let (k, rejected) = run(&[0.375, 1.0, 0.375, 0.375], 0.5)?;
    assert_eq!(k, 3);
    assert_eq!(rejected, [true, false, true, true]);
    // Just above P₍₃₎'s threshold, and with P₍₄₎ above its own, nothing.
    let near = 0.375_f64.next_up();
    assert_eq!(run(&[near, 0.6, near, near], 0.5)?.0, 0);
    // Rejecting everything: P₍ₘ₎ = q.
    assert_eq!(run(&[0.5, 0.5, 0.5, 0.5], 0.5)?.0, 4);
    Ok(())
}

#[test]
fn test_benjamini_hochberg_grows_with_the_level() -> TestResult {
    let mut previous = 0;
    for step in 0..=100_u32 {
        let level = f64::from(step) / 100.0;
        let (k, rejected) = run(&EXAMPLE, level)?;
        assert!(k >= previous, "{k} below {previous} at {level}");
        assert_eq!(rejected.iter().filter(|&&r| r).count(), k);
        previous = k;
    }
    assert_eq!(previous, 15, "q = 1 rejects every p-value up to 1");
    Ok(())
}

#[test]
fn test_benjamini_hochberg_edge_levels_and_empty_family() -> TestResult {
    // q = 0 rejects only p-values of exactly zero.
    let (k, rejected) = run(&[0.0, 1e-300, 0.0], 0.0)?;
    assert_eq!((k, rejected), (2, vec![true, false, true]));
    assert_eq!(run(&[], 0.05)?, (0, Vec::new()));
    // A rejection mask from an earlier call is overwritten, not added to.
    let mut rejected = vec![true; 3];
    assert_eq!(
        validate::benjamini_hochberg(&[0.9, 0.8, 0.7], 0.05, &mut rejected)?,
        0
    );
    assert_eq!(rejected, [false; 3]);
    Ok(())
}

#[test]
fn test_benjamini_hochberg_rejects_bad_inputs_and_writes_nothing() {
    let mut rejected = [true; 3];
    for level in [-0.01, 1.01, f64::NAN] {
        let result = validate::benjamini_hochberg(&[0.1, 0.2, 0.3], level, &mut rejected);
        assert!(
            matches!(
                result,
                Err(Error::OutOfRange {
                    input: Input::FalseDiscoveryRate,
                    ..
                } | Error::NotFinite {
                    input: Input::FalseDiscoveryRate,
                    ..
                })
            ),
            "{result:?} for level {level}"
        );
    }
    let mut short = [true; 2];
    // The level is checked before the lengths.
    assert!(matches!(
        validate::benjamini_hochberg(&[0.1, 0.2, 0.3], 2.0, &mut short),
        Err(Error::OutOfRange {
            input: Input::FalseDiscoveryRate,
            ..
        })
    ));
    assert!(matches!(
        validate::benjamini_hochberg(&[0.1, 0.2, 0.3], 0.05, &mut short),
        Err(Error::LengthMismatch {
            expected: 3,
            actual: 2,
            ..
        })
    ));
    // The lengths are checked before the elements.
    assert!(matches!(
        validate::benjamini_hochberg(&[0.1, f64::NAN, 0.3], 0.05, &mut short),
        Err(Error::LengthMismatch { .. })
    ));
    let error = validate::benjamini_hochberg(&[0.1, -0.5, 0.3], 0.05, &mut rejected)
        .err()
        .map(|error| error.to_string());
    assert_eq!(
        error.as_deref(),
        Some(
            "p-value at index 1 must be a finite number from 0.0 to 1.0, got -0.5; \
             repair or remove that element"
        )
    );
    for (bad, index) in [(f64::NAN, 0), (-1e-9, 1), (1.0_f64.next_up(), 2)] {
        let mut p = [0.1, 0.2, 0.3];
        p[index] = bad;
        let result = validate::benjamini_hochberg(&p, 0.05, &mut rejected);
        assert!(
            matches!(
                result,
                Err(Error::InvalidElement {
                    input: Input::PValue,
                    index: i,
                    ..
                }) if i == index
            ),
            "{result:?} for {bad} at {index}"
        );
    }
    assert_eq!(rejected, [true; 3], "nothing written on error");
    assert_eq!(short, [true; 2], "nothing written on error");
}
