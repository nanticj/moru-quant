# moru-quant

Rust library for quantitative finance: derivatives valuation, statistics for
backtest validation, performance and risk, and streaming indicators, with no
I/O.

## Map

| Path | Purpose |
|---|---|
| `.cargo/mutants.toml` | `cargo-mutants` configuration: equivalent-mutant exclusions with their reasons |
| `clippy.toml` | Repository lint configuration: bans `std` functions whose bits differ by target (`docs/design/architecture.md#determinism`) |
| `Cargo.toml` | Workspace manifest: explicit `members`, shared package metadata, `moru:lints` region (generated) + float lints |
| `crates/moru-quant/` | The published library crate |
| `moru.conf` | How the moru common rules apply here: pins the moru release the generated copies follow (`.moru/scripts/moru_conf.py`) |
| `justfile` | Verb interface; common recipes imported from `.moru/scripts/moru.just` (`just verify` is the gate for "done"); `verify-local` enforces no crate from outside the workspace but moru-types (`scripts/verify-local.sh`) |
| `scripts/` | Repository lists `allowed-deps.txt`, `size-exceptions.txt`; `verify-local.sh`, the body of `just verify-local`; `elementary-tables.py`, the generator of `math::elementary`'s tables (`just tables`) |
| `CHANGELOG.md` / `SECURITY.md` | Release notes (Keep a Changelog) / vulnerability reporting |
| `deny.toml` / `rustfmt.toml` | cargo-deny and rustfmt config (generated) |
| `llms.txt` | Compact map of the repository for automated readers |
| `docs/README.md` | Project knowledge index |
| `docs/rules.md` | This repository's own rules (tighten / extend the common rules) |
| `.moru/` | Generated copy of the pinned moru release: **moru common rules** (`rules/`), shared scripts, hooks and recipes (`scripts/`), templates of the files generated outside it (`templates/`), `README.md`, `MANIFEST`; changed in the `moru` repository, updated by `just sync-moru` |
| `.claude/settings.json` | Claude Code project settings: moru's hooks (generated) |
| `.local/` | Machine-local, gitignored scratch: notes, generated reference runs |

<!-- >>> moru:claude-rules — generated from the moru repository; do not edit here. -->
## Rules

The moru common rules imported below apply in full (which are imported
where: `.moru/rules/README.md#source-of-truth`). Generated files are never
edited by hand; `just verify` fails if they drift. Repository-specific
rules come last. `.moru/rules/releasing.md` is not imported: read it before
a release, a push, a distribution, or abandoning a release.

@.moru/rules/README.md
@.moru/rules/principles.md
@.moru/rules/style.md
@.moru/rules/language.md
@.moru/rules/documentation.md
@.moru/rules/code.md
@.moru/rules/dependencies.md
@.moru/rules/testing.md
@.moru/rules/rust.md
@.moru/rules/python.md
@.moru/rules/security.md
@.moru/rules/versioning.md
@docs/rules.md
<!-- <<< moru:claude-rules -->

<!-- >>> moru:claude-assistant — generated from the moru repository; do not edit here. -->
## Claude Code

The imported files and `.moru/rules/releasing.md` are the source of every rule.

- Work that needs no approval (`.moru/rules/README.md#maintainer-decisions`),
  such as squash-merging a reviewed feature branch into `develop` and
  deleting it, goes ahead without asking, unless the repository's own
  rules make it a maintainer decision.
- Commit messages carry no session links (`check-private.sh` rejects
  them); a `Co-Authored-By: … <noreply@anthropic.com>` trailer is allowed.
<!-- <<< moru:claude-assistant -->
