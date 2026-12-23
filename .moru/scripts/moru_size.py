"""The size limit of a source file (.moru/rules/code.md, *Predictable
structure*): one count and one message for check-size.py, which holds a
repository's Rust, Python and shell files to it, and for moru's own scripts/check-recipes.py,
which holds moru's scripts and tests to it."""

from pathlib import Path

# A source file stays within 500 lines (.moru/rules/code.md).
MAX_LINES = 500


def line_count(path: Path) -> int:
    """The lines of a file; a last line without a newline counts.

    # Errors
    OSError when the file cannot be read.
    """
    data = path.read_bytes()
    return data.count(b"\n") + (1 if data and not data.endswith(b"\n") else 0)


def too_long(name: str, lines: int) -> str:
    """The finding for a file over MAX_LINES lines."""
    return f"{name} has {lines} lines, at most {MAX_LINES}; split it by concept"
