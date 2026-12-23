#!/usr/bin/env -S uv run --offline --no-python-downloads --no-config --quiet --no-project --managed-python --python >=3.15 python -S -E
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Read moru.conf, the file in a repository's root that says how the moru
common rules apply there (.moru/rules/README.md#how-these-rules-are-written).

The one parser of moru.conf: the bash scripts read it through moru-conf.sh,
which runs `moru_conf.py shell`, and the Python scripts import it.

    moru_conf.py shell <repository-root> [file]   bash assignments (below)
    moru_conf.py name <repository-root>           the repository's name
    moru_conf.py hooks <repository-root> [dir]    exit 0 when git runs the hooks
                                                  in dir (.moru/scripts/hooks)
    moru_conf.py release-tag                      the extended regex of a
                                                  release tag (RELEASE_TAG)

A malformed file exits 2 with the line and what was expected. Format, one
setting per line:

    visibility = private
    kind = rust,python
    python = lab
    moru = v0.1.0
    crates = grouped
    skip = deps-default  # <reason, required>
    guard_nice = 19
    guard_oom_score_adj = 1000
    guard_require_memory_cap = yes
    guard_min_free_disk = 3G

Settings (defaults first):
  visibility  public or private
  kind        the languages of the repository, separated by commas, the
              first at the root: rust (a Cargo workspace), python (a uv
              project: pyproject.toml and uv.lock); or plain (neither,
              alone). Rust, when listed, comes first; each later language
              names its directory (`python = <dir>`). Without Rust, a
              repository gets only the parts of moru that are not about
              Rust
  python      required when kind lists python after the first language,
              and refused otherwise: the Python project's directory
              (checked as the root's is with kind = python:
              .moru/rules/python.md), a relative path of lowercase names
  moru        the moru release tag the repository follows (vX.Y.Z); sync
              and check-moru require it
  crates      flat (every crate at crates/<name>/) or grouped (private
              Rust repositories only: also crates/<group>/<name>/)
  skip        a check turned off, with its reason in a comment
  guard_nice, guard_oom_score_adj, guard_require_memory_cap,
  guard_min_free_disk
              the repository's minimums for .moru/scripts/guard.sh (none
              by default), which applies the stricter of each and the
              user's resources.conf: the niceness (0-19), the
              out-of-memory preference (0-1000), yes to refuse a run
              without the memory cap, and the free disk (<n>M or <n>G) a
              run needs to start and must leave while it runs

Skippable: deps-default (default features may take external crates),
size (the size limit of a source file: check-size.py), version (the
version flow), docs (private repositories only: `missing_docs` left out
of the moru:lints region, for crates with no API outside the
repository), private (private repositories only: check-private.sh's scan
of file paths and contents, for one that holds secrets on purpose, whose
secret files secret-modes.sh then keeps closed), min-versions (private
repositories only: the `just min-versions` release gate, for crates with
no users outside the repository, always built --locked), mutants (private
repositories only: the `just mutants` release gate, for one whose machine
cannot take its many builds; verify-release leaves it out, and `just mutants`
still runs when asked); deps-default, docs, min-versions and mutants
only when kind lists rust.

A reason only has to be present: what it says is checked in review.

Every Python script of moru runs through its shebang, the first line of this
file: `uv run`, offline, on a Python uv installed (`uv python install`) that
satisfies requires-python, never one found on PATH (a session's activated
venv of another directory would run its own interpreter and `.pth` files;
an exported VIRTUAL_ENV still names one, which the Claude Code hooks drop:
claude-hook.sh), without its `site` module (`python -S`), so no environment is made and the
scripts load none of a project's (`uv run --script` would keep an environment
in uv's cache for each path a script runs from, and every clone is a new path),
and ignoring the PYTHON* variables of the caller's environment (`-E`: no module
is loaded from a PYTHONPATH, a Claude Code session's included, in place of the
standard library's; the sibling imports come from the script's own directory,
which -E keeps; bytecode goes to .moru/scripts/__pycache__/, ignored by the
.gitignore region, whatever PYTHONPYCACHEPREFIX or PYTHONDONTWRITEBYTECODE a
repository sets). Without uv, env reports the missing command (uv is a
prerequisite: .moru/rules/dependencies.md), and uv needs a writable cache. The
scripts need the Python of their requires-python; a member whose type checker
runs at an older Python (an approved exception, python.md#projects) leaves
.moru/ out of its type checks.
"""

import dataclasses
import os
import re
import shlex
import sys
from collections.abc import Iterator
from pathlib import Path

# A sibling in .moru/scripts/, found at run time; a member's type checker,
# run from the member's root, cannot resolve it.
import moru_repo  # type: ignore

MORU_URL = "https://github.com/nanticj/moru.git"
SKIPPABLE = (
    "deps-default",
    "size",
    "version",
    "docs",
    "private",
    "min-versions",
    "mutants",
)
RUST_ONLY_SKIPS = ("deps-default", "docs", "min-versions", "mutants")
KNOWN_KEYS = (
    "visibility",
    "kind",
    "python",
    "moru",
    "crates",
    "skip",
    "guard_nice",
    "guard_oom_score_adj",
    "guard_require_memory_cap",
    "guard_min_free_disk",
)
# A size in MiB or GiB, as guard.sh and resources.conf take it: up to 6
# digits stays within shell arithmetic (999999G).
SIZE = r"[1-9][0-9]{0,5}[MG]"
# A version (SemVer, no leading zeros: `0.01.0` is not a version) and a
# release tag `v<x.y.z>`, in a syntax both Python and extended regexes
# (grep -E, bash =~) read: the one definition for check-version.py, the
# pre-push hook and new-member.sh (`moru_conf.py release-tag`).
VERSION = r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
RELEASE_TAG = rf"v{VERSION}"
# Each single-valued key: the pattern its value must match, and the error's
# description of it.
VALUES = {
    "visibility": (r"public|private", "must be public or private"),
    "kind": (
        r"(rust|python|plain)(,(rust|python|plain))*",
        "must list rust, python or plain, separated by commas (rust,python)",
    ),
    # Lowercase names only: no `.` or `..`, no hidden or absolute path, so
    # the path stays inside the repository (check-structure.py refuses a
    # symbolic link that leads out).
    "python": (
        r"[a-z0-9][a-z0-9_-]*(/[a-z0-9][a-z0-9_-]*)*",
        "must be a relative path of lowercase names (lab, research/lab)",
    ),
    "moru": (RELEASE_TAG, "must be a release tag vX.Y.Z"),
    "crates": (r"flat|grouped", "must be flat or grouped"),
    "guard_nice": (r"1?[0-9]", "must be 0-19"),
    "guard_oom_score_adj": (r"0|[1-9][0-9]{0,2}|1000", "must be 0-1000"),
    "guard_require_memory_cap": (r"yes", "must be yes (leave it out for no)"),
    "guard_min_free_disk": (SIZE, "must be <n>M or <n>G"),
}
SETTING = re.compile(
    r"[ \t\n\v\f\r]*([a-z_]+)[ \t\n\v\f\r]*=[ \t\n\v\f\r]*([^ \t\n\v\f\r]+)[ \t\n\v\f\r]*"
)
BLANK = re.compile(r"[ \t\n\v\f\r]*")
# A setting whose value holds spaces (`kind = rust, python`), and the
# byte-order mark a Windows editor may write first.
SPACED = re.compile(r"[ \t]*([a-z_]+)[ \t]*=[ \t]*(\S.*\S)[ \t]*")
BOM = "\ufeff"


class ConfError(Exception):
    """A malformed moru.conf; the message names the line."""


@dataclasses.dataclass
class Conf:
    """The settings of one moru.conf, defaults filled in."""

    visibility: str = "public"
    kind: str = "rust"
    python: str = ""
    pin: str = ""
    crates: str = "flat"
    skip: dict[str, str] = dataclasses.field(default_factory=dict)
    guard: dict[str, str] = dataclasses.field(default_factory=dict)


def parse(root: Path, conf_file: Path | None = None) -> Conf:
    """The settings of <root>/moru.conf (or conf_file); defaults when it is missing.

    # Errors
    ConfError when the file is unreadable or malformed.
    """
    path = conf_file if conf_file is not None else root / "moru.conf"
    conf = Conf()
    if not path.exists():
        return conf
    if not path.is_file() or not os.access(path, os.R_OK):
        raise ConfError("moru.conf is not a readable file")
    seen: set[str] = set()
    for n, key, value, reason in settings(path, "moru.conf"):
        if key == "skip":
            add_skip(conf, n, value, reason)
            continue
        check_value(f"moru.conf:{n}", key, value, VALUES, known=KNOWN_KEYS, seen=seen)
        if key == "visibility":
            conf.visibility = value
        elif key == "kind":
            conf.kind = value
        elif key == "python":
            conf.python = value
        elif key == "moru":
            conf.pin = value
        elif key == "crates":
            conf.crates = value
        else:
            conf.guard[key.removeprefix("guard_")] = value
    check_combinations(conf)
    return conf


def settings(path: Path, label: str) -> Iterator[tuple[int, str, str, str]]:
    """(line number, key, value, comment) of each setting of a `key = value`
    file: moru.conf, and guard.sh's resources.conf (moru_resources.py).
    Lines split on LF only, as bash's `read` splits them, any bytes kept; a
    CR before the LF, blank lines and the text after a `#` are no setting.

    # Errors
    ConfError naming `label:<line>` for a line of another form; OSError
    when the file cannot be read.
    """
    lines = path.read_bytes().decode("utf-8", "surrogateescape").split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    for n, raw in enumerate(lines, 1):
        line, hash_sign, comment = raw.removesuffix("\r").partition("#")
        if BLANK.fullmatch(line):
            continue
        match = SETTING.fullmatch(line)
        if not match:
            raise ConfError(f"{label}:{n}: {malformed(line)}")
        yield n, match.group(1), match.group(2), comment if hash_sign else ""


def malformed(line: str) -> str:
    """What is wrong with a line that is not `key = value`, and its fix."""
    if line.startswith(BOM):
        return "starts with a byte-order mark (U+FEFF), which hides the first key; save the file as UTF-8 without one"
    spaced = SPACED.fullmatch(line)
    if spaced:
        return (
            f"a value holds no space, got {spaced[1]} = '{spaced[2]}': a list is written without "
            "spaces (kind = rust,python), a reason after '#'"
        )
    return f"expected 'key = value', got '{line}'"


def check_value(
    where: str,
    key: str,
    value: str,
    values: dict[str, tuple[str, str]],
    *,
    known: tuple[str, ...],
    seen: set[str],
) -> None:
    """Refuse an unknown key, a value its pattern in `values` does not match,
    and a key `seen` already holds; then add it there.

    # Errors
    ConfError naming `where` (a file and line).
    """
    if key not in values:
        raise ConfError(f"{where}: unknown key '{key}' (known: {', '.join(known)})")
    pattern, expected = values[key]
    if not re.fullmatch(pattern, value):
        raise ConfError(f"{where}: {key} {expected}, got '{value}'")
    if key in seen:
        raise ConfError(f"{where}: '{key}' is set twice")
    seen.add(key)


def add_skip(conf: Conf, n: int, value: str, reason: str) -> None:
    """Record `skip = <value>  # <reason>` from line n."""
    if value not in SKIPPABLE:
        raise ConfError(
            f"moru.conf:{n}: '{value}' cannot be skipped (only: {' '.join(SKIPPABLE)})"
        )
    if BLANK.fullmatch(reason):
        raise ConfError(
            f"moru.conf:{n}: skip = {value} needs its reason in a comment on the same line"
        )
    if value in conf.skip:
        raise ConfError(f"moru.conf:{n}: 'skip = {value}' is set twice")
    conf.skip[value] = reason.strip(" \t\n\v\f\r")


def check_combinations(conf: Conf) -> None:
    """Refuse settings that are valid alone but not together."""
    private = conf.visibility == "private"
    check_languages(conf)
    if conf.crates == "grouped" and (not private or not has_rust(conf)):
        raise ConfError(
            "moru.conf: crates = grouped needs visibility = private and kind listing rust"
        )
    if "docs" in conf.skip and not private:
        raise ConfError(
            "moru.conf: skip = docs needs visibility = private (a public crate documents its API)"
        )
    if "min-versions" in conf.skip and not private:
        raise ConfError(
            "moru.conf: skip = min-versions needs visibility = private "
            "(a public crate's users can resolve its minimum versions)"
        )
    if "mutants" in conf.skip and not private:
        raise ConfError(
            "moru.conf: skip = mutants needs visibility = private "
            "(a public crate's tests are checked by mutation testing before a release)"
        )
    if "private" in conf.skip and not private:
        raise ConfError(
            "moru.conf: skip = private needs visibility = private (a public repository is always checked)"
        )
    if not has_rust(conf):
        for rust_skip in RUST_ONLY_SKIPS:
            if rust_skip in conf.skip:
                raise ConfError(
                    f"moru.conf: skip = {rust_skip} applies to Rust only; remove it, or list rust in kind"
                )


def check_languages(conf: Conf) -> None:
    """The list in `kind`: the first language at the root, each later one in
    the directory its own key names."""
    names = languages(conf)
    if len(set(names)) != len(names):
        raise ConfError(f"moru.conf: kind = {conf.kind} lists a language twice")
    if "plain" in names and len(names) > 1:
        raise ConfError(
            f"moru.conf: kind = {conf.kind}: plain means no language and stands alone"
        )
    # moru's Rust checks (workspace, crates/, deps) read the root.
    if "rust" in names[1:]:
        raise ConfError(
            f"moru.conf: kind = {conf.kind}: rust comes first, at the root (kind = rust,python)"
        )
    later = "python" in names[1:]
    if later and not conf.python:
        raise ConfError(
            f"moru.conf: kind = {conf.kind} needs python = <dir>, the Python project's directory"
        )
    if conf.python and not later:
        raise ConfError(
            "moru.conf: python = <dir> is for python listed after the first language in kind (kind = rust,python); "
            "the first one is at the root"
        )


def languages(conf: Conf) -> list[str]:
    """The languages `kind` lists, the first at the root (`plain`: none)."""
    return conf.kind.split(",")


def has_rust(conf: Conf) -> bool:
    """Whether the repository is a Cargo workspace (kind lists rust)."""
    return "rust" in languages(conf)


def python_project(conf: Conf) -> str:
    """The directory of the repository's main Python project, relative to the
    root: `.` when python is first in kind, the `python` setting when it comes
    later, else empty."""
    return "." if languages(conf)[0] == "python" else conf.python


def no_arguments() -> None:
    """Exit 2 with a usage line when a script that takes no arguments is
    given some: an option meant for another script would otherwise pass
    unread."""
    if len(sys.argv) > 1:
        name = Path(sys.argv[0]).name
        print(
            f"usage: {name} (no arguments; got {shlex.join(sys.argv[1:])})",
            file=sys.stderr,
        )
        sys.exit(2)


def shell(conf: Conf) -> str:
    """Bash assignments of the settings, for moru-conf.sh to evaluate."""
    q = shlex.quote
    lines = [
        f"MORU_URL={q(MORU_URL)}",
        f"MORU_CONF_SKIPPABLE={q(' '.join(SKIPPABLE))}",
        f"conf_visibility={q(conf.visibility)}",
        f"conf_kind={q(conf.kind)}",
        f"conf_rust={q('yes' if has_rust(conf) else '')}",
        f"conf_pin={q(conf.pin)}",
        f"conf_crates={q(conf.crates)}",
        f"conf_python={q(python_project(conf))}",
    ]
    lines += [
        f"conf_guard_{key}={q(conf.guard.get(key, ''))}"
        for key in ("nice", "oom_score_adj", "require_memory_cap", "min_free_disk")
    ]
    skips = " ".join(f"[{q(k)}]={q(v)}" for k, v in conf.skip.items())
    lines.append(f"declare -gA conf_skip=({skips})")
    return "\n".join(lines) + "\n"


def main(argv: list[str]) -> int:
    match argv:
        case ["shell", root, *file] if len(file) <= 1:
            try:
                conf = parse(Path(root), Path(file[0]) if file else None)
            except ConfError as error:
                print(error, file=sys.stderr)
                return 2
            sys.stdout.write(shell(conf))
            return 0
        case ["name", root]:
            print(moru_repo.repo_name(Path(root)))
            return 0
        case ["hooks", root, *hooks] if len(hooks) <= 1:
            return 0 if moru_repo.hooks_enabled(Path(root), *hooks) else 1
        case ["release-tag"]:
            print(RELEASE_TAG)
            return 0
    print(
        "usage: moru_conf.py shell <repository-root> [file] | name <repository-root> | hooks <repository-root> [dir] | release-tag",
        file=sys.stderr,
    )
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
