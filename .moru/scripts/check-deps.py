#!/usr/bin/env -S uv run --offline --no-python-downloads --no-config --quiet --no-project --managed-python --python >=3.15 python -S -E
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Enforce the external-dependency policy (.moru/rules/rust.md#dependencies).

    .moru/scripts/check-deps.py

The default feature set reaches no non-workspace crate but a crate of another
moru member marked `default` in the allow-list (`moru-net  default`), and
then only when nothing else external comes with it: its own default build
pulls none but such crates. Every external crate that can reach a shipped
build under `--all-features` — normal and build dependencies, on the
supported Linux targets, gnu and musl (.moru/rules/code.md) — must be listed in
`scripts/allowed-deps.txt` (reasons: docs/design/architecture.md), and
every crate listed there must be one: a line left behind would let the crate
come back without a new approval. A `default` mark on a crate that only a
feature reaches now is accepted: the mark is the approval of both builds.

The dependencies are followed from every workspace member but a test
helper: in a public repository, a `publish = false` library with no
binary, `cdylib` or `staticlib` target that another member has as a
dev-dependency (its own dev-dependency on itself, to test with features,
does not count) and that no shipped member reaches through normal or
build dependencies, directly or through other members. A test helper is
not shipped, and neither are its own dependencies; once a shipped member
reaches it that way, they are. A private repository (moru.conf
`visibility = private`) has no test helper: there every crate is
`publish = false`, so the mark tells nothing apart, and every member is
checked.

The targets' cfg values are those rustc sets by default for each target
(`cargo tree --target`): a dependency under a cfg no default
configuration of the four turns on (`target_feature = "avx2"`,
`panic = "abort"`, a cfg of the repository's own) is not seen here.
Dev-dependencies are not shipped and are not checked here (they are
reviewed when added). A missing scripts/allowed-deps.txt allows no crate,
as an empty one does; a line whose first field is not a crate name (a
comment not set off by a space) is refused as malformed. Exit 1 on a
finding, when cargo fails or the allow-list cannot be read, 2 when
moru.conf is malformed or an argument is given (it takes none).

`cargo tree` runs without `--offline`, as the builds of `just verify` do:
it may download the crates Cargo.lock names that are not in cargo's cache
yet (a fresh clone), which `just setup` does not fetch (Inferred: cargo
reads each resolved package's manifest to build the tree, as `cargo
fetch` would download it; `--offline` would refuse a fresh clone's first
`just verify`, which runs this before the builds).
"""

import json
import re
import subprocess
import sys
from pathlib import Path
from typing import NamedTuple

# A sibling in .moru/scripts/, found at run time; a member's type checker,
# run from the member's root, cannot resolve it.
import moru_conf  # type: ignore

EXIT_ERROR = 2
ALLOW_LIST = "scripts/allowed-deps.txt"
# The Linux targets: the host alone would miss a dependency only aarch64 or
# musl builds (.moru/rules/code.md).
TARGETS = (
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
)
# `cargo tree --format {p}` prints `name vX.Y.Z`, a path crate followed by
# ` (/abs/path)`, and either by ` (*)` when repeated.
REPEATED = " (*)"
PATH_SUFFIX = re.compile(r" \((/.*)\)$")
VERSION_SUFFIX = re.compile(r" v[0-9].*$")
# The allow-list's mark for a crate of another moru member allowed in the
# default build (.moru/rules/rust.md#dependencies).
DEFAULT_MARK = "default"
MEMBER_PREFIX = "moru-"
# A crate name as cargo accepts it in a dependency key: what the first
# field of an allow-list line must be.
CRATE_NAME = re.compile(r"[A-Za-z0-9_-]+")
# Target kinds that make a crate shipped whatever depends on it: a program,
# or a library built for linking from outside Rust.
SHIPPED_KINDS = {"bin", "cdylib", "staticlib"}


class CargoError(Exception):
    """A cargo command failed; its own error is already on stderr."""


def allowed(root: Path) -> tuple[set[str], set[str], list[str]]:
    """The crate names in the allow-list, the first field of each line that
    is not blank or a comment (CRLF line ends and a leading byte-order
    mark accepted), those of them whose second field is `default`, and a
    message for each line whose first field is not a crate name.

    # Errors
    OSError when the file exists but cannot be read.
    """
    try:
        # An editor's byte-order mark at the start is dropped, as cargo
        # drops one from a manifest.
        text = (root / ALLOW_LIST).read_text(
            encoding="utf-8-sig", errors="surrogateescape"
        )
    except FileNotFoundError:
        return set(), set(), []
    names, default, malformed = set(), set(), []
    for number, line in enumerate(text.replace("\r", "").split("\n"), start=1):
        fields = line.split()
        if not fields or fields[0].startswith("#"):
            continue
        if not CRATE_NAME.fullmatch(fields[0]):
            malformed.append(
                f"check-deps: {ALLOW_LIST}:{number}: malformed line: {fields[0]!r} is not a crate name"
                " (the form is '<crate>  [default]  [# reason]', a space before the '#')"
            )
            continue
        names.add(fields[0])
        if fields[1:2] == [DEFAULT_MARK]:
            default.add(fields[0])
    return names, default, malformed


def cargo(root: Path, *args: str) -> str:
    """The standard output of a cargo command on the workspace.

    # Errors
    CargoError when cargo fails (its stderr passes through) or cannot be run.
    """
    try:
        result = subprocess.run(
            ["cargo", *args, "--manifest-path", str(root / "Cargo.toml")],
            stdout=subprocess.PIPE,
            text=True,
            errors="surrogateescape",
            check=False,
        )
    except OSError as error:
        print(f"check-deps: cannot run cargo ({error.strerror})", file=sys.stderr)
        raise CargoError from error
    if result.returncode != 0:
        raise CargoError
    return result.stdout


class Package(NamedTuple):
    """A workspace member."""

    id: str
    directory: Path
    test_helper: bool


def workspace(root: Path, *, private: bool) -> list[Package]:
    """The workspace members. In a public repository (private False), a
    test helper is a `publish = false` library (cargo metadata prints
    `publish = false` as an empty list) with no target of SHIPPED_KINDS
    that another member has as a dev-dependency, and that no other member
    reaches through normal or build dependencies (`kind` null or "build"),
    however many steps away: a helper a shipped crate depends on through
    another helper is shipped too. In a private one there is none.

    # Errors
    CargoError when cargo metadata fails or prints no metadata.
    """
    try:
        packages = json.loads(
            cargo(root, "metadata", "--format-version", "1", "--no-deps", "--offline")
        )["packages"]
        # Workspace members are path dependencies of each other.
        dev, edges = set(), {}
        for package in packages:
            directory = Path(package["manifest_path"]).parent
            edges[directory] = set()
            for dep in package["dependencies"]:
                if dep.get("path"):
                    if dep["kind"] == "dev":
                        # A crate's dev-dependency on itself (to test with
                        # features) makes it no helper.
                        if Path(dep["path"]) != directory:
                            dev.add(Path(dep["path"]))
                    else:
                        edges[directory].add(Path(dep["path"]))
        candidates = (
            set()
            if private
            else {
                Path(package["manifest_path"]).parent
                for package in packages
                if package["publish"] == []
                and not any(SHIPPED_KINDS & set(t["kind"]) for t in package["targets"])
            }
            & dev
        )
        shipped = reach(edges, set(edges) - candidates)
        members = []
        for package in packages:
            directory = Path(package["manifest_path"]).parent
            members.append(
                Package(
                    id=package["id"],
                    directory=directory,
                    test_helper=directory not in shipped,
                )
            )
    except (ValueError, KeyError, TypeError, AttributeError) as error:
        raise CargoError from error
    return members


def reach(edges: dict[Path, set[Path]], roots: set[Path]) -> set[Path]:
    """The roots and every member they reach along the edges."""
    seen, todo = set(roots), list(roots)
    while todo:
        for nxt in edges.get(todo.pop(), set()) - seen:
            seen.add(nxt)
            todo.append(nxt)
    return seen


def own_crates(root: Path, packages: list[Package], max_depth: int) -> set[str]:
    """The directories of the repository's own crates: workspace members at
    crates/<name> (max_depth 1), or with crates = grouped also
    crates/<group>/<name> (max_depth 2; .moru/rules/style.md). Only these
    are exempt; any other path crate (a vendored copy, a crate the workspace
    excludes, a member elsewhere, which check-structure.py rejects) is
    external.
    """
    crates = root / "crates"
    own = set()
    for package in packages:
        directory = package.directory
        if not directory.is_relative_to(crates):
            continue
        if 1 <= len(directory.relative_to(crates).parts) <= max_depth:
            own.add(str(directory))
    return own


def external(root: Path, roots: list[str], own: set[str], *flags: str) -> list[str]:
    """The external crates the roots (package ids) reach with these feature
    flags, sorted.

    # Errors
    CargoError when cargo tree fails: a failure must not read as an empty,
    allowed tree.
    """
    if not roots:
        return []
    targets = [arg for target in TARGETS for arg in ("--target", target)]
    packages = [arg for package in roots for arg in ("-p", package)]
    tree = cargo(
        root, "tree", *packages, "--locked", *targets, "-e", "normal,build", "--prefix", "none", "--format", "{p}",
        *flags,
    )  # fmt: skip
    names = set()
    for raw in tree.splitlines():
        line = raw.removesuffix(REPEATED)
        if not line:
            continue
        path = PATH_SUFFIX.search(line)
        if path and path.group(1) in own:
            continue
        names.add(VERSION_SUFFIX.sub("", line, count=1))
    return sorted(names)


def main() -> int:
    moru_conf.no_arguments()
    # The repository this copy belongs to, symlinks resolved, as cargo
    # prints its paths.
    root = Path(__file__).resolve().parent.parent.parent
    try:
        conf = moru_conf.parse(root)
    except moru_conf.ConfError as error:
        print(error, file=sys.stderr)
        return EXIT_ERROR
    try:
        allow, allow_default, malformed = allowed(root)
    except OSError as error:
        print(
            f"check-deps: {ALLOW_LIST}: cannot be read ({error.strerror})",
            file=sys.stderr,
        )
        return 1
    skip_default = conf.skip.get("deps-default")
    try:
        packages = workspace(root, private=conf.visibility == "private")
    except CargoError:
        print("check-deps: cargo metadata failed", file=sys.stderr)
        return 1
    own = own_crates(root, packages, max_depth=2 if conf.crates == "grouped" else 1)
    roots = [package.id for package in packages if not package.test_helper]
    status = 0
    for message in malformed:
        print(message, file=sys.stderr)
        status = 1
    for name in sorted(allow_default):
        if not name.startswith(MEMBER_PREFIX):
            print(
                f"check-deps: {ALLOW_LIST}: '{name}' is marked '{DEFAULT_MARK}', which only a crate of"
                f" another moru member ({MEMBER_PREFIX}*) may be",
                file=sys.stderr,
            )
            status = 1
    reached: set[str] = set()
    complete = True
    for mode, flags in (("default", ()), ("all-features", ("--all-features",))):
        try:
            deps = external(root, roots, own, *flags)
        except CargoError:
            print(f"check-deps: cargo tree failed ({mode})", file=sys.stderr)
            status = 1
            complete = False
            continue
        reached.update(deps)
        for dep in deps:
            # Default features: zero external crates, allow-listed or not
            # (.moru/rules/rust.md#dependencies).
            if mode == "default" and skip_default is None and dep not in allow_default:
                print(
                    f"check-deps: '{dep}' is in the default build; default features take no external crate"
                    " (move it behind a non-default feature; a crate of another moru member whose own"
                    f" default build pulls none is marked '{DEFAULT_MARK}' in {ALLOW_LIST})",
                    file=sys.stderr,
                )
                status = 1
            elif dep not in allow:
                print(
                    f"check-deps: '{dep}' ({mode}) is not in {ALLOW_LIST}",
                    file=sys.stderr,
                )
                status = 1
    # A tree that could not be read says nothing about what is left behind.
    for name in sorted(allow - reached) if complete else []:
        print(
            f"check-deps: {ALLOW_LIST}: '{name}' reaches no shipped build; remove its line",
            file=sys.stderr,
        )
        status = 1
    if skip_default is not None:
        print(f"check-deps: deps-default skipped (moru.conf: {skip_default})")
    if status == 0:
        print(f"check-deps: ok ({len(allow)} allowed external crates)")
    return status


if __name__ == "__main__":
    sys.exit(main())
