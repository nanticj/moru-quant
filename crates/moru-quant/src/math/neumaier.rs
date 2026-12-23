//! Compensated summation, so long sums, and sums that add and remove
//! observations over a stream, do not collect rounding error.

/// A running sum with Neumaier's compensation term (A. Neumaier,
/// "Rundungsfehleranalyse einiger Verfahren zur Summation endlicher
/// Summen", *ZAMM* 54, 1974; Unverified: from memory, not rechecked,
/// 2026-12-13): the rounding error of each addition is kept in
/// `compensation`, so `sum + compensation` is accurate to a few
/// `f64::EPSILON` of the true sum plus `n·f64::EPSILON²` of the sum of
/// the magnitudes added.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Neumaier {
    pub(crate) sum: f64,
    pub(crate) compensation: f64,
}

impl Neumaier {
    /// The empty sum.
    pub(crate) const ZERO: Self = Self {
        sum: 0.0,
        compensation: 0.0,
    };

    /// Adds `x`.
    pub(crate) fn add(&mut self, x: f64) {
        let total = self.sum + x;
        // The smaller operand loses the bits that do not fit: recover them
        // from it.
        self.compensation += if self.sum.abs() >= x.abs() {
            (self.sum - total) + x
        } else {
            (x - total) + self.sum
        };
        self.sum = total;
    }

    /// The compensated sum.
    pub(crate) fn value(&self) -> f64 {
        self.sum + self.compensation
    }
}

/// The compensated sum of `values`.
pub(crate) fn sum(values: impl Iterator<Item = f64>) -> f64 {
    let mut total = Neumaier::ZERO;
    for value in values {
        total.add(value);
    }
    total.value()
}
