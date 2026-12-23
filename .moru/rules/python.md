# Python

Rules for Python code: a repository of `kind = python` (`moru.conf`), the
Python projects of a Rust repository, and the Python tooling of any other.
They add to the rules for any language (`code.md`, `dependencies.md`,
`testing.md`).

## Toolchain

- The newest stable Python, installed with `uv python install <x.y>` (a
  bare `uv python install` installs the newest only when uv has none yet;
  a newer `<x.y>` may need `uv self update` first).
- Everything runs through `uv` (a machine prerequisite): no
  `pip install`, global packages or hand-made virtual environments.
- Python files are formatted and linted with `ruff`, run by `uvx` at the
  version pinned in `.moru/scripts/formats.sh` (`just fmt`, `just lint`);
  `uvx` downloads it from PyPI on first use (version-pinned, not
  hash-checked) and runs it from its cache after. Every Python file is
  formatted with ruff's default settings (88 columns), so one format holds
  in every repository. A repository's own ruff settings apply only to
  linting, and agree with that format: for example, no lint rule that
  asks for single quotes or for shorter lines. moru's scripts follow the shared
  ruff rules (`.moru/scripts/ruff.toml`), which require the types of every
  function's parameters and return value (`ANN`). A type checker checks
  the code against those types where a repository runs one
  (in `verify-local`); moru checks its own scripts with `ty`, pinned in
  its justfile and run by `uvx` (`just lint`).

## Projects

- A Python repository (`kind = python`) is one uv project at
  the root: `pyproject.toml`, with `requires-python`, and the `uv.lock`
  that matches it, both committed (`just verify` checks them, with
  `uv lock --check`); `just setup` runs `uv sync --locked`, which also
  removes from the environment any package `uv.lock` does not list. Its
  own type checks and tests go in its `verify-local` recipe.
- Its environment is `.venv/` at the root, where `uv sync` puts it
  (`dependencies.md#development-tools`, *Standard locations*).
- Its version is a static `version = "<x.y.z>"` under `[project]` (not
  `dynamic`), equal to the newest `CHANGELOG.md` section
  (`versioning.md#version-numbers`). The checks parse `pyproject.toml`
  as TOML, so any spelling uv reads the same way is accepted.
- A public Python repository publishes no package: moru has no rules for
  publishing to PyPI yet.
- `requires-python` is `">=<x.y>"`, the newest stable when written. A
  project may keep an older one while a direct dependency does not support
  the newest yet; adding that exception is a maintainer decision
  (`README.md#maintainer-decisions`), its reason in `docs/rules.md` names
  the dependency, and the project moves to the newest once it does.

## Python in a Rust repository

A Rust repository may hold one Python project as a main part of its work
(statistics, research, model training). Its `moru.conf` then says
`kind = rust,python` — the first language at the root, each later one in
a directory — and names the project's directory with `python = <dir>`
(`.moru/scripts/moru_conf.py`): a uv project there, with
`pyproject.toml`, `requires-python` and a committed `uv.lock`, as in
*Projects*. Everything `kind = rust` gets applies to it as well.

- `just verify` checks it as the root project of `kind = python`
  (`uv lock --check`), `just setup` runs `uv sync --locked` for it, and
  `just lint` covers its files. Its tests go in the repository's
  `verify-local` recipe (`README.md#using-moru-elsewhere`), run through
  `.moru/scripts/guard.sh` (`guard.sh uv run --locked --project <dir>
  pytest`, for example), so they stay within the machine's limits
  (`dependencies.md#machine-resources`). They follow `testing.md`:
  offline and deterministic (fixed seeds).
- A long run (training, a research loop) is not a test and does not go
  through `guard.sh`, whose queue it would hold for its whole length; the
  repository bounds its memory and priority another way, stated in its
  `docs/rules.md`.
- It is never part of a shipped build, and the Rust tests never depend on
  it. What it hands to Rust (a data file, a model) is external input,
  validated where Rust reads it (`principles.md`).
- Its name, version and description are its own (*Description* in
  `style.md` names the root project only). Its directory is a row of the
  `CLAUDE.md` map, and its environment `.venv/` in that directory, which
  the repository's own `.gitignore` lines ignore (the `moru:gitignore`
  region ignores only the root's).

## Dependencies

- A direct dependency of a project (`[project] dependencies` and
  optional dependencies) has its reason in the repository's
  `docs/design/architecture.md`, and adding one is a maintainer decision
  (`README.md#maintainer-decisions`), as for a crate
  (`rust.md#dependencies`). A dependency group used only for development
  or tests is reviewed when added (`dependencies.md`). `uv.lock` pins
  every package, with hashes, and `uv sync --locked` installs exactly
  those. The inline dependencies of a script (*Scripts*) are offline
  tooling, reviewed when added.

## Scripts

- Outside its Python projects (*Python in a Rust repository*), a Rust
  repository uses Python only for offline tooling (e.g. reference-vector
  generators, and moru's shared scripts in `.moru/scripts/`, which also
  run around builds and tests), never in a shipped build or by the tests
  themselves, which read the committed output.
- A script runs with `uv run` and declares its `requires-python` and pinned
  dependencies inline (PEP 723), or its directory commits a `uv.lock`.
