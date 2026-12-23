"""The shapes of README.md, CLAUDE.md, llms.txt and the backlog
(.moru/rules/style.md), for check-structure.py: the parts each holds, in
order, and the spans where nothing else may come.

A block is a run of lines that are not blank, so without the blank line
between a line and the region after it (the status line and moru:about)
the two are one block, and the finding names the first of them, next to
the missing blank line.
"""

import re

import moru_markdown

# The labels a member's status may take (.moru/rules/style.md#readme),
# checked once, by check-structure.py's check_status_label; the shapes
# below take any label, so a wrong one is reported as such, not as a
# missing line.
STATUS_LABELS = ("pre-alpha", "alpha", "beta", "stable")
STATUS = r"([^*.]+?)"
# The label, then its sentence on the same line (.moru/rules/style.md#readme).
STATUS_LINE = rf"> \*\*Status: {STATUS}\.\*\* \S"


def region(name: str) -> str:
    """The pattern of a moru region's opening marker."""
    return rf"<!-- >>> moru:{name}( |-->)"


README_ORDER = (
    ("status line (its label and its sentence on one line)", STATUS_LINE),
    ("moru:about region", region("about")),
    ("## Principles", r"## Principles$"),
    ("## Scope", r"## Scope$"),
    ("moru:development region", region("development")),
    ("moru:license region", region("license")),
)
CLAUDE_ORDER = (
    ("## Map", r"## Map$"),
    ("moru:claude-rules region", region("claude-rules")),
    ("moru:claude-assistant region", region("claude-assistant")),
)
LLMS_ORDER = (
    ("summary blockquote", r"> "),
    ("status paragraph", rf"Status: {STATUS} — "),
    ("## Start here", r"## Start here$"),
    ("moru:llms-rules region", region("llms-rules")),
    ("moru:llms-optional region", region("llms-optional")),
)
# Where a document allows nothing but these blocks, in this order
# (.moru/rules/style.md): a span from the line its first pattern matches
# (None: the line after the title) to the line its second matches (None:
# the end), and its blocks, each a label and the patterns of its first line
# and of its other lines (None: any).
Block = tuple[str, str, str | None]
Span = tuple[str | None, str | None, tuple[Block, ...]]
DESCRIPTION: Block = ("the description", r"", None)


def region_block(name: str) -> Block:
    """A moru region as a block."""
    return (f"the moru:{name} region", region(name), None)


def regions_last(*names: str) -> Span:
    """The span from the first of these regions to the end: the regions only."""
    return (region(names[0]), None, tuple(region_block(name) for name in names))


# Each document's spans, and its section of style.md.
SPANS: dict[str, tuple[str, tuple[Span, ...]]] = {
    "README.md": (
        "readme",
        (
            (
                None,
                r"## ",
                (
                    DESCRIPTION,
                    ("the status line", STATUS_LINE, r">"),
                    region_block("about"),
                ),
            ),
            regions_last("development", "license"),
        ),
    ),
    "CLAUDE.md": (
        "document-set",
        (
            (None, r"## Map$", (DESCRIPTION,)),
            regions_last("claude-rules", "claude-assistant"),
        ),
    ),
    "llms.txt": (
        "llmstxt",
        (
            (
                None,
                r"## Start here$",
                (
                    ("the description", r"> ", r"> "),
                    ("the status paragraph", LLMS_ORDER[1][1], None),
                ),
            ),
            regions_last("llms-rules", "llms-optional"),
        ),
    ),
}
# What may follow the list of `## Scope` (.moru/rules/style.md#readme).
OUT_OF_SCOPE = "Out of scope"
# The table headers of docs/README.md and terminology.md, and the last
# section of architecture.md (.moru/rules/style.md#document-set): their
# cells, and whether more columns may follow (a terminology table's may).
DOCS_INDEX = ("docs/README.md", ("Path", "Purpose"), False)
TERMINOLOGY = (
    "docs/design/terminology.md",
    ("Korean", "English (used in code and docs)", "Context"),
    True,
)
LAST_SECTION = ("docs/design/architecture.md", "## Open questions")
# A cell of a table's delimiter row.
DELIMITER_CELL = re.compile(r":?-+:?")
# The backlog's sections, exactly these in this order (.moru/rules/style.md#document-set).
BACKLOG_SECTIONS = ["## 1 — Now", "## 2 — Next", "## 3 — Later", "## 4 — Icebox"]


def first_match(lines: list[str], pattern: str, start: int = 0) -> int:
    """The index of the first line from `start` on, outside fenced code and
    HTML blocks but on a block's first line (moru_markdown.marker_lines),
    that the pattern matches; -1 when none does. A top-level ATX heading is
    matched as `#`s, a space and its text (moru_markdown.headings), so its
    indentation, spacing and closing `#`s do not count."""
    read = moru_markdown.marker_lines(lines)
    shown = {
        h.index: f"{'#' * h.level} {h.text}"
        for h in moru_markdown.headings(lines)
        if h.top and not h.underlined
    }
    return next(
        (
            i
            for i in range(start, len(lines))
            if read[i] and re.match(pattern, shown.get(i, lines[i]))
        ),
        -1,
    )


def has_table(lines: list[str], cells: tuple[str, ...], *, more: bool) -> bool:
    """Whether the lines hold a table, outside fenced code and HTML blocks,
    whose header row's cells, trimmed, are these (with `more`, these first),
    however it is aligned: a row followed by its delimiter row, one cell of
    `-` (colons at its ends allowed) for each of the header's (GFM 0.29-gfm,
    4.10)."""
    kinds = moru_markdown.blocks(lines)
    for i in range(len(lines) - 1):
        if kinds[i] != moru_markdown.TEXT or kinds[i + 1] != moru_markdown.TEXT:
            continue
        found, delimiter = row_cells(lines[i]), row_cells(lines[i + 1])
        if (
            found
            and tuple(found[: len(cells)] if more else found) == cells
            and len(delimiter) == len(found)
            and all(DELIMITER_CELL.fullmatch(cell) for cell in delimiter)
        ):
            return True
    return False


def row_cells(line: str) -> list[str]:
    """The cells of a table row, trimmed: a line holding a `|`, its leading
    and trailing `|` optional (GFM 0.29-gfm, 4.10: `Path | Purpose` and
    `---|---` are a header and its delimiter row); none for any other
    line."""
    row = line.strip()
    if "|" not in row:
        return []
    row = row.removeprefix("|").removesuffix("|")
    return [cell.strip() for cell in row.split("|")]


def stray_block(
    lines: list[str], start: int, end: int, blocks: tuple[Block, ...]
) -> int:
    """The index of the first line of the first block in lines[start:end]
    that is not one of `blocks`, in their order; -1 when there is none. A
    block is a run of lines that are not blank, or a moru region with the
    blank lines inside it."""
    i, k = start, 0
    while i < end:
        if not lines[i].strip():
            i += 1
            continue
        first = i
        if lines[i].startswith("<!-- >>> moru:"):
            while i < end and not lines[i].startswith("<!-- <<< moru:"):
                i += 1
            i += 1  # the closing marker
        else:
            while i < end and lines[i].strip():
                i += 1
        found = lines[first : min(i, end)]
        k = next((j + 1 for j in range(k, len(blocks)) if fits(found, blocks[j])), -1)
        if k < 0:
            return first
    return -1


def fits(found: list[str], block: Block) -> bool:
    """Whether the lines are this block."""
    _, head, rest = block
    return bool(re.match(head, found[0])) and (
        rest is None or all(re.match(rest, line) for line in found[1:])
    )


def scope_finding(lines: list[str]) -> str:
    """What is wrong with the body of README.md's `## Scope`; empty when it
    holds a list, then at most one paragraph starting `Out of scope`."""
    start = first_match(lines, r"## Scope$")
    if start < 0:
        return ""  # reported as a missing section
    end = first_match(lines, r"## |<!-- >>> moru:", start + 1)
    body = [
        line.removesuffix("\r")
        for line in lines[start + 1 : end if end >= 0 else len(lines)]
    ]
    # Blocks between blank lines; a block that starts with a list or indented
    # line joins the one before it, so a label and its list, a loose list and
    # a paragraph with its list read as one.
    blocks: list[list[str]] = []
    fresh = True
    for line in body:
        if not line.strip():
            fresh = True
        elif fresh and not (blocks and line.startswith(("- ", "  "))):
            blocks.append([line])
            fresh = False
        else:
            blocks[-1].append(line)
            fresh = False
    if not blocks:
        return "no list"
    if not blocks[0][0].startswith("- "):
        return f"unexpected '{blocks[0][0]}'"
    for line in blocks[0]:
        if not line.startswith(("- ", "  ")):
            hint = (
                " (continue a list item on lines indented with spaces)"
                if line[:1].isspace()
                else ""
            )
            return f"unexpected '{line.strip()}'{hint}"
    for i, block in enumerate(blocks[1:], 1):
        if i > 1 or not block[0].startswith(OUT_OF_SCOPE):
            return f"unexpected '{block[0]}'"
    return ""
