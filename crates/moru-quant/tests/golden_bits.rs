//! Determinism: the public functions `tests/common/golden.rs` covers give
//! exactly the bits recorded in `tests/vectors/golden_bits.txt`
//! (`docs/design/architecture.md#determinism`).
//! The file pins this crate's own output, not a reference value
//! (`.moru/rules/testing.md`); accuracy is tested in the other test files.

mod common;

use std::error::Error as StdError;

use common::golden::{PRICING_PREFIXES, lines};

const GOLDEN: &str = include_str!("vectors/golden_bits.txt");

#[test]
fn test_public_functions_reproduce_golden_bits() -> Result<(), Box<dyn StdError>> {
    let expected: Vec<&str> = GOLDEN
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        // Without the `pricing` feature, its functions do not exist.
        .filter(|l| cfg!(feature = "pricing") || !PRICING_PREFIXES.iter().any(|p| l.starts_with(p)))
        .collect();
    let actual = lines()?;
    assert!(
        expected.len() > 500,
        "golden file truncated: {}",
        expected.len()
    );
    assert_eq!(actual.len(), expected.len(), "number of golden lines");
    for (got, want) in actual.iter().zip(&expected) {
        assert_eq!(
            got, want,
            "bits differ (run `just golden` only for an intended change)"
        );
    }
    Ok(())
}
