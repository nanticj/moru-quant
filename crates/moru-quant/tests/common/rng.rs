//! Deterministic pseudo-random draws for the randomized-invariant tests
//! (`docs/design/architecture.md#verification`): std only, a fixed seed,
//! so every run draws the same inputs and a failure repeats.

use moru_quant::math::elementary;

/// xorshift64* generator (S. Vigna, "An experimental exploration of
/// Marsaglia's xorshift generators, scrambled", ACM Transactions on
/// Mathematical Software 42(4), 2016; arXiv:1402.6246v5, Fig. 10: shifts
/// 12, 25, 27 and multiplier `0x2545F4914F6CDD1D`).
#[derive(Debug)]
pub(crate) struct Rng {
    state: u64,
}

/// `2^-53`: maps the top 53 bits of a draw onto `[0, 1)` exactly.
const UNIT_SCALE: f64 = 1.110_223_024_625_156_5e-16;

impl Rng {
    /// A generator from a non-zero seed (zero is xorshift's fixed point and
    /// is replaced by one).
    pub(crate) fn new(seed: u64) -> Self {
        Self { state: seed.max(1) }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform on `[0, 1)`.
    #[expect(
        clippy::cast_precision_loss,
        reason = "the shifted draw has 53 bits, which convert to f64 exactly"
    )]
    pub(crate) fn unit(&mut self) -> f64 {
        let top = (self.next_u64() >> 11) as f64;
        top * UNIT_SCALE
    }

    /// Uniform on `[low, high)`.
    pub(crate) fn uniform(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }

    /// Log-uniform on `[low, high)` for `0 < low < high`, up to the
    /// rounding of `exp`; the crate's own `exp` and `ln`, so the draws are
    /// the same on every target.
    pub(crate) fn log_uniform(&mut self, low: f64, high: f64) -> f64 {
        elementary::exp(self.uniform(elementary::ln(low), elementary::ln(high)))
    }

    /// Uniform on `0..n` for `n > 0`, up to a modulo bias below `n / 2^64`.
    pub(crate) fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }

    /// `true` with probability `p`.
    pub(crate) fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }
}
