//! Writes the golden bit vectors (`tests/common/golden.rs`) to standard
//! output; `just golden` stores them in `tests/vectors/golden_bits.txt`.
//! Run it only when a change is meant to alter the bits of a result, and
//! say why in the change.

use std::error::Error;
use std::io::Write as _;

#[path = "../tests/common/mod.rs"]
mod common;

fn main() -> Result<(), Box<dyn Error>> {
    let mut out = std::io::stdout().lock();
    writeln!(
        out,
        "# Golden bit vectors: input and output bits of the crate's public functions,"
    )?;
    writeln!(
        out,
        "# written by examples/golden_bits.rs from tests/common/golden.rs (just golden)."
    )?;
    writeln!(
        out,
        "# They pin determinism, not correctness (.moru/rules/testing.md)."
    )?;
    writeln!(out, "# function input_bits output_bits")?;
    for line in common::golden::lines()? {
        writeln!(out, "{line}")?;
    }
    Ok(())
}
