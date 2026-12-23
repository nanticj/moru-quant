//! Numerical building blocks shared by the other modules.

pub mod elementary;
mod ln_ratio;
pub(crate) mod neumaier;
pub mod normal;
pub mod random;
#[cfg(feature = "pricing")]
pub(crate) mod tridiagonal;

pub(crate) use ln_ratio::ln_ratio;

/// `count` as an `f64`, for averages over a series.
#[expect(
    clippy::cast_precision_loss,
    reason = "exact up to 2^53 observations; above that the count rounds by a relative \
              2^-53 at most, below the error the sums over that many values carry"
)]
pub(crate) fn count_as_f64(count: usize) -> f64 {
    count as f64
}
