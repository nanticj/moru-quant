#!/usr/bin/env bash
# Machine and repository setup for a moru repository (the single source of
# the setup steps; generated into every member from the moru repository).
#
#   .moru/scripts/setup.sh            toolchains, pinned prebuilt tools, moru git hooks
#   .moru/scripts/setup.sh --source   the same, and build the tools that ship no binary
#   .moru/scripts/setup.sh --hooks    only enable the moru git hooks
# In a repository of kind = plain or python (moru.conf: no Rust), the hooks,
# the limits file and the check of the prerequisites that kind needs; the
# Rust prerequisites, toolchains and tools are left out. The main Python
# project (kind = python, or `python = <dir>` after rust in kind) gets its
# environment from its uv.lock (`uv sync --locked`).
set -euo pipefail
unset CDPATH

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=moru-conf.sh
source "$here/moru-conf.sh"
# shellcheck source=git-user.sh
source "$here/git-user.sh"
# moru.conf is read by uv and a Python that satisfies moru_conf.py; when it
# cannot be read (one of them missing, or a malformed file), the hooks are
# still enabled and the error is reported after them, and the kind being
# unknown, every prerequisite is checked.
conf_kind=rust conf_rust=yes conf_python="" conf_error=""
if conf_error="$( (moru_conf "$(cd "$here/../.." && pwd)") 2>&1 >/dev/null)"; then
  conf_error=""
  moru_conf "$(cd "$here/../.." && pwd)"
else
  conf_error="${conf_error:-moru.conf cannot be read}"
fi
source_flag=()
hooks_only=0
case "$#:${1:-}" in
  0:) ;;
  1:--source) source_flag=(--source) ;;
  1:--hooks) hooks_only=1 ;;
  *)
    echo "usage: $0 [--source | --hooks]" >&2
    exit 2
    ;;
esac

# conf_failed: when moru.conf could not be read, report it and exit 1.
conf_failed() {
  [[ -n "$conf_error" ]] || return 0
  echo "$conf_error" >&2
  local python
  if python="$(python_missing)"; then
    echo "setup: moru.conf cannot be read: not found: $python; the hooks are enabled. Install it, then run setup again" >&2
  else
    echo "setup: moru.conf cannot be read (above); the hooks are enabled. Fix it, then run setup again" >&2
  fi
  exit 1
}

# enable_hooks: point git at the shared hooks (.moru/rules/security.md).
# Without them the setup stops at once, before the tools: nothing it does
# after would be checked on commit. A secret it cannot close fails the
# setup at the end, after the tools are installed.
enable_hooks() {
  local repo
  repo="$(git -C "$here" rev-parse --show-toplevel)" || exit 1
  git -C "$repo" config core.hooksPath "$(realpath --relative-to="$repo" "$here/hooks")" || exit 1
  echo "setup: moru git hooks enabled in $repo"
  # Before the first commit, not at it: a fresh clone has no identity of
  # its own and falls back to the global one (.moru/rules/security.md).
  # The address is not printed: it may be the one that must stay private.
  # `git var` gives the identity a commit records, environment included.
  local who ident
  for who in AUTHOR COMMITTER; do
    # No identity at all (git refuses one) is warned about the same way.
    # The user's own settings, not the recipe's (git-user.sh).
    ident="$(git_user git -C "$repo" var "GIT_${who}_IDENT" 2>/dev/null)" || ident=""
    [[ "$ident" == *"@users.noreply.github.com> "* ]] || {
      echo "setup: warning: this repository's commits would not use a GitHub noreply address; set one with 'git config user.email <id>+<user>@users.noreply.github.com' (.moru/rules/security.md)" >&2
      break
    }
  done
  # Without moru.conf the secrets are unknown; its error is reported.
  [[ -z "$conf_error" ]] || return 0
  "$BASH" "$here/secret-modes.sh" "$repo" || {
    echo "setup: not every secret is closed to the group and others (above); fix it and run 'just hooks' again" >&2
    return 1
  }
}
if ((hooks_only)); then
  command -v git >/dev/null || {
    echo "setup: git is not installed; the hooks cannot be enabled" >&2
    exit 1
  }
  enable_hooks
  conf_failed
  exit
fi

# Checked first, reported after the hooks and the limits file are in place:
# a missing prerequisite, or a limits file that cannot be written, must not
# leave the repository without its commit-time checks.
missing=()
prerequisites=(git curl tar sha256sum pgrep flock gcc g++ rustup cargo just uv shellcheck shfmt)
[[ -n "$conf_rust" ]] || prerequisites=(git flock pgrep just uv shellcheck shfmt)
for cmd in "${prerequisites[@]}"; do
  command -v "$cmd" >/dev/null || missing+=("$cmd")
done
if python="$(python_missing)"; then missing+=("$python"); fi

# Enable the moru git hooks for the repository this script lives in
# (before the tools: a failed install must not leave them off).
rc=0
if command -v git >/dev/null; then
  enable_hooks || rc=1
fi

# Machine resource limits for .moru/scripts/guard.sh: written once, never
# overwritten, every key commented out so the machine-derived defaults apply.
# Where guard.sh reads it (xdg_home).
conf="$(xdg_home XDG_CONFIG_HOME .config)/moru/resources.conf"
if [[ ! -e "$conf" ]]; then
  # In an `if` condition, where `set -e` does not apply: each step checks.
  if mkdir -p "$(dirname "$conf")" && {
    echo "# moru machine resource limits, read by .moru/scripts/guard.sh (keys and defaults there)."
    sed -nE 's/^#   ([a-z_]+ = .*)$/# \1/p' "$here/guard.sh"
  } >"$conf"; then
    echo "setup: wrote $conf (all keys commented out; edit to set this machine's limits)"
  else
    echo "setup: cannot write $conf; guard.sh uses the defaults until it is written (run setup again)" >&2
    rc=1
  fi
fi

if ((${#missing[@]})); then
  # Its cause first: the kind it would name is unknown.
  [[ -z "$conf_error" ]] || echo "$conf_error" >&2
  echo "setup: not found: ${missing[*]}; install the machine prerequisites (.moru/rules/dependencies.md#development-tools), then run setup again" >&2
  exit 1
fi
conf_failed
if [[ -n "$conf_python" ]]; then
  # A failure does not stop the Rust steps that follow: each is independent.
  uv sync --locked --project "$here/../../$conf_python" || {
    echo "setup: uv sync failed; the hooks are enabled" >&2
    rc=1
  }
fi
[[ -n "$conf_rust" ]] || exit "$rc"
rustup component add clippy rustfmt llvm-tools-preview || rc=1
"$here/install-tools.sh" "${source_flag[@]}" || rc=1
((rc == 0)) || echo "setup: incomplete — see the errors above; the hooks are enabled" >&2
exit "$rc"
