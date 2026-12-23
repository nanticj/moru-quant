//! `math::random` against the known-answer vectors of Random123, the
//! reference implementation of Philox, the documented stream layout, and
//! the distribution of its uniform draws.

use std::num::NonZeroU64;

use moru_quant::math::random::{Philox, philox4x32_10};

/// `random123:tests/kat_vectors`, lines `philox4x32 10 …`, at commit
/// `9545ff6413f2` of <https://github.com/DEShawResearch/random123> (read
/// 2026-12-13): counter, key, expected output.
const KNOWN_ANSWERS: [([u32; 4], [u32; 2], [u32; 4]); 3] = [
    (
        [0, 0, 0, 0],
        [0, 0],
        [0x6627_e8d5, 0xe169_c58d, 0xbc57_ac4c, 0x9b00_dbd8],
    ),
    (
        [u32::MAX; 4],
        [u32::MAX; 2],
        [0x408f_276d, 0x41c8_3b0e, 0xa20b_c7c6, 0x6d54_51fd],
    ),
    (
        [0x243f_6a88, 0x85a3_08d3, 0x1319_8a2e, 0x0370_7344],
        [0xa409_3822, 0x299f_31d0],
        [0xd16c_fe09, 0x94fd_cceb, 0x5001_e420, 0x2412_6ea1],
    ),
];

#[test]
fn test_philox4x32_10_matches_the_known_answers() {
    for (counter, key, expected) in KNOWN_ANSWERS {
        assert_eq!(
            philox4x32_10(counter, key),
            expected,
            "{counter:x?} {key:x?}"
        );
    }
}

#[test]
fn test_philox_stream_draws_its_blocks_in_order() {
    let seed: u64 = 0x0123_4567_89ab_cdef;
    let stream: u64 = 0xfedc_ba98_7654_3210;
    let key = [0x89ab_cdef, 0x0123_4567];
    let mut philox = Philox::new(seed, stream);
    for block in 0..3_u32 {
        let words = philox4x32_10([block, 0, 0x7654_3210, 0xfedc_ba98], key);
        for word in words {
            assert_eq!(philox.next_u32(), word, "block {block}");
        }
    }
    // A 64-bit draw is two words, the first in the high half.
    let words = philox4x32_10([3, 0, 0x7654_3210, 0xfedc_ba98], key);
    assert_eq!(
        philox.next_u64(),
        (u64::from(words[0]) << 32) | u64::from(words[1])
    );
    // Another stream of the same seed, and the same stream of another
    // seed, start elsewhere.
    let first = Philox::new(seed, stream).next_u64();
    assert_ne!(Philox::new(seed, stream + 1).next_u64(), first);
    assert_ne!(Philox::new(seed + 1, stream).next_u64(), first);
}

#[test]
fn test_philox_uniform_is_the_top_53_bits() {
    let mut philox = Philox::new(7, 0);
    let mut words = philox.clone();
    let mut sum = 0.0;
    let draws = 100_000;
    for _ in 0..draws {
        let u = philox.uniform();
        let bits = words.next_u64() >> 11;
        assert!((0.0..1.0).contains(&u), "{u}");
        // `bits < 2⁵³` is exact as a double.
        #[expect(clippy::cast_precision_loss, reason = "bits < 2^53, exact")]
        let expected = bits as f64 / 9_007_199_254_740_992.0;
        assert_eq!(u.to_bits(), expected.to_bits());
        sum += u;
    }
    // Mean ½ with standard error √(1/12 / 10⁵) ≈ 9.1e-4; five standard
    // errors.
    let mean = sum / f64::from(draws);
    assert!((mean - 0.5).abs() < 5.0 * 9.1e-4, "{mean}");
}

#[test]
fn test_philox_below_is_in_range_and_unbiased() -> Result<(), Box<dyn std::error::Error>> {
    let mut philox = Philox::new(11, 3);
    let one = NonZeroU64::new(1).ok_or("one")?;
    assert!((0..100).all(|_| philox.below(one) == 0));
    // Bound 3·2⁶²: 2⁶⁴ mod bound = 2⁶². Without the rejection of words
    // below 2⁶², results below 2⁶² would come up half the time instead of
    // a third.
    let bound = NonZeroU64::new(3 << 62).ok_or("bound")?;
    let draws = 30_000_u32;
    let mut low = 0_u32;
    for _ in 0..draws {
        let x = philox.below(bound);
        assert!(x < bound.get());
        low += u32::from(x < 1 << 62);
    }
    // Share ⅓ with standard error √(2/9 / 30000) ≈ 2.7e-3; five standard
    // errors.
    let share = f64::from(low) / f64::from(draws);
    assert!((share - 1.0 / 3.0).abs() < 5.0 * 2.7e-3, "{share}");
    // Each residue of a small bound equally often: chi-square with 6
    // degrees of freedom below its 0.999 quantile, 22.46.
    let seven = NonZeroU64::new(7).ok_or("seven")?;
    let mut counts = [0_u32; 7];
    for _ in 0..70_000 {
        let r = usize::try_from(philox.below(seven))?;
        counts[r] += 1;
    }
    let chi_square: f64 = counts
        .iter()
        .map(|&c| {
            let excess = f64::from(c) - 10_000.0;
            excess * excess / 10_000.0
        })
        .sum();
    assert!(chi_square < 22.46, "{counts:?} {chi_square}");
    Ok(())
}
