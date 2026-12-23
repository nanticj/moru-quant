#!/usr/bin/env bash
# Before a gate recipe runs a pinned tool (.moru/rules/rust.md#toolchain):
# the copy `cargo <tool>` runs reports the version .moru/scripts/tools.txt
# pins, so the gate decides as it does on every other machine.
#
#   .moru/scripts/gate-tool.sh <tool>     e.g. cargo-deny
#
# Run from the repository root, as the gate runs the tool, so the same copy
# and toolchain answer. Exit 1, naming `just setup` (a binary pin) or
# `just setup-source` (a source build), when the tool is missing or at
# another version; 2 on a usage error or a tool tools.txt does not pin.
set -euo pipefail
tools="$(dirname -- "${BASH_SOURCE[0]}")/tools.txt"
(($# == 1)) || {
  echo "usage: $0 <tool pinned in $tools>" >&2
  exit 2
}
tool="$1" version="" setup=""
# The first line of the tool: every arch line of a binary pins one version
# (moru's scripts/check-copies.py).
while read -r name pinned arch _ <&3 || [[ -n "${name:-}" ]]; do
  [[ "$name" == "$tool" ]] || continue
  version="$pinned" setup="just setup"
  [[ "$arch" != src ]] || setup="just setup-source"
  break
done 3<"$tools"
[[ -n "$version" ]] || {
  echo "gate-tool: $tool is not pinned in $tools" >&2
  exit 2
}
sub="${tool#cargo-}"
out="$(cargo "$sub" --version 2>/dev/null)" || out=""
if [[ "${out##* }" != "$version" ]]; then
  found="cargo $sub is not installed"
  [[ -z "$out" ]] || found="cargo $sub reports '$out'"
  echo "gate-tool: this gate needs $tool $version, pinned in $tools; $found; run '$setup'" >&2
  exit 1
fi
