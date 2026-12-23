//! Allocation weights from a covariance matrix: inverse volatility and
//! equal risk contribution.

use super::CovarianceMatrix;
use crate::error::Error;
use crate::math::count_as_f64;

/// Default largest number of sweeps over the assets
/// [`equal_risk_contribution`] takes before it reports
/// [`Error::ToleranceNotReached`]; each sweep is `O(k²)`. Sample
/// covariances of 50 to 100 assets reach [`ERC_TOLERANCE`] in tens of
/// sweeps, and of 400 assets over 300 periods in 156 and 232 on two
/// made-up panels (Verified: release-build probes, 2026-12-19); strongly
/// negative correlations converge slowly, and two assets at `ρ = −0.999`
/// are refused (Verified: release-build probes, 2026-12-14; the last case is
/// `test_equal_risk_contribution_reports_tolerance_not_reached`).
pub const DEFAULT_ERC_MAX_SWEEPS: u32 = 10_000;

/// Largest deviation of a normalized risk contribution from `1/k` at which
/// [`equal_risk_contribution`] stops. The source stops at `1e-8`
/// (Griveau-Billion, Richard, Roncalli 2013, §3); `1e-12` is tighter, and
/// above the rounding of the contributions, a few `k·f64::EPSILON` relative
/// to the largest product in `(Σw)ᵢ`, while `k` is below a few thousand
/// and no correlation cancels a product by more than a factor of 100
/// (Inferred: the rounding of sums of `k` products).
pub const ERC_TOLERANCE: f64 = 1e-12;

/// Inverse-volatility weights, `wᵢ = (1/σᵢ) / Σⱼ (1/σⱼ)`, written to `out`
/// (one per asset): the equal-risk-contribution weights when every
/// correlation between assets is the same.
///
/// Each weight is accurate to a few `k·f64::EPSILON` relative (Inferred:
/// `k` correctly rounded square roots and divisions, and a sum of `k`
/// terms). Weights are positive and sum to one within that. Tests
/// (`tests/stats_weights.rs`) check them against `tests/vectors/weights.py`
/// within `1e-12` absolute.
///
/// # Errors
///
/// [`Error::LengthMismatch`] if `out` does not hold one value per asset.
///
/// # Complexity
///
/// `O(k)` time; no allocation.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, CovarianceMatrix};
///
/// // Volatilities 0.1 and 0.2: weights 2/3 and 1/3.
/// let covariance = CovarianceMatrix::new(&[0.01, 0.0, 0.0, 0.04], 2)?;
/// let mut weights = [0.0; 2];
/// stats::inverse_volatility(&covariance, &mut weights)?;
/// assert!((weights[0] - 2.0 / 3.0).abs() < 1e-15);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn inverse_volatility(covariance: &CovarianceMatrix<'_>, out: &mut [f64]) -> Result<(), Error> {
    weights_for(covariance, out)?;
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = 1.0 / covariance.get(i, i).sqrt();
    }
    let total: f64 = out.iter().sum();
    for slot in out.iter_mut() {
        *slot /= total;
    }
    Ok(())
}

/// Equal-risk-contribution weights, written to `out` (one per asset): the
/// positive weights summing to one under which every asset contributes the
/// same share of the portfolio's volatility, `wᵢ·(Σw)ᵢ / (wᵀΣw) = 1/k`.
///
/// T. Griveau-Billion, J.-C. Richard, T. Roncalli, "A fast algorithm for
/// computing high-dimensional risk parity portfolios", 2013
/// (arXiv:1311.4057v1, read 2026-12-14): cyclical coordinate descent on
/// `min √(xᵀΣx) − Σᵢ bᵢ ln xᵢ`, each step setting one weight to the
/// positive root of its first-order condition (their eq. (4)) with
/// `bᵢ = 1/k`, from equal weights; the result scaled to sum to one. The
/// iteration converges for a positive-definite matrix (their Remark 2,
/// after P. Tseng, 2001). The matrix is first scaled by a power of two,
/// exactly, so its largest variance is in `[½, 1)`: the weights do not
/// depend on that scale, and no step overflows; a variance that leaves the
/// normal `f64` range when scaled, more than about `2^1022` below the
/// largest, is reported as not positive semi-definite. It stops when every
/// normalized risk contribution is within [`ERC_TOLERANCE`] of `1/k`; the
/// weights are then within about that tolerance over the smallest
/// eigenvalue of the correlation matrix (Inferred: the first-order
/// conditions' Jacobian at the solution). Tests (`tests/stats_weights.rs`)
/// check them against `tests/vectors/weights.py` within `1e-12` absolute,
/// the risk contributions within `ERC_TOLERANCE` plus `1e-13`, and the
/// weights against [`inverse_volatility`] at equal correlations within
/// `1e-10`.
///
/// # Errors
///
/// - [`Error::LengthMismatch`] if `out` does not hold one value per asset;
/// - [`Error::NotPositiveSemidefinite`] if a portfolio's variance `wᵀΣw`
///   comes out zero, negative or not a number: the matrix is singular in a
///   direction the iterates reach, within the tolerance of
///   [`CovarianceMatrix::new`]'s semi-definiteness check; or if a variance
///   is more than about `2^1022` below the largest;
/// - [`Error::ToleranceNotReached`] with the sweeps taken and the largest
///   deviation reached, if the contributions are not within
///   [`ERC_TOLERANCE`] after `max_sweeps` sweeps, or that deviation is not
///   a number. The last iterate is never returned.
///
/// `out` holds intermediate values after an error.
///
/// # Complexity
///
/// `O(k²)` time per sweep, at most `max_sweeps` sweeps; one allocation of
/// `k` values.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, CovarianceMatrix, DEFAULT_ERC_MAX_SWEEPS};
///
/// // Uncorrelated assets: the weights are the inverse volatilities.
/// let covariance = CovarianceMatrix::new(&[0.01, 0.0, 0.0, 0.04], 2)?;
/// let mut weights = [0.0; 2];
/// stats::equal_risk_contribution(&covariance, DEFAULT_ERC_MAX_SWEEPS, &mut weights)?;
/// assert!((weights[0] - 2.0 / 3.0).abs() < 1e-12);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn equal_risk_contribution(
    covariance: &CovarianceMatrix<'_>,
    max_sweeps: u32,
    out: &mut [f64],
) -> Result<(), Error> {
    let k = weights_for(covariance, out)?;
    let inverse = covariance.unit_scale();
    let entry = |i: usize, j: usize| covariance.get(i, j) * inverse;
    // A subnormal variance has lost precision the weights would inherit.
    if (0..k).any(|i| !entry(i, i).is_normal()) {
        return Err(Error::NotPositiveSemidefinite);
    }
    let budget = 1.0 / count_as_f64(k);
    out.fill(budget);
    // `Σw`, kept up to date through each sweep and recomputed at its start,
    // so rounding does not accumulate across sweeps.
    let mut product = vec![0.0; k];
    let mut residual = f64::NAN;
    let mut sweeps = 0;
    while sweeps < max_sweeps {
        sweeps += 1;
        multiply(&entry, out, &mut product);
        let mut variance = positive(dot(out, &product))?;
        for i in 0..k {
            let variance_i = entry(i, i);
            let (weight, row) = (get(out, i), get(&product, i));
            let others = row - weight * variance_i;
            let scaled = budget * variance.sqrt();
            let root = (others * others + 4.0 * variance_i * scaled).sqrt();
            // The positive root of `σᵢ²·x² + others·x − b·σ(w) = 0`, eq. (4),
            // in the form that does not cancel: `others` and `root` add when
            // `others ≥ 0`, and subtract with opposite signs otherwise.
            let updated = if others >= 0.0 {
                2.0 * scaled / (others + root)
            } else {
                (root - others) / (2.0 * variance_i)
            };
            let step = updated - weight;
            for (j, slot) in product.iter_mut().enumerate() {
                *slot += entry(j, i) * step;
            }
            // `wᵀΣw` changes by `2·δ·(Σw)ᵢ + δ²·σᵢ²` (eq. after (4)).
            variance = positive(variance + step * (2.0 * row + step * variance_i))?;
            if let Some(slot) = out.get_mut(i) {
                *slot = updated;
            }
        }
        multiply(&entry, out, &mut product);
        let variance = positive(dot(out, &product))?;
        // A `NaN` deviation makes the residual `NaN`, which fails the test.
        residual = out
            .iter()
            .zip(&product)
            .map(|(w, p)| (w * p / variance - budget).abs())
            .fold(
                0.0_f64,
                |worst, d| if d > worst || d.is_nan() { d } else { worst },
            );
        if residual <= ERC_TOLERANCE {
            let total: f64 = out.iter().sum();
            for slot in out.iter_mut() {
                *slot /= total;
            }
            return Ok(());
        }
        // Stop at once: a further sweep would fail on the `NaN` weights
        // with another error, where the documented one is this.
        if residual.is_nan() {
            break;
        }
    }
    Err(Error::ToleranceNotReached {
        sweeps,
        residual,
        tolerance: ERC_TOLERANCE,
    })
}

/// `variance` if it is positive; a `NaN` is not.
pub(super) fn positive(variance: f64) -> Result<f64, Error> {
    if variance > 0.0 {
        Ok(variance)
    } else {
        Err(Error::NotPositiveSemidefinite)
    }
}

/// The number of assets, if `out` holds one value per asset.
pub(super) fn weights_for(covariance: &CovarianceMatrix<'_>, out: &[f64]) -> Result<usize, Error> {
    let k = covariance.assets();
    if out.len() == k {
        Ok(k)
    } else {
        Err(Error::LengthMismatch {
            expected: k,
            actual: out.len(),
        })
    }
}

/// `Σw`, written to `product`, for the matrix `entry`.
fn multiply(entry: &impl Fn(usize, usize) -> f64, weights: &[f64], product: &mut [f64]) {
    for (i, slot) in product.iter_mut().enumerate() {
        *slot = weights
            .iter()
            .enumerate()
            .map(|(j, w)| entry(i, j) * w)
            .sum();
    }
}

/// `Σᵢ aᵢ·bᵢ`.
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// `values[i]`, or `0` past the end, which no caller reaches.
pub(super) fn get(values: &[f64], i: usize) -> f64 {
    values.get(i).copied().unwrap_or(0.0)
}
