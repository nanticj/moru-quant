//! Volatility targeting: the leverage that scales a strategy's returns to a
//! target volatility.

use std::num::FpCategory;

use super::Returns;
use super::covariance::ewma;
use super::shrinkage::binary_scale;
use crate::error::{self, Error, Input};

/// The quantity [`Error::Underflow`] names for a lost square.
const SQUARED_RETURN: &str = "rₜ² (scaled to the largest return)";

/// The quantity [`Error::Underflow`] names for a lost target.
const SCALED_TARGET: &str = "σ* (scaled to the largest return)";

/// How [`volatility_target_leverage`] measures and targets volatility.
///
/// Every field is required and the struct is built with a literal, so the
/// three numbers cannot be swapped by position; it is deliberately not
/// `#[non_exhaustive]`: a new input would be a new type or function, not a
/// new field here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolatilityTarget {
    /// Decay `λ` of the exponentially weighted variance, in `[0, 1]`.
    pub decay: f64,
    /// Target volatility `σ*` per period of the returns, above zero.
    pub target: f64,
    /// Largest leverage `L`, above zero.
    pub max_leverage: f64,
}

/// The leverage that scales a strategy to a target volatility, after each
/// return, written to `out` (one per return): `min(σ* / σ̂ₜ, L)`, where
/// `σ*` is `target`, `L` is `max_leverage`, and `σ̂ₜ` the exponentially
/// weighted volatility of the returns up to and including return `t`,
/// `σ̂ₜ² = λ·σ̂ₜ₋₁² + (1 − λ)·rₜ²` from `σ̂₀² = r₀²` (RiskMetrics 1996,
/// §5.2.1, with its zero mean). `out[t]` is the leverage to hold over the
/// period after return `t`: it uses no later return.
///
/// For the half-life equivalent to `λ`, see
/// [`crate::stream::EwmaVolatility`].
///
/// This is the plain definition of volatility targeting; a variance-scaled
/// form (leverage proportional to `1/σ̂²`) is not offered. Where `σ̂ₜ` is
/// zero (every return it weights is zero: with `λ = 0` only the last, with
/// `λ = 1` only the first) the leverage is `L`.
///
/// The returns are scaled by a power of two first, so the largest, when
/// normal, is in `[½, 1)`; the result does not depend on that scale. A
/// target more than about `2^1022` below the largest return has no normal
/// scaled value, and a non-zero return more than about `2^511` below the
/// largest no normal square: both are reported rather than computed with
/// lost precision. Each leverage below the cap is
/// accurate to `1e-14` relative for `λ` up to `0.97` (Verified:
/// `tests/stats_volatility_target.rs` against exact rationals); as `λ`
/// approaches 1 the per-update errors add up to about
/// `f64::EPSILON/(1 − λ)` at worst (Inferred: from the recursion); the
/// largest seen at `λ = 0.999` was `15·f64::EPSILON` (Verified: 40 random
/// series of 12,499 returns against 60-digit decimals, 2026-12-19).
///
/// # Errors
///
/// - [`Error::LengthMismatch`] if `out` does not hold one value per return;
/// - [`Error::NotFinite`] if `decay`, `target` or `max_leverage` is not
///   finite;
/// - [`Error::OutOfRange`] for [`Input::DecayFactor`] if `decay` is not in
///   `[0, 1]`;
/// - [`Error::NotPositive`] for [`Input::TargetVolatility`] or
///   [`Input::MaxLeverage`] if `target` or `max_leverage` is not above
///   zero;
/// - [`Error::Underflow`] if a non-zero return's square, or `target`,
///   scaled to the largest return, is not a normal `f64`.
///
/// The length is checked first, then `decay`, `target` and `max_leverage`
/// in that order, then the squares, then the scaled target.
///
/// `out` is unchanged after an error.
///
/// # Units
///
/// `target` is per period of the returns: an annual target `σₐ` for daily
/// returns is `σₐ / √252` with 252 periods per year.
///
/// # Complexity
///
/// Three passes over the returns; no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, ReturnKind, Returns, VolatilityTarget};
///
/// // Returns of magnitude 0.02 with a target of 0.01: leverage ½ throughout.
/// let returns = Returns::new(&[0.02, -0.02, 0.02, -0.02], ReturnKind::Log)?;
/// let config = VolatilityTarget { decay: 0.94, target: 0.01, max_leverage: 3.0 };
/// let mut leverage = [0.0; 4];
/// stats::volatility_target_leverage(&returns, &config, &mut leverage)?;
/// assert!(leverage.iter().all(|l| (l - 0.5).abs() < 1e-15));
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn volatility_target_leverage(
    returns: &Returns<'_>,
    config: &VolatilityTarget,
    out: &mut [f64],
) -> Result<(), Error> {
    let values = returns.values();
    error::same_length(&[values.len(), out.len()])?;
    let decay = error::within(Input::DecayFactor, config.decay, 0.0, 1.0)?;
    let target = error::positive(Input::TargetVolatility, config.target)?;
    let cap = error::positive(Input::MaxLeverage, config.max_leverage)?;
    let largest = values.iter().fold(0.0_f64, |m, r| m.max(r.abs()));
    let (inverse, _) = binary_scale(largest);
    let square = |r: f64| {
        let scaled = r * inverse;
        scaled * scaled
    };
    // A non-zero return whose square is lost would read as zero volatility
    // and give the cap, chosen through the largest return of the whole
    // series, a later one included.
    if values.iter().any(|&r| r != 0.0 && !square(r).is_normal()) {
        return Err(Error::Underflow {
            quantity: SQUARED_RETURN,
        });
    }
    // `target·inverse` can overflow for tiny returns, and a zero variance
    // (every weighted return zero) divides to infinity: either way the
    // leverage is infinite before the cap, which is the right limit.
    let scaled_target = target * inverse;
    // Classified, not compared with `f64::MIN_POSITIVE`, so no mutant
    // differs only at that bound; an infinite scaled target, the right
    // limit above, passes.
    if matches!(
        scaled_target.classify(),
        FpCategory::Subnormal | FpCategory::Zero
    ) {
        return Err(Error::Underflow {
            quantity: SCALED_TARGET,
        });
    }
    let squares = values.iter().map(|&r| square(r));
    for (slot, variance) in out.iter_mut().zip(ewma(decay, squares)) {
        *slot = (scaled_target / variance.sqrt()).min(cap);
    }
    Ok(())
}
