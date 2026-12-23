//! Exponential and logarithm that give the same bits on every supported
//! target.
//!
//! `std`'s `f64::exp` and `f64::ln` may differ by platform and Rust version
//! (`docs/design/architecture.md#determinism`). These functions use only
//! IEEE 754 basic operations (`+`, `−`, `×`, `÷`) and bit manipulation,
//! which are exact or correctly rounded on every conforming
//! target, so the same input gives the same bits on every supported target,
//! in the default floating-point environment.
//!
//! # Accuracy
//!
//! Each function's error is below 1 ulp (unit in the last place) for every
//! finite input (Inferred: the error budget of each path, in the comments of
//! `exp.rs` and `ln.rs`, keeps it below 0.95 ulp). The tests check it against
//! correctly rounded references computed in arbitrary precision
//! (`tests/vectors/elementary.py`) over a grid that includes the edges of
//! each domain and of each code path, with a tolerance of 1 ulp.
//!
//! # Special values
//!
//! Infinities follow IEEE 754 (`exp(−∞) = 0`, `ln(0) = −∞`, …). An input
//! outside the domain (`ln` of a negative number, `ln_1p` below −1) gives
//! [`f64::NAN`], and a NaN input is returned as given, so even a NaN result
//! has the same bits on every target.
//!
//! # Method
//!
//! Table-driven, after P. T. P. Tang, "Table-driven implementation of the
//! exponential function in IEEE floating-point arithmetic", ACM TOMS 15(2),
//! 1989, and "… of the logarithm function …", ACM TOMS 16(4), 1990
//! (Unverified: the method as recalled, not rechecked against the papers,
//! 2026-12-23). The tables and constants (`tables.rs`) are computed by
//! `scripts/elementary-tables.py` from their definitions, and the
//! polynomials are truncated Taylor series, so every number here is derived
//! in this repository:
//!
//! - `exp`: `x = (32m + j)·ln 2/32 + r` with `|r| ≤ ln 2/64`, so
//!   `eˣ = 2^m · 2^(j/32) · eʳ`, with `2^(j/32)` from a table as a lead and a
//!   trail and `eʳ − 1` from its Taylor series to `r⁶`.
//! - `ln`: `x = 2^m · (F + f)` with `F = 1 + j/128` nearest the mantissa, so
//!   `ln x = m·ln 2 + ln F + ln(1 + f/F)`, with `ln F` and `ln 2` from a table
//!   as a lead and a trail whose leads sum exactly; near 1, where that sum
//!   would cancel, `ln(1 + f) = f − s·(f − R)` with `s = f/(2 + f)` and
//!   `R = 2s²/3 + 2s⁴/5 + …` (from `ln(1 + f) = 2·atanh s`).
//! - `exp_m1` and `ln_1p` share those reductions, and near zero use their
//!   own series on the exact argument.

mod exp;
mod ln;
mod tables;

pub use exp::{exp, exp_m1};
pub use ln::{ln, ln_1p};

/// `2^k` for `−1022 ≤ k ≤ 1023`, built from its exponent field.
#[expect(
    clippy::cast_sign_loss,
    reason = "callers pass −1022 ≤ k ≤ 1023, so k + 1023 is in 1..=2046"
)]
fn power_of_two(k: i32) -> f64 {
    f64::from_bits(((k + 1023) as u64) << 52)
}

/// `a + b` rounded, and its rounding error exactly (Knuth's two-sum), for
/// finite `a` and `b` whose sum does not overflow.
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let sum = a + b;
    let b_part = sum - a;
    let a_part = sum - b_part;
    (sum, (a - a_part) + (b - b_part))
}
