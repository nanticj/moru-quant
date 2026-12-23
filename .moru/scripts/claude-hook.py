#!/usr/bin/env -S uv run --offline --no-python-downloads --no-config --quiet --no-project --managed-python --python >=3.15 python -S -E
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Claude Code hooks of every repository that follows moru, run from the
`hooks` moru's sync merges into .claude/settings.json (moru_settings.py).

    claude-hook.py pre-edit       PreToolUse of Edit, Write and
                                  NotebookEdit: refuses (exit 2, the reason
                                  on stderr, which Claude Code gives the
                                  model) an edit under .moru/ in a
                                  repository that follows moru, whose
                                  .moru/ is a copy; in moru, the source,
                                  it allows it
    claude-hook.py post-edit      PostToolUse of Edit and Write:
                                  formats the edited file alone
                                  (formats.sh file); a file with no
                                  formatter is left as it is; a formatter
                                  that fails exits 2 with its message,
                                  which Claude Code gives the model, the
                                  edit already made
    claude-hook.py session-start  SessionStart: prints, for the session's
                                  context, the moru release the repository
                                  follows and whether the moru git hooks
                                  are enabled

Trust: these hooks run code only in their own checkout (ROOT: the
checkout this script is in, the one CLAUDE_PROJECT_DIR names and Claude
Code's workspace trust covers), and judge no other directory safe.
Claude Code runs a hook's command in a shell, in the session's current
directory, which follows `cd`, with the environment variable
CLAUDE_PROJECT_DIR set to the project directory; the shell expands it,
and the command quotes it as a path should be (Unverified: Claude Code
hooks documentation, <https://code.claude.com/docs/en/hooks>, read
2026-12-18); the `uv` of this script's first line runs the
interpreter of the environment an exported VIRTUAL_ENV or CONDA_PREFIX
names, or else of a `.venv` it finds from its working directory up, and
more of its variables move that search elsewhere (UV_WORKING_DIRECTORY,
UV_INTERNAL__PARENT_INTERPRETER; Verified: uv 0.13.14, 2026-12-22, ran a
stub interpreter of each one's environment). So each hook's command
(moru_settings.COMMAND) is .moru/scripts/claude-hook.sh, which changes to
ROOT and runs this script with only the variables it lists, none of which
chooses an interpreter: what uv finds then is ROOT's own `.venv` or one
above it, whatever else uv reads now or later; past those, uv would try the
interpreters on PATH, where an activated venv of another directory comes
first, so the first line takes only a Python uv installed
(`--managed-python`), and with none the hook fails instead (Verified: uv
0.13.14, 2026-12-22, a venv's bin/ first on PATH and no Python uv
installed). post-edit formats a
file only when its realpath is inside ROOT and it is one of ROOT's own
files (`git ls-files` of ROOT, tracked or untracked and not ignored),
running ROOT's .moru/scripts/formats.sh with ROOT as the working
directory; every other file is left as it is and nothing is run for it:
a worktree's (one under .claude/worktrees/ included, as git reads it as
a repository of its own), a nested repository's, a directory with a
`.git` file, a symlink's target elsewhere; the one exception is rustfmt,
which also rewrites the out-of-line modules of the file it formats,
wherever a `#[path]` puts them (formats.sh). A worktree that is not ROOT
leaves its files to `just fmt` there, and `just verify` refuses
unformatted files; which directory CLAUDE_PROJECT_DIR names (a worktree
started with `claude --worktree`, the directory a `/cd` moved to on
recent versions) is Claude Code's choice, and that checkout's own hooks
are the ones that run (Unverified: Claude Code hooks documentation, read
2026-12-18). session-start reads only ROOT's moru.conf, .moru/MANIFEST
and git config.
pre-edit only reads: it refuses an edit of the copy of .moru/ in
the repository the edited path is in (its git top directory,
`git rev-parse` running nothing of it), whichever that is. A repository is
moru when it holds moru's own tooling (scripts/sync.py and skeleton/)
and no moru.conf, and otherwise follows moru: its .moru/ is a copy, also
when its .moru/MANIFEST is missing. The input is the JSON Claude Code
writes on stdin; the edited path is `tool_input.file_path`
(`notebook_path` for NotebookEdit), relative paths read from the input's
`cwd`. An input that is not such JSON, or a path git cannot read (a NUL
byte), exits 1, which Claude Code reports without blocking the tool.
Without the Python this script asks for (its first line), `uv` exits 2
and every edit is refused with uv's message: the hook cannot tell a copy
from the source without running, so it fails closed (`just setup` names
the Python to install). Edit, Write and NotebookEdit are the editing
tools, and `file_path` is their path (NotebookEdit's `notebook_path` is
read too, as the documentation names no field of its own for it)
(Unverified: Claude Code's hooks, settings, tools and worktrees
documentation, <https://code.claude.com/docs/en/hooks>,
<https://code.claude.com/docs/en/settings>,
<https://code.claude.com/docs/en/tools-reference>,
<https://code.claude.com/docs/en/worktrees>, read 2026-12-18). Claude Code
reads the shared .claude/settings.json from the session's primary working
directory (Unverified: <https://code.claude.com/docs/en/settings>, read
2026-12-18), so a session started in a subdirectory runs none of these
hooks: start it at the repository's root.
"""

import json
import os
import subprocess
import sys
from pathlib import Path
from typing import Any

# Siblings in .moru/scripts/, found at run time; a member's type checker,
# run from the member's root, cannot resolve them.
import moru_conf  # type: ignore
import moru_regions  # type: ignore
import moru_repo  # type: ignore

ROOT = Path(__file__).resolve().parent.parent.parent
# What only moru holds: its own tooling; and what every other repository
# that follows moru holds, and moru does not: its pin.
MORU_MARKERS = ("scripts/sync.py", "skeleton")
PIN_FILE = "moru.conf"
# Claude Code: exit 2 blocks a PreToolUse call and gives stderr to the
# model; for PostToolUse, the tool has run and stderr goes to the model.
EXIT_TO_MODEL = 2
EXIT_BAD_INPUT = 1
USAGE = "usage: claude-hook.py pre-edit|post-edit|session-start"


def read_input() -> dict[str, Any]:
    """The hook's JSON input; exits EXIT_BAD_INPUT when it is not an object."""
    try:
        data = json.load(sys.stdin)
    except (json.JSONDecodeError, UnicodeDecodeError) as error:
        sys.exit(f"claude-hook: the input is not JSON ({error})")
    if not isinstance(data, dict):
        sys.exit("claude-hook: the input is not a JSON object")
    return data


def base(data: dict[str, Any]) -> Path:
    """The session's directory (`cwd`), or this script's repository."""
    cwd = data.get("cwd")
    return Path(cwd) if isinstance(cwd, str) and cwd else ROOT


def edited_path(data: dict[str, Any]) -> Path | None:
    """The absolute path the tool call edits, or None when it names none;
    exits EXIT_BAD_INPUT on a path no file can have (a NUL byte)."""
    tool_input = data.get("tool_input")
    if not isinstance(tool_input, dict):
        return None
    path = tool_input.get("file_path") or tool_input.get("notebook_path")
    if not isinstance(path, str) or not path:
        return None
    if "\0" in path or "\0" in str(base(data)):
        sys.exit(
            "claude-hook: the edited path holds a NUL byte, which no file name can"
        )
    return Path(os.path.realpath(base(data) / path))


def git_path(path: Path, option: str) -> Path | None:
    """A path `git rev-parse <option>` prints for the repository the path is
    in (from the nearest directory of it that exists), or None outside any."""
    directory = path
    while not directory.is_dir():
        directory = directory.parent
    result = subprocess.run(
        ["git", "-C", str(directory), "rev-parse", "--path-format=absolute", option],
        capture_output=True,
        text=True,
        errors="surrogateescape",
        check=False,
    )
    if result.returncode != 0:
        return None
    return Path(os.path.realpath(result.stdout.rstrip("\n")))


def own_file(path: Path) -> bool:
    """Whether the path is one of ROOT's own files: inside ROOT, and listed
    by ROOT's git (tracked, or untracked and not ignored; a file of a
    repository nested in ROOT, a worktree's included, is not)."""
    if not inside(path, ROOT):
        return False
    result = subprocess.run(
        [
            "git",
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            f":(literal){path}",
        ],
        cwd=ROOT,
        capture_output=True,
        check=False,
    )
    return result.returncode == 0 and os.fsencode(
        path.relative_to(ROOT).as_posix()
    ) in result.stdout.split(b"\0")


def is_moru(root: Path) -> bool:
    """Whether the repository is moru, where .moru/ is the source: it holds
    moru's own tooling and no pin of a release."""
    return (
        all((root / marker).exists() for marker in MORU_MARKERS)
        and not (root / PIN_FILE).exists()
    )


def inside(path: Path, directory: Path) -> bool:
    """Whether the path is the directory or below it."""
    return path == directory or directory in path.parents


def pre_edit(data: dict[str, Any]) -> int:
    """Refuse an edit of the copy of .moru/ in a repository that follows moru,
    the session's own or another (only read: nothing of it is run)."""
    path = edited_path(data)
    root = git_path(path, "--show-toplevel") if path else None
    if path is None or root is None or is_moru(root):
        return 0
    moru_dir = root / ".moru"
    if not inside(path, moru_dir):
        return 0
    print(
        f"claude-hook: {path.relative_to(root)} is part of .moru/, this repository's copy of "
        "the moru release its moru.conf pins, which is never edited here (.moru/README.md): make the "
        "change in the moru repository; a release brings it here with 'just sync-moru'. A rule of this "
        "repository's own goes in docs/rules.md, a script of its own outside .moru/.",
        file=sys.stderr,
    )
    return EXIT_TO_MODEL


def post_edit(data: dict[str, Any]) -> int:
    """Format the edited file with ROOT's formatter, when it is one of
    ROOT's own files (the header)."""
    path = edited_path(data)
    formats = ROOT / ".moru" / "scripts" / "formats.sh"
    if path is None or not path.is_file() or not formats.is_file():
        return 0
    if not own_file(path):
        return 0
    result = subprocess.run(
        [str(formats), "file", str(path)],
        cwd=ROOT,
        capture_output=True,
        text=True,
        errors="replace",
        check=False,
    )
    if result.returncode == 0:
        return 0
    print(
        f"claude-hook: formatting {path.relative_to(ROOT)} failed; fix it, or run 'just fmt':\n"
        f"{result.stdout}{result.stderr}",
        file=sys.stderr,
    )
    return EXIT_TO_MODEL


def session_start() -> int:
    """Print the release ROOT follows and the state of its git hooks."""
    root = ROOT
    manifest = root / moru_regions.MANIFEST
    if is_moru(root):
        print(
            "moru: this is the moru repository; .moru/ is the source of every repository's copy, "
            "edited here (docs/rules.md)."
        )
    elif manifest.is_file():
        try:
            pin = moru_conf.parse(root).pin or "no release (moru.conf pins none)"
        except moru_conf.ConfError as error:
            pin = f"an unreadable moru.conf ({error})"
        try:
            source = moru_regions.manifest_source(manifest.read_bytes())
        except OSError:
            source = ""
        source = source or "a release .moru/MANIFEST does not name (it is unreadable)"
        print(
            f"moru: this repository follows moru {pin}; .moru/ is the copy from {source}, never edited "
            "here (.moru/README.md)."
        )
    else:
        print(
            "moru: .moru/MANIFEST is missing, so the release .moru/ was copied from is unknown; "
            "run 'just sync-moru'."
        )
    if moru_repo.hooks_enabled(root):
        print("moru: the moru git hooks are enabled.")
    else:
        print(
            "moru: the moru git hooks are not enabled; run 'just hooks' before committing."
        )
    return 0


def drop_git_variables() -> None:
    """Drop git's location and pathspec variables (GIT_DIR exported, as
    inside a git hook), so each git call here, and in formats.sh, reads the
    repository it is given."""
    result = subprocess.run(
        ["git", "rev-parse", "--local-env-vars"],
        capture_output=True,
        text=True,
        check=False,
    )
    for name in (*result.stdout.split(), *moru_repo.PATHSPEC_VARS):
        os.environ.pop(name, None)


def main(argv: list[str]) -> int:
    drop_git_variables()
    if argv == ["pre-edit"]:
        return pre_edit(read_input())
    if argv == ["post-edit"]:
        return post_edit(read_input())
    if argv == ["session-start"]:
        read_input()
        return session_start()
    print(USAGE, file=sys.stderr)
    return EXIT_BAD_INPUT


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
