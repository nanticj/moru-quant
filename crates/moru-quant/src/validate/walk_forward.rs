//! Walk-forward splits: train on the past, test on the next range, move
//! forward by one test range.

use super::Split;
use crate::error::{self, Error, Input};

/// Fewest observations a training or test range holds.
const MIN_RANGE: usize = 1;

/// The quantity [`walk_forward`] names when the lengths overflow.
const FIRST_TEST_END: &str = "train + label_horizon + test";

/// Which past observations each walk-forward split trains on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Window {
    /// The last `train` observations before each test range (after the
    /// purge): every split trains on the same number of observations.
    Rolling,
    /// Every observation from the start of the series up to each test
    /// range (after the purge): the first split trains on `train`
    /// observations, each later one on more.
    Expanding,
}

/// A walk-forward configuration.
///
/// Every field is required and the struct is built with a literal, so it
/// is deliberately not `#[non_exhaustive]`: a new input would be a new
/// type or function, not a new field here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WalkForward {
    /// Number of labelled observations: those whose label is complete, so
    /// a series of `n` prices with labels over `label_horizon` more has
    /// `n − label_horizon`. The splits index these observations only.
    pub observations: usize,
    /// Number of training observations of the first split (of every split
    /// with [`Window::Rolling`]); at least `1`.
    pub train: usize,
    /// Number of observations in each test range; at least `1`.
    pub test: usize,
    /// The label of observation `i` is computed from observations
    /// `i..=i + label_horizon`; `0` when it uses observation `i` alone.
    pub label_horizon: usize,
    /// Which past observations each split trains on.
    pub window: Window,
}

/// Walk-forward splits of `config.observations` observations.
///
/// Test ranges of `test` observations follow each other without overlap.
/// The first starts at `train + label_horizon`; a last range shorter than
/// `test` is not produced, so up to `test − 1` observations at the end are
/// never tested. Each split trains on observations before its test range
/// whose labels end before the test range starts: the `label_horizon`
/// observations just before it are purged. Nothing after a test range is
/// used for training, so no embargo applies.
///
/// # Errors
///
/// - [`Error::CountTooSmall`] if `train` or `test` is zero;
/// - [`Error::Overflow`] if `train + label_horizon + test` overflows
///   `usize`;
/// - [`Error::TooFewObservations`] if `observations` is below
///   `train + label_horizon + test`, so not even one split fits
///   (`required` and `actual` count observations).
///
/// # Complexity
///
/// Constant time and no allocation here and for each split produced.
///
/// # Examples
///
/// ```
/// use moru_quant::validate::{self, WalkForward, Window};
///
/// let splits: Vec<_> = validate::walk_forward(&WalkForward {
///     observations: 10,
///     train: 4,
///     test: 2,
///     label_horizon: 1,
///     window: Window::Rolling,
/// })?
/// .collect();
/// // Tests 5..7 and 7..9; observation 9 is left over. Each training range
/// // ends one observation (the label horizon) before its test range.
/// assert_eq!(splits.len(), 2);
/// assert_eq!((splits[0].train_before.clone(), splits[0].test.clone()), (0..4, 5..7));
/// assert_eq!((splits[1].train_before.clone(), splits[1].test.clone()), (2..6, 7..9));
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn walk_forward(config: &WalkForward) -> Result<WalkForwardSplits, Error> {
    error::at_least(Input::TrainLength, config.train, MIN_RANGE)?;
    error::at_least(Input::TestLength, config.test, MIN_RANGE)?;
    let overflow = Error::Overflow {
        quantity: FIRST_TEST_END,
    };
    let first_test_start = config
        .train
        .checked_add(config.label_horizon)
        .ok_or(overflow)?;
    let required = first_test_start.checked_add(config.test).ok_or(overflow)?;
    if config.observations < required {
        return Err(Error::TooFewObservations {
            required,
            actual: config.observations,
        });
    }
    Ok(WalkForwardSplits {
        config: *config,
        first_test_start,
        next: 0,
        count: (config.observations - first_test_start) / config.test,
    })
}

/// The splits [`walk_forward`] produces, in time order.
#[derive(Debug, Clone)]
pub struct WalkForwardSplits {
    config: WalkForward,
    first_test_start: usize,
    next: usize,
    count: usize,
}

impl Iterator for WalkForwardSplits {
    type Item = Split;

    fn next(&mut self) -> Option<Split> {
        if self.next >= self.count {
            return None;
        }
        // `first_test_start + next·test <= observations` for every
        // `next < count`, so nothing here overflows.
        let test_start = self.first_test_start + self.next * self.config.test;
        self.next += 1;
        let train_end = test_start - self.config.label_horizon;
        let train_start = match self.config.window {
            Window::Rolling => train_end - self.config.train,
            Window::Expanding => 0,
        };
        let end = self.config.observations;
        Some(Split {
            train_before: train_start..train_end,
            test: test_start..test_start + self.config.test,
            train_after: end..end,
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.count - self.next;
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for WalkForwardSplits {}
