#!/usr/bin/env bash
# Mutation testing (just mutants). A run of the whole repository, without
# arguments, of more than PART mutants is split into cargo-mutants shards,
# each a run of mutants.sh and so a turn of its own in guard's queue: the
# user's other guarded runs wait for one part, not for hours. Any argument
# makes it one run of mutants.sh, since an option can mean something else per
# part (--iterate leaves out what an earlier part caught) or be read only
# once (--in-diff from a pipe).
#
#   .moru/scripts/mutants-parts.sh [<cargo-mutants arguments>...]
#
# Every part runs, also after one with missed mutants. The lists of the
# parts are joined in mutants.out.parts/, which a run that stops early
# leaves there, and copied into mutants.out/ at the end, whose other files
# are the last part's. Each part copies the working tree when its turn
# comes, so a change to the tree before the last one ends stops the run: its
# parts may have tested different code (unseen: an uncommitted change inside
# a submodule, and one to a file marked assume-unchanged or skip-worktree).
# A part that could not run (a failing baseline, a wait in the queue that
# timed out) stops it too.
#
# skip = mutants in moru.conf leaves the gate out of verify-release only: a run
# asked for here still runs (.moru/rules/rust.md#testing).
#
# One run at a time in a tree, split or not, waiting for its turn included: a
# second one would replace the lists of the first, so it is refused.
set -uo pipefail
# About 15 minutes at four or five seconds a mutant; each part also builds
# the unmutated tree once, which smaller parts would repeat more often.
PART=200
LISTS=(missed caught timeout unviable)
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# The runs do not inherit the lock (8>&-): a process one leaves behind would
# hold it.
exec 8>>mutants.out.lock || exit 1
flock -n 8 || {
  echo "mutants: another mutation run of this directory has not ended (it may be waiting in guard's queue); wait for it, or use another worktree" >&2
  exit 1
}
if (($#)); then
  "$here/mutants.sh" "$@" 8>&-
  exit
fi
# A listing that fails leaves the reason to the run, which fails the same way.
count="$(cargo mutants --list --all-features 2>/dev/null | wc -l)" || count=0
if ((count <= PART)); then
  "$here/mutants.sh" 8>&-
  exit
fi
parts=$(((count + PART - 1) / PART))
joined=mutants.out.parts
rm -rf "$joined"
mkdir -p "$joined/objects" || exit 1
for list in "${LISTS[@]}"; do : >"$joined/$list.txt"; done

# The working tree as git would commit it, untracked files included, through
# an index and an object store of its own: the repository's .git keeps no copy
# of an untracked file.
tree() (
  objects="$(realpath -- "$(git rev-parse --git-path objects)")" \
    && cp -- "$(git rev-parse --git-path index)" "$joined/index" || exit
  export GIT_INDEX_FILE="$PWD/$joined/index" GIT_OBJECT_DIRECTORY="$PWD/$joined/objects"
  export GIT_ALTERNATE_OBJECT_DIRECTORIES="$objects"
  git -c advice.addEmbeddedRepo=false add -A && git write-tree
)
so_far() {
  echo "mutants: $(wc -l <"$joined/missed.txt") missed in the parts before it, listed in $joined/missed.txt" >&2
}
# cargo-mutants can exit on an interrupt as if it had only failed.
trap 'echo "mutants: interrupted" >&2; so_far; exit 130' INT TERM HUP
start="$(tree)" || {
  echo "mutants: git cannot read the working tree (above), so a change during the run would go unseen; nothing was run" >&2
  exit 1
}
for ((k = 0; k < parts; k++)); do
  echo "mutants: part $((k + 1)) of $parts (--shard $k/$parts; $count mutants)" >&2
  rc=0
  "$here/mutants.sh" --shard "$k/$parts" 8>&- || rc=$?
  # 2 with a list of this part's: mutants were missed (mutants.sh removes
  # mutants.json first). guard exits 2 too, when it refuses to start.
  if ((rc != 0)) && ! { ((rc == 2)) && [[ -f mutants.out/mutants.json && -s mutants.out/missed.txt ]]; }; then
    echo "mutants: part $((k + 1)) of $parts did not finish (exit $rc, above). While the tree is unchanged, 'just mutants --shard $k/$parts' and the shards after it test the rest; after a change, run it all again" >&2
    so_far
    exit "$rc"
  fi
  if [[ "$(tree)" != "$start" ]]; then
    echo "mutants: the working tree changed while part $((k + 1)) of $parts ran, so the parts may have tested different code; run it again and leave the tree alone until it ends (work in another worktree)" >&2
    exit 1
  fi
  for list in "${LISTS[@]}"; do
    [[ ! -f "mutants.out/$list.txt" ]] || cat "mutants.out/$list.txt" >>"$joined/$list.txt"
  done
done
for list in "${LISTS[@]}"; do cp "$joined/$list.txt" "mutants.out/$list.txt"; done
rm -rf "$joined"
if [[ -s mutants.out/missed.txt ]]; then
  echo "mutants: $(wc -l <mutants.out/missed.txt) of $count mutants missed, listed in mutants.out/missed.txt" >&2
  exit 2
fi
echo "mutants: none of $count mutants missed, in $parts parts" >&2
