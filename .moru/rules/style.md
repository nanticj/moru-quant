# Style

Every moru repository has the same names, files, document shapes and formats, so
the family reads as one project. `.moru/scripts/check-structure.py`,
`.moru/scripts/check-version.py` (the newest `CHANGELOG.md` heading) and
`.moru/scripts/formats.sh` (in `just verify`) enforce the parts their headers
list (in moru, `just structure` checks the description, the status label and
the README's sections, and `just moru-check` the generated regions); the rest
is checked in review, among it the form of the repository's name (which
`new-member.sh` checks when it creates a member), one `#` in documents other
than `README.md`, `CLAUDE.md` and `llms.txt`, and dates in `CHANGELOG.md`.
New members start from `just new-member` in the moru repository. *Names*,
*Document set*, *Description*, *README* and *llms.txt* apply to public
repositories only; a private one
(`README.md#using-moru-elsewhere`) has `CLAUDE.md` (shape as in *Document set*,
with any title; the description is optional), `CHANGELOG.md` and
`docs/rules.md`. Every repository also has the files of its kind (`moru.conf`):
in Rust (`kind = rust`) `Cargo.toml` and `Cargo.lock` at the root and its crates
under `crates/<name>/` (a private one with `crates = grouped` also under
`crates/<group>/<name>/`); in Rust and Python
(`kind = rust,python`) those, and `pyproject.toml` and `uv.lock` in the
directory `python = <dir>` names (`python.md#python-in-a-rust-repository`); in
Python (`kind = python`) `pyproject.toml` and `uv.lock` at the root
(`python.md#projects`); and in neither (`kind = plain`) nothing more.

## Names

- Repository: `moru-<area>`, where the area is one lowercase word: a
  letter, then letters or digits (`moru-net`, `moru-quant`). In Rust,
  its core crate has the same name and lives at `crates/moru-<area>/` in
  the repository's workspace; in Python, the project in `pyproject.toml`
  has the same name.
- A Rust repository may hold more crates it publishes, each named
  `moru-<area>-<part>` (the part one lowercase word, formed like the
  area) and kept at `crates/moru-<area>-<part>/`: parts whose boundaries
  cargo enforces (a part that cannot reach another, a core that does no
  IO), changed and reviewed together. They all take the workspace version
  (`version.workspace = true`) and are released together
  (`releasing.md#distribution`). A crate the repository does not publish
  (`publish = false`, a test helper) may have any name.

## Document set

Every member repository has exactly these documents (more only when a rule
asks for them):

| Path | Shape |
|---|---|
| `README.md` | See *README* below |
| `LICENSE-MIT`, `LICENSE-APACHE` | Generated |
| `llms.txt` | See *llms.txt* below |
| `CLAUDE.md` | `# <repository>`, description, `## Map` (the canonical map of the repository; what a sync generates needs no row), then the `moru:claude-rules` and `moru:claude-assistant` regions, last; the repository's own rules and Claude Code instructions go in `docs/rules.md`, which the rules region imports |
| `CHANGELOG.md` | Keep a Changelog; one `## [<x.y.z>]` section per version, newest first; no dates |
| `SECURITY.md` | Generated |
| `docs/README.md` | `Path \| Purpose` index of `docs/` |
| `docs/rules.md` | Repository-specific rules (tighten or extend the common rules) |
| `docs/design/architecture.md` | Decisions with reasons; ends with `## Open questions` |
| `docs/design/terminology.md` | `Korean \| English (used in code and docs) \| Context` table; more columns may follow, e.g. `Provider terms` (`<provider>: <name>`, `language.md`); a term with no Korean form leaves that cell empty |
| `docs/references/` | External specifications that reference values cite (`testing.md`) |
| `docs/plans/backlog.md` | Exactly `## 1 — Now`, `## 2 — Next`, `## 3 — Later`, `## 4 — Icebox`, no other `##` section; items with acceptance criteria |

The moru repository has `README.md`, `llms.txt`, `CLAUDE.md`, `CHANGELOG.md`,
`SECURITY.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `justfile`, `.editorconfig`,
`.gitignore`, `.gitattributes`, `.claude/settings.json`, `ruff.toml`, `ty.toml`,
`docs/rules.md`, `.moru/` (the source of every repository's copy), `skeleton/`,
`scripts/` and `tests/`, and `docs/plans/active/<slug>.md` while a plan is open
(`documentation.md#repository-documents`). Its `CLAUDE.md` map is the index of
`docs/`, which needs no `docs/README.md` of its own.

## Description

Each repository has one description: one sentence ending in a period,
identical word for word in `README.md`, `CLAUDE.md`, `llms.txt` (the `> `
line) and, in Rust, the core crate's `description` and the first
paragraph of its crate root (`lib.rs`), in Python, the `description` in
`pyproject.toml`. Prose copies are wrapped; the comparison ignores line
breaks. Every other crate a Rust repository publishes has its own
one-sentence description, identical in its `description` and the first
paragraph of its crate root.

## README

In this order, nothing else at the top level:

1. `# <repository>`
2. The description (see *Description*).
3. Status line: `> **Status: <label>.** <one sentence>`, label one of
   `pre-alpha`, `alpha`, `beta`, `stable` (members) or `active` (moru).
   A member's does not list what is implemented; its *Scope* does.
4. The `moru:about` region.
5. Member repositories: exactly `## Principles`, then `## Scope`;
   Principles state the three priorities (*Formats*), one item each. Scope
   is a `- ` list of what `develop` implements (a member with nothing
   implemented yet says so as its one item). Plans are not stated there,
   so a reader never takes one for a feature; they live in
   `docs/plans/backlog.md`. After the list, a paragraph starting
   `Out of scope` may name what is excluded. An item names what the
   repository offers; a module, public or not, that serves an item (URI
   parsing for an HTTP client) belongs to it and is not an item of its
   own (in Rust, a public one is in the crate root's API map:
   `documentation.md#api-documentation`).
   The moru repository: `## Members`, `## Contents`, `## Setup`.
6. The `moru:development` region.
7. The `moru:license` region, last.

In Rust, crates.io shows this file as the page of every published crate
whose `readme` names it: cargo copies it into the package as `README.md`
(Verified: `cargo package` of a crate with `readme = "../../README.md"`,
cargo 1.100.1, 2026-12-20). crates.io resolves a relative link from the
crate's directory, not the root (Verified:
`crates.io:crates/crates_io_markdown/src/lib.rs`, 2026-12-19), so a member's
README links any file those crates' directories do not all hold by its full
URL. The license links stay relative: each crate's directory holds the files
as symlinks, whose GitHub page shows the target's path and links to it
(Verified: the page of `serde:serde/LICENSE-MIT`, 2026-12-20).

## llms.txt

`# <repository>`, the description as a `> ` line, a status paragraph
(`Status: <label> — …`, the README's label; a member's points at the
README's *Scope* rather than listing what is implemented), `## Start here`
(repository-specific links; with several crates, each crate's API map),
any sections of its own, then the `moru:llms-rules` and
`moru:llms-optional` regions, last (moru adds `## Members` before them).

## Formats

- Identifiers follow the language defaults; domain terms use the English
  form from `docs/design/terminology.md`; the names in an external API's
  messages are kept as the API writes them (`language.md`).
- Headings in sentence case; one `#` per file.
- Prose wrapped at 80 characters, counted by `rumdl` (run by
  `.moru/scripts/formats.sh`; what may be longer and how it wraps: its
  `rumdl.toml`). Comments in code have no set width: the formatters leave them
  as written, and a long one is no finding in review. A markdownlint, `rumdl` or
  `prettier-ignore` comment is refused. A page not written for this repository
  (kept as written) is exempted by path with `<path> -moru-width` in
  `.gitattributes`, which turns off this check and the check of the paths it
  names (`documentation.md#principles`: they are its source's). A private
  repository may exempt its own pages from the width alone, for a reason its
  `docs/rules.md` gives, with `<path> moru-width=own`. The whitespace checks
  apply to both.
- `code` formatting for paths, identifiers, commands and crate names;
  **bold** only for the key term of a paragraph; *italics* for names of
  sections and documents.
- Lists: no trailing period unless the item is a full sentence.
- Em dash with spaces ( — ) for an aside; en dash for ranges (1–3).
- Dates in ISO 8601 (`2026-11-28`); crate versions `0.1.0`, tags `v0.1.0`.
- The priorities are always stated as in `principles.md`: correctness and
  security, performance, minimal external dependencies.
- Index tables use `Path | Purpose`, one factual line per row.
