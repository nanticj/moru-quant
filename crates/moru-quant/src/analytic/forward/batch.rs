//! Batch forms of [`price`] and [`implied_cost_of_carry`] over slices of
//! their inputs (R9, `docs/design/architecture.md#performance`).

use crate::error::{self, Error};

use super::{Parameters, Quote, implied_cost_of_carry, price};

/// [`price`] for each of `rows` into `out`: element `i` is the same `Ok` or
/// `Err` as the scalar call on `rows[i]`.
///
/// # Errors
///
/// [`Error::LengthMismatch`] if `out` is not as long as `rows`; `out` is
/// then not written. An invalid row is reported in its own element of
/// `out`, not here.
///
/// # Complexity
///
/// One pass, no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::analytic::forward::{self, Parameters};
///
/// let at = |spot| Parameters {
///     spot,
///     cost_of_carry: 0.03,
///     time: 0.5,
/// };
/// let mut out = [Ok(0.0); 2];
/// forward::price_batch(&[at(100.0), at(-100.0)], &mut out)?;
/// assert!(out[0].is_ok());
/// assert!(out[1].is_err());
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn price_batch(rows: &[Parameters], out: &mut [Result<f64, Error>]) -> Result<(), Error> {
    error::same_length(&[rows.len(), out.len()])?;
    for (slot, &parameters) in out.iter_mut().zip(rows) {
        *slot = price(parameters);
    }
    Ok(())
}

/// [`implied_cost_of_carry`] for each of `quotes` into `out`: element `i` is
/// the same `Ok` or `Err` as the scalar call on `quotes[i]`.
///
/// # Errors
///
/// [`Error::LengthMismatch`] if `out` is not as long as `quotes`; `out` is
/// then not written. An invalid quote is reported in its own element of
/// `out`, not here.
///
/// # Complexity
///
/// One pass, no allocation.
pub fn implied_cost_of_carry_batch(
    quotes: &[Quote],
    out: &mut [Result<f64, Error>],
) -> Result<(), Error> {
    error::same_length(&[quotes.len(), out.len()])?;
    for (slot, &quote) in out.iter_mut().zip(quotes) {
        *slot = implied_cost_of_carry(quote);
    }
    Ok(())
}
