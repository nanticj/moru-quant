//! Checks of inputs at the API boundary: each returns the value, or the
//! [`Error`] that names the input and why it was rejected.

use super::{Error, Input};

/// `value` if it is finite.
pub(crate) fn finite(input: Input, value: f64) -> Result<f64, Error> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::NotFinite { input, value })
    }
}

/// `value` if it is finite and greater than zero.
pub(crate) fn positive(input: Input, value: f64) -> Result<f64, Error> {
    if finite(input, value)? > 0.0 {
        Ok(value)
    } else {
        Err(Error::NotPositive { input, value })
    }
}

/// `value` if it is finite and zero or greater.
pub(crate) fn non_negative(input: Input, value: f64) -> Result<f64, Error> {
    if finite(input, value)? >= 0.0 {
        Ok(value)
    } else {
        Err(Error::Negative { input, value })
    }
}

/// `value·factor`, if it is a finite `f64` and, for a non-zero `value`, a
/// normal one: a product that falls below the normal range, zero included,
/// has lost precision. `quantity` names the product in the error.
pub(crate) fn scaled(value: f64, factor: f64, quantity: &'static str) -> Result<f64, Error> {
    let product = value * factor;
    if !product.is_finite() {
        Err(Error::Overflow { quantity })
    } else if value.abs() > 0.0 && !product.is_normal() {
        // Tested on `value`, not `product`: a product that rounds all the
        // way to zero has lost all of its precision too.
        Err(Error::Underflow { quantity })
    } else {
        Ok(product)
    }
}

/// `value` if it is at least `min`.
pub(crate) fn at_least(input: Input, value: usize, min: usize) -> Result<usize, Error> {
    if value >= min {
        Ok(value)
    } else {
        Err(Error::CountTooSmall { input, value, min })
    }
}

/// `value` if it is at most `max`.
pub(crate) fn at_most(input: Input, value: usize, max: usize) -> Result<usize, Error> {
    if value <= max {
        Ok(value)
    } else {
        Err(Error::CountTooLarge { input, value, max })
    }
}

/// `Ok` if every element of `values` is finite and within `min..=max`;
/// otherwise [`Error::InvalidElement`] for the first that is not.
pub(crate) fn elements_within(
    input: Input,
    values: &[f64],
    min: f64,
    max: f64,
) -> Result<(), Error> {
    for (index, &value) in values.iter().enumerate() {
        element_within(input, index, value, min, max)?;
    }
    Ok(())
}

/// `value`, the element at `index` of a slice of `input`, if it is finite
/// and within `min..=max`.
pub(crate) fn element_within(
    input: Input,
    index: usize,
    value: f64,
    min: f64,
    max: f64,
) -> Result<f64, Error> {
    if (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(Error::InvalidElement {
            input,
            index,
            value,
            min,
            max,
        })
    }
}

/// `value` if it is finite and within `min..=max`.
pub(crate) fn within(input: Input, value: f64, min: f64, max: f64) -> Result<f64, Error> {
    if (min..=max).contains(&finite(input, value)?) {
        Ok(value)
    } else {
        Err(Error::OutOfRange {
            input,
            value,
            min,
            max,
        })
    }
}

/// The first of `lengths`, if every other equals it: the lengths of slices
/// that pair up, or a computed size and the length of the slice that must have
/// it.
///
/// # Errors
///
/// [`Error::LengthMismatch`] with the first length as `expected` and the
/// first that differs as `actual`.
pub(crate) fn same_length(lengths: &[usize]) -> Result<usize, Error> {
    let expected = lengths.first().copied().unwrap_or(0);
    match lengths.iter().find(|&&actual| actual != expected) {
        Some(&actual) => Err(Error::LengthMismatch { expected, actual }),
        None => Ok(expected),
    }
}
