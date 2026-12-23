#!/usr/bin/env bash
# Print the path of a git configuration file that holds only the user-level
# settings of the supported setup (.moru/rules/README.md#supported-setup), for
# GIT_CONFIG_GLOBAL in moru's recipes and hooks (moru-common.just,
# git-user.sh), so a user-level setting outside it cannot change what a
# check reads; the repository's own configuration is not touched.
#
#     .moru/scripts/git-shield.sh
#
# The settings are copied from the user's own user-level configuration: the
# file MORU_USER_GIT_CONFIG_GLOBAL names, which the outermost run sets to the
# caller's GIT_CONFIG_GLOBAL (empty: git's default files, `~/.gitconfig` and
# the XDG one, both, as git reads them), else GIT_CONFIG_GLOBAL, else git's
# default files; with its include and includeIf directives followed, in the
# current directory (a recipe that works in another repository keeps this
# one's). The file, mode 600 since it holds credential settings, is named by
# its content under the moru cache directory and replaced on every run by an
# atomic rename, so concurrent runs and repositories whose includeIf sets
# another identity never read a half-written or another's file; one a `git config
# --global` run inside a recipe changes (it writes this file) is read until the
# next run writes it again. Older files, and the work directory of a run that
# was killed, stay until removed by hand. A file for GIT_CONFIG_GLOBAL, not
# GIT_CONFIG_COUNT entries: those take precedence over the repository's own
# configuration, which keeps its level. Only git's configuration is narrowed:
# git's location variables must stay inside a hook (GIT_INDEX_FILE names a
# partial commit's index), and each script sets its own locale. Bash, not Python: `just setup`
# runs it too, before uv may have the Python moru's scripts need. Exit 2 when
# git cannot read the configuration or the file cannot be written.
set -euo pipefail
. "$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/moru-conf.sh"

# The user-level keys .moru/rules/README.md#supported-setup lists, as
# `git config --get-regexp` prints them (section and key lowercased).
kept='^(user\.|gpg\.|credential\.|(commit|tag)\.gpgsign$|pull\.rebase$|safe\.directory$|init\.defaultbranch$)'

fail() {
  echo "git-shield: $1" >&2
  exit 2
}

[[ $# -eq 0 ]] || fail "takes no arguments"
own="${MORU_USER_GIT_CONFIG_GLOBAL-${GIT_CONFIG_GLOBAL-}}"
dir="$(xdg_home XDG_CACHE_HOME .cache)/moru/git" || exit 2
# The work files are in the cache directory, not under TMPDIR, which a hook's
# caller may not have (the checks use no temporary directory: check-private.sh).
if ! mkdir -p -- "$dir" || ! work="$(mktemp -d -p "$dir" .work-XXXXXX)"; then
  fail "cannot write in $dir"
fi
trap 'rm -rf -- "$work"' EXIT
# Listed by scope: `git config --global` reads only one of the default files
# when both exist. git config's exit 1 means no setting at all.
list=(git config --includes --show-scope -z --get-regexp .)
rc=0
if [[ -n "$own" ]]; then
  GIT_CONFIG_GLOBAL="$own" "${list[@]}" >"$work/all" 2>"$work/err" || rc=$?
else
  (unset GIT_CONFIG_GLOBAL && "${list[@]}") >"$work/all" 2>"$work/err" || rc=$?
fi
[[ $rc -le 1 ]] || fail "cannot read the user's git configuration: $(head -c 300 "$work/err")"
: >"$work/config"
while IFS= read -r -d '' scope && IFS= read -r -d '' entry; do
  [[ "$scope" == global ]] || continue
  key="${entry%%$'\n'*}"
  shopt -s nocasematch
  [[ "$key" =~ $kept ]] || {
    shopt -u nocasematch
    continue
  }
  shopt -u nocasematch
  # A key written with no `=` is a boolean true, which -z prints with no
  # newline; an empty value would be false.
  if [[ "$entry" == *$'\n'* ]]; then value="${entry#*$'\n'}"; else value=true; fi
  # git writes the value with its own quoting, each entry in a section of its
  # own, so the order across sections stays git's (a later `credential.helper`
  # after an empty one that resets the list).
  : >"$work/entry"
  GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null git config --file "$work/entry" --add "$key" "$value" \
    || fail "cannot copy the setting $key"
  cat -- "$work/entry" >>"$work/config" || fail "cannot write in $work"
done <"$work/all"
sum="$(sha256sum <"$work/config")"
target="$dir/config-${sum:0:16}"
# No `--` before an absolute path: GNU chmod under POSIXLY_CORRECT takes the
# first operand (the mode) as the end of its options, and then `--` as a file.
if ! { chmod 600 "$work/config" && mv -f -- "$work/config" "$target"; }; then
  fail "cannot write $target"
fi
echo "$target"
