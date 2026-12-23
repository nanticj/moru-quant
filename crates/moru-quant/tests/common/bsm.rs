//! `analytic::bsm` inputs from the positional tuples of the test tables,
//! and a finiteness check over every Greek.

use moru_quant::Error;
use moru_quant::analytic::bsm::{Greeks, Inputs, Parameters};

/// Inputs in the column order of the test tables: `(S, K, r, b, σ, T)`.
pub(crate) type Values = (f64, f64, f64, f64, f64, f64);

/// `Parameters` from positional values, in the order of [`Values`].
pub(crate) fn parameters(
    spot: f64,
    strike: f64,
    rate: f64,
    cost_of_carry: f64,
    volatility: f64,
    time: f64,
) -> Parameters {
    Parameters {
        spot,
        strike,
        rate,
        cost_of_carry,
        volatility,
        time,
    }
}

/// Validated `Inputs` from [`Values`].
pub(crate) fn inputs(values: Values) -> Result<Inputs, Error> {
    let (spot, strike, rate, carry, volatility, time) = values;
    Inputs::new(parameters(spot, strike, rate, carry, volatility, time))
}

/// Whether every Greek in `g` is finite.
pub(crate) fn greeks_are_finite(g: &Greeks) -> bool {
    [
        g.delta,
        g.gamma,
        g.vega,
        g.theta,
        g.rho,
        g.carry_rho,
        g.vanna,
        g.vomma,
        g.charm,
    ]
    .iter()
    .all(|value| value.is_finite())
}
