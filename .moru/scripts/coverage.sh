#!/usr/bin/env bash
# Coverage with cargo-llvm-cov, an optional tool (just coverage): the first
# run of `just test` (no doctests, no crate alone), through nextest when
# installed (test-flags.sh).
#
#   .moru/scripts/coverage.sh
set -euo pipefail
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=test-flags.sh
source "$here/test-flags.sh"
(($# == 0)) || {
  echo "usage: $0" >&2
  exit 2
}
cargo llvm-cov --version >/dev/null 2>&1 || {
  echo "coverage: needs cargo-llvm-cov, an optional tool just setup does not install: cargo install --locked cargo-llvm-cov" >&2
  exit 2
}
if has_nextest; then
  "$here/guard.sh" cargo llvm-cov nextest "${nextest_flags[@]}"
else
  "$here/guard.sh" cargo llvm-cov "${cargo_test_flags[@]}"
fi
