#!/usr/bin/env bash
# The workspace's crates, one `<name>@<version>` per line, sorted (the name
# alone is ambiguous to `cargo -p` when a crate's dependencies hold another
# version of it). test.sh builds each on its own, and lint.sh when there is
# more than one: a workspace build merges the
# features every crate asks for of a dependency, so a crate that uses a
# feature it does not ask for builds there and fails alone, as its users
# and `cargo publish` build it (.moru/rules/rust.md#code).
#
#     .moru/scripts/crates.sh
set -euo pipefail
[[ $# -eq 0 ]] || {
  echo "usage: ${0##*/} (takes no arguments)" >&2
  exit 2
}
# `{p}` prints `name vX.Y.Z (/path)`; --depth 0 only the workspace's own.
cargo tree --workspace --locked --depth 0 --prefix none --format '{p}' | awk 'NF { print $1 "@" substr($2, 2) }' | sort -u
