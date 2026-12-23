"""Markdown fenced code and headings, as CommonMark reads them, for the
checks that look at the lines outside fenced code for region markers at
the start of a line (check-structure.py), at headings (check-structure.py,
check-version.py), and at the anchors of headings (check-refs.py, moru's
checks-table.py). The prose width is rumdl's, which parses Markdown whole
(formats.sh).

A heading is an ATX heading (`#` to `######` after at most three spaces,
then a space, a tab or the end of the line; closing `#`s dropped), also
after the markers of block quotes and list items that open its line
(`> ## x`, `- ## x`; not after a list marker followed by five or more
spaces, which opens indented code), or a setext one (a paragraph
underlined with `=`, level 1, or `-`, level 2), outside fenced code and
HTML blocks. A heading is top-level (`top`, a document's section) unless
list or block quote markers open its line, or it is indented at least as
far as the content of an open list item: one stays open from its marker,
through blank lines, the lines indented that far and the lines that
continue its paragraph, to the next other line, one that opens a fence or
an HTML block included; a list item opened in the
content of another (`- a`, `    - b`) nests in it. In an open list item a
line is read without the item's indentation, up to the column its content
starts at (`10. a`, blank, `      ## n` is a heading; `1. a`, blank,
`  ## x` is a top-level one). Tabs in the indentation and markers that
open a line count to the next multiple of four columns.

An HTML block starts after at most three spaces: an HTML comment (`<!--`,
to the line holding `-->`, the opening line included, so `<!-->` is one
line); `<script`, `<pre`, `<style` or `<textarea` (to the line holding its
closing tag); a block-level tag (`<details>`, `</div>`: CommonMark's list)
or, where no paragraph runs, a line holding one tag alone (both to the
next blank line). An HTML comment ends only on its `-->`, not at a blank
line. CommonMark's kinds 3 to 5 (`<?`, `<!` and a letter,
`<![CDATA[`) are not read as HTML blocks: no document needs them. A
paragraph is the run of lines since the last blank line or block; a
thematic break (`---`, `***`, `___`), a setext underline and an ATX
heading end it. One that starts with a list marker, `>`, `|` or four
spaces, or indented in an open list item, is not taken for a setext
heading (a `-` line after it is a thematic break or part of that block),
which leaves an underlined heading inside a list item or block quote
unread.

A fence opens on a line of at least three backticks or tildes after at
most three spaces (a backtick fence's info string holds no backtick), and
closes on a line of the same character, at least as many, after at most
three spaces and followed only by spaces or tabs. A fence left open runs
to the end of the file.

A fence line inside an HTML block is the block's, and an HTML start in
fenced code is code.

Limits: lists and block quotes are followed only as far as above (more
needs a whole Markdown parser, and no document needs it), so these read
otherwise than CommonMark reads them. A heading read wrongly or missed
shows as a finding, or lets a check accept one that GitHub does not show.

- A fence in a list item counts only when indented at most three spaces; a
  deeper one is text, so a `#` line in it may read as a heading.
- A fence opened on the marker line (`- ```sh`) is not seen: a `#` line in
  it may read as a heading, and its closing line opens a fence that hides
  the headings after it. Start the fence on its own line.
- A fence or HTML block in a list item does not end with the item, at a
  line indented less than its content (`- a`, then a fence indented two
  spaces and left open, `## h`): the heading is hidden. Close the fence.
- An HTML block opened on the marker line (`- <div>`) is not seen: a `#`
  line in it may read as a heading. Start the block on its own line.
- A link reference definition (`[a]: b`) is taken for a paragraph, so right
  above a `---` or `===` line it reads as an underlined heading.
- In a block quote only a heading right after its markers is read: a fence,
  an HTML block or a list item opened there is not followed.
- The `_` of emphasis in a heading (`## _a_ b`) is kept in its anchor, where
  GitHub drops it. Write the emphasis with `*`.
- A list item that cannot interrupt a paragraph, an empty one (`-`) or an
  ordered one not numbered 1 (`2. x`), is taken for an item right under a
  paragraph too.
- An empty list item stays open through the blank line after it, where
  CommonMark ends it (`-`, blank, `  ## h`), and the line under it is taken
  for its paragraph (`-`, `text`, `---`).
- A thematic break on a marker line is taken for a paragraph, so the text
  under it stays in the item, where CommonMark ends it: a `#` line indented
  further reads as a heading (`- * * *`, `text`, `    ## h`).
- An indented code block is taken for a paragraph, so right after one a
  line holding one tag alone reads as text, not as the HTML block it
  starts (`    code`, `<span>`, `## h`), and text underlined with `---` is
  no heading. Leave a blank line after the code, or write it in a fence.
"""

import re
import unicodedata
from collections.abc import Iterable
from typing import NamedTuple

# The Unicode general categories of Ruby's `\p{Word}` (anchor): letters,
# marks and numbers by their group, and connector punctuation (Unverified:
# Ruby's Regexp documentation, *Unicode Character Categories*).
WORD_GROUPS = ("L", "M", "N")
WORD_CATEGORY = "Pc"

# CommonMark: a fence is indented at most three spaces.
OPEN = re.compile(r" {0,3}(`{3,}|~{3,})(.*)")
CLOSE = re.compile(r" {0,3}(`{3,}|~{3,})[ \t]*")
# An ATX heading: its level and the rest of its line.
ATX = re.compile(r" {0,3}(#{1,6})(?:[ \t]+(.*?))?[ \t]*")
# Its closing sequence: `#`s after a space or tab, or the whole text.
CLOSING = re.compile(r"(?:^|[ \t]+)#+$")
# A setext underline.
SETEXT = re.compile(r" {0,3}(=+|-+)[ \t]*")
# The HTML blocks that end on a line holding their closing text
# (CommonMark 0.31.2, 4.6, kinds 1 and 2): their start and that text.
CLOSED_BLOCKS = (
    (re.compile(r" {0,3}<!--"), re.compile(r"-->")),
    (
        re.compile(r" {0,3}<(script|pre|style|textarea)(?:[ \t>]|$)", re.I),
        re.compile(r"</(?:script|pre|style|textarea)>", re.I),
    ),
)
# The HTML blocks that end at a blank line (kinds 6 and 7): a block-level
# tag, and a line holding one other tag alone, which does not interrupt a
# paragraph.
BLOCK_TAGS = (
    "address|article|aside|base|basefont|blockquote|body|caption|center|col"
    "|colgroup|dd|details|dialog|dir|div|dl|dt|fieldset|figcaption|figure"
    "|footer|form|frame|frameset|h[1-6]|head|header|hr|html|iframe|legend|li"
    "|link|main|menu|menuitem|nav|noframes|ol|optgroup|option|p|param|search"
    "|section|summary|table|tbody|td|tfoot|th|thead|title|tr|track|ul"
)
BLOCK_TAG = re.compile(rf" {{0,3}}</?(?:{BLOCK_TAGS})(?:[ \t>]|/>|$)", re.I)
ATTRIBUTE = (
    r"""[ \t]+[A-Za-z_:][\w.:-]*(?:[ \t]*=[ \t]*(?:[^ \t"'=<>`]+|'[^']*'|"[^"]*"))?"""
)
LONE_TAG = re.compile(
    rf" {{0,3}}(?:<[A-Za-z][A-Za-z0-9-]*(?:{ATTRIBUTE})*[ \t]*/?>"
    r"|</[A-Za-z][A-Za-z0-9-]*[ \t]*>)[ \t]*"
)
# A thematic break: three or more `-`, `*` or `_`, spaces between.
THEMATIC = re.compile(r" {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*")
# The markers of a block quote or list item that open a line: a list
# marker with the one to four spaces after it, or with one when more follow
# (indented code in the item).
LIST_MARKER = r"(?:[-+*]|\d{1,9}[.)])"
CONTAINER = re.compile(
    rf" {{0,3}}(?:>[ \t]?|{LIST_MARKER}(?:[ \t]{{1,4}}(?=\S)|[ \t]))"
)
# A line that starts a list item: its marker, then the spaces after it.
LIST_ITEM = re.compile(rf"( {{0,3}}{LIST_MARKER})(?=[ \t]|$)( *)")
# The most spaces after a list marker that still start the item's content
# (CommonMark 0.31.2, 5.2: five or more open indented code).
MARKER_SPACES = 4
# The indentation and markers that open a line, where a tab counts to the
# next multiple of four columns (CommonMark 0.31.2, 2.2).
LEADING = re.compile(r"[ \t>*+\-.)0-9]*")
TAB_STOP = 4
# A line that starts a list item, block quote or table row; with an
# indented one, a block that no setext underline turns into a heading.
BLOCK_START = re.compile(r" {0,3}(?:[-+*>|]|\d{1,9}[.)])(?:[ \t]|$)")
NOT_PARAGRAPH = re.compile(rf" {{4}}|\t|{BLOCK_START.pattern}")


# A document's top-level section is a level-2 heading.
SECTION_LEVEL = 2
# What a line is: text, the fence line that opens fenced code, another line
# of it (its closing fence too), an HTML block's first line, or another line
# of one.
TEXT, FENCE_START, FENCE, HTML_START, HTML = 0, 1, 2, 3, 4


class Heading(NamedTuple):
    """A heading: the index of its (last) line, its level, its text, whether
    it is outside list items and block quotes (`top`), and whether it is
    underlined (setext)."""

    index: int
    level: int
    text: str
    top: bool
    underlined: bool


def blocks(lines: list[str]) -> list[int]:
    """For each line, what it is: TEXT, FENCE_START, FENCE, HTML_START or
    HTML (the module's header). A fence line in an HTML block is the
    block's, and an HTML start in fenced code is code."""
    kinds = []
    fence = ""
    html = False
    # The text that closes the HTML block, or None for one that ends at a
    # blank line.
    closing: re.Pattern[str] | None = None
    # Whether a paragraph runs, which a lone tag does not interrupt.
    paragraph = False
    for line in lines:
        if fence:
            close = CLOSE.fullmatch(line)
            if close and close[1][0] == fence[0] and len(close[1]) >= len(fence):
                fence = ""
            kinds.append(FENCE)
            continue
        if html:
            if closing is None and not line.strip():
                html = False
            else:
                kinds.append(HTML)
                html = closing is None or not closing.search(line)
                continue
        opening = OPEN.fullmatch(line)
        if opening and not (opening[1][0] == "`" and "`" in opening[2]):
            fence = opening[1]
            kinds.append(FENCE_START)
            paragraph = False
            continue
        for start, end in CLOSED_BLOCKS:
            if start.match(line):
                # The closing text counts on the opening line too (`<!-->`).
                html, closing = not end.search(line), end
                break
        else:
            if BLOCK_TAG.match(line) or (not paragraph and LONE_TAG.fullmatch(line)):
                html, closing = True, None
            else:
                kinds.append(TEXT)
                paragraph = bool(line.strip()) and not (
                    ATX.fullmatch(opened(line))
                    or THEMATIC.fullmatch(line)
                    or (paragraph and SETEXT.fullmatch(line))
                )
                continue
        kinds.append(HTML_START)
        paragraph = False
    return kinds


def fenced(lines: list[str]) -> list[bool]:
    """For each line, whether it is fenced code or a fence line."""
    return [kind in (FENCE_START, FENCE) for kind in blocks(lines)]


def marker_lines(lines: list[str]) -> list[bool]:
    """For each line, whether a region marker or a document's part is read
    on it: text, or an HTML block's first line (a region marker is a
    one-line HTML comment), not fenced code or a later line of an HTML
    block."""
    return [kind in (TEXT, HTML_START) for kind in blocks(lines)]


def anchor(heading: str) -> str:
    """GitHub's anchor of a heading: lower case, every character dropped but
    a word character (word), `-` and a space, spaces as `-`; a link counts
    by its text alone.

    The characters dropped are those `[^\\p{Word}\\- ]` matches, so
    combining marks stay (Unverified:
    html-pipeline:lib/html/pipeline/toc_filter.rb, v2.14.3, read
    2026-12-22). Two things it and github-slugger:index.js disagree on are
    left as they are, since neither is known to be what GitHub renders
    today: html-pipeline lowercases ASCII alone (`str.downcase(:ascii)`),
    github-slugger every letter (`toLowerCase`), as this does; and a
    repeated heading's suffix (anchors)."""
    shown = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading)
    text = "".join(c for c in shown.strip().lower() if c in "- " or word(c))
    return text.replace(" ", "-")


def word(character: str) -> bool:
    """Whether a character is in Ruby's `\\p{Word}`: a letter, a mark, a
    number or a connector (`_`); Python's `\\w` drops marks."""
    category = unicodedata.category(character)
    return category[0] in WORD_GROUPS or category == WORD_CATEGORY


def headings(lines: list[str]) -> list[Heading]:
    """The headings of a Markdown file's lines (the module's header)."""
    out = []
    kinds = blocks(lines)
    paragraph: list[str] = []
    # Whether the paragraph is in a list item, block quote or table, or is
    # indented code, so no underline makes it a heading.
    contained = False
    # The content columns of the open list items, outermost first: an item
    # stays open from its marker, through blank lines, the lines indented
    # to its column and the lines that continue its paragraph. An opening
    # fence or HTML block continues no paragraph, so one indented less
    # closes it.
    columns: list[int] = []
    for i, raw in enumerate(lines):
        line = LEADING.sub(lambda m: m[0].expandtabs(TAB_STOP), raw, count=1)
        indent = len(line) - len(line.lstrip(" "))
        depth = sum(1 for c in columns if indent >= c)
        if kinds[i] in (FENCE_START, HTML_START):
            columns = columns[:depth]
        if kinds[i] != TEXT or not raw.strip():
            paragraph = []
            continue
        nested = depth > 0
        view = in_item(line, columns[depth - 1]) if nested else line
        atx = ATX.fullmatch(opened(view))
        underline = SETEXT.fullmatch(line)
        continued = False
        if atx:
            text = CLOSING.sub("", (atx[2] or "").strip()).strip()
            top = opened(line) == line and not nested
            out.append(Heading(i, len(atx[1]), text, top=top, underlined=False))
            paragraph = []
        elif underline and paragraph and not contained:
            level = 1 if underline[1][0] == "=" else 2
            text = " ".join(p.strip() for p in paragraph)
            out.append(Heading(i, level, text, top=True, underlined=True))
            paragraph = []
        elif THEMATIC.fullmatch(view):
            # Its `*` or `-` is no list marker (`* * *`).
            paragraph = []
            columns = columns[:depth]
            continue
        elif not paragraph or BLOCK_START.match(view):
            # A list item, quote or table row ends the paragraph before it.
            paragraph = [raw]
            contained = bool(NOT_PARAGRAPH.match(line)) or nested
        else:
            paragraph.append(raw)
            continued = contained
        if continued:
            continue
        columns = columns[:depth]
        marker = LIST_ITEM.match(view)
        if marker:
            columns.append(len(line) - len(view) + content_column(view, marker))
    return out


def content_column(line: str, marker: re.Match[str]) -> int:
    """The column a list item's content starts at: after its marker and the
    spaces that follow it, or one space after the marker when nothing
    follows it or more than MARKER_SPACES spaces do (indented code)."""
    spaces = len(marker[2])
    if marker.end() == len(line.rstrip()) or spaces > MARKER_SPACES:
        return len(marker[1]) + 1
    return len(marker[1]) + spaces


def in_item(line: str, column: int) -> str:
    """A line of a list item's content with the item's indentation, up to
    its content column, dropped."""
    indent = len(line) - len(line.lstrip(" "))
    return line[min(indent, column) :]


def opened(line: str) -> str:
    """The line after the block quote and list item markers that open it; a
    list item's content that starts five or more spaces after its marker is
    indented code, and keeps four of them."""
    while True:
        marker = CONTAINER.match(line)
        if not marker or THEMATIC.fullmatch(line):
            return line
        line = line[marker.end() :]


def anchors(lines: Iterable[str]) -> set[str]:
    """The anchors of the headings (a heading repeated gets GitHub's `-1`
    suffix too).

    A suffix that is taken is skipped (`a`, `a-1`, `a` give `a-2`), as
    github-slugger:index.js does; html-pipeline's toc_filter.rb counts by
    the anchor alone and gives `a-1` twice (both Unverified, read
    2026-12-22: which GitHub renders today is not known)."""
    found: set[str] = set()
    for heading in headings(list(lines)):
        name = anchor(heading.text)
        suffix = 0
        while (f"{name}-{suffix}" if suffix else name) in found:
            suffix += 1
        found.add(f"{name}-{suffix}" if suffix else name)
    return found
