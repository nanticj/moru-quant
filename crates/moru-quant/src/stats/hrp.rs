//! Hierarchical-risk-parity weights.

use super::CovarianceMatrix;
use super::weights::{get, positive, weights_for};
use crate::error::Error;

/// Hierarchical-risk-parity weights, written to `out` (one per asset).
///
/// M. López de Prado, "Building diversified portfolios that outperform
/// out-of-sample", *J. of Portfolio Management* 42(4), 2016 (SSRN 2708678,
/// version of 2016-05-23, read 2026-12-14), in its three stages:
///
/// 1. tree clustering: the correlation distance `dᵢⱼ = √((1 − ρᵢⱼ)/2)`,
///    the Euclidean distance between columns of that matrix
///    `d̃ᵢⱼ = √(Σₙ (dₙᵢ − dₙⱼ)²)`, and single linkage on `d̃`, each merge
///    joining the two nearest clusters;
/// 2. quasi-diagonalization: the assets ordered by replacing each cluster
///    with its two constituents, first the one that was formed or listed
///    first;
/// 3. recursive bisection: the order cut into halves (the first holding
///    `⌊m/2⌋` of `m`), each half's variance that of its own
///    inverse-variance portfolio, and the weight split `α = 1 − V₁/(V₁+V₂)`
///    to the first half, `1 − α` to the second, down to single assets;
///    computed as `V₂/(V₁+V₂)` and `V₁/(V₁+V₂)`, equal in exact arithmetic,
///    so that each share is accurate relative to its own size.
///
/// A merge between equally distant pairs takes the pair whose ids, smaller
/// first, come first in lexicographic order ((0, 9) before (1, 2)), an
/// asset's id being its index and a cluster's `k` plus the number of merges
/// before it; the source leaves ties to its clustering library. Weights are
/// positive (unless one falls below the smallest positive `f64`) and sum to
/// one. Each is accurate to a few `k·f64::EPSILON` relative to its own size
/// while no cluster's variance nearly cancels, given the same order
/// (Inferred: products of at most `log₂ k + 1` split factors, each a
/// quotient of sums of up to `k²` terms; Verified: within `2.82·ε` of exact
/// rational weights on the vector matrices, up to `k = 25`,
/// 2026-12-14, and the small-weight test of two assets with variance
/// ratios up to `1e30`). Distances of distances that differ by less than
/// their rounding can order the merges differently from another
/// implementation. Tests (`tests/stats_hrp.rs`) check the weights against
/// the source's reference code run on `tests/vectors/hrp.py`, and a unit
/// test in this file checks the distances against its Examples 1–2.
///
/// # Errors
///
/// - [`Error::LengthMismatch`] if `out` does not hold one value per asset;
/// - [`Error::NotPositiveSemidefinite`] if a cluster's inverse-variance
///   portfolio has zero, negative or undefined variance: the matrix is
///   singular in that direction, within the tolerance of
///   [`CovarianceMatrix::new`]'s semi-definiteness check, or has a variance
///   more than about `2^1022` below the largest, which
///   underflows when the matrix is scaled.
///
/// `out` holds intermediate values after an error.
///
/// # Complexity
///
/// `O(k³)` time for the clustering; allocates `O(k²)` values.
///
/// # Examples
///
/// ```
/// use moru_quant::stats::{self, CovarianceMatrix};
///
/// // The source's Example 1 correlations with volatilities 0.2, 0.1, 0.3:
/// // assets 0 and 1 cluster first, so asset 2 is split from the pair
/// // {0, 1}, whose inverse-variance portfolio (0.2, 0.8) has variance
/// // 0.01248; asset 2 gets 1 − 0.09 / (0.09 + 0.01248).
/// let covariance = CovarianceMatrix::new(
///     &[0.04, 0.014, 0.012, 0.014, 0.01, -0.006, 0.012, -0.006, 0.09],
///     3,
/// )?;
/// let mut weights = [0.0; 3];
/// stats::hierarchical_risk_parity(&covariance, &mut weights)?;
/// assert!((weights[2] - (1.0 - 0.09 / 0.102_48)).abs() < 1e-15);
/// assert!((weights[0] - 0.2 * 0.09 / 0.102_48).abs() < 1e-15);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn hierarchical_risk_parity(
    covariance: &CovarianceMatrix<'_>,
    out: &mut [f64],
) -> Result<(), Error> {
    let k = weights_for(covariance, out)?;
    // Inverse variances of a matrix near the subnormal range overflow.
    let inverse = covariance.unit_scale();
    let entry = |i: usize, j: usize| covariance.get(i, j) * inverse;
    let distances = distances_of_distances(&correlation_distances(&entry, k), k);
    let order = quasi_diagonal(&single_linkage(&distances, k), k);
    out.fill(1.0);
    bisect(&entry, &order, out)
}

/// The correlation distances `√((1 − ρᵢⱼ)/2)` of the matrix `entry`,
/// `k × k`, with exactly `0` on the diagonal. A correlation is clamped to
/// `[−1, 1]`: [`CovarianceMatrix::new`] bounds its excess by the
/// semi-definiteness tolerance, and the rounding of `Σᵢⱼ / (σᵢ·σⱼ)` can
/// still put an exact `±1` just outside.
fn correlation_distances(entry: &impl Fn(usize, usize) -> f64, k: usize) -> Vec<f64> {
    let volatility: Vec<f64> = (0..k).map(|i| entry(i, i).sqrt()).collect();
    let mut out = vec![0.0; k * k];
    for i in 0..k {
        for j in 0..k {
            if i == j {
                continue;
            }
            let (a, b) = (get(&volatility, i.min(j)), get(&volatility, i.max(j)));
            let correlation = entry(i, j) / a / b;
            // A `NaN` from a variance that underflowed in the scaling stays;
            // the cluster variance it enters is `NaN` and is refused.
            if let Some(slot) = out.get_mut(i * k + j) {
                *slot = ((1.0 - correlation.clamp(-1.0, 1.0)) / 2.0).sqrt();
            }
        }
    }
    out
}

/// `d̃ᵢⱼ = √(Σₙ (dₙᵢ − dₙⱼ)²)` over the columns of `d`, `k × k`.
fn distances_of_distances(d: &[f64], k: usize) -> Vec<f64> {
    let mut out = vec![0.0; k * k];
    // Each pair once, below the diagonal; the diagonal stays `0`.
    for i in 0..k {
        for j in 0..i {
            let value = (0..k)
                .map(|n| {
                    let gap = get(d, n * k + i) - get(d, n * k + j);
                    gap * gap
                })
                .sum::<f64>()
                .sqrt();
            for index in [i * k + j, j * k + i] {
                if let Some(slot) = out.get_mut(index) {
                    *slot = value;
                }
            }
        }
    }
    out
}

/// Single linkage on the `k × k` distances: `k − 1` merges, each the two
/// cluster ids joined (smaller first), in the order made.
fn single_linkage(distances: &[f64], k: usize) -> Vec<(usize, usize)> {
    // `active[c]` holds the id of the cluster in slot `c`, `None` once
    // merged away; `between` the single-linkage distance between slots.
    let mut active: Vec<Option<usize>> = (0..k).map(Some).collect();
    let mut between = distances.to_vec();
    let mut merges = Vec::with_capacity(k.saturating_sub(1));
    for merge in 0..k.saturating_sub(1) {
        let mut best: Option<(f64, usize, usize, usize, usize)> = None;
        for a in 0..k {
            for b in a + 1..k {
                let (Some(Some(x)), Some(Some(y))) = (active.get(a), active.get(b)) else {
                    continue;
                };
                let (low, high) = ((*x).min(*y), (*x).max(*y));
                let distance = get(&between, a * k + b);
                let better = match best {
                    None => true,
                    // The nearest pair, ties to the smallest ids; the pairs
                    // are distinct, so the order is strict.
                    Some((d, l, h, _, _)) => distance
                        .total_cmp(&d)
                        .then((low, high).cmp(&(l, h)))
                        .is_lt(),
                };
                if better {
                    best = Some((distance, low, high, a, b));
                }
            }
        }
        let Some((_, low, high, a, b)) = best else {
            break;
        };
        merges.push((low, high));
        // The merged cluster takes slot `a`; its distance to every other
        // slot is the nearer of the two (the nearest point).
        for c in 0..k {
            let nearer = get(&between, a * k + c).min(get(&between, b * k + c));
            for index in [a * k + c, c * k + a] {
                if let Some(slot) = between.get_mut(index) {
                    *slot = nearer;
                }
            }
        }
        if let Some(slot) = active.get_mut(a) {
            *slot = Some(k + merge);
        }
        if let Some(slot) = active.get_mut(b) {
            *slot = None;
        }
    }
    merges
}

/// The assets in the order of stage 2: the last merge expanded, each
/// cluster replaced by its two constituents, first the smaller id.
fn quasi_diagonal(merges: &[(usize, usize)], k: usize) -> Vec<usize> {
    let mut order = Vec::with_capacity(k);
    // A stack rather than recursion: the tree can be `k − 1` deep.
    let mut pending = vec![merges.len() + k - 1];
    while let Some(id) = pending.pop() {
        match id.checked_sub(k).and_then(|m| merges.get(m)) {
            // Pushed second-first, so the first constituent comes out first.
            Some(&(first, second)) => {
                pending.push(second);
                pending.push(first);
            }
            None => order.push(id),
        }
    }
    order
}

/// Stage 3 on `order`, multiplying the weights in `out` (all `1` on entry).
/// A cluster variance that is not positive would give a split outside
/// `[0, 1]` and negative weights, or `NaN`.
fn bisect(
    entry: &impl Fn(usize, usize) -> f64,
    order: &[usize],
    out: &mut [f64],
) -> Result<(), Error> {
    let mut pending: Vec<&[usize]> = vec![order];
    while let Some(cluster) = pending.pop() {
        if cluster.len() < 2 {
            continue;
        }
        let (first, second) = cluster.split_at(cluster.len() / 2);
        let v1 = positive(cluster_variance(entry, first))?;
        let v2 = positive(cluster_variance(entry, second))?;
        let total = v1 + v2;
        for (part, factor) in [(first, v2 / total), (second, v1 / total)] {
            for &asset in part {
                if let Some(slot) = out.get_mut(asset) {
                    *slot *= factor;
                }
            }
        }
        pending.push(second);
        pending.push(first);
    }
    Ok(())
}

/// The variance of the inverse-variance portfolio of `assets`.
fn cluster_variance(entry: &impl Fn(usize, usize) -> f64, assets: &[usize]) -> f64 {
    let total: f64 = assets.iter().map(|&i| 1.0 / entry(i, i)).sum();
    let weight = |i: usize| 1.0 / entry(i, i) / total;
    assets
        .iter()
        .map(|&i| weight(i) * assets.iter().map(|&j| entry(i, j) * weight(j)).sum::<f64>())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The source's Examples 1 and 2: the correlations (1, .7, .2;
    /// .7, 1, −.2; .2, −.2, 1) give the distances (.3873, .6325, .7746)
    /// and the distances of distances (.5659, .9747, 1.1225), printed to
    /// four decimals; the volatilities do not change them.
    #[test]
    fn test_distances_match_the_source_examples() -> Result<(), Error> {
        let covariance = CovarianceMatrix::new(
            &[0.04, 0.014, 0.012, 0.014, 0.01, -0.006, 0.012, -0.006, 0.09],
            3,
        )?;
        let d = correlation_distances(&|i, j| covariance.get(i, j), 3);
        let tilde = distances_of_distances(&d, 3);
        for (values, expected) in [
            (&d, [0.3873, 0.6325, 0.7746]),
            (&tilde, [0.5659, 0.9747, 1.1225]),
        ] {
            for ((i, j), e) in [(0, 1), (0, 2), (1, 2)].into_iter().zip(expected) {
                assert!((values[i * 3 + j] - e).abs() < 5e-5, "({i}, {j})");
            }
        }
        // Examples 3–6, which number assets from 1: assets 0 and 1 merge
        // first, then asset 2 joins their cluster, id 3.
        assert_eq!(single_linkage(&tilde, 3), vec![(0, 1), (2, 3)]);
        assert_eq!(quasi_diagonal(&[(0, 1), (2, 3)], 3), vec![2, 0, 1]);
        Ok(())
    }
}
