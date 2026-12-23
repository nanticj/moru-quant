#!/usr/bin/env -S uv run --offline --no-python-downloads --no-config --quiet --no-project --managed-python --python >=3.15 python -S -E
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Every crate Cargo.lock resolves comes from a registry, a git source
other than a local `file://` one, or this repository (outside a checkout
nested in it: .moru/rules/rust.md#dependencies), with one exception
while the moru libraries are developed together: a path dependency on a
local checkout of another repository that follows moru (a `.moru/MANIFEST`
above the crate), which `just verify` accepts with a warning. A crate from
any other local path, or one the root's `.cargo/config.toml` patches in
(a `just dev-link` override), would build a commit against a checkout only
this machine has. With `--release` (the release gate) every local path
outside the repository fails, except in a private repository (moru.conf
`visibility = private`), whose release and deploy may build against a
local moru checkout that is clean and exactly at its annotated release tag
`v<version>`, the version Cargo.lock names. With `--push` every local path
outside the repository fails: what is pushed or published never builds
against one.

    .moru/scripts/check-lock.py [--release | --push]
    .moru/scripts/check-lock.py --link <dir>

Run by `just deps` (in `just verify`); with `--release` by `just audit`;
with `--push` by the pre-push hook, `just publish-dry` and `just publish`;
on the working tree. With `--link`, run by `just mutants` with its
TMPDIR, it checks nothing: cargo-mutants builds a copy of the repository
in a new directory there, where a relative path to a local checkout
beside the repository would point inside that directory, so each such
checkout is linked into it under its own name, replacing a link of that
name another run left (one that is dangling or names a checkout). Exit 1
on a finding, a checkout not beside the repository or a name taken by
anything else (with `--link`), or when cargo or moru.conf fails, 2 on a
usage error.

The pre-push hook reads the working tree, not each commit pushed: a commit
made while an override was active and pushed after its removal passes
there and in the author's `just verify`; the review's fresh clone, where
the committed Cargo.lock no longer resolves, catches it. A committed path
the working tree no longer has is check-paths.py's. A checkout at its
release tag is read as it is on disk: ignored files are not checked, and a
tag moved after a deploy is not detected (the rule forbids moving it).
`--link` leaves its links in guard's TMPDIR (`target/tmp/`, which
`just clean` removes, unless TMPDIR is set), and takes the relative path in
Cargo.toml from the repository's real location, as cargo-mutants copies
it. guard.sh's queue runs one `just mutants` at a time; two runs that
share a TMPDIR outside it (a nested run, `queue = no`) and link checkouts
of the same name can replace each other's link while both build. Only
`.cargo/config.toml` is read for overrides (`just dev-link` writes it;
cargo deprecates the legacy `.cargo/config`). A private repository's
`--release` run before the checkouts it needs are released names the
release tag each lacks: making that tag is the next step.
"""

import json
import os
import subprocess
import sys
import tomllib
from pathlib import Path

# A sibling in .moru/scripts/, found at run time; a member's type checker,
# run from the member's root, cannot resolve it.
import moru_conf  # type: ignore
import moru_patch  # type: ignore
import moru_regions  # type: ignore
import moru_repo  # type: ignore

EXIT_USAGE = 2
RELEASE = "--release"
PUSH = "--push"
LINK = "--link"


def git_top(directory: Path) -> Path | None:
    """The directory's git top level: the nearest directory above with a
    `.git` (a checkout nested in another one's `.local/` is its own)."""
    return next(
        (
            parent
            for parent in (directory, *directory.parents)
            if (parent / ".git").exists()
        ),
        None,
    )


def follows_moru(directory: Path) -> bool:
    """Whether the directory's git repository follows moru: its top level
    holds `.moru/MANIFEST`."""
    top = git_top(directory)
    return top is not None and (top / moru_regions.MANIFEST).is_file()


# Apart from the other git() helpers, as moru_repo.py says.
def git(top: Path, *args: str) -> str | None:
    """A git command's output in `top`, or None when it fails."""
    result = subprocess.run(
        ["git", "--no-optional-locks", "-C", str(top), *args],
        capture_output=True,
        text=True,
        errors="surrogateescape",
        check=False,
    )
    return result.stdout.strip() if result.returncode == 0 else None


def not_at_release(directory: Path, version: str) -> str | None:
    """Why the checkout holding a crate is not clean and exactly at its
    annotated release tag `v<version>`, or None when it is."""
    top = git_top(directory)
    if top is None:
        return "not in a git checkout"
    tag = f"v{version}"
    if git(top, "rev-parse", "--verify", "--quiet", f"refs/tags/{tag}^{{tag}}") is None:
        return f"its checkout has no annotated release tag {tag}"
    head = git(top, "rev-parse", "--verify", "--quiet", "HEAD")
    if head is None or head != git(
        top, "rev-parse", "--verify", "--quiet", f"refs/tags/{tag}^{{commit}}"
    ):
        return f"its checkout is not at its release tag {tag}"
    # Untracked files and submodules count whatever the checkout's own git
    # config says (status.showUntrackedFiles, diff.ignoreSubmodules).
    status = git(
        top,
        "status",
        "--porcelain",
        "--untracked-files=normal",
        "--ignore-submodules=none",
    )
    if status is None or status:
        return f"its checkout has changes not in its release tag {tag}"
    return None


def overrides(root: Path) -> set[Path]:
    """The directories the root's `.cargo/config.toml` patches crates from.

    # Errors
    OSError or ValueError when the file cannot be read or parsed.
    """
    config = root / ".cargo/config.toml"
    if not config.is_file():
        return set()
    document = tomllib.loads(config.read_text(encoding="utf-8"))
    return {(root / path).resolve() for _, _, path in moru_patch.patch_paths(document)}


def own(root: Path, directory: Path) -> bool:
    """Whether a crate's directory is this repository's own: inside it once
    symlinks are resolved, and not in another checkout nested there."""
    resolved = directory.resolve()
    return resolved.is_relative_to(root) and git_top(resolved) == root


def link_beside(root: Path, directories: list[Path], into: Path) -> int:
    """Link the checkout beside `root` that holds each directory into
    `into`, under its own name, replacing a link of that name another run
    left (a shared TMPDIR keeps the links of every checkout that ran
    there): one that is dangling or names a checkout (a directory holding
    a Cargo.toml); 1 when one is not beside it or the name is taken by
    something else, else 0."""
    status = 0
    for directory in directories:
        # `..`, then the name of the checkout beside the repository.
        # Not resolved: a symlinked checkout is reached by its link's name.
        up, name, *_ = (*Path(os.path.relpath(directory, root)).parts, "", "")
        if up != ".." or name in ("", ".."):
            print(
                f"check-lock: {directory} is not in a checkout beside the repository; "
                f"a copy under {into} cannot reach it by its relative path",
                file=sys.stderr,
            )
            status = 1
            continue
        link, target = into / name, root.parent / name
        if link.is_symlink():
            if link.resolve() == target.resolve():
                continue
            # Another run's link to its own checkout of that name, or one
            # whose checkout is gone; a link to anything else is not ours
            # to remove.
            if link.exists() and not (link / "Cargo.toml").is_file():
                print(
                    f"check-lock: {link} is a link to {link.readlink()}, which is not a "
                    "checkout (no Cargo.toml); remove it, then retry",
                    file=sys.stderr,
                )
                status = 1
                continue
            link.unlink()
        elif link.exists():
            print(
                f"check-lock: {link} exists and is not a link; remove it, then retry",
                file=sys.stderr,
            )
            status = 1
            continue
        link.symlink_to(target)
    return status


def main(argv: list[str]) -> int:
    mode, *rest = argv or [""]
    linking = mode == LINK and len(rest) == 1 and Path(rest[0]).is_dir()
    if not linking and argv not in ([], [RELEASE], [PUSH]):
        print(
            f"usage: check-lock.py [{RELEASE} | {PUSH} | {LINK} <dir>]", file=sys.stderr
        )
        return EXIT_USAGE
    # The repository run in (the pre-push hook runs in its top directory),
    # symlinks resolved, as cargo prints its paths.
    top = moru_repo.toplevel("check-lock")
    if top is None:
        return 1
    root = top.resolve()
    try:
        private = moru_conf.parse(root).visibility == "private"
    except moru_conf.ConfError as error:
        print(error, file=sys.stderr)
        return 1
    try:
        result = subprocess.run(
            [
                "cargo",
                "metadata",
                "--format-version",
                "1",
                "--locked",
                "--all-features",
                "--manifest-path",
                str(root / "Cargo.toml"),
            ],
            stdout=subprocess.PIPE,
            text=True,
            errors="surrogateescape",
            check=False,
        )
    except OSError as error:
        print(f"check-lock: cannot run cargo ({error.strerror})", file=sys.stderr)
        return 1
    if result.returncode != 0:
        print(
            "check-lock: cargo metadata failed (above); Cargo.lock was not checked",
            file=sys.stderr,
        )
        return 1
    try:
        patched = overrides(root)
    except (OSError, ValueError) as error:
        print(
            f"check-lock: cannot read {root / '.cargo/config.toml'} ({error})",
            file=sys.stderr,
        )
        return 1
    status, siblings = 0, []
    packages = json.loads(result.stdout)["packages"]
    if mode == LINK:
        outside = {
            Path(package["manifest_path"]).parent
            for package in packages
            if package["source"] is None
            and not own(root, Path(package["manifest_path"]).parent)
        }
        return link_beside(root, sorted(outside - patched), Path(rest[0]))
    for package in packages:
        directory = Path(package["manifest_path"]).parent
        name = package["name"]
        source = package["source"] or ""
        if source.startswith("git+file:"):
            print(
                f"check-lock: Cargo.lock resolves '{name}' from {source.split('?')[0]}, a git repository on this "
                "machine: depend on its pushed URL or its release instead (.moru/rules/rust.md#dependencies)",
                file=sys.stderr,
            )
            status = 1
            continue
        if source or own(root, directory):
            continue
        # Judged where it is, not where a symlink in this repository put it.
        directory = directory.resolve()
        if directory in patched:
            reason = "a `just dev-link` override, which `just dev-unlink` removes"
        elif mode == PUSH or (mode == RELEASE and not private):
            reason = "switch to its released version first (.moru/rules/rust.md#dependencies)"
        elif not follows_moru(directory):
            reason = "not a checkout of a repository that follows moru"
        elif mode == RELEASE and (why := not_at_release(directory, package["version"])):
            reason = f"{why} (.moru/rules/rust.md#dependencies)"
        else:
            siblings.append(f"'{name}' from {directory}")
            continue
        print(
            f"check-lock: Cargo.lock resolves '{name}' from {directory}, a local path outside the repository: {reason}",
            file=sys.stderr,
        )
        status = 1
    if mode != RELEASE:
        refused = (
            "a push refuses it, and a release needs it at its release tag"
            if private
            else "a push, release or publish refuses it"
        )
        for sibling in siblings:
            print(
                f"check-lock: warning: {sibling}, a local moru checkout; {refused}",
                file=sys.stderr,
            )
    if status == 0:
        at_tags = " at their release tags" if mode == RELEASE else ""
        print(
            f"check-lock: ok ({len(siblings)} local moru checkout(s){at_tags})"
            if siblings
            else "check-lock: ok (no crate from a local path outside the repository)"
        )
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
