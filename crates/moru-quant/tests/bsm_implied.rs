//! `analytic::bsm::implied_volatility` against `tests/vectors/
//! implied_volatility.py` (an independent decimal script) and its error
//! paths. Round trips over the whole domain are in `tests/bsm_invariants.rs`.

mod common;

use std::error::Error as StdError;

use common::vectors;
use moru_quant::analytic::OptionType;
use moru_quant::analytic::bsm::{self, Inputs, MAX_VOLATILITY, MIN_STD_DEV, Parameters, Quote};
use moru_quant::math::elementary;
use moru_quant::{Error, Input};

type TestResult = Result<(), Box<dyn StdError>>;

const VECTORS: &str = include_str!("vectors/implied_volatility.txt");

/// Long-dated quotes at extreme rates, with a looser tolerance: the error
/// of the price grows with `|r·T|` and `|(b − r)·T|`.
const LONG_VECTORS: &str = include_str!("vectors/implied_volatility_long.txt");

/// Quotes at the edge of the documented contract (vega just above `1e-3` of
/// the scale, rate products up to 10), whose errors exceed `1e-12`.
const EDGE_VECTORS: &str = include_str!("vectors/implied_volatility_edge.txt");

/// The made-up market of the error cases: an option one year out.
const MARKET: Quote = Quote {
    spot: 100.0,
    strike: 90.0,
    rate: 0.05,
    cost_of_carry: 0.02,
    time: 1.0,
    price: 0.0,
};

fn quote(price: f64) -> Quote {
    Quote { price, ..MARKET }
}

fn parameters(q: &Quote, volatility: f64) -> Parameters {
    Parameters {
        spot: q.spot,
        strike: q.strike,
        rate: q.rate,
        cost_of_carry: q.cost_of_carry,
        volatility,
        time: q.time,
    }
}

fn price_at(option_type: OptionType, q: &Quote, volatility: f64) -> Result<f64, Error> {
    Ok(bsm::price(
        option_type,
        &Inputs::new(parameters(q, volatility))?,
    ))
}

#[test]
fn test_implied_volatility_matches_reference_script() -> TestResult {
    matches_script(VECTORS, 20)?;
    matches_script(LONG_VECTORS, 5)?;
    matches_script(EDGE_VECTORS, 2)
}

/// Checks the `cases` quotes of a vector file within its own tolerance.
fn matches_script(file: &str, cases: usize) -> TestResult {
    let tolerance = vectors::tolerance(file, "absolute", "volatility")?;
    let mut checked = 0;
    for line in file.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split(' ').collect();
        let option_type = match f[0] {
            "call" => OptionType::Call,
            "put" => OptionType::Put,
            other => return Err(format!("unknown option type {other}").into()),
        };
        let q = Quote {
            spot: f[1].parse()?,
            strike: f[2].parse()?,
            rate: f[3].parse()?,
            cost_of_carry: f[4].parse()?,
            time: f[5].parse()?,
            price: f[6].parse()?,
        };
        let expected: f64 = f[7].parse()?;
        let actual = bsm::implied_volatility(option_type, q)?;
        assert!(
            (actual - expected).abs() <= tolerance,
            "{line}: {actual}, error {:e}",
            (actual - expected).abs()
        );
        checked += 1;
    }
    assert_eq!(checked, cases);
    Ok(())
}

/// `S·e^((b−r)T)` and `K·e^(−rT)` of `q`: the prices a call and a put
/// reach at an infinite volatility.
fn discounted(q: &Quote) -> (f64, f64) {
    let Quote {
        spot,
        strike,
        rate,
        cost_of_carry,
        time,
        ..
    } = *q;
    (
        spot * elementary::exp((cost_of_carry - rate) * time),
        strike * elementary::exp(-rate * time),
    )
}

/// A regression pin, not a reference (`.moru/rules/testing.md`): a call
/// with `S = 21`, `K = 20`, `r = 0.1`, `T = 0.25` (no dividends, `b = r`)
/// priced at `1.875`, with an implied volatility of `0.235`, `σ = 0.20`
/// pricing it at `1.76` and `σ = 0.30` at `2.10`, as two secondary pages
/// relay from J. C. Hull, *Options, Futures, and Other Derivatives*, with
/// chapter and page citations that disagree; the book was not read
/// (<https://forum.bionicturtle.com/threads/r19-p1-t4-hull-v3-implied-volatility.8881>,
/// <https://rdrr.io/github/grfiv/ustreasuries/man/EuroCallVol.html>, read
/// 2026-12-14). Correctness rests on the reference script and the round
/// trips; this pins the result near a widely quoted example.
#[test]
fn test_implied_volatility_stays_near_a_relayed_textbook_example() -> TestResult {
    let hull = Quote {
        spot: 21.0,
        strike: 20.0,
        rate: 0.1,
        cost_of_carry: 0.1,
        time: 0.25,
        price: 1.875,
    };
    // Half a unit in the last place each value is printed to.
    for (volatility, printed) in [(0.20, 1.76), (0.30, 2.10)] {
        let price = price_at(OptionType::Call, &hull, volatility)?;
        assert!((price - printed).abs() <= 5e-3, "{volatility}: {price}");
    }
    let implied = bsm::implied_volatility(OptionType::Call, hull)?;
    assert!((implied - 0.235).abs() <= 5e-4, "{implied}");
    Ok(())
}

#[test]
fn test_implied_volatility_rejects_prices_outside_no_arbitrage() -> TestResult {
    let (spot, strike) = discounted(&MARKET);
    for (option_type, upper) in [(OptionType::Call, spot), (OptionType::Put, strike)] {
        let intrinsic = price_at(option_type, &MARKET, 0.0)?;
        // Below a zero intrinsic value is a negative price, rejected first
        // (`test_implied_volatility_checks_inputs_before_the_price`).
        let below = (intrinsic > 0.0).then(|| intrinsic.next_down());
        for bad in below.into_iter().chain([upper, upper.next_up(), 1e300]) {
            let result = bsm::implied_volatility(option_type, quote(bad));
            assert!(
                matches!(
                    result,
                    Err(Error::PriceOutsideBounds { value, min, max, .. })
                        if value.to_bits() == bad.to_bits()
                            && min.to_bits() == intrinsic.to_bits()
                            && max.to_bits() == upper.to_bits()
                ),
                "{option_type:?} {bad}: {result:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn test_implied_volatility_has_no_time_value_at_the_intrinsic_price() -> TestResult {
    // No time, or too little for `MAX_VOLATILITY` to reach `MIN_STD_DEV`:
    // `T` below `(MIN_STD_DEV / MAX_VOLATILITY)²`.
    let ratio = MIN_STD_DEV / MAX_VOLATILITY;
    for option_type in [OptionType::Call, OptionType::Put] {
        let intrinsic = price_at(option_type, &MARKET, 0.0)?;
        assert!(matches!(
            bsm::implied_volatility(option_type, quote(intrinsic)),
            Err(Error::NoTimeValue)
        ));
        // At `T = 1e-18`, `MAX_VOLATILITY·√T` equals `MIN_STD_DEV` in `f64`:
        // the bracket is a single point, reported as without time value
        // (the searched range of `σ·√T` is empty).
        let edge: f64 = 1e-18;
        assert_eq!(
            (MAX_VOLATILITY * edge.sqrt()).to_bits(),
            MIN_STD_DEV.to_bits()
        );
        for time in [0.0, ratio * ratio * 0.5, edge] {
            let short = Quote { time, ..MARKET };
            // A price above the intrinsic value at that time, so that the
            // no-arbitrage check passes.
            let price = price_at(option_type, &short, 0.0)? + 1.0;
            let result = bsm::implied_volatility(option_type, Quote { price, ..short });
            assert!(
                matches!(result, Err(Error::NoTimeValue)),
                "{time}: {result:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn test_implied_volatility_rejects_volatilities_outside_the_domain() -> TestResult {
    // At the forward the price grows with `σ·√T` from a zero intrinsic
    // value, so a price of `1e-9` needs a `σ·√T` near `2.5e-11`, below
    // `MIN_STD_DEV`, and a price one ulp below the upper bound a `σ` far
    // above `MAX_VOLATILITY`.
    let (spot, _) = discounted(&MARKET);
    let at_forward = Quote {
        strike: MARKET.spot * elementary::exp(MARKET.cost_of_carry * MARKET.time),
        ..MARKET
    };
    let (_, strike) = discounted(&at_forward);
    for (option_type, upper) in [(OptionType::Call, spot), (OptionType::Put, strike)] {
        let intrinsic = price_at(option_type, &at_forward, 0.0)?;
        let lowest = price_at(option_type, &at_forward, MIN_STD_DEV)?;
        let highest = price_at(option_type, &at_forward, MAX_VOLATILITY)?;
        for price in [intrinsic + 1e-9, upper.next_down()] {
            let result = bsm::implied_volatility(
                option_type,
                Quote {
                    price,
                    ..at_forward
                },
            );
            assert!(
                matches!(
                    result,
                    Err(Error::OutOfRange { input: Input::OptionPrice, value, min, max, .. })
                        if value.to_bits() == price.to_bits()
                            && (min - lowest).abs() <= 1e-6 * lowest
                            && (max - highest).abs() <= 1e-12 * highest
                ),
                "{option_type:?} {price}: {result:?}, from {lowest} to {highest}"
            );
        }
        // Volatilities just inside the domain's edges are recovered, and
        // pass `Inputs::new`.
        for volatility in [MIN_STD_DEV * 1.001, MAX_VOLATILITY * 0.999] {
            let price = price_at(option_type, &at_forward, volatility)?;
            let solved = bsm::implied_volatility(
                option_type,
                Quote {
                    price,
                    ..at_forward
                },
            )?;
            Inputs::new(parameters(&at_forward, solved))?;
            assert!(
                (solved - volatility).abs() <= 1e-6 * volatility,
                "{volatility}: {solved}"
            );
        }
    }
    Ok(())
}

#[test]
fn test_implied_volatility_at_the_domain_edges_stays_inside_it() -> TestResult {
    // Over many times, at the forward where both ends carry time value,
    // the prices at the two ends of the searched range, read back from the
    // `OutOfRange` error of a price beyond each, put the root on an end of
    // the bracket, where only the 4 ε pull-in (`bsm::implied_volatility`
    // docs) keeps `σ = s/√T` inside the domain after rounding.
    let mut solved = 0;
    for step in 0..400_u32 {
        let time = 1e-6 * elementary::exp(f64::from(step) * 0.04);
        let market = Quote { time, ..MARKET };
        let at_forward = Quote {
            strike: market.spot * elementary::exp(market.cost_of_carry * time),
            ..market
        };
        for option_type in [OptionType::Call, OptionType::Put] {
            let intrinsic = price_at(option_type, &at_forward, 0.0)?;
            let beyond = Quote {
                price: intrinsic + f64::MIN_POSITIVE,
                ..at_forward
            };
            let (lowest, highest) = match bsm::implied_volatility(option_type, beyond) {
                Err(Error::OutOfRange { min, max, .. }) => (min, max),
                Err(Error::NoTimeValue) => continue,
                other => return Err(format!("{time} {option_type:?}: {other:?}").into()),
            };
            for price in [lowest, highest] {
                let quote = Quote {
                    price,
                    ..at_forward
                };
                match bsm::implied_volatility(option_type, quote) {
                    Ok(implied) => {
                        Inputs::new(parameters(&at_forward, implied))?;
                        solved += 1;
                    }
                    // Over a long time the price at the upper end can round
                    // to the no-arbitrage bound.
                    Err(Error::PriceOutsideBounds { .. }) if price >= highest => {}
                    Err(error) => {
                        return Err(format!("{time} {price} {option_type:?}: {error}").into());
                    }
                }
            }
        }
    }
    assert!(solved >= 1000, "{solved}");
    Ok(())
}

#[test]
fn test_implied_volatility_checks_inputs_before_the_price() {
    // An invalid spot is reported before an invalid price, as `Inputs::new`
    // reports it; then a negative or non-finite price.
    let bad_spot = Quote {
        spot: -1.0,
        price: f64::NAN,
        ..MARKET
    };
    assert!(matches!(
        bsm::implied_volatility(OptionType::Call, bad_spot),
        Err(Error::NotPositive {
            input: Input::Spot,
            ..
        })
    ));
    for price in [-1.0, f64::NAN, f64::INFINITY] {
        let result = bsm::implied_volatility(OptionType::Put, quote(price));
        assert!(
            matches!(
                result,
                Err(Error::Negative {
                    input: Input::OptionPrice,
                    ..
                } | Error::NotFinite {
                    input: Input::OptionPrice,
                    ..
                })
            ),
            "{price}: {result:?}"
        );
    }
}

#[test]
fn test_implied_volatility_returns_an_exact_root_where_the_price_is_flat() -> TestResult {
    // A regression pin, not a reference (`.moru/rules/testing.md`): the
    // expected volatility is this crate's own output, 2026-12-14. A deep
    // out-of-the-money put at the smallest positive price: the price is
    // the same subnormal over a range of volatilities, where `φ(d1)`
    // underflows and the slope is zero, so every volatility in the range
    // is an exact root. The search returns the first one it meets; a
    // bisection on from it would return another (R7 pins which).
    let quote = Quote {
        spot: 808.398_119_465_373_8,
        strike: 2.082_141_352_937_161_4e-7,
        rate: 0.093_588_447_607_570_07,
        cost_of_carry: 0.033_828_975_251_501_88,
        time: 0.024_720_508_268_177_51,
        price: 5e-324,
    };
    let implied = bsm::implied_volatility(OptionType::Put, quote)?;
    assert_eq!(
        price_at(OptionType::Put, &quote, implied)?.to_bits(),
        quote.price.to_bits()
    );
    assert_eq!(
        implied.to_bits(),
        3.661_912_553_669_759_f64.to_bits(),
        "{implied}"
    );
    Ok(())
}
