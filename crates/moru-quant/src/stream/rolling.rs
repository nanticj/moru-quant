//! Sum, mean, standard deviation and z-score over the last `n`
//! observations.

use super::{checked_in_range, in_range};
use crate::error::{self, Error, Input};
use crate::math::count_as_f64;
use crate::math::neumaier::Neumaier;

/// Fewest observations in a window: two, so the sample standard deviation
/// (`n − 1 > 0`) is defined.
const MIN_WINDOW: usize = 2;

/// Factor of `n·f64::EPSILON·magnitude` below which the sum of squares has
/// cancelled (`Rolling::cancelled`): `3n` additions of terms whose
/// magnitudes sum to at most `2·magnitude`.
const CANCELLATION_FACTOR: f64 = 6.0;

/// Rolling statistics of the last `n` observations, where `n` is the
/// length of a buffer the caller supplies.
///
/// The buffer holds the window: each observation after the `n`-th replaces
/// the oldest, and nothing is allocated. Once `n` observations have been
/// seen, every update returns a [`RollingValue`].
///
/// The window is kept as three running sums with Neumaier compensation: the
/// observations themselves, for the sum and mean, and the deviations
/// `dᵢ = xᵢ − K` from a shift `K` and their squares, for the variance. The
/// sums are recomputed from the buffer, with `K` set to the newest
/// observation, each time the buffer wraps (every `n` updates), and also
/// when removals have cancelled the sum of squares below `6n·f64::EPSILON`
/// times the squares added since the last recomputation: past that point
/// the `f64::EPSILON²` term of Neumaier's error bound (at most `3n`
/// additions between recomputations) could exceed `f64::EPSILON` times the
/// sum, as when outliers leave the window. So `K` is always in the window
/// and errors do not build up: a series far from zero with a small spread
/// (a price level), one that moves away from where it started, and one with
/// outliers keep their precision. The sum carries an absolute error of a
/// few `f64::EPSILON` times `Σ|xᵢ|` of the window, the mean that over `n`;
/// the variance, `(Σd² − (Σd)²/n) / (n − 1)`, a few `f64::EPSILON` times
/// `Σd² / (n − 1)`, at most `n / (n − 1)` times the square of the window's
/// range; the z-score, computed from the deviations so that a price level
/// does not enter it, a few `n·f64::EPSILON` relative to the larger of `1`
/// and `|z|` (Inferred: from the form and Neumaier's bound). This holds
/// while the squared deviations stay in the normal `f64` range: deviations
/// below about `1e-154` lose precision as their squares underflow, and a
/// window spread below about `1e-162` reads a standard deviation of zero.
/// Tests (`tests/stream_rolling.rs`) check every value against
/// `tests/vectors/stream.py` within `8·f64::EPSILON` of those scales (the
/// z-score within that bound carried through its form), and
/// the sum over 10⁶ updates against a fresh compensated sum of the
/// window.
///
/// # Units
///
/// The sum, mean and standard deviation in the observations' unit; the
/// z-score has none.
///
/// # Complexity
///
/// `O(1)` per update, plus `O(n)` for each recomputation: once every `n`
/// updates, and once more each time the sum of squares cancels: when
/// observations that differ from the rest of the window by a factor of
/// about `1 / √(6n·f64::EPSILON)` or more leave it, or when the window
/// becomes constant at `K` after holding other values (a flat stretch).
/// Each recomputation of the first kind needs the largest deviation left in
/// the window to have shrunk by such a factor, so the range of `f64` bounds
/// how many can follow each other, and the average cost per update stays
/// `O(1)` (Inferred: from the trigger; Verified: at most 6 to 7 per `n`
/// updates on average, reached at `n` of about 9 to 17, on a stream that
/// shrinks by `10⁸` at each observation and starts again every 25,
/// 2026-12-20).
///
/// # Examples
///
/// ```
/// use moru_quant::stream::Rolling;
///
/// let mut buffer = [0.0; 3];
/// let mut rolling = Rolling::new(&mut buffer)?;
/// assert!(rolling.update(1.0)?.is_none());
/// assert!(rolling.update(2.0)?.is_none());
/// let value = rolling.update(6.0)?.ok_or("window not full")?;
/// assert!((value.mean - 3.0).abs() < 1e-15);
/// // Closed form: the sample standard deviation of 1, 2, 6 is √7.
/// assert!((value.std_dev - 2.645_751_311_064_590_6).abs() < 1e-15);
/// // 4 replaces 1: the window is 2, 6, 4.
/// let value = rolling.update(4.0)?.ok_or("window not full")?;
/// assert!((value.sum - 12.0).abs() < 1e-14);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct Rolling<'a> {
    buffer: &'a mut [f64],
    next: usize,
    len: usize,
    shift: f64,
    total: Neumaier,
    deviations: Neumaier,
    squares: Neumaier,
    magnitude: f64,
}

/// The statistics of a full window, after an update.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct RollingValue {
    /// Sum of the window's observations.
    pub sum: f64,
    /// Mean of the window's observations.
    pub mean: f64,
    /// Sample standard deviation of the window (`n − 1`), never negative.
    pub std_dev: f64,
    /// `(x − mean) / std_dev` for the newest observation `x`, which is part
    /// of the window: `|z|` is at most `(n − 1) / √n` up to rounding (below
    /// 3 up to `n = 10`), so a threshold meant for a score against the
    /// previous `n` observations reads lower here. `None` when it is not
    /// defined: the standard deviation is zero, or the quotient is not a
    /// finite `f64` (only after [`Rolling::from_parts`] with sums `parts`
    /// did not read out).
    pub z_score: Option<f64>,
}

/// The state of a [`Rolling`] after its first observation, as plain values;
/// the observations themselves stay in the caller's buffer.
///
/// Every field is required and the struct is built with a literal when a
/// state is restored, so it is deliberately not `#[non_exhaustive]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RollingParts {
    /// Length of the buffer the state used: the window length `n`.
    pub window: usize,
    /// Index in the buffer the next observation is written to.
    pub next: usize,
    /// Number of observations in the window, from `1` to the buffer's
    /// length.
    pub len: usize,
    /// The shift `K`: the observation the sums were last recomputed from,
    /// or `0` while they never were.
    pub shift: f64,
    /// Running sum of the observations.
    pub total: f64,
    /// Compensation term of `total`.
    pub total_compensation: f64,
    /// Running sum of the deviations from `shift`.
    pub deviations: f64,
    /// Compensation term of `deviations`.
    pub deviations_compensation: f64,
    /// Running sum of the squared deviations from `shift`.
    pub squares: f64,
    /// Compensation term of `squares`.
    pub squares_compensation: f64,
    /// Sum of the squared deviations added to `squares` since the sums
    /// were last recomputed.
    pub magnitude: f64,
}

impl<'a> Rolling<'a> {
    /// An empty window of `buffer.len()` observations, kept in `buffer`.
    ///
    /// # Errors
    ///
    /// [`Error::CountTooSmall`] if `buffer` holds fewer than two values.
    pub fn new(buffer: &'a mut [f64]) -> Result<Self, Error> {
        error::at_least(Input::WindowLength, buffer.len(), MIN_WINDOW)?;
        Ok(Self {
            buffer,
            next: 0,
            len: 0,
            shift: 0.0,
            total: Neumaier::ZERO,
            deviations: Neumaier::ZERO,
            squares: Neumaier::ZERO,
            magnitude: 0.0,
        })
    }

    /// Adds one observation, dropping the oldest once the window is full,
    /// and returns the window's statistics, or `None` until it is full.
    ///
    /// # Errors
    ///
    /// [`Error::NotFinite`] or [`Error::OutOfRange`] if `observation` is
    /// not a finite number of magnitude at most
    /// [`MAX_OBSERVATION`](super::MAX_OBSERVATION); the state is unchanged.
    pub fn update(&mut self, observation: f64) -> Result<Option<RollingValue>, Error> {
        let observation = checked_in_range(Input::Observation, observation)?;
        Ok(self.step(observation))
    }

    /// Adds every observation in order, writing the statistics after each
    /// into `out`: the same bits as calling [`Rolling::update`] on each.
    ///
    /// # Errors
    ///
    /// - [`Error::LengthMismatch`] if `out` is not as long as
    ///   `observations`;
    /// - [`Error::InvalidObservation`] with the index of the first value
    ///   that is not a finite number of magnitude at most
    ///   [`MAX_OBSERVATION`](super::MAX_OBSERVATION).
    ///
    /// Inputs are checked before the state changes: on an error the state
    /// is unchanged and `out` is not written.
    ///
    /// # Complexity
    ///
    /// Two passes over `observations`, no allocation.
    pub fn update_all(
        &mut self,
        observations: &[f64],
        out: &mut [Option<RollingValue>],
    ) -> Result<(), Error> {
        error::same_length(&[observations.len(), out.len()])?;
        if let Some(index) = observations.iter().position(|&x| !in_range(x)) {
            return Err(Error::InvalidObservation {
                index,
                value: observations[index],
            });
        }
        for (slot, &observation) in out.iter_mut().zip(observations) {
            *slot = self.step(observation);
        }
        Ok(())
    }

    /// The state, or `None` before the first observation (rebuild that
    /// state with [`Rolling::new`]).
    #[must_use]
    pub fn parts(&self) -> Option<RollingParts> {
        (self.len > 0).then_some(RollingParts {
            window: self.buffer.len(),
            next: self.next,
            len: self.len,
            shift: self.shift,
            total: self.total.sum,
            total_compensation: self.total.compensation,
            deviations: self.deviations.sum,
            deviations_compensation: self.deviations.compensation,
            squares: self.squares.sum,
            squares_compensation: self.squares.compensation,
            magnitude: self.magnitude,
        })
    }

    /// Rebuilds the state [`Rolling::parts`] read out, over the buffer the
    /// state used; continuing from it gives the same bits as the original.
    ///
    /// The sums are taken as given: they are checked to be finite, not
    /// recomputed from the buffer, since recomputing them would change
    /// their bits. Sums that do not match the buffer, which `parts` never
    /// reads out, give values that do not match it either, until the next
    /// recomputation; such values may be infinite.
    ///
    /// # Errors
    ///
    /// - [`Error::CountTooSmall`] if `buffer` holds fewer than two values;
    /// - [`Error::InvalidParts`] if `window` is not the buffer's length,
    ///   `len` is zero or above it, or `next` is not where the next
    ///   observation of such a window goes;
    /// - [`Error::NotFinite`] or [`Error::OutOfRange`] if `shift` is not a
    ///   finite number of magnitude at most
    ///   [`MAX_OBSERVATION`](super::MAX_OBSERVATION);
    /// - [`Error::NotFinite`] if a sum, a compensation term or `magnitude`
    ///   is `NaN` or infinite;
    /// - [`Error::InvalidObservation`] if a value of the window in
    ///   `buffer` is not a finite number of magnitude at most
    ///   [`MAX_OBSERVATION`](super::MAX_OBSERVATION).
    pub fn from_parts(buffer: &'a mut [f64], parts: RollingParts) -> Result<Self, Error> {
        let capacity = error::at_least(Input::WindowLength, buffer.len(), MIN_WINDOW)?;
        if parts.window != capacity {
            return Err(Error::InvalidParts {
                reason: "`window` must equal the buffer's length",
            });
        }
        if parts.len == 0 || parts.len > capacity {
            return Err(Error::InvalidParts {
                reason: "`len` must be from 1 to the buffer's length",
            });
        }
        // The window fills from index 0 and wraps only once full.
        let next_valid = if parts.len < capacity {
            parts.next == parts.len
        } else {
            parts.next < capacity
        };
        if !next_valid {
            return Err(Error::InvalidParts {
                reason: "`next` must equal `len` until the window is full, \
                         and be an index of the buffer after",
            });
        }
        let shift = checked_in_range(Input::Shift, parts.shift)?;
        for value in [
            parts.total,
            parts.total_compensation,
            parts.deviations,
            parts.deviations_compensation,
            parts.squares,
            parts.squares_compensation,
            parts.magnitude,
        ] {
            error::finite(Input::Sum, value)?;
        }
        let occupied = &buffer[..parts.len];
        if let Some(index) = occupied.iter().position(|&x| !in_range(x)) {
            return Err(Error::InvalidObservation {
                index,
                value: occupied[index],
            });
        }
        Ok(Self {
            buffer,
            next: parts.next,
            len: parts.len,
            shift,
            total: Neumaier {
                sum: parts.total,
                compensation: parts.total_compensation,
            },
            deviations: Neumaier {
                sum: parts.deviations,
                compensation: parts.deviations_compensation,
            },
            squares: Neumaier {
                sum: parts.squares,
                compensation: parts.squares_compensation,
            },
            magnitude: parts.magnitude,
        })
    }

    /// One step with a valid observation.
    fn step(&mut self, observation: f64) -> Option<RollingValue> {
        let capacity = self.buffer.len();
        if self.len == capacity {
            let oldest = self.buffer[self.next];
            self.total.add(-oldest);
            let deviation = oldest - self.shift;
            self.deviations.add(-deviation);
            self.squares.add(-(deviation * deviation));
        } else {
            self.len += 1;
        }
        self.buffer[self.next] = observation;
        self.next = (self.next + 1) % capacity;
        if self.next != 0 {
            self.add(observation);
        }
        if self.next == 0 || self.cancelled() {
            self.recompute(observation);
        }
        (self.len == capacity).then(|| self.value(observation))
    }

    /// Adds `x` to the three sums.
    fn add(&mut self, x: f64) {
        self.total.add(x);
        let deviation = x - self.shift;
        let square = deviation * deviation;
        self.deviations.add(deviation);
        self.squares.add(square);
        self.magnitude += square;
    }

    /// Whether the sum of squares may have lost its precision: the
    /// `f64::EPSILON²` term of Neumaier's bound, over at most `3n`
    /// additions between scheduled recomputations (`n` at the last one,
    /// two per update after) of terms whose magnitudes sum to at most
    /// `2·magnitude` (each square removed was added first), exceeds
    /// `f64::EPSILON` times the sum.
    fn cancelled(&self) -> bool {
        CANCELLATION_FACTOR * count_as_f64(self.buffer.len()) * f64::EPSILON * self.magnitude
            > self.squares.value()
    }

    /// Recomputes the sums from the window around a new shift.
    fn recompute(&mut self, shift: f64) {
        self.shift = shift;
        self.total = Neumaier::ZERO;
        self.deviations = Neumaier::ZERO;
        self.squares = Neumaier::ZERO;
        self.magnitude = 0.0;
        // Only the slots written so far: before the window fills, the rest
        // hold whatever the caller's buffer held.
        for index in 0..self.len {
            self.add(self.buffer[index]);
        }
    }

    /// The statistics of the full window, whose newest observation is
    /// `newest`.
    fn value(&self, newest: f64) -> RollingValue {
        let n = count_as_f64(self.len);
        let deviations = self.deviations.value();
        // Cancellation can leave a variance that is zero in exact
        // arithmetic slightly negative.
        let variance =
            ((self.squares.value() - deviations * (deviations / n)) / (n - 1.0)).max(0.0);
        let std_dev = variance.sqrt();
        let sum = self.total.value();
        let mean = sum / n;
        RollingValue {
            sum,
            mean,
            std_dev,
            // From the deviations, not `newest − mean`: the rounding of the
            // mean of a price level can exceed a small spread. A zero
            // standard deviation gives ±∞ or NaN, filtered out.
            z_score: Some(((newest - self.shift) - deviations / n) / std_dev)
                .filter(|z| z.is_finite()),
        }
    }
}
