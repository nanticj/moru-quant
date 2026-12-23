//! `analytic::bsm::greeks` against published examples, central differences
//! of `bsm::price` and the error paths.

mod common;

use std::error::Error as StdError;

use common::bsm::{Values, inputs, parameters};
use moru_quant::Error;
use moru_quant::analytic::OptionType;
use moru_quant::analytic::bsm::{self, Greeks, Inputs};

type TestResult = Result<(), Box<dyn StdError>>;

/// Which Greek a published value is for.
#[derive(Debug, Clone, Copy)]
enum Which {
    Delta,
    Gamma,
    Vega,
    Theta,
    /// `rho + carry_rho`: the rate sensitivity when `b = r`.
    RhoWithCarry,
    CarryRho,
    Vanna,
    Vomma,
    Charm,
}

fn pick(greeks: &Greeks, which: Which) -> f64 {
    match which {
        Which::Delta => greeks.delta,
        Which::Gamma => greeks.gamma,
        Which::Vega => greeks.vega,
        Which::Theta => greeks.theta,
        Which::RhoWithCarry => greeks.rho + greeks.carry_rho,
        Which::CarryRho => greeks.carry_rho,
        Which::Vanna => greeks.vanna,
        Which::Vomma => greeks.vomma,
        Which::Charm => greeks.charm,
    }
}

/// A published value and the half-unit of its last printed digit.
struct Published {
    source: &'static str,
    inputs: Values,
    option_type: OptionType,
    which: Which,
    value: f64,
    half_unit: f64,
}

/// Hull's running example: S = 49, K = 50, r = 5 %, σ = 20 %, T = 20 weeks.
const HULL: Values = (49.0, 50.0, 0.05, 0.05, 0.20, 0.3846);

/// Haug's gamma example, which §2.3.3 reuses for vega: no dividend, b = r.
const HAUG_GAMMA_VEGA: Values = (55.0, 60.0, 0.10, 0.10, 0.30, 0.75);

/// Haug's values are from E. G. Haug, *The Complete Guide to Option Pricing
/// Formulas*, 2nd ed., McGraw-Hill, 2007, chapter 2, by section; inputs as
/// printed. Hull's are from J. C. Hull, *Options, Futures, and Other
/// Derivatives*, 8th ed., Pearson, 2012, ch. 18 *The Greek Letters*, the
/// running example of §18.1 (p. 377), by example number (Unverified: the
/// values of both books were not rechecked against print, 2026-12-23).
const PUBLISHED: [Published; 15] = [
    Published {
        // Futures option: b = 0.
        source: "Haug (2007) §2.1.1 delta (call)",
        inputs: (105.0, 100.0, 0.10, 0.0, 0.36, 0.5),
        option_type: OptionType::Call,
        which: Which::Delta,
        value: 0.5946,
        half_unit: 5e-5,
    },
    Published {
        source: "Haug (2007) §2.1.1 delta (put)",
        inputs: (105.0, 100.0, 0.10, 0.0, 0.36, 0.5),
        option_type: OptionType::Put,
        which: Which::Delta,
        value: -0.3566,
        half_unit: 5e-5,
    },
    Published {
        source: "Haug (2007) §2.1.5 DdeltaDvol (put)",
        inputs: (90.0, 80.0, 0.05, 0.05, 0.20, 0.25),
        option_type: OptionType::Put,
        which: Which::Vanna,
        value: -1.0008,
        half_unit: 5e-5,
    },
    Published {
        // Futures option: b = 0. Printed as charm, the change in delta as
        // time passes.
        source: "Haug (2007) §2.1.7 DdeltaDtime (put)",
        inputs: (105.0, 90.0, 0.14, 0.0, 0.24, 0.25),
        option_type: OptionType::Put,
        which: Which::Charm,
        value: 0.3700,
        half_unit: 5e-5,
    },
    Published {
        source: "Haug (2007) §2.2.1 gamma",
        inputs: HAUG_GAMMA_VEGA,
        option_type: OptionType::Call,
        which: Which::Gamma,
        value: 0.0278,
        half_unit: 5e-5,
    },
    Published {
        // The vega–gamma relationship example, on the gamma inputs.
        source: "Haug (2007) §2.3.3 vega",
        inputs: HAUG_GAMMA_VEGA,
        option_type: OptionType::Call,
        which: Which::Vega,
        value: 18.9358,
        half_unit: 5e-5,
    },
    Published {
        // Futures option: b = 0.
        source: "Haug (2007) §2.3.7 DvegaDvol (put)",
        inputs: (90.0, 130.0, 0.05, 0.0, 0.28, 0.75),
        option_type: OptionType::Put,
        which: Which::Vomma,
        value: 92.3444,
        half_unit: 5e-5,
    },
    Published {
        // Index option, q = 0.05: b = r − q. Θ = −∂V/∂T, as printed.
        source: "Haug (2007) §2.6.1 theta (put)",
        inputs: (430.0, 405.0, 0.07, 0.02, 0.20, 0.0833),
        option_type: OptionType::Put,
        which: Which::Theta,
        value: -31.1924,
        half_unit: 5e-5,
    },
    Published {
        // No dividend: b = r, so the rate sensitivity is rho + carry rho.
        source: "Haug (2007) §2.7.1 rho (call)",
        inputs: (72.0, 75.0, 0.09, 0.09, 0.19, 1.0),
        option_type: OptionType::Call,
        which: Which::RhoWithCarry,
        value: 38.7325,
        half_unit: 5e-5,
    },
    Published {
        // ∂p/∂b, printed negative.
        source: "Haug (2007) §2.7.3 carry rho (put)",
        inputs: (500.0, 490.0, 0.08, 0.03, 0.15, 0.25),
        option_type: OptionType::Put,
        which: Which::CarryRho,
        value: -42.2254,
        half_unit: 5e-5,
    },
    Published {
        source: "Hull (8th ed.) Example 18.1 delta",
        inputs: HULL,
        option_type: OptionType::Call,
        which: Which::Delta,
        value: 0.522,
        half_unit: 5e-4,
    },
    Published {
        source: "Hull (8th ed.) Example 18.4 gamma",
        inputs: HULL,
        option_type: OptionType::Call,
        which: Which::Gamma,
        value: 0.066,
        half_unit: 5e-4,
    },
    Published {
        source: "Hull (8th ed.) Example 18.6 vega",
        inputs: HULL,
        option_type: OptionType::Call,
        which: Which::Vega,
        value: 12.1,
        half_unit: 5e-2,
    },
    Published {
        source: "Hull (8th ed.) Example 18.2 theta",
        inputs: HULL,
        option_type: OptionType::Call,
        which: Which::Theta,
        value: -4.31,
        half_unit: 5e-3,
    },
    Published {
        source: "Hull (8th ed.) Example 18.7 rho",
        inputs: HULL,
        option_type: OptionType::Call,
        which: Which::RhoWithCarry,
        value: 8.91,
        half_unit: 5e-3,
    },
];

#[test]
fn test_greeks_match_published_examples() -> TestResult {
    for example in &PUBLISHED {
        let greeks = bsm::greeks(example.option_type, &inputs(example.inputs)?)?;
        let value = pick(&greeks, example.which);
        assert!(
            (value - example.value).abs() <= example.half_unit,
            "{}: got {value}, published {}",
            example.source,
            example.value
        );
    }
    Ok(())
}

/// Relative step of the central differences: the `O(h²)` truncation error,
/// up to `6.7e-7` relative on the grid below (gamma at `σ·√T` = 0.05),
/// dominates the rounding error `ε·V/h`.
const STEP: f64 = 1e-4;

/// Smallest input magnitude the step is relative to: below every bumped
/// input on the grid except a zero rate or carry.
const STEP_FLOOR: f64 = 0.01;

/// Agreement required between a closed-form Greek and its central
/// difference, relative to `max(|Greek|, FD_FLOOR)`; 1.5 times
/// the worst truncation error on the grid below. A wrong
/// term or sign errs by far more.
const FD_TOLERANCE: f64 = 1e-6;

/// Lower bound of the tolerance scale: for Greeks near zero the rounding of
/// a price-sized difference (`ε·V/h`) dominates, so they are compared in
/// absolute terms.
const FD_FLOOR: f64 = 1e-2;

/// Made-up inputs: in / at / out of the money, negative rate and carry,
/// short and long expiries, low and high volatility.
const FD_SPOTS: [f64; 3] = [80.0, 100.0, 125.0];
const FD_RATES: [f64; 2] = [-0.01, 0.05];
const FD_CARRIES: [f64; 3] = [-0.02, 0.0, 0.06];
const FD_VOLATILITIES: [f64; 2] = [0.1, 0.4];
const FD_TIMES: [f64; 2] = [0.25, 2.0];
const FD_STRIKE: f64 = 100.0;

/// Index into [`Values`] of the input a difference bumps.
const SPOT: usize = 0;
const RATE: usize = 2;
const CARRY: usize = 3;
const VOLATILITY: usize = 4;
const TIME: usize = 5;

fn bumped(values: Values, index: usize, delta: f64) -> Values {
    let mut v = [values.0, values.1, values.2, values.3, values.4, values.5];
    v[index] += delta;
    (v[0], v[1], v[2], v[3], v[4], v[5])
}

fn field(values: Values, index: usize) -> f64 {
    [values.0, values.1, values.2, values.3, values.4, values.5][index]
}

/// Central difference of `f` in input `index`, with a step relative to
/// that input, floored at `STEP · STEP_FLOOR` for a zero rate or carry.
fn central(
    values: Values,
    index: usize,
    f: &dyn Fn(Values) -> Result<f64, Error>,
) -> Result<f64, Error> {
    let h = STEP * field(values, index).abs().max(STEP_FLOOR);
    Ok((f(bumped(values, index, h))? - f(bumped(values, index, -h))?) / (2.0 * h))
}

fn assert_close(name: &str, values: Values, option_type: OptionType, exact: f64, difference: f64) {
    let scale = exact.abs().max(FD_FLOOR);
    assert!(
        (exact - difference).abs() <= FD_TOLERANCE * scale,
        "{name} {option_type:?} at {values:?}: closed form {exact}, difference {difference}"
    );
}

#[test]
fn test_greeks_agree_with_central_differences() -> TestResult {
    for option_type in [OptionType::Call, OptionType::Put] {
        let price = |v: Values| -> Result<f64, Error> { Ok(bsm::price(option_type, &inputs(v)?)) };
        // Second-order Greeks are differenced from the closed-form first-order
        // ones, which the price differences validate; nesting two differences
        // of the price would lose most digits to rounding.
        let delta =
            |v: Values| -> Result<f64, Error> { Ok(bsm::greeks(option_type, &inputs(v)?)?.delta) };
        let vega =
            |v: Values| -> Result<f64, Error> { Ok(bsm::greeks(option_type, &inputs(v)?)?.vega) };
        for spot in FD_SPOTS {
            for rate in FD_RATES {
                for carry in FD_CARRIES {
                    for volatility in FD_VOLATILITIES {
                        for time in FD_TIMES {
                            let v = (spot, FD_STRIKE, rate, carry, volatility, time);
                            let g = bsm::greeks(option_type, &inputs(v)?)?;
                            let cases = [
                                ("delta", g.delta, central(v, SPOT, &price)?),
                                ("gamma", g.gamma, central(v, SPOT, &delta)?),
                                ("vega", g.vega, central(v, VOLATILITY, &price)?),
                                ("theta", g.theta, -central(v, TIME, &price)?),
                                ("rho", g.rho, central(v, RATE, &price)?),
                                ("carry rho", g.carry_rho, central(v, CARRY, &price)?),
                                ("vanna", g.vanna, central(v, VOLATILITY, &delta)?),
                                ("vomma", g.vomma, central(v, VOLATILITY, &vega)?),
                                ("charm", g.charm, -central(v, TIME, &delta)?),
                            ];
                            for (name, exact, difference) in cases {
                                assert_close(name, v, option_type, exact, difference);
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn test_greeks_reject_zero_standard_deviation() -> TestResult {
    for (volatility, time) in [(0.0, 1.0), (0.2, 0.0), (0.0, 0.0)] {
        let i = Inputs::new(parameters(100.0, 100.0, 0.05, 0.05, volatility, time))?;
        for option_type in [OptionType::Call, OptionType::Put] {
            let result = bsm::greeks(option_type, &i);
            assert!(
                matches!(result, Err(Error::NoTimeValue)),
                "σ={volatility} T={time}: {result:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn test_greeks_rho_uses_the_non_negative_price() -> TestResult {
    // σ·√T near `bsm::MIN_STD_DEV`, where −T·V of the unclamped price is
    // large: that price is −7.49e−280, so rho = −T·V would be +7.37e−278
    // (T·V does not underflow, unlike the cases in `tests/bsm.rs`).
    let i = inputs((
        7.024294751850722e-32,
        100.0,
        -0.9955160750610299,
        0.7760212689838737,
        6.172598089960876e-8,
        98.3716529793851,
    ))?;
    let g = bsm::greeks(OptionType::Call, &i)?;
    assert!(g.rho <= 0.0, "rho = {:e}", g.rho);
    Ok(())
}
