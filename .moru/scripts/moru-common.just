# moru recipes shared by every kind of repository (moru.conf `kind`),
# imported by moru.just (Rust) and moru-plain.just (plain and python).
# The network waits of the tools the recipes run use those tools' own
# timeouts: the recipes that fetch (setup, the release gates, `just verify`
# and a push's hook while the caches are cold) run under the session's own
# bound on each command (.moru/rules/dependencies.md#machine-resources).

# git reads only the user-level settings of the supported setup in every
# recipe (.moru/scripts/git-shield.sh); the user's own configuration is kept
# for git_net (.moru/scripts/git-user.sh), and by the outermost run only, so a
# recipe that runs `just` passes it on.
export MORU_USER_GIT_CONFIG_GLOBAL := env("MORU_USER_GIT_CONFIG_GLOBAL", env("GIT_CONFIG_GLOBAL", ""))
export MORU_USER_GIT_CONFIG_NOSYSTEM := env("MORU_USER_GIT_CONFIG_NOSYSTEM", env("GIT_CONFIG_NOSYSTEM", ""))
export GIT_CONFIG_NOSYSTEM := "1"
export GIT_CONFIG_GLOBAL := `.moru/scripts/git-shield.sh`

# The prerequisites checked, the moru git hooks and the limits file; with Rust, toolchains and pinned hash-checked tools; with Python, the project's environment (.moru/scripts/setup.sh)
setup:
    .moru/scripts/setup.sh

# Only enable the moru git hooks (after a fresh clone)
hooks:
    .moru/scripts/setup.sh --hooks

# Shared repository shape: document set, README / CLAUDE.md / llms.txt order
structure:
    .moru/scripts/check-structure.py

# Every path and anchor the repository's documents and script comments name exists (.moru/scripts/check-refs.py; exceptions: scripts/ref-exceptions.txt)
refs:
    .moru/scripts/check-refs.py

# Recipes stay short: a shebang or [script] recipe of this justfile, a file it imports or a module holds at most 5 lines; a longer body is a script, which formats.sh lints (.moru/scripts/moru_recipes.py)
recipes:
    .moru/scripts/moru_recipes.py

# Version flow: workspace version, newest CHANGELOG.md section, latest release tag
version:
    .moru/scripts/check-version.py

# Release: main fast-forwarded to develop and tagged, after `just verify-release` passed in a fresh clone of it; prints the push, which it never makes (.moru/scripts/release.sh)
release:
    .moru/scripts/release.sh release

# Release the one commit of the hotfix/<slug> branch checked out, and leave its merge into develop uncommitted (.moru/scripts/release.sh)
hotfix:
    .moru/scripts/release.sh hotfix

# Undo a release not pushed: its tag deleted, main back to the release before (.moru/scripts/release.sh)
[positional-arguments]
abandon version:
    .moru/scripts/release.sh abandon "$1"

# No personal, sensitive or secret data in tracked files; the local commits no remote holds pass the checks pre-push makes (made before the hooks were enabled, they would reach review unchecked)
private:
    .moru/scripts/check-private.sh
    .moru/scripts/check-private.sh --unpushed
    .moru/scripts/check-commit-msg.sh --unpushed

# Secret files closed to the group and others (skip = private repositories)
secret-modes:
    .moru/scripts/secret-modes.sh

# moru common-rules copies are unmodified (.moru/MANIFEST)
moru-check:
    .moru/scripts/check-moru.py

# Sync .moru/ and the regions, root files and hooks it generates from the release moru.conf pins, fetched from GitHub
sync-moru:
    .moru/scripts/sync-moru.sh

# Source files within the size limit (scripts/size-exceptions.txt)
size:
    .moru/scripts/check-size.py

# Checks against the real services this repository talks to: its own `live-local` recipe, never part of `verify` or a release gate; may use the network (.moru/rules/testing.md#live-checks)
live:
    #!/usr/bin/env bash
    set -euo pipefail
    just --show live-local >/dev/null 2>&1 || { echo "live: this repository has no live-local recipe; nothing was checked" >&2; exit 1; }
    just live-local

# This repository's own `verify-local` recipe, if its justfile has one; run
# by `just verify` last
[private]
verify-local-if-any:
    #!/usr/bin/env bash
    set -euo pipefail
    # --show also finds a [private] recipe, which --summary does not list.
    if just --show verify-local >/dev/null 2>&1; then just verify-local; fi
