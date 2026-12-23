"""The repository as git sees it, for moru's scripts: its top directory,
its name, whether git runs moru's hooks there, its files, which of them
it tracks and which of them its own `.gitignore` files ignore.

The git() helpers of check-lock.py, check-paths.py, check-version.py and
moru's sync_source.py stay apart: each fails as its caller needs (None,
its own error, bytes), which one shared helper could do only with a mode
per caller (.moru/rules/code.md, No copy and paste).
"""

import os
import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path, PurePosixPath

# A member's hooks, relative to its root.
DEFAULT_HOOKS = ".moru/scripts/hooks"
# git settings that change how a pathspec is read (whether `*` matches
# across `/`, case); the scripts' git calls run without them.
PATHSPEC_VARS = (
    "GIT_LITERAL_PATHSPECS",
    "GIT_GLOB_PATHSPECS",
    "GIT_NOGLOB_PATHSPECS",
    "GIT_ICASE_PATHSPECS",
)


def toplevel(name: str) -> Path | None:
    """The top directory of the repository the current directory is in, as
    `git rev-parse --show-toplevel` prints it; None when git finds none,
    after printing git's error after `<name>: ` (each caller exits with its
    own code)."""
    top = subprocess.run(
        ["git", "rev-parse", "--show-toplevel"],
        capture_output=True,
        text=True,
        errors="surrogateescape",
        check=False,
    )
    if top.returncode != 0:
        print(f"{name}: {top.stderr.strip()}", file=sys.stderr)
        return None
    return Path(top.stdout.rstrip("\n"))


def logical_abspath(path: str) -> str:
    """The absolute path as `cd <path> && pwd` prints it: `.` and `..` resolved
    by name, a symbolic link keeping its own name."""
    base = os.environ.get("PWD", "")
    try:
        if not (base.startswith("/") and Path(base).samefile(".")):
            base = str(Path.cwd())
    except OSError:
        base = str(Path.cwd())
    return os.path.normpath(Path(base) / path)


def manifest_url(root: Path) -> str:
    """The `repository` URL of Cargo.toml's [workspace.package], else of
    pyproject.toml's [project.urls]; empty when neither has one."""
    for name, keys in (
        ("Cargo.toml", (("workspace", "package", "repository"),)),
        (
            "pyproject.toml",
            (("project", "urls", "repository"), ("project", "urls", "Repository")),
        ),
    ):
        try:
            data = tomllib.loads((root / name).read_text(encoding="utf-8"))
        except OSError:
            continue
        except ValueError:  # not UTF-8, or not TOML
            continue
        for path in keys:
            value: object = data
            for part in path:
                value = value.get(part) if isinstance(value, dict) else None
            if isinstance(value, str) and value:
                return value
    return ""


def repo_name(root: Path) -> str:
    """The repository's name, so a clone or worktree under another directory
    name keeps it: the last part of the manifest's `repository` URL, else of
    the `origin` remote's URL (only when root is the top of its own
    repository, not a directory inside another), else the directory name,
    of the main checkout when root is a linked worktree (whose directory is
    named for its branch or session; which directory: main_checkout)."""
    url = manifest_url(root)
    top = subprocess.run(
        ["git", "-C", str(root), "rev-parse", "--show-toplevel"],
        capture_output=True,
        text=True,
        errors="surrogateescape",
        check=False,
    )
    at_top = top.returncode == 0 and top.stdout.strip() == os.path.realpath(root)
    if not url and at_top:
        origin = subprocess.run(
            ["git", "-C", str(root), "remote", "get-url", "origin"],
            capture_output=True,
            text=True,
            errors="surrogateescape",
            check=False,
        )
        url = origin.stdout.strip() if origin.returncode == 0 else ""
    # A local origin (git clone . <dir> records <path>/.; .. and .git occur
    # too) is named by the directory it resolves to; one that does not
    # exist by its last part.
    url = url.removeprefix("file://")
    if url.startswith("/") and Path(url).is_dir():
        url = logical_abspath(url).removesuffix("/.git")
    while url.endswith(("/", "/.")):
        url = url.removesuffix(".").removesuffix("/")
    url = re.split(r"[/:]", url)[-1].removesuffix(".git")
    return (
        url
        or (main_checkout(root) if at_top else Path(logical_abspath(str(root)))).name
    )


def main_checkout(root: Path) -> Path:
    """The directory of the repository at root: root itself, as `cd` names
    it, or for a linked worktree the main checkout, the directory that
    holds git's common directory `.git`; a common directory named
    otherwise (a bare repository, a `--separate-git-dir`) knows no checkout
    and stands for it, its `.git` suffix dropped (`moru-x.git` names
    `moru-x`)."""
    dirs = subprocess.run(
        [
            "git",
            "-C",
            str(root),
            "rev-parse",
            "--path-format=absolute",
            "--git-dir",
            "--git-common-dir",
        ],
        capture_output=True,
        text=True,
        errors="surrogateescape",
        check=False,
    )
    git_dir, _, common = dirs.stdout.rstrip("\n").partition("\n")
    if dirs.returncode != 0 or git_dir == common:
        return Path(logical_abspath(str(root)))
    if Path(common).name == ".git":
        return Path(common).parent
    return Path(common).with_name(Path(common).name.removesuffix(".git"))


def hooks_enabled(root: Path, hooks: str = DEFAULT_HOOKS) -> bool:
    """Whether git runs moru's hooks in the repository at root: its
    `core.hooksPath` resolves to `hooks`, relative to root (moru's own:
    .moru/scripts/hooks) or, in a linked worktree, to the main checkout
    (an absolute setting, which every worktree shares, names that one). The
    hooks are not part of a clone, nor of a first sync."""
    result = subprocess.run(
        # As git reads it: `~/` is the home directory.
        ["git", "-C", str(root), "config", "--type=path", "core.hooksPath"],
        capture_output=True,
        text=True,
        errors="surrogateescape",
        check=False,
    )
    configured = result.stdout.strip()
    if not configured:
        return False
    actual = os.path.realpath(root / configured)
    return actual == os.path.realpath(root / hooks) or actual == os.path.realpath(
        main_checkout(root) / hooks
    )


def git_env() -> dict[str, str]:
    """The environment for a git call that takes pathspecs: without PATHSPEC_VARS."""
    return {k: v for k, v in os.environ.items() if k not in PATHSPEC_VARS}


def git_files(root: Path, *pathspecs: str) -> list[str]:
    """The tracked and untracked (not ignored) paths under root that match
    the pathspecs, relative to root and sorted.

    # Errors
    OSError when git cannot list them.
    """
    return ls_files(root, "--exclude-standard", *pathspecs)


def ls_files(root: Path, exclude: str, *pathspecs: str) -> list[str]:
    """The tracked paths under root that match the pathspecs, and the
    untracked ones the ignore option `exclude` leaves, relative to root and
    sorted.

    # Errors
    OSError when git cannot list them.
    """
    return sorted(set(listed(root, "--cached", "--others", exclude, "--", *pathspecs)))


def listed(root: Path, *arguments: str) -> list[str]:
    """The paths `git ls-files -z` lists with these arguments in root, as it
    lists them.

    # Errors
    OSError when git cannot list them.
    """
    result = subprocess.run(
        ["git", "-C", str(root), "ls-files", "-z", *arguments],
        capture_output=True,
        env=git_env(),
        check=False,
    )
    if result.returncode != 0:
        raise OSError(result.stderr.decode(errors="replace").strip())
    return [os.fsdecode(name) for name in result.stdout.split(b"\0") if name]


def tracked(root: Path, paths: list[str]) -> set[str]:
    """The paths, relative to root, that git tracks: in the index, so a
    commit holds them whatever an ignore rule says.

    # Errors
    OSError when git cannot list them.
    """
    if not paths:
        return set()
    literal = (f":(literal){path}" for path in paths)
    return set(listed(root, "--cached", "--", *literal)) & set(paths)


def clone_files(root: Path, directory: str) -> tuple[list[str], dict[str, str]]:
    """The files under a directory (relative to root) that a commit holds:
    tracked and present, or untracked and not ignored by the repository's
    own `.gitignore` files (gitignored); and the untracked ones those
    ignore, each with its rule.

    # Errors
    OSError when git cannot list or judge them.
    """
    cached = listed(root, "--cached", "--", f":(literal){directory}")
    others = listed(root, "--others", "--", f":(literal){directory}")
    ignored = gitignored(root, others)
    present = [name for name in cached if os.path.lexists(root / name)]
    kept = [name for name in others if name not in ignored]
    return sorted(present + kept), ignored


def linked_dir(root: Path, path: str) -> str | None:
    """The first symlinked directory on the path (relative to root) of a
    generated file, wherever it leads: git tracks the link, not the file
    under it. None when there is none."""
    for parent in reversed(PurePosixPath(path).parents[:-1]):
        if (root / parent).is_symlink():
            return str(parent)
    return None


def check_ignore(options: list[str], paths: list[str]) -> dict[str, str]:
    """The paths `git check-ignore -z -v --no-index` reports, git run with
    the options (where the repository is, config settings), each with the
    rule that matched, `<file>:<line>:<pattern>`.

    # Errors
    OSError when git cannot tell.
    """
    result = subprocess.run(
        ["git", *options, "check-ignore", "-z", "-v", "--no-index", "--stdin"],
        input=b"".join(os.fsencode(path) + b"\0" for path in paths),
        capture_output=True,
        env=git_env(),
        check=False,
    )
    # Exit 1: none of them is ignored.
    if result.returncode not in (0, 1):
        raise OSError(result.stderr.decode(errors="replace").strip())
    fields = [os.fsdecode(field) for field in result.stdout.split(b"\0")]
    # Four fields a path: source, line, pattern, path; a negation that
    # matched last is shown too, and leaves the path not ignored.
    return {
        fields[i + 3]: f"{fields[i]}:{fields[i + 1]}:{fields[i + 2]}"
        for i in range(0, len(fields) - 3, 4)
        if not fields[i + 2].startswith("!")
    }


def gitignored(root: Path, paths: list[str]) -> dict[str, str]:
    """The paths, relative to root, that the repository's own `.gitignore`
    files ignore, by git's own rules (negations, a pattern on a leading
    directory), and nothing else: no `.git/info/exclude` and no global
    excludes file, so the answer does not depend on the machine. Its own
    are tracked, or untracked and not ignored by the `.gitignore` files
    alone (before the first commit too; one that ignores itself, `*`, is
    not), so no machine's excludes decide which are read either. git
    offers no flag to read only some ignore files, so
    those (their working-tree content; a symlink is not read, as git does
    not) are copied to the same paths in an empty temporary repository
    with no template, and git judges the paths there. A path written with
    its `/` is a directory, made there so a pattern for directories alone
    (`out/`) matches it; no other path exists there, and that pattern
    matches it only as a leading directory. Each path comes with the rule
    that matched (check_ignore).

    # Errors
    OSError when git cannot list or judge them.
    """
    names = ls_files(root, "--exclude-per-directory=.gitignore", ":(glob)**/.gitignore")
    with tempfile.TemporaryDirectory(prefix="moru-ignore-") as temporary:
        tree = Path(temporary, "tree")
        git_dir = Path(temporary, "git")
        for name in names:
            source = root / name
            if source.is_symlink() or not source.is_file():
                continue
            (tree / name).parent.mkdir(parents=True, exist_ok=True)
            (tree / name).write_bytes(source.read_bytes())
        tree.mkdir(exist_ok=True)
        init = subprocess.run(
            ["git", "init", "-q", "--bare", "--template=", str(git_dir)],
            capture_output=True,
            env=git_env(),
            check=False,
        )
        if init.returncode != 0:
            raise OSError(init.stderr.decode(errors="replace").strip())
        # A directory is judged as one where it exists: git reads `x/`
        # as a path under x, which `/x/*` matches.
        asked = {}
        for path in paths:
            if path.endswith("/") and ".." not in PurePosixPath(path).parts:
                (tree / path).mkdir(parents=True, exist_ok=True)
                asked[path.rstrip("/")] = path
            else:
                asked[path] = path
        options = [f"--git-dir={git_dir}", f"--work-tree={tree}"]
        settings = [f"core.excludesFile={os.devnull}", "core.ignoreCase=false"]
        for setting in settings:
            options += ["-c", setting]
        found = check_ignore(options, list(asked))
        return {asked.get(path, path): rule for path, rule in found.items()}


# git's variables that name a repository's directories and index, which a
# hook sets.
LOCATION_VARS = (
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
)


def attributes(
    root: Path, paths: list[str], names: tuple[str, ...]
) -> dict[str, set[str]]:
    """For each path, the values the repository's own .gitattributes files
    in the working tree give the named attributes (`set`, `unset`,
    `unspecified` or a value): git is pointed at an empty git directory, so
    it reads no `.git/info/attributes`, and told to read no system or user
    attributes file either (as formats.sh does); a hook's location
    variables, which would name the repository's own git directory, are
    dropped.

    # Errors
    OSError when git cannot tell.
    """
    env = {
        **{k: v for k, v in git_env().items() if k not in LOCATION_VARS},
        "GIT_ATTR_NOSYSTEM": "1",
    }
    with tempfile.TemporaryDirectory() as empty:
        init = subprocess.run(
            ["git", "init", "-q", "--bare", "--template=", empty],
            capture_output=True,
            env=env,
            check=False,
        )
        if init.returncode != 0:
            raise OSError(init.stderr.decode(errors="replace").strip())
        result = subprocess.run(
            [
                "git",
                f"--git-dir={empty}",
                f"--work-tree={root}",
                "-c",
                "core.attributesFile=/dev/null",
                "check-attr",
                "-z",
                "--stdin",
                *names,
            ],
            input=b"".join(os.fsencode(path) + b"\0" for path in paths),
            capture_output=True,
            cwd=root,
            env=env,
            check=False,
        )
    if result.returncode != 0:
        raise OSError(result.stderr.decode(errors="replace").strip())
    fields = [os.fsdecode(field) for field in result.stdout.split(b"\0")]
    out: dict[str, set[str]] = {}
    for i in range(0, len(fields) - 2, 3):
        out.setdefault(fields[i], set()).add(fields[i + 2])
    return out
