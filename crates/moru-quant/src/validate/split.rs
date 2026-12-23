//! One training and test split of a series.

use std::ops::Range;

/// One split of a series of observations, as half-open index ranges.
///
/// Training uses the observations in `train_before` and `train_after`,
/// testing those in `test`.
///
/// # Invariants
///
/// `train_before.end <= test.start` and `test.end <= train_after.start`,
/// so the three ranges never overlap and appear in that order; `test` is
/// never empty, and at least one training range is not.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Split {
    /// Training observations before the test range.
    pub train_before: Range<usize>,
    /// Test observations.
    pub test: Range<usize>,
    /// Training observations after the test range; empty in walk-forward,
    /// which never trains on the future.
    pub train_after: Range<usize>,
}

impl Split {
    /// Number of training observations, both ranges together.
    #[must_use]
    pub fn train_len(&self) -> usize {
        self.train_before.len() + self.train_after.len()
    }
}
