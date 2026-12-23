#!/usr/bin/env -S uv run --offline --no-python-downloads --no-config --quiet --no-project --managed-python --python >=3.15 python -S -E
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Every path a repository's documents and script comments name exists
(.moru/rules/documentation.md#principles, *Changes update every
statement*): a renamed or removed file, or a heading whose anchor changed,
fails here, so no statement is left pointing at it (just verify).

    .moru/scripts/check-refs.py

Read, from the repository's top directory wherever in it the check runs:
the repository's own files, tracked or untracked but not ignored, that are
text (not `-text` in .gitattributes: bytes kept exactly) and written for
the repository (not `-moru-width`: pages kept as written, whose paths are
their source's; .moru/rules/style.md#formats); not `.moru/` in a
repository that follows moru (moru checks its own .moru/, the same bytes),
`CHANGELOG.md` (an entry names the files of its time), `docs/references/`
(external documents), `.moru/templates/regions/` (region templates,
checked in the files they fill) or moru's `skeleton/` (a member's files,
checked in the member `just new-member` makes, in moru's release tests).
Which words of them are read, and which of those are references:
moru_references.py.

Resolution. A link's target, its query (`?…`) dropped, is resolved from
the linking file's directory, `./` and `../` included, as GitHub resolves
it (`/` from the root), and must be a file or directory the repository
holds (tracked, or untracked and not ignored: an ignored file is not on
GitHub). A link or reference ending in `/` must be a directory. Any other
reference starting
with `./` resolves in the file's own directory alone, as a link does; one
without resolves there, from the repository root, from the directory of
each crate and Python project (a `Cargo.toml` or `pyproject.toml` below
the root: its files are named from there), and for a Markdown file named
alone from `.moru/rules/` (rules cite each other by name). A Markdown
file named alone with no anchor resolves when the repository holds a file
of that name anywhere but under `.moru/templates/` and moru's `skeleton/`
(whose names are a member's).

Exceptions. A reference other than a link that names no file there is
not reported when, in one of those places, it names a path the
repository's own `.gitignore` files ignore, by git's rules and nothing
else (no `.git/info/exclude` or global excludes file: the answer is the
same on every machine; which files, and how: moru_repo.gitignored), and
the repository lists it in none of them (a tracked file is read like
any other path): a machine-local path a session finds on its machine,
whether or not it exists there (`.local/out/`: .moru/rules/security.md;
Claude Code's `.claude/settings.local.json`, by the moru:gitignore
region's `*.local.json`). Known gap: a file force-added despite an ignore
rule, then removed, is read as such a path (only git's history shows it
was tracked). In the backlog and plans (`docs/plans/backlog.md`,
`docs/plans/active/<slug>.md`), which name the files their work will
create (.moru/rules/documentation.md#principles), a reference or link to
a path that does not exist is not reported. Paths that a document names but the
repository does not hold on purpose (in moru, a member's files its rules
speak of, such as `.moru/MANIFEST`, and git's own, `.git/`) are
listed in `scripts/ref-exceptions.txt`, a directory ending in `/`
covering what is under it (its form, and what is a finding about it:
moru_exceptions.py). An entry excuses only a path the repository does not
hold, and only where nothing above excuses it: an entry that excuses no
such finding is a finding too, a file or directory alike, and so is the
later of two that cover the same path (moru_exceptions.py).

Anchors. An `#anchor` on a Markdown file that is found, in a plan too,
must be a heading's GitHub anchor (moru_markdown.headings); a link
`(#anchor)` names a heading of its own file. An anchor on an ignored file
is checked only where the file exists on the machine; on a file that is
not UTF-8 it is a finding.

Known gap: a reference meant for another project's file but written
without its `<project>:` (.moru/rules/documentation.md#evidence) passes
when this repository holds the same path, as members do (one document set:
.moru/rules/style.md#document-set); review catches it.

Exit 1 on a finding, naming the file, line and reference; 2 on an
argument (it takes none), outside a repository, or on a listing, ignore
rule or exceptions file git or the check cannot read.
"""

import os
import sys
import urllib.parse
from pathlib import Path

# Siblings in .moru/scripts/, found at run time; a member's type checker,
# run from the member's root, cannot resolve them.
import moru_conf  # type: ignore
import moru_exceptions  # type: ignore
import moru_markdown  # type: ignore
import moru_references  # type: ignore
import moru_regions  # type: ignore
import moru_repo  # type: ignore

EXCEPTIONS = "scripts/ref-exceptions.txt"
SKIPPED_FILES = ("CHANGELOG.md",)
# External documents; region templates, checked in the files they fill.
SKIPPED_DIRS = ("docs/references/", ".moru/templates/regions/")
# moru's own tree: a member's skeleton with its placeholders.
MORU_SKIPPED_DIRS = ("skeleton/",)
NOT_NAMED_DIRS = (".moru/templates/", "skeleton/")
PROJECT_FILES = ("Cargo.toml", "pyproject.toml")
NOT_FOUND = "no such file or directory"
NOT_HELD = "no such file or directory in the repository"
IGNORED = "git ignores it, so it is not in the repository"
NO_NAME = "no file of this name"
NOT_DIRECTORY = "a file, not a directory"
# The backlog and plans name what their work will create (the header).
PLANS = ("docs/plans/backlog.md", "docs/plans/active/")
MISSING = (NOT_FOUND, NOT_HELD, NO_NAME)
# What scripts/ref-exceptions.txt may excuse: a path the repository does
# not hold.
UNHELD = (*MISSING, IGNORED)


def text_files(root: Path, files: list[str]) -> list[str]:
    """The files read among the repository's, as listed in the header.

    # Errors
    OSError when git cannot read their attributes.
    """
    attributes = moru_repo.attributes(root, files, ("text", "moru-width"))
    member = (root / moru_regions.MANIFEST).is_file()
    skipped_dirs = SKIPPED_DIRS + (() if member else MORU_SKIPPED_DIRS)
    out = []
    for name in files:
        path = root / name
        if (
            name in SKIPPED_FILES
            or name.startswith(skipped_dirs)
            or (member and name.startswith(".moru/"))
            or "unset" in attributes.get(name, ())
            or path.is_symlink()
            or not path.is_file()
        ):
            continue
        out.append(name)
    return out


def held(root: Path, path: Path) -> bool:
    """Whether the path exists, one under .git/ never: what a checkout's own
    .git holds differs (in a linked worktree it is a file)."""
    return root / ".git" not in (path, *path.parents) and path.exists()


def headings(path: Path) -> set[str] | None:
    """The GitHub anchors of a Markdown file's headings; None when the file
    is not UTF-8."""
    try:
        text = path.read_bytes().decode("utf-8")
    except UnicodeDecodeError:
        return None
    return moru_markdown.anchors(text.splitlines())


class Checker:
    """Resolves the references of one repository."""

    def __init__(
        self, root: Path, files: list[str], everything: list[str], allowed: list[str]
    ) -> None:
        self.root = root
        self.exceptions = moru_exceptions.Exceptions(allowed)
        # A Markdown file named alone names one of the repository's files
        # (not a template's or the skeleton's, whose names are a member's;
        # git still lists one deleted and not staged).
        self.names = {
            Path(name).name
            for name in everything
            if not name.startswith(NOT_NAMED_DIRS) and os.path.lexists(root / name)
        }
        # What GitHub shows: the listed files and their directories.
        self.paths = set(everything) | {
            parent.as_posix()
            for name in everything
            for parent in Path(name).parents
            if parent != Path()
        }
        self.anchors: dict[Path, set[str] | None] = {}
        # A crate's or Python project's files are often named from its own
        # directory (`tests/<name>.rs`).
        self.projects = sorted(
            {
                (self.root / name).parent
                for name in files
                if Path(name).name in PROJECT_FILES and "/" in name
            }
        )

    def excepted(self, path: str) -> bool:
        """Whether scripts/ref-exceptions.txt lists the path."""
        bare = path.rstrip("/")
        return self.exceptions.excuse(
            lambda entry: (
                bare == entry.rstrip("/")
                or (entry.endswith("/") and bare.startswith(entry))
            )
        )

    def resolve(self, word: str, base: Path) -> str | None:
        """None when a word's reference resolves; else what is wrong. Each
        place it may be read from is tried (the header): it resolves in one
        that holds the file and, on a Markdown file, the anchor."""
        path, _, anchor = word.partition("#")
        if not anchor and "/" not in path:
            # A Markdown file named alone, often another directory's
            # (`architecture.md` in a rule): one of that name exists.
            return None if path in self.names else NO_NAME
        return self.found(path, anchor, self.candidates(path, base))

    def excepted_form(self, path: str, base: Path) -> str:
        """The path as scripts/ref-exceptions.txt lists it: a `./` path
        relative to the root from the file's own directory, which it names;
        any other as written."""
        if not path.startswith("./"):
            return path
        resolved = Path(os.path.normpath(base / path))
        if self.root not in resolved.parents:
            return path
        return resolved.relative_to(self.root).as_posix() + (
            "/" if path.endswith("/") else ""
        )

    def candidates(self, path: str, base: Path) -> list[Path]:
        """The places a word's path may be read from (the header): a `./`
        path from the file's own directory alone."""
        if path.startswith("./"):
            return [base / path]
        out = [base / path, self.root / path, *(p / path for p in self.projects)]
        if "/" not in path and path.endswith(".md"):
            out.append(self.root / ".moru" / "rules" / path)
        return out

    def machine_local(self, word: str, base: Path) -> list[str]:
        """The places, relative to the root, a word's path may be read from,
        one of which git ignores when it names a machine-local path (the
        header); none when the repository lists it in one of them (a
        tracked file that is missing). A directory keeps its `/`, so a
        pattern for directories alone (`out/`) matches it."""
        path = word.partition("#")[0]
        slash = "/" if path.endswith("/") else ""
        out = []
        for candidate in self.candidates(path, base):
            resolved = Path(os.path.normpath(candidate))
            if self.root not in resolved.parents:
                continue
            relative = resolved.relative_to(self.root).as_posix()
            if relative in self.paths:
                return []
            out.append(relative + slash)
        return out

    def link_path(self, target: str, base: Path) -> tuple[str, Path]:
        """A link target's path as written, its query and anchor dropped,
        and the path it resolves to from the linking file, as on GitHub."""
        path = urllib.parse.unquote(target.partition("#")[0].partition("?")[0])
        joined = self.root / path.lstrip("/") if path.startswith("/") else base / path
        return path, Path(os.path.normpath(joined))

    def link_excepted_form(self, target: str, base: Path) -> str:
        """A link's target as scripts/ref-exceptions.txt lists it: relative
        to the root."""
        resolved = self.link_path(target, base)[1]
        if self.root not in resolved.parents:
            return target
        return resolved.relative_to(self.root).as_posix()

    def resolve_link(self, target: str, base: Path) -> str | None:
        """None when a link's target resolves from the linking file, as on
        GitHub; else what is wrong."""
        anchor = urllib.parse.unquote(target.partition("#")[2])
        path, resolved = self.link_path(target, base)
        if resolved != self.root and self.root not in resolved.parents:
            return "outside the repository"
        relative = resolved.relative_to(self.root).as_posix()
        if resolved != self.root and relative not in self.paths:
            return IGNORED if resolved.exists() else NOT_HELD
        if path.endswith("/") and not resolved.is_dir():
            return NOT_DIRECTORY
        return self.found(path or ".", anchor, [resolved])

    def found(self, path: str, anchor: str, candidates: list[Path]) -> str | None:
        """None when a candidate holds the file and, on a Markdown file, the
        anchor; else what is wrong."""
        found = [c for c in candidates if path and held(self.root, c)]
        if not found:
            return NOT_FOUND
        if path.endswith("/"):
            # pathlib drops the `/` a directory is written with.
            found = [c for c in found if c.is_dir()]
            if not found:
                return NOT_DIRECTORY
        markdown = [c for c in found if c.suffix == ".md" and c.is_file()]
        if not anchor or len(markdown) < len(found):
            return None
        anchors = [self.heading_anchors(c) for c in markdown]
        if any(a is not None and anchor in a for a in anchors):
            return None
        shown = found[0].relative_to(self.root)
        if None in anchors:
            return f"{shown} is not UTF-8, so its headings cannot be read; write it in UTF-8"
        return f"no heading for #{anchor} in {shown}"

    def heading_anchors(self, path: Path) -> set[str] | None:
        """The anchors of a file's headings, read once; None when it is not
        UTF-8."""
        if path not in self.anchors:
            self.anchors[path] = headings(path)
        return self.anchors[path]

    def check(self, name: str) -> list[tuple[str, list[str], str | None]]:
        """The would-be findings of one file, each with the paths that
        excuse it when git ignores one of them (a word naming no file, not a
        link), and for a path the repository does not hold, its form in
        scripts/ref-exceptions.txt."""
        path = self.root / name
        planned = name.startswith(PLANS)
        text = path.read_text(encoding="utf-8", errors="replace")
        lines = text.splitlines()
        if name.endswith(".md") or Path(name).name == "llms.txt":
            words = moru_references.markdown_words(lines)
        elif moru_references.is_script(name, lines[0] if lines else ""):
            words = moru_references.script_words(name, text)
        else:
            return []
        bases = [self.root, path.parent, *self.projects]
        findings = []
        for number, written, kind in words:
            at = f"{name}:{number}: {written}"
            if kind == "link":
                if written.startswith("#"):
                    own = self.heading_anchors(path)
                    if own is None:
                        findings.append((f"{at}: this file is not UTF-8", [], None))
                    elif urllib.parse.unquote(written[1:]) not in own:
                        findings.append((f"{at}: no heading for it here", [], None))
                    continue
                if moru_references.is_url(written):
                    continue
                problem = self.resolve_link(written, path.parent)
                if problem and not (planned and problem in MISSING):
                    held = problem in UNHELD
                    form = self.link_excepted_form(written, path.parent)
                    findings.append((f"{at}: {problem}", [], form if held else None))
                continue
            word = moru_references.reference(written, kind, bases)
            if word is None:
                continue
            problem = self.resolve(word, path.parent)
            if problem and not (planned and problem in MISSING):
                local = self.machine_local(word, path.parent)
                form = self.excepted_form(word.partition("#")[0], path.parent)
                findings.append(
                    (
                        f"{at}: {problem}",
                        local if problem == NOT_FOUND else [],
                        form if problem in UNHELD else None,
                    )
                )
        return findings


def main() -> int:
    moru_conf.no_arguments()
    root = moru_repo.toplevel("check-refs")
    if root is None:
        return 2
    try:
        everything = moru_repo.git_files(root)
        files = text_files(root, everything)
        allowed, problems = moru_exceptions.read(root, EXCEPTIONS)
    except OSError as error:
        print(
            f"check-refs: cannot list the repository's files or read {EXCEPTIONS} ({error})",
            file=sys.stderr,
        )
        return 2
    checker = Checker(root, files, everything, allowed)
    pending = [(problem, [], None) for problem in problems]
    pending += [finding for name in files for finding in checker.check(name)]
    # One judgement of git's for every path a finding may name.
    local = sorted({path for _, paths, _ in pending for path in paths})
    try:
        ignored = set(moru_repo.gitignored(root, local))
    except OSError as error:
        print(f"check-refs: cannot read git's ignore rules ({error})", file=sys.stderr)
        return 2
    # The exceptions are consulted only for what would be a finding, so an
    # entry whose paths all resolve, or are ignored, is stale.
    findings = [
        finding
        for finding, paths, form in pending
        if ignored.isdisjoint(paths) and not (form and checker.excepted(form))
    ]
    stale = checker.exceptions.stale()
    for entry in stale:
        print(
            f"check-refs: {EXCEPTIONS} lists '{entry}', which excuses no finding "
            "(or only what an entry above it excuses); remove it",
            file=sys.stderr,
        )
    for finding in findings:
        print(f"check-refs: {finding}", file=sys.stderr)
    if findings:
        print(
            "check-refs: a path or anchor above names nothing in this repository: correct it, or list "
            f"a path the repository does not hold on purpose in {EXCEPTIONS} with its reason",
            file=sys.stderr,
        )
    if findings or stale:
        return 1
    print(f"check-refs: ok ({len(files)} files)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
