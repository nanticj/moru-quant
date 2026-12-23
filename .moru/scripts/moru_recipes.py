#!/usr/bin/env -S uv run --offline --no-python-downloads --no-config --quiet --no-project --managed-python --python >=3.15 python -S -E
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Check that the recipes of this repository's justfile, with the files it
imports, stay short (.moru/rules/code.md#code, `just verify`): the body of
a shebang or `[script]` recipe holds at most MAX_SHEBANG_LINES lines.

    .moru/scripts/moru_recipes.py

A recipe body is not a file formats.sh sees, so shellcheck and shfmt never
read it; a longer body moves into a script, which formats.sh formats and
lints, and the recipe calls it. The recipes are read with
`just --dump --dump-format json`, as just parses them, imports merged; a
finding names the file that defines the recipe. moru's own
scripts/check-recipes.py uses findings() for its justfile and the shared
recipe files. Exit 1 on a finding or when the root has no justfile, 2 when
the repository cannot be found or an argument is given (it takes none).

A recipe of a `mod` module is read too, and named by its module's file;
a file outside the repository is named by a relative path with `..`.
A recipe from a file imported with a path that holds a quote is named by
the importing file (just's escapes in quoted strings are not parsed). Only
the names justfile, Justfile and .justfile are tried, with a clear error
otherwise, though just matches the name in any case. With
`set allow-duplicate-recipes`, a recipe is named by the first file that
defines it. That setting lets a file replace a recipe it imports (moru's
justfile replaces shared ones), and would also hide a recipe defined
twice in one file, where just keeps the last: a recipe defined twice in
one file, the justfile, a file it imports or a module's, is a finding,
unless all but one are for other platforms than Linux (`[macos]`). Text
between triple quotes or triple backticks is not read for recipes; a plain
string over several lines is read as written, and so is a lone triple quote
in a comment or a recipe's body, which pairs with the next (a false
finding, or headers between them not read): avoided by writing the string
with triple quotes, or the comment or body without them. An attribute line
is read by its brackets, so one holding `]` in a string (`[doc("a]b")]`)
is not read as one: its platform attribute then goes unseen.
"""

import json
import os
import re
import subprocess
import sys
from collections.abc import Iterator
from pathlib import Path

# A sibling in .moru/scripts/, found at run time; a member's type checker,
# run from the member's root, cannot resolve it.
import moru_conf  # type: ignore
import moru_repo  # type: ignore

EXIT_ERROR = 2
# The shebang, `set -euo pipefail` and three commands: enough to check a
# precondition and run one or two tools; a loop or a branch with more than
# that belongs in a script, where it is linted.
MAX_SHEBANG_LINES = 5
IMPORT = re.compile(r"""^import\??[ \t]+['"]([^'"]+)['"]""", re.MULTILINE)
# A recipe's header line: its name at the start of a line, then its
# parameters and the colon (`:=` is an assignment).
HEADER = re.compile(
    r"^@?([A-Za-z_][A-Za-z0-9_-]*)(?=[ \t:])[^:\n]*:(?!=)", re.MULTILINE
)
# A multi-line string, in which a line at column 0 is no recipe's header.
MULTILINE_STRING = re.compile(r"\'\'\'.*?\'\'\'|\"\"\".*?\"\"\"|```.*?```", re.DOTALL)
# A line of attributes above a recipe: `[a]` or `[a, b("x")]`, and maybe a
# comment.
ATTRIBUTES = re.compile(r"\[([^\]\n]*)\][ \t]*(?:#.*)?")
# The attributes that enable a recipe on some platforms alone, and those of
# them under which it runs on Linux (code.md: Linux only); just takes
# `[linux] x` and `[macos] x` without allow-duplicate-recipes, not `[linux] x`
# and `[unix] x` (Verified: just 1.40.0, 2026-12-22).
PLATFORMS = frozenset(
    [
        "android",
        "dragonfly",
        "freebsd",
        "linux",
        "macos",
        "netbsd",
        "openbsd",
        "unix",
        "windows",
    ]
)
ON_LINUX = frozenset(["linux", "unix"])


def sources(path: Path) -> Iterator[tuple[Path, str]]:
    """(file, text) of the justfile and the files it imports, at any depth."""
    pending, seen = [path], set()
    while pending:
        candidate = pending.pop(0)
        if candidate in seen or not candidate.is_file():
            continue
        seen.add(candidate)
        text = candidate.read_text(encoding="utf-8")
        yield candidate, text
        pending += [candidate.parent / match for match in IMPORT.findall(text)]


def defined_in(name: str, path: Path, root: Path) -> str:
    """The file that defines the recipe, relative to root: the one given,
    or a file it imports, at any depth (a dump merges the imported recipes
    into the importer's). The name is followed by a space or tab (before a
    parameter) or by the colon, so `name` does not match the header of
    `name-other`."""
    header = re.compile(rf"^@?{re.escape(name)}(?=[ \t:])[^:\n]*:(?!=)", re.MULTILINE)
    for candidate, text in sources(path):
        if header.search(text):
            return os.path.relpath(candidate, root)
    return os.path.relpath(path, root)


def headers(text: str) -> list[str]:
    """The recipes a justfile's text defines that run on Linux: those with
    no platform attribute above them, or one of ON_LINUX; a line inside a
    multi-line string is no header."""
    lines = MULTILINE_STRING.sub(lambda m: "\n" * m[0].count("\n"), text).split("\n")
    found = []
    attributes: set[str] = set()
    for line in lines:
        if listed := ATTRIBUTES.fullmatch(line):
            for attribute in listed[1].split(","):
                attributes.add(attribute.split("(", 1)[0].strip())
            continue
        platforms = attributes & PLATFORMS
        if (header := HEADER.match(line)) and (not platforms or platforms & ON_LINUX):
            found.append(header[1])
        attributes = set()
    return found


def duplicates(path: Path, root: Path) -> list[str]:
    """The recipes defined twice in one file, among the justfile and the
    files it imports, at any depth: twice for Linux (headers)."""
    problems: list[str] = []
    for candidate, text in sources(path):
        names = headers(text)
        problems += [
            f"{os.path.relpath(candidate, root)}: recipe '{name}' is defined "
            f"{names.count(name)} times; keep one"
            for name in sorted(set(names))
            if names.count(name) > 1
        ]
    return problems


def module_sources(module: dict) -> list[Path]:
    """The files of the `mod` modules a dumped justfile declares, at any depth."""
    out = []
    for _, sub in sorted(module.get("modules", {}).items()):
        out += [Path(sub["source"]), *module_sources(sub)]
    return out


def findings(path: Path, root: Path) -> list[str]:
    """The shebang and `[script]` recipes too long in one justfile and the files it
    imports, each named by its file relative to root."""
    dump = subprocess.run(
        [
            "just",
            "--justfile",
            str(path),
            "--working-directory",
            str(root),
            "--dump",
            "--dump-format",
            "json",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if dump.returncode != 0:
        return [
            f"{os.path.relpath(path, root)}: just cannot read it: {dump.stderr.strip()}"
        ]
    module = json.loads(dump.stdout)
    problems = module_findings(module, path, root)
    for source in [path, *module_sources(module)]:
        problems += duplicates(source, root)
    return problems


def module_findings(module: dict, path: Path, root: Path) -> list[str]:
    """The shebang and `[script]` recipes too long in one dumped justfile or module (path:
    its file) and in the modules it declares, each of which the dump gives
    with its own source file."""
    problems = []
    for name, recipe in sorted(module["recipes"].items()):
        lines = [line for line in recipe["body"] if line]
        script = recipe["shebang"] or any(
            attribute == "script"
            or (isinstance(attribute, dict) and "script" in attribute)
            for attribute in recipe["attributes"]
        )
        if script and len(lines) > MAX_SHEBANG_LINES:
            problems.append(
                f"{defined_in(name, path, root)}: recipe '{name}' has {len(lines)} lines, at most "
                f"{MAX_SHEBANG_LINES} in a shebang or [script] recipe; move its body into a script, which formats.sh "
                "lints, and call it"
            )
    for _, sub in sorted(module.get("modules", {}).items()):
        problems += module_findings(sub, Path(sub["source"]), root)
    return problems


def main() -> int:
    moru_conf.no_arguments()
    root = moru_repo.toplevel("recipes")
    if root is None:
        return EXIT_ERROR
    # The names just's documentation gives; pre-push looks for the same.
    justfile = next(
        (
            root / name
            for name in ("justfile", "Justfile", ".justfile")
            if (root / name).is_file()
        ),
        None,
    )
    if justfile is None:
        print(
            "recipes: no justfile (justfile, Justfile or .justfile) at the root",
            file=sys.stderr,
        )
        return 1
    problems = findings(justfile, root)
    for problem in problems:
        print(f"recipes: {problem}", file=sys.stderr)
    if problems:
        return 1
    print(
        f"recipes: ok (shebang and [script] recipes within {MAX_SHEBANG_LINES} lines)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
