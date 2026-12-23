"""Generated regions and the MANIFEST, as moru's sync writes them and
check-moru.py reads them: one definition of both, so they cannot drift.

A region is the lines from its start marker to its end marker, inclusive.
Files whose comments start with `#` (TOML, .gitignore, .gitattributes) mark
it `# >>> moru:<name>` … `# <<< moru:<name>`; Markdown and llms.txt mark it
`<!-- >>> moru:<name> -->` … `<!-- <<< moru:<name> -->`. Lines are split on
LF only (a CR stays part of its line) and read as bytes. A JSON file
(.claude/settings.json) has no markers: its region is moru's part, as
moru_settings.py defines it.

A MANIFEST path loses leading and trailing spaces and tabs (moru generates
no such path).
"""

import re
from collections.abc import Iterator

import moru_settings

HASH_MARKED_FILES = (".gitignore", ".gitattributes")
# The MANIFEST of a repository that follows moru, from its root: the hashes
# of what a sync generated, and the mark of a repository with copies of
# .moru/ (.moru/rules/README.md#source-of-truth).
MANIFEST = ".moru/MANIFEST"
# The line sync writes in place of `missing_docs` for skip = docs, and
# check-moru.py looks for.
DOCS_OFF = b"# missing_docs: off (moru.conf: skip = docs)"
# The fields of a MANIFEST line are separated by runs of spaces or tabs.
FIELD_SEPARATOR = re.compile(rb"[ \t]+")
# Any Markdown region's start marker, its name captured (`markers`).
START_MARKDOWN = re.compile(rb"<!-- >>> moru:(\S+?)(?: |-->)")


def lines(data: bytes) -> list[bytes]:
    """The lines of a file, split on LF only: a last line without a final
    newline counts."""
    return data.split(b"\n")[: -1 if data.endswith(b"\n") else None]


def hash_marked(path: str) -> bool:
    """Whether the file's regions use `#` markers."""
    return path.endswith(".toml") or path in HASH_MARKED_FILES


def markers(path: str, name: str) -> tuple[re.Pattern[bytes], re.Pattern[bytes]]:
    """The start and end marker patterns of region `name` in `path`, matched
    at the start of a line (`.match`), exactly by name (no prefix matches)."""
    n = re.escape(name.encode())
    if hash_marked(path):
        return re.compile(rb"# >>> moru:" + n + rb"( |$)"), re.compile(
            rb"# <<< moru:" + n + rb"$"
        )
    return re.compile(rb"<!-- >>> moru:" + n + rb"( |-->)"), re.compile(
        rb"<!-- <<< moru:" + n + rb" -->$"
    )


def named(data: bytes) -> list[str]:
    """The names of the regions whose start markers a Markdown file (or
    llms.txt) holds, in order, each once."""
    found = (START_MARKDOWN.match(line) for line in lines(data))
    return list(
        dict.fromkeys(
            match[1].decode(errors="surrogateescape") for match in found if match
        )
    )


def count(data: bytes, pattern: re.Pattern[bytes]) -> int:
    """The number of lines the pattern matches."""
    return sum(1 for line in lines(data) if pattern.match(line))


def is_json(path: str) -> bool:
    """Whether the file's region is told by content, not by markers."""
    return path.endswith(".json")


def present(data: bytes, path: str, name: str) -> bool:
    """Whether the file holds region `name` (a JSON file: any part of moru's)."""
    if is_json(path):
        return moru_settings.region(data) != moru_settings.region(b"")
    return count(data, markers(path, name)[0]) > 0


def region(data: bytes, path: str, name: str) -> bytes:
    """Region `name` of the file `path`, its markers included, each line
    ending in a newline: an end marker is looked for from the line after
    the start on, and a region repeats if its start marker does. A missing
    final newline is not an edit. A JSON file's region is moru's part of it
    (moru_settings.region)."""
    if is_json(path):
        return moru_settings.region(data)
    start, end = markers(path, name)
    out: list[bytes] = []
    inside = False
    for line in lines(data):
        if not inside and start.match(line):
            inside = True
            out.append(line + b"\n")
        elif inside:
            out.append(line + b"\n")
            inside = not end.match(line)
    return b"".join(out)


def manifest_source(data: bytes) -> str:
    """Where a MANIFEST's copies come from, as its source line records it
    (`moru@<commit> <release>`), or "" without one."""
    text = data.decode("utf-8", errors="surrogateescape")
    line = next((line for line in text.split("\n") if line.startswith("# source ")), "")
    return line.removeprefix("# source ").strip()


def manifest_problems(data: bytes) -> list[str]:
    """What makes a MANIFEST unusable, one line each, or none: CRLF line
    endings (the CR would end every path), and a path that is not a plain
    relative path inside the repository (absolute, or with an empty, `.` or
    `..` part), which a sync would otherwise remove as a stale copy outside
    the repository, or a `#` with no region name after it."""
    problems = []
    if any(line.endswith(b"\r") for line in lines(data)):
        problems.append("it has CRLF line endings")
    for _, path in manifest_entries(data):
        file, mark, name = path.partition("#")
        if path.startswith("/") or any(p in ("", ".", "..") for p in file.split("/")):
            problems.append(f"'{path}' is not a relative path inside the repository")
        elif mark and not name:
            problems.append(f"'{path}' names no region after its '#'")
    return problems


def manifest_entries(data: bytes) -> Iterator[tuple[str, str]]:
    """The (hash, path) entries of a MANIFEST; `path#name` names a region.
    Comment lines (`#`) and blank lines are skipped."""
    for line in lines(data):
        hash_, path = [*FIELD_SEPARATOR.split(line.strip(b" \t"), maxsplit=1), b""][:2]
        if hash_ and not hash_.startswith(b"#"):
            yield (
                hash_.decode(errors="surrogateescape"),
                path.decode(errors="surrogateescape"),
            )
