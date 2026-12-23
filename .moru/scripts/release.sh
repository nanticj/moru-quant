#!/usr/bin/env bash
# The release procedures of .moru/rules/releasing.md, each checking its own
# preconditions, run in the repository (`just release`, `just abandon`,
# `just hotfix`). None pushes: each ends with the push command, run only at the
# maintainer's own request (.moru/rules/README.md#maintainer-decisions).
#
#   release.sh checked        record that the release checks passed at HEAD
#                             (the end of `just verify-release`)
#   release.sh release        main fast-forwarded to develop and tagged
#   release.sh hotfix         main fast-forwarded to the one commit of the
#                             hotfix/<slug> branch checked out, tagged, and
#                             merged into develop, left uncommitted, with the
#                             version develop must take named
#   release.sh abandon <x.y.z>  the release undone: its tag deleted, main back
#                             to the newest release tag left, a hotfix's merge
#                             into develop undone while it is develop's newest
#                             commit or not committed yet
#
# The release checks run in a fresh clone, so that only committed files count:
# `checked` records the commit there, in the moru cache directory (xdg_home in
# moru-conf.sh), when the working tree holds no change and no untracked file,
# and release and hotfix refuse a commit with no record. A record names a
# commit, so it holds in any clone of the repository.
#
# What the remote holds is listed from it (git_net ls-remote), not read from
# remote-tracking refs, which a deleted remote or branch leaves behind. A remote
# that cannot be listed while remote-tracking refs of it are left refuses
# abandon, which never undoes a pushed release; one deleted, whose refs were
# removed (.moru/rules/versioning.md#what-goes-to-the-remote), holds nothing.
# A deployed release is never abandoned either, which no check can see.
#
# Exit 1 when a precondition fails, 2 on a usage or git error.
set -euo pipefail
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=git-net.sh
source "$here/git-net.sh"
# shellcheck source=moru-conf.sh
source "$here/moru-conf.sh"

usage() {
  echo "usage: $0 checked | release | hotfix | abandon <x.y.z>" >&2
  exit 2
}
refuse() {
  echo "release: $*" >&2
  exit 1
}
records() {
  echo "$(xdg_home XDG_CACHE_HOME .cache)/moru/release-checks"
}
# clean: no change and no untracked file in the working tree, whatever
# `status.showUntrackedFiles` says.
clean() {
  [[ -z "$(git status --porcelain --untracked-files=normal)" ]]
}
on_branch() {
  [[ "$(git symbolic-ref -q --short HEAD || true)" == "$1" ]]
}
commit_of() {
  git rev-parse -q --verify "$1^{commit}"
}
# elsewhere <branch>: refuses while the branch is checked out in a worktree,
# where moving it would change that worktree's files under it.
elsewhere() {
  # A here-string, not a pipe: grep -q stopping early would end git with SIGPIPE.
  ! grep -qxF "branch refs/heads/$1" <<<"$(git worktree list --porcelain)" || refuse "$1 is checked out in a worktree (git worktree list): switch it to another branch first"
}
# releases [git for-each-ref options]: the release tags, annotated and named as
# release_tag defines, one per line, listed whatever `column.ui` says (an
# option such as --merged names a ref that exists).
releases() {
  git for-each-ref --format='%(objecttype) %(refname:strip=2)' "$@" 'refs/tags/v[0-9]*' | sed -nE "s/^tag ($release_tag)\$/\1/p"
}
# above <a> <b>: version a is above version b.
above() {
  [[ "$1" != "$2" && "$(printf '%s\n' "$1" "$2" | sort -V | tail -n 1)" == "$1" ]]
}
# version: the version under development, once check-version.py finds the
# manifests and CHANGELOG.md agree and it is above the latest release.
version() {
  "$here/check-version.py" >&2 || refuse "the version is not ready for a release (above)"
  "$here/check-version.py" --version
}
# remote_refs: sets `remote` to the release tags and the develop branch origin
# holds, one `<object>\t<ref>` per line; `remote_known` to none when there is
# no origin, no when origin cannot be listed. Listed once a run, so an error is
# shown once.
remote_refs() {
  [[ -z "${remote_known:-}" ]] || return 0
  remote="" remote_known=yes
  git remote get-url origin >/dev/null 2>&1 || {
    remote_known=none
    return 0
  }
  if ! remote="$(git_net ls-remote --refs origin 'refs/tags/v*' refs/heads/develop)"; then
    remote="" remote_known=no
    [[ -z "$(git for-each-ref --format=x refs/remotes/origin)" ]] || remote_known=unreachable
  fi
}
# ready <commit> <version>: the release checks passed at the commit, and the
# version is released nowhere yet.
ready() {
  [[ -f "$(records)/$1" ]] || refuse "the release checks have not passed at $1: run \`just verify-release\` in a fresh clone of it (.moru/rules/releasing.md#release-procedure)"
  if [[ "$(git cat-file -t "refs/tags/v$2" 2>/dev/null)" == commit ]]; then
    refuse "a lightweight tag v$2 exists here, which is no release: delete it (git tag -d v$2)"
  fi
  ! git rev-parse -q --verify "refs/tags/v$2" >/dev/null || refuse "the tag v$2 exists here; raise the version, or abandon that release first"
  remote_refs
  ! grep -q "	refs/tags/v$2\$" <<<"$remote" || refuse "origin holds the tag v$2; raise the version"
  # check-version.py compares the same, unless the repository skips it.
  local highest
  highest="$(releases | sed 's/^v//' | sort -V | tail -n 1)"
  [[ -z "$highest" ]] || above "$2" "$highest" || refuse "the version $2 is not above the latest release v$highest"
}
# cut <commit> <version>: main fast-forwarded to the commit and tagged.
cut() {
  local main=""
  elsewhere main
  if main="$(commit_of refs/heads/main)"; then
    git merge-base --is-ancestor "$main" "$1" || refuse "main ($main) is not an ancestor of $1, so it cannot be fast-forwarded"
  fi
  local name
  name="$(repo_name "$PWD")" || exit 2
  # Tagged first, so a tag that fails (signing) leaves main where it was.
  git tag -a "v$2" -m "$name v$2" "$1"
  git update-ref refs/heads/main "$1" "$main"
}
# push_command <version>: the push, with the earlier release tags still local
# that main holds (.moru/rules/releasing.md: *Push*).
push_command() {
  local tag local_tags=()
  remote_refs
  if [[ "$remote_known" == no || "$remote_known" == unreachable ]]; then
    echo "release: v$1 is cut, locally. The push, at the maintainer's own request only, with the tags of earlier releases still local (origin could not be listed to name them):"
    echo "  git push --atomic origin develop main v$1"
    return
  fi
  while IFS= read -r tag; do
    [[ "$tag" == "v$1" ]] || grep -q "	refs/tags/$tag\$" <<<"$remote" || local_tags+=("$tag")
  done < <(releases --merged main)
  [[ "$remote_known" != none ]] || echo "release: this repository has no remote origin; the push needs one (git remote add origin <url>)"
  echo "release: v$1 is cut, locally. The push, at the maintainer's own request only:"
  echo "  git push --atomic origin develop main v$1${local_tags[*]:+ ${local_tags[*]}}"
  ((${#local_tags[@]} == 0)) || echo "release: a release built against local checkouts by path goes to no remote; leave its tag out (.moru/rules/releasing.md#distribution)"
}

(($# >= 1)) || usage
release_tag="$("$moru_conf_py" release-tag)" || {
  echo "release: cannot read the form of a release tag (moru_conf.py release-tag, above)" >&2
  exit 2
}
root="$(git rev-parse --show-toplevel)" || exit 2
cd "$root"
case "$1" in
  checked)
    (($# == 1)) || usage
    head="$(commit_of HEAD)" || refuse "HEAD names no commit"
    clean || refuse "the working tree has changes or untracked files; the release checks count in a fresh clone"
    mkdir -p "$(records)"
    : >"$(records)/$head"
    echo "release: the release checks passed at $head"
    ;;
  release)
    (($# == 1)) || usage
    on_branch develop || refuse "check out develop"
    clean || refuse "the working tree has changes or untracked files"
    v="$(version)"
    develop="$(commit_of HEAD)"
    ready "$develop" "$v"
    cut "$develop" "$v"
    push_command "$v"
    ;;
  hotfix)
    (($# == 1)) || usage
    branch="$(git symbolic-ref -q --short HEAD || true)"
    [[ "$branch" == hotfix/* ]] || refuse "check out the hotfix/<slug> branch, made from main"
    clean || refuse "the working tree has changes or untracked files"
    main="$(commit_of refs/heads/main)" || refuse "there is no main to fix"
    hotfix="$(commit_of HEAD)"
    [[ "$(git rev-parse -q --verify "$hotfix^")" == "$main" ]] || refuse "$branch is not one commit on main: squash it into one (.moru/rules/releasing.md#release-procedure)"
    elsewhere develop
    v="$(version)"
    ready "$hotfix" "$v"
    cut "$hotfix" "$v"
    git switch -q develop
    # develop's own version, read before the merge brings the hotfix's.
    own="$("$here/check-version.py" --version)" || refuse "develop's version cannot be read (above); v$v is cut, and develop does not merge it yet: fix its CHANGELOG.md, then \`git merge --no-ff --no-commit main\`"
    # --no-ff: a merge commit even when develop has no commit since the release,
    # so develop takes a version of its own and abandon can undo the merge.
    git merge -q --no-ff --no-commit main || true
    if above "$own" "$v"; then
      echo "release: develop merges main, uncommitted: it keeps its version $own and adds v$v's CHANGELOG.md section below its own; then \`git commit\`"
    else
      next="${v%.*}.$((${v##*.} + 1))"
      echo "release: develop merges main, uncommitted: its version $own is not above v$v, so it takes $next, the following PATCH (the manifests and a new CHANGELOG.md section above v$v's, which it keeps); then \`git commit\`. Unless moru.conf says skip = version, \`just verify\` and the push of develop refuse it at v$v or below"
    fi
    push_command "$v"
    ;;
  abandon)
    (($# == 2)) || usage
    v="$2"
    [[ "v$v" =~ ^$release_tag$ ]] || refuse "'$v' is not a release's version: give it as <x.y.z>, without the v (git tag --list 'v*')"
    on_branch develop || refuse "check out develop"
    elsewhere main
    tag="$(commit_of "refs/tags/v$v")" || refuse "there is no tag v$v here"
    [[ "$(commit_of refs/heads/main || true)" == "$tag" ]] || refuse "main is not at v$v: only the newest release is abandoned"
    remote_refs
    case "$remote_known" in
      unreachable) refuse "origin cannot be listed (above), so whether it holds v$v is unknown; a deleted remote's remote-tracking refs are removed first (.moru/rules/versioning.md#what-goes-to-the-remote)" ;;
    esac
    ! grep -q "	refs/tags/v$v\$" <<<"$remote" || refuse "origin holds v$v: a pushed release is never abandoned; fix forward with a new version"
    # The highest release the abandoned commit holds besides itself, through
    # either parent of a merge (a release cut at develop's merge of a hotfix
    # holds the hotfix): read before anything changes, so a failed listing
    # stops the run with nothing undone.
    previous="$(releases --merged "$tag" | { grep -vxF "v$v" || true; } | sort -V | tail -n 1)"
    # A hotfix whose merge into develop is not committed yet, aborted only when
    # nothing but the merge is in the tree: an untracked file stays, and
    # `git merge --abort` would discard a resolution before the clean check.
    if [[ "$(git rev-parse -q --verify MERGE_HEAD || true)" == "$tag" ]]; then
      ! grep -q '^??' <<<"$(git status --porcelain --untracked-files=normal)" || refuse "the working tree has untracked files; remove them first (develop's merge of v$v is left as it is)"
      git merge --abort
    fi
    clean || refuse "the working tree has changes or untracked files"
    # develop holds a release on its first-parent line, and a hotfix through a
    # merge of main: undone when it is develop's newest commit and origin's
    # develop does not hold it (or a commit not fetched here), refused when
    # develop has moved past it; a hotfix not merged needs nothing.
    if [[ "$(git rev-parse -q --verify 'HEAD^2' || true)" == "$tag" ]]; then
      held="$(sed -n 's/\trefs\/heads\/develop$//p' <<<"$remote")"
      [[ -z "$held" ]] || { git cat-file -e "$held^{commit}" 2>/dev/null && ! git merge-base --is-ancestor HEAD "$held"; } || refuse "origin's develop holds the merge of v$v, or a commit not fetched here, so the merge is not undone; fetch, or fix forward with a new version"
      git reset -q --hard 'HEAD^1'
    elif git merge-base --is-ancestor "$tag" HEAD && ! grep -qxF "$tag" <<<"$(git rev-list --first-parent HEAD)"; then
      refuse "develop has moved past its merge of the hotfix v$v: take the hotfix out of develop first, then abandon it"
    fi
    git tag -d "v$v" >/dev/null
    if [[ -n "$previous" ]]; then
      git branch -q -f main "$previous"
      echo "release: v$v abandoned; main is at $previous"
    else
      git branch -q -D main
      echo "release: v$v abandoned; it was the first release, so main is deleted"
    fi
    ;;
  *) usage ;;
esac
