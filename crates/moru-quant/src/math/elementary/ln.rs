//! `ln` and `ln_1p` (method: `math::elementary`, *Method*).
//!
//! Error budget, in units of `u = 2⁻⁵³` relative to the result, before the
//! last rounding (≤ ½ ulp; a budget `b` gives an error below `½ + b` ulp):
//!
//! - Near 1 (`|f| < 1/16`, `f` exact): `s = f/(2 + f)` carries two roundings,
//!   and `f − R` and its product with `s` one each, on a correction
//!   `s·(f − R)` of at most `|f|/30`, against a result of at least `0.96|f|`;
//!   the series of `R` stops before `2s¹²/13`, whose effect on the result,
//!   `2s¹³/13`, is below `2⁻⁶²·|f|`. Budget below `0.15`.
//! - The table (`|ln x| ≥ ln 1.0625 > 0.0606` there): `m·LN2_LEAD +
//!   LN_LEAD[j]` is exact; `u = f/F` (`|u| ≤ 2⁻⁸/F`), the series on it and
//!   the sums of the trails carry about `3.5u·|u|`, up to `0.200u` of the
//!   result (`x` near `1 + 8/128 + 1/256`, where `|u|` is largest against
//!   `ln x`), and the series stops before `u⁷/7`, up to `0.182u` there.
//!   Budget below `0.39`.
//! - `ln_1p` away from zero: `1 + x` is rounded, and `x − ((1 + x) − 1)`, its
//!   rounding error exactly, enters the table's small part divided by
//!   `1 + x`, to first order (the second order is below `u²`); the division
//!   rounds by about `u²` and its sum with the series by `u·|u|`, up to
//!   `0.057u` of the result. Budget below `0.44`.

use super::exp::horner;
use super::tables::{ATANH_SERIES, LN_LEAD, LN_SERIES, LN_TRAIL, LN2_LEAD, LN2_TRAIL};

/// Below this in magnitude, `ln` and `ln_1p` use the series near 1 on the
/// exact `f = x − 1` (or `f = x`), where the table's sum would cancel.
const NEAR_ONE: f64 = 0.0625;

/// Below this, `ln_1p(x)` rounds to `x`: `x²/2` is below half an ulp of it.
const LN_1P_TINY: f64 = f64::from_bits(0x3c90_0000_0000_0000); // 2⁻⁵⁴

/// Mantissa bits below the table index: 52 less `log₂ 128`, for 128 table
/// steps per factor of 2 (`LN_LEAD` holds one more entry, for `F = 2`).
const INDEX_SHIFT: u32 = 45;

/// Half a table step in mantissa bits, `2⁴⁴`, to round the index.
const INDEX_HALF: u64 = 0x0000_1000_0000_0000;

/// `2⁵⁴`, to lift a subnormal `x` into the normal range exactly.
const SUBNORMAL_LIFT: f64 = f64::from_bits(0x4350_0000_0000_0000);

/// The exponent `SUBNORMAL_LIFT` adds.
const SUBNORMAL_EXPONENT: i32 = 54;

/// Bits of the exponent field of an `f64`.
const EXPONENT_BITS: u64 = 0x7ff0_0000_0000_0000;

/// Bits of the mantissa field of an `f64`.
const MANTISSA_BITS: u64 = 0x000f_ffff_ffff_ffff;

/// The exponent field of `1.0`.
const ONE_EXPONENT: u64 = 0x3ff0_0000_0000_0000;

/// Bias of the exponent field.
const EXPONENT_BIAS: i32 = 1023;

/// The natural logarithm `ln x`.
///
/// `ln(0) = −∞`, `ln(+∞) = +∞`; a negative `x` gives [`f64::NAN`]. Error
/// below 1 ulp; special values as `math::elementary` states.
///
/// # Examples
///
/// ```
/// use moru_quant::math::elementary;
///
/// // Within 1 ulp (2⁻⁵³ at ln 2) of ln 2.
/// let ln2 = elementary::ln(2.0);
/// assert!((ln2 - std::f64::consts::LN_2).abs() <= 1.2e-16);
/// ```
#[must_use]
pub fn ln(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x.to_bits() << 1 == 0 {
        return f64::NEG_INFINITY;
    }
    if x < 0.0 {
        return f64::NAN;
    }
    if x.is_infinite() {
        return x;
    }
    let f = x - 1.0;
    if f.abs() < NEAR_ONE {
        return near_one(f);
    }
    from_table(x, 0.0)
}

/// `ln(1 + x)`, accurate for `x` near zero where `ln(1 + x)` would round
/// `1 + x`.
///
/// `ln_1p(−1) = −∞`, `ln_1p(+∞) = +∞`; `x < −1` gives [`f64::NAN`]. Error
/// below 1 ulp; special values as `math::elementary` states.
///
/// # Examples
///
/// ```
/// use moru_quant::math::elementary;
///
/// // ln(1 + 1e-10) = 1e-10 − 5e-21 + …, which ln(1.0 + x) would lose.
/// let y = elementary::ln_1p(1e-10);
/// assert!((y - 9.999_999_999_5e-11).abs() < 1e-25);
/// ```
#[must_use]
pub fn ln_1p(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x < -1.0 {
        return f64::NAN;
    }
    if x <= -1.0 {
        return f64::NEG_INFINITY;
    }
    if x.is_infinite() {
        return x;
    }
    let size = x.abs();
    if size < LN_1P_TINY {
        return x;
    }
    if size < NEAR_ONE {
        return near_one(x);
    }
    let y = 1.0 + x;
    // The rounding error of `1 + x`, exactly while `x < 2⁵³`; above, it is
    // below `2⁻⁵²` of `y` against a logarithm above 36.
    let error = x - (y - 1.0);
    from_table(y, error / y)
}

/// `ln(1 + f)` for `|f| < NEAR_ONE`, `f` exact: `f − s·(f − R)`.
fn near_one(f: f64) -> f64 {
    let s = f / (2.0 + f);
    let s2 = s * s;
    let r = s2 * horner(&ATANH_SERIES, s2);
    f - s * (f - r)
}

/// `ln y + correction` for a positive finite `y` away from 1, with
/// `correction` small against `ln y`.
fn from_table(y: f64, correction: f64) -> f64 {
    let (y, lift) = if y.to_bits() & EXPONENT_BITS == 0 {
        (y * SUBNORMAL_LIFT, SUBNORMAL_EXPONENT)
    } else {
        (y, 0)
    };
    let bits = y.to_bits();
    let m = exponent(bits) - EXPONENT_BIAS - lift;
    let mantissa = bits & MANTISSA_BITS;
    let z = f64::from_bits(mantissa | ONE_EXPONENT);
    // j = round(128·(z − 1)), ties up, from the top bits of the mantissa;
    // F = 1 + j/128 from its bits (j = 128 carries into the exponent: 2).
    let j = (mantissa + INDEX_HALF) >> INDEX_SHIFT;
    let big_f = f64::from_bits(ONE_EXPONENT + (j << INDEX_SHIFT));
    // `z` and `F` are both in `[1, 2]` and within `1/256`: exact.
    let f = z - big_f;
    let u = f / big_f;
    let series = u + u * u * horner(&LN_SERIES, u);
    let index = table_index(j);
    let m = f64::from(m);
    let high = m * LN2_LEAD + LN_LEAD[index];
    let low = (m * LN2_TRAIL + LN_TRAIL[index]) + (series + correction);
    high + low
}

/// The biased exponent field of `bits` (11 bits, so an `i32` holds it).
fn exponent(bits: u64) -> i32 {
    ((bits & EXPONENT_BITS) >> 52) as i32
}

/// The table index of `j`, an integer in `0..=128`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "j = round(128·(z − 1)) for z in [1, 2): an integer in 0..=128"
)]
fn table_index(j: u64) -> usize {
    j as usize
}
