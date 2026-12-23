//! Batch forms of [`price`], [`greeks`] and [`implied_volatility`] over
//! slices of their inputs (R9, `docs/design/architecture.md#performance`).

use crate::analytic::OptionType;
use crate::error::{self, Error};

use super::{Greeks, Inputs, Parameters, Quote, greeks, implied_volatility, price};

/// [`price`] of `option_type` for each of `rows`, each checked by
/// [`Inputs::new`], into `out`: element `i` is the same `Ok` or `Err` as
/// the scalar call on `rows[i]`.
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
/// use moru_quant::analytic::OptionType;
/// use moru_quant::analytic::bsm::{self, Parameters};
///
/// let at = |strike| Parameters {
///     spot: 100.0,
///     strike,
///     rate: 0.05,
///     cost_of_carry: 0.05,
///     volatility: 0.2,
///     time: 0.5,
/// };
/// let mut out = [Ok(0.0); 2];
/// bsm::price_batch(OptionType::Call, &[at(95.0), at(-1.0)], &mut out)?;
/// assert!(out[0].is_ok());
/// assert!(out[1].is_err());
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn price_batch(
    option_type: OptionType,
    rows: &[Parameters],
    out: &mut [Result<f64, Error>],
) -> Result<(), Error> {
    error::same_length(&[rows.len(), out.len()])?;
    for (slot, &parameters) in out.iter_mut().zip(rows) {
        *slot = Inputs::new(parameters).map(|inputs| price(option_type, &inputs));
    }
    Ok(())
}

/// [`greeks`] of `option_type` for each of `rows`, each checked by
/// [`Inputs::new`], into `out`: element `i` is the same `Ok` or `Err` as
/// the scalar calls on `rows[i]`.
///
/// # Errors
///
/// As [`price_batch`].
///
/// # Complexity
///
/// One pass, no allocation.
pub fn greeks_batch(
    option_type: OptionType,
    rows: &[Parameters],
    out: &mut [Result<Greeks, Error>],
) -> Result<(), Error> {
    error::same_length(&[rows.len(), out.len()])?;
    for (slot, &parameters) in out.iter_mut().zip(rows) {
        *slot = Inputs::new(parameters).and_then(|inputs| greeks(option_type, &inputs));
    }
    Ok(())
}

/// [`implied_volatility`] of `option_type` for each of `quotes` into
/// `out`: element `i` is the same `Ok` or `Err` as the scalar call on
/// `quotes[i]`.
///
/// # Errors
///
/// [`Error::LengthMismatch`] if `out` is not as long as `quotes`; `out` is
/// then not written. A quote without a volatility is reported in its own
/// element of `out`, not here.
///
/// # Complexity
///
/// One pass, no allocation; each quote costs one [`implied_volatility`]
/// search.
pub fn implied_volatility_batch(
    option_type: OptionType,
    quotes: &[Quote],
    out: &mut [Result<f64, Error>],
) -> Result<(), Error> {
    error::same_length(&[quotes.len(), out.len()])?;
    for (slot, &quote) in out.iter_mut().zip(quotes) {
        *slot = implied_volatility(option_type, quote);
    }
    Ok(())
}
