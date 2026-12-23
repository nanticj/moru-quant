#!/usr/bin/env -S uv run --offline --no-python-downloads --no-config --quiet --no-project --managed-python --python >=3.15 python -S -E
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Keep source files small enough to be read and changed as a whole
(.moru/rules/code.md, "Predictable structure").

    .moru/scripts/check-size.py

Every *.rs, *.py and *.sh file git tracks or would track (not ignored) must
have at most moru_size.MAX_LINES lines, unless its path is listed in
scripts/size-exceptions.txt (what may be: .moru/rules/code.md; its form:
moru_exceptions.py), each file by its own path: a directory covers none. A
stale exception (a file within the limit, none of these here, or listed
above already) is a finding too. A symlink is not counted: its target is,
where it is a file of the repository. Exit 1 on a finding, 2 when the files
or the exceptions cannot be read or moru.conf is malformed, or on an
argument (it takes none).
"""

import sys

# A sibling in .moru/scripts/, found at run time; a member's type checker,
# run from the member's root, cannot resolve it.
import moru_conf  # type: ignore
import moru_exceptions  # type: ignore
import moru_repo  # type: ignore
import moru_size  # type: ignore

EXCEPTIONS = "scripts/size-exceptions.txt"
PATTERNS = ("*.rs", "*.py", "*.sh")


def main() -> int:
    moru_conf.no_arguments()
    root = moru_repo.toplevel("check-size")
    if root is None:
        return 2
    try:
        conf = moru_conf.parse(root)
    except moru_conf.ConfError as error:
        print(error, file=sys.stderr)
        return 2
    if "size" in conf.skip:
        print(f"check-size: size skipped (moru.conf: {conf.skip['size']})")
        return 0
    try:
        entries, problems = moru_exceptions.read(root, EXCEPTIONS)
    except OSError as error:
        print(f"check-size: cannot read {EXCEPTIONS} ({error})", file=sys.stderr)
        return 2
    exceptions = moru_exceptions.Exceptions(entries)
    # Untracked files too (not ignored ones), so a local run agrees with the
    # fresh clone a review checks once the file is added.
    try:
        names = moru_repo.git_files(root, *PATTERNS)
    except OSError as error:
        print(
            f"check-size: 'git ls-files' failed; nothing was checked: {error}",
            file=sys.stderr,
        )
        return 2
    # The files counted, each with its number of lines.
    sizes: dict[str, int] = {}
    for name in names:
        path = root / name
        if path.is_symlink() or not path.is_file():
            continue  # a symlink, or tracked but deleted in the worktree
        lines = sizes[name] = moru_size.line_count(path)
        if lines > moru_size.MAX_LINES and not exceptions.excuse(name.__eq__):
            problems.append(moru_size.too_long(name, lines))
    for name in exceptions.stale():
        if name not in sizes:
            problems.append(
                f"{EXCEPTIONS} lists '{name}', which is not a .rs, .py or .sh file here; remove it"
            )
        elif sizes[name] <= moru_size.MAX_LINES:
            problems.append(
                f"{name} is listed in {EXCEPTIONS} but has only {sizes[name]} lines; remove it"
            )
        else:
            problems.append(
                f"{EXCEPTIONS} lists '{name}', which an entry above it lists already; remove it"
            )
    for problem in problems:
        print(f"check-size: {problem}", file=sys.stderr)
    if problems:
        return 1
    print(f"check-size: ok ({len(sizes)} files, max {moru_size.MAX_LINES} lines)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
