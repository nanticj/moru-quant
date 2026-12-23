#!/usr/bin/env bash
# Check commit messages (.moru/rules/versioning.md#commit-messages): the
# subject's form and length, that no body follows it (trailers only), and
# that the message is English (.moru/rules/language.md: no Hangul, a name
# in a trailer included); and tag messages for English. A message that is
# not valid UTF-8, or whose object records another encoding (an `encoding`
# header: i18n.commitEncoding), is refused, since it cannot be read per
# character; so is a message being committed (FILE) while
# i18n.commitEncoding names another encoding, in which git would record it.
#
#   .moru/scripts/check-commit-msg.sh FILE            the subject of a message
#                                                     being committed (commit-msg
#                                                     hook)
#   .moru/scripts/check-commit-msg.sh --commits ARGS  the subject and body of the
#                                                     commits from `git log ARGS`,
#                                                     as recorded (pre-push hook)
#   .moru/scripts/check-commit-msg.sh --unpushed      the same for the local
#                                                     commits of HEAD, main and
#                                                     develop no remote holds
#                                                     (verify; unpushed.sh)
#   .moru/scripts/check-commit-msg.sh --tag OBJECT    the message of an annotated
#                                                     tag and the tags it points
#                                                     at (pre-push hook)
#
# --commits and --unpushed print one `ok` line on success, as
# check-private.sh does.
#
# The commit-msg hook sees the message before git's cleanup, and cannot
# tell which lines git will strip as comments (core.commentChar `auto`
# picks the character per message; `git commit -m` keeps a `#` subject), so
# the body, and such a subject, are checked on the recorded message at
# push time, while the commit can still be amended.
set -uo pipefail
# Count characters, not bytes, whatever the caller's locale.
export LC_ALL=C.UTF-8
# The messages read must be those of the commits named, not of a
# refs/replace/ substitute.
export GIT_NO_REPLACE_OBJECTS=1
# shellcheck source=commit-message.sh
source "$(dirname "${BASH_SOURCE[0]}")/commit-message.sh"

max_subject=72
# Body lines allowed, not counting blank lines or trailers.
max_body=0
# Trailers allowed after the subject, matched in any case as git does, with
# any spaces or tabs around the colon; a long one goes on in lines that
# start with a space or tab. Any other `Key: value` line is body, so a
# reason cannot pass as a trailer.
trailers='co-authored-by|signed-off-by|breaking change|breaking-change'
types='feat|fix|perf|refactor|docs|test|chore'
# Subjects git writes itself (merge, revert, `commit --fixup`), exempt from
# the form, length and body checks (the UTF-8 and English checks still
# apply); a hand-written subject is exempt only when it has one of these
# forms too (`Merge branch '…`), any other `Merge …` is checked like any
# other subject.
exempt_re="^(Merge (branch|branches|tag|tags|commit|remote-tracking branch|remote-tracking branches) '|Revert \"|Reapply \"|(fixup|squash|amend)! )"
# The commit GitHub makes with a new repository (main's start before the first
# release: .moru/rules/versioning.md#branches), exempt whole when it is a root
# commit with exactly this message and committer, so a history that starts with
# it can be pushed to a remote made again.
github_root_msg='Initial commit'
github_root_committer='GitHub <noreply@github.com>'

# Hangul (Unicode blocks Hangul Jamo, Compatibility Jamo, Jamo Extended-A,
# Syllables, Jamo Extended-B, the enclosed Hangul of Enclosed CJK Letters,
# and halfwidth jamo), matched with `grep -P` per character.
hangul_re='[\x{1100}-\x{11FF}\x{3130}-\x{318F}\x{3200}-\x{321E}\x{3260}-\x{327E}\x{A960}-\x{A97F}\x{AC00}-\x{D7A3}\x{D7B0}-\x{D7FF}\x{FFA0}-\x{FFDC}]'

status=0
what=commits
# utf8 <label> <text>: whether the text is valid UTF-8, which the other
# checks read per character; a finding when it is not. The text is not
# printed: a message can hold anything.
utf8() {
  local rc
  not_utf8 <<<"$2" >/dev/null
  rc=$?
  if ((rc == 0)); then
    echo "check-commit-msg: $1message is not valid UTF-8 (as git converts it from the encoding it records), so it cannot be checked; write it in UTF-8, with i18n.commitEncoding unset (.moru/rules/language.md)" >&2
    status=1
    return 1
  elif ((rc != 1)); then
    echo "check-commit-msg: the UTF-8 check failed (grep exit $rc); nothing was checked" >&2
    exit 2
  fi
}

# english <label> <text>: the text holds no Hangul.
english() {
  local rc
  grep -qP -- "$hangul_re" <<<"$2"
  rc=$?
  if ((rc == 0)); then
    echo "check-commit-msg: $1message is not English (Hangul found); write it in English (.moru/rules/language.md)" >&2
    status=1
  elif ((rc != 1)); then
    echo "check-commit-msg: grep -P failed (exit $rc); install GNU grep with PCRE" >&2
    exit 2
  fi
}

# check <label> <message>: the subject is what git shows as one (`%s`), the
# first paragraph with its lines joined; trailing spaces, tabs and carriage
# returns are dropped first, as git does, so such a line is blank.
check() {
  local parts subject body
  # Paragraph mode (RS = "") splits the message.
  # Real tab and CR bytes ($'…'): GNU sed under POSIXLY_CORRECT reads \t
  # and \r in brackets literally, and [[:space:]] is wider than git's set.
  # shellcheck disable=SC2001  # per line; ${var//…} cannot anchor at each end
  parts="$(sed $'s/[ \t\r]*$//' <<<"$2" | awk -v trailers="$trailers" 'BEGIN { RS = "" }
    { para[NR] = $0 }
    END {
      c = 0
      for (j = 2; j <= NR; j++) {
        k = split(para[j], l, "\n"); t = 0
        for (i = 1; i <= k; i++) {
          # An empty value (continued on the next, indented line) is taken
          # for every trailer name alike; an empty one carries nothing.
          if (tolower(l[i]) ~ ("^(" trailers ")[ \t]*:([ \t]*[^ \t]|$)")) t = 1
          else if (!(t && l[i] ~ /^[ \t]/)) { c++; t = 0 }
        }
      }
      gsub(/\n/, " ", para[1]); print c; print para[1]
    }')"
  body="${parts%%$'\n'*}" subject="${parts#*$'\n'}"
  [[ "$parts" == *$'\n'* ]] || subject=""
  set -- "$1" "$subject"
  if [[ -z "$2" ]]; then
    echo "check-commit-msg: $1subject is empty" >&2
    status=1
    return 0
  fi
  [[ "$2" =~ $exempt_re ]] && return 0
  # Not printed, as in utf8: it may hold a secret check-private refuses.
  if ! [[ "$2" =~ ^($types)!?:\ [^[:space:]] ]]; then
    echo "check-commit-msg: $1subject is not '<type>: <summary>' or '<type>!: <summary>' (types: ${types//|/, })" >&2
    status=1
  fi
  if ((${#2} > max_subject)); then
    echo "check-commit-msg: $1subject is ${#2} characters, at most $max_subject" >&2
    status=1
  fi
  if ((body > max_body)); then
    echo "check-commit-msg: $1message has a body ($body lines); only the trailers Co-Authored-By:, Signed-off-by: and BREAKING CHANGE: (or BREAKING-CHANGE:) may follow the subject: put the reason in a comment, docs/design/ or CHANGELOG.md" >&2
    status=1
  fi
}

if [[ "${1:-}" == --unpushed ]]; then
  (($# == 1)) || {
    echo "usage: $0 --unpushed" >&2
    exit 2
  }
  # shellcheck source=unpushed.sh
  source "$(dirname "${BASH_SOURCE[0]}")/unpushed.sh"
  unpushed_revs || exit 2
  ((${#unpushed[@]})) || {
    echo "check-commit-msg: ok, unpushed commits (none yet)"
    exit 0
  }
  set -- --commits "${unpushed[@]}"
  what="unpushed commits"
fi
if [[ "${1:-}" == --commits ]]; then
  shift
  # One line on success, as check-private prints.
  ok="check-commit-msg: ok, $what"
  # A bad revision would list nothing and pass, so the arguments are
  # checked first. -z ends each message with a NUL, which no message holds.
  git rev-list "$@" >/dev/null || {
    echo "check-commit-msg: 'git rev-list $*' failed; nothing was checked" >&2
    exit 2
  }
  # In UTF-8, which `grep -P` reads.
  mapfile -d '' msgs < <(commit_log "$@")
  list="$(foreign_commits "$@")" || {
    echo "check-commit-msg: reading the commits' encodings failed; nothing was checked" >&2
    exit 2
  }
  declare -A foreign=() github_root=()
  while read -r id enc; do [[ -n "$id" ]] && foreign[$id]="$enc"; done <<<"$list"
  roots="$(git log --max-parents=0 --no-show-signature --no-color --format='%H %cn <%ce>' "$@")" || {
    echo "check-commit-msg: listing the root commits failed; nothing was checked" >&2
    exit 2
  }
  while read -r id committer; do
    [[ "$committer" != "$github_root_committer" ]] || github_root[$id]=1
  done <<<"$roots"
  for c in "${msgs[@]}"; do
    m="${c#*$'\n'}"
    [[ -n "${github_root[${c%%$'\n'*}]:-}" && "${m%$'\n'}" == "$github_root_msg" ]] && continue
    if [[ -n "${foreign[${c%%$'\n'*}]:-}" ]]; then
      echo "check-commit-msg: commit ${c:0:12} message $(foreign_finding "${foreign[${c%%$'\n'*}]}")" >&2
      status=1
      continue
    fi
    utf8 "commit ${c:0:12} " "${c#*$'\n'}" || continue
    check "commit ${c:0:12} " "${c#*$'\n'}"
    english "commit ${c:0:12} " "${c#*$'\n'}"
  done
  ((status)) || echo "$ok"
elif [[ "${1:-}" == --tag ]]; then
  (($# == 2)) || {
    echo "usage: $0 --tag OBJECT" >&2
    exit 2
  }
  chain="$(tag_chain "$2")" || {
    rc=$?
    if ((rc == 1)); then
      echo "check-commit-msg: '$2' is not an annotated tag" >&2
    else
      echo "check-commit-msg: reading tag '$2' failed; nothing was checked" >&2
    fi
    exit 2
  }
  while read -r obj; do
    tag="$(git cat-file tag "$obj")" || exit 2
    if enc="$(foreign_encoding <<<"$tag")"; then
      echo "check-commit-msg: tag ${obj:0:12} message $(foreign_finding "$enc")" >&2
      status=1
    else
      utf8 "tag ${obj:0:12} " "${tag#*$'\n\n'}" && english "tag ${obj:0:12} " "${tag#*$'\n\n'}"
    fi
  done <<<"$chain"
else
  (($# == 1)) || {
    echo "usage: $0 FILE | --commits ARGS | --unpushed | --tag OBJECT" >&2
    exit 2
  }
  # `git stripspace` drops comment lines, leading blank lines and
  # trailing spaces; only the first paragraph, the subject, is passed on.
  msg="$(commit_message "$1")" || {
    echo "check-commit-msg: reading the commit message failed; nothing was checked" >&2
    exit 2
  }
  if enc="$(commit_encoding .)"; then
    echo "check-commit-msg: message $(config_finding "$enc")" >&2
    status=1
  elif utf8 "" "$msg"; then
    check "" "$(awk '!NF { exit } { print }' <<<"$msg")"
    english "" "$msg"
  fi
fi
exit "$status"
