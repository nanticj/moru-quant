//! `validate` splits: their invariants over a grid of configurations, a
//! case worked by hand from the definitions, and the error paths.

use std::error::Error as StdError;

use moru_quant::validate::{self, PurgedKFold, Split, WalkForward, Window};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

/// Checks the invariants every split has: ordered, disjoint ranges inside
/// the series, a non-empty test range and some training.
fn check_shape(split: &Split, observations: usize) -> TestResult {
    let ordered = split.train_before.start <= split.train_before.end
        && split.train_before.end <= split.test.start
        && split.test.start < split.test.end
        && split.test.end <= split.train_after.start
        && split.train_after.start <= split.train_after.end
        && split.train_after.end <= observations;
    if !ordered || split.train_len() == 0 {
        return Err(format!("bad split {split:?} of {observations}").into());
    }
    Ok(())
}

/// No training observation's label span `i..=i + h` overlaps the span of a
/// test label, and the embargo follows the test labels.
fn check_purge(split: &Split, horizon: usize, embargo: usize) -> TestResult {
    let last_test_label = split.test.end - 1 + horizon;
    for i in split.train_before.clone() {
        if i + horizon >= split.test.start {
            return Err(format!("{i} leaks into {split:?} (h = {horizon})").into());
        }
    }
    for i in split.train_after.clone() {
        if i <= last_test_label + embargo {
            return Err(
                format!("{i} too close after {split:?} (h = {horizon}, e = {embargo})").into(),
            );
        }
    }
    Ok(())
}

#[test]
fn test_purged_k_fold_invariants_over_a_grid() -> TestResult {
    let mut configurations = 0;
    for observations in [2, 3, 7, 10, 31, 100] {
        for folds in 2..=observations.min(12) {
            for label_horizon in [0, 1, 3, 20] {
                for embargo in [0, 2, 50] {
                    let config = PurgedKFold {
                        observations,
                        folds,
                        label_horizon,
                        embargo,
                    };
                    let Ok(splits) = validate::purged_k_fold(&config) else {
                        continue;
                    };
                    configurations += 1;
                    assert_eq!(splits.len(), folds);
                    let mut rest = splits.clone();
                    rest.next();
                    assert_eq!(rest.len(), folds - 1);
                    let splits: Vec<Split> = splits.collect();
                    assert_eq!(splits.len(), folds);
                    let mut next_test = 0;
                    for split in &splits {
                        check_shape(split, observations)?;
                        check_purge(split, label_horizon, embargo)?;
                        // Tests partition the series in order, lengths
                        // within one of each other.
                        assert_eq!(split.test.start, next_test, "{config:?}");
                        next_test = split.test.end;
                        let base = observations / folds;
                        assert!((base..=base + 1).contains(&split.test.len()), "{config:?}");
                        // Nothing more is dropped than purge and embargo.
                        assert_eq!(
                            split.train_before.end,
                            split.test.start.saturating_sub(label_horizon),
                        );
                        assert_eq!(
                            split.train_after.start,
                            (split.test.end + label_horizon + embargo).min(observations)
                        );
                    }
                    assert_eq!(next_test, observations, "{config:?}");
                }
            }
        }
    }
    assert!(
        configurations > 250,
        "only {configurations} configurations ran"
    );
    Ok(())
}

#[test]
fn test_purged_k_fold_matches_a_hand_worked_case() -> TestResult {
    // 11 observations in 4 folds: lengths 3, 3, 3, 2. A label horizon of 2
    // purges two observations before each test range and two after it;
    // an embargo of 1 drops one more after.
    let splits: Vec<Split> = validate::purged_k_fold(&PurgedKFold {
        observations: 11,
        folds: 4,
        label_horizon: 2,
        embargo: 1,
    })?
    .collect();
    let ranges: Vec<_> = splits
        .iter()
        .map(|s| {
            (
                s.train_before.clone(),
                s.test.clone(),
                s.train_after.clone(),
            )
        })
        .collect();
    assert_eq!(
        ranges,
        [
            (0..0, 0..3, 6..11),
            (0..1, 3..6, 9..11),
            (0..4, 6..9, 11..11),
            (0..7, 9..11, 11..11),
        ]
    );
    Ok(())
}

#[test]
fn test_purged_k_fold_reports_errors() {
    assert!(matches!(
        validate::purged_k_fold(&PurgedKFold {
            observations: 10,
            folds: 1,
            label_horizon: 0,
            embargo: 0,
        }),
        Err(Error::CountTooSmall {
            input: Input::Folds,
            value: 1,
            min: 2,
            ..
        })
    ));
    // One observation per fold is enough.
    let one_each = PurgedKFold {
        observations: 3,
        folds: 3,
        label_horizon: 0,
        embargo: 0,
    };
    assert!(matches!(
        validate::purged_k_fold(&one_each).map(|splits| splits.len()),
        Ok(3)
    ));
    assert!(matches!(
        validate::purged_k_fold(&PurgedKFold {
            observations: 3,
            folds: 4,
            label_horizon: 0,
            embargo: 0,
        }),
        Err(Error::TooFewObservations {
            required: 4,
            actual: 3,
            ..
        })
    ));
    // Folds 0..2 and 2..4: a horizon of 2 leaves the first fold nothing
    // after it, and nothing comes before it.
    assert!(matches!(
        validate::purged_k_fold(&PurgedKFold {
            observations: 4,
            folds: 2,
            label_horizon: 2,
            embargo: 0,
        }),
        Err(Error::EmptyTrainingSet { split: 0, .. })
    ));
    // Saturating sums: a huge embargo empties training after each fold.
    assert!(matches!(
        validate::purged_k_fold(&PurgedKFold {
            observations: 4,
            folds: 2,
            label_horizon: 0,
            embargo: usize::MAX,
        }),
        Err(Error::EmptyTrainingSet { split: 0, .. })
    ));
}

#[test]
fn test_walk_forward_invariants_over_a_grid() -> TestResult {
    let mut configurations = 0;
    for observations in [2, 5, 17, 60] {
        for train in [1, 3, 10] {
            for test in [1, 2, 7] {
                for label_horizon in [0, 1, 4] {
                    for window in [Window::Rolling, Window::Expanding] {
                        let config = WalkForward {
                            observations,
                            train,
                            test,
                            label_horizon,
                            window,
                        };
                        let first = train + label_horizon;
                        let Ok(splits) = validate::walk_forward(&config) else {
                            assert!(observations < first + test, "{config:?}");
                            continue;
                        };
                        configurations += 1;
                        let count = (observations - first) / test;
                        assert_eq!(splits.len(), count, "{config:?}");
                        let mut rest = splits.clone();
                        rest.next();
                        assert_eq!(rest.len(), count - 1, "{config:?}");
                        for (j, split) in splits.enumerate() {
                            check_shape(&split, observations)?;
                            check_purge(&split, label_horizon, 0)?;
                            assert_eq!(split.test, first + j * test..first + (j + 1) * test);
                            assert_eq!(split.train_before.end + label_horizon, split.test.start);
                            assert!(split.train_after.is_empty(), "{config:?}");
                            let start = match window {
                                Window::Rolling => split.train_before.end - train,
                                _ => 0,
                            };
                            assert_eq!(split.train_before.start, start, "{config:?}");
                        }
                    }
                }
            }
        }
    }
    assert!(
        configurations > 100,
        "only {configurations} configurations ran"
    );
    Ok(())
}

#[test]
fn test_walk_forward_reports_errors() {
    let config = WalkForward {
        observations: 10,
        train: 4,
        test: 2,
        label_horizon: 1,
        window: Window::Expanding,
    };
    assert!(matches!(
        validate::walk_forward(&WalkForward { train: 0, ..config }),
        Err(Error::CountTooSmall {
            input: Input::TrainLength,
            ..
        })
    ));
    assert!(matches!(
        validate::walk_forward(&WalkForward { test: 0, ..config }),
        Err(Error::CountTooSmall {
            input: Input::TestLength,
            ..
        })
    ));
    assert!(matches!(
        validate::walk_forward(&WalkForward {
            observations: 6,
            ..config
        }),
        Err(Error::TooFewObservations {
            required: 7,
            actual: 6,
            ..
        })
    ));
    assert!(matches!(
        validate::walk_forward(&WalkForward {
            label_horizon: usize::MAX,
            ..config
        }),
        Err(Error::Overflow { .. })
    ));
    assert!(matches!(
        validate::walk_forward(&WalkForward {
            test: usize::MAX - 4,
            ..config
        }),
        Err(Error::Overflow { .. })
    ));
}
