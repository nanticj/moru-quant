//! `risk::scenario`: a spot × volatility grid equals pricing each scenario
//! on its own, bit for bit, for prices and Greeks, both option types and
//! both shifts; zero shocks reproduce the base; a shock out of `bsm`'s
//! domain is reported in its own cell.
#![cfg(feature = "pricing")]

mod common;

use common::rng::Rng;
use moru_quant::analytic::OptionType;
use moru_quant::analytic::bsm::{self, Greeks, Inputs, Parameters};
use moru_quant::risk::scenario::{self, Axis, Shift};
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn greek_bits(g: &Greeks) -> [u64; 9] {
    [
        g.delta,
        g.gamma,
        g.vega,
        g.theta,
        g.rho,
        g.carry_rho,
        g.vanna,
        g.vomma,
        g.charm,
    ]
    .map(f64::to_bits)
}

/// The shocked inputs as the module documentation defines them.
fn shift(kind: Shift, x: f64, shock: f64) -> f64 {
    match kind {
        Shift::Relative => x * (1.0 + shock),
        _ => x + shock,
    }
}

fn random_base(rng: &mut Rng) -> Parameters {
    Parameters {
        spot: rng.uniform(50.0, 150.0),
        strike: rng.uniform(60.0, 140.0),
        rate: rng.uniform(-0.01, 0.08),
        cost_of_carry: rng.uniform(-0.05, 0.08),
        volatility: rng.uniform(0.08, 0.6),
        time: rng.uniform(0.05, 3.0),
    }
}

/// Every cell of non-square grids equals the scalar functions on its
/// shocked inputs, bit for bit, `Ok` or `Err` alike; the row-major index
/// is pinned by the grids' different axis lengths.
#[test]
fn test_scenario_grid_equals_each_scenario_alone() -> TestResult {
    let mut rng = Rng::new(83);
    let shifts = [
        (Shift::Relative, Shift::Absolute),
        (Shift::Absolute, Shift::Relative),
        (Shift::Relative, Shift::Relative),
        (Shift::Absolute, Shift::Absolute),
    ];
    for trial in 0..40 {
        let base = random_base(&mut rng);
        let (spot_shift, volatility_shift) = shifts[trial % 4];
        let spot_shocks: Vec<f64> = (0..2 + trial % 5)
            .map(|_| match spot_shift {
                Shift::Relative => rng.uniform(-0.4, 0.4),
                _ => rng.uniform(-40.0, 40.0),
            })
            .collect();
        let volatility_shocks: Vec<f64> = (0..1 + trial % 3)
            .map(|_| match volatility_shift {
                Shift::Relative => rng.uniform(-0.5, 0.5),
                _ => rng.uniform(-0.05, 0.1),
            })
            .collect();
        let spot = Axis {
            shocks: &spot_shocks,
            shift: spot_shift,
        };
        let volatility = Axis {
            shocks: &volatility_shocks,
            shift: volatility_shift,
        };
        let cells = spot_shocks.len() * volatility_shocks.len();
        for option_type in [OptionType::Call, OptionType::Put] {
            let mut prices = vec![Ok(0.0); cells];
            let mut greeks = vec![Err(Error::NotPositiveSemidefinite); cells];
            scenario::bsm_prices(option_type, base, spot, volatility, &mut prices)?;
            scenario::bsm_greeks(option_type, base, spot, volatility, &mut greeks)?;
            for (i, &s) in spot_shocks.iter().enumerate() {
                for (j, &v) in volatility_shocks.iter().enumerate() {
                    let cell = i * volatility_shocks.len() + j;
                    let inputs = Inputs::new(Parameters {
                        spot: shift(spot_shift, base.spot, s),
                        volatility: shift(volatility_shift, base.volatility, v),
                        ..base
                    });
                    let price = inputs.map(|inputs| bsm::price(option_type, &inputs));
                    match (&prices[cell], &price) {
                        (Ok(a), Ok(b)) => assert_eq!(a.to_bits(), b.to_bits(), "{trial} {cell}"),
                        (a, b) => assert_eq!(a, b, "{trial} {cell}"),
                    }
                    let alone = inputs.and_then(|inputs| bsm::greeks(option_type, &inputs));
                    match (&greeks[cell], &alone) {
                        (Ok(a), Ok(b)) => {
                            assert_eq!(greek_bits(a), greek_bits(b), "{trial} {cell}");
                        }
                        (a, b) => assert_eq!(a, b, "{trial} {cell}"),
                    }
                }
            }
        }
    }
    Ok(())
}

/// A zero shock, relative or absolute, reproduces the base price.
#[test]
fn test_scenario_zero_shocks_reproduce_the_base() -> TestResult {
    let mut rng = Rng::new(89);
    for _ in 0..20 {
        let base = random_base(&mut rng);
        let expected = bsm::price(OptionType::Put, &Inputs::new(base)?);
        for (spot_shift, volatility_shift) in [
            (Shift::Relative, Shift::Absolute),
            (Shift::Absolute, Shift::Relative),
        ] {
            let mut out = [Ok(0.0)];
            scenario::bsm_prices(
                OptionType::Put,
                base,
                Axis {
                    shocks: &[0.0],
                    shift: spot_shift,
                },
                Axis {
                    shocks: &[0.0],
                    shift: volatility_shift,
                },
                &mut out,
            )?;
            assert!(matches!(out[0], Ok(p) if p.to_bits() == expected.to_bits()));
        }
    }
    Ok(())
}

/// Shocks that leave `bsm`'s domain are reported in their own cells, the
/// others priced: a spot below zero, a negative volatility; a volatility
/// shocked to zero has a price (the intrinsic limit) but no Greeks.
#[test]
fn test_scenario_reports_cells_out_of_domain() -> TestResult {
    let base = Parameters {
        spot: 100.0,
        strike: 100.0,
        rate: 0.03,
        cost_of_carry: 0.03,
        volatility: 0.2,
        time: 1.0,
    };
    let spot = Axis {
        shocks: &[-1.5, 0.0],
        shift: Shift::Relative,
    };
    let volatility = Axis {
        shocks: &[-0.3, -0.2, 0.0],
        shift: Shift::Absolute,
    };
    let mut prices = [Ok(0.0); 6];
    let mut greeks = [Err(Error::NotPositiveSemidefinite); 6];
    scenario::bsm_prices(OptionType::Call, base, spot, volatility, &mut prices)?;
    scenario::bsm_greeks(OptionType::Call, base, spot, volatility, &mut greeks)?;
    for cell in &prices[..3] {
        assert!(matches!(
            cell,
            Err(Error::NotPositive {
                input: Input::Spot,
                ..
            })
        ));
    }
    assert!(matches!(
        prices[3],
        Err(Error::Negative {
            input: Input::Volatility,
            ..
        })
    ));
    assert!(matches!(prices[4], Ok(p) if p > 0.0), "{:?}", prices[4]);
    assert!(prices[5].is_ok() && greeks[5].is_ok());
    assert!(greeks[4].is_err(), "{:?}", greeks[4]);
    Ok(())
}

/// A wrong output length is refused before any cell is written; empty
/// axes give an empty grid.
#[test]
fn test_scenario_checks_the_output_length() -> TestResult {
    let base = Parameters {
        spot: 100.0,
        strike: 90.0,
        rate: 0.03,
        cost_of_carry: 0.01,
        volatility: 0.25,
        time: 0.5,
    };
    let spot = Axis {
        shocks: &[-0.1, 0.1],
        shift: Shift::Relative,
    };
    let volatility = Axis {
        shocks: &[0.0, 0.05, 0.1],
        shift: Shift::Absolute,
    };
    let mut out = [Ok(7.0); 5];
    assert!(matches!(
        scenario::bsm_prices(OptionType::Call, base, spot, volatility, &mut out),
        Err(Error::LengthMismatch {
            expected: 6,
            actual: 5,
            ..
        })
    ));
    assert!(
        out.iter()
            .all(|c| matches!(c, Ok(v) if v.to_bits() == 7.0_f64.to_bits()))
    );
    let none = Axis {
        shocks: &[],
        shift: Shift::Relative,
    };
    scenario::bsm_prices(OptionType::Call, base, none, volatility, &mut [])?;
    Ok(())
}
