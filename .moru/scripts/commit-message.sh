#!/usr/bin/env bash
# Shared by check-commit-msg.sh and check-private.sh (sourced): the message
# a commit-msg hook is given, as git will record it, the tags a pushed tag
# brings, and the text that is not UTF-8 (.moru/rules/language.md), which
# neither script could match per character: text that is not valid UTF-8,
# and messages recorded in another encoding (an `encoding` header:
# i18n.commitEncoding), whose raw object the private terms would be
# matched against.

# shellcheck source=git-user.sh
source "$(dirname "${BASH_SOURCE[0]}")/git-user.sh"

# commit_message <file>: the message up to the scissors line of
# `git commit -v` (any comment character), so the diff below it is not
# taken for the message, with comment lines dropped as git drops them from
# an edited message. The hook cannot tell how git will clean the message up:
# what `-m`, `-F` or `--cleanup` keeps in the commit (comment lines, text
# below a scissors line) is checked again at push.
commit_message() {
  local cut
  cut="$(awk -v cut='------------------------ >8 ------------------------' '
    { t = $0; sub(/^[^[:space:]]+ /, "", t) } t != $0 && t == cut { exit } { print }' "$1")" || return 2
  # The comment character is the committing git's (core.commentChar).
  git_committing git stripspace --strip-comments <<<"$cut"
}

# tag_chain <object> [dir]: the annotated tag, then each tag it points at
# in turn (pushing a tag that points at a tag pushes both), one per line,
# the first as given and the others by ID, in the repository at dir
# (default: the current one); returns 1 when the object is not an
# annotated tag, 2 when git fails.
tag_chain() {
  local obj="$1" dir="${2:-.}" type tag
  type="$(git -C "$dir" cat-file -t "$obj")" || return 2
  [[ "$type" == tag ]] || return 1
  while [[ "$type" == tag ]]; do
    echo "$obj"
    tag="$(git -C "$dir" cat-file tag "$obj")" || return 2
    obj="$(sed -n '1s/^object //p' <<<"$tag")"
    type="$(git -C "$dir" cat-file -t "$obj")" || return 2
  done
}

# not_utf8: the NUL-separated records on stdin that are not valid UTF-8 (a
# byte `.` cannot match under a UTF-8 locale); grep's exit status: 0 when
# one is found, 1 when none is, 2 on an error.
not_utf8() { LC_ALL=C.UTF-8 grep -zaxv '.*'; }

# commit_log <git log args...>: each commit as `<id>\n<message>`, ended by
# a NUL, which no message holds; the message converted to UTF-8 from the
# encoding the commit records, whatever i18n.logOutputEncoding says.
commit_log() {
  git log -z --encoding=UTF-8 --no-show-signature --no-color --format='%H%n%B' "$@"
}

# The names git takes for UTF-8 itself (utf8.c, is_encoding_utf8), matched
# in lower case; git writes no `encoding` header for them.
utf8_names='^utf-?8$'

# foreign_commits <git log args...>: `<id> <encoding>` for each commit
# whose object records an encoding other than UTF-8, one per line; returns
# 2 when git fails.
foreign_commits() {
  local -a s
  git log --no-show-signature --no-color --format='%H %e' "$@" \
    | awk -v utf8="$utf8_names" 'NF > 1 && tolower($2) !~ utf8 { print $1, $2 }'
  s=("${PIPESTATUS[@]}")
  ((s[0] == 0 && s[1] == 0)) || return 2
}

# foreign_encoding: the encoding a raw commit or tag object (on stdin)
# records in its header, when it is not UTF-8; status 1 when there is none
# such.
foreign_encoding() {
  awk -v utf8="$utf8_names" '/^$/ { exit } /^encoding / { e = substr($0, 10) }
    END { if (e == "" || tolower(e) ~ utf8) exit 1; print e }'
}

# foreign_finding <encoding>: what a check says of a message recorded in it.
foreign_finding() {
  echo "is recorded in $1 (its encoding header, from i18n.commitEncoding), not UTF-8, so it cannot be checked; write it in UTF-8, with i18n.commitEncoding unset (.moru/rules/language.md)"
}

# commit_encoding [dir]: the encoding i18n.commitEncoding sets in the
# repository at dir (default: the current one), when it is not UTF-8: git
# records the message being committed in it, which the push and verify
# checks then refuse; status 1 when it is unset or UTF-8.
commit_encoding() {
  local e
  e="$(git_committing git -C "${1:-.}" config i18n.commitEncoding)" && [[ -n "$e" ]] || return 1
  [[ "${e,,}" =~ $utf8_names ]] && return 1
  echo "$e"
}

# config_finding <encoding>: what a commit-msg check says of that setting.
config_finding() {
  echo "would be recorded in $1 (i18n.commitEncoding), not UTF-8, and refused at push; unset it ('git config --unset i18n.commitEncoding', in every config file that sets it) and commit again (.moru/rules/language.md)"
}
