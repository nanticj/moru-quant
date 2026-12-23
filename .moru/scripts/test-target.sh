#!/usr/bin/env bash
# Tests on the named Linux target (just test-target), debug and release,
# all features: natively on that machine, under qemu on the other; for a
# crate that promises the same results on both (optional tools:
# .moru/rules/rust.md#toolchain). The arguments go to each run.
#
#   .moru/scripts/test-target.sh <aarch64|x86_64> [<cargo test arguments>...]
set -euo pipefail
here="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=test-flags.sh
source "$here/test-flags.sh"
arch="${1:-}"
shift || true
case "$arch" in
  aarch64) pkg=aarch64-linux-gnu ;;
  x86_64) pkg=x86-64-linux-gnu ;;
  *)
    echo "test-target: '$arch' is not a supported target; name aarch64 or x86_64 (.moru/rules/code.md)" >&2
    exit 2
    ;;
esac
target="$arch-unknown-linux-gnu" triple="$arch-linux-gnu"
if [[ "$(uname -m)" != "$arch" ]]; then
  missing=()
  # Read whole before grep: grep -q stops at the first match, and the
  # writer's SIGPIPE would fail the pipe.
  installed="$(rustup target list --installed 2>/dev/null)" || installed=""
  grep -qx "$target" <<<"$installed" || missing+=("rustup target add $target")
  command -v "$triple-gcc" >/dev/null || missing+=("apt install gcc-$pkg")
  command -v "qemu-$arch" >/dev/null || missing+=("apt install qemu-user")
  if ((${#missing[@]})); then
    list="$(printf '%s; ' "${missing[@]}")"
    echo "test-target: needs optional tools just setup does not install: ${list%; }" >&2
    exit 2
  fi
  # The runner names the loader's directory itself, so a binfmt_misc
  # registration is not needed (Debian's cross libc puts it there).
  env_target="$(tr '[:lower:]-' '[:upper:]_' <<<"$target")"
  export "CARGO_TARGET_${env_target}_LINKER=$triple-gcc"
  export "CARGO_TARGET_${env_target}_RUNNER=qemu-$arch -L /usr/$triple"
  echo "test-target: $arch under qemu on $(uname -m); a run on $arch itself is stronger evidence"
fi
# Release too: optimisation changes the code generated and what is folded
# at compile time.
for profile in dev release; do
  "$here/guard.sh" cargo test "${cargo_test_flags[@]}" --target "$target" --profile "$profile" "$@"
done
