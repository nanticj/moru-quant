"""The exception lists of moru's checks, one reader for all:
`scripts/size-exceptions.txt` (check-size.py) and
`scripts/ref-exceptions.txt` (check-refs.py), both optional.

One path per line, then `# <reason>`; a line holding only a comment, or
blank, is skipped. Lines split on LF only (a CR before it dropped), as
moru_conf.py reads moru.conf: a path may hold any other character but
`#`, which starts the reason, spaces around it dropped. A path without a
reason is a finding, and so is a file that is not UTF-8.

A check consults the list (Exceptions) only for what would otherwise be a
finding, and the first entry in the file that covers it excuses it. An
entry that excused nothing is stale, a finding of the check: one nothing
needs, and the later of two that cover the same path (one path twice, or
where the check takes directories, a directory and a path under it).
"""

from collections.abc import Callable
from pathlib import Path

# ASCII whitespace, which str.strip() would widen to any Unicode space.
ASCII_SPACE = " \t\n\v\f\r"


class Exceptions:
    """A list's entries, in the file's order, and which of them excused a
    finding."""

    def __init__(self, entries: list[str]) -> None:
        self.entries = entries
        # By index: one path may be listed twice.
        self.used: set[int] = set()

    def excuse(self, covers: Callable[[str], bool]) -> bool:
        """Whether an entry covers a would-be finding; the first that does
        is used."""
        for index, entry in enumerate(self.entries):
            if covers(entry):
                self.used.add(index)
                return True
        return False

    def stale(self) -> list[str]:
        """The entries that excused no finding."""
        return [e for index, e in enumerate(self.entries) if index not in self.used]


def read(root: Path, name: str) -> tuple[list[str], list[str]]:
    """The paths the exception file `name` (relative to root) lists, in
    order, and the findings about it.

    # Errors
    OSError when the file exists but cannot be read.
    """
    path = root / name
    if not path.is_file():
        return [], []
    try:
        text = path.read_bytes().decode("utf-8")
    except UnicodeDecodeError as error:
        return [], [
            f"{name}: not UTF-8 ({error.reason} at byte {error.start}); write it in UTF-8"
        ]
    entries, problems = [], []
    for number, raw in enumerate(text.split("\n"), start=1):
        entry, hashed, reason = raw.removesuffix("\r").partition("#")
        entry = entry.strip(ASCII_SPACE)
        if not entry:
            continue
        if not (hashed and reason.strip(ASCII_SPACE)):
            problems.append(f"{name}:{number}: '{entry}' needs a '# reason' after it")
        entries.append(entry)
    return entries, problems
