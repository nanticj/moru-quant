#!/usr/bin/env bash
# Block personal, sensitive and secret data from a repository.
#
#   .moru/scripts/check-private.sh [MODE]
#   (none)          tracked files: paths and text contents (verify)
#   --staged        staged paths and added lines (pre-commit, pre-merge-commit)
#   --message FILE  a commit message, up to a scissors line and without
#                   comment lines, and the author / committer identities
#                   (commit-msg)
#   --commits ARGS  commits from `git rev-list ARGS`: the raw commit object,
#                   paths and added lines (pre-push); the first ARG is the
#                   tip whose moru.conf applies
#   --unpushed      the same for the local commits of HEAD, main and
#                   develop no remote holds (verify; unpushed.sh)
#   --tag OBJECT    an annotated tag's message and tagger, and those of the
#                   tags it points at (pre-push)
#
# Built-in patterns (private-patterns.sh; what they miss, and refuse by
# design: its header) catch secrets, absolute home paths,
# session links, Korean resident and alien registration numbers and any
# e-mail address outside the allow-list. Machine-local terms (private
# project names, real e-mail addresses, …) come from private-terms.txt in
# the moru config directory (moru-conf.sh, xdg_home), one extended regex
# per line, matched in any case and per character (UTF-8) (spaces at either
# end ignored; a line starting with `#` is a comment, so a term starting
# with one is written `\#`); the file itself is never
# committed. The hook modes run on a machine that commits and pushes, so
# they fail when that file is missing (an empty file states that there are
# none); the file scan and --unpushed use it when present. An unreadable
# file or an invalid regex fails every mode.
#
# A finding names where it is (a file and line, a path by its position, a
# commit or tag) and which pattern matched, never the text it matched, so
# the report does not copy a secret into a terminal or log; a file name, a
# moru.conf line and a private term (its own pattern) are shown as written.
#
# The file scan skips binary files (`grep -I`): names in image or PDF metadata
# are checked in review. The diff modes (--staged, --commits, --unpushed) scan
# every added line as text with NUL bytes dropped, binary files included, for
# every pattern but the e-mail one: compressed data matches that by chance
# (about 10% per MB). Binary is git's own test on the content, a NUL
# byte in the first 8000 bytes of the file as added (UTF-16 text included);
# git attributes never change what the hooks see. A file that starts
# with a UTF-16 byte-order mark is refused (convert it to UTF-8): its
# non-ASCII text could not be matched. So is a commit or tag object
# (message and identities) that is not valid UTF-8
# (.moru/rules/language.md), the identity the commit-msg hook is given
# included, and one whose object records an encoding other than UTF-8
# (i18n.commitEncoding), since the terms are matched against its raw
# bytes; --message refuses a message while i18n.commitEncoding names
# another encoding, in which git would record it. A git, grep or sort
# command that fails, or a work file that cannot be written, stops the
# check (exit 2): what it should have found would pass.
#
# A private repository that holds secrets on purpose (a store of
# credentials) sets `skip = private` in its moru.conf: file paths and
# contents (the file scan, --staged, and the diffs of --commits) are then
# not scanned; commit and tag messages and identities still are.
# Memory grows with the lines scanned (a label per line, about 110 MB per
# million): only a first push of a very large history reaches it. A private term is matched
# byte for byte as written: text stored escaped (JSON `\uXXXX`), decomposed
# (NFD, as macOS writes file names) or in another encoding (EUC-KR) matches
# only a term written in that form, so add each form needed as a term of
# its own. A merge of pulled commits is scanned for what it brings in, so
# content pushed from another machine that matches one of this machine's
# terms refuses the merge (rebase, or remove the term there).
set -uo pipefail
# The objects scanned must be those named, not a refs/replace/ substitute.
export GIT_NO_REPLACE_OBJECTS=1
# Byte-order collation: `sort` must not depend on the caller's locale.
export LC_ALL=C
# File names are matched as written: a leading `:` is not pathspec magic.
export GIT_LITERAL_PATHSPECS=1
# Extra context lines would shift the line numbers findings name.
unset GIT_DIFF_OPTS

root="$(git rev-parse --show-toplevel)" || exit 2
# shellcheck source=moru-conf.sh
source "$(dirname "${BASH_SOURCE[0]}")/moru-conf.sh"
terms_file="$(xdg_home XDG_CONFIG_HOME .config)/moru/private-terms.txt" || exit 2

# shellcheck source=private-patterns.sh
source "$(dirname "${BASH_SOURCE[0]}")/private-patterns.sh"
# shellcheck source=commit-message.sh
source "$(dirname "${BASH_SOURCE[0]}")/commit-message.sh"

# Terms and paths are matched per character (a term written for Korean text
# must match it), whatever the caller's locale.
u8grep() { LC_ALL=C.UTF-8 grep "$@"; }

mode="${1:-}"
# An argument after a mode that takes none would be a scope the scan does
# not apply.
if [[ ("$mode" == "" && $# -gt 0) || ("$mode" == --staged && $# -ne 1) ]]; then
  echo "usage: $0 [--staged | --unpushed | --commits ARGS | --tag OBJECT | --message FILE] (no further argument after [--staged]; got: $*)" >&2
  exit 2
fi
private_terms=()
if [[ "$mode" == --unpushed ]]; then
  (($# == 1)) || { echo "usage: $0 --unpushed" >&2 && exit 2; }
  # shellcheck source=unpushed.sh
  source "$(dirname "${BASH_SOURCE[0]}")/unpushed.sh"
  unpushed_revs || exit 2
  ((${#unpushed[@]})) || {
    echo "check-private: ok, unpushed commits (none yet)"
    exit 0
  }
  set -- "$mode" "${unpushed[@]}"
fi
# Under the git directory, not $TMPDIR: the hooks run without guard.sh, and
# a large added file written to a RAM-backed /tmp would take memory.
git_dir="$(git rev-parse --absolute-git-dir)" || exit 2
work="$(mktemp -d "$git_dir/moru-private.XXXXXX")" || exit 2
trap 'rm -rf "$work"' EXIT
# The moru.conf of what is checked — the commit or tag pushed (--commits
# <tip>, --tag <tag>), else the staged one — not the working tree's: an
# untracked or unstaged file must not turn the private terms off.
conf_rev=""
[[ "$mode" == --commits || "$mode" == --unpushed || "$mode" == --tag ]] && conf_rev="${2:-}"
# A range, exclusion or option first (`A..B`, `^A`, `--not`) names no
# single revision; its moru.conf would not be read, and the defaults would
# apply without a word.
if [[ "$mode" == --commits ]] && { [[ "$conf_rev" == [-^]* ]] \
  || ! git -C "$root" rev-parse -q --verify "$conf_rev^{commit}" >/dev/null; }; then
  echo "check-private: --commits takes the tip commit first, whose moru.conf applies, not '$conf_rev' (for A..B: --commits B --not A)" >&2
  exit 2
fi
git -C "$root" show "$conf_rev:moru.conf" >"$work/moru.conf" 2>/dev/null || rm -f "$work/moru.conf"
# A moru.conf not yet staged (adopting moru) would otherwise be ignored
# without a word, and its `skip = private` with it.
if [[ -z "$conf_rev" && -f "$root/moru.conf" ]] && ! cmp -s "$root/moru.conf" "$work/moru.conf"; then
  echo "check-private: moru.conf differs from the staged one or is not staged; the staged one applies ('git add moru.conf' to apply it)" >&2
fi
moru_conf "$root" "$work/moru.conf"
# contents: whether file paths and contents are scanned; commit-msg repeats no notice.
contents=1
if [[ -n "${conf_skip[private]:-}" ]]; then
  contents=0
  [[ "$mode" == --message ]] || echo "check-private: file paths and contents not scanned (moru.conf: skip = private, ${conf_skip[private]})"
fi
# The private terms keep names off the public record; a private repository
# (moru.conf) is not one, and is scanned for everything else.
if [[ "$conf_visibility" == private ]]; then
  :
elif [[ -e "$terms_file" ]]; then
  read_private_terms "$terms_file"
elif [[ -n "$mode" && "$mode" != --unpushed ]]; then
  echo "check-private: $terms_file is missing; private names would pass unchecked." >&2
  echo "check-private: create it (one extended regex per line; empty if there are none) before committing or pushing." >&2
  exit 2
fi
# The e-mail check needs `grep -P`; without it, it would pass silently.
grep -qP '' <<<'' 2>/dev/null || {
  echo "check-private: grep lacks -P (PCRE); install GNU grep with PCRE" >&2
  exit 2
}

# A work file that cannot be written (a full disk) would leave text unscanned.
write_failed() {
  echo "check-private: cannot write the scan's work files in $work; nothing was checked" >&2
  exit 2
}

anycase_patterns=("${path_patterns[@]}" "${private_terms[@]}")
exact="$work/exact" names="$work/names" anycase="$work/anycase"
printf '%s\n' "${token_patterns[@]}" >"$exact" || write_failed
printf '%s\n' "${name_patterns[@]}" >"$names" || write_failed
printf '%s\n' "${anycase_patterns[@]}" >"$anycase" || write_failed

findings=0
report() {
  echo "check-private: $1" >&2
  findings=$((findings + 1))
}

# A grep that fails (exit 2: out of memory, a read error) would drop its
# matches and let the check pass; it stops the check instead.
grep_ok() {
  local rc
  for rc in "$@"; do
    ((rc < 2)) || {
      echo "check-private: a scan failed (grep exit $rc); nothing was checked" >&2
      exit 2
    }
  done
}

git_failed() {
  echo "check-private: 'git $*' failed; nothing was checked" >&2
  exit 2
}
# git_to <file> <git args...>: git's output into the file; a failure stops
# the check.
git_to() { git -C "$root" "${@:2}" >"$1" || git_failed "${@:2}"; }

# The text to scan is collected in parallel files: line N of `lines` was
# found at the place line N of `where` names, in the blob line N of `blobs`
# names (an added line; empty for any other text).
lines="$work/lines" where="$work/where" blobs="$work/blobs"
for f in "$lines" "$where" "$blobs" "$work/bom"; do
  : >"$f" || write_failed
done

add_text() { # <where> <text>: every line of the text
  [[ -z "$2" ]] && return 0
  printf '%s\n' "$2" >>"$lines" || write_failed
  printf '%s\n' "$2" | w="${1//$'\n'/ }" awk -v blobs="$blobs" '
    { print ENVIRON["w"]; print "" >> blobs }' >>"$where" || write_failed
}

# add_paths <label>: NUL-separated paths on stdin, named by their position in
# the list (the path itself is not printed here: it may hold the finding;
# a finding inside that file still names it). A newline in a name is read as
# a space.
add_paths() {
  tr '\n\0' ' \n' | awk -v w="$1" -v lines="$lines" -v where="$where" -v blobs="$blobs" '
    { print >> lines; print w " path " NR >> where; print "" >> blobs }' || write_failed
}

# add_diff <label> <git args...>: the added lines of the patch git prints,
# streamed (never held in the shell's memory), each named by file and
# line, and by the blob it was added to (`index <old>..<new>`). Lines are
# taken only inside hunks, so an added line that begins with `++ ` is not
# taken for a `+++` header. NUL bytes are dropped; a first line that starts
# with a UTF-16 byte-order mark is refused.
add_diff() {
  local label="$1" s
  shift
  # core.quotePath=false: a non-ASCII path is named as written.
  git -C "$root" -c core.quotePath=false "$@" | tr -d '\000' | awk -v label="$label" -v lines="$lines" \
    -v where="$where" -v blobs="$blobs" -v bom="$work/bom" -v le=$'\xff\xfe' -v be=$'\xfe\xff' '
    /^diff / { hunk = 0; file = ""; blob = ""; next }
    !hunk && /^index / { blob = $2; sub(/^.*\.\./, "", blob); next }
    !hunk && /^\+\+\+ / { file = substr($0, 5); sub(/^b\//, "", file); sub(/\t$/, "", file); next }
    /^@@/ { hunk = 1; n = $3; sub(/^\+/, "", n); sub(/,.*/, "", n); next }
    hunk && /^\+/ {
      if (n == 1 && (index($0, "+" le) == 1 || index($0, "+" be) == 1)) print label " " file >> bom
      print substr($0, 2) >> lines; print label " " file ":" n++ >> where; print blob >> blobs
    }'
  s=("${PIPESTATUS[@]}")
  ((s[0] == 0)) || {
    echo "check-private: 'git $*' failed; nothing was checked" >&2
    exit 2
  }
  ((s[2] == 0)) || exit 2
}

# Options that keep user config from changing the lines scanned:
# `--no-renames` (a renamed file counts as added, so every line it carries is
# scanned), no colour, textconv or external diff, fixed prefixes, every file
# as text whatever its attributes, no context lines (diff.interHunkContext
# would put some inside a hunk and shift the line numbers), full blob names.
# Deleted files add nothing. A submodule is its gitlink, always listed and
# shown as a commit id (diff.ignoreSubmodules=all would hide its path,
# diff.submodule=diff bring in its own lines, whose blobs this lacks).
sub_opts=(--ignore-submodules=none --submodule=short)
diff_opts=(--no-renames --no-color --no-textconv --no-ext-diff --text --full-index
  --src-prefix=a/ --dst-prefix=b/ --unified=0 --inter-hunk-context=0
  --diff-filter=d "${sub_opts[@]}")

# binary_blob <blob>: whether git takes the blob for binary, by its content
# alone (a NUL byte in the first 8000 bytes, xdiff-interface.c); cached in
# `binary`. Reading stops there, so cat-file may end on SIGPIPE (141). A
# count that fails reads as text, which keeps the e-mail check.
declare -A binary=()
binary_blob() {
  local s nul
  if [[ -z "${binary[$1]:-}" ]]; then
    git -C "$root" cat-file blob "$1" | head -c 8000 >"$work/head"
    s=("${PIPESTATUS[@]}")
    ((s[0] != 0 && s[0] != 141 || s[1] != 0)) && {
      echo "check-private: 'git cat-file blob $1' failed; nothing was checked" >&2
      exit 2
    }
    nul="$(tr -dc '\000' <"$work/head" | wc -c)"
    binary[$1]=0
    ((nul > 0)) && binary[$1]=1
  fi
  ((binary[$1]))
}

# A raw object, message or identity that is not UTF-8 could not be matched
# per character.
not_utf8_finding="is not valid UTF-8, so it could not be matched; write it in UTF-8, with i18n.commitEncoding unset (.moru/rules/language.md)"
utf8_text() { # <label> <file>
  local rc
  not_utf8 <"$2" >/dev/null
  rc=$?
  grep_ok "$rc"
  ((rc)) || report "$1 $not_utf8_finding"
}

# scan_lines: one grep per kind of pattern over every collected line; the
# patterns are then named over the matched lines only, one grep each.
name_matches() { # <grep> <options> <pattern>...
  local p i
  for p in "${@:3}"; do
    "$1" "$2" -e "$p" "$work/text" >"$work/hits"
    grep_ok $?
    while IFS=: read -r i _; do report "${at[num[i - 1] - 1]} matches '$p'"; done <"$work/hits"
  done
}
scan_lines() {
  local line n addr b at=() num=() blob_at=()
  [[ -s "$lines" ]] || return 0
  mapfile -t at <"$where"
  grep -naE -f "$exact" "$lines" >"$work/hits"
  grep_ok $?
  u8grep -naE -f "$names" "$lines" >>"$work/hits"
  grep_ok $?
  u8grep -naiE -f "$anycase" "$lines" >>"$work/hits"
  grep_ok $?
  # -T: sort's spill files stay in $work, off a RAM-backed /tmp.
  if ! { sort -T "$work" -t: -k1,1n -u "$work/hits" >"$work/matched" \
    && cut -d: -f1 "$work/matched" >"$work/num" && cut -d: -f2- "$work/matched" >"$work/text"; }; then
    echo "check-private: sorting the matches failed; nothing was checked" >&2
    exit 2
  fi
  mapfile -t num <"$work/num"
  name_matches grep -naE "${token_patterns[@]}"
  name_matches u8grep -naE "${name_patterns[@]}"
  name_matches u8grep -naiE "${anycase_patterns[@]}"
  grep -noaP "$email_re" "$lines" >"$work/hits"
  grep_ok $?
  sort -T "$work" -u -o "$work/hits" "$work/hits" || {
    echo "check-private: sorting the matches failed; nothing was checked" >&2
    exit 2
  }
  # The blob of each matched line, as `<line> <blob>`.
  cut -d: -f1 "$work/hits" | awk 'NR == FNR { want[$1]; next }
    FNR in want && $0 != "" { print FNR " " $0 }' - "$blobs" >"$work/hit-blobs" || write_failed
  while read -r n b; do blob_at[n]="$b"; done <"$work/hit-blobs"
  while IFS= read -r line; do
    n="${line%%:*}" addr="${line#*:}"
    # The address is not printed: a credential in a URL
    # (`https://<token>@host`) has its shape, and the domain may be a private
    # name; the file and line locate it. An allowed one needs no blob read.
    addr="${addr/\%40/@}" addr="${addr/\\u0040/@}"
    grep -qiE "$email_allow" <<<"$addr" && continue
    [[ -n "${blob_at[$n]:-}" ]] && binary_blob "${blob_at[$n]}" && continue
    report "${at[n - 1]} contains an e-mail address outside the allow-list"
  done <"$work/hits"
}

# scan_files: tracked files; symlinks by the path they hold, text files
# line by line (one awk over all of them), binary files not at all.
scan_files() {
  local f mark
  local -a files=() s
  while IFS= read -r -d '' f; do
    # A symlink is not followed: the path it holds is its content.
    if [[ -L "$root/$f" ]]; then
      add_text "$f (symlink)" "$(readlink "$root/$f")"
    elif [[ -f "$root/$f" ]]; then
      # grep would skip an unreadable file with only a warning.
      [[ -r "$root/$f" ]] || {
        echo "check-private: cannot read $f; nothing was checked" >&2
        exit 2
      }
      files+=("./$f")
      mark=""
      IFS= read -r -n 2 -d '' mark <"$root/$f" || true
      [[ "$mark" == $'\xff\xfe' || "$mark" == $'\xfe\xff' ]] && { echo "$f" >>"$work/bom" || write_failed; }
    fi
  done <"$work/tracked"
  ((${#files[@]})) || return 0
  cd "$root" || exit 2
  # `./` keeps a name such as `a=b` from reading as an awk assignment. A
  # batch of binary files only is grep's exit 1, not a failure.
  printf '%s\0' "${files[@]}" \
    | xargs -0 sh -c 'grep -IlZ -e "" -- "$@"; [ $? -lt 2 ]' sh \
    | xargs -0 -r awk -v lines="$lines" -v where="$where" -v blobs="$blobs" '
      FNR == 1 { w = FILENAME; sub(/^\.\//, "", w); gsub(/\n/, " ", w) }
      { print >> lines; print w ":" FNR >> where; print "" >> blobs }'
  s=("${PIPESTATUS[@]}")
  ((s[1] == 0 && s[2] == 0)) || {
    echo "check-private: reading the tracked files failed; nothing was checked" >&2
    exit 2
  }
}

case "$mode" in
  --commits | --unpushed)
    shift
    git_to "$work/commits" rev-list "$@"
    while IFS= read -r c; do
      # The raw commit object: identities, message, and the tag a merge of
      # a signed tag embeds. Signatures are scanned too, so text shaped like
      # one hides nothing; their base64 matches a pattern only by rare
      # chance, cleared by signing again.
      git_to "$work/object" cat-file commit "$c"
      add_text "commit ${c:0:12} (message/identity)" "$(<"$work/object")"
      # The whole object, as for a tag: an identity in another encoding
      # would hide a term as surely as a message would.
      if enc="$(foreign_encoding <"$work/object")"; then
        report "commit ${c:0:12} (message/identity) $(foreign_finding "$enc")"
      else
        utf8_text "commit ${c:0:12} (message/identity)" "$work/object"
      fi
      ((contents)) || continue
      # `--root`: a first commit is a diff against nothing, whatever
      # `log.showRoot` says. A merge is compared with its first parent:
      # paths and lines added while resolving it are scanned.
      git_to "$work/paths" show --no-show-signature --root --format= --name-only -z \
        --no-renames --diff-filter=d --diff-merges=first-parent "${sub_opts[@]}" "$c"
      add_paths "commit ${c:0:12}" <"$work/paths"
      add_diff "commit ${c:0:12}" show --no-show-signature --root --format= \
        --diff-merges=first-parent "${diff_opts[@]}" "$c"
    done <"$work/commits"
    ;;
  --tag)
    (($# == 2)) || {
      echo "usage: $0 --tag OBJECT" >&2
      exit 2
    }
    chain="$(tag_chain "$2" "$root")" || {
      rc=$?
      if ((rc == 1)); then
        echo "check-private: '$2' is not an annotated tag" >&2
      else
        echo "check-private: reading tag '$2' failed; nothing was checked" >&2
      fi
      exit 2
    }
    while read -r obj; do
      git_to "$work/object" cat-file tag "$obj"
      add_text "tag ${obj:0:12} (message/tagger)" "$(<"$work/object")"
      if enc="$(foreign_encoding <"$work/object")"; then
        report "tag ${obj:0:12} (message/tagger) $(foreign_finding "$enc")"
      else
        utf8_text "tag ${obj:0:12} (message/tagger)" "$work/object"
      fi
    done <<<"$chain"
    ;;
  --staged)
    ((contents)) || exit 0
    git_to "$work/paths" diff --cached --name-only -z --no-renames --diff-filter=d "${sub_opts[@]}"
    add_paths "staged" <"$work/paths"
    add_diff "staged" diff --cached "${diff_opts[@]}"
    ;;
  --message)
    (($# == 2)) || {
      echo "usage: $0 --message FILE" >&2
      exit 2
    }
    commit_message "$2" >"$work/msg" || {
      echo "check-private: reading the commit message failed; nothing was checked" >&2
      exit 2
    }
    add_text "commit message" "$(<"$work/msg")"
    if enc="$(commit_encoding "$root")"; then
      report "commit message $(config_finding "$enc")"
    else
      utf8_text "commit message" "$work/msg"
    fi
    # Identities as this commit will record them (honours --author and the
    # GIT_AUTHOR_* / GIT_COMMITTER_* variables git passes to the hook), read
    # with the committing git's configuration (git-user.sh, git_committing).
    git_committing git -C "$root" var GIT_AUTHOR_IDENT >"$work/author" || git_failed var GIT_AUTHOR_IDENT
    git_committing git -C "$root" var GIT_COMMITTER_IDENT >"$work/committer" || git_failed var GIT_COMMITTER_IDENT
    cat "$work/author" "$work/committer" >"$work/identity" || write_failed
    add_text "commit identity" "$(<"$work/identity")"
    utf8_text "commit identity" "$work/identity"
    ;;
  "")
    ((contents)) || exit 0
    git_to "$work/tracked" ls-files -z
    add_paths "tracked" <"$work/tracked"
    scan_files
    ;;
  *)
    echo "check-private: unknown mode '$mode'" >&2
    exit 2
    ;;
esac
scan_lines
while IFS= read -r f; do report "$f starts with a UTF-16 byte-order mark; convert it to UTF-8"; done <"$work/bom"

if ((findings)); then
  echo "check-private: $findings finding(s); remove them before committing or pushing" >&2
  exit 1
fi
# Named, so the two hooks of one commit (pre-commit, commit-msg) do not
# print what looks like one line twice.
case "$mode" in
  --staged) what="staged changes" ;;
  --message) what="commit message" ;;
  --commits) what="commits" ;;
  --tag) what="tag" ;;
  --unpushed) what="unpushed commits" ;;
  *) what="tracked files" ;;
esac
if [[ "$conf_visibility" == private ]]; then
  echo "check-private: ok, $what (private repository: local terms not applied)"
elif [[ -e "$terms_file" ]]; then
  echo "check-private: ok, $what (${#private_terms[@]} local terms)"
else echo "check-private: ok, $what (no $terms_file: built-in patterns only)"; fi
