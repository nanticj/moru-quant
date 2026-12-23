//! Counter-based pseudo-random numbers: Philox4x32-10 and a stream of
//! draws keyed by a seed and a stream id.
//!
//! Philox is a keyed bijection of a 128-bit counter (J. K. Salmon,
//! M. A. Moraes, R. O. Dror, D. E. Shaw, "Parallel random numbers: as easy
//! as 1, 2, 3", SC 2011). Its output depends only on the key and the
//! counter, so 32-bit word `i` of stream `s` is the same whatever was drawn
//! before, on any thread or target; a draw that takes a varying number of
//! words ([`Philox::below`]) shifts the words after it (*Numerical
//! conventions* in `docs/design/architecture.md`). Only integer arithmetic
//! is used.
//!
//! The round function, constants and known-answer vectors follow the
//! reference implementation, Random123 (`random123:include/Random123/philox.h`
//! and `random123:tests/kat_vectors` at commit `9545ff6413f2` of
//! <https://github.com/DEShawResearch/random123>, read 2026-12-13).

use std::num::NonZeroU64;

/// First Philox4x32 multiplier (Random123 `PHILOX_M4x32_0`).
const MULTIPLIER_0: u32 = 0xD251_1F53;

/// Second Philox4x32 multiplier (Random123 `PHILOX_M4x32_1`).
const MULTIPLIER_1: u32 = 0xCD9E_8D57;

/// Increment of the first key word between rounds, the golden ratio's
/// fraction (Random123 `PHILOX_W32_0`).
const WEYL_0: u32 = 0x9E37_79B9;

/// Increment of the second key word between rounds, `√3 − 1`'s fraction
/// (Random123 `PHILOX_W32_1`).
const WEYL_1: u32 = 0xBB67_AE85;

/// Rounds of Philox4x32-10.
const ROUNDS: usize = 10;

/// `2⁻⁵³`, the spacing of the doubles [`Philox::uniform`] returns.
const UNIT_53: f64 = 1.0 / 9_007_199_254_740_992.0;

/// `2³²`, the weight of the high word of a 53-bit draw.
const TWO_32: f64 = 4_294_967_296.0;

/// Philox4x32-10: the 128-bit `counter` encrypted under the 64-bit `key`.
///
/// Ten rounds; before every round but the first the key words are bumped
/// by the Weyl constants, as in Random123's `philox4x32_R(10, ctr, key)`.
///
/// # Examples
///
/// ```
/// use moru_quant::math::random::philox4x32_10;
///
/// // `random123:tests/kat_vectors`, line `philox4x32 10 0 0 0 0 0 0`.
/// let out = philox4x32_10([0; 4], [0; 2]);
/// assert_eq!(out, [0x6627_e8d5, 0xe169_c58d, 0xbc57_ac4c, 0x9b00_dbd8]);
/// ```
#[must_use]
pub fn philox4x32_10(counter: [u32; 4], key: [u32; 2]) -> [u32; 4] {
    let mut block = counter;
    let mut key = key;
    for round in 0..ROUNDS {
        if round > 0 {
            key = [key[0].wrapping_add(WEYL_0), key[1].wrapping_add(WEYL_1)];
        }
        let (high_0, low_0) = multiply(MULTIPLIER_0, block[0]);
        let (high_1, low_1) = multiply(MULTIPLIER_1, block[2]);
        block = [
            high_1 ^ block[1] ^ key[0],
            low_1,
            high_0 ^ block[3] ^ key[1],
            low_0,
        ];
    }
    block
}

/// The high and low words of the 64-bit product `a·b`.
fn multiply(a: u32, b: u32) -> (u32, u32) {
    let [low, high] = halves(u64::from(a) * u64::from(b));
    (high, low)
}

/// A stream of pseudo-random draws: Philox4x32-10 keyed by a `seed`, with
/// the `stream` id in the high half of the counter and the block number in
/// the low half.
///
/// Block `b` of stream `s` under seed `k` is `philox4x32_10([b_lo, b_hi,
/// s_lo, s_hi], [k_lo, k_hi])`, and its four words are drawn in order. Two
/// streams of one seed never share a block, so independent work (one
/// bootstrap replication, one path) takes a stream of its own and needs no
/// coordination.
///
/// A position is kept by cloning the stream; it has no stored form to
/// rebuild it from, so a resumed process creates the stream again and
/// draws past the words already used, or takes a new stream.
///
/// # Invariants
///
/// After `2⁶⁴` blocks (`2⁶⁶` words) the block number wraps and the stream
/// repeats; no computation here comes near that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Philox {
    key: [u32; 2],
    stream: [u32; 2],
    block: u64,
    words: [u32; 4],
    next: usize,
}

impl Philox {
    /// The stream `stream` under `seed`, positioned at its first draw.
    #[must_use]
    pub fn new(seed: u64, stream: u64) -> Self {
        Self {
            key: halves(seed),
            stream: halves(stream),
            block: 0,
            words: [0; 4],
            next: 4,
        }
    }

    /// The next 32-bit word.
    pub fn next_u32(&mut self) -> u32 {
        if self.next == self.words.len() {
            let [low, high] = halves(self.block);
            self.words = philox4x32_10([low, high, self.stream[0], self.stream[1]], self.key);
            // Wraps after 2⁶⁴ blocks, as documented under *Invariants*.
            self.block = self.block.wrapping_add(1);
            self.next = 0;
        }
        let word = self.words[self.next];
        self.next += 1;
        word
    }

    /// The next 64-bit word: two 32-bit words, the first in the high half.
    pub fn next_u64(&mut self) -> u64 {
        let high = self.next_u32();
        let low = self.next_u32();
        (u64::from(high) << 32) | u64::from(low)
    }

    /// A double uniform on `[0, 1)`: one of the `2⁵³` multiples of `2⁻⁵³`
    /// there, each equally likely, from the top 53 bits of one
    /// [`Philox::next_u64`] word (`(word >> 11)·2⁻⁵³`).
    ///
    /// It can be `0`, which [`crate::math::elementary::ln`] maps to `−∞`
    /// and [`crate::math::normal::inverse_cdf`] refuses: take `1 − u`, in
    /// `(0, 1]`, for a logarithm, and draw again on `0` for the inverse
    /// CDF, which needs `(0, 1)`.
    pub fn uniform(&mut self) -> f64 {
        let bits = self.next_u64() >> 11;
        let [low, high] = halves(bits);
        // `high < 2²¹` and `low < 2³²`: both convert exactly, and their
        // weighted sum is the exact integer `bits < 2⁵³`.
        (f64::from(high) * TWO_32 + f64::from(low)) * UNIT_53
    }

    /// An integer uniform on `0..bound`, without bias.
    ///
    /// Draws 64-bit words until one is at least `2⁶⁴ mod bound` and
    /// reduces it modulo `bound`: the accepted words cover each residue
    /// equally often.
    ///
    /// # Complexity
    ///
    /// A word is rejected with probability below `bound / 2⁶⁴`, so the
    /// expected number of draws is below `1 + 2⁻³²` for any `bound` up to
    /// `2³²`, and below 2 for every `bound`.
    pub fn below(&mut self, bound: NonZeroU64) -> u64 {
        let bound = bound.get();
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let word = self.next_u64();
            if word >= threshold {
                return word % bound;
            }
        }
    }
}

/// The low and high 32-bit halves of `value`.
fn halves(value: u64) -> [u32; 2] {
    let [b0, b1, b2, b3, b4, b5, b6, b7] = value.to_le_bytes();
    [
        u32::from_le_bytes([b0, b1, b2, b3]),
        u32::from_le_bytes([b4, b5, b6, b7]),
    ]
}
