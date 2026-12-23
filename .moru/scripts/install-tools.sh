#!/usr/bin/env bash
# Install the pinned developer tools listed in .moru/scripts/tools.txt.
#
#   .moru/scripts/install-tools.sh            prebuilt binaries for this machine
#   .moru/scripts/install-tools.sh --source   also build the `src` tools
#
# Binaries come from the official release URL in tools.txt and are installed
# only if their SHA-256 matches the pin. Source builds run one at a time
# through .moru/scripts/guard.sh (memory cap, jobs, free-disk floor), each in a
# target directory of its own on disk (never tmpfs), deleted afterwards;
# concurrent runs never share or delete each other's. A tool already
# installed at the pinned version is kept as it is. A tool that fails
# does not stop the others; the failures are listed at the end.
set -euo pipefail
unset CDPATH

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
tools="$here/tools.txt"
# Where `cargo install` puts them: CARGO_INSTALL_ROOT, else CARGO_HOME,
# made absolute (the version check runs from /).
bin_dir="$(realpath -ms -- "${CARGO_INSTALL_ROOT:-${CARGO_HOME:-$HOME/.cargo}}/bin")"
# Where cargo looks first for `cargo <tool>` (path_warning).
home_bin="$(realpath -ms -- "${CARGO_HOME:-$HOME/.cargo}/bin")"
# shellcheck source=moru-conf.sh
source "$here/moru-conf.sh"
work="$(xdg_home XDG_CACHE_HOME .cache)/moru-tools"

case "$#:${1:-}" in
  0:) with_source=0 ;;
  1:--source) with_source=1 ;;
  *)
    echo "usage: $0 [--source]" >&2
    exit 2
    ;;
esac

case "$(uname -m)" in
  aarch64 | arm64) arch=aarch64 ;;
  x86_64 | amd64) arch=x86_64 ;;
  *)
    echo "install-tools: unsupported architecture $(uname -m)" >&2
    exit 1
    ;;
esac
[[ "$(uname -s)" == Linux ]] || {
  echo "install-tools: Linux only (pins are linux-musl builds)" >&2
  exit 1
}

mkdir -p "$bin_dir" "$work"
# This run's downloads and builds, and a binary not yet renamed into place,
# removed however the script ends (bash runs the EXIT trap on a fatal signal
# too).
run_dir="$(mktemp -d "$work/run.XXXXXX")"
staged=""
trap 'rm -rf "$run_dir"; [[ -z "$staged" ]] || rm -f "$staged"' EXIT

# installed_version_ok <name> <version>: the copy in bin_dir, where this
# script installs, reports the version, run as cargo runs a subcommand
# (`cargo-<tool> <tool> --version`). Not the first on PATH: an older copy
# there would be reinstalled into bin_dir on every run (path_warning).
installed_version_ok() {
  local out
  # From /, so a toolchain pinned by the current directory does not apply.
  out="$(cd / && "$bin_dir/$1" "${1#cargo-}" --version 2>/dev/null)" || true
  [[ "${out##* }" == "$2" ]]
}

# path_warning <name>: warns when `cargo <tool>` would not run bin_dir's
# copy. Cargo looks for cargo-<tool> in $CARGO_HOME/bin first, unless PATH
# names that directory as written (compared by path components, not by
# where a symlink leads), then in each PATH entry in order (cargo issue
# 11020; seen with cargo 1.100.1). It never looks in CARGO_INSTALL_ROOT.
path_warning() {
  local entry dir found="" literal=""
  # read -a, not an unquoted $PATH: no glob expansion of an entry; an empty
  # entry is the current directory, as PATH lookup reads it.
  local -a entries dirs=()
  IFS=: read -ra entries <<<"$PATH:"
  for entry in "${entries[@]}"; do
    # realpath -s only drops repeated slashes, `.` and a final slash here;
    # it also folds `..`, which cargo does not (left: no one writes PATH so).
    [[ "$entry" == /* && "$(realpath -ms -- "$entry")" == "$home_bin" ]] && literal=1
    dirs+=("${entry:-.}")
  done
  [[ -n "$literal" ]] || dirs=("$home_bin" "${dirs[@]}")
  for dir in "${dirs[@]}"; do
    [[ -f "$dir/$1" && -x "$dir/$1" ]] && found="$dir/$1" && break
  done
  if [[ -z "$found" ]]; then
    echo "install-tools: warning: \`cargo ${1#cargo-}\` finds no $1: cargo looks in $home_bin and on PATH, and $bin_dir is neither; add $bin_dir to PATH" >&2
  elif [[ ! "$found" -ef "$bin_dir/$1" ]]; then
    echo "install-tools: warning: \`cargo ${1#cargo-}\` runs $found, not $bin_dir/$1, the copy installed here; remove it, or name $bin_dir on PATH before it (cargo looks in $home_bin first unless PATH names it as written)" >&2
  fi
}

# Called in an `||` list, where `set -e` does not apply: every step checks.
install_bin() { # name version url sha256 provenance
  local name="$1" version="$2" url="$3" sha="$4" prov="$5" dir file found
  if installed_version_ok "$name" "$version"; then
    echo "install-tools: $name $version already installed"
    path_warning "$name"
    return
  fi
  dir="$(mktemp -d "$run_dir/XXXXXX")" || return 1
  file="$dir/$(basename "$url")"
  curl --proto '=https' --tlsv1.2 -fsSL --retry 2 --max-time 300 -o "$file" "$url" \
    || {
      echo "install-tools: download of $name $version failed" >&2
      return 1
    }
  if [[ "$(sha256sum "$file" | awk '{print $1}')" != "$sha" ]]; then
    echo "install-tools: SHA-256 mismatch for $name $version — refusing to install" >&2
    return 1
  fi
  tar -xzf "$file" -C "$dir" || {
    echo "install-tools: cannot unpack $name $version" >&2
    return 1
  }
  found="$(find "$dir" -type f -name "$name" -perm -u+x | head -n1)"
  [[ -n "$found" ]] || {
    echo "install-tools: $name not found in archive" >&2
    return 1
  }
  # Renamed into place: an interrupted install never leaves a partial binary.
  staged="$bin_dir/.$name.tmp.$$"
  if ! { install -m 0755 "$found" "$staged" && mv -f "$staged" "$bin_dir/$name"; }; then
    rm -f "$staged"
    staged=""
    echo "install-tools: cannot install $name into $bin_dir" >&2
    return 1
  fi
  staged=""
  echo "install-tools: $name $version installed ($prov)"
  path_warning "$name"
}

install_src() { # name version
  local name="$1" version="$2" target rc=0
  if installed_version_ok "$name" "$version"; then
    echo "install-tools: $name $version already installed"
    path_warning "$name"
    return
  fi
  target="$(mktemp -d "$run_dir/build-$name.XXXXXX")" || return 1
  echo "install-tools: building $name $version from source"
  CARGO_TARGET_DIR="$target" TMPDIR="$run_dir" \
    "$here/guard.sh" cargo install --locked --version "$version" "$name" || rc=$?
  rm -rf "$target"
  ((rc != 0)) || path_warning "$name"
  return "$rc"
}

failed=()
# tools.txt on fd 3: the commands in the loop keep the caller's stdin.
while read -r name version tarch url sha prov <&3 || [[ -n "${name:-}" ]]; do
  [[ -z "$name" || "$name" == "#"* ]] && continue
  if [[ "$tarch" == src ]]; then
    if ((with_source)); then
      install_src "$name" "$version" || failed+=("$name")
    elif ! installed_version_ok "$name" "$version"; then
      echo "install-tools: $name $version needs a source build (just setup-source)"
    fi
  elif [[ "$tarch" == "$arch" ]]; then
    install_bin "$name" "$version" "$url" "$sha" "$prov" || failed+=("$name")
  fi
done 3<"$tools"
if ((${#failed[@]})); then
  echo "install-tools: not installed: ${failed[*]}" >&2
  exit 1
fi
