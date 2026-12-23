#!/usr/bin/env bash
# The checks of a Rust release (just verify-release;
# .moru/rules/releasing.md#release-procedure): `just verify`, then each
# release gate. Every one runs, also after another failed, so one run shows
# all that is left to fix; the last lines give each one's result, and the
# exit code is 1 when any failed. Each recipe takes its own turn in guard's
# queue. A gate moru.conf turns off is named as skipped and not run (`just
# mutants` still runs when asked for itself), and so is `just
# semver` in a private repository, which publishes no crate
# (.moru/rules/README.md#using-moru-elsewhere); in a public one it says itself
# when no crate is on crates.io yet, before the first publish, and passes.
set -uo pipefail
(($# == 0)) || {
  echo "usage: $0" >&2
  exit 2
}
# shellcheck source=moru-conf.sh
source "$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/moru-conf.sh"
moru_conf "$PWD"
# The interrupted command can exit as if it had only failed, and the loop would
# go on to the next one.
trap 'echo "interrupted" >&2; exit 130' INT TERM HUP
gates=(verify audit msrv min-versions semver mutants)
results=() status=0
for gate in "${gates[@]}"; do
  if [[ "$gate" == semver && "$conf_visibility" == private ]]; then
    results+=("$gate: skipped (a private repository publishes no crate)")
    continue
  fi
  if [[ -n "${conf_skip[$gate]:-}" ]]; then
    results+=("$gate: skipped (moru.conf)")
    continue
  fi
  echo "verify-release: just $gate" >&2
  rc=0
  just "$gate" || rc=$?
  if ((rc == 0)); then
    results+=("$gate: ok")
  else
    results+=("$gate: FAILED (exit $rc)")
    status=1
  fi
done
printf 'verify-release: %s\n' "${results[@]}"
exit "$status"
