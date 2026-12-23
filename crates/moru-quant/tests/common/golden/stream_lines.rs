//! Golden lines of the streaming indicators.

use std::error::Error as StdError;
use std::num::NonZeroU64;

use moru_quant::math::elementary;
use moru_quant::stream::{Ema, EwmaVolatility, Rolling, TimeWindow};

use super::super::rng::Rng;
use super::{STREAM_LENGTH, line};

/// EMA, EWMA volatility, rolling and time-window statistics over made-up
/// observations:
/// each value after each update, with the update's inputs.
pub(super) fn stream_lines(rng: &mut Rng) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut out = Vec::new();
    for alpha in [1.0, 0.3, 0.01] {
        let mut ema = Ema::new(alpha)?;
        for _ in 0..STREAM_LENGTH {
            let x = rng.uniform(-100.0, 100.0);
            out.push(line("stream_ema", &[alpha, x], &[ema.update(x)?]));
        }
    }
    for half_life in [1_u64, 7, 1000] {
        let mut volatility =
            EwmaVolatility::new(NonZeroU64::new(half_life).ok_or("zero half-life")?);
        let mut time = 0_i64;
        let mut price = rng.log_uniform(1.0, 1000.0);
        for _ in 0..STREAM_LENGTH {
            time += i64::try_from(1 + rng.below(30))?;
            price *= elementary::exp(rng.uniform(-0.05, 0.05));
            let value = volatility.update(time, price)?;
            out.push(format!(
                "{} {time}",
                line(
                    "stream_ewma_volatility",
                    &[price],
                    &[value.unwrap_or(f64::NAN)]
                )
            ));
        }
    }
    for (window, offset) in [(2_usize, 0.0), (5, 1e6), (20, -3.5)] {
        let mut buffer = vec![0.0; window];
        let mut rolling = Rolling::new(&mut buffer)?;
        let width = f64::from(u32::try_from(window)?);
        for _ in 0..STREAM_LENGTH {
            let x = offset + rng.uniform(-width, width);
            let values = rolling.update(x)?.map_or([f64::NAN; 4], |v| {
                [v.sum, v.mean, v.std_dev, v.z_score.unwrap_or(f64::NAN)]
            });
            out.push(line("stream_rolling", &[width, x], &values));
        }
    }
    for span in [1_u64, 10, 500] {
        let mut buffer = [(0, 0.0); 64];
        let mut window = TimeWindow::new(&mut buffer, NonZeroU64::new(span).ok_or("zero span")?)?;
        let mut time = 0_i64;
        for _ in 0..STREAM_LENGTH {
            time += i64::try_from(1 + rng.below(20))?;
            let x = rng.uniform(-100.0, 100.0);
            let value = window.update(time, x)?;
            out.push(format!(
                "{} {time} {}",
                line("stream_time_window", &[x], &[value.sum, value.mean]),
                value.count
            ));
        }
    }
    Ok(out)
}
