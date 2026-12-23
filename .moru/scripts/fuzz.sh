#!/usr/bin/env bash
# Fuzzing with cargo-fuzz on stable, no sanitizer; targets in fuzz/
# (.moru/rules/rust.md#testing).
#
#   .moru/scripts/fuzz.sh run <target> <seconds>   fuzz for a bounded time
#                                                  (just fuzz)
#   .moru/scripts/fuzz.sh all <seconds>            each target in turn, every
#                                                  one also after another
#                                                  failed, then one result
#                                                  line each (just fuzz-all)
#   .moru/scripts/fuzz.sh repro <target> <file> [<typed>]
#                                                  re-run one input once
#                                                  (just fuzz-repro, which
#                                                  passes the path resolved
#                                                  and as the user typed it,
#                                                  for the error message)
#
# A directory is refused as the input, since libFuzzer would fuzz it as a
# corpus without a time limit.
set -euo pipefail
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
recipe=fuzz
case "${1:-}:$#" in
  run:3) ;;
  all:2) recipe=fuzz-all ;;
  repro:3 | repro:4) recipe=fuzz-repro ;;
  *)
    echo "usage: $0 run <target> <seconds> | all <seconds> | repro <target> <file> [<typed>]" >&2
    exit 2
    ;;
esac
[[ -f fuzz/Cargo.toml ]] || {
  echo "$recipe: no fuzz/Cargo.toml: this repository has no fuzz targets" >&2
  exit 2
}
if [[ "$1" != repro && ! "${!#}" =~ ^[1-9][0-9]{0,8}$ ]]; then
  echo "$recipe: seconds must be a positive integer, got '${!#}'" >&2
  exit 2
fi
if [[ "$1" == all ]]; then
  "$here/gate-tool.sh" cargo-fuzz
  targets="$(cargo fuzz list)"
  [[ -n "$targets" ]] || {
    echo "fuzz-all: fuzz/Cargo.toml has no fuzz target" >&2
    exit 2
  }
  # The interrupted command can exit as if it had only failed, and the loop would
  # go on to the next one.
  trap 'echo "interrupted" >&2; exit 130' INT TERM HUP
  results=() status=0
  while read -r target <&3; do
    rc=0
    "$0" run "$target" "$2" || rc=$?
    if ((rc == 0)); then
      results+=("$target: ok")
    else
      results+=("$target: FAILED (exit $rc)")
      status=1
    fi
  done 3<<<"$targets"
  printf 'fuzz-all: %s\n' "${results[@]}"
  exit "$status"
fi
if [[ "$1" == run ]]; then
  input=(-- "-max_total_time=$3")
else
  typed="${4:-$3}"
  [[ -f "$3" ]] || {
    resolved=""
    [[ "$typed" == "$3" ]] || resolved=", read as '$3'"
    echo "fuzz-repro: no file '$typed'$resolved (artifacts are under fuzz/artifacts/$2/)" >&2
    exit 2
  }
  input=("$3")
fi
"$here/gate-tool.sh" cargo-fuzz
exec "$here/guard.sh" cargo fuzz run --sanitizer none "$2" "${input[@]}"
