#!/usr/bin/env bash
# Run a recipe of the repository's own that a git hook runs, if it has one
# (.moru/rules/README.md#using-moru-elsewhere):
#
#   .moru/scripts/local-recipe.sh <hook> <recipe>
#
# The recipe comes from the repository's own justfile (not one in a parent
# directory; named justfile, Justfile or .justfile), which is run in the
# repository's top directory. Exit 1 when the recipe fails, or could not run:
# `just` (a machine prerequisite) is not on PATH, or the justfile does not
# parse, and the justfile's own text shows the recipe. A recipe from an
# imported file or module, or whose parameter default holds a `:`, is not
# seen there, and a warning says that the recipe, if any, was not run. On
# push, a justfile `just` cannot parse is refused in any case; a commit may
# hold one, such as a new repository's before the sync that brings the file
# it imports (scripts/new-member.sh in moru).
set -euo pipefail
(($# == 2)) || {
  echo "usage: $0 <hook> <recipe>" >&2
  exit 2
}
hook="$1" recipe="$2"
top="$(git rev-parse --show-toplevel)"
justfile=""
for name in justfile Justfile .justfile; do
  [[ -f "$top/$name" ]] && justfile="$top/$name" && break
done
[[ -n "$justfile" ]] || exit 0
run_just=(just --justfile "$justfile" --working-directory "$top")
shown() { grep -qE "^@?$recipe([[:space:]]+[^:]*)?:([^=]|\$)" "$justfile"; }
if ! command -v just >/dev/null; then
  if shown; then
    echo "$hook: the repository's justfile has a $recipe recipe, but just is not on PATH; install just (.moru/rules/dependencies.md#development-tools) to run it" >&2
    exit 1
  fi
  echo "$hook: warning: just is not installed; the repository's $recipe recipe, if any, was not run" >&2
elif ! "${run_just[@]}" --summary >/dev/null 2>&1; then
  if [[ "$hook" == pre-push ]] || shown; then
    echo "$hook: the repository's justfile does not parse ('just --summary'); its $recipe recipe could not be run" >&2
    exit 1
  fi
  echo "$hook: warning: the repository's justfile does not parse ('just --summary'); its $recipe recipe, if any, was not run" >&2
# --show also finds a [private] recipe.
elif "${run_just[@]}" --show "$recipe" >/dev/null 2>&1; then
  "${run_just[@]}" "$recipe" || {
    echo "$hook: the repository's 'just $recipe' failed" >&2
    exit 1
  }
fi
