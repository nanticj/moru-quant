# Verb interface. Common recipes come from the moru common rules
# (.moru/scripts/moru.just, generated); repository-specific recipes go below.
# `just verify` is the gate for "done".

import '.moru/scripts/moru.just'

# List recipes
default:
    @just --list

# Regenerate the reference vectors in crates/moru-quant/tests/vectors/ (offline; Python via uv)
vectors:
    uv run crates/moru-quant/tests/vectors/normal.py
    uv run crates/moru-quant/tests/vectors/elementary.py
    uv run crates/moru-quant/tests/vectors/stats.py
    uv run crates/moru-quant/tests/vectors/covariance.py
    uv run crates/moru-quant/tests/vectors/tail_risk.py
    uv run crates/moru-quant/tests/vectors/weights.py
    uv run crates/moru-quant/tests/vectors/hrp.py
    uv run crates/moru-quant/tests/vectors/volatility_target.py
    uv run crates/moru-quant/tests/vectors/cornish_fisher.py
    uv run crates/moru-quant/tests/vectors/stream.py
    uv run crates/moru-quant/tests/vectors/cscv.py
    uv run crates/moru-quant/tests/vectors/reality_check.py
    uv run crates/moru-quant/tests/vectors/implied_volatility.py
    uv run crates/moru-quant/tests/vectors/forward.py
    uv run crates/moru-quant/tests/vectors/range_volatility.py
    uv run crates/moru-quant/tests/vectors/discount_curve.py

# Regenerate the constants and tables of math::elementary (offline; Python via uv)
tables:
    uv run scripts/elementary-tables.py

# Rewrite the golden bit vectors from this build (only for a change meant to alter result bits)
golden:
    mkdir -p target
    .moru/scripts/guard.sh cargo run --quiet --locked --all-features --example golden_bits > target/golden_bits.txt
    mv target/golden_bits.txt crates/moru-quant/tests/vectors/golden_bits.txt

# No crate from outside the workspace but moru-types (docs/rules.md; scripts/verify-local.sh)
verify-local:
    @scripts/verify-local.sh
