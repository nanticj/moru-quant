//! A validated return series.

use crate::error::Error;

/// Fewest returns a [`Returns`] holds: two, so a sample standard deviation
/// (`n − 1 > 0`) is defined for every series.
pub(super) const MIN_RETURNS: usize = 2;

/// Largest magnitude of a return [`Returns::new`] accepts: far beyond any
/// return a market produces, and small enough that every sum of fourth
/// powers of deviations over a series of any length a slice can hold stays
/// a finite `f64`.
pub const MAX_RETURN: f64 = 1e50;

/// How the values of a return series compound.
///
/// Only [`super::drawdown`] and [`super::calmar_ratio`], which compound the
/// returns into wealth, read the kind; every other statistic takes the
/// values as they are. Excess returns over a rate or a benchmark, which the
/// ratios take, do not compound into wealth and can fall below `−1`: pass
/// them as [`ReturnKind::Log`], which admits them, and take no drawdown of
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ReturnKind {
    /// `rᵢ = Pᵢ / Pᵢ₋₁ − 1`: wealth compounds as `∏(1 + rᵢ)`. A value of
    /// `−1` loses everything; a value below `−1` is rejected.
    Simple,
    /// `rᵢ = ln(Pᵢ / Pᵢ₋₁)`: wealth compounds as `exp(∑ rᵢ)`.
    Log,
}

/// A return series checked once: at least two values, every one finite
/// and at most [`MAX_RETURN`] in magnitude, and no simple return below
/// `−1`.
///
/// The series is borrowed, not copied. Every statistic in
/// [`crate::stats`] takes it by reference and uses every value, so a
/// window is a subslice passed to [`Returns::new`].
///
/// # Invariants
///
/// `values().len() >= 2`; every value is finite and at most
/// [`MAX_RETURN`] in magnitude; with
/// [`ReturnKind::Simple`], every value is `−1` or greater.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Returns<'a> {
    values: &'a [f64],
    kind: ReturnKind,
}

impl<'a> Returns<'a> {
    /// Validates `values` as returns of `kind`.
    ///
    /// # Errors
    ///
    /// - [`Error::TooFewObservations`] if `values` holds fewer than two
    ///   returns; checked first;
    /// - [`Error::InvalidReturn`] with the index of the first value that is
    ///   `NaN`, infinite or above [`MAX_RETURN`] in magnitude, or, for
    ///   [`ReturnKind::Simple`], below `−1`.
    ///
    /// # Complexity
    ///
    /// One pass over `values`, no allocation.
    ///
    /// # Examples
    ///
    /// ```
    /// use moru_quant::stats::{ReturnKind, Returns};
    /// use moru_quant::Error;
    ///
    /// let returns = Returns::new(&[0.01, -0.02, 0.015], ReturnKind::Simple)?;
    /// assert_eq!(returns.values().len(), 3);
    ///
    /// let rejected = Returns::new(&[0.01, -1.5], ReturnKind::Simple);
    /// assert!(matches!(rejected, Err(Error::InvalidReturn { index: 1, .. })));
    /// # Ok::<(), moru_quant::Error>(())
    /// ```
    pub fn new(values: &'a [f64], kind: ReturnKind) -> Result<Self, Error> {
        if values.len() < MIN_RETURNS {
            return Err(Error::TooFewObservations {
                required: MIN_RETURNS,
                actual: values.len(),
            });
        }
        let lowest = match kind {
            ReturnKind::Simple => -1.0,
            ReturnKind::Log => -MAX_RETURN,
        };
        // A `NaN` fails both comparisons, so the range test rejects it too.
        if let Some((index, &value)) = values
            .iter()
            .enumerate()
            .find(|&(_, &value)| !(lowest..=MAX_RETURN).contains(&value))
        {
            return Err(Error::InvalidReturn { index, value });
        }
        Ok(Self { values, kind })
    }

    /// The returns, as passed to [`Returns::new`].
    #[must_use]
    pub fn values(&self) -> &'a [f64] {
        self.values
    }

    /// How the returns compound.
    #[must_use]
    pub fn kind(&self) -> ReturnKind {
        self.kind
    }
}
