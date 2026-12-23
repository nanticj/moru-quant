//! `estimate` against a published example, exact identities, invariances
//! and the error paths.

#![expect(
    clippy::disallowed_methods,
    reason = "std exp and ln compute expected values independently of math::elementary"
)]

use std::error::Error as StdError;

use moru_quant::estimate::{self, Mean};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

/// J. C. Hull, *Options, Futures, and Other Derivatives*, 8th ed., Pearson,
/// 2012, §14.4, Example 14.4 (p. 305) and Table 14.1 *Computation of
/// volatility* (p. 306): 21 daily closes, printed standard deviation of the
/// 20 log returns `0.01216` (the `n − 1` estimator) and annualized
/// volatility `0.193` over 252 trading days (Unverified: not rechecked
/// against print, 2026-12-23).
const HULL_CLOSES: [f64; 21] = [
    20.00, 20.10, 19.90, 20.00, 20.50, 20.25, 20.90, 20.90, 20.90, 20.75, 20.75, 21.00, 21.10,
    20.90, 20.90, 21.25, 21.40, 21.40, 21.25, 21.75, 22.00,
];
const HULL_DAILY: f64 = 0.01216;
const HULL_DAILY_HALF_UNIT: f64 = 5e-6;
const HULL_ANNUAL: f64 = 0.193;
const HULL_ANNUAL_HALF_UNIT: f64 = 5e-4;
const TRADING_DAYS: f64 = 252.0;

#[test]
fn test_close_to_close_matches_published_example() -> TestResult {
    let daily = estimate::close_to_close(&HULL_CLOSES, Mean::Sample)?;
    assert!(
        (daily - HULL_DAILY).abs() <= HULL_DAILY_HALF_UNIT,
        "daily {daily}"
    );
    let annual = estimate::annualize(daily, TRADING_DAYS)?;
    assert!(
        (annual - HULL_ANNUAL).abs() <= HULL_ANNUAL_HALF_UNIT,
        "annual {annual}"
    );
    Ok(())
}

/// Relative tolerance of identities that hold exactly in real arithmetic.
const IDENTITY_TOLERANCE: f64 = 1e-13;

/// A constant series has log returns `ln(x/x) = 0` exactly, so its estimate
/// is exactly zero; the tolerance only guards against a future change of
/// the return formula.
const CONSTANT_TOLERANCE: f64 = f64::EPSILON;

/// Relative tolerance of scale invariance: rounding the price ratios leaves
/// a few `f64::EPSILON` per return (about 3e-15 on Hull's series), while
/// `ln Sᵢ − ln Sᵢ₋₁` at large prices cancels to about 3e-14.
const SCALE_TOLERANCE: f64 = 1e-14;

/// Every return of the steady series rounds to the same value, so its
/// deviation is exactly zero; the one-pass formula would leave about
/// 1e−12, so this separates the two.
const STEADY_TOLERANCE: f64 = 1e-14;

#[test]
fn test_close_to_close_zero_mean_identity() -> TestResult {
    // Σu² = Σ(u − ū)² + n·ū², with ū = ln(S_n / S_0) / n telescoping.
    let n = f64::from(u32::try_from(HULL_CLOSES.len() - 1)?);
    let sample = estimate::close_to_close(&HULL_CLOSES, Mean::Sample)?;
    let zero = estimate::close_to_close(&HULL_CLOSES, Mean::Zero)?;
    let mean = (HULL_CLOSES[HULL_CLOSES.len() - 1] / HULL_CLOSES[0]).ln() / n;
    let expected = (n - 1.0) * sample * sample + n * mean * mean;
    let actual = n * zero * zero;
    assert!(
        (actual - expected).abs() <= IDENTITY_TOLERANCE * expected,
        "n·σ₀² = {actual}, (n − 1)·σ² + n·ū² = {expected}"
    );
    Ok(())
}

#[test]
fn test_close_to_close_constant_series_is_zero() -> TestResult {
    let closes = [42.5; 10];
    for mean in [Mean::Sample, Mean::Zero] {
        let sigma = estimate::close_to_close(&closes, mean)?;
        assert!(sigma.abs() <= CONSTANT_TOLERANCE, "{mean:?}: {sigma}");
    }
    Ok(())
}

#[test]
fn test_close_to_close_is_scale_invariant() -> TestResult {
    for mean in [Mean::Sample, Mean::Zero] {
        let base = estimate::close_to_close(&HULL_CLOSES, mean)?;
        for scale in [1e-3, 7.0, 1e6, 1e50, 1e100] {
            let scaled = HULL_CLOSES.map(|close| close * scale);
            let sigma = estimate::close_to_close(&scaled, mean)?;
            assert!(
                (sigma - base).abs() <= SCALE_TOLERANCE * base,
                "{mean:?} ×{scale}: {sigma} vs {base}"
            );
        }
    }
    Ok(())
}

#[test]
fn test_close_to_close_reversal_flips_only_the_sign_of_returns() -> TestResult {
    let mut reversed = HULL_CLOSES;
    reversed.reverse();
    for mean in [Mean::Sample, Mean::Zero] {
        let forward = estimate::close_to_close(&HULL_CLOSES, mean)?;
        let backward = estimate::close_to_close(&reversed, mean)?;
        assert!(
            (forward - backward).abs() <= IDENTITY_TOLERANCE * forward,
            "{mean:?}: {forward} vs {backward}"
        );
    }
    Ok(())
}

#[test]
fn test_close_to_close_long_steady_series_keeps_precision() -> TestResult {
    // 10⁵ returns of ln(1.0001) ≈ 1e−4, each ratio rounding to the same
    // value, so the deviation is exactly zero; the one-pass formula
    // Σu²/n − ū² would cancel 1e−8-sized terms and leave about 1e−12.
    let mut closes = Vec::with_capacity(100_001);
    let mut price = 100.0_f64;
    for _ in 0..=100_000 {
        closes.push(price);
        price *= 1.0001;
    }
    let sigma = estimate::close_to_close(&closes, Mean::Sample)?;
    assert!(sigma <= STEADY_TOLERANCE, "σ = {sigma:e}");
    Ok(())
}

#[test]
fn test_close_to_close_rejects_short_series() {
    let cases = [
        (Mean::Sample, 0, 3),
        (Mean::Sample, 2, 3),
        (Mean::Zero, 0, 2),
        (Mean::Zero, 1, 2),
    ];
    for (mean, length, needed) in cases {
        let result = estimate::close_to_close(&HULL_CLOSES[..length], mean);
        assert!(
            matches!(
                result,
                Err(Error::TooFewObservations { required, actual, .. })
                    if required == needed && actual == length
            ),
            "{mean:?} with {length}: {result:?}"
        );
    }
}

#[test]
fn test_close_to_close_rejects_invalid_prices_with_their_index() -> TestResult {
    for bad in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
        for index in [0, 7, HULL_CLOSES.len() - 1] {
            let mut closes = HULL_CLOSES;
            closes[index] = bad;
            // A second bad price later must not be reported first.
            if index + 1 < closes.len() {
                closes[index + 1] = -2.0;
            }
            let result = estimate::close_to_close(&closes, Mean::Sample);
            assert!(
                matches!(
                    result,
                    Err(Error::InvalidPrice { index: i, value, .. })
                        if i == index && value.to_bits() == bad.to_bits()
                ),
                "{bad} at {index}: {result:?}"
            );
        }
    }
    let mut closes = HULL_CLOSES;
    closes[7] = -1.0;
    let message = match estimate::close_to_close(&closes, Mean::Sample) {
        Err(error) => error.to_string(),
        Ok(volatility) => format!("no error, got {volatility}"),
    };
    assert!(
        message.contains("index 7") && message.contains("-1"),
        "{message}"
    );
    Ok(())
}

#[test]
fn test_annualize_rejects_invalid_inputs() {
    let cases = [
        (f64::NAN, TRADING_DAYS, Input::Volatility, "not finite"),
        (-0.01, TRADING_DAYS, Input::Volatility, "negative"),
        (0.01, f64::INFINITY, Input::PeriodsPerYear, "not finite"),
        (0.01, 0.0, Input::PeriodsPerYear, "not positive"),
        (0.01, -252.0, Input::PeriodsPerYear, "not positive"),
    ];
    for (sigma, periods, input, kind) in cases {
        let result = estimate::annualize(sigma, periods);
        let matched = match (kind, result) {
            ("not finite", Err(Error::NotFinite { input: i, .. })) => i == input,
            ("negative", Err(Error::Negative { input: i, .. })) => i == input,
            ("not positive", Err(Error::NotPositive { input: i, .. })) => i == input,
            _ => false,
        };
        assert!(matched, "σ={sigma} periods={periods}: {result:?}");
    }
    let result = estimate::annualize(1e300, 1e300);
    assert!(matches!(result, Err(Error::Overflow { .. })), "{result:?}");
    // 5e-324·√2 rounds to 5e-324, a 29 % error.
    let result = estimate::annualize(5e-324, 2.0);
    assert!(matches!(result, Err(Error::Underflow { .. })), "{result:?}");
    // 1e-200·√1e-250 = 1e-325 rounds to zero, a 100 % error.
    let result = estimate::annualize(1e-200, 1e-250);
    assert!(matches!(result, Err(Error::Underflow { .. })), "{result:?}");
}

#[test]
fn test_annualize_keeps_zero_and_the_smallest_normal_value() {
    // Zero is exact, not an underflow, and `−0.0` gives `+0.0`, not a
    // volatility with a negative sign.
    for zero in [0.0, -0.0] {
        let result = estimate::annualize(zero, TRADING_DAYS);
        assert!(
            result.is_ok_and(|annual| annual.to_bits() == 0),
            "{zero:?}: {result:?}"
        );
    }
    let result = estimate::annualize(f64::MIN_POSITIVE, 1.0);
    assert!(
        result.is_ok_and(|annual| annual.to_bits() == f64::MIN_POSITIVE.to_bits()),
        "{result:?}"
    );
}

#[test]
fn test_close_to_close_accepts_the_shortest_series() -> TestResult {
    // One return u = ln 1.1: the zero-mean estimate is |u|.
    let zero = estimate::close_to_close(&[100.0, 110.0], Mean::Zero)?;
    let u = 1.1_f64.ln();
    assert!((zero - u).abs() <= IDENTITY_TOLERANCE * u, "{zero}");
    // Returns u and −u: mean 0, sample variance 2u² / 1, so σ = √2·u.
    let sample = estimate::close_to_close(&[100.0, 110.0, 100.0], Mean::Sample)?;
    let expected = std::f64::consts::SQRT_2 * u;
    assert!(
        (sample - expected).abs() <= IDENTITY_TOLERANCE * expected,
        "{sample} vs {expected}"
    );
    Ok(())
}

/// A price ratio outside the normal `f64` range, of prices that are each
/// finite and positive, gives a finite log return and estimate, not an
/// infinite one or `NaN`.
#[test]
fn test_close_to_close_extreme_price_ratios_give_finite_estimates() -> TestResult {
    // Closed forms: ln(1e300 / 1e-300) = 600·ln 10, and ln(5e-324) =
    // ln(2^−1074) = −1074·ln 2 (5e-324 is the smallest subnormal f64).
    let decades = 600.0 * std::f64::consts::LN_10;
    let subnormal = 1074.0 * std::f64::consts::LN_2;
    let cases = [
        // u = (600·ln 10, 0): both estimators give 600·ln 10 / √2.
        ([1e-300, 1e300, 1e300], Mean::Zero, decades / 2f64.sqrt()),
        ([1e-300, 1e300, 1e300], Mean::Sample, decades / 2f64.sqrt()),
        // u = (−1074·ln 2, 1074·ln 2): zero mean gives 1074·ln 2, the sample
        // estimator √2·1074·ln 2.
        ([1.0, 5e-324, 1.0], Mean::Zero, subnormal),
        ([1.0, 5e-324, 1.0], Mean::Sample, 2f64.sqrt() * subnormal),
    ];
    for (closes, mean, expected) in cases {
        let sigma = estimate::close_to_close(&closes, mean)?;
        assert!(
            (sigma / expected - 1.0).abs() < IDENTITY_TOLERANCE,
            "{closes:?} {mean:?}: {sigma} vs {expected}"
        );
    }
    Ok(())
}
