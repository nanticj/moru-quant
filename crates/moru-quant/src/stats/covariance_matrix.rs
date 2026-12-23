//! A validated covariance matrix, the input of allocation weights.

use super::covariance::MIN_ASSETS;
use super::shrinkage::binary_scale;
use super::weights::get;
use crate::error::{self, Error, Input};
use crate::math::count_as_f64;

/// Largest magnitude of an entry [`CovarianceMatrix::new`] accepts: the
/// `f64` nearest 1e100, under an ulp below the exact square of
/// [`super::MAX_RETURN`] (the `f64` nearest 1e50). In exact arithmetic
/// every entry of [`super::ewma_covariance`] (weighted means of products
/// of returns) and [`super::ledoit_wolf`] (divisor `n`) is at most that
/// square, and an entry of a sample covariance ([`super::covariance`],
/// divisor `n − 1`) at most `n/(n − 1)` times it. Returns at or near
/// `MAX_RETURN` can therefore give entries above this bound, and the matrix
/// is then refused. It is also small enough that every product of the
/// matrix with weights in `[0, 1]` stays a finite `f64`; functions that
/// iterate on other weights scale the matrix first.
pub const MAX_COVARIANCE: f64 = 1e100;

/// Tolerance of the positive-semi-definiteness check of
/// [`CovarianceMatrix::new`], per asset, on the correlation scale (the
/// matrix divided by `σᵢ·σⱼ`, so every asset counts alike whatever its
/// variance): a pivot of the factorization at most `k` times this is taken
/// as zero, and the entries left after it must be within `k` times this of
/// zero. It is about `4500·f64::EPSILON`, above the rounding of the Schur
/// complements, a few `k·f64::EPSILON` times the growth of the
/// factorization (N. J. Higham, *Accuracy and Stability of Numerical
/// Algorithms*, 2nd ed., 2002, §10.3; Unverified: from memory; the
/// acceptance of rank-deficient matrices is tested), so a semi-definite
/// matrix of fewer observations than assets is accepted. A correlation
/// `1 + e` in magnitude leaves a pivot of about `−2e` after the other asset
/// of the pair, so it is refused from about `e = k/2` times this (Verified:
/// at `k` of 2, 3, 4, 6 and 10, 2026-12-19); a matrix whose correlation
/// matrix has a smallest eigenvalue below about `−k²` times this is refused
/// (Inferred: the entries left are bounded, not their norm).
pub const SEMIDEFINITE_TOLERANCE: f64 = 1e-12;

/// A `k × k` covariance matrix, row-major, checked once: at least one
/// asset, every entry finite and at most [`MAX_COVARIANCE`] in magnitude,
/// exactly symmetric, every variance on the diagonal positive and in the
/// normal `f64` range, and positive semi-definite within
/// [`SEMIDEFINITE_TOLERANCE`].
///
/// The matrix is borrowed, not copied. A singular matrix is accepted; a
/// function that needs more reports [`Error::NotPositiveSemidefinite`]
/// where it meets a portfolio with no positive variance. The matrices of
/// [`super::covariance`], [`super::ewma_covariance`] and
/// [`super::ledoit_wolf`] pass every check while each asset's variance is
/// a normal positive `f64` of at most [`MAX_COVARIANCE`] (a constant series
/// gives a zero one), that of [`super::ewma_covariance`] for a decay `λ` of
/// at most `0.9995`: nearer `1` its rounding, up to about
/// `f64::EPSILON / (1 − λ)` an entry, can exceed the tolerance where two
/// assets are perfectly correlated (Inferred: from that bound; Verified:
/// refused at `λ = 0.99999` over 100,000 proportional returns, 2026-12-19).
/// Such a matrix is accepted with one of the two assets left out.
///
/// # Invariants
///
/// `values().len() == assets()²`, `assets() >= 1`; every entry is finite
/// and at most [`MAX_COVARIANCE`] in magnitude; entry `(i, j)` equals entry
/// `(j, i)` (`0` and `−0` count as equal); every diagonal entry is a
/// normal positive `f64`; the matrix is positive semi-definite within
/// [`SEMIDEFINITE_TOLERANCE`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CovarianceMatrix<'a> {
    values: &'a [f64],
    assets: usize,
}

impl<'a> CovarianceMatrix<'a> {
    /// Validates `values` as a covariance matrix of `assets` assets,
    /// row-major.
    ///
    /// # Errors
    ///
    /// - [`Error::CountTooSmall`] for [`Input::Assets`] if `assets` is zero;
    /// - [`Error::LengthMismatch`] if `values` does not hold `assets²`
    ///   entries;
    /// - [`Error::InvalidElement`] for [`Input::Covariance`] with the index
    ///   of the first entry, in row-major order, that is `NaN` or above
    ///   [`MAX_COVARIANCE`] in magnitude; otherwise of the first diagonal
    ///   entry that is not a normal positive `f64`;
    /// - [`Error::NotSymmetric`] with the first row and column, in
    ///   row-major order, whose entry differs from its mirror;
    /// - [`Error::NotPositiveSemidefinite`] if the matrix is not positive
    ///   semi-definite within [`SEMIDEFINITE_TOLERANCE`]: a Cholesky
    ///   factorization with complete pivoting (Higham 2002, §10.3, for
    ///   semi-definite matrices), on the correlation matrix, meets a block
    ///   it cannot factor.
    ///
    /// # Complexity
    ///
    /// `O(k³)` time; allocates `k² + k` values and `k` indices up front,
    /// and one column of at most `k` values per pivot.
    ///
    /// # Examples
    ///
    /// ```
    /// use moru_quant::stats::CovarianceMatrix;
    /// use moru_quant::Error;
    ///
    /// let matrix = CovarianceMatrix::new(&[0.04, 0.01, 0.01, 0.09], 2)?;
    /// assert_eq!(matrix.assets(), 2);
    ///
    /// let skewed = CovarianceMatrix::new(&[0.04, 0.01, 0.02, 0.09], 2);
    /// assert!(matches!(skewed, Err(Error::NotSymmetric { row: 0, column: 1, .. })));
    ///
    /// // A correlation of 1.5 between the two assets.
    /// let indefinite = CovarianceMatrix::new(&[0.04, 0.09, 0.09, 0.09], 2);
    /// assert!(matches!(indefinite, Err(Error::NotPositiveSemidefinite)));
    /// # Ok::<(), moru_quant::Error>(())
    /// ```
    pub fn new(values: &'a [f64], assets: usize) -> Result<Self, Error> {
        let k = error::at_least(Input::Assets, assets, MIN_ASSETS)?;
        let expected = k.saturating_mul(k);
        if values.len() != expected {
            return Err(Error::LengthMismatch {
                expected,
                actual: values.len(),
            });
        }
        error::elements_within(Input::Covariance, values, -MAX_COVARIANCE, MAX_COVARIANCE)?;
        for i in 0..k {
            let index = i * k + i;
            let variance = values.get(index).copied().unwrap_or(0.0);
            if !(variance.is_normal() && variance > 0.0) {
                return Err(Error::InvalidElement {
                    input: Input::Covariance,
                    index,
                    value: variance,
                    min: f64::MIN_POSITIVE,
                    max: MAX_COVARIANCE,
                });
            }
        }
        for i in 0..k {
            for j in i + 1..k {
                let upper = values.get(i * k + j).copied().unwrap_or(0.0);
                let lower = values.get(j * k + i).copied().unwrap_or(0.0);
                if !same(upper, lower) {
                    return Err(Error::NotSymmetric { row: i, column: j });
                }
            }
        }
        let matrix = Self { values, assets: k };
        if !matrix.semidefinite() {
            return Err(Error::NotPositiveSemidefinite);
        }
        Ok(matrix)
    }

    /// The number of assets, `k`.
    #[must_use]
    pub fn assets(&self) -> usize {
        self.assets
    }

    /// The entries, row-major, as passed to [`CovarianceMatrix::new`].
    #[must_use]
    pub fn values(&self) -> &'a [f64] {
        self.values
    }

    /// Entry `(i, j)`; `0` outside the matrix, which no caller in the crate
    /// asks for.
    pub(super) fn get(&self, i: usize, j: usize) -> f64 {
        self.values.get(i * self.assets + j).copied().unwrap_or(0.0)
    }

    /// The power of two that brings the largest variance into `[½, 1)`;
    /// multiplying by it is exact while the entries stay normal, and
    /// weights computed from the scaled matrix are those of the original.
    pub(super) fn unit_scale(&self) -> f64 {
        let largest = (0..self.assets)
            .map(|i| self.get(i, i))
            .fold(0.0_f64, f64::max);
        binary_scale(largest).0
    }

    /// Whether the matrix is positive semi-definite within
    /// [`SEMIDEFINITE_TOLERANCE`]: Cholesky with complete pivoting on the
    /// correlation matrix, each step taking the largest remaining diagonal
    /// entry as the pivot and subtracting its outer product from the rest,
    /// until the largest left is at most the tolerance; the block left must
    /// then be within the tolerance of zero (a semi-definite block with
    /// such a diagonal has entries no larger).
    fn semidefinite(&self) -> bool {
        let k = self.assets;
        let tolerance = count_as_f64(k) * SEMIDEFINITE_TOLERANCE;
        let volatility: Vec<f64> = (0..k).map(|i| self.get(i, i).sqrt()).collect();
        // Divided one volatility at a time, so no product underflows; a
        // correlation far above `1` can overflow to infinity, which the
        // factorization then refuses.
        let mut rest = vec![0.0; k * k];
        for i in 0..k {
            for j in 0..k {
                let correlation = if i == j {
                    1.0
                } else {
                    self.get(i, j) / get(&volatility, i) / get(&volatility, j)
                };
                if let Some(slot) = rest.get_mut(i * k + j) {
                    *slot = correlation;
                }
            }
        }
        let mut remaining: Vec<usize> = (0..k).collect();
        let entry = |rest: &[f64], i: usize, j: usize| rest.get(i * k + j).copied().unwrap_or(0.0);
        loop {
            // The largest diagonal entry left; ties to the first index.
            let Some((position, pivot)) = remaining
                .iter()
                .map(|&i| entry(&rest, i, i))
                .enumerate()
                .reduce(|best, next| if next.1 > best.1 { next } else { best })
            else {
                return true;
            };
            // A `NaN` (infinities subtracted) ends the factorization too,
            // and fails the test of the block left.
            if pivot.is_nan() || pivot <= tolerance {
                break;
            }
            let p = remaining.remove(position);
            let column: Vec<f64> = remaining.iter().map(|&i| entry(&rest, i, p)).collect();
            for (a, &i) in remaining.iter().enumerate() {
                for (b, &j) in remaining.iter().enumerate() {
                    let update = get(&column, a) * get(&column, b) / pivot;
                    if let Some(slot) = rest.get_mut(i * k + j) {
                        *slot -= update;
                    }
                }
            }
        }
        remaining.iter().all(|&i| {
            remaining
                .iter()
                .all(|&j| entry(&rest, i, j).abs() <= tolerance)
        })
    }
}

/// `a == b`: symmetry is checked exactly, as the covariance functions of
/// `crate::stats` write it.
#[expect(clippy::float_cmp, reason = "a covariance matrix is exactly symmetric")]
fn same(a: f64, b: f64) -> bool {
    a == b
}
