#!/usr/bin/env -S uv run --offline --no-python-downloads --no-config --quiet --no-project --managed-python --python >=3.15 python -S -E
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Enforce the version flow (.moru/rules/versioning.md#branches): the newest
CHANGELOG.md section equals the workspace version when there is a
Cargo.toml, and the [project] version of pyproject.toml in a repository of
kind = python; and a commit that is not itself a release carries a version
above the highest release tag (an annotated `v<x.y.z>`; a lightweight
tag is no release).

    .moru/scripts/check-version.py
    .moru/scripts/check-version.py --at-release
    .moru/scripts/check-version.py --release-tag
    .moru/scripts/check-version.py [--version] --commit <commit>

The highest release overall counts, not the nearest reachable one: a hotfix
tag on `main` is not an ancestor of `develop` until `develop` merges
`main`. A release commit itself (e.g. an old tag checked out to publish)
is exempt while it is that release: tagged with this version by an
annotated tag, as releases are (.moru/rules/versioning.md#terms), with
nothing changed or added in the working tree. A clone without tags, or a
repository without a commit yet, skips that part; a shallow clone, which
may lack the older tags, is refused until its history is fetched. With
`--at-release`, run by `just publish-dry` and `just publish` (a crate is
published from a release tag: .moru/rules/releasing.md#distribution), it
checks only that HEAD is such a release commit of the workspace version,
whatever `skip = version` says. `--release-tag` prints that release's tag,
`v<workspace version>`, for check-pushed.sh; `--version` prints the newest
CHANGELOG.md section's version, for release.sh. `--commit` reads the files
of that commit (CHANGELOG.md, the manifests, moru.conf) instead of the working
tree's, and takes it as the release commit only when the tag points at it, for
the pre-push hook: a pushed `develop`, and a pushed tag's version. Exit 1 on a
finding, 2 when moru.conf is malformed, git fails or the arguments are wrong.
"""

import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

# A sibling in .moru/scripts/, found at run time; a member's type checker,
# run from the member's root, cannot resolve it.
import moru_conf  # type: ignore
import moru_markdown  # type: ignore
import moru_repo  # type: ignore

EXIT_ERROR = 2
VERSION = re.compile(moru_conf.VERSION)
RELEASE_TAG = re.compile(moru_conf.RELEASE_TAG)
WORKSPACE = ("Cargo.toml", ("workspace", "package"), "[workspace.package]")
PYPROJECT = ("pyproject.toml", ("project",), "[project]")
# The files a check reads, copied out of a commit for --commit.
READ = ("CHANGELOG.md", WORKSPACE[0], PYPROJECT[0], "moru.conf")


class GitError(Exception):
    """A git command failed; the version was not compared with the releases."""


# Apart from the other git() helpers, as moru_repo.py says.
def git(root: Path, *args: str) -> str:
    """The output of a git command in the repository.

    # Errors
    GitError when git fails.
    """
    result = subprocess.run(
        ["git", "-C", str(root), *args],
        capture_output=True,
        text=True,
        errors="surrogateescape",
        check=False,
    )
    if result.returncode != 0:
        msg = f"'git {' '.join(args)}' failed; the version was not compared with the releases"
        raise GitError(msg)
    return result.stdout


def key(version: str) -> tuple[int, ...]:
    """A version's components, for numeric comparison."""
    return tuple(int(part) for part in version.split("."))


def newest_section(root: Path) -> str:
    """The version of the newest CHANGELOG.md section, the first top-level
    level-2 heading (moru_markdown.headings: not in a list item or block
    quote); a malformed one, or one written other
    than `## [<x.y.z>]`, is named rather than skipped in favour of an older
    one.

    # Errors
    ValueError with the message to print.
    """
    path = root / "CHANGELOG.md"
    if not path.is_file():
        msg = "missing CHANGELOG.md"
        raise ValueError(msg)
    # Split on LF only, a CR ending a line dropped: read_text would also split on a lone CR.
    try:
        text = path.read_bytes().decode("utf-8", errors="surrogateescape")
    except OSError as error:
        msg = f"CHANGELOG.md: cannot be read ({error.strerror})"
        raise ValueError(msg) from error
    lines = [line.removesuffix("\r") for line in text.split("\n")]
    heading = next(
        (
            h
            for h in moru_markdown.headings(lines)
            if h.level == moru_markdown.SECTION_LEVEL and h.top
        ),
        None,
    )
    if heading is None:
        msg = "CHANGELOG.md has no '## [<x.y.z>]' section"
        raise ValueError(msg)
    match = re.fullmatch(rf"\[({VERSION.pattern})\]", heading.text)
    if not match or lines[heading.index] != f"## {heading.text}":
        shown = (
            f"{heading.text} (underlined)"
            if heading.underlined
            else lines[heading.index]
        )
        msg = (
            f"CHANGELOG.md:{heading.index + 1}: the newest section heading '{shown}' "
            "must be '## [<x.y.z>]' (no leading zeros)"
        )
        raise ValueError(msg)
    return match[1]


def manifest_version(path: Path, table: tuple[str, ...]) -> str:
    """The `version` string under the table; empty when there is none.

    # Errors
    ValueError, naming the file, when it cannot be read or is not TOML.
    """
    try:
        data = tomllib.loads(path.read_bytes().decode("utf-8"))
    except OSError as error:
        msg = f"{path.name}: cannot be read ({error.strerror})"
        raise ValueError(msg) from error
    except ValueError as error:
        msg = f"{path.name}: not readable as TOML ({error})"
        raise ValueError(msg) from error
    for name in table:
        data = data.get(name, {}) if isinstance(data, dict) else {}
    version = data.get("version", "") if isinstance(data, dict) else ""
    return version if isinstance(version, str) else ""


def has_head(root: Path) -> bool:
    """Whether the repository has a commit."""
    head = ["git", "-C", str(root), "rev-parse", "-q", "--verify", "HEAD"]
    return subprocess.run(head, capture_output=True, check=False).returncode == 0


def not_release(root: Path, version: str, commit: str = "HEAD") -> str:
    """Why the commit is not the release of this version, which is an
    annotated tag `v<version>` pointing at it, with nothing changed or added
    in the working tree when the commit is HEAD; empty when it is.

    # Errors
    GitError when git fails.
    """
    # for-each-ref prints one ref per line whatever `column.ui` says; a
    # lightweight tag's object is the commit itself, not a tag.
    here = git(
        root,
        "for-each-ref",
        "--format=%(objecttype) %(refname:strip=2)",
        "--points-at",
        commit,
        f"refs/tags/v{version}",
    ).split("\n")
    if f"tag v{version}" not in here:
        if f"commit v{version}" in here:
            return f"the tag v{version} at {commit} is lightweight; a release tag is annotated"
        return f"no tag v{version} points at {commit}"
    if commit != "HEAD":
        return ""
    # Untracked files and submodules count whatever `status.showUntrackedFiles`
    # and `diff.ignoreSubmodules` say.
    if git(
        root,
        "status",
        "--porcelain",
        "--untracked-files=normal",
        "--ignore-submodules=none",
    ):
        return "the working tree has changed or added files"
    return ""


def check_releases(root: Path, version: str, commit: str = "HEAD") -> str:
    """A finding when the version is not above the highest release tag; empty otherwise.

    # Errors
    GitError when git fails: a failed tag listing must not pass as "no releases".
    """
    if commit == "HEAD" and not has_head(root):
        return ""  # no commit yet: nothing to compare
    why = not_release(root, version, commit)
    if not why:
        return ""
    # A shallow clone lacks the tags of commits older than its history, so
    # the highest release may be missing: refuse rather than pass unchecked.
    if git(root, "rev-parse", "--is-shallow-repository").strip() == "true":
        return (
            "this clone is shallow, so release tags older than its history may be missing and the "
            "version cannot be checked; fetch them (git fetch --unshallow --tags) and check again"
        )
    # Only an annotated tag is a release (.moru/rules/versioning.md#terms).
    tags = git(
        root,
        "for-each-ref",
        "--format=%(objecttype) %(refname:strip=2)",
        "refs/tags/v*",
    ).split("\n")
    releases = [
        tag.removeprefix("tag v")
        for tag in tags
        if tag.startswith("tag ") and RELEASE_TAG.fullmatch(tag[4:])
    ]
    if not releases:
        return ""
    latest = max(releases, key=key)
    if key(version) > key(latest):
        return ""
    note = "" if why.startswith("no tag") else f" ({commit} is not that release: {why})"
    return (
        f"version '{version}' is not above the latest release v{latest}{note}; the first change after a "
        "release raises it as .moru/rules/versioning.md#branches prescribes and opens its CHANGELOG.md section"
    )


def workspace_version(root: Path) -> str:
    """The workspace version, of the release a crate is published from.

    # Errors
    ValueError, with the finding, when Cargo.toml names none.
    """
    name, table, label = WORKSPACE
    version = manifest_version(root / name, table) if (root / name).is_file() else ""
    if not version:
        msg = f"{name}: no 'version = \"<x.y.z>\"' line under {label}"
        raise ValueError(msg)
    return version


def check_at_release(root: Path) -> int:
    """`--at-release`: HEAD is the release of the workspace version."""
    try:
        version = workspace_version(root)
    except ValueError as error:
        print(f"check-version: {error}", file=sys.stderr)
        return 1
    try:
        why = not_release(root, version) if has_head(root) else "no commit yet"
    except GitError as error:
        print(f"check-version: {error}", file=sys.stderr)
        return EXIT_ERROR
    if why:
        print(
            f"check-version: HEAD is not the release v{version} ({why}): a crate is published from its annotated"
            f" release tag (.moru/rules/releasing.md#distribution); check out v{version}, with nothing changed or"
            " added in the working tree",
            file=sys.stderr,
        )
        return 1
    print(f"check-version: ok (at release v{version})")
    return 0


def extract(root: Path, commit: str, into: Path) -> None:
    """The files READ names, as the commit holds them, written into a
    directory; one the commit lacks is left out.

    # Errors
    GitError when git fails.
    """
    for name in READ:
        found = subprocess.run(
            ["git", "-C", str(root), "cat-file", "blob", f"{commit}:{name}"],
            capture_output=True,
            check=False,
        )
        if found.returncode == 0:
            (into / name).write_bytes(found.stdout)
        elif git(root, "ls-tree", "--name-only", commit, "--", name).strip():
            msg = f"'{commit}:{name}' cannot be read"
            raise GitError(msg)


def check(root: Path, files: Path, conf: moru_conf.Conf, commit: str) -> int:
    """The version flow, reading CHANGELOG.md and the manifests in `files` and
    the releases of the repository at `root`."""
    if "version" in conf.skip:
        print(f"check-version: version skipped (moru.conf: {conf.skip['version']})")
        return 0
    try:
        version = newest_section(files)
    except ValueError as error:
        print(f"check-version: {error}", file=sys.stderr)
        return 1
    findings = []
    manifests = [WORKSPACE]
    if conf.kind == "python":
        manifests.append(PYPROJECT)
    for name, table, label in manifests:
        if not (files / name).is_file():
            continue
        try:
            found = manifest_version(files / name, table)
        except ValueError as error:
            findings.append(str(error))
            continue
        if not found:
            findings.append(f"{name}: no 'version = \"<x.y.z>\"' line under {label}")
        elif found != version:
            findings.append(
                f"{name} {label} version is '{found}' but the newest CHANGELOG.md section is "
                f"'{version}'; set both to the version under development"
            )
    try:
        if finding := check_releases(root, version, commit):
            findings.append(finding)
    except GitError as error:
        print(f"check-version: {error}", file=sys.stderr)
        return EXIT_ERROR
    for finding in findings:
        print(f"check-version: {finding}", file=sys.stderr)
    if findings:
        return 1
    print(f"check-version: ok ({version})")
    return 0


def at_commit(root: Path, commit: str, *, version_only: bool) -> int:
    """`--commit`: the check, or `--version`, on the files of a commit."""
    try:
        commit = git(
            root, "rev-parse", "--verify", "--end-of-options", f"{commit}^{{commit}}"
        ).strip()
        with tempfile.TemporaryDirectory() as tmp:
            files = Path(tmp)
            extract(root, commit, files)
            if version_only:
                print(newest_section(files))
                return 0
            conf = moru_conf.parse(files)
            return check(root, files, conf, commit)
    except GitError as error:
        print(f"check-version: {error}", file=sys.stderr)
        return EXIT_ERROR
    except ValueError as error:
        print(f"check-version: {commit[:12]}: {error}", file=sys.stderr)
        return 1
    except moru_conf.ConfError as error:
        print(f"check-version: {commit[:12]}: {error}", file=sys.stderr)
        return EXIT_ERROR


def main() -> int:
    args = sys.argv[1:]
    commit = args[-1] if args[-2:-1] == ["--commit"] else None
    if commit is not None:
        args = args[:-2]
    if args not in ([], ["--at-release"], ["--release-tag"], ["--version"]) or (
        commit is not None and args not in ([], ["--version"])
    ):
        print(
            f"usage: {sys.argv[0]} [--at-release | --release-tag | --version] | [--version] --commit <commit>",
            file=sys.stderr,
        )
        return EXIT_ERROR
    root = moru_repo.toplevel("check-version")
    if root is None:
        return EXIT_ERROR
    if commit is not None:
        return at_commit(root, commit, version_only=args == ["--version"])
    try:
        conf = moru_conf.parse(root)
    except moru_conf.ConfError as error:
        print(error, file=sys.stderr)
        return EXIT_ERROR
    if args == ["--release-tag"]:
        try:
            print(f"v{workspace_version(root)}")
        except ValueError as error:
            print(f"check-version: {error}", file=sys.stderr)
            return 1
        return 0
    if args == ["--version"]:
        try:
            print(newest_section(root))
        except ValueError as error:
            print(f"check-version: {error}", file=sys.stderr)
            return 1
        return 0
    if args:
        return check_at_release(root)
    return check(root, root, conf, "HEAD")


if __name__ == "__main__":
    sys.exit(main())
