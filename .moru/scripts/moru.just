# moru common recipes for a Rust repository (kind lists rust in moru.conf).
# Imported by the repository justfile with `import '.moru/scripts/moru.just'`;
# repository-specific recipes live there. The recipes every kind shares are
# in moru-common.just. A recipe longer than a few lines calls a script of
# .moru/scripts/, where formats.sh formats and lints it.
# Heavy cargo commands run through .moru/scripts/guard.sh, whose header gives
# its limits and where each is set.
# The path arguments of fmt, dev-link and fuzz-repro are read from the
# directory just was run in.

import 'moru-common.just'

# Also build the tools that have no official binary (disk-guarded, slow)
setup-source:
    .moru/scripts/setup.sh --source

# Every file with .moru/scripts/formats.sh: Rust with rustfmt and rustfmt.toml
# (the fuzz targets in fuzz/, cargo-fuzz's own workspace, included).
# Format every file, or the one FILE given
fmt file="":
    .moru/scripts/fmt.sh write {{ if file == "" { "" } else { quote(join(invocation_directory(), file)) } }}

# Check formatting without writing (part of verify)
fmt-check:
    .moru/scripts/fmt.sh check

# Lint every file, Rust with clippy (.moru/scripts/lint.sh)
lint:
    .moru/scripts/lint.sh

# Tests and doctests (.moru/scripts/test.sh); every word after it is a test filter or argument, so it comes last in `just <recipe> test`
[positional-arguments]
test *args:
    .moru/scripts/test.sh "$@"

# Docs build with warnings as errors (public API docs are part of the contract)
doc:
    RUSTDOCFLAGS="-D warnings" .moru/scripts/guard.sh cargo doc --workspace --all-features --no-deps --locked

# External dependencies against scripts/allowed-deps.txt, and no local path but a moru checkout (.moru/scripts/check-deps.py, check-lock.py)
deps:
    .moru/scripts/check-deps.py
    .moru/scripts/check-lock.py

# Build against another member's working tree, for a change that spans both (.moru/scripts/dev-link.py); `just verify` fails until `just dev-unlink`
dev-link path:
    .moru/scripts/dev-link.py {{ quote(join(invocation_directory(), path)) }}

# Remove the dev-link override; its crates come from the registry again
dev-unlink:
    .moru/scripts/dev-link.py --unlink

# Aggregate gate, cheapest first (formatting is checked, not applied: run `just fmt`; secret files are first closed to the group and others); then this repository's own `verify-local` recipe, if its justfile has one
verify: secret-modes fmt-check size structure refs recipes version private moru-check deps lint test doc
    @just verify-local-if-any

# The checks of a release: verify, then every release gate, each run even after one failed, with one result line each (.moru/scripts/verify-release.sh; needs the network, hours with many mutants)
verify-release:
    .moru/scripts/verify-release.sh
    .moru/scripts/release.sh checked

# Coverage (cargo-llvm-cov, an optional tool; through nextest when installed)
coverage:
    .moru/scripts/coverage.sh

# Tests on the named Linux target (aarch64, x86_64), debug and release, all features: natively on that machine, under qemu on the other; for a crate that promises the same results on both (optional tools: .moru/rules/rust.md#toolchain; args go to each run)
[positional-arguments]
test-target arch *args:
    .moru/scripts/test-target.sh "$@"

# Benchmarks
[positional-arguments]
bench *args:
    .moru/scripts/guard.sh cargo bench --workspace --locked "$@"

# Mutation testing; args scope it, from the root; a run without arguments of many mutants goes in parts, so other guarded runs get a turn between them: leave the tree alone until it ends (.moru/scripts/mutants-parts.sh)
[positional-arguments]
mutants *args:
    .moru/scripts/mutants-parts.sh "$@"

# Fuzz one target for a bounded time (cargo-fuzz on stable, no sanitizer; targets in fuzz/)
[positional-arguments]
fuzz target seconds="60":
    .moru/scripts/fuzz.sh run "$@"

# Fuzz every target of fuzz/ for a bounded time each, with one result line each
[positional-arguments]
fuzz-all seconds="60":
    .moru/scripts/fuzz.sh all "$@"

# Re-run one fuzz input once, e.g. fuzz/artifacts/<target>/crash-<hash>
fuzz-repro target artifact:
    .moru/scripts/fuzz.sh repro {{ quote(target) }} {{ quote(join(invocation_directory(), artifact)) }} {{ quote(artifact) }}

# cargo deny and the local-path check both run, and either one's finding
# fails the gate, so cargo deny's findings show while a path dependency is
# still refused.
# Advisories, licenses, bans, sources (release gate; fetches the advisory database)
audit:
    .moru/scripts/gate-tool.sh cargo-deny
    s=0; cargo deny --locked check || s=1; .moru/scripts/check-lock.py --release || s=1; exit "$s"

# The workspace builds on its MSRV, `rust-version` in Cargo.toml (release gate; installs that toolchain)
msrv:
    .moru/scripts/msrv.sh

# Tests with each direct dependency at the lowest version its requirement allows; Cargo.lock is put back after: do not build or commit in this tree meanwhile; target/min-versions/ roughly doubles a build's disk use (release gate; fetches from the registry)
min-versions:
    .moru/scripts/min-versions.sh

# cargo-machete is an optional tool; `just lint` already fails on dead code and
# on a dependency cargo sees no use of.
# Unused dependencies
deadcode:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo machete --version >/dev/null 2>&1 || { echo "deadcode: needs cargo-machete, an optional tool just setup does not install: cargo install --locked cargo-machete" >&2; exit 2; }
    cargo machete

# Public-API compatibility vs. the last published version; a crate not on crates.io yet is named and left out (release gate in a public repository, and run again before every publish; asks the crates.io index)
semver:
    .moru/scripts/gate-tool.sh cargo-semver-checks
    .moru/scripts/semver.sh

# Package and verify a crate as crates.io would see it (no upload); only at the annotated release tag of the workspace version
[positional-arguments]
publish-dry crate:
    .moru/scripts/check-version.py --at-release
    .moru/scripts/check-lock.py --push
    .moru/scripts/guard.sh cargo publish --dry-run --locked -p "$1"

# Publish a crate to crates.io, only at the annotated release tag of the workspace version, once that tag is on origin (distribution: .moru/rules/releasing.md#distribution)
[positional-arguments]
publish crate:
    .moru/scripts/check-version.py --at-release
    .moru/scripts/check-lock.py --push
    .moru/scripts/check-pushed.sh
    .moru/scripts/guard.sh cargo publish --locked -p "$1"

# Remove build artifacts
clean:
    cargo clean
