//! Golden lines of `analytic`: Black–Scholes–Merton prices, digital
//! prices, Greeks and implied volatilities, forward prices and implied carry.

use moru_quant::analytic::OptionType;
use moru_quant::analytic::bsm::{self, Inputs, Parameters};
use moru_quant::analytic::forward;

use super::{error_line, line, result_line};

/// Price, digital prices, Greeks and implied volatility of a call and a
/// put at `p`, then the forward and the carry it implies, or the error of
/// each.
pub(super) fn bsm_lines(p: Parameters) -> Vec<String> {
    let inputs = [
        p.spot,
        p.strike,
        p.rate,
        p.cost_of_carry,
        p.volatility,
        p.time,
    ];
    let validated = match Inputs::new(p) {
        Ok(v) => v,
        Err(e) => return vec![error_line("bsm", &inputs, &e)],
    };
    let mut out = Vec::new();
    for (name, option_type) in [("call", OptionType::Call), ("put", OptionType::Put)] {
        let price = bsm::price(option_type, &validated);
        out.push(line(&format!("bsm_price_{name}"), &inputs, &[price]));
        out.push(line(
            &format!("bsm_digital_{name}"),
            &inputs,
            &[
                bsm::cash_or_nothing(option_type, &validated),
                bsm::asset_or_nothing(option_type, &validated),
            ],
        ));
        let greeks_name = format!("bsm_greeks_{name}");
        out.push(match bsm::greeks(option_type, &validated) {
            Ok(g) => line(
                &greeks_name,
                &inputs,
                &[
                    g.delta,
                    g.gamma,
                    g.vega,
                    g.theta,
                    g.rho,
                    g.carry_rho,
                    g.vanna,
                    g.vomma,
                    g.charm,
                ],
            ),
            Err(e) => error_line(&greeks_name, &inputs, &e),
        });
        let quote = bsm::Quote {
            spot: p.spot,
            strike: p.strike,
            rate: p.rate,
            cost_of_carry: p.cost_of_carry,
            time: p.time,
            price,
        };
        out.push(result_line(
            &format!("bsm_implied_volatility_{name}"),
            &inputs,
            bsm::implied_volatility(option_type, quote),
        ));
    }
    let (spot, time) = (p.spot, p.time);
    let forward = forward::price(forward::Parameters {
        spot,
        cost_of_carry: p.cost_of_carry,
        time,
    });
    out.push(result_line(
        "forward_price",
        &[spot, p.cost_of_carry, time],
        forward,
    ));
    if let Ok(forward) = forward {
        let quote = forward::Quote {
            spot,
            forward,
            time,
        };
        let implied = forward::implied_cost_of_carry(quote);
        out.push(result_line(
            "forward_implied_cost_of_carry",
            &[spot, forward, time],
            implied,
        ));
    }
    out
}
