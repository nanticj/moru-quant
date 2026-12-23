//! `exp` and `exp_m1` (method: `math::elementary`, *Method*).
//!
//! Error budget, in units of `u = 2⁻⁵³` relative to the result, before the
//! last rounding (≤ ½ ulp) — a budget `b` gives an error below `½ + b`
//! ulp, since one ulp is at least `u` times the result:
//!
//! - `exp`, against `eˣ` (`|r| ≤ ln 2/64 < 0.01084`, `|p| = |eʳ − 1| <
//!   0.011`): the series stops before `r⁷/7!`, below `0.032u` of `eʳ`;
//!   `r` and the sum `r + r²·…` round within half an ulp of a value below
//!   `2⁻⁶`, `0.0079u` each; the product `lead·p` and its sum with the
//!   trail, below `2⁻⁵` once `lead ≥ 1.43`, `0.011u` each; the product
//!   `trail·p`, left out, is below `0.0093u` (`|trail| < 0.85u·lead`).
//!   Budget below `0.08`, so the error is below `0.58` ulp.
//!   A subnormal result rounds once more, to its own ulp, at least twice
//!   the first one's: below `0.5 + 0.58/2 = 0.79` ulp.
//! - `exp_m1` near zero (`|x| < 1/4`), in units of `u` absolute: `x` is
//!   exact; `x²/2` rounds within `u·x²/2` (`≤ 0.032u`), the rest
//!   (`|x³/6 + …| ≤ 0.0028`) within `5u` of itself, and their sum within
//!   `0.034u`, about `0.079u` in all at `|x| = 1/4` and in proportion to
//!   `x²` below; the series stops before `x¹⁴/14! < 2⁻⁶⁰·|x|`. Against a
//!   result of at least `0.22` (`|eˣ − 1|` at `x = −1/4`), and `|x|` times
//!   as much below: budget below `0.36`, error below `0.86` ulp.
//! - `exp_m1` from `1/4` (`2^m·lead − 1` by two-sum, exact): the part
//!   `2^m·(trail + lead·p)` carries `exp`'s `0.08u·eˣ`, and its sum with
//!   the two-sum's error rounds once more (`≤ 0.012u·eˣ`), against a result
//!   of at least `0.22·eˣ` at `x = 1/4`: budget below `0.42`, error below
//!   `0.92` ulp. From `x > 40`, `exp(x)` itself: `1` is below `2⁻⁵⁷` of
//!   it.

use super::tables::{
    EXP_LEAD, EXP_M1_SERIES, EXP_OVERFLOW, EXP_SERIES, EXP_TRAIL, EXP_UNDERFLOW, INV_STEP,
    STEP_LEAD, STEP_TRAIL,
};
use super::{power_of_two, two_sum};

/// `log₂` of the number of table steps per factor of 2 (32, the length of
/// `EXP_LEAD`).
const STEP_BITS: u32 = 5;

/// The bits of a step count below `STEP_BITS`: its table index.
const STEP_MASK: i32 = 0x1f;

/// `1.5·2⁵²`: adding it to a value below `2⁵¹` in magnitude rounds that
/// value to an integer, to nearest even, held in the low bits of the sum;
/// subtracting it again gives that integer exactly. Two IEEE additions, in
/// place of `f64::round`, which took twice as long here on x86_64, whose
/// baseline has no rounding instruction (Verified: `just bench`,
/// `forward::price`, 6.1 ns with `round` against 4.2–4.4 ns without, in
/// separate runs, 2026-12-23).
const ROUNDING_SHIFT: f64 = f64::from_bits(0x4338_0000_0000_0000);

/// Largest scale `2^m` that `power_of_two` builds.
const MAX_SCALE: i32 = 1023;

/// Smallest scale `2^m` that `power_of_two` builds.
const MIN_SCALE: i32 = -1022;

/// Exponent that lifts a subnormal result into the normal range, so the
/// scaling to it rounds once, at the end.
const SUBNORMAL_LIFT: i32 = 64;

/// Below this, `exp_m1(x)` rounds to `x`: `x²/2` is below half an ulp of it.
const EXP_M1_TINY: f64 = f64::from_bits(0x3c90_0000_0000_0000); // 2⁻⁵⁴

/// Below this in magnitude, `exp_m1` sums its own series on `x`.
const EXP_M1_SERIES_LIMIT: f64 = 0.25;

/// At or below this, `exp_m1(x)` rounds to `−1`: `eˣ < 2⁻⁵⁴`.
const EXP_M1_FLOOR: f64 = -40.0;

/// Above this, `exp_m1(x)` is `exp(x)`: the `1` it subtracts is below
/// `2⁻⁵⁷` of it.
const EXP_M1_CEILING: f64 = 40.0;

/// `eˣ`.
///
/// Overflows to `+∞` above `709.78…` and underflows to `0` below
/// `−745.13…`. Error below 1 ulp; special values as `math::elementary`
/// states.
///
/// # Examples
///
/// ```
/// use moru_quant::math::elementary;
///
/// // Within 1 ulp (2⁻⁵¹ at e) of e.
/// let e = elementary::exp(1.0);
/// assert!((e - std::f64::consts::E).abs() <= 4.5e-16);
/// ```
#[must_use]
pub fn exp(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > EXP_OVERFLOW {
        return f64::INFINITY;
    }
    if x < EXP_UNDERFLOW {
        return 0.0;
    }
    let (m, lead, trail) = reduce(x);
    scale(lead + trail, m)
}

/// `eˣ − 1`, accurate for `x` near zero where `exp(x) − 1` cancels.
///
/// Overflows to `+∞` above `709.78…`; `−1` from `−40` down and at `−∞`.
/// Error below 1 ulp; special values as `math::elementary` states.
///
/// # Examples
///
/// ```
/// use moru_quant::math::elementary;
///
/// // e^(1e-10) − 1 = 1e-10 + 5e-21 + …, which exp(x) − 1 would lose.
/// let y = elementary::exp_m1(1e-10);
/// assert!((y - 1.000_000_000_05e-10).abs() < 1e-25);
/// ```
#[must_use]
pub fn exp_m1(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > EXP_M1_CEILING {
        return exp(x);
    }
    if x <= EXP_M1_FLOOR {
        return -1.0;
    }
    let size = x.abs();
    if size < EXP_M1_TINY {
        return x;
    }
    if size < EXP_M1_SERIES_LIMIT {
        let rest = x * x * x * horner(&EXP_M1_SERIES, x);
        return x + (x * x * 0.5 + rest);
    }
    let (m, lead, trail) = reduce(x);
    // |m| ≤ 58 for |x| ≤ 40, so the scale is normal and both products exact.
    let factor = power_of_two(m);
    let (high, error) = two_sum(factor * lead, -1.0);
    high + (error + factor * trail)
}

/// `(m, lead, trail)` with `eˣ ≈ 2^m · (lead + trail)`: `lead` is
/// `2^(j/32)` from the table and `trail` the rest, small against it.
fn reduce(x: f64) -> (i32, f64, f64) {
    let shifted = x * INV_STEP + ROUNDING_SHIFT;
    let n = shifted - ROUNDING_SHIFT;
    // `n·STEP_LEAD` is exact and within `STEP_LEAD` of `x`, so the
    // difference is exact too; `STEP_TRAIL` carries the rest of `ln 2/32`.
    let r = (x - n * STEP_LEAD) - n * STEP_TRAIL;
    let p = r + r * r * horner(&EXP_SERIES, r);
    let count = step_count(shifted);
    let j = table_index(count & STEP_MASK);
    let lead = EXP_LEAD[j];
    (count >> STEP_BITS, lead, EXP_TRAIL[j] + lead * p)
}

/// `y · 2^m` for `y` near `[1, 2)`, rounded once.
fn scale(y: f64, m: i32) -> f64 {
    if m > MAX_SCALE {
        y * power_of_two(m - 1) * 2.0
    } else if m < MIN_SCALE {
        y * power_of_two(m + SUBNORMAL_LIFT) * power_of_two(-SUBNORMAL_LIFT)
    } else {
        y * power_of_two(m)
    }
}

/// `c₀ + x·(c₁ + x·(c₂ + …))` for the coefficients `c`.
pub(super) fn horner(c: &[f64], x: f64) -> f64 {
    c.iter().rev().fold(0.0, |sum, &ck| ck + x * sum)
}

/// The integer `n` that `shifted = n + ROUNDING_SHIFT` holds in its low
/// bits.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the bits of n + 1.5·2⁵² are those of 1.5·2⁵² plus n, for \
              |n| < 34 500 (|x| below 746): their low 32 bits are n in \
              two's complement"
)]
fn step_count(shifted: f64) -> i32 {
    shifted.to_bits() as i32
}

/// A table index in `0..32`.
#[expect(
    clippy::cast_sign_loss,
    reason = "a value masked by STEP_MASK is in 0..32, never negative"
)]
fn table_index(j: i32) -> usize {
    j as usize
}
