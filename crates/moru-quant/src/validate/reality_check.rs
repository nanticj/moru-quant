//! White's Reality Check for data snooping: the bootstrap p-value of the
//! best of many models against a benchmark.

use std::num::NonZeroUsize;

use super::TIE_TOLERANCE;
use super::bootstrap::{self, Scheme};
use super::parallel::count_in_parallel;
use crate::error::{self, Error, Input};
use crate::math::{count_as_f64, neumaier};

/// Largest number of bootstrap replications [`reality_check`] accepts:
/// the work is `replications × models × periods` additions, and the
/// p-value's resolution `1 / replications` is far finer than any
/// published use needs (H. White, "A reality check for data snooping",
/// *Econometrica* 68(5), 2000, suggests 500 or 1000, p. 1109).
pub const MAX_REPLICATIONS: usize = 100_000;

/// Largest magnitude of a relative performance [`reality_check`] accepts:
/// far beyond any return or loss difference, and small enough that the sum
/// of a model's values over any series a slice can hold stays a finite
/// `f64`.
pub const MAX_RELATIVE_PERFORMANCE: f64 = 1e50;

/// Fewest models compared: with none there is no best model.
const MIN_MODELS: usize = 1;

/// Fewest replications: the p-value is a share of them.
const MIN_REPLICATIONS: usize = 1;

/// The quantity named when `models × periods` overflows.
const MATRIX_SIZE: &str = "models × periods";

/// The quantity named if a replication number does not fit in a stream
/// id, which [`MAX_REPLICATIONS`] rules out.
const STREAM: &str = "bootstrap replication stream id";

/// A Reality Check configuration: the models' performance relative to the
/// benchmark, and the bootstrap that resamples it.
///
/// Every field is required and the struct is built with a literal, so it
/// is deliberately not `#[non_exhaustive]`: a new input would be a new
/// type or function, not a new field here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RealityCheck<'a> {
    /// Performance of every model relative to the benchmark, model-major:
    /// the `periods` values of model `0`, then those of model `1`, and so
    /// on, all over the same periods. Larger is better: a return
    /// difference, or the benchmark's loss minus the model's.
    pub relative_performance: &'a [f64],
    /// Number of models `l`, at least `1`: every model tried in the
    /// search, not only the best.
    pub models: usize,
    /// Number of periods `n` each model has a value for, at least `1`.
    pub periods: usize,
    /// How the periods are resampled; White's paper uses
    /// [`Scheme::Stationary`].
    pub scheme: Scheme,
    /// Number of bootstrap replications `N`, from `1` to
    /// [`MAX_REPLICATIONS`].
    pub replications: usize,
    /// Seed of the resampling: replication `i` takes the indices that
    /// [`bootstrap`](super::bootstrap()) writes for `periods`, `scheme`,
    /// this seed and stream id `i`. Streams `0..replications` of this seed
    /// are used: draws meant to be independent of the Reality Check take
    /// another seed, or streams from `replications` on.
    pub seed: u64,
}

/// The Reality Check p-value of the best model: the share of bootstrap
/// replications in which the best recentred resampled mean exceeds the
/// best sample mean.
///
/// With `f̄_k` the mean of model `k`'s relative performance, the statistic
/// is `V = max_k f̄_k`; replication `i` resamples the periods by the
/// indices `u` of stream `i` and gives `V*_i = max_k (f̄*_k − f̄_k)`, with
/// `f̄*_k` the mean of model `k`'s values at `u`, the same periods for every
/// model. The p-value is `#{i : V*_i > V} / N`, White's `1 − M/N` with
/// `M = #{i : V*_i ≤ V}` (H. White, *Econometrica* 68(5), 2000: `V`,
/// p. 1102; `V*`, p. 1104; the p-value, p. 1110; Verified: pages read,
/// 2026-12-13). White scales both statistics by `√n`; this function
/// compares them unscaled, which orders them the same way. A small p-value
/// says the best model's edge over the benchmark is unlikely to be the luck
/// of the search.
///
/// `V* = V` is common where the values sit on a grid (ticks, wins and
/// losses), so a tie up to rounding is a tie: model `k` takes `V*` above
/// `V` only by more than [`TIE_TOLERANCE`] times the sum of the largest
/// magnitude among its values and that among the best model's. `V*` is `0`
/// in every replication where resampling cannot change a mean (one period,
/// circular blocks as long as the series, each model's values all equal):
/// with `V ≥ 0` the p-value is then `0`, which says nothing about the edge.
///
/// The result has the same bits for every `threads`: each thread counts
/// the replications of its range, and integer counts add exactly.
///
/// # Errors
///
/// Checked in this order; on several problems the first is reported:
///
/// - [`Error::CountTooSmall`] if `models` is zero;
/// - those of [`bootstrap`](super::bootstrap()) for `periods` and
///   `scheme`;
/// - [`Error::CountTooSmall`] or [`Error::CountTooLarge`] if
///   `replications` is outside `1..=MAX_REPLICATIONS`;
/// - [`Error::Overflow`] if `models × periods` overflows `usize`;
/// - [`Error::LengthMismatch`] if `relative_performance` does not hold
///   `models × periods` values;
/// - [`Error::InvalidElement`] for the first value that is not finite or
///   is larger in magnitude than [`MAX_RELATIVE_PERFORMANCE`].
///
/// # Complexity
///
/// `O(N·l·n)` time shared among `threads` threads (no more threads than
/// replications are started; the range of a thread the system cannot
/// start runs on the calling thread, with the same result). Allocates
/// `O(l)` for the means and `O(n)` per thread for the indices.
///
/// # Examples
///
/// ```
/// use std::num::NonZeroUsize;
///
/// use moru_quant::validate::{self, RealityCheck, Scheme};
///
/// // Two models' daily returns minus the benchmark's, model-major.
/// let relative = [
///     0.004, -0.002, 0.001, 0.003, -0.001, 0.002, 0.000, 0.001, //
///     -0.001, 0.002, -0.003, 0.001, 0.000, -0.002, 0.001, 0.000,
/// ];
/// let config = RealityCheck {
///     relative_performance: &relative,
///     models: 2,
///     periods: 8,
///     scheme: Scheme::Stationary { mean_block_length: 2.0 },
///     replications: 500,
///     seed: 42,
/// };
/// let p = validate::reality_check(&config, NonZeroUsize::MIN)?;
/// assert!((0.0..=1.0).contains(&p));
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn reality_check(config: &RealityCheck<'_>, threads: NonZeroUsize) -> Result<f64, Error> {
    let models = error::at_least(Input::Models, config.models, MIN_MODELS)?;
    let periods = config.periods;
    bootstrap::check(periods, config.scheme)?;
    let replications = error::at_least(Input::Replications, config.replications, MIN_REPLICATIONS)?;
    error::at_most(Input::Replications, replications, MAX_REPLICATIONS)?;
    let size = models.checked_mul(periods).ok_or(Error::Overflow {
        quantity: MATRIX_SIZE,
    })?;
    let values = config.relative_performance;
    error::same_length(&[size, values.len()])?;
    error::elements_within(
        Input::RelativePerformance,
        values,
        -MAX_RELATIVE_PERFORMANCE,
        MAX_RELATIVE_PERFORMANCE,
    )?;
    let n = count_as_f64(periods);
    // The mean and the largest magnitude of each model's values.
    let models: Vec<(f64, f64)> = values
        .chunks_exact(periods)
        .map(|row| {
            let mean = neumaier::sum(row.iter().copied()) / n;
            (mean, row.iter().fold(0.0, |m: f64, x| m.max(x.abs())))
        })
        .collect();
    let (best, best_scale) = models
        .iter()
        .copied()
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or((f64::NEG_INFINITY, 0.0));
    let exceeding = count_in_parallel(replications, threads, |start, end| {
        let mut indices = vec![0; periods];
        let mut count = 0;
        for replication in start..end {
            let stream =
                u64::try_from(replication).map_err(|_| Error::Overflow { quantity: STREAM })?;
            super::bootstrap(periods, config.scheme, config.seed, stream, &mut indices)?;
            let exceeds = values
                .chunks_exact(periods)
                .zip(&models)
                .any(|(row, (mean, scale))| {
                    let resampled = neumaier::sum(indices.iter().map(|&t| row[t])) / n - mean;
                    resampled - best > TIE_TOLERANCE * (scale + best_scale)
                });
            count += usize::from(exceeds);
        }
        Ok(count)
    })?;
    Ok(count_as_f64(exceeding) / count_as_f64(replications))
}
