//! Purged k-fold splits with an embargo.

use super::Split;
use crate::error::{self, Error, Input};

/// Fewest folds: with one, nothing would be left to train on.
const MIN_FOLDS: usize = 2;

/// A purged k-fold configuration.
///
/// Every field is required and the struct is built with a literal, so it
/// is deliberately not `#[non_exhaustive]`: a new input would be a new
/// type or function, not a new field here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PurgedKFold {
    /// Number of labelled observations: those whose label is complete, so
    /// a series of `n` prices with labels over `label_horizon` more has
    /// `n − label_horizon`. The splits index these observations only.
    pub observations: usize,
    /// Number of folds, each the test range of one split; at least `2`
    /// and at most `observations`.
    pub folds: usize,
    /// The label of observation `i` is computed from observations
    /// `i..=i + label_horizon`; `0` when it uses observation `i` alone.
    pub label_horizon: usize,
    /// Number of observations dropped from training after each test range,
    /// beyond those the purge drops.
    pub embargo: usize,
}

/// Purged k-fold splits of `config.observations` observations.
///
/// The series is cut into `folds` contiguous test ranges in order, whose
/// lengths differ by at most one (the first `observations % folds` are
/// one longer). Split `j` tests on fold `j` and trains on every other
/// observation except:
///
/// - **purged before the test range:** observations `i` whose label span
///   `i..=i + label_horizon` reaches the test range, so training before it
///   ends at `test.start − label_horizon`;
/// - **purged after it:** observations whose span overlaps the span of a
///   test label, which ends at `test.end − 1 + label_horizon`;
/// - **embargoed:** the next `embargo` observations after those, so
///   training after the test range starts at
///   `test.end + label_horizon + embargo`, or at the end of the series.
///
/// # Errors
///
/// - [`Error::CountTooSmall`] if `folds` is below `2`;
/// - [`Error::TooFewObservations`] if `observations` is below `folds`
///   (`required` and `actual` count observations);
/// - [`Error::EmptyTrainingSet`] if a split would have no training
///   observations, with the first such split.
///
/// # Complexity
///
/// `O(folds)` here, to check every split's training ranges; constant time
/// for each split produced. No allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::validate::{self, PurgedKFold};
///
/// let splits: Vec<_> = validate::purged_k_fold(&PurgedKFold {
///     observations: 10,
///     folds: 3,
///     label_horizon: 1,
///     embargo: 1,
/// })?
/// .collect();
/// // Folds 0..4, 4..7, 7..10. The middle split trains on 0..3 (observation
/// // 3's label reaches 4) and 9..10 (7 is purged, 8 embargoed).
/// assert_eq!(splits[1].train_before, 0..3);
/// assert_eq!(splits[1].test, 4..7);
/// assert_eq!(splits[1].train_after, 9..10);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn purged_k_fold(config: &PurgedKFold) -> Result<PurgedKFoldSplits, Error> {
    error::at_least(Input::Folds, config.folds, MIN_FOLDS)?;
    if config.observations < config.folds {
        return Err(Error::TooFewObservations {
            required: config.folds,
            actual: config.observations,
        });
    }
    let splits = PurgedKFoldSplits {
        config: *config,
        next: 0,
    };
    if let Some(split) = (0..config.folds).find(|&fold| splits.split(fold).train_len() == 0) {
        return Err(Error::EmptyTrainingSet { split });
    }
    Ok(splits)
}

/// The splits [`purged_k_fold`] produces, in fold order.
#[derive(Debug, Clone)]
pub struct PurgedKFoldSplits {
    config: PurgedKFold,
    next: usize,
}

impl PurgedKFoldSplits {
    /// The split that tests on fold `fold`, for `fold < folds`.
    fn split(&self, fold: usize) -> Split {
        let PurgedKFold {
            observations,
            folds,
            label_horizon,
            embargo,
        } = self.config;
        let base = observations / folds;
        let longer = observations % folds;
        // `fold·base + min(fold, longer) <= observations` for `fold < folds`,
        // so these do not overflow.
        let test_start = fold * base + fold.min(longer);
        let test_end = test_start + base + usize::from(fold < longer);
        // Saturating: a horizon or an embargo past the end of the series
        // leaves nothing to train on after the test range, which `min`
        // expresses.
        let after_start = test_end
            .saturating_add(label_horizon)
            .saturating_add(embargo)
            .min(observations);
        Split {
            train_before: 0..test_start.saturating_sub(label_horizon),
            test: test_start..test_end,
            train_after: after_start..observations,
        }
    }
}

impl Iterator for PurgedKFoldSplits {
    type Item = Split;

    fn next(&mut self) -> Option<Split> {
        if self.next >= self.config.folds {
            return None;
        }
        let split = self.split(self.next);
        self.next += 1;
        Some(split)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.config.folds - self.next;
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for PurgedKFoldSplits {}
