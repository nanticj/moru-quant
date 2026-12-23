//! Sum and mean of the observations within a span of time.

use std::num::NonZeroU64;

use super::{checked_in_range, in_range};
use crate::error::{self, Error, Input};
use crate::math::count_as_f64;
use crate::math::neumaier::Neumaier;

/// Smallest buffer: one observation, the newest, which every window holds.
const MIN_CAPACITY: usize = 1;

/// Factor of `c·f64::EPSILON·magnitude` below which the sums have cancelled
/// (`TimeWindow::cancelled`): `4c` additions of terms whose magnitudes sum
/// to at most `2·magnitude`.
const CANCELLATION_FACTOR: f64 = 8.0;

/// Sum and mean of the observations within `span` time units of the newest:
/// those at times `tᵢ` with `t − tᵢ < span`, where `t` is the newest
/// observation's time, so a span of `1` holds only the newest. Until the
/// stream is `span` long, the window holds every observation so far, which
/// cover less than the span: the value has no warm-up marker.
///
/// The observations are kept, with their timestamps, in a ring buffer the
/// caller supplies, and nothing is allocated. Any number of observations
/// can fall within a span, so one that would make the window hold more
/// than the buffer's length is an error ([`Error::WindowFull`]), never a
/// silent eviction: size the buffer for the densest span the stream can
/// have.
///
/// The window is kept as two running sums with Neumaier compensation: the
/// observations, for the sum and mean, and their magnitudes `Σ|xᵢ|`. Both
/// are recomputed from the window each time the write position wraps
/// (every `c` updates, for a buffer of length `c`), and also when removals
/// have cancelled `Σ|xᵢ|` below `8c·f64::EPSILON` times the magnitudes
/// added since the last recomputation: past that point the
/// `f64::EPSILON²` term of Neumaier's error bound (at most `4c` additions
/// between recomputations, of terms whose magnitudes sum to at most twice
/// those added) could exceed `f64::EPSILON·Σ|xᵢ|`, as when large
/// observations leave the window. So the sum carries an absolute error of
/// a few `f64::EPSILON` times `Σ|xᵢ|` of the window, the mean that over
/// the count (Inferred: from the form and Neumaier's bound). Tests
/// (`tests/stream_time_window.rs`) check every value against
/// `tests/vectors/stream.py` within `8·f64::EPSILON` of that scale, and
/// the sum over 10⁶ updates against a fresh compensated sum of the
/// window.
///
/// # Units
///
/// Timestamps and the span in the caller's time unit; the sum and mean in
/// the observations' unit.
///
/// # Complexity
///
/// `O(1 + k)` per update, where `k` observations leave the window, plus
/// `O(m)` for each recomputation of a window of `m` observations: once
/// every `c` updates, and once more each time observations large against
/// the rest of the window leave it, or the window becomes all zeros
/// after holding other values. With a buffer of more than about `10⁷`
/// that holds only a few observations, the magnitudes added between
/// wraps also reach the threshold, about once every
/// `m / (8c·f64::EPSILON)` updates; each such recomputation costs `O(m)`
/// for that small `m`.
///
/// # Examples
///
/// ```
/// use std::num::NonZeroU64;
///
/// use moru_quant::stream::TimeWindow;
///
/// let mut buffer = [(0, 0.0); 8];
/// let span = NonZeroU64::new(10).ok_or("zero span")?;
/// let mut window = TimeWindow::new(&mut buffer, span)?;
/// window.update(0, 1.0)?;
/// window.update(4, 2.0)?;
/// let value = window.update(9, 6.0)?;
/// assert_eq!(value.count, 3);
/// assert!((value.mean - 3.0).abs() < 1e-15);
/// // At time 10 the observation at 0 has left: 10 − 0 is not below 10.
/// let value = window.update(10, 4.0)?;
/// assert_eq!(value.count, 3);
/// assert!((value.sum - 12.0).abs() < 1e-14);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct TimeWindow<'a> {
    buffer: &'a mut [(i64, f64)],
    span: NonZeroU64,
    next: usize,
    len: usize,
    total: Neumaier,
    absolute: Neumaier,
    magnitude: f64,
}

/// The statistics of a time window after an update.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct TimeWindowValue {
    /// Sum of the window's observations.
    pub sum: f64,
    /// Mean of the window's observations.
    pub mean: f64,
    /// Number of observations in the window, at least `1`: the newest is
    /// always in it.
    pub count: usize,
}

/// The state of a [`TimeWindow`] after its first observation, as plain
/// values; the observations themselves stay in the caller's buffer.
///
/// Every field is required and the struct is built with a literal when a
/// state is restored, so it is deliberately not `#[non_exhaustive]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeWindowParts {
    /// Length of the buffer the state used.
    pub capacity: usize,
    /// The span of the window, in time units.
    pub span: NonZeroU64,
    /// Index in the buffer the next observation is written to.
    pub next: usize,
    /// Number of observations in the window, from `1` to `capacity`; they
    /// end just before `next`, wrapping around the buffer.
    pub len: usize,
    /// Running sum of the observations.
    pub total: f64,
    /// Compensation term of `total`.
    pub total_compensation: f64,
    /// Running sum of the observations' magnitudes.
    pub absolute: f64,
    /// Compensation term of `absolute`.
    pub absolute_compensation: f64,
    /// Sum of the magnitudes added to `absolute` since the sums were last
    /// recomputed.
    pub magnitude: f64,
}

impl<'a> TimeWindow<'a> {
    /// An empty window over `span` time units, holding at most
    /// `buffer.len()` observations in `buffer`.
    ///
    /// # Errors
    ///
    /// [`Error::CountTooSmall`] if `buffer` is empty.
    pub fn new(buffer: &'a mut [(i64, f64)], span: NonZeroU64) -> Result<Self, Error> {
        error::at_least(Input::WindowCapacity, buffer.len(), MIN_CAPACITY)?;
        Ok(Self {
            buffer,
            span,
            next: 0,
            len: 0,
            total: Neumaier::ZERO,
            absolute: Neumaier::ZERO,
            magnitude: 0.0,
        })
    }

    /// Adds one observation at `time`, drops those no longer within the
    /// span, and returns the window's statistics.
    ///
    /// # Errors
    ///
    /// The state is unchanged on every error:
    ///
    /// - [`Error::NotFinite`] or [`Error::OutOfRange`] if `observation` is
    ///   not a finite number of magnitude at most
    ///   [`MAX_OBSERVATION`](super::MAX_OBSERVATION);
    /// - [`Error::TimeNotIncreasing`] if `time` is not later than the
    ///   previous observation's;
    /// - [`Error::WindowFull`] if the window would hold more observations
    ///   than the buffer.
    pub fn update(&mut self, time: i64, observation: f64) -> Result<TimeWindowValue, Error> {
        let observation = checked_in_range(Input::Observation, observation)?;
        if let Some(previous) = self.newest_time()
            && time <= previous
        {
            return Err(Error::TimeNotIncreasing { previous, time });
        }
        let expired = (0..self.len)
            .take_while(|&i| self.expires(self.time_at(i), time))
            .count();
        if self.len - expired == self.buffer.len() {
            return Err(Error::WindowFull {
                capacity: self.buffer.len(),
                time,
            });
        }
        Ok(self.step(time, observation))
    }

    /// Adds every observation in order, writing the statistics after each
    /// into `out`: the same bits as calling [`TimeWindow::update`] on each.
    /// Its values are overwritten, so `out` can be filled with
    /// `TimeWindowValue::default()` (`vec![TimeWindowValue::default(); n]`).
    ///
    /// # Errors
    ///
    /// - [`Error::LengthMismatch`] if `observations` or `out` is not as
    ///   long as `times`;
    /// - [`Error::InvalidObservation`] with the index of the first value
    ///   that is not a finite number of magnitude at most
    ///   [`MAX_OBSERVATION`](super::MAX_OBSERVATION);
    /// - [`Error::TimeNotIncreasing`] at the first time not later than the
    ///   one before it, the state's newest included;
    /// - [`Error::WindowFull`] at the first observation that would not fit.
    ///
    /// The checks run in that order, each over the whole slice, so an
    /// error of an earlier kind is reported even when one of a later kind
    /// comes first in time. Inputs are checked before the state changes:
    /// on an error the state is unchanged and `out` is not written.
    ///
    /// # Complexity
    ///
    /// Three passes over the inputs and one over the window, no
    /// allocation.
    pub fn update_all(
        &mut self,
        times: &[i64],
        observations: &[f64],
        out: &mut [TimeWindowValue],
    ) -> Result<(), Error> {
        error::same_length(&[times.len(), observations.len(), out.len()])?;
        if let Some(index) = observations.iter().position(|&x| !in_range(x)) {
            return Err(Error::InvalidObservation {
                index,
                value: observations[index],
            });
        }
        let mut previous = self.newest_time();
        for &time in times {
            if let Some(previous) = previous
                && time <= previous
            {
                return Err(Error::TimeNotIncreasing { previous, time });
            }
            previous = Some(time);
        }
        // The window over the state's observations followed by the new
        // ones: `oldest` moves as the streaming updates would drop them.
        let time_of = |k: usize| {
            if k < self.len {
                self.time_at(k)
            } else {
                times[k - self.len]
            }
        };
        let mut oldest = 0;
        for (j, &time) in times.iter().enumerate() {
            let newest = self.len + j;
            while self.expires(time_of(oldest), time) {
                oldest += 1;
            }
            if newest - oldest == self.buffer.len() {
                return Err(Error::WindowFull {
                    capacity: self.buffer.len(),
                    time,
                });
            }
        }
        for ((slot, &time), &observation) in out.iter_mut().zip(times).zip(observations) {
            *slot = self.step(time, observation);
        }
        Ok(())
    }

    /// The state, or `None` before the first observation (rebuild that
    /// state with [`TimeWindow::new`]).
    #[must_use]
    pub fn parts(&self) -> Option<TimeWindowParts> {
        (self.len > 0).then_some(TimeWindowParts {
            capacity: self.buffer.len(),
            span: self.span,
            next: self.next,
            len: self.len,
            total: self.total.sum,
            total_compensation: self.total.compensation,
            absolute: self.absolute.sum,
            absolute_compensation: self.absolute.compensation,
            magnitude: self.magnitude,
        })
    }

    /// Rebuilds the state [`TimeWindow::parts`] read out, over the buffer
    /// the state used; continuing from it gives the same bits as the
    /// original.
    ///
    /// The sums are taken as given: they are checked to be finite, not
    /// recomputed from the buffer, since recomputing them would change
    /// their bits. Sums that do not match the buffer, which `parts` never
    /// reads out, give values that do not match it either, until the next
    /// recomputation; such values may be infinite.
    ///
    /// # Errors
    ///
    /// - [`Error::CountTooSmall`] if `buffer` is empty;
    /// - [`Error::InvalidParts`] if `capacity` is not the buffer's length,
    ///   `len` is zero or above it, `next` is not an index of the buffer,
    ///   or the window's times are not increasing or not within `span` of
    ///   the newest;
    /// - [`Error::NotFinite`] if a sum, a compensation term or `magnitude`
    ///   is `NaN` or infinite;
    /// - [`Error::InvalidObservation`] with the buffer index of a value of
    ///   the window that is not a finite number of magnitude at most
    ///   [`MAX_OBSERVATION`](super::MAX_OBSERVATION).
    pub fn from_parts(buffer: &'a mut [(i64, f64)], parts: TimeWindowParts) -> Result<Self, Error> {
        let capacity = error::at_least(Input::WindowCapacity, buffer.len(), MIN_CAPACITY)?;
        if parts.capacity != capacity {
            return Err(Error::InvalidParts {
                reason: "`capacity` must equal the buffer's length",
            });
        }
        if parts.len == 0 || parts.len > capacity || parts.next >= capacity {
            return Err(Error::InvalidParts {
                reason: "`len` must be from 1 to the buffer's length, and `next` an index \
                         of the buffer",
            });
        }
        for value in [
            parts.total,
            parts.total_compensation,
            parts.absolute,
            parts.absolute_compensation,
            parts.magnitude,
        ] {
            error::finite(Input::Sum, value)?;
        }
        let window = Self {
            buffer,
            span: parts.span,
            next: parts.next,
            len: parts.len,
            total: Neumaier {
                sum: parts.total,
                compensation: parts.total_compensation,
            },
            absolute: Neumaier {
                sum: parts.absolute,
                compensation: parts.absolute_compensation,
            },
            magnitude: parts.magnitude,
        };
        for i in 0..window.len {
            let index = window.index(i);
            let (time, value) = window.buffer[index];
            if !in_range(value) {
                return Err(Error::InvalidObservation { index, value });
            }
            if i > 0 && time <= window.time_at(i - 1) {
                return Err(Error::InvalidParts {
                    reason: "the window's times must increase from the oldest to the newest",
                });
            }
        }
        if let Some(newest) = window.newest_time()
            && window.expires(window.time_at(0), newest)
        {
            return Err(Error::InvalidParts {
                reason: "the window's oldest time must be within `span` of the newest",
            });
        }
        Ok(window)
    }

    /// Buffer index of the window's `i`-th observation, the oldest `0`.
    fn index(&self, i: usize) -> usize {
        // `next + capacity − len` cannot overflow: both are at most the
        // length of a slice.
        (self.next + self.buffer.len() - self.len + i) % self.buffer.len()
    }

    /// Time of the window's `i`-th observation, the oldest `0`.
    fn time_at(&self, i: usize) -> i64 {
        self.buffer[self.index(i)].0
    }

    /// Time of the newest observation, or `None` before the first.
    fn newest_time(&self) -> Option<i64> {
        self.len.checked_sub(1).map(|i| self.time_at(i))
    }

    /// Whether an observation at `old` has left the window at `time`.
    fn expires(&self, old: i64, time: i64) -> bool {
        // `abs_diff`: exact for any two `i64`, where `time − old` could
        // overflow; times only increase, so it is `time − old`.
        time.abs_diff(old) >= self.span.get()
    }

    /// One step with a valid observation that fits.
    fn step(&mut self, time: i64, observation: f64) -> TimeWindowValue {
        while self.len > 0 && self.expires(self.time_at(0), time) {
            let oldest = self.buffer[self.index(0)].1;
            self.total.add(-oldest);
            self.absolute.add(-oldest.abs());
            self.len -= 1;
        }
        self.buffer[self.next] = (time, observation);
        self.next = (self.next + 1) % self.buffer.len();
        self.len += 1;
        if self.next != 0 {
            self.add(observation);
        }
        if self.next == 0 || self.cancelled() {
            self.recompute();
        }
        let sum = self.total.value();
        TimeWindowValue {
            sum,
            mean: sum / count_as_f64(self.len),
            count: self.len,
        }
    }

    /// Adds `x` to the sums.
    fn add(&mut self, x: f64) {
        self.total.add(x);
        self.absolute.add(x.abs());
        self.magnitude += x.abs();
    }

    /// Whether the sums may have lost their precision: the
    /// `f64::EPSILON²` term of Neumaier's bound, over at most `4c`
    /// additions between scheduled recomputations (up to `c` at the last
    /// one, then one per update and one per observation removed) of terms
    /// whose magnitudes sum to at most `2·magnitude` (each value removed
    /// was added first), exceeds `f64::EPSILON·Σ|xᵢ|`.
    fn cancelled(&self) -> bool {
        CANCELLATION_FACTOR * count_as_f64(self.buffer.len()) * f64::EPSILON * self.magnitude
            > self.absolute.value()
    }

    /// Recomputes the sums from the window, oldest first.
    fn recompute(&mut self) {
        self.total = Neumaier::ZERO;
        self.absolute = Neumaier::ZERO;
        self.magnitude = 0.0;
        for i in 0..self.len {
            self.add(self.buffer[self.index(i)].1);
        }
    }
}
