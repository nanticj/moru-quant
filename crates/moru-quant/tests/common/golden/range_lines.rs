//! Golden lines of the range-based volatility estimators over made-up
//! open / high / low / close bars, with the errors of series too short.

use moru_quant::estimate::{self, Bar};

use super::super::rng::Rng;
use super::result_line;

/// Seed of the bar draws, a stream of their own, so adding these lines
/// leaves the inputs of every other function unchanged.
const SEED: u64 = 0x7261_6e67_655f_6269;

/// Bar series, and the bound on the bars in one (0 to 11).
const SERIES: usize = 8;
const MAX_BARS: u64 = 12;

/// A made-up bar around `previous`: an overnight move, then a body and
/// wicks drawn so that `low ≤ open, close ≤ high`.
fn bar(rng: &mut Rng, previous: f64) -> Bar {
    let open = previous * rng.log_uniform(0.99, 1.01);
    let close = open * rng.log_uniform(0.97, 1.03);
    Bar {
        open,
        high: open.max(close) * rng.log_uniform(1.0, 1.02),
        low: open.min(close) / rng.log_uniform(1.0, 1.02),
        close,
    }
}

pub(super) fn range_lines() -> Vec<String> {
    let mut rng = Rng::new(SEED);
    let mut out = Vec::new();
    for _ in 0..SERIES {
        let count = rng.below(MAX_BARS);
        let mut previous = rng.log_uniform(1.0, 1000.0);
        let mut bars = Vec::new();
        let mut inputs = Vec::new();
        for _ in 0..count {
            let next = bar(&mut rng, previous);
            inputs.extend([next.open, next.high, next.low, next.close]);
            previous = next.close;
            bars.push(next);
        }
        for (name, estimator) in [
            ("range_parkinson", estimate::parkinson as fn(&[Bar]) -> _),
            ("range_garman_klass", estimate::garman_klass),
            ("range_rogers_satchell", estimate::rogers_satchell),
            ("range_yang_zhang", estimate::yang_zhang),
        ] {
            out.push(result_line(name, &inputs, estimator(&bars)));
        }
    }
    out
}
