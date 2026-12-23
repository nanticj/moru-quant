#!/usr/bin/env -S uv run --offline --no-python-downloads --no-config --quiet --no-project --managed-python --python >=3.15 python -S -E
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""No branch or release tag pushed builds against a local path outside the
repository (.moru/rules/rust.md#dependencies): every `Cargo.toml` of the
commit it points at, and its root `.cargo/config.toml`, names a dependency,
patch or replacement by a `path` inside the repository, or by none, and no
git source on the machine (`git = "file:…"`); each `Cargo.toml` also takes
its workspace members, its targets' source files (`[lib]`, `[[bin]]`,
`[[test]]`, `[[bench]]`, `[[example]]` `path`) and its build script
(`[package] build`) from inside the repository. The
pre-push hook runs it on that commit of each ref it pushes, so a release
deployed against local moru checkouts (.moru/rules/releasing.md#distribution)
is refused when it is pushed later with a newer one, whatever the working
tree holds; `check-lock.py --push` checks the working tree's Cargo.lock.

    .moru/scripts/check-paths.py <ref> <commit>

The objects are read from git, so it needs neither cargo nor a checkout of
the commit. A path is judged as written, without resolving symlinks: one
that leaves the repository's top directory (`..` past it, or absolute) is
refused. Exit 1 on a finding or when git or a manifest fails, 2 on a usage
error.

Only the tip of each ref is read, not every commit the push sends: a path
committed and removed again before the push stays in the pushed history
(switch develop to the released version, and squash the unpushed commits,
before pushing). A path into a checkout nested in the repository (under
`.local/`) is inside the top directory, so not refused here (check-lock.py
refuses it on the working tree). Not read: the legacy `.cargo/config` name
(as in check-lock.py) and the rarer ways cargo reaches a path (a
`.cargo/config.toml` below the root, its `paths = [...]`, its `[source]`
and `[registries]` entries naming a directory or a `file:` URL,
`[package] workspace`, a workspace's `exclude` and `default-members`, which
add no crate to the build, a manifest that is a symlink). A `[patch]` in a
member's manifest, which cargo ignores, is refused all the same, and so is
any committed `Cargo.toml` that is not TOML, as check-moru.py refuses it.
"""

import posixpath
import subprocess
import sys
import tomllib
from collections.abc import Iterator

# A sibling in .moru/scripts/, found at run time; a member's type checker,
# run from the member's root, cannot resolve it.
import moru_patch  # type: ignore

EXIT_USAGE = 2
MANIFEST = "Cargo.toml"
CONFIG = ".cargo/config.toml"
# The dependency tables of a manifest, at its top or under `target.<cfg>`;
# cargo still reads the underscore spellings.
DEPENDENCY_TABLES = (
    "dependencies",
    "dev-dependencies",
    "build-dependencies",
    "dev_dependencies",
    "build_dependencies",
)
# A regular file in a git tree (git ls-tree's mode); a symlink is not read.
REGULAR = ("100644", "100755")
# A manifest's target tables: one `[lib]`, and arrays of the others.
TARGET_TABLES = ("lib", "bin", "test", "bench", "example")
# A git URL that names a repository on the machine (cargo takes `file:`).
LOCAL_GIT = "file:"


# Apart from the other git() helpers, as moru_repo.py says.
def git(*args: str) -> bytes:
    """A git command's output.

    # Errors
    OSError when git cannot run; subprocess.CalledProcessError when it fails.
    """
    return subprocess.run(
        ["git", "--no-optional-locks", *args], capture_output=True, check=True
    ).stdout


def entries(table: object) -> Iterator[tuple[str, object]]:
    """The (name, entry) pairs of a TOML table, none for another value."""
    if isinstance(table, dict):
        yield from table.items()


def manifest_tables(document: dict[str, object]) -> list[object]:
    """The tables of a manifest that name crates: dependencies (at the top,
    under each target and the workspace's) and replacements; patches are
    read by moru_patch."""
    tables = [document.get(name) for name in DEPENDENCY_TABLES]
    for _, target in entries(document.get("target")):
        if isinstance(target, dict):
            tables += [target.get(name) for name in DEPENDENCY_TABLES]
    workspace = document.get("workspace")
    if isinstance(workspace, dict):
        tables.append(workspace.get("dependencies"))
    return [*tables, document.get("replace")]


def paths(tables: list[object]) -> Iterator[tuple[str, str]]:
    """The (what, path) pairs the tables name by `path`, what being the
    crate's name quoted."""
    for table in tables:
        for crate, entry in entries(table):
            if isinstance(entry, dict) and isinstance(entry.get("path"), str):
                yield f"'{crate}'", entry["path"]


def local_git(tables: list[object]) -> Iterator[tuple[str, str]]:
    """The (what, URL) pairs of the tables' git sources on the machine."""
    for table in tables:
        for crate, entry in entries(table):
            url = entry.get("git") if isinstance(entry, dict) else None
            # cargo drops the spaces around a URL before it reads it.
            if isinstance(url, str) and url.strip().lower().startswith(LOCAL_GIT):
                yield f"'{crate}'", url


def strings(value: object) -> list[str]:
    """A string as a list of one, the strings of a list, else none."""
    if isinstance(value, str):
        return [value]
    return (
        [item for item in value if isinstance(item, str)]
        if isinstance(value, list)
        else []
    )


def own_paths(document: dict[str, object]) -> Iterator[tuple[str, str]]:
    """The (what, path) pairs of a manifest's workspace members, targets'
    source files and build script."""
    workspace = document.get("workspace")
    if isinstance(workspace, dict):
        for member in strings(workspace.get("members")):
            yield "a workspace member", member
    for kind in TARGET_TABLES:
        found = document.get(kind)
        for target in found if isinstance(found, list) else [found]:
            if isinstance(target, dict):
                for path in strings(target.get("path")):
                    yield f"its {kind} target", path
    package = document.get("package")
    if isinstance(package, dict):
        for path in strings(package.get("build")):
            yield "its build script", path


def outside(base: str, path: str) -> bool:
    """Whether `path`, written in the directory `base` of the repository,
    leaves the repository's top directory."""
    if posixpath.isabs(path):
        return True
    joined = posixpath.normpath(posixpath.join(base, path))
    return joined == ".." or joined.startswith("../")


def main(argv: list[str]) -> int:
    match argv:
        case [ref, commit]:
            pass
        case _:
            print("usage: check-paths.py <ref> <commit>", file=sys.stderr)
            return EXIT_USAGE
    try:
        listing = git("ls-tree", "-r", "-z", "--full-tree", commit).split(b"\0")
    except (OSError, subprocess.CalledProcessError) as error:
        print(f"check-paths: cannot list the files of {ref} ({error})", file=sys.stderr)
        return 1
    status = 0
    for line in filter(None, listing):
        meta, _, raw_name = line.partition(b"\t")
        mode, kind, oid = meta.decode().split()
        name = raw_name.decode(errors="surrogateescape")
        is_config = name == CONFIG
        if (
            kind != "blob"
            or mode not in REGULAR
            or not (is_config or posixpath.basename(name) == MANIFEST)
        ):
            continue
        try:
            # cargo accepts a leading byte-order mark, so it is dropped.
            document = tomllib.loads(git("cat-file", "blob", oid).decode("utf-8-sig"))
        except (
            OSError,
            subprocess.CalledProcessError,
            UnicodeDecodeError,
            tomllib.TOMLDecodeError,
        ) as error:
            print(f"check-paths: {ref}: cannot read {name} ({error})", file=sys.stderr)
            status = 1
            continue
        # cargo reads a config's paths from the directory above `.cargo/`.
        base = "." if is_config else posixpath.dirname(name) or "."
        tables = [] if is_config else manifest_tables(document)
        named = list(paths(tables))
        named += [
            (f"'{crate}'", path) for _, crate, path in moru_patch.patch_paths(document)
        ]
        if not is_config:
            named += own_paths(document)
        for what, path in named:
            if outside(base, path):
                print(
                    f"check-paths: {ref}: {name} takes {what} from {path}, a local path outside the "
                    "repository: what is pushed never builds against one; switch to its released version "
                    "(.moru/rules/rust.md#dependencies)",
                    file=sys.stderr,
                )
                status = 1
        patches = document.get("patch")
        for what, url in local_git(
            [*tables, *(patches.values() if isinstance(patches, dict) else [])]
        ):
            print(
                f"check-paths: {ref}: {name} takes {what} from the git repository {url} on this "
                "machine: what is pushed never builds against one; switch to its released version "
                "(.moru/rules/rust.md#dependencies)",
                file=sys.stderr,
            )
            status = 1
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
