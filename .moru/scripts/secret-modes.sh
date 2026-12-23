#!/usr/bin/env bash
# Keep the secrets of a repository that holds secrets on purpose (skip = private
# in moru.conf, .moru/rules/security.md) closed to the group and others (chmod
# go-rwx): the repository's root and its git (common) directory, which hold
# git's own copy of every committed file (objects, index), each file marked
# -text in a .gitattributes, tracked or untracked, and each directory above such
# a file. Git records no mode but the executable bit, so a clone, checkout,
# merge or rebase writes files with the umask (commonly 0002: 664, and 775 for a
# directory).
#
#   .moru/scripts/secret-modes.sh [<path in the repository>]
#
# The path defaults to the current directory; the working tree that holds it is
# the root, so a hook run in a new worktree (`git worktree add`) closes that
# worktree. Run by `just verify`, `just setup`, `just hooks` and the
# post-checkout (`git restore` included), post-merge and post-rewrite hooks.
# `git reset`, `git stash`, `git cherry-pick`, `git revert`, `git am`,
# `git checkout-index -f` and a merge or rebase stopped on a conflict run none
# of these hooks; after them run it by hand. It changes modes instead of
# failing: a review's scratch clone has no hooks, and closing only removes
# access.
#
# The root is the working tree git reports (core.worktree included), and it must
# be the user's own, or the script, and with it the post-checkout, post-merge
# and post-rewrite hooks, exits 1 while it is open. Closing it ends any
# group sharing of the repository (core.sharedRepository), as a store of
# secrets wants.
#
# What counts as a secret: a file whose `text` attribute is unset, so the
# `binary` macro counts too; a pattern must match files (`dir/** -text`, not
# `dir -text`). Ignored files are not listed, so a secret kept out of git (a
# gitignored `.env`) is not closed here.
#
# A repository without skip = private is left as it is. Prints how many paths
# it closed, and by name only one it could not (the names of secret files
# stay out of a terminal or a session's context); never what a file holds,
# and nothing when no mode changes; a path
# that resolves outside the repository (a symbolic link, or one in a directory
# above it) is skipped. chmod follows a link it is given, so someone who can
# write a directory in the tree could swap a checked path for a link before the
# chmod; that only closes a file of the user's own. Paths go through `xargs -0`,
# so any name and any number of files work. Exit 1 if a listed path cannot be
# read or closed, 2 if the repository or its files cannot be listed or resolved;
# a secret under a directory the owner cannot read is not listed (git warns),
# and stays closed with the root. A post-checkout hook's status is git's, so
# then `git checkout` or `git switch` exits 1 although the checkout is done.
#
# chmod's own errors are not shown: the message names the possible causes.
# A path gone before the first look is reported before the others. A
# relative GIT_DIR with a path argument fails as not a repository (the
# hooks pass no path; otherwise use an absolute GIT_DIR). A run that changes
# nothing takes seconds for tens of thousands of secret files: one look at
# each, once per checkout, merge or rebase.
set -uo pipefail
[[ $# -le 1 ]] || {
  echo "usage: ${0##*/} [path]" >&2
  exit 2
}
unset CDPATH
unset GIT_LITERAL_PATHSPECS GIT_GLOB_PATHSPECS GIT_NOGLOB_PATHSPECS GIT_ICASE_PATHSPECS
start="${1:-.}"
[[ -d "$start" ]] || start="$(dirname -- "$start")"
root="$(git -C "$start" rev-parse --show-toplevel)" || {
  echo "secret-modes: ${1:-.} is not in a git working tree; run it from the repository or name a path in it" >&2
  exit 2
}
# shellcheck source=moru-conf.sh
source "$(dirname "${BASH_SOURCE[0]}")/moru-conf.sh"
moru_conf "$root"
[[ -n "${conf_skip[private]:-}" ]] || exit 0
real_root="$(realpath -e -- "$root")" || exit 2
git_dir="$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)" || exit 2
git_dir="$(realpath -e -- "$git_dir")" || exit 2

listing="$(mktemp)"
trap 'rm -f "$listing"' EXIT
if ! git -C "$root" ls-files -z --cached --others --exclude-standard \
  | git -C "$root" check-attr -z --stdin text >"$listing"; then
  echo "secret-modes: cannot list the repository's files with git" >&2
  exit 2
fi

# shown <path>: the path as printed, in name (escaped when it holds a
# control character such as a newline).
shown() { if [[ "$1" == *[[:cntrl:]]* ]]; then printf -v name %q "$1"; else name="$1"; fi; }

# Candidates relative to the root: the -text files (NUL-separated triples:
# path, attribute, value; a conflicted file is listed once per stage) and
# the directories above them, each once.
rel=()
declare -A seen=()
while IFS= read -r -d '' f && IFS= read -r -d '' _ && IFS= read -r -d '' value; do
  [[ "$value" == unset && -f "$root/$f" && -z "${seen[$f]:-}" ]] || continue
  seen[$f]=1
  rel+=("$f")
  d="$f"
  while [[ "$d" == */* ]]; do
    d="${d%/*}"
    [[ -z "${seen[$d]:-}" ]] || break
    seen[$d]=1
    rel+=("$d")
  done
done <"$listing"

# The root, the git directory (also when it is inside the root, so it stays
# closed if something reopens the root), and the candidates that resolve to
# themselves under the root (realpath through xargs: few processes, no
# argument-length limit).
targets=("$real_root")
[[ "$git_dir" == "$real_root" ]] || targets+=("$git_dir")
if ((${#rel[@]})); then
  mapfile -d '' resolved < <(cd "$real_root" && printf './%s\0' "${rel[@]}" | xargs -0 realpath -z -m --)
  if ((${#resolved[@]} != ${#rel[@]})); then
    echo "secret-modes: cannot resolve the secret paths" >&2
    exit 2
  fi
  for i in "${!rel[@]}"; do
    [[ "${resolved[$i]}" == "$real_root/${rel[$i]}" && "${resolved[$i]}" != "$git_dir" ]] \
      && targets+=("${resolved[$i]}")
  done
fi

# label <path>: the path as printed, in name.
label() {
  case "$1" in
    "$real_root") name="the repository root" ;;
    "$git_dir") name="the git directory" ;;
    *) shown "${1#"$real_root/"}" ;;
  esac
}
# modes_of <path>...: each path's mode into the array named by $1, keyed by
# path; a path stat cannot read (it vanished, or a directory above it
# changed) is left out, and named by the caller.
modes_of() {
  local -n into="$1"
  local mode p
  shift
  while IFS= read -r -d '' mode && IFS= read -r -d '' p; do
    # shellcheck disable=SC2034  # a nameref: this writes the caller's array
    into["$p"]="$mode"
  done < <(printf '%s\0' "$@" | xargs -0 stat --printf '%a\0%n\0' -- 2>/dev/null)
}
gone() { # <path>
  label "$1"
  echo "secret-modes: $name: vanished or unreadable during the run; run it again" >&2
  status=1
}

# The open ones (stat never follows a link it is given), closed with one
# chmod whose errors the second look reports per path.
status=0 closed=0
declare -A before=() after=()
modes_of before "${targets[@]}"
open=()
for p in "${targets[@]}"; do
  if [[ -z "${before[$p]:-}" ]]; then
    gone "$p"
  elif ((8#${before[$p]} & 8#077)); then
    open+=("$p")
  fi
done
((${#open[@]})) || exit "$status"
# The paths are absolute, so no `--`, which GNU chmod under POSIXLY_CORRECT
# takes for a file once the mode has ended its options (git-shield.sh).
printf '%s\0' "${open[@]}" | xargs -0 chmod go-rwx 2>/dev/null
modes_of after "${open[@]}"
for p in "${open[@]}"; do
  now="${after[$p]:-}"
  label "$p"
  if [[ -z "$now" ]]; then
    gone "$p"
  elif ((8#$now & 8#077)); then
    echo "secret-modes: $name: cannot remove the group and other permissions (mode ${before[$p]}); check its owner and that its file system is writable, then run 'chmod go-rwx' on it" >&2
    status=1
  else
    closed=$((closed + 1))
  fi
done
((closed == 0)) || echo "secret-modes: closed $closed path(s) to the group and others (the repository root and the git directory count as paths)"
exit "$status"
