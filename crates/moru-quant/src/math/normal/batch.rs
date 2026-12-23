//! Batch forms of [`pdf`], [`cdf`] and [`inverse_cdf`] over a slice (R9,
//! `docs/design/architecture.md#performance`).

use crate::error::{self, Error};

use super::{cdf, inverse_cdf, pdf};

/// [`pdf`] of each element of `x` into `out`, the same bits as the scalar
/// calls.
///
/// # Errors
///
/// [`Error::LengthMismatch`] if `out` is not as long as `x`; `out` is then
/// not written.
///
/// # Complexity
///
/// One pass, no allocation.
pub fn pdf_batch(x: &[f64], out: &mut [f64]) -> Result<(), Error> {
    error::same_length(&[x.len(), out.len()])?;
    for (slot, &x) in out.iter_mut().zip(x) {
        *slot = pdf(x);
    }
    Ok(())
}

/// [`cdf`] of each element of `x` into `out`, the same bits as the scalar
/// calls.
///
/// # Errors
///
/// As [`pdf_batch`].
///
/// # Complexity
///
/// One pass, no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::math::normal;
///
/// let mut out = [0.0; 3];
/// normal::cdf_batch(&[-1.0, 0.0, 1.0], &mut out)?;
/// assert!((out[1] - 0.5).abs() < 1e-16);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn cdf_batch(x: &[f64], out: &mut [f64]) -> Result<(), Error> {
    error::same_length(&[x.len(), out.len()])?;
    for (slot, &x) in out.iter_mut().zip(x) {
        *slot = cdf(x);
    }
    Ok(())
}

/// [`inverse_cdf`] of each element of `p` into `out`: element `i` is the
/// same `Ok` or `Err` as the scalar call on `p[i]`.
///
/// # Errors
///
/// [`Error::LengthMismatch`] if `out` is not as long as `p`; `out` is then
/// not written. A probability outside `(0, 1)` is reported in its own
/// element of `out`, not here.
///
/// # Complexity
///
/// One pass, no allocation.
pub fn inverse_cdf_batch(p: &[f64], out: &mut [Result<f64, Error>]) -> Result<(), Error> {
    error::same_length(&[p.len(), out.len()])?;
    for (slot, &p) in out.iter_mut().zip(p) {
        *slot = inverse_cdf(p);
    }
    Ok(())
}
