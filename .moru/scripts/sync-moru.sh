#!/usr/bin/env bash
# Sync the repository from the release its moru.conf pins, fetched from
# GitHub: .moru/ and what the release's templates write outside it (the
# moru:* regions, the root files, moru's hooks in .claude/settings.json),
# by that release's scripts/sync.py (just sync-moru;
# .moru/rules/README.md#changing-a-rule). Run anywhere in the repository,
# it syncs the working tree's root; git's location variables are dropped
# first (git-net.sh, git_drop_location).
#
#   .moru/scripts/sync-moru.sh
set -euo pipefail
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=git-net.sh
source "$here/git-net.sh"
git_drop_location
# shellcheck source=moru-conf.sh
source "$here/moru-conf.sh"
(($# == 0)) || {
  echo "usage: $0" >&2
  exit 2
}
root="$(git rev-parse --show-toplevel)" || {
  echo "sync-moru: not in a git working tree; run it in the repository to sync" >&2
  exit 2
}
moru_conf "$root"
[[ -n "$conf_pin" ]] || {
  echo "sync-moru: moru.conf pins no moru release; add 'moru = v<x.y.z>'" >&2
  exit 2
}
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
# init.defaultBranch: without one, git prints a hint about the branch name
# when the remote's HEAD names no branch.
git_net -c advice.detachedHead=false -c init.defaultBranch=main clone --quiet --depth 1 --branch "$conf_pin" "$MORU_URL" "$tmp/moru" || {
  echo "sync-moru: cannot fetch moru $conf_pin from GitHub (is the tag pushed? a transfer that stalls for 60 s fails; retry)" >&2
  exit 2
}
"$tmp/moru/scripts/sync.py" "$root"
