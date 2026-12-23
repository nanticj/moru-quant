#!/usr/bin/env -S uv run --offline --no-python-downloads --no-config --quiet --no-project --managed-python --python >=3.15 python -S -E
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Build against another member's working tree instead of its release on
crates.io, for a change that spans both (.moru/rules/rust.md#dependencies).

    .moru/scripts/dev-link.py <path to the other member>
    .moru/scripts/dev-link.py --unlink

Linking patches each crate of that member this repository uses, from
crates.io or from a git tag (`[patch.crates-io]` and `[patch."<git url>"]`
in `.cargo/config.toml`, which git ignores), and updates Cargo.lock to it;
linking another member adds to the patch.
Unlinking removes the file and resolves those crates from the registry
again, at the newest version their requirements accept (not the one
locked before the link: the change was built against the newer code),
which fails while the version this repository needs is not published
there. While a link is active, `just verify` and the pre-push
hook fail (check-lock.py). Exit 1 on an error, 2 on a usage error.

Limit: a crate this repository already takes by path, itself or through
another path dependency, is linked too, since Cargo.lock names a source for
neither it nor a patched one; its patch has no effect, and `just verify`
fails until `just dev-unlink`.
"""

import json
import subprocess
import sys
import tomllib
from pathlib import Path

# A sibling in .moru/scripts/, found at run time; a member's type checker,
# run from the member's root, cannot resolve it.
import moru_patch  # type: ignore

EXIT_USAGE = 2
CONFIG = ".cargo/config.toml"
# The first line of a config this script wrote; any other is never touched.
MARK = "# Written by .moru/scripts/dev-link.py; `just dev-unlink` removes it."
REGISTRY = "crates-io"
GIT_PREFIX = "git+"
# The highest code point a TOML `\uXXXX` escape writes.
U_MAX = 0xFFFF

# Links: the patch table (REGISTRY or a git URL), then crate name to path.
Links = dict[str, dict[str, str]]


class LinkError(Exception):
    """An error already worded for the user."""


def run(args: list[str], cwd: Path) -> str:
    """The standard output of a command; its stderr passes through.

    # Errors
    LinkError when it cannot be run or fails.
    """
    try:
        result = subprocess.run(
            args, cwd=cwd, stdout=subprocess.PIPE, text=True, check=False
        )
    except OSError as error:
        raise LinkError(f"cannot run {args[0]} ({error.strerror})") from error
    if result.returncode != 0:
        raise LinkError(f"'{' '.join(args[:2])}' failed in {cwd} (above)")
    return result.stdout


def current(root: Path) -> Links:
    """The crates the config patches now, by patch table; empty without one.

    # Errors
    LinkError when the config was not written by this script, or is
    tracked by git.
    """
    path = root / CONFIG
    # cargo reads a legacy `.cargo/config` in place of config.toml.
    if (root / ".cargo/config").exists():
        raise LinkError(
            ".cargo/config exists; cargo would read it instead of the dev-link config"
        )
    if not path.exists():
        return {}
    tracked = subprocess.run(
        ["git", "ls-files", "--error-unmatch", CONFIG],
        cwd=root,
        capture_output=True,
        check=False,
    )
    text = path.read_text(encoding="utf-8")
    if tracked.returncode == 0 or not text.startswith(MARK + "\n"):
        raise LinkError(
            f"{CONFIG} is this repository's own; dev-link writes only a config it wrote"
        )
    links: Links = {}
    for table, name, crate_path in moru_patch.patch_paths(tomllib.loads(text)):
        links.setdefault(table, {})[name] = crate_path
    return links


def patch_table(source: str | None, name: str, before: Links) -> str:
    """The patch table for a Cargo.lock source: the git URL without its
    `?tag=` query and `#commit` (the form a dependency names), else
    crates.io's. A crate with no source is already patched: it keeps its
    table, or is taken for one from crates.io."""
    if source is None:
        return next(
            (table for table, crates in before.items() if name in crates), REGISTRY
        )
    if source.startswith(GIT_PREFIX):
        return source.removeprefix(GIT_PREFIX).split("?")[0].split("#")[0]
    return REGISTRY


def merge(a: Links, b: Links) -> Links:
    """Both sets of links; b wins for a crate in both."""
    return {table: a.get(table, {}) | b.get(table, {}) for table in a.keys() | b.keys()}


def toml_string(text: str) -> str:
    """The text as a TOML basic string, in ASCII.

    # Errors
    LinkError when it holds bytes that are not UTF-8 (a path), which TOML
    cannot hold.
    """
    try:
        text.encode("utf-8")
    except UnicodeEncodeError as error:
        raise LinkError(
            f"{text!r} is not valid UTF-8, which a cargo config cannot hold; rename it"
        ) from error
    out = []
    for char in text:
        if char in '"\\':
            out.append("\\" + char)
        elif char.isascii() and char.isprintable():
            out.append(char)
        # TOML has no surrogate pairs: a character beyond \u's reach takes \U.
        elif ord(char) > U_MAX:
            out.append(f"\\U{ord(char):08X}")
        else:
            out.append(f"\\u{ord(char):04X}")
    return '"' + "".join(out) + '"'


def write(root: Path, links: Links) -> None:
    """Write the config for these links, or remove it when there are none.

    # Errors
    LinkError when a path cannot be written in TOML.
    """
    path = root / CONFIG
    if not any(links.values()):
        path.unlink(missing_ok=True)
        return
    lines = [MARK]
    for table in sorted(links):
        crates = links[table]
        lines.append(f"[patch.{toml_string(table)}]")
        lines += [
            f"{name} = {{ path = {toml_string(crates[name])} }}"
            for name in sorted(crates)
        ]
    path.parent.mkdir(exist_ok=True)
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def restore(root: Path, links: Links, lock: bytes) -> None:
    """Put back the config and Cargo.lock as they were before a failed link
    (cargo records a patch it did not use in Cargo.lock)."""
    write(root, links)
    (root / "Cargo.lock").write_bytes(lock)


def link(root: Path, other: Path) -> None:
    """Patch the crates of the member at `other` that Cargo.lock names.

    # Errors
    LinkError when cargo fails or this repository uses none of them.
    """
    metadata = json.loads(
        run(
            [
                "cargo",
                "metadata",
                "--format-version",
                "1",
                "--no-deps",
                "--manifest-path",
                str(other / "Cargo.toml"),
            ],
            root,
        )
    )
    # Not this workspace's own crates: one may share a name with the other
    # member's (an unpublished helper), and cargo never uses such a patch.
    own = json.loads(
        run(["cargo", "metadata", "--format-version", "1", "--no-deps"], root)
    )["packages"]
    lock_packages = tomllib.loads((root / "Cargo.lock").read_text(encoding="utf-8"))[
        "package"
    ]
    own_names = {package["name"] for package in own}
    paths = {
        p["name"]: str(Path(p["manifest_path"]).parent) for p in metadata["packages"]
    }
    before, lock = current(root), (root / "Cargo.lock").read_bytes()
    found: Links = {}
    locked = []
    for package in lock_packages:
        name = package["name"]
        if name in paths and name not in own_names:
            found.setdefault(patch_table(package.get("source"), name, before), {})[
                name
            ] = paths[name]
            if package.get("source") is not None:
                locked.append(f"{name}@{package['version']}")
    if not found:
        raise LinkError(f"Cargo.lock names no crate of {other}; nothing to link")
    write(root, merge(before, found))
    try:
        # Cargo.lock keeps the version it locked while that still meets the
        # requirement, and a newer one on the path would go unused. One call:
        # updating one crate can carry a sibling along, whose old spec would
        # then match nothing.
        if locked:
            run(
                ["cargo", "update"]
                + [arg for spec in locked for arg in ("--package", spec)],
                root,
            )
        # Every feature: a crate behind one the default build leaves off is used too.
        resolved = json.loads(
            run(["cargo", "metadata", "--format-version", "1", "--all-features"], root)
        )["packages"]
    except LinkError:
        restore(root, before, lock)
        raise
    # cargo only warns about a patch it does not use (a version this
    # repository does not accept): undo it rather than report a link.
    found_paths = {path for crates in found.values() for path in crates.values()}
    linked = {
        p["name"]
        for p in resolved
        if p["source"] is None and str(Path(p["manifest_path"]).parent) in found_paths
    }
    names = {name for crates in found.values() for name in crates}
    if unused := sorted(names - linked):
        restore(root, before, lock)
        raise LinkError(
            f"cargo did not use {', '.join(unused)} from {other} (does its version meet the requirement?)"
        )
    print(
        f"dev-link: {', '.join(sorted(names))} from {other}; `just dev-unlink` before committing for develop"
    )


def unlink(root: Path) -> None:
    """Remove the config and resolve the crates it patched from the registry.

    # Errors
    LinkError when cargo cannot resolve them there.
    """
    links = current(root)
    write(root, {})
    if any(links.values()):
        run(["cargo", "metadata", "--format-version", "1"], root)
    names = sorted({name for crates in links.values() for name in crates})
    print(f"dev-unlink: {', '.join(names) or 'nothing was linked'}")


def main(argv: list[str]) -> int:
    root = Path(__file__).resolve().parent.parent.parent
    if argv != ["--unlink"] and (len(argv) != 1 or argv[0].startswith("-")):
        print("usage: dev-link.py <path to another member> | --unlink", file=sys.stderr)
        return EXIT_USAGE
    try:
        if argv == ["--unlink"]:
            unlink(root)
        else:
            other = Path(argv[0]).resolve()
            # check-lock.py takes a crate under the root for this repository's own.
            if other.is_relative_to(root):
                raise LinkError(
                    f"{other} is inside this repository; check out the other member outside it"
                )
            link(root, other)
    except (LinkError, OSError, ValueError, KeyError) as error:
        print(f"dev-link: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
