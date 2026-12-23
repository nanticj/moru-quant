//! Cornish–Fisher (modified) value at risk and expected shortfall of a
//! return series.

use super::moments::Central;
use super::{Returns, TailRisk};
use crate::error::Error;
use crate::math::normal;

/// The statistic, as [`Error::ZeroDenominator`] names it.
const STATISTIC: &str = "Cornish–Fisher value at risk";

/// The quantities, as [`Error::Underflow`] names them.
const TAIL: &str = "tail probability α";
const STANDARD_DEVIATION: &str = "standard deviation √m₂";

/// The quantities, as [`Error::Overflow`] names them.
const TAIL_MEAN: &str = "Edgeworth tail mean E = (∫ z dG₂(z) over z ≤ g)/α";
const EXPECTED_SHORTFALL: &str = "Cornish–Fisher expected shortfall −μ − σ·min(E, g)";

/// Cornish–Fisher value at risk and expected shortfall of `returns` at
/// tail probability `tail` (`α`, e.g. `0.05`), from the mean, standard
/// deviation, skewness and excess kurtosis of the series.
///
/// K. Boudt, B. Peterson, C. Croux, "Estimation and decomposition of
/// downside risk for portfolios with non-normal returns", *J. of Risk*
/// 11(2), 2008/09, pp. 79–103 (read 2026-12-15), for a portfolio of one
/// asset. With the mean `μ`, the moment standard deviation `σ = √m₂`,
/// skewness `s` and excess kurtosis `k`, and `z = Φ⁻¹(α)`; their eq. 6
/// defines the moments of the distribution, `m_q = E[(r − μ)^q]`, and
/// this crate estimates them from the series with divisor `n`,
/// `m_q = Σ(rᵢ − r̄)^q / n`, as [`super::skewness`] and
/// [`super::excess_kurtosis`] do:
///
/// - the second-order Cornish–Fisher quantile (eq. 12)
///   `g = z + (z² − 1)·s/6 + (z³ − 3z)·k/24 − (2z³ − 5z)·s²/36`;
/// - value at risk, their modified VaR (eq. 13; after Zangari 1996,
///   Unverified: as the source states it, not read):
///   `−μ − σ·g`;
/// - expected shortfall, their operational modified ES (eq. 19):
///   `−μ − σ·min(E, g)`, with `E` the mean of `z ≤ g` under the
///   second-order Edgeworth expansion of the distribution (eq. 18),
///   `E = −(φ(g) + (I₄ − 6I₂ + 3φ(g))·k/24 + (I₃ − 3I₁)·s/6
///   + (I₆ − 15I₄ + 45I₂ − 15φ(g))·s²/72) / α`, where
///   `I_q = ∫_{−∞}^{g} z^q·φ′(z) dz` (Appendix A): `I₀ = φ(g)`,
///   `I₁ = g·φ(g) − Φ(g)` and `I_q = g^q·φ(g) + q·I_{q−2}`. Expanded,
///   the `Φ(g)` terms cancel and
///   `E = −φ(g)·(1 + (g⁴ − 2g² − 1)·k/24 + g³·s/6
///   + (g⁶ − 9g⁴ + 9g² + 3)·s²/72) / α`, the form evaluated here.
///
/// The minimum keeps the expected shortfall at least the value at risk
/// where the Edgeworth density, which tends to zero far in the tail, makes
/// `E` fall above `g`. Both reduce to the Gaussian value at risk and
/// expected shortfall when `s = k = 0`. The source finds them good
/// approximations for moderate skewness and excess kurtosis and less
/// reliable as either grows or `α` tends to zero (its Section 4); the
/// expansion is evaluated whatever the moments, not refused. The `z³`
/// coefficient of `g` is `k/24 − s²/18`: when `k < 4s²/3` it is negative,
/// so as `α` tends to zero `g` turns positive and the value at risk can
/// become a gain (negative). With large skewness this happens at ordinary
/// tails too: a series dominated by one outlier has `k ≈ s²`, and 999 zero
/// returns with one of `−0.5` give a value at risk of about `−0.445` at
/// `α = 0.05`, with the expected shortfall at `−μ` (Verified: eq. 12–19
/// evaluated for that series, 2026-12-15). Check the sign of the result
/// where that matters.
///
/// Accurate to `1e-13` relative to the larger of the result and the
/// largest return magnitude for the series of
/// `tests/vectors/cornish_fisher.txt` (Verified:
/// `tests/stats_cornish_fisher.rs` against the independent script
/// `tests/vectors/cornish_fisher.py`, which integrates the
/// Edgeworth density numerically at 50 digits). A unit test checks the
/// source's Table 1 within its printed precision.
///
/// # Errors
///
/// - [`Error::ZeroDenominator`] if the series is constant.
/// - [`Error::ProbabilityOutOfRange`] if `tail` is not strictly between `0`
///   and `1`.
/// - [`Error::Underflow`] if `tail` or the standard deviation is below the
///   normal `f64` range, where it has lost precision.
/// - [`Error::Overflow`] if `E` is not finite (a `tail` near
///   `f64::MIN_POSITIVE`, where dividing by it overflows, with moments
///   that put the quantile `g` far from `z`), or if the expected shortfall
///   is not (`σ·E` beyond the `f64` range, for large returns at such a
///   `tail`).
///
/// # Units
///
/// The returns' units, per sampling period; a loss is positive.
///
/// # Complexity
///
/// Three passes over the series, no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, ReturnKind, Returns};
///
/// let returns = Returns::new(
///     &[0.02, -0.05, 0.01, -0.01, 0.03, -0.03, 0.00, 0.04],
///     ReturnKind::Simple,
/// )?;
/// let risk = stats::cornish_fisher_tail_risk(&returns, 0.05)?;
/// assert!(risk.expected_shortfall() >= risk.value_at_risk());
/// // The `eight 0.05` line of `tests/vectors/cornish_fisher.txt`.
/// assert!((risk.value_at_risk() - 0.049_415).abs() < 1e-6);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn cornish_fisher_tail_risk(returns: &Returns<'_>, tail: f64) -> Result<TailRisk, Error> {
    let central = Central::new(returns);
    let s = central.skewness(STATISTIC)?;
    let k = central.excess_kurtosis(STATISTIC)?;
    let (g, e) = standardized(tail, s, k)?;
    let mean = central.mean;
    let sigma = central.moment_std_dev();
    // Non-zero, since a constant series was refused above.
    if !sigma.is_normal() {
        return Err(Error::Underflow {
            quantity: STANDARD_DEVIATION,
        });
    }
    // Adding `+0` turns a loss of `−0` into `0`, so a zero has one sign.
    // `|g|` is a cubic in `|z| < 39` with coefficients bounded by the
    // series' length (`|s| ≤ √n`, `k ≤ n`), and returns are at most
    // `MAX_RETURN`, so the value at risk stays finite; `|E|` can reach
    // `f64::MAX`, so `σ·E` can overflow.
    let value_at_risk = -mean - sigma * g + 0.0;
    let expected_shortfall = -mean - sigma * e.min(g) + 0.0;
    if !expected_shortfall.is_finite() {
        return Err(Error::Overflow {
            quantity: EXPECTED_SHORTFALL,
        });
    }
    Ok(TailRisk::new(value_at_risk, expected_shortfall))
}

/// The Cornish–Fisher quantile `g` and the Edgeworth tail mean `E` of the
/// standardized returns, for skewness `s` and excess kurtosis `k`
/// (Boudt, Peterson and Croux, eq. 12 and 18).
fn standardized(tail: f64, s: f64, k: f64) -> Result<(f64, f64), Error> {
    let z = normal::inverse_cdf(tail)?;
    // `E` divides by `α`: a sub-normal `α` meets a `φ(g)` that has lost
    // precision too, and the quotient is wrong without being infinite.
    if !tail.is_normal() {
        return Err(Error::Underflow { quantity: TAIL });
    }
    let z2 = z * z;
    let z3 = z2 * z;
    let s2 = s * s;
    let g = z + (z2 - 1.0) * s / 6.0 + (z3 - 3.0 * z) * k / 24.0 - (2.0 * z3 - 5.0 * z) * s2 / 36.0;
    // The `Φ(g)` of `I₁` cancels in `I₃ − 3I₁`, so the bracket of eq. 18
    // is `φ(g)` times a polynomial in `g`; evaluating it so avoids
    // subtracting `Φ(g) ≈ 1` back out when `g > 0`.
    let g2 = g * g;
    let g4 = g2 * g2;
    let bracket = 1.0
        + (g4 - 2.0 * g2 - 1.0) * k / 24.0
        + g2 * g * s / 6.0
        + (g4 * g2 - 9.0 * g4 + 9.0 * g2 + 3.0) * s2 / 72.0;
    let e = -normal::pdf(g) * bracket / tail;
    if e.is_finite() {
        Ok((g, e))
    } else {
        Err(Error::Overflow {
            quantity: TAIL_MEAN,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::standardized;

    /// Boudt, Peterson and Croux, Table 1 (`α = 0.05`, skewed Student t):
    /// skewness, excess kurtosis, VaR, mVaR − VaR, ES, mES − ES, each
    /// printed to two decimals.
    const TABLE_1: [[f64; 6]; 9] = [
        [-2.06, 14.54, 1.82, 0.04, 2.82, 2.49],
        [-1.32, 3.53, 1.87, 0.05, 2.69, 0.41],
        [-0.79, 0.51, 1.88, -0.03, 2.46, -0.08],
        [0.0, 6.0, 1.56, -0.04, 2.24, 0.10],
        [0.0, 1.5, 1.61, 0.0, 2.18, 0.07],
        [0.0, 0.0, 1.64, 0.0, 2.06, 0.0],
        [1.52, 10.42, 1.27, -0.31, 1.65, -1.38],
        [0.96, 2.53, 1.34, -0.04, 1.68, -0.14],
        [0.56, 0.24, 1.43, 0.05, 1.70, 0.05],
    ];

    /// Each of mVaR and mES is a sum of two figures rounded to two
    /// decimals, so it is off by up to `0.01`, before the rounding of the
    /// printed moments.
    const TABLE_PRECISION: f64 = 0.01;

    /// The unit-variance, zero-mean modified VaR `−g` and modified ES `−E`
    /// (eq. 18, before the minimum of eq. 19, as the table prints it) at
    /// the table's moments match its mVaR and mES.
    #[test]
    fn test_cornish_fisher_matches_the_sources_table_1() -> Result<(), crate::Error> {
        for [s, k, var, var_error, es, es_error] in TABLE_1 {
            let (g, e) = standardized(0.05, s, k)?;
            assert!(
                (-g - (var + var_error)).abs() <= TABLE_PRECISION,
                "{s} {k}: mVaR {}",
                -g
            );
            assert!(
                (-e - (es + es_error)).abs() <= TABLE_PRECISION,
                "{s} {k}: mES {}",
                -e
            );
        }
        Ok(())
    }

    /// The smallest normal tail with skewness `20` and excess kurtosis
    /// `535.64`: the terms of `g` nearly cancel, so `g ≈ 3` lands far above
    /// `z ≈ −37.5`, where `φ(g)` times the bracket of eq. 18 is above `1`,
    /// and dividing it by `α ≈ 2.2e-308` overflows.
    #[test]
    fn test_cornish_fisher_reports_an_overflowing_tail_mean() {
        assert!(matches!(
            standardized(f64::MIN_POSITIVE, 20.0, 535.64),
            Err(crate::Error::Overflow { .. })
        ));
    }
}
