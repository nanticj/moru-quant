//! Range-based volatility estimators: the reference script, bars simulated
//! from a geometric Brownian motion with a known volatility, edge cases and
//! errors.

mod common;

use std::error::Error as StdError;

use common::vectors;
use moru_quant::Error;
use moru_quant::estimate::{self, Bar};
use moru_quant::math::random::Philox;
use moru_quant::math::{elementary, normal};

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/range_volatility.txt");

/// An estimator under test, by the name the vector file uses.
type Estimator = fn(&[Bar]) -> Result<f64, Error>;

const ESTIMATORS: [(&str, Estimator); 4] = [
    ("parkinson", estimate::parkinson),
    ("garman_klass", estimate::garman_klass),
    ("rogers_satchell", estimate::rogers_satchell),
    ("yang_zhang", estimate::yang_zhang),
];

fn estimator(name: &str) -> Result<Estimator, Box<dyn StdError>> {
    ESTIMATORS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, f)| *f)
        .ok_or_else(|| format!("unknown estimator {name}").into())
}

/// Bars written as `open,high,low,close` joined by `;`.
fn parse_bars(text: &str) -> Result<Vec<Bar>, Box<dyn StdError>> {
    let mut bars = Vec::new();
    for bar in text.split(';') {
        let p: Vec<f64> = bar.split(',').map(str::parse).collect::<Result<_, _>>()?;
        let [open, high, low, close] = p[..] else {
            return Err(format!("{bar}: four prices expected").into());
        };
        bars.push(Bar {
            open,
            high,
            low,
            close,
        });
    }
    Ok(bars)
}

#[test]
fn test_range_estimators_match_reference_script() -> TestResult {
    let tolerance = vectors::tolerance(VECTORS, "relative", "volatility")?;
    let mut checked = 0;
    for line in VECTORS.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split(' ').collect();
        let [name, bars, expected] = f[..] else {
            return Err(format!("{line}: three columns expected").into());
        };
        let expected: f64 = expected.parse()?;
        let actual = estimator(name)?(&parse_bars(bars)?)?;
        let error = (actual / expected - 1.0).abs();
        assert!(
            error <= tolerance,
            "{line}: {actual}, relative error {error:e}"
        );
        checked += 1;
    }
    assert_eq!(checked, 16);
    Ok(())
}

/// Bars per simulated series, and Brownian-bridge steps per bar.
const BARS: usize = 8000;
const STEPS: u32 = 32;

/// Relative tolerance on a simulated volatility. Each estimator's variance
/// estimate has a relative standard deviation at most that of the
/// close-to-close estimator, `√(2/n)`, about `0.016` over `BARS` bars, so
/// about `0.008` on the volatility; `0.035` is over four standard
/// deviations, with room for the bias of drawing each step's high and low
/// independently of each other (both extremes of a bar rarely fall in one
/// step of `STEPS`).
const SIMULATED_TOLERANCE: f64 = 0.035;

/// A standard normal draw.
fn gaussian(rng: &mut Philox) -> Result<f64, Error> {
    // `uniform` lies in [0, 1); 0 would map to −∞.
    normal::inverse_cdf(rng.uniform().max(f64::MIN_POSITIVE))
}

/// Bars of a geometric Brownian motion in log price: per bar, an
/// overnight jump `N(0, gap²)` from the previous close to the open, then
/// `STEPS` steps of drift `drift / STEPS` and variance `volatility² /
/// STEPS`. Each step's high and low are drawn from the exact law of the
/// maximum and the minimum of a Brownian bridge between its ends.
fn simulate(seed: u64, volatility: f64, drift: f64, gap: f64) -> Result<Vec<Bar>, Error> {
    let mut rng = Philox::new(seed, 0);
    let step_variance = volatility * volatility / f64::from(STEPS);
    let step_drift = drift / f64::from(STEPS);
    let mut log_price = elementary::ln(100.0);
    let mut bars = Vec::with_capacity(BARS);
    for _ in 0..BARS {
        log_price += gap * gaussian(&mut rng)?;
        let open = log_price;
        let (mut high, mut low) = (open, open);
        for _ in 0..STEPS {
            let start = log_price;
            log_price += step_drift + step_variance.sqrt() * gaussian(&mut rng)?;
            let span = log_price - start;
            let reach =
                |u: f64| (span * span - 2.0 * step_variance * elementary::ln(1.0 - u)).sqrt();
            high = high.max(0.5 * (start + log_price + reach(rng.uniform())));
            low = low.min(0.5 * (start + log_price - reach(rng.uniform())));
        }
        bars.push(Bar {
            open: elementary::exp(open),
            high: elementary::exp(high),
            low: elementary::exp(low),
            close: elementary::exp(log_price),
        });
    }
    Ok(bars)
}

fn assert_near(name: &str, actual: f64, expected: f64) {
    let error = (actual / expected - 1.0).abs();
    assert!(
        error <= SIMULATED_TOLERANCE,
        "{name}: {actual} against {expected}, relative error {error}"
    );
}

#[test]
fn test_range_estimators_recover_the_volatility_of_driftless_bars() -> TestResult {
    // No drift and no overnight jump: every estimator is unbiased for the
    // volatility within a bar.
    let volatility = 0.015;
    let bars = simulate(0x7261_6e67_6531, volatility, 0.0, 0.0)?;
    for (name, estimator) in ESTIMATORS {
        assert_near(name, estimator(&bars)?, volatility);
    }
    Ok(())
}

#[test]
fn test_drift_independent_estimators_ignore_drift_and_count_jumps() -> TestResult {
    // A drift of one volatility per bar, and overnight jumps: Rogers–
    // Satchell still recovers the volatility within a bar, and Yang–Zhang
    // the volatility from one close to the next, jumps included.
    let (volatility, gap) = (0.012, 0.008);
    let bars = simulate(0x7261_6e67_6532, volatility, volatility, gap)?;
    assert_near(
        "rogers_satchell",
        estimate::rogers_satchell(&bars)?,
        volatility,
    );
    let close_to_close = (volatility * volatility + gap * gap).sqrt();
    assert_near("yang_zhang", estimate::yang_zhang(&bars)?, close_to_close);
    Ok(())
}

#[test]
fn test_range_estimators_of_flat_bars_are_zero() -> TestResult {
    let flat = Bar {
        open: 42.5,
        high: 42.5,
        low: 42.5,
        close: 42.5,
    };
    for (name, estimator) in ESTIMATORS {
        assert_eq!(
            estimator(&[flat; 5])?.to_bits(),
            0.0_f64.to_bits(),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn test_garman_klass_stays_real_when_the_body_spans_the_range() -> TestResult {
    // The open at the low and the close at the high: the term
    // `½·r² − (2 ln 2 − 1)·r²` is its smallest, `0.114·r²`, still
    // positive.
    let bar = Bar {
        open: 100.0,
        high: 103.0,
        low: 100.0,
        close: 103.0,
    };
    let range = elementary::ln(1.03);
    let expected = (0.5 - (2.0 * elementary::ln(2.0) - 1.0)).sqrt() * range;
    let actual = estimate::garman_klass(&[bar])?;
    assert!(
        (actual / expected - 1.0).abs() <= 1e-14,
        "{actual} {expected}"
    );
    Ok(())
}

#[test]
fn test_garman_klass_is_finite_for_bars_a_few_ulps_wide() -> TestResult {
    // Open and high a few ulps above low and close, just above 1, where
    // `ln(C/O)` can round past `ln(H/L)` and an unguarded sum goes
    // negative, giving `NaN`.
    let low = 1.316_101_074_218_75;
    let high = 1.316_101_074_218_750_7;
    let bar = Bar {
        open: high,
        high,
        low,
        close: low,
    };
    for (name, estimator) in ESTIMATORS {
        let estimate = estimator(&[bar; 4])?;
        assert!(
            estimate.is_finite() && estimate >= 0.0,
            "{name}: {estimate}"
        );
    }
    Ok(())
}

#[test]
fn test_range_estimators_reject_bad_bars() {
    let good = Bar {
        open: 10.0,
        high: 11.0,
        low: 9.0,
        close: 10.5,
    };
    for (name, estimator) in ESTIMATORS {
        let mut bars = [good; 4];
        bars[2] = Bar { low: -1.0, ..good };
        assert!(
            matches!(estimator(&bars), Err(Error::InvalidPrice { index: 2, value, .. }) if value < 0.0),
            "{name}"
        );
        for bad in [
            Bar { low: 10.2, ..good },
            Bar { low: 10.6, ..good },
            Bar { high: 10.4, ..good },
            Bar { high: 9.9, ..good },
        ] {
            bars = [good; 4];
            bars[3] = bad;
            assert!(
                matches!(
                    estimator(&bars),
                    Err(Error::InconsistentBar { index: 3, open, high, low, close, .. })
                        if open.to_bits() == bad.open.to_bits()
                            && high.to_bits() == bad.high.to_bits()
                            && low.to_bits() == bad.low.to_bits()
                            && close.to_bits() == bad.close.to_bits()
                ),
                "{name} {bad:?}"
            );
        }
        // Every field of the first bar is checked, Yang–Zhang's included.
        bars = [good; 4];
        bars[0] = Bar {
            high: f64::NAN,
            ..good
        };
        assert!(
            matches!(estimator(&bars), Err(Error::InvalidPrice { index: 0, .. })),
            "{name}"
        );
    }
}

#[test]
fn test_range_estimators_check_the_length_first() {
    let bad = Bar {
        open: 0.0,
        high: 1.0,
        low: 2.0,
        close: 3.0,
    };
    for (name, estimator) in ESTIMATORS {
        let required = if name == "yang_zhang" { 3 } else { 1 };
        let short = vec![bad; required - 1];
        assert!(
            matches!(
                estimator(&short),
                Err(Error::TooFewObservations { required: r, actual, .. })
                    if r == required && actual == required - 1
            ),
            "{name}"
        );
    }
}
