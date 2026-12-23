//! Backtest validation: walk-forward and purged k-fold splits of a series
//! into training and test ranges, the probability of backtest overfitting
//! by combinatorially symmetric cross-validation (CSCV), the stationary
//! and circular block bootstrap, White's Reality Check, the
//! Benjamini–Hochberg correction for testing many hypotheses at once, and
//! the minimum backtest length.
//!
//! A split is a set of index ranges into the caller's series
//! ([`Split`]); the caller trains and tests on whatever it holds at those
//! indices. Splits come out of an iterator, so producing them allocates
//! nothing and the caller decides what to keep.
//!
//! Labels that look ahead leak test information into training. Each split
//! configuration states a **label horizon** `h`: the label of observation
//! `i` is computed from observations `i..=i + h`. A training observation
//! whose label span reaches into a test label's span is **purged**, and
//! purged k-fold also drops an **embargo** of observations after each test
//! range (M. López de Prado, *Advances in Financial Machine Learning*,
//! Wiley, 2018, ch. 7; Unverified: from memory of the book, not rechecked,
//! 2026-12-13).

mod bootstrap;
mod cscv;
mod minimum_backtest_length;
mod multiple_testing;
mod parallel;
mod purged_k_fold;
mod reality_check;
mod split;
mod walk_forward;

pub use bootstrap::{Scheme, bootstrap};
pub use cscv::{Cscv, MAX_BLOCKS, Metric, probability_of_backtest_overfitting};
pub use minimum_backtest_length::minimum_backtest_length;
pub use multiple_testing::benjamini_hochberg;
pub use purged_k_fold::{PurgedKFold, PurgedKFoldSplits, purged_k_fold};
pub use reality_check::{MAX_RELATIVE_PERFORMANCE, MAX_REPLICATIONS, RealityCheck, reality_check};
pub use split::Split;
pub use walk_forward::{WalkForward, WalkForwardSplits, Window, walk_forward};

/// Tolerance within which [`reality_check`] and
/// [`probability_of_backtest_overfitting`] count two statistics as equal,
/// relative to the scale each states. Statistics equal in exact arithmetic,
/// common for returns on a grid of ticks and for a strategy tried at two
/// leverages, come out of `f64` sums a few roundings apart, which would
/// decide the tie at random. It is about `4500·f64::EPSILON`, above those
/// roundings and far below any difference that matters.
pub const TIE_TOLERANCE: f64 = 1e-12;
