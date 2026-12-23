#!/usr/bin/env bash
# Mutation testing with every feature on, as `just test` runs the tests
# (.moru/rules/rust.md#testing): all of `just mutants`, or one part of it
# (mutants-parts.sh). A timed-out mutant counts as caught. The arguments
# scope the run (`--file crates/x/src/y.rs`); a run with arguments that
# finds no mutant fails when its arguments, a shard (`--shard k/n`) left
# aside, filter out mutants the repository has (cargo-mutants --list, which
# builds nothing, tells), as cargo-mutants reads a --file glob from the
# repository's root, not from the directory just runs in, and passes when
# none matches; an empty shard, a repository with no mutants yet, and a run
# that writes no list of mutants (`--in-diff` with a diff that holds none,
# `--list`) pass.
#
#   .moru/scripts/mutants.sh [<cargo-mutants arguments>...]
#
# --output . keeps mutants.out at the root, its default place, over
# CARGO_MUTANTS_OUTPUT and the config file: missed.txt is this run's.
# cargo-mutants builds a copy in guard's TMPDIR, where a local checkout
# beside the repository is linked first (check-lock.py --link). The copy
# leaves out what matches .gitignore (fuzz/target/, .local/, mutants.out/),
# so it stays small. It builds in its own target/, whatever the caller's
# CARGO_TARGET_DIR: a mutant's build left in a shared one is taken by the next
# `just test` for the unchanged code's (one set as `build.target-dir` in a
# cargo config file still is shared).
# A file tracked despite .gitignore (`git add -f`) is left out of the copy
# too, and a baseline build that needs it fails naming it (un-ignore it). A
# caller's -o is refused by cargo-mutants (--output twice).
# cargo-mutants' own timeout is kept, even for a short baseline: a lower one
# could count a slow missed mutant as caught
# (`just mutants --timeout <seconds>` sets one per run).
set -uo pipefail
rm -f mutants.out/mutants.json
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
"$here/gate-tool.sh" cargo-mutants || exit
# shellcheck disable=SC2016 # expanded by the inner bash, under guard
"$here/guard.sh" bash -c 'unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR; "$0" --link "${TMPDIR:-/tmp}" && exec cargo mutants "$@"' \
  "$here/check-lock.py" --all-features --gitignore true --output . "$@"
rc=$?
# mutants.json lists every mutant found, `[]` when there are none; it was
# removed before the run, so an earlier run's list is never read. Any
# argument but a shard may filter, however cargo-mutants spells its filters
# (options, aliases, clusters), so the run is listed again without them.
none() { [[ "$(tr -d '[:space:]')" == "[]" ]]; }
if ((rc == 0 && $# > 0)) && [[ -f mutants.out/mutants.json ]] && none <mutants.out/mutants.json; then
  arguments="$*" unsharded=()
  while (($#)); do
    case "$1" in
      --shard) shift ;;
      --shard=*) ;;
      *) unsharded+=("$1") ;;
    esac
    shift
  done
  listed() { cargo mutants --list --json --all-features "$@"; }
  if ((${#unsharded[@]})); then
    if ! scoped="$(listed "${unsharded[@]}")" || ! all="$(listed)"; then
      echo "mutants: no mutant found for the arguments ($arguments), and 'cargo mutants --list' failed (above), so whether they filter out the repository's mutants is unknown" >&2
      exit 1
    fi
    if none <<<"$scoped" && ! none <<<"$all"; then
      echo "mutants: no mutant found for the arguments ($arguments), though the repository has some: they filtered out every mutant (a --file glob is read from the repository's root, not the directory just runs in)" >&2
      exit 1
    fi
  fi
fi
# cargo-mutants exits 3 when a mutant timed out, ahead of 2 for a missed
# one; a timed-out mutant is caught, so missed.txt decides.
((rc == 3)) || exit "$rc"
if [[ ! -f mutants.out/missed.txt ]]; then
  echo "mutants: cargo-mutants reported timeouts but wrote no mutants.out/missed.txt; cannot tell whether a mutant was missed" >&2
  exit 3
fi
if [[ -s mutants.out/missed.txt ]]; then
  echo "mutants: missed mutants, listed in mutants.out/missed.txt (timeouts, counted as caught, in mutants.out/timeout.txt)" >&2
  exit 2
fi
echo "mutants: no mutant missed; the timed-out ones, listed in mutants.out/timeout.txt, count as caught (.moru/rules/rust.md#testing)" >&2
