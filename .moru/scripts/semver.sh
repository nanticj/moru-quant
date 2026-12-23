#!/usr/bin/env bash
# Public-API compatibility of each crate the workspace publishes against
# its newest version on crates.io (just semver: a release gate in a public
# repository, .moru/rules/testing.md, *Two tiers*, and again before a
# publish, .moru/rules/releasing.md#distribution). A crate crates.io does not
# list yet is its first publish: it has no version to compare against, so
# it is named and left out, and the others are checked as usual.
#
#   .moru/scripts/semver.sh
#
# The crates.io index is asked over HTTPS, each request bounded
# (.moru/rules/principles.md); an answer other than found or not found
# stops the check, so a crate is never left out because the network
# failed. A crate the index lists whose versions are all
# yanked counts as published, and cargo-semver-checks then says it finds
# no version to compare against. A crate whose `publish` list names only
# another registry is not one the workspace publishes here (moru publishes
# to crates.io only: .moru/rules/releasing.md#distribution): with no other
# crate to publish, the run says the workspace publishes no library crate;
# with one on crates.io, cargo-semver-checks, run on the whole workspace,
# looks for it there too and fails naming it.
set -euo pipefail
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
(($# == 0)) || {
  echo "usage: $0" >&2
  exit 2
}
INDEX=https://index.crates.io

# index_path <crate>: where the crates.io index keeps a crate's file (the
# Cargo Book, *Registry index*, *Index files*).
index_path() {
  local name="${1,,}"
  case "${#name}" in
    1 | 2) echo "${#name}/$name" ;;
    3) echo "3/${name:0:1}/$name" ;;
    *) echo "${name:0:2}/${name:2:2}/$name" ;;
  esac
}

meta="$(cargo metadata --format-version 1 --no-deps --offline)" || {
  echo "semver: cargo metadata failed (above)" >&2
  exit 2
}
list="$("$here/cargo-metadata.py" published-libs <<<"$meta")" || exit 2
if [[ -z "$list" ]]; then
  echo "semver: the workspace publishes no library crate; nothing to compare"
  exit 0
fi
mapfile -t crates <<<"$list"
exclude=()
compared=0
for crate in "${crates[@]}"; do
  code="$(curl --proto '=https' --tlsv1.2 -sS --connect-timeout 30 --max-time 60 \
    -o /dev/null -w '%{http_code}' "$INDEX/$(index_path "$crate")")" || code="${code:-000}"
  case "$code" in
    200) compared=$((compared + 1)) ;;
    404)
      echo "semver: $crate: not on crates.io yet, its first publish: no earlier version to compare against, left out"
      exclude+=(--exclude "$crate")
      ;;
    *)
      echo "semver: cannot tell whether $crate is on crates.io (the index answered '$code'); run it again once $INDEX can be reached" >&2
      exit 1
      ;;
  esac
done
if ((compared == 0)); then
  echo "semver: no crate of the workspace is on crates.io yet; nothing to compare"
  exit 0
fi
"$here/guard.sh" cargo semver-checks --workspace "${exclude[@]}"
