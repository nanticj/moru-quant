#!/usr/bin/env bash
# The workspace builds on its MSRV, `rust-version` in Cargo.toml, written
# `<major>.<minor>` (just msrv; .moru/rules/versioning.md#msrv): installs
# that toolchain, then checks with it.
#
#   .moru/scripts/msrv.sh
#
# Only the spaced form `rust-version = "x.y"` is read, by sed rather than a
# TOML parser; another spelling (`rust-version="x.y"`) is refused with the
# message below, which names the form to write.
set -euo pipefail
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
(($# == 0)) || {
  echo "usage: $0" >&2
  exit 2
}
line="$(sed -nE 's/^rust-version = "([^"]*)"[[:space:]]*(#.*)?$/\1/p' Cargo.toml | head -n1)"
[[ -n "$line" ]] || {
  echo "msrv: no 'rust-version = \"<major>.<minor>\"' line in Cargo.toml" >&2
  exit 2
}
[[ "$line" =~ ^[0-9]+\.[0-9]+$ ]] || {
  echo "msrv: rust-version is '$line'; write it as \"<major>.<minor>\", the newest stable when it was set (.moru/rules/versioning.md#msrv)" >&2
  exit 2
}
rustup toolchain install --no-self-update "$line" --profile minimal
"$here/guard.sh" cargo +"$line" check --workspace --all-features --locked
