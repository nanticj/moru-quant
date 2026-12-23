//! Probability of backtest overfitting by combinatorially symmetric
//! cross-validation (CSCV).

use std::num::NonZeroUsize;

use super::TIE_TOLERANCE;
use super::parallel::count_in_parallel;
use crate::error::{self, Error, Input};
use crate::math::{count_as_f64, neumaier};
use crate::stats::MAX_RETURN;

/// Largest number of blocks `S` [`probability_of_backtest_overfitting`]
/// accepts: `C(20, 10) = 184,756` combinations, each ranking every trial.
pub const MAX_BLOCKS: usize = 20;

/// The most blocks in one half.
const MAX_HALF_BLOCKS: usize = MAX_BLOCKS / 2;

/// Fewest trials CSCV ranks: with one there is nothing to select from.
const MIN_TRIALS: usize = 2;

/// Fewest blocks: two, one for each half.
const MIN_BLOCKS: usize = 2;

/// Fewest periods per block, so every half holds at least two periods and
/// a sample standard deviation.
const MIN_PERIODS_PER_BLOCK: usize = 2;

/// The quantity named when `trials × periods` overflows.
const MATRIX_SIZE: &str = "trials × periods";

/// The quantity named when a half's variance is not normal.
const HALF_VARIANCE: &str = "variance of a trial's returns over a CSCV half";

/// The performance measure CSCV ranks trials by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Metric {
    /// Per-period Sharpe ratio `r̄ / s` (sample standard deviation,
    /// `n − 1`) of a trial's returns over the periods of a half.
    SharpeRatio,
}

/// A CSCV configuration: the trials' returns and the blocks of periods
/// they are cut into.
///
/// Every field is required and the struct is built with a literal, so it
/// is deliberately not `#[non_exhaustive]`: a new input would be a new
/// type or function, not a new field here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cscv<'a> {
    /// Returns of every trial, trial-major: the `periods` returns of trial
    /// `0`, then those of trial `1`, and so on, all over the same periods.
    pub returns: &'a [f64],
    /// Number of trials `N`, at least `2`: every configuration tried,
    /// failed ones included. A trial whose returns are all equal over a
    /// half (one that never traded, all zeros) has no Sharpe ratio there
    /// and stops the whole computation ([`Error::ConstantTrial`]); leave
    /// such a trial out. For one constant over every half, leaving it out
    /// never lowers the PBO against a ranking that puts it last, in sample
    /// and out (Inferred: from the ranking rule below); against one that
    /// ranks it at a Sharpe ratio of `0`, or for a trial constant over some
    /// halves only, which can be selected on the others, it can.
    pub trials: usize,
    /// Number of periods `T` each trial has a return for.
    pub periods: usize,
    /// Number of blocks `S` the periods are cut into: even, from `2` to
    /// [`MAX_BLOCKS`], with `T ≥ 2S`.
    pub blocks: usize,
    /// What the trials are ranked by.
    pub metric: Metric,
}

/// Probability of backtest overfitting (PBO): the share of the CSCV
/// combinations in which the trial that performs best in-sample performs
/// at or below the median out-of-sample, from `0` to `1`.
///
/// The `T` periods are cut into `S` consecutive blocks, block `s` holding
/// periods `s·T/S` to `(s + 1)·T/S` (rounded down, so their lengths differ
/// by at most one where `S` does not divide `T`; the source takes `S` to
/// divide `T`). For each of the `C(S, S/2)` ways to choose `S/2` blocks as
/// the in-sample half, the other half out-of-sample:
///
/// 1. the trial `n*` with the highest in-sample metric is selected (the
///    lowest index among those equal to the highest);
/// 2. its out-of-sample rank is `1 +` the number of trials with a lower
///    out-of-sample metric (so ties take the lower rank), its relative
///    rank `ω = rank / (N + 1)`, and the logit `λ = ln(ω / (1 − ω))`;
/// 3. the combination counts as overfit when `λ ≤ 0`, that is
///    `2·rank ≤ N + 1`, decided in integers.
///
/// Two metrics `a` and `b` are equal when they differ by at most
/// [`TIE_TOLERANCE`] times `max(1, |a|, |b|)`: a trial and the same trial
/// at another leverage, or with its returns in another order within the
/// blocks, tie although their computed metrics can differ by rounding, up to
/// Sharpe ratios of about `1e4` per period, where the rounding of the
/// returns alone can exceed the tolerance.
///
/// PBO is the number of overfit combinations divided by `C(S, S/2)`, the
/// source's `φ = ∫_{−∞}^0 f(λ) dλ` (D. H. Bailey, J. M. Borwein,
/// M. López de Prado, Q. J. Zhu, "The probability of backtest
/// overfitting", *J. of Computational Finance* 20(4), 2017, algorithm 2.3
/// and section 3.1). The source does not say how ties rank; the rules
/// above are this crate's. Tests (`tests/validate_cscv.rs`) check it
/// against `tests/vectors/cscv.py`, an independent script, exactly.
///
/// The result has the same bits for every `threads`: each thread counts
/// the overfit combinations of a fixed range of them, and the counts are
/// integers.
///
/// # Errors
///
/// In this order:
///
/// - [`Error::NotEven`], [`Error::CountTooSmall`] or
///   [`Error::CountTooLarge`] if `blocks` is odd, below `2` or above
///   [`MAX_BLOCKS`];
/// - [`Error::CountTooSmall`] if `trials` is below `2`, or `periods` below
///   `2·blocks`;
/// - [`Error::Overflow`] if `trials × periods` overflows, and
///   [`Error::LengthMismatch`] if `returns` does not hold that many;
/// - [`Error::InvalidReturn`] with the index of the first return that is
///   not finite or is larger in magnitude than [`MAX_RETURN`];
/// - for the first combination, in lexicographic order of the in-sample
///   blocks, where a trial's metric is not defined:
///   [`Error::ConstantTrial`] if its returns over a half are all equal,
///   or [`Error::Underflow`] if their variance is below the normal `f64`
///   range (a standard deviation below about `1.5e-154`).
///
/// # Complexity
///
/// `O(N·T)` to summarize each trial's blocks, then `O(N·S)` for each of
/// the `C(S, S/2)` combinations, shared among `threads` threads (no more
/// threads than combinations are started; the range of a thread the
/// system cannot start runs on the calling thread, with the same result).
/// Allocates `O(N·S)` for the summaries and `O(N)` per thread.
///
/// # Examples
///
/// ```
/// use std::num::NonZeroUsize;
/// use moru_quant::validate::{self, Cscv, Metric};
///
/// // Trial 1 is the best in every period: selecting it in-sample never
/// // overfits.
/// let returns = [
///     0.01, -0.02, 0.00, 0.01, -0.01, 0.02, 0.00, -0.01, // trial 0
///     0.03, 0.01, 0.02, 0.04, 0.02, 0.05, 0.03, 0.02, // trial 1
///     -0.01, 0.00, -0.02, 0.01, -0.03, 0.00, -0.01, 0.01, // trial 2
/// ];
/// let config = Cscv { returns: &returns, trials: 3, periods: 8, blocks: 4, metric: Metric::SharpeRatio };
/// let pbo = validate::probability_of_backtest_overfitting(&config, NonZeroUsize::MIN)?;
/// assert_eq!(pbo, 0.0);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn probability_of_backtest_overfitting(
    config: &Cscv<'_>,
    threads: NonZeroUsize,
) -> Result<f64, Error> {
    let blocks = config.blocks;
    if !blocks.is_multiple_of(2) {
        return Err(Error::NotEven {
            input: Input::Blocks,
            value: blocks,
        });
    }
    error::at_least(Input::Blocks, blocks, MIN_BLOCKS)?;
    error::at_most(Input::Blocks, blocks, MAX_BLOCKS)?;
    let trials = error::at_least(Input::Trials, config.trials, MIN_TRIALS)?;
    let periods = config.periods;
    // At most 2 × MAX_BLOCKS: cannot overflow.
    error::at_least(Input::Periods, periods, MIN_PERIODS_PER_BLOCK * blocks)?;
    let size = trials.checked_mul(periods).ok_or(Error::Overflow {
        quantity: MATRIX_SIZE,
    })?;
    error::same_length(&[size, config.returns.len()])?;
    if let Some((index, &value)) = config
        .returns
        .iter()
        .enumerate()
        .find(|&(_, &value)| !(-MAX_RETURN..=MAX_RETURN).contains(&value))
    {
        return Err(Error::InvalidReturn { index, value });
    }
    let summaries = summarize(config.returns, trials, periods, blocks);
    let combinations = binomial(blocks, blocks / 2);
    let overfit = count_in_parallel(combinations, threads, |start, end| {
        count_overfit(&summaries, trials, blocks, start, end)
    })?;
    Ok(count_as_f64(overfit) / count_as_f64(combinations))
}

/// What a half's metric needs of one trial over one block: the count,
/// mean and sum of squared deviations of its returns (merged with Chan's
/// formula), and their smallest and largest value (to tell a constant half
/// exactly).
#[derive(Debug, Clone, Copy)]
struct Summary {
    count: f64,
    mean: f64,
    squares: f64,
    min: f64,
    max: f64,
}

impl Summary {
    /// The summary of `values`, two passes for an accurate `squares`.
    fn of(values: &[f64]) -> Self {
        let count = count_as_f64(values.len());
        let mean = neumaier::sum(values.iter().copied()) / count;
        Self {
            count,
            mean,
            squares: neumaier::sum(values.iter().map(|&x| {
                let deviation = x - mean;
                deviation * deviation
            })),
            min: values.iter().copied().fold(f64::INFINITY, f64::min),
            max: values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        }
    }

    /// The summary of the union of `self` and `other` (T. F. Chan, G. H.
    /// Golub, R. J. LeVeque, "Algorithms for computing the sample
    /// variance", *The American Statistician* 37(3), 1983; Unverified:
    /// from memory, not rechecked, 2026-12-13).
    fn merge(self, other: Self) -> Self {
        let count = self.count + other.count;
        let delta = other.mean - self.mean;
        Self {
            count,
            mean: self.mean + delta * (other.count / count),
            squares: self.squares
                + other.squares
                + delta * delta * (self.count * (other.count / count)),
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// The Sharpe ratio `mean / √(squares / (count − 1))`, or the error of
    /// a half where it is not defined.
    fn sharpe(self, trial: usize) -> Result<f64, Error> {
        // An ordering, not `==`: the returns are finite, and −0.0 and 0.0
        // are equal returns.
        if self.max <= self.min {
            return Err(Error::ConstantTrial { trial });
        }
        // The variance, not its root: the root of a subnormal variance is
        // normal but has lost its precision.
        let variance = self.squares / (self.count - 1.0);
        if !variance.is_normal() {
            return Err(Error::Underflow {
                quantity: HALF_VARIANCE,
            });
        }
        // Finite: `|mean| ≤ MAX_RETURN = 1e50` and the root of a normal
        // variance is at least `√f64::MIN_POSITIVE ≈ 1.5e-154`, so the ratio
        // stays below about `1e204`.
        Ok(self.mean / variance.sqrt())
    }
}

/// Summaries of every trial over every block, trial-major.
fn summarize(returns: &[f64], trials: usize, periods: usize, blocks: usize) -> Vec<Summary> {
    let mut summaries = Vec::with_capacity(trials * blocks);
    for trial in returns.chunks_exact(periods) {
        for block in 0..blocks {
            // `(block + 1)·periods ≤ MAX_BLOCKS·periods ≤ 10·returns.len()`
            // with two trials or more, and a slice of `f64` holds at most
            // `isize::MAX / 8` elements, so it fits.
            let start = block * periods / blocks;
            let end = (block + 1) * periods / blocks;
            summaries.push(Summary::of(&trial[start..end]));
        }
    }
    summaries
}

/// The number of overfit combinations among those of lexicographic rank
/// `start..end`, or the first error among them.
fn count_overfit(
    summaries: &[Summary],
    trials: usize,
    blocks: usize,
    start: usize,
    end: usize,
) -> Result<usize, Error> {
    let half = blocks / 2;
    let mut chosen = [0_usize; MAX_HALF_BLOCKS];
    let chosen = &mut chosen[..half];
    unrank(start, blocks, chosen);
    let mut in_sample = vec![0.0; trials];
    let mut out_of_sample = vec![0.0; trials];
    let mut overfit = 0;
    for _ in start..end {
        let mut mask = [false; MAX_BLOCKS];
        for &block in chosen.iter() {
            mask[block] = true;
        }
        for (trial, row) in summaries.chunks_exact(blocks).enumerate() {
            in_sample[trial] = half_metric(row, &mask[..blocks], true, trial)?;
            out_of_sample[trial] = half_metric(row, &mask[..blocks], false, trial)?;
        }
        let selected = best(&in_sample);
        let target = out_of_sample[selected];
        let rank = 1 + out_of_sample
            .iter()
            .filter(|&&x| !reaches(x, target))
            .count();
        if 2 * rank <= trials + 1 {
            overfit += 1;
        }
        advance(chosen, blocks);
    }
    Ok(overfit)
}

/// The Sharpe ratio of one trial over the blocks whose `mask` entry equals
/// `side`, merged in block order.
fn half_metric(row: &[Summary], mask: &[bool], side: bool, trial: usize) -> Result<f64, Error> {
    let mut merged: Option<Summary> = None;
    for (summary, &chosen) in row.iter().zip(mask) {
        if chosen == side {
            merged = Some(merged.map_or(*summary, |m| m.merge(*summary)));
        }
    }
    // Each half holds `S/2 ≥ 1` blocks, so `merged` is set.
    merged.map_or(Err(Error::ConstantTrial { trial }), |m| m.sharpe(trial))
}

/// Whether metric `a` is above `b` or ties it ([`TIE_TOLERANCE`]).
fn reaches(a: f64, b: f64) -> bool {
    b - a <= TIE_TOLERANCE * a.abs().max(b.abs()).max(1.0)
}

/// The index of the largest value, the lowest among those that tie it.
fn best(values: &[f64]) -> usize {
    let largest = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    values
        .iter()
        .position(|&value| reaches(value, largest))
        .unwrap_or(0)
}

/// `C(n, k)` for `n ≤ MAX_BLOCKS`, exact in `usize`.
fn binomial(n: usize, k: usize) -> usize {
    (0..k).fold(1, |c, i| c * (n - i) / (i + 1))
}

/// The `rank`-th `k`-combination of `0..n` in lexicographic order, into
/// `chosen` (`k = chosen.len()`, `rank < C(n, k)`).
fn unrank(mut rank: usize, n: usize, chosen: &mut [usize]) {
    let k = chosen.len();
    let mut next = 0;
    for (position, slot) in chosen.iter_mut().enumerate() {
        loop {
            let with_next = binomial(n - next - 1, k - position - 1);
            if rank < with_next {
                break;
            }
            rank -= with_next;
            next += 1;
        }
        *slot = next;
        next += 1;
    }
}

/// The next `k`-combination of `0..n` in lexicographic order; the last
/// one is left as it is (the caller stops there).
fn advance(chosen: &mut [usize], n: usize) {
    let k = chosen.len();
    for position in (0..k).rev() {
        if chosen[position] < n - k + position {
            chosen[position] += 1;
            for later in position + 1..k {
                chosen[later] = chosen[later - 1] + 1;
            }
            return;
        }
    }
}
