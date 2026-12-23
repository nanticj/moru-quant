#!/usr/bin/env bash
# docs/rules.md: no crate from outside the workspace but moru-types, under
# every feature set, dev-dependencies included (`just deps` allows what
# scripts/allowed-deps.txt lists and does not look at dev-dependencies). Only
# path crates at crates/<name> count as internal. Run by `just verify-local`
# from the repository root.
set -euo pipefail
# The one crate from outside the workspace (docs/rules.md).
member="moru-types"
listed="$(awk '!/^[[:space:]]*(#|$)/ { $1 = $1; print }' scripts/allowed-deps.txt)"
if [[ "$listed" != "$member default" ]]; then
  printf 'verify-local: scripts/allowed-deps.txt must list only "%s  default" (docs/rules.md), got:\n%s\n' \
    "$member" "$listed" >&2
  exit 1
fi
# Symlinks resolved, as cargo prints its paths.
root="$(pwd -P)"
tree="$(.moru/scripts/guard.sh cargo tree --workspace --all-features -e normal,build,dev \
  --target all --prefix none --format '{p}' --locked)"
external=""
while IFS= read -r line; do
  [[ -n "$line" ]] || continue
  crate="${line% (\*)}"
  path="${crate#* (}"
  path="${path%)}"
  name="${path#"$root/crates/"}"
  [[ "${crate%% *}" != "$member" ]] || continue
  if [[ "$crate" != *" ("*")" || "$name" == "$path" || -z "$name" || "$name" == */* ]]; then
    external+="$line"$'\n'
  fi
done <<<"$tree"
if [[ -n "$external" ]]; then
  printf 'verify-local: crates from outside the workspace (docs/rules.md allows only %s):\n%s' "$member" "$external" >&2
  exit 1
fi
echo "verify-local: ok (no crate from outside the workspace but $member, dev-dependencies included)"
