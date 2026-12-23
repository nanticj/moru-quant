#!/usr/bin/env bash
# Shared by check-private.sh and check-commit-msg.sh (sourced) for their
# `--unpushed` mode (`just verify`): the local commits of HEAD, `main` and
# `develop` (the branches that are pushed, .moru/rules/versioning.md) that
# no remote holds, so commits made before the hooks were enabled fail the
# gate before review, not only at pre-push.
#
# A remote-tracking branch behind its remote only makes more commits checked;
# those of a deleted remote, or of a branch deleted there and not pruned, hide
# commits until removed
# (.moru/rules/versioning.md#what-goes-to-the-remote). Any
# remote counts, a local path included (a clone of a local tree checks
# nothing: .moru/rules/versioning.md#review). With no remote, the whole
# history is scanned on every run, and old commits with findings fail until
# rewritten, as pre-push would refuse them.

# unpushed_revs: sets the array `unpushed` to the `git rev-list` arguments
# naming the commits of HEAD, `main` and `develop` that no remote-tracking
# branch holds (every commit in a repository with no remote), HEAD first,
# whose moru.conf applies; to nothing when none of them names a commit yet.
# Returns 2 when HEAD names no commit and is not an unborn branch.
# shellcheck disable=SC2034  # `unpushed` is read by the script that sources this
unpushed_revs() {
  unpushed=()
  local head ref tip
  if head="$(git rev-parse -q --verify 'HEAD^{commit}')"; then
    unpushed=("$head")
  elif ! git symbolic-ref -q HEAD >/dev/null; then
    echo "${0##*/}: HEAD names no commit; nothing was checked" >&2
    return 2
  fi
  for ref in refs/heads/main refs/heads/develop; do
    tip="$(git rev-parse -q --verify "$ref^{commit}")" && unpushed+=("$tip")
  done
  ((${#unpushed[@]} == 0)) || unpushed+=(--not --remotes)
}
