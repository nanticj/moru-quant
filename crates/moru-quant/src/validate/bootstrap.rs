//! Block bootstrap of a time series: stationary and circular block
//! resampling, returned as indices into the caller's series.
//!
//! Both schemes follow the general block bootstrap as D. N. Politis and
//! H. White restate it ("Automatic block-length selection for the
//! dependent bootstrap", *Econometric Reviews* 23(1), 2004, §3.1, p. 55):
//! the series wraps around a circle, block starts are uniform over it,
//! block lengths come from a distribution `F_b`, and the resample keeps
//! its first points (Verified: §3.1 read, 2026-12-13; the 1992 and 1994
//! originals cited below were not read).

use std::num::NonZeroU64;

use crate::error::{self, Error, Input};
use crate::math::random::Philox;

/// Fewest observations a series must hold to be resampled.
const MIN_OBSERVATIONS: usize = 1;

/// Shortest block, and smallest mean block length.
const MIN_BLOCK_LENGTH: usize = 1;

/// The quantity named if an index does not fit in a `usize`, which a
/// series held in memory rules out.
const INDEX: &str = "bootstrap index";

/// How a block bootstrap cuts the resample into blocks of consecutive
/// observations, each wrapping from the end of the series to its start.
///
/// The block length is the caller's choice: blocks should be long enough
/// to keep the series' dependence, and short enough to leave many blocks.
/// Politis and White (2004, above) give a rule that estimates it from the
/// series; it is not implemented here.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Scheme {
    /// Stationary bootstrap: block lengths are independent and geometric
    /// with mean `mean_block_length` (D. N. Politis, J. P. Romano, "The
    /// stationary bootstrap", *J. of the American Statistical
    /// Association* 89(428), 1994, pp. 1303–1313): `F_b` is geometric with
    /// mean `b`. Each index after the first starts a new block with
    /// probability `p = 1 / mean_block_length`, at an index uniform over
    /// the series, and otherwise follows the one before it.
    Stationary {
        /// Mean block length `1/p`, at least `1` (`1` draws every index
        /// independently).
        mean_block_length: f64,
    },
    /// Circular block bootstrap: blocks of exactly `block_length`
    /// observations, each starting at an index uniform over the series;
    /// the last block is cut where the resample ends (D. N. Politis,
    /// J. P. Romano, "A circular block-resampling procedure for
    /// stationary data", in R. LePage, L. Billard (eds.), *Exploring the
    /// Limits of Bootstrap*, Wiley, 1992, pp. 263–270): `F_b` is a unit
    /// mass on `b`.
    CircularBlock {
        /// Length of every block, from `1` to the number of observations.
        block_length: usize,
    },
}

/// One resample of a series of `observations` observations: indices into
/// it, written to every element of `out`.
///
/// The draws come from the Philox stream `stream` under `seed`
/// ([`Philox`]): the same seed, stream and inputs give the same indices on
/// every run, thread and target, and independent resamples take different
/// stream ids. Start indices are drawn with [`Philox::below`], so each is
/// uniform over the series without bias. A stationary block continues
/// when [`Philox::uniform`] is at least `p`, the double nearest
/// `1 / mean_block_length`, which happens with probability `1 − p` rounded
/// down to a multiple of `2⁻⁵³`; a mean block length above `2⁵³` therefore
/// acts as one near `2⁵³`.
///
/// # Errors
///
/// Nothing is written to `out` on error.
///
/// - [`Error::TooFewObservations`] if `observations` is zero;
/// - [`Error::NotFinite`] or [`Error::OutOfRange`] if `mean_block_length`
///   is not a finite number of at least `1`;
/// - [`Error::CountTooSmall`] or [`Error::CountTooLarge`] if
///   `block_length` is below `1` or above `observations`.
///
/// # Complexity
///
/// `O(out.len())` draws and writes; no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::validate::{self, Scheme};
///
/// let series = [0.01, -0.02, 0.015, 0.0, -0.01, 0.02, 0.005, -0.005];
/// let scheme = Scheme::CircularBlock { block_length: 3 };
/// let mut indices = [0; 8];
/// validate::bootstrap(series.len(), scheme, 42, 0, &mut indices)?;
/// let resample: Vec<f64> = indices.iter().map(|&i| series[i]).collect();
/// assert_eq!(resample.len(), series.len());
/// // Blocks of three consecutive observations, wrapping at the end.
/// assert_eq!(indices[1], (indices[0] + 1) % series.len());
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn bootstrap(
    observations: usize,
    scheme: Scheme,
    seed: u64,
    stream: u64,
    out: &mut [usize],
) -> Result<(), Error> {
    let count = check(observations, scheme)?;
    let mut philox = Philox::new(seed, stream);
    match scheme {
        Scheme::Stationary { mean_block_length } => {
            let new_block = 1.0 / mean_block_length;
            let mut previous = None;
            for slot in out.iter_mut() {
                let index = match previous {
                    Some(index) if philox.uniform() >= new_block => next(index, observations),
                    _ => start(&mut philox, count)?,
                };
                *slot = index;
                previous = Some(index);
            }
        }
        Scheme::CircularBlock { block_length } => {
            for block in out.chunks_mut(block_length) {
                let mut index = start(&mut philox, count)?;
                for slot in block {
                    *slot = index;
                    index = next(index, observations);
                }
            }
        }
    }
    Ok(())
}

/// The number of observations as a draw bound, if a series of
/// `observations` can be resampled by `scheme`.
///
/// # Errors
///
/// Those of [`bootstrap`], which calls it before it writes anything.
pub(super) fn check(observations: usize, scheme: Scheme) -> Result<NonZeroU64, Error> {
    let Some(count) = NonZeroU64::new(
        u64::try_from(observations).map_err(|_| Error::Overflow { quantity: INDEX })?,
    ) else {
        return Err(Error::TooFewObservations {
            required: MIN_OBSERVATIONS,
            actual: observations,
        });
    };
    match scheme {
        Scheme::Stationary { mean_block_length } => {
            error::within(
                Input::MeanBlockLength,
                mean_block_length,
                1.0,
                f64::INFINITY,
            )?;
        }
        Scheme::CircularBlock { block_length } => {
            error::at_least(Input::BlockLength, block_length, MIN_BLOCK_LENGTH)?;
            error::at_most(Input::BlockLength, block_length, observations)?;
        }
    }
    Ok(count)
}

/// A block start uniform over `0..count`.
fn start(philox: &mut Philox, count: NonZeroU64) -> Result<usize, Error> {
    usize::try_from(philox.below(count)).map_err(|_| Error::Overflow { quantity: INDEX })
}

/// The index after `index` in a series of `observations`, wrapping to `0`.
fn next(index: usize, observations: usize) -> usize {
    // `index < observations ≤ usize::MAX`: `index + 1` cannot overflow.
    (index + 1) % observations
}
