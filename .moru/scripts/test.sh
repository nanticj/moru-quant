#!/usr/bin/env bash
# Tests of a Rust repository (just test): nextest when installed, else cargo
# test, then the doctests, all features; with no arguments, each crate alone
# too, with its default features, as its users build it
# (.moru/rules/rust.md#code). The arguments go to the first run; a test name
# narrows it. Without nextest it already selects the library, every binary
# and every test, so cargo refuses `--lib` as given twice, and `--test
# <name>` narrows nothing. Every word after `just test` is such an
# argument, a recipe's name included (`just test doc`). Under nextest a run
# with arguments that select no test fails; cargo test passes it, saying
# "running 0 tests".
#
#   .moru/scripts/test.sh [<cargo test or nextest arguments>...]
set -euo pipefail
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=test-flags.sh
source "$here/test-flags.sh"
# cargo refuses --lib without a library target, and --doc without one it
# doctests (has-lib.sh).
lib="$("$here/has-lib.sh" lib)"
doc="$("$here/has-lib.sh" doc)"
if has_nextest; then
  # A filter that selects nothing is a mistyped one.
  (($# == 0)) || nextest_flags=("${nextest_flags[@]/--no-tests=pass/--no-tests=fail}")
  "$here/guard.sh" cargo nextest run "${nextest_flags[@]}" "$@"
else
  "$here/guard.sh" cargo test "${cargo_test_flags[@]}" ${lib:+--lib} --bins --tests "$@"
fi
[[ -z "$doc" ]] || "$here/guard.sh" cargo test "${cargo_test_flags[@]}" --doc
if (($# == 0)); then
  list="$("$here/crates.sh")"
  mapfile -t crates <<<"$list"
  for crate in "${crates[@]}"; do
    "$here/guard.sh" cargo test -p "$crate" --locked
  done
fi
