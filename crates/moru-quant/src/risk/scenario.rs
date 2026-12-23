//! Spot × volatility scenario grids over [`bsm`].
//!
//! A grid is the base inputs of [`bsm`] with the spot moved by each shock
//! of one [`Axis`] and the volatility by each shock of another; every other
//! input is held. Cells are written row-major: spot shock `i` and
//! volatility shock `j` at `i·m + j`, for `m` volatility shocks. Each cell
//! is the same `Ok` or `Err` as [`Inputs::new`] and the scalar function on
//! its shocked [`Parameters`], bit for bit; a shock that moves an input out
//! of [`bsm`]'s domain (a spot of zero or below, a negative volatility)
//! is reported in its own cell.

use crate::analytic::OptionType;
use crate::analytic::bsm::{self, Greeks, Inputs, Parameters};
use crate::error::{self, Error};

/// How a shock moves an input `x`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Shift {
    /// To `x·(1 + s)`: a shock of `−0.1` is a 10 % fall.
    Relative,
    /// To `x + s`, in the units of the input: a volatility shock of `0.05`
    /// adds five volatility points, a spot shock of `−2` lowers the spot
    /// by two currency units.
    Absolute,
}

impl Shift {
    /// `x` moved by `shock`.
    fn apply(self, x: f64, shock: f64) -> f64 {
        match self {
            Self::Relative => x * (1.0 + shock),
            Self::Absolute => x + shock,
        }
    }
}

/// The shocks of one input of a grid and how they move it.
///
/// Built with a literal, like [`Parameters`]: both fields are required.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis<'a> {
    /// The shocks, in the order of the grid; `0` (relative or absolute)
    /// keeps the base value.
    pub shocks: &'a [f64],
    /// How each shock moves the input.
    pub shift: Shift,
}

/// The base inputs with the spot and volatility moved.
fn shocked(
    base: Parameters,
    spot: Axis<'_>,
    spot_shock: f64,
    volatility: Axis<'_>,
    volatility_shock: f64,
) -> Parameters {
    Parameters {
        spot: spot.shift.apply(base.spot, spot_shock),
        volatility: volatility.shift.apply(base.volatility, volatility_shock),
        ..base
    }
}

/// Writes `value` of each cell's shocked inputs, row-major, to `out`.
fn grid<T>(
    base: Parameters,
    spot: Axis<'_>,
    volatility: Axis<'_>,
    out: &mut [Result<T, Error>],
    value: impl Fn(&Inputs) -> Result<T, Error>,
) -> Result<(), Error> {
    // Saturates: an `out` of `usize::MAX` elements of a non-zero size
    // cannot exist, so a saturated count mismatches every `out`.
    let count = spot.shocks.len().saturating_mul(volatility.shocks.len());
    error::same_length(&[count, out.len()])?;
    let cells = spot
        .shocks
        .iter()
        .flat_map(|&s| volatility.shocks.iter().map(move |&v| (s, v)));
    for (slot, (s, v)) in out.iter_mut().zip(cells) {
        *slot =
            Inputs::new(shocked(base, spot, s, volatility, v)).and_then(|inputs| value(&inputs));
    }
    Ok(())
}

/// [`bsm::price`] of `option_type` over the spot × volatility grid around
/// `base`, written to `out` row-major (see the module documentation).
///
/// # Errors
///
/// [`Error::LengthMismatch`] if `out` does not hold one cell per pair of
/// shocks; `out` is then not written. A cell whose shocked inputs
/// [`Inputs::new`] refuses holds that error.
///
/// # Units
///
/// As [`Parameters`]; a relative shock is a fraction (`−0.1` for −10 %),
/// an absolute shock is in the units of its input.
///
/// # Complexity
///
/// One evaluation per cell, no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::analytic::OptionType;
/// use moru_quant::analytic::bsm::Parameters;
/// use moru_quant::risk::scenario::{self, Axis, Shift};
///
/// let base = Parameters {
///     spot: 100.0,
///     strike: 100.0,
///     rate: 0.05,
///     cost_of_carry: 0.05,
///     volatility: 0.2,
///     time: 0.5,
/// };
/// // Spot −10 %, 0, +10 %; volatility −5 and +5 points.
/// let spot = Axis { shocks: &[-0.1, 0.0, 0.1], shift: Shift::Relative };
/// let volatility = Axis { shocks: &[-0.05, 0.05], shift: Shift::Absolute };
/// let mut prices = [Ok(0.0); 6];
/// scenario::bsm_prices(OptionType::Call, base, spot, volatility, &mut prices)?;
/// // A call gains with spot and with volatility.
/// assert!(matches!((&prices[5], &prices[4]), (Ok(up), Ok(down)) if up > down));
/// assert!(matches!((&prices[3], &prices[1]), (Ok(up), Ok(down)) if up > down));
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn bsm_prices(
    option_type: OptionType,
    base: Parameters,
    spot: Axis<'_>,
    volatility: Axis<'_>,
    out: &mut [Result<f64, Error>],
) -> Result<(), Error> {
    grid(base, spot, volatility, out, |inputs| {
        Ok(bsm::price(option_type, inputs))
    })
}

/// [`bsm::greeks`] of `option_type` over the spot × volatility grid around
/// `base`, written to `out` row-major (see the module documentation).
///
/// # Errors
///
/// As [`bsm_prices`]; a cell also holds the error of [`bsm::greeks`] on
/// its inputs (no time value).
///
/// # Units
///
/// As [`bsm_prices`]; the Greeks as [`Greeks`] states.
///
/// # Complexity
///
/// One evaluation per cell, no allocation.
pub fn bsm_greeks(
    option_type: OptionType,
    base: Parameters,
    spot: Axis<'_>,
    volatility: Axis<'_>,
    out: &mut [Result<Greeks, Error>],
) -> Result<(), Error> {
    grid(base, spot, volatility, out, |inputs| {
        bsm::greeks(option_type, inputs)
    })
}
