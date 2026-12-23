#!/usr/bin/env bash
# Lint a Rust repository (just lint): every other file with formats.sh,
# then clippy, warnings as errors, with default and with all features;
# with several crates, each crate alone too (crates.sh); by name, the
# targets --all-targets leaves out, such as live checks in a test with
# `test = false`; the fuzz targets in fuzz/ with clippy's own lints
# (.moru/rules/rust.md#code).
#
#   .moru/scripts/lint.sh
#
# cargo's own lint for a dependency no code uses is not rustc's or clippy's,
# which `-D warnings` reaches, so its warning is looked for in the output of
# the runs with every feature and of the fuzz targets (strict_clippy). Not
# denied in the moru:lints region: a mutant that drops a dependency's last use
# would no longer build, and cargo-mutants would leave it out as unviable. Not
# with build.warnings = "deny": that also denies cargo's other lints, of a
# vendored crate too.
# The unit tests of a library or binary with both `test = false` and
# `bench = false` are not linted: `--all-targets` checks such a target
# without cfg(test).
# Code behind cfg(fuzzing) is not linted: cargo-fuzz sets that cfg only for
# its own builds, and setting it here would rebuild every crate.
set -euo pipefail
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
(($# == 0)) || {
  echo "usage: $0" >&2
  exit 2
}
clippy() { "$here/guard.sh" cargo clippy "$@" --locked -- -D warnings; }
log="$(mktemp)"
trap 'rm -f -- "$log"' EXIT
strict_clippy() {
  # Whatever the user's cargo config says of colour and of cargo's warnings.
  CARGO_TERM_COLOR=never CARGO_BUILD_WARNINGS=warn clippy "$@" 2>&1 | tee -- "$log" >&2
  ! grep -qE '^warning: unused (build )?dependency ' "$log" || {
    echo "lint: a dependency no code uses (cargo's warning above); remove it, or, when it is there for a feature or only some builds, name it in the code (use <crate> as _;)" >&2
    return 1
  }
}
"$here/formats.sh" lint
clippy --workspace --all-targets
strict_clippy --workspace --all-targets --all-features
list="$("$here/crates.sh")"
mapfile -t crates <<<"$list"
if ((${#crates[@]} > 1)); then
  for crate in "${crates[@]}"; do
    clippy -p "$crate" --all-targets
    clippy -p "$crate" --all-targets --all-features
  done
fi
meta="$(cargo metadata --format-version 1 --no-deps --offline)" || {
  echo "lint: cargo metadata failed (above)" >&2
  exit 1
}
named="$("$here/cargo-metadata.py" named-targets <<<"$meta")"
while IFS=$'\t' read -ra args; do
  ((${#args[@]} == 0)) || clippy "${args[@]}" </dev/null
done <<<"$named"
[[ -f fuzz/Cargo.toml ]] || exit 0
# Nothing else builds cargo-fuzz's workspace, so its Cargo.lock falls
# behind a version raise.
metadata=(cargo metadata --format-version 1 --manifest-path fuzz/Cargo.toml --locked)
"${metadata[@]}" --offline >/dev/null 2>&1 || "${metadata[@]}" >/dev/null || {
  echo "lint: fuzz/Cargo.lock is out of date or missing, or cargo failed (above); if out of date, with no dev-link active, run 'cargo metadata --format-version 1 --manifest-path fuzz/Cargo.toml >/dev/null' and commit it" >&2
  exit 1
}
strict_clippy --manifest-path fuzz/Cargo.toml --all-targets
