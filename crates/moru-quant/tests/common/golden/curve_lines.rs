//! Golden lines of `market::DiscountCurve` over made-up curves: discount
//! factors, zero rates and forward rates at random times under both
//! interpolations, with the errors of times off the curve.

use moru_quant::market::{CurveInterpolation, DiscountCurve};
use moru_quant::time::DiscountTime;

use super::super::rng::Rng;
use super::{CURVE_PREFIX as PREFIX, error_line, line};

/// Seed of the curve draws, a stream of their own.
const SEED: u64 = 0x6375_7276_655f_6269;

/// Curves, the most nodes in one, and queries per curve.
const CURVES: usize = 6;
const MAX_NODES: u64 = 8;
const QUERIES: usize = 6;

/// A made-up curve: increasing node times and zero rates of a few percent.
fn curve(rng: &mut Rng) -> (Vec<f64>, Vec<f64>) {
    let nodes = rng.below(MAX_NODES) + 1;
    let (mut times, mut factors) = (Vec::new(), Vec::new());
    let mut time = 0.0;
    for _ in 0..nodes {
        time += rng.log_uniform(0.05, 8.0);
        let rate = rng.uniform(-0.01, 0.08);
        times.push(time);
        factors.push(moru_quant::math::elementary::exp(-rate * time));
    }
    (times, factors)
}

pub(crate) fn curve_lines() -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut rng = Rng::new(SEED);
    let mut out = Vec::new();
    for _ in 0..CURVES {
        let (times, factors) = curve(&mut rng);
        for interpolation in [
            CurveInterpolation::LinearZeroRate,
            CurveInterpolation::LogLinearDiscount,
        ] {
            let curve = DiscountCurve::new(&times, &factors, interpolation)?;
            let last = curve.last_time().years();
            for _ in 0..QUERIES {
                // Some past the last node, for the error line.
                let start = rng.uniform(0.0, last * 1.1);
                let end = rng.uniform(0.0, last * 1.1);
                let inputs = [start, end];
                let outputs = (|| {
                    let (start, end) = (DiscountTime::new(start)?, DiscountTime::new(end)?);
                    Ok::<_, moru_quant::Error>([
                        curve.discount_factor(start)?,
                        curve.zero_rate(start)?,
                        curve.forward_rate(start, end)?,
                    ])
                })();
                out.push(match outputs {
                    Ok(values) => line(PREFIX, &inputs, &values),
                    Err(e) => error_line(PREFIX, &inputs, &e),
                });
            }
        }
    }
    Ok(out)
}
