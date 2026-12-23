//! Exponential moving average over observations.

use crate::error::{self, Error, Input};

/// Exponential moving average of a stream of observations, one step per
/// observation: `EMAₜ = (1 − α)·EMAₜ₋₁ + α·xₜ`, seeded with the first
/// observation.
///
/// Time does not enter: every observation counts as one step. For decay
/// over irregular time, see [`super::EwmaVolatility`]. A span of `N`
/// observations corresponds to `α = 2 / (N + 1)`, the common convention.
///
/// Each step is a convex combination of two finite values, so the average
/// stays finite (Inferred: from the form; sampled, not proved, near
/// `f64::MAX`). Each step adds a rounding error of about `f64::EPSILON` of
/// the average, which decays with the weights, so the error, and how far
/// the average can leave the range of the observations, is at most about
/// `f64::EPSILON / α` of the largest observation in magnitude (Inferred:
/// from the recursion; Verified: up to 97 times `f64::EPSILON` on constant
/// series at a span of 1,000, 2026-12-19). Tests (`tests/stream.rs`) check
/// it against a direct evaluation of the weighted sum
/// (`tests/vectors/stream.py`) within `EMA_TOLERANCE`, `1e-14` of the
/// largest observation, and a long constant series against that bound.
///
/// # Units
///
/// The average is in the observations' unit; `α` has none.
///
/// # Examples
///
/// ```
/// use moru_quant::stream::Ema;
///
/// let mut ema = Ema::new(0.5)?;
/// assert!((ema.update(10.0)? - 10.0).abs() < 1e-15);
/// assert!((ema.update(20.0)? - 15.0).abs() < 1e-15);
/// assert!((ema.update(13.0)? - 14.0).abs() < 1e-15);
/// # Ok::<(), moru_quant::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ema {
    alpha: f64,
    value: Option<f64>,
}

/// The state of an [`Ema`] after its first observation, as plain values.
///
/// Every field is required and the struct is built with a literal when a
/// state is restored, so it is deliberately not `#[non_exhaustive]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EmaParts {
    /// The weight `α` of the newest observation, in `(0, 1]`.
    pub alpha: f64,
    /// The current average.
    pub value: f64,
}

impl Ema {
    /// An average with weight `alpha` on each new observation, before any
    /// observation.
    ///
    /// # Errors
    ///
    /// [`Error::NotFinite`] or [`Error::OutOfRange`] if `alpha` is not a
    /// finite number from `f64::MIN_POSITIVE` to `1`.
    pub fn new(alpha: f64) -> Result<Self, Error> {
        Ok(Self {
            alpha: valid_alpha(alpha)?,
            value: None,
        })
    }

    /// Adds one observation and returns the new average.
    ///
    /// # Errors
    ///
    /// [`Error::NotFinite`] if `observation` is `NaN` or infinite; the
    /// state is unchanged.
    pub fn update(&mut self, observation: f64) -> Result<f64, Error> {
        let observation = error::finite(Input::Observation, observation)?;
        Ok(self.step(observation))
    }

    /// Adds every observation in order, writing the average after each
    /// into `out`: the same bits as calling [`Ema::update`] on each.
    ///
    /// # Errors
    ///
    /// - [`Error::LengthMismatch`] if `out` is not as long as
    ///   `observations`;
    /// - [`Error::InvalidObservation`] with the index of the first value
    ///   that is `NaN` or infinite.
    ///
    /// Inputs are checked before the state changes: on an error the state
    /// is unchanged and `out` is not written.
    ///
    /// # Complexity
    ///
    /// Two passes over `observations`, no allocation.
    pub fn update_all(&mut self, observations: &[f64], out: &mut [f64]) -> Result<(), Error> {
        error::same_length(&[observations.len(), out.len()])?;
        if let Some((index, &value)) = observations
            .iter()
            .enumerate()
            .find(|(_, v)| !v.is_finite())
        {
            return Err(Error::InvalidObservation { index, value });
        }
        for (slot, &observation) in out.iter_mut().zip(observations) {
            *slot = self.step(observation);
        }
        Ok(())
    }

    /// The current average, or `None` before the first observation.
    #[must_use]
    pub fn value(&self) -> Option<f64> {
        self.value
    }

    /// The state, or `None` before the first observation (rebuild that
    /// state with [`Ema::new`]).
    #[must_use]
    pub fn parts(&self) -> Option<EmaParts> {
        self.value.map(|value| EmaParts {
            alpha: self.alpha,
            value,
        })
    }

    /// Rebuilds the state [`Ema::parts`] read out; continuing from it
    /// gives the same bits as the original.
    ///
    /// # Errors
    ///
    /// - [`Error::NotFinite`] or [`Error::OutOfRange`] if `alpha` is not
    ///   a finite number from `f64::MIN_POSITIVE` to `1`;
    /// - [`Error::NotFinite`] if `value` is `NaN` or infinite.
    pub fn from_parts(parts: EmaParts) -> Result<Self, Error> {
        Ok(Self {
            alpha: valid_alpha(parts.alpha)?,
            value: Some(error::finite(Input::Average, parts.value)?),
        })
    }

    /// One step with a valid observation.
    fn step(&mut self, observation: f64) -> f64 {
        // The convex form, not `v + α·(x − v)`: `x − v` overflows for
        // finite observations of opposite sign near `f64::MAX`.
        let value = match self.value {
            None => observation,
            Some(previous) => (1.0 - self.alpha) * previous + self.alpha * observation,
        };
        self.value = Some(value);
        value
    }
}

/// `alpha` if it is in `[f64::MIN_POSITIVE, 1]`.
fn valid_alpha(alpha: f64) -> Result<f64, Error> {
    error::within(Input::SmoothingFactor, alpha, f64::MIN_POSITIVE, 1.0)
}
