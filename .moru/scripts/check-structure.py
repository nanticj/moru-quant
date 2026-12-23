#!/usr/bin/env -S uv run --offline --no-python-downloads --no-config --quiet --no-project --managed-python --python >=3.15 python -S -E
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Enforce the shared shape of a moru member repository (.moru/rules/style.md):
the document set, each file of it one a commit made here holds (tracked,
or untracked and ignored by no rule git reads here: the repository's
`.gitignore` files, `.git/info/exclude` and the user's default excludes
file (`core.excludesFile` is outside the supported setup), any
of which keeps it out of `git add`; moru_structure.ignored_here), and
`docs/references/` holding such a file; one level-1 heading, the title, in
README.md, CLAUDE.md and llms.txt (headings: moru_markdown.headings); the
order and top-level sections of those three, with nothing else before
their first section or around their closing regions (moru_shapes.py); the
backlog's top-level sections, exactly its four; the table headers of
docs/README.md and terminology.md, and `## Open questions` last in
architecture.md; the
status label; and one identical description in README.md, CLAUDE.md,
llms.txt and, in Rust, the crate manifest and the crate root, in Python,
pyproject.toml. In a public Rust repository, every crate it publishes is
`<repository>` or `<repository>-<part>`, takes the workspace version, and
has a one-sentence description, the same in its manifest and its crate
root, and no file is marked `moru-width=own` (a private repository's own
wide pages); a repository is named by moru_repo.repo_name.

    .moru/scripts/check-structure.py

A private repository (moru.conf) is held only to what applies to any
repository: CLAUDE.md and its shape, one title in a README.md or llms.txt
it has, docs/rules.md, the changelog, crates
under crates/ that inherit the shared lints and say `publish = false`
(it publishes none); one of kind = plain has no
Cargo.toml to check. A main Python project — the root with kind = python,
or the `python = <dir>` of kind = rust,python — is a uv project:
pyproject.toml with `requires-python`, and a uv.lock that matches it (`uv
lock --check`, which may fetch from the package index but never downloads
a Python: one that satisfies `requires-python` must be installed).
Manifests are parsed as TOML, so any spelling cargo and uv read the same
way is accepted. Region contents are checked by check-moru.py; this script
checks presence and order. Exit 1 on a finding, 2 when moru.conf is
malformed, the repository cannot be found or an argument is given (it
takes none).

A sentence is told by its end, so a description holding ". " is refused as
two (reword an abbreviation such as "e.g. "). A line before the `//! #`
title of lib.rs is read as the title, so the description is refused as
differing, never passed. In `## Scope`, a list item continues only on lines
indented with spaces; an indented paragraph after the `Out of scope` one
passes. Failing loudly rather than with a finding, as each is rare: a
shape TOML allows but cargo or uv refuses (`project = 1`), and a README.md,
CLAUDE.md, llms.txt, backlog or lib.rs that cannot be read, stop with a
traceback; a manifest that cannot be read or is not TOML is named, and
brings the findings that follow from it (a differing description, no
requires-python, a stale uv.lock).
"""

import json
import re
import subprocess
import sys
from pathlib import Path, PurePosixPath

# A sibling in .moru/scripts/, found at run time; a member's type checker,
# run from the member's root, cannot resolve it.
import moru_conf  # type: ignore
import moru_repo  # type: ignore
import moru_shapes  # type: ignore
import moru_structure  # type: ignore
from moru_structure import Check  # type: ignore

EXIT_ERROR = 2
# The `<part>` of a crate `<repository>-<part>`: one lowercase word.
PART = r"[a-z][a-z0-9]*"
# Cargo target kinds that are not a crate root.
NOT_SHIPPED = {"test", "bench", "example", "custom-build"}
PUBLIC_DOCS = (
    "README.md",
    "llms.txt",
    "SECURITY.md",
    "LICENSE-MIT",
    "LICENSE-APACHE",
    "docs/README.md",
    "docs/design/architecture.md",
    "docs/design/terminology.md",
    "docs/plans/backlog.md",
)
LAYOUT = {
    "flat": (r"[^/]+", "crates/<name>/Cargo.toml"),
    "grouped": (
        r"[^/]+(/[^/]+)?",
        "crates/<name>/Cargo.toml or crates/<group>/<name>/Cargo.toml",
    ),
}


def is_public(conf: moru_conf.Conf) -> bool:
    """Whether the repository is public (moru.conf `visibility`)."""
    return conf.visibility != "private"


def check_documents(check: Check, conf: moru_conf.Conf, repo: str) -> None:
    """The document set and the shapes of README.md, CLAUDE.md, llms.txt and the backlog."""
    public = is_public(conf)
    required = ["CLAUDE.md", "CHANGELOG.md", "docs/rules.md"]
    required += ["Cargo.toml", "Cargo.lock"] if moru_conf.has_rust(conf) else []
    project = moru_conf.python_project(conf)
    if project:
        required += [
            project_path(project, "pyproject.toml"),
            project_path(project, "uv.lock"),
        ]
    if public:
        required += PUBLIC_DOCS
        if moru_conf.has_rust(conf):
            required += [f"crates/{repo}/Cargo.toml", f"crates/{repo}/src/lib.rs"]
    for path in required:
        if not check.exists(path):
            check.fail(f"missing {path}")
    present = [path for path in required if check.exists(path)]
    try:
        for path, rule in moru_structure.ignored_here(check.root, present).items():
            check.fail(
                f"{path}: git ignores it ({rule}), so a commit leaves it out and a clone lacks it; "
                "make that rule not match it"
            )
        if public:
            moru_structure.check_references(check)
            moru_structure.check_width(check)
    except OSError as error:
        check.fail(f"cannot ask git about the repository's files: {error}")
    for path in ("README.md", "CLAUDE.md", "llms.txt"):
        if check.exists(path):
            check.one_title(path)
    if public and check.exists("README.md"):
        check.title_is("README.md", f"# {repo}")
        check.in_order("README.md", moru_shapes.README_ORDER)
        check_status_label(check)
        check.spans("README.md")
        check.last_line_is("README.md", "<!-- <<< moru:license -->")
        sections = check.sections_outside_regions("README.md")
        if sections != ["## Principles", "## Scope"]:
            check.fail(
                "README.md: top-level sections outside the moru regions must be exactly "
                f"'## Principles', '## Scope' (found: {'|'.join(sections) or 'none'})"
            )
        if finding := moru_shapes.scope_finding(check.lines("README.md")):
            check.fail(
                f"README.md: ## Scope: {finding}; it holds a list ('- ' items) of what develop implements, "
                f"then optionally a paragraph starting '{moru_shapes.OUT_OF_SCOPE}'; plans go in docs/plans/backlog.md "
                "(.moru/rules/style.md#readme)"
            )
    if check.exists("CLAUDE.md"):
        # A private repository's title is free: it has no published name.
        if public:
            check.title_is("CLAUDE.md", f"# {repo}")
        elif not re.match(r"# .", (check.lines("CLAUDE.md") or [""])[0]):
            check.fail("CLAUDE.md: first line must be a '# <name>' title")
        check.in_order("CLAUDE.md", moru_shapes.CLAUDE_ORDER)
        check.spans("CLAUDE.md")
        check.last_line_is("CLAUDE.md", "<!-- <<< moru:claude-assistant -->")
        sections = check.sections_outside_regions("CLAUDE.md")
        if sections != ["## Map"]:
            check.fail(
                "CLAUDE.md: the only top-level section outside the moru regions is '## Map' "
                f"(found: {'|'.join(sections) or 'none'}); the repository's own rules and "
                "instructions go in docs/rules.md (.moru/rules/style.md#document-set)"
            )
    if public and check.exists("llms.txt"):
        check.title_is("llms.txt", f"# {repo}")
        check.in_order("llms.txt", moru_shapes.LLMS_ORDER)
        check.spans("llms.txt")
        check.last_line_is("llms.txt", "<!-- <<< moru:llms-optional -->")
    # A private repository's backlog has no shape of its own (.moru/rules/style.md).
    if public and check.exists("docs/plans/backlog.md"):
        # It holds no moru region: these are all its sections.
        sections = check.sections_outside_regions("docs/plans/backlog.md")
        if sections != moru_shapes.BACKLOG_SECTIONS:
            check.fail(
                "docs/plans/backlog.md: its top-level sections must be exactly "
                f"{', '.join(repr(s) for s in moru_shapes.BACKLOG_SECTIONS)}, in this order "
                f"(found: {'|'.join(sections) or 'none'}; .moru/rules/style.md#document-set)"
            )
    if public:
        moru_structure.check_design_documents(check)


def project_path(project: str, name: str) -> str:
    """A file of the Python project at `project` (`.`: the root), relative to the root."""
    return str(PurePosixPath(project, name))


def check_python_project(check: Check, project: str) -> None:
    """The main Python project (moru_conf.python_project): requires-python, and
    a uv.lock that matches."""
    # moru.conf allows only a path of names; a symbolic link among them could
    # still lead out, and uv would then write the environment there.
    if not (check.root / project).resolve().is_relative_to(check.root.resolve()):
        check.fail(
            f"{project} (moru.conf: python) leads outside the repository; the project must be inside it"
        )
        return
    pyproject, lock = (
        project_path(project, "pyproject.toml"),
        project_path(project, "uv.lock"),
    )
    if not (check.exists(pyproject) and check.exists(lock)):
        return
    if "requires-python" not in check.toml(pyproject).get("project", {}):
        check.fail(
            f"{pyproject} declares no requires-python (.moru/rules/python.md#projects)"
        )
    # The user's uv configuration applies, as to `uv sync --locked` in setup,
    # so the two agree; --no-config would also drop the project's [tool.uv].
    result = subprocess.run(
        [
            "uv",
            "lock",
            "--check",
            "--no-python-downloads",
            "--project",
            str(check.root / project),
        ],
        capture_output=True,
        check=False,
    )
    if result.returncode != 0:
        check.fail(
            f"{lock} does not match {pyproject}, or cannot be checked (is a Python that satisfies "
            "requires-python installed? 'uv python install <x.y>'); see 'uv lock --check', and run 'uv lock'"
        )


def check_crates(
    check: Check, conf: moru_conf.Conf, repo: str
) -> list[tuple[str, str]]:
    """Every workspace member is a crate under crates/ that inherits the shared
    lints: a crate without `[lints] workspace = true` silently drops all of them
    (`unsafe_code`, `unwrap_used`, `missing_docs`, ...). A path crate inside the
    repository joins the workspace on its own, so the members come from cargo,
    not from a directory listing. In a public repository, a crate it publishes
    (not `publish = false`) is named `<repo>` or `<repo>-<part>` and takes the
    workspace version (.moru/rules/style.md#names).

    Returns the manifest and crate root of each published crate but `<repo>`,
    whose description is checked with the repository's."""
    others: list[tuple[str, str]] = []
    if not check.exists("Cargo.toml"):
        return others
    try:
        result = subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--no-deps", "--offline"],
            cwd=check.root,
            capture_output=True,
            text=True,
            errors="surrogateescape",
            check=False,
        )
    except OSError as error:
        check.fail(f"cannot run cargo ({error.strerror}); the crates were not checked")
        return others
    if result.returncode != 0:
        check.fail(f"cargo metadata failed: {result.stderr.strip()}")
        return others
    public = is_public(conf)
    real = check.root.resolve()
    pattern, layout = LAYOUT.get(conf.crates, LAYOUT["flat"])
    for package in json.loads(result.stdout)["packages"]:
        manifest = Path(package["manifest_path"])
        relative = (
            manifest.relative_to(real) if manifest.is_relative_to(real) else manifest
        )
        name = "/".join(relative.parts[1:-1])
        if not (
            relative.parts[0] == "crates"
            and relative.name == "Cargo.toml"
            and re.fullmatch(pattern, name)
        ):
            check.fail(f"workspace member {relative} must be a crate at {layout}")
            continue
        data = check.toml(str(relative))
        # A private repository publishes no crate (.moru/rules/README.md);
        # `publish = []` (no registry) means the same to cargo.
        if not public and package_field(check, data, "publish", default=True) not in (
            False,
            [],
        ):
            check.fail(
                f"{relative}: a private repository's crate needs 'publish = false' under '[package]'"
            )
        if data.get("lints", {}).get("workspace") is not True:
            check.fail(
                f"{relative}: needs 'workspace = true' under '[lints]' (the shared lints)"
            )
        if not public or package_field(check, data, "publish", default=True) in (
            False,
            [],
        ):
            continue
        crate = package["name"]
        if not re.fullmatch(rf"{re.escape(repo)}(-{PART})?", crate):
            check.fail(
                f"{relative}: a published crate is named '{repo}' or '{repo}-<part>' (got: '{crate}')"
            )
        elif name != crate:
            check.fail(
                f"{relative}: a published crate lives at crates/{crate}/ (got: crates/{name}/)"
            )
        for key in ("version", "rust-version"):
            if data.get("package", {}).get(key) != {"workspace": True}:
                check.fail(
                    f"{relative}: needs '{key}.workspace = true' under '[package]' (one for all crates)"
                )
        # The crate root: any target but those that are not shipped.
        roots = [
            t["src_path"]
            for t in package["targets"]
            if not set(t["kind"]) & NOT_SHIPPED
        ]
        if crate != repo:
            root = Path(roots[0]) if roots else None
            shown = (
                ""
                if root is None
                else str(root.relative_to(real) if root.is_relative_to(real) else root)
            )
            others.append((str(relative), shown))
    return others


def check_description(
    check: Check, conf: moru_conf.Conf, repo: str, crates: list[tuple[str, str]]
) -> None:
    """One description, word for word, in every place that states it; each
    other published crate's own, in its manifest and its crate root."""
    for manifest, lib in crates:
        own = str(package_field(check, check.toml(manifest), "description", default=""))
        if not own.endswith(".") or ". " in own:
            check.fail(
                f"{manifest}: the description must be one sentence ending in '.' (got: {own})"
            )
        text = check.paragraph_after_title(lib, "//! ") if lib else ""
        if lib and text != own:
            check.fail(
                f"{lib}: description differs from {manifest} (expected: {own} | got: {text})"
            )
    if not all(check.exists(path) for path in ("README.md", "CLAUDE.md", "llms.txt")):
        return
    desc = check.paragraph_after_title("README.md")
    if not desc.endswith(".") or ". " in desc:
        check.fail(
            f"README.md: the description must be one sentence ending in '.' (got: {desc})"
        )
    other = {
        "CLAUDE.md": check.paragraph_after_title("CLAUDE.md"),
        "llms.txt": check.blockquote("llms.txt"),
    }
    if moru_conf.has_rust(conf):
        manifest, lib = f"crates/{repo}/Cargo.toml", f"crates/{repo}/src/lib.rs"
        if check.exists(manifest):
            other[manifest] = str(
                package_field(check, check.toml(manifest), "description", default="")
            )
        if check.exists(lib):
            other[lib] = check.paragraph_after_title(lib, "//! ")
    elif conf.kind == "python" and check.exists("pyproject.toml"):
        project = check.toml("pyproject.toml").get("project", {})
        if project.get("name") != repo:
            check.fail(
                f"pyproject.toml: [project] name must be '{repo}' (got: '{project.get('name', '')}')"
            )
        other["pyproject.toml"] = str(project.get("description", ""))
    for path, text in other.items():
        if text != desc:
            check.fail(
                f"{path}: description differs from README.md (expected: {desc} | got: {text})"
            )
    check_status(check)


def status_label(check: Check, path: str, pattern: str) -> str | None:
    """The label of the first line the status pattern matches; None when none does."""
    lines = check.lines(path)
    i = moru_shapes.first_match(lines, pattern)
    match = re.match(pattern, lines[i]) if i >= 0 else None
    return match[1] if match else None


def check_status_label(check: Check) -> None:
    """A member's status label is one of moru_shapes.STATUS_LABELS (moru's
    own, `active`, is not a member's)."""
    label = status_label(check, "README.md", moru_shapes.STATUS_LINE)
    if label and label not in moru_shapes.STATUS_LABELS:
        check.fail(
            f"README.md: status label '{label}' is not one of "
            f"{', '.join(moru_shapes.STATUS_LABELS)} (.moru/rules/style.md#readme)"
        )


def check_status(check: Check) -> None:
    """The status label is one fact: llms.txt's is README.md's."""
    readme = status_label(check, "README.md", moru_shapes.STATUS_LINE)
    llms = status_label(check, "llms.txt", moru_shapes.LLMS_ORDER[1][1])
    if readme and llms and readme != llms:
        check.fail(
            f"llms.txt: status label '{llms}' differs from README.md ('{readme}')"
        )


def package_field(
    check: Check, manifest: dict, field: str, *, default: object
) -> object:
    """A `[package]` field of a parsed crate manifest, from the root's
    `[workspace.package]` when it says `workspace = true`, as cargo reads it."""
    value = manifest.get("package", {}).get(field, default)
    if isinstance(value, dict) and value.get("workspace") is True:
        value = (
            check.toml("Cargo.toml")
            .get("workspace", {})
            .get("package", {})
            .get(field, default)
        )
    return value


def main() -> int:
    moru_conf.no_arguments()
    root = moru_repo.toplevel("check-structure")
    if root is None:
        return EXIT_ERROR
    try:
        conf = moru_conf.parse(root)
    except moru_conf.ConfError as error:
        print(error, file=sys.stderr)
        return EXIT_ERROR
    repo = moru_repo.repo_name(root)
    public = is_public(conf)
    check = Check(root)
    check_documents(check, conf, repo)
    project = moru_conf.python_project(conf)
    if project:
        check_python_project(check, project)
    crates = check_crates(check, conf, repo)
    if public:
        check_description(check, conf, repo, crates)
    if check.failed:
        return 1
    print(f"check-structure: ok ({repo}{'' if public else ', private'})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
