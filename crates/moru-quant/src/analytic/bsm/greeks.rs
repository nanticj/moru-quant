//! Greeks of the generalized Black–Scholes–Merton price (E. G. Haug, *The
//! Complete Guide to Option Pricing Formulas*, 2nd ed., McGraw-Hill, 2007,
//! chapter 2), with the cost of carry `b` held separate from the rate `r`.
//!
//! ```text
//! delta      call  e^((b−r)T)·N(d1)              put  −e^((b−r)T)·N(−d1)
//! gamma            e^((b−r)T)·n(d1) / (S·σ·√T)
//! vega             S·e^((b−r)T)·n(d1)·√T
//! theta      call  −S·e^((b−r)T)·n(d1)·σ/(2√T) − (b−r)·S·e^((b−r)T)·N(d1) − r·K·e^(−rT)·N(d2)
//!            put   −S·e^((b−r)T)·n(d1)·σ/(2√T) + (b−r)·S·e^((b−r)T)·N(−d1) + r·K·e^(−rT)·N(−d2)
//! rho              −T·V                                       (b held fixed)
//! carry rho  call  T·S·e^((b−r)T)·N(d1)          put  −T·S·e^((b−r)T)·N(−d1)
//! vanna            −e^((b−r)T)·n(d1)·d2 / σ
//! vomma            vega·d1·d2 / σ
//! charm      call  −e^((b−r)T)·[n(d1)·(b/(σ√T) − d2/(2T)) + (b−r)·N(d1)]
//!            put   −e^((b−r)T)·[n(d1)·(b/(σ√T) − d2/(2T)) − (b−r)·N(−d1)]
//! ```
//!
//! `N` is the standard normal CDF and `n` its density.
//!
//! The definitions and signs are those of the VBA functions in Haug's
//! companion spreadsheet for chapters 1 and 2 (`GDelta`, `GGamma`,
//! `GVega`, `GTheta`, `GCarry`, `GDdeltaDvol`, `GDvegaDvol`,
//! `GDdeltaDtime`). Its `GRho` is the rate sensitivity when `b = r`, that
//! is `rho + carry_rho` here; its `GRhoFO` (`−T·V`) is `rho`.

use super::Inputs;
use crate::analytic::OptionType;
use crate::error::Error;
use crate::math::normal;

/// Sensitivities of a European option price `V` under the generalized
/// Black–Scholes–Merton model.
///
/// # Units
///
/// Plain derivatives in the units of [`Inputs`], with no market quoting
/// convention applied: vega and vomma per unit of volatility (`1.0` =
/// 100 %), rho and carry rho per unit of rate (not per basis point), theta
/// and charm per year of elapsed time (not per day). Prices are in the
/// currency units of spot and strike.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Greeks {
    /// `∂V/∂S`.
    pub delta: f64,
    /// `∂²V/∂S²`; the same for a call and a put.
    pub gamma: f64,
    /// `∂V/∂σ`; the same for a call and a put.
    pub vega: f64,
    /// `−∂V/∂T`: the change in value as one year passes, all else fixed.
    pub theta: f64,
    /// `∂V/∂r` with the cost of carry `b` held fixed. When `b` moves with
    /// `r` (`b = r` or `b = r − q`), the total rate sensitivity is
    /// `rho + carry_rho`.
    pub rho: f64,
    /// `∂V/∂b` with the rate `r` held fixed.
    pub carry_rho: f64,
    /// `∂²V/∂S∂σ`; the same for a call and a put.
    pub vanna: f64,
    /// `∂²V/∂σ²`; the same for a call and a put.
    pub vomma: f64,
    /// `−∂delta/∂T`: the change in delta as one year passes, all else fixed.
    pub charm: f64,
}

/// Greeks of a European option under the generalized Black–Scholes–Merton
/// model, computed together from one evaluation of `d1`, `d2`, `N` and `n`.
///
/// Every Greek is a closed form (see the module formulas). Its absolute
/// error is within a few `f64::EPSILON · (1 + |(b−r)T| + |r·T|)` times the
/// magnitude of its terms: the rounding of the exponents, as for
/// [`super::price`], and of [`normal::cdf`] and [`normal::pdf`] (measured;
/// their documented bounds allow up to about `50·f64::EPSILON`), plus the
/// effect of the errors in `d1` and `d2`, each about
/// `δ = f64::EPSILON·((max(1, |ln(S/K)|) + |b·T|)/(σ·√T) + σ·√T)`
/// absolute and independent of each other. A term with `n(d1)` moves by
/// about `|d1|·δ` relative, which is the inputs' own sensitivity, as one
/// ulp of `S`, `K`, `b`, `σ` or `T` moves `d1` as much; a Greek formed as a
/// difference of `N(d1)` and `N(d2)` terms (theta, rho) can lose that much
/// relative to its terms. A Greek with a factor `d1` or `d2` (vanna, vomma,
/// and charm where its `d2/(2T)` term dominates) also carries an absolute
/// error of about `δ` times that factor's coefficient, so near `d = 0` its
/// relative error grows like `δ/|d|`. For example, with `|ln(S/K)|` and
/// `|b·T|` at most about `1`, `|d1|·δ` is about `5e-13` at `σ·√T ≈ 70`
/// (where `|d1| ≈ 35`) and `6e-11` at `σ·√T ≈ 2e-4` and `|d1| ≈ 25`; with
/// `|ln(S/K)| ≈ |b·T| ≈ 100` it is about `1e-4` at `|d1| ≈ 25` and
/// `σ·√T` = [`super::MIN_STD_DEV`]. Where
/// `n(d1)`, `N(±d)` or a product formed from them falls below the normal
/// `f64` range, a term loses precision or becomes `0`; inside the domain
/// every such term is below `1e-80` in absolute value, but a Greek made of
/// such terms can come out `0`, or with the wrong sign when two of them
/// nearly cancel. Tests (`tests/bsm_greeks.rs`) check published examples
/// to their printed precision and agreement with central differences of
/// [`super::price`] within `FD_TOLERANCE`; `tests/bsm_invariants.rs`
/// checks over random inputs across the domain that every Greek is finite,
/// gamma and vega are non-negative, and the delta and carry-rho parities
/// hold within `DELTA_TOLERANCE`.
///
/// # Errors
///
/// - [`Error::NoTimeValue`] if `σ·√T` is zero: gamma and the other
///   curvature terms have no finite value at the forward then, and a
///   caller asking for Greeks of an expired or zero-volatility option is
///   better served by an error than by a limit.
///
/// # Invariants
///
/// Within the module's *Domain* every Greek is a finite `f64`.
///
/// # Units
///
/// See [`Greeks`].
///
/// # Examples
///
/// ```
/// use moru_quant::analytic::bsm::{self, Inputs, Parameters};
/// use moru_quant::analytic::OptionType;
///
/// // Non-dividend stock: b = r. Rate sensitivity is rho + carry_rho.
/// // Expected values from J. C. Hull, Options, Futures, and Other
/// // Derivatives, 8th ed., Examples 18.1 (delta) and 18.7 (rho)
/// // (Unverified: not rechecked against print, 2026-12-23).
/// let inputs = Inputs::new(Parameters {
///     spot: 49.0,
///     strike: 50.0,
///     rate: 0.05,
///     cost_of_carry: 0.05,
///     volatility: 0.20,
///     time: 0.3846,
/// })?;
/// let g = bsm::greeks(OptionType::Call, &inputs)?;
/// assert!((g.delta - 0.522).abs() < 5e-4);
/// assert!((g.rho + g.carry_rho - 8.91).abs() < 5e-3);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn greeks(option_type: OptionType, inputs: &Inputs) -> Result<Greeks, Error> {
    let Inputs {
        spot,
        rate,
        cost_of_carry,
        volatility,
        time,
        discounted_spot,
        discounted_strike,
        log_moneyness,
        std_dev,
        ..
    } = *inputs;
    if std_dev <= 0.0 {
        return Err(Error::NoTimeValue);
    }
    let (d1, d2) = super::d1_d2(log_moneyness, std_dev);
    // σ·√T > 0 implies σ > 0 and T > 0, so the divisions below are defined.
    let sqrt_time = time.sqrt();
    let carry_factor = discounted_spot / spot;
    let density = normal::pdf(d1);
    let spot_density = discounted_spot * density;
    let net_carry = cost_of_carry - rate;
    let vega = spot_density * sqrt_time;
    let decay = -spot_density * volatility / (2.0 * sqrt_time);
    let charm_base = carry_factor * density * (cost_of_carry / std_dev - d2 / (2.0 * time));
    let (n1, n2) = super::side_cdfs(option_type, d1, d2);
    let (delta, theta, carry_rho, charm) = match option_type {
        OptionType::Call => (
            carry_factor * n1,
            decay - net_carry * discounted_spot * n1 - rate * discounted_strike * n2,
            time * discounted_spot * n1,
            -(charm_base + net_carry * carry_factor * n1),
        ),
        OptionType::Put => (
            -carry_factor * n1,
            decay + net_carry * discounted_spot * n1 + rate * discounted_strike * n2,
            -time * discounted_spot * n1,
            -(charm_base - net_carry * carry_factor * n1),
        ),
    };
    Ok(Greeks {
        delta,
        gamma: carry_factor * density / (spot * std_dev),
        vega,
        theta,
        rho: -time * super::value(option_type, discounted_spot, discounted_strike, n1, n2),
        carry_rho,
        vanna: -carry_factor * density * d2 / volatility,
        vomma: vega * d1 * d2 / volatility,
        charm,
    })
}
