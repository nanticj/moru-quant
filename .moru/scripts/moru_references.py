"""The words a document or a script's comments name paths with, and which
of them are references, for check-refs.py (which resolves them).

Read:
  - Markdown (`*.md`) and llms.txt, outside fenced code: the target of each
    link `[text](target)` (inline, `[text](target "title")` or `<target>`,
    or a reference definition `[id]: target`) and each code span;
  - scripts (a `.py`, `.pyi`, `.sh`, `.just` or `.toml` file, a file named
    `justfile`, or one whose first line is a shebang): in Python (by its
    extension, or a shebang that runs python), the comments as Python's
    tokenizer finds them, trailing ones included, and the docstrings of
    the module, its classes and functions, each line where it is written;
    in any other, every line whose first character but spaces is `#`, the
    shebang excepted, also one inside a heredoc or a multi-line string,
    which is read as a comment (a Python file that does not parse is read
    so too). Of these, each code span, and every other word, the
    punctuation around it dropped (words end at spaces, an unspaced em
    dash and CJK punctuation: WORD_BREAK).
Not read: a trailing comment outside Python (`x=1  # see a.md`); Rust
comments; a file of another name, such as `Justfile`, `.justfile`,
`moru.conf`, `.gitattributes`, `.gitignore` and the exception lists (`*.txt`).
Nor, in Markdown, a link written in HTML (`<a href>`), a target holding
parentheses (`a_(b).md`), a footnote (`[^1]: text`) and a link in a code
span. A link in an indented code block or an HTML block (`<details>`) is
read, and reported when it names nothing (a false positive): write such
code in a fence.

A link's target is a reference whatever it holds, unless it is a URL (a
scheme such as `https:` or `mailto:`). Any other word is one when, once a
`file:line`'s line (or range) is dropped (`README.md:10` names
`README.md`), it has no space, no glob, placeholder, variable or
punctuation character that a path here does not hold (`*?<>{}$~|`, `\\`,
`@=,;`, quotes and curly quotes, parentheses, brackets, `...`, `…`), is not
a URL, an absolute path, an option (a leading `-`) or a path that starts
with `../` (whose base is the sentence's), and either
  - names a Markdown file by name alone (`SECURITY.md`, `testing.md`),
    with or without an anchor;
  - is a path of two parts or more whose first part the repository holds
    (`scripts/…`, in one of the places check-refs.py reads it from) or is
    `.git`, whose files it never holds, or
    that starts with `./` (read from the file's own directory alone, as a
    link is);
  - or, in a code span, is a path of two parts or more whose last part
    has one of the file extensions in EXTENSIONS or that ends with `/` (a
    first part like a host name, `example.com/`, excepted).
A directory named alone (`release/`), read in the context of its
sentence, and any other one-part name (`Cargo.toml`, often a member's)
are not references. Nor is a file of another project, cited as
`<project>:<path>` (.moru/rules/documentation.md#evidence): a word that
starts with a name of letters, digits, `.`, `_` and `-`, beginning with a
letter, then a colon and anything but a digit, `/` or `:`
(`rustls:src/lib.rs:12`; not `std::fs` or `C:/x`, read like any other
path). By design, a word of a comment's prose whose first part the
repository does not hold is read as prose ("and/or", "src/dist/"), so a
path there under a directory that is gone is not found: a path meant to
be checked is written as a code span.
"""

import ast
import bisect
import io
import itertools
import re
import tokenize
from collections.abc import Iterable, Iterator
from pathlib import Path

import moru_markdown

EXTENSIONS = frozenset(
    [
        "md",
        "py",
        "sh",
        "toml",
        "txt",
        "json",
        "just",
        "rs",
        "lock",
        "yml",
        "yaml",
        "conf",
        "cfg",
        "ipynb",
    ]
)
# A reference definition: `[id]: target`, at most three spaces in.
DEFINITION = re.compile(r"^ {0,3}\[(?!\^)[^\]]+\]:[ \t]*(<[^<>\n]*>|\S+)")
# A link's target, bare or in `<…>`, with an optional title after it.
LINK = re.compile(r"""\]\(\s*(<[^<>\n]*>|[^()\s]+)(?:\s+(?:"[^"]*"|'[^']*'))?\s*\)""")
# A URL's scheme (`https:`, `mailto:`).
SCHEME = re.compile(r"[A-Za-z][A-Za-z0-9+.-]*:")
# A Markdown file named alone, with or without an anchor.
BARE_MD = re.compile(r"[\w.\-]+\.md(?:#[^\s#]+)?")
# A code span, closed by as many backticks as opened it.
SPAN = re.compile(r"(?<![`\\])(`+)(?!`)(.+?)(?<!`)\1(?!`)", re.DOTALL)
# A line that starts a block of its own: a list item, a heading, a table row.
BLOCK_START = re.compile(r"\s*(?:[-*+]\s|\d+[.)]\s|#{1,6}\s|\|)")
# The punctuation before and after a word of prose, not part of a path (a
# path may start with a dot).
# Curly quotes (U+2018, U+2019, U+201C, U+201D) count as straight ones.
CURLY = "\u2018\u2019\u201c\u201d"
OPENING = "(['\"\u2018\u201c"
CLOSING = ")],.;:'\"!?\u2019\u201d"
# What ends a word of prose besides a space: an em dash written without
# spaces, and the full stop, comma and other punctuation of CJK text
# (U+3001, U+3002, U+FF01, U+FF0C, U+FF1A, U+FF1B, U+FF1F): a path that
# holds one is named in a code span, which is read whole.
WORD_BREAK = re.compile("[\\s\u2014\u3001\u3002\uff01\uff0c\uff1a\uff1b\uff1f]+")
NOT_A_PATH = re.compile(rf"[\s*?<>{{}}$~|\\@=,;'\"()\[\]…{CURLY}]|://|\.\.\.")
# A line or a range after a file (`file:line`, .moru/rules/documentation.md#evidence):
# the file is what is checked.
LINE_SUFFIX = re.compile(r":\d+(?:[-\u2013:]\d+)?$")
# Another project's file, `<project>:<path>` (.moru/rules/documentation.md#evidence),
# tried once the line is dropped: a crate or repository name, never a path.
OUTSIDE = re.compile(r"[A-Za-z][A-Za-z0-9_.-]*:[^\d/:]")
ANCHORED_MD = re.compile(r"[\w.\-/]*\.md#[^\s#]+")
# A first component that names a host, not a file (`example.com/x`).
HOST = re.compile(r"[\w-]+(\.[\w-]+)+")
SHEBANG = re.compile(r"#!")
# A docstring's prefix before its quotes; a byte or f-string is no docstring.
STRING_PREFIX = re.compile(r"^(\s*)[rRuU](?=[\"'])")
# A shebang that runs Python: python, python3 or python3.15 as a word, or
# `uv run --script` (PEP 723); the same as formats.sh's python_shebang,
# which tells the files ruff gets.
PYTHON_SHEBANG = re.compile(
    r"#!.*(?:[/\s]python[0-9.]*(?:\s|$)|\suv\s+run\s.*--script(?:\s|$))"
)
# A path a code span names without a known first part has at least this
# many parts (a directory named alone is read in its sentence's context).
MIN_PARTS = 2


class Block:
    """Consecutive lines that Markdown reads as one text (a paragraph), in
    which a code span or a link may wrap over a line's end."""

    def __init__(self, lines: list[tuple[int, str]]) -> None:
        self.lines = lines
        self.text = "\n".join(line for _, line in lines)
        # The offset of each line's end, for number().
        self.ends = list(itertools.accumulate(len(line) + 1 for _, line in lines))

    def number(self, offset: int) -> int:
        """The line number of an offset in the text."""
        return self.lines[bisect.bisect_right(self.ends, offset)][0]

    def spans(self) -> Iterator[tuple[int, str, str]]:
        """(line, word, `span`) of each code span."""
        for match in SPAN.finditer(self.text):
            yield self.number(match.start()), match[2].strip(), "span"

    def prose(self) -> str:
        """The text with each code span blanked, every offset kept."""
        return SPAN.sub(lambda match: re.sub(r"[^\n]", " ", match[0]), self.text)


def blocks(lines: Iterable[tuple[int, str]]) -> Iterator[Block]:
    """The blocks of numbered lines: one ends at a blank line, at a missing
    number, and before a line that starts a block of its own."""
    block: list[tuple[int, str]] = []
    for number, line in lines:
        if block and (
            not line.strip() or number != block[-1][0] + 1 or BLOCK_START.match(line)
        ):
            yield Block(block)
            block = []
        if line.strip():
            block.append((number, line))
    if block:
        yield Block(block)


def markdown_words(lines: list[str]) -> Iterator[tuple[int, str, str]]:
    """(line, word, kind) of a Markdown file: link targets (`link`) and code
    spans (`span`) outside fenced code."""
    fenced = moru_markdown.fenced(lines)
    numbered = enumerate(zip(lines, fenced, strict=True), start=1)
    for block in blocks((n, line) for n, (line, inside) in numbered if not inside):
        prose = block.prose()
        targets = [(block.number(m.start(1)), m[1]) for m in LINK.finditer(prose)]
        for number, line in block.lines:
            if definition := DEFINITION.match(line):
                targets.append((number, definition[1]))
        for number, target in targets:
            yield number, target[1:-1] if target.startswith("<") else target, "link"
        yield from block.spans()


def comment_lines(name: str, text: str) -> Iterator[tuple[int, str]]:
    """(line, text) of a script's comments, and of a Python file's
    docstrings."""
    # A byte order mark is no part of the first line (Python reads past it).
    text = text.removeprefix("\ufeff")
    lines = text.splitlines()
    python = name.endswith((".py", ".pyi")) or (
        bool(lines) and PYTHON_SHEBANG.match(lines[0]) is not None
    )
    if python:
        yield from python_comments(text)
        return
    for number, line in enumerate(lines, start=1):
        stripped = line.lstrip()
        if stripped.startswith("#") and not (number == 1 and SHEBANG.match(line)):
            yield number, stripped


def python_comments(text: str) -> Iterator[tuple[int, str]]:
    """A Python file's comments and docstrings, by line; a file that does
    not parse yields its comment lines read as text."""
    try:
        tree = ast.parse(text)
        tokens = list(tokenize.generate_tokens(io.StringIO(text).readline))
    except (SyntaxError, tokenize.TokenError):
        for number, line in enumerate(text.splitlines(), start=1):
            if line.lstrip().startswith("#") and not (
                number == 1 and SHEBANG.match(line)
            ):
                yield number, line
        return
    # Split as Python numbers lines, not at every break str.splitlines() knows.
    lines = re.split(r"\r\n|\r|\n", text)
    docstrings = list(docstring_lines(tree, lines))
    # A comment on a docstring's line is read with that line.
    held = {number for number, _ in docstrings}
    for token in tokens:
        if (
            token.type == tokenize.COMMENT
            and token.start[0] not in held
            and not (token.start == (1, 0) and SHEBANG.match(token.string))
        ):
            yield token.start[0], token.string
    yield from docstrings


def docstring_lines(tree: ast.Module, lines: list[str]) -> Iterator[tuple[int, str]]:
    """The lines of each docstring as written, the string's prefix (`r`,
    `u`) dropped from its first, so a word right after the quotes is read."""
    for node in ast.walk(tree):
        if isinstance(
            node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)
        ):
            body = node.body
            if (
                body
                and isinstance(body[0], ast.Expr)
                and isinstance(body[0].value, ast.Constant)
                and isinstance(body[0].value.value, str)
            ):
                # The lines as written: an escape (`\\n`) in the string would
                # shift its value's lines.
                first, last = body[0].lineno, body[0].end_lineno or body[0].lineno
                yield first, STRING_PREFIX.sub(r"\1", lines[first - 1], count=1)
                for number in range(first + 1, last + 1):
                    yield number, lines[number - 1]


def script_words(name: str, text: str) -> Iterator[tuple[int, str, str]]:
    """(line, word, kind) of a script's comments: code spans (`span`), and
    every other word (`prose`), the punctuation around it dropped."""
    comments = ((n, line.lstrip("# \t")) for n, line in comment_lines(name, text))
    for block in blocks(comments):
        yield from block.spans()
        for offset, line in enumerate(block.prose().split("\n")):
            for word in WORD_BREAK.split(line):
                yield (
                    block.lines[offset][0],
                    word.lstrip(OPENING).rstrip(CLOSING),
                    "prose",
                )


def is_script(name: str, first: str) -> bool:
    """Whether the file is read for its comments."""
    return (
        name.endswith((".py", ".pyi", ".sh", ".just", ".toml"))
        or Path(name).name == "justfile"
        or first.startswith("#!")
    )


def reference(written: str, kind: str, bases: list[Path]) -> str | None:
    """The path a word of the kind `span` or `prose` names, its `file:line`
    line dropped, or None when it is not a reference (the header); the
    word's first part is looked for in the bases."""
    word = LINE_SUFFIX.sub("", written)
    if OUTSIDE.match(word) or not is_path(word, bases, formatted=kind != "prose"):
        return None
    return word


def is_url(target: str) -> bool:
    """Whether a link's target is a URL, not a reference."""
    return SCHEME.match(target) is not None


def is_path(word: str, bases: list[Path], *, formatted: bool) -> bool:
    """Whether a word other than a link's target names a path (the header)."""
    if not word or NOT_A_PATH.search(word) or word.startswith(("/", "../", "-")):
        return False
    if ANCHORED_MD.fullmatch(word) or BARE_MD.fullmatch(word):
        return True
    path = word.split("#", 1)[0]
    parts = path.rstrip("/").split("/")
    if "/" not in path or parts[0] in ("", ".."):
        return False
    if parts[0] == ".":
        return len(parts) > 1
    if parts[0] == ".git" or any((b / parts[0]).exists() for b in bases):
        return True
    if not formatted or len(parts) < MIN_PARTS or HOST.fullmatch(parts[0]):
        return False
    last = parts[-1]
    has_extension = "." in last and last.rsplit(".", 1)[1] in EXTENSIONS
    return path.endswith("/") or has_extension
