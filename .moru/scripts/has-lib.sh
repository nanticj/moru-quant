#!/usr/bin/env bash
# Whether the workspace has a library target cargo can run a step on.
# cargo refuses `--lib` and `--doc` without one ("no library targets
# found"), as in a private repository whose only crate is a binary, so
# `just test` and min-versions.sh leave those steps out then.
#
#     .moru/scripts/has-lib.sh lib|doc
#
# lib: any library crate type; doc: one cargo doctests (lib, rlib,
# proc-macro; not dylib, cdylib or staticlib). Prints `yes` when a
# workspace crate has one, nothing when none has, so a caller takes the
# answer in one assignment (`lib="$(has-lib.sh lib)"`), which stops a
# `set -e` script on a failure; exit 2 when cargo metadata fails or the
# arguments are not one of these.
set -euo pipefail
if [[ $# != 1 || ("$1" != lib && "$1" != doc) ]]; then
  echo "has-lib: usage: has-lib.sh lib|doc" >&2
  exit 2
fi
meta="$(cargo metadata --format-version 1 --no-deps --offline)" || {
  echo "has-lib: cargo metadata failed" >&2
  exit 2
}
"$(dirname -- "${BASH_SOURCE[0]}")/cargo-metadata.py" has-target "$1" <<<"$meta"
