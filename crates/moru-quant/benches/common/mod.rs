//! Timing shared by the benchmarks: a batch form against the loop of
//! scalar calls it replaces, as the median time per element over
//! interleaved samples, or one call alone, checked against the budgets of
//! `docs/design/architecture.md#budgets`.

#![allow(
    dead_code,
    reason = "each benchmark target uses only part of the shared timing: the batch \
              comparisons or the single-call timing"
)]

use std::hint::black_box;
use std::time::Instant;

use moru_quant::math::random::Philox;

/// Rows per call: the inputs and outputs of every case fit in the L2 cache,
/// so the timing is of the kernel, not of memory.
pub(crate) const ROWS: usize = 4096;

/// Samples per case; the statistic is their median, which one descheduled
/// sample cannot move.
const SAMPLES: usize = 31;

/// Shortest sample: long enough that the clock's resolution and the cost of
/// reading it are below 0.1 % of it.
const MIN_SAMPLE_NANOS: u128 = 2_000_000;

/// Largest ratio of the batch's median to the scalar loop's that still
/// counts as no overhead per element (R9): run-to-run noise of the medians
/// on one machine stays below it.
pub(crate) const MAX_BATCH_RATIO: f64 = 1.05;

/// A uniform draw in `low..high` from `rng`.
pub(crate) fn uniform(rng: &mut Philox, low: f64, high: f64) -> f64 {
    low + (high - low) * rng.uniform()
}

/// The median of `values`, which is not empty.
fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(f64::NAN)
}

/// How many calls of `run` make one sample at least [`MIN_SAMPLE_NANOS`]
/// long.
fn repeats<O>(run: &mut impl FnMut(&mut O), out: &mut O) -> u32 {
    let mut repeats = 1;
    loop {
        let start = Instant::now();
        for _ in 0..repeats {
            run(out);
            black_box(&mut *out);
        }
        if start.elapsed().as_nanos() >= MIN_SAMPLE_NANOS {
            return repeats;
        }
        repeats *= 2;
    }
}

/// Nanoseconds per element of one sample of `repeats` calls of `run`, each
/// writing `elements` elements.
fn sample<O>(run: &mut impl FnMut(&mut O), out: &mut O, repeats: u32, elements: usize) -> f64 {
    let start = Instant::now();
    for _ in 0..repeats {
        run(out);
        // The output escapes, so no call's writes are dead stores.
        black_box(&mut *out);
    }
    let elements = f64::from(repeats) * f64::from(u32::try_from(elements).unwrap_or(u32::MAX));
    #[expect(
        clippy::cast_precision_loss,
        reason = "a sample's nanoseconds are far below 2^53"
    )]
    let nanos = start.elapsed().as_nanos() as f64;
    nanos / elements
}

/// Times `scalar` and `batch`, each writing [`ROWS`] elements into `out`
/// per call, in interleaved samples; prints one result line and returns
/// whether both budgets hold: the batch's median within
/// [`MAX_BATCH_RATIO`] of the scalar loop's, and within `budget_nanos` per
/// element.
pub(crate) fn compare<O>(
    name: &str,
    budget_nanos: f64,
    out: &mut O,
    mut scalar: impl FnMut(&mut O),
    mut batch: impl FnMut(&mut O),
) -> bool {
    let repeats = repeats(&mut scalar, out).max(repeats(&mut batch, out));
    let mut scalar_samples = Vec::with_capacity(SAMPLES);
    let mut batch_samples = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        scalar_samples.push(sample(&mut scalar, out, repeats, ROWS));
        batch_samples.push(sample(&mut batch, out, repeats, ROWS));
    }
    let scalar = median(&mut scalar_samples);
    let batch = median(&mut batch_samples);
    let ratio = batch / scalar;
    let pass = ratio <= MAX_BATCH_RATIO && batch <= budget_nanos;
    println!(
        "{name:<28} scalar {scalar:>8.2} ns  batch {batch:>8.2} ns  ratio {ratio:>5.3}  \
         budget {budget_nanos:>6.1} ns  {}",
        if pass { "ok" } else { "OVER" }
    );
    black_box(pass)
}

/// Times `run`, one call per element, over [`SAMPLES`] samples; prints one
/// result line and returns whether its median is within `budget_nanos`.
pub(crate) fn measure<O>(
    name: &str,
    budget_nanos: f64,
    out: &mut O,
    mut run: impl FnMut(&mut O),
) -> bool {
    let repeats = repeats(&mut run, out);
    let mut samples: Vec<f64> = (0..SAMPLES)
        .map(|_| sample(&mut run, out, repeats, 1))
        .collect();
    let median = median(&mut samples);
    let pass = median <= budget_nanos;
    println!(
        "{name:<28} {median:>12.0} ns per call  budget {budget_nanos:>10.0} ns  {}",
        if pass { "ok" } else { "OVER" }
    );
    black_box(pass)
}
