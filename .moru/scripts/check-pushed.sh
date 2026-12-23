#!/usr/bin/env bash
# Before `just publish`: the release tag of the workspace version,
# v<version>, is on origin as it is here (the same tag object), so the
# published code matches a tag anyone can check
# (.moru/rules/releasing.md#distribution). Publishing needs the network
# anyway; check-version.py --at-release has already checked that HEAD is
# that annotated tag. Another tag at HEAD, pushed or not, does not count.
#
#   .moru/scripts/check-pushed.sh
set -euo pipefail
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=git-net.sh
source "$here/git-net.sh"
(($# == 0)) || {
  echo "usage: $0" >&2
  exit 2
}
tag="$("$here/check-version.py" --release-tag)"
object="$(git rev-parse -q --verify "refs/tags/$tag")" || {
  echo "check-pushed: there is no tag $tag here; a crate is published from its release tag (.moru/rules/releasing.md#distribution)" >&2
  exit 1
}
remote="$(git_net ls-remote --tags origin)" || {
  echo "check-pushed: cannot list the tags of origin (above); publishing needs the release pushed there first" >&2
  exit 1
}
if grep -qxF "$object	refs/tags/$tag" <<<"$remote"; then
  echo "check-pushed: $tag is on origin"
  exit 0
fi
echo "check-pushed: the release tag $tag is not on origin as it is here; the release is published only once it is pushed (.moru/rules/releasing.md#distribution)" >&2
exit 1
