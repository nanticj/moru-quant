#!/usr/bin/env bash
# Test the workspace with each direct dependency at the lowest version its
# requirement allows (.moru/rules/rust.md#dependencies), the way a user's
# lockfile can resolve it; stable cargo, no `-Z minimal-versions`.
#
#   .moru/scripts/min-versions.sh          resolve and test (just min-versions)
#   .moru/scripts/min-versions.sh --plan   print `<crate> <minimum> <requirement>`
#                                          per direct dependency; nothing else
#
# Direct dependencies are the registry crates the workspace's own crates
# list as normal or build dependencies; dev-dependencies are not shipped
# and keep their locked version, and so do the crates below the direct
# ones. Requirements that reach one locked version of a crate (several
# members, or a requirement spanning series, `>=0.4, <2`) take their highest
# minimum; two series locked (syn 1 and 2) are lowered apart. --plan, which
# reads no lockfile, groups by series. A dev-dependency that requires a
# higher version of a shipped dependency holds it there, and the run fails:
# the requirements disagree. Without direct dependencies there is nothing
# to lower, and the run stops there.
# The minimum of a requirement is its highest lower bound padded to x.y.z
# (`1.54` and `^1.54`: 1.54.0; `>=0.23.20, <0.24`: 0.23.20); one without a
# lower bound (`*`, `<2`, `>1`) is refused, since no version is its minimum.
#
# The run lowers the versions in the repository's own Cargo.lock, so every
# path dependency resolves as in any build, and puts the file back when it
# ends (a saved copy in the git directory; an interrupted run that could
# not put it back leaves that copy, and the next run refuses until it is
# dealt with); a change another tool makes to Cargo.lock during the run is
# lost with it. Until the run ends, do not build, test or commit in that
# working tree: it holds the lowered versions. One run at a time per
# repository (a lock in the git directory); the whole run is guarded, so it
# waits for its turn in guard's queue before Cargo.lock changes, and a
# second run in the same repository waits there too (with queue = no in
# resources.conf, the lock refuses it instead).
# A private repository with no API outside it turns the gate off with
# `skip = min-versions` in moru.conf. Ctrl-C (the process group) stops it
# at once and puts Cargo.lock back. A signal sent to the launched process
# (guard) alone does not stop the run: SIGTERM ends guard while the run
# goes on to its end, and SIGINT is not acted on until the run ends; stop
# it with Ctrl-C or by signalling its process group.
# Builds go to target/min-versions/target.
# `cargo update --precise` fetches from the registry. The crates are
# lowered in rounds until none moves, since one may hold another up until
# it is lowered itself (serde_json before serde). A minimum still not
# resolved then (it does not exist, or another crate requires a higher
# version) fails: raise the requirement to the lowest version that
# resolves and passes. Then the libraries, binaries, tests, examples and
# doctests are tested (without a library target, no library step; without
# one cargo doctests, no doctest step: cargo refuses them), and the
# benchmarks checked (`cargo check --benches`: built, not run; one with
# `bench = false` is left out), in one guarded run:
# its target directory roughly doubles a build's disk use, and guard
# checks the free-disk floor at its start and watches it while the run
# goes on.
# A signal in the few milliseconds between saving Cargo.lock and setting
# the trap leaves the saved copy, as a failed restore does; the next run
# names it; no test can hit that window.
set -euo pipefail
export LC_ALL=C
unset CDPATH

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -P)"

# vkey <version>: a key under which `sort -V` puts a pre-release below its
# release (`1.0.0-rc.1` → `1.0.0~rc.1`).
vkey() { printf '%s\n' "${1/-/"~"}"; }

# minimum <requirement>: the lowest version the requirement allows, its
# highest lower bound padded to x.y.z; fails when it has no lower bound.
minimum() {
  local c v bounds="" parts
  IFS=',' read -ra parts <<<"$1"
  for c in "${parts[@]}"; do
    c="${c// /}"
    case "$c" in
      '>='* | '^'* | '~'* | '='*) v="${c#>=}" v="${v#[\^~=]}" ;;
      '<'* | '>'* | '*') continue ;;
      *) v="$c" ;;
    esac
    v="${v%%+*}"
    v="${v%.\*}"
    v="${v%.\*}"
    [[ "$v" =~ ^[0-9]+(\.[0-9]+(\.[0-9]+(-[0-9A-Za-z.-]+)?)?)?$ ]] || return 1
    [[ "$v" =~ ^[0-9]+\.[0-9]+ ]] || v="$v.0"
    [[ "$v" =~ ^[0-9]+\.[0-9]+\.[0-9]+ ]] || v="$v.0"
    bounds+="$(vkey "$v") $v"$'\n'
  done
  [[ -n "$bounds" ]] || return 1
  printf '%s' "$bounds" | sort -k1,1V | tail -n1 | cut -d' ' -f2
}

# compat <version>: its semver-compatible series (Cargo's rule: 1.2.3 → 1,
# 0.2.3 → 0.2, 0.0.3 → 0.0.3); one crate locked in two series is two
# dependencies.
compat() {
  local x y z
  IFS=. read -r x y z <<<"${1%%[-+]*}"
  if ((x > 0)); then echo "$x"; elif ((y > 0)); then echo "0.$y"; else echo "0.0.$z"; fi
}

# plan: `<crate> <minimum> <requirement>`, one line per crate and series,
# with the highest minimum among the members.
plan() {
  local meta deps name req min status=0 found=""
  meta="$(cargo metadata --manifest-path "$root/Cargo.toml" --format-version 1 --no-deps --offline)" || {
    echo "min-versions: cargo metadata failed" >&2
    return 1
  }
  deps="$("$root/.moru/scripts/cargo-metadata.py" direct-deps <<<"$meta")" || {
    echo "min-versions: cannot read the direct dependencies from cargo metadata (above)" >&2
    return 1
  }
  while IFS=$'\t' read -r name req; do
    [[ -n "$name" ]] || continue
    if ! min="$(minimum "$req")"; then
      echo "min-versions: '$name' requires '$req', which has no lowest version; give it a lower bound (e.g. '1.2')" >&2
      status=1
      continue
    fi
    found+="$name@$(compat "$min") $(vkey "$min") $min $req"$'\n'
  done <<<"$deps"
  printf '%s' "$found" | sort -k1,1 -k2,2V | awk '{ last[$1] = $0 } END { for (n in last) print last[n] }' \
    | sort | sed -E 's/^([^@ ]*)@[^ ]* [^ ]* /\1 /'
  return "$status"
}

# locked <crate> <minimum>: the crate's entry in Cargo.lock that
# `cargo update -p` must name, as `<source>#<crate>@<version>` (a path crate
# of the same name and version is another package): the one in the
# minimum's series, else the only one locked (a requirement that spans
# series, `>=0.4, <2`).
locked() {
  local e all=()
  mapfile -t all < <(awk -v n="$1" '
    /^\[\[package\]\]/ { name = ""; ver = "" }
    /^name = / { name = $3; gsub(/"/, "", name) }
    /^version = / { ver = $3; gsub(/"/, "", ver) }
    /^source = "(registry|sparse)\+/ && name == n { src = $3; gsub(/"/, "", src); print src "#" name "@" ver }
  ' "$lock")
  for e in "${all[@]}"; do
    if [[ "$(compat "${e##*@}")" == "$(compat "$2")" ]]; then
      echo "$e"
      return
    fi
  done
  ((${#all[@]} != 1)) || echo "${all[0]}"
}

if [[ "${1:-}" == --plan && $# == 1 ]]; then
  plan
  exit
fi
(($# == 0)) || {
  echo "usage: $0 [--plan]" >&2
  exit 2
}

# shellcheck source=moru-conf.sh
source "$(dirname "${BASH_SOURCE[0]}")/moru-conf.sh"
moru_conf "$root"
skipped min-versions min-versions && exit 0
lines="$(plan)"
if [[ -z "$lines" ]]; then
  echo "min-versions: no direct registry dependencies; nothing to lower" >&2
  exit 0
fi
# The whole run is guarded: it waits for its turn in guard's queue before
# Cargo.lock changes, and the free-disk floor is checked once.
# guard sizes its target and temporary directories, and the disk floor, by
# CARGO_TARGET_DIR or the working directory: both set first.
cd "$root"
export CARGO_TARGET_DIR="$root/target/min-versions/target"
[[ -n "${MORU_GUARDED:-}" ]] || exec "$root/.moru/scripts/guard.sh" "$root/.moru/scripts/min-versions.sh"
lock="$root/Cargo.lock"
[[ -f "$lock" ]] || {
  echo "min-versions: no Cargo.lock; run 'cargo generate-lockfile' first" >&2
  exit 2
}
# The saved copy lives in the git directory, where `cargo clean` does not
# reach it.
git_dir="$(git -C "$root" rev-parse --absolute-git-dir)" || {
  echo "min-versions: $root is not a git repository; the saved Cargo.lock goes in its git directory" >&2
  exit 2
}
saved="$git_dir/moru-min-versions.Cargo.lock"
# One run at a time per repository: a lock held for the whole run, taken
# before the saved copy is looked at, so a second run neither mistakes the
# first one's copy for a leftover nor saves the lowered Cargo.lock as its
# own. The commands the run starts do not inherit it.
command -v flock >/dev/null || {
  echo "min-versions: flock (util-linux) is needed to run one at a time" >&2
  exit 2
}
exec 8>>"$git_dir/moru-min-versions.lock" || {
  echo "min-versions: cannot open $git_dir/moru-min-versions.lock" >&2
  exit 2
}
flock -n 8 || {
  rc=$?
  # flock -n exits 1 only when another process holds the lock.
  if ((rc == 1)); then
    # The pid the holder wrote, if that process is still there: a run
    # killed earlier leaves its pid, and the holder writes its own just
    # after taking the lock.
    holder="$(cat "$git_dir/moru-min-versions.lock" 2>/dev/null)"
    [[ "$holder" =~ ^[0-9]+$ ]] && kill -0 "$holder" 2>/dev/null || holder=""
    echo "min-versions: another min-versions run is active in this repository (pid ${holder:-?}); wait for it to end" >&2
  else
    echo "min-versions: cannot lock $git_dir/moru-min-versions.lock (flock exit $rc)" >&2
  fi
  exit 2
}
echo "$$" >"$git_dir/moru-min-versions.lock"
[[ ! -e "$saved" ]] || {
  echo "min-versions: $saved is left from an interrupted run, and Cargo.lock may still hold lowered versions; put it back (cp \"$saved\" \"$lock\") or keep Cargo.lock as it is, then delete the saved copy and retry" >&2
  exit 2
}
# Saved before anything changes; a failure here (a full disk) stops the
# run with Cargo.lock untouched.
if ! cp "$lock" "$saved.tmp" || ! mv "$saved.tmp" "$saved"; then
  rm -f "$saved.tmp"
  echo "min-versions: cannot save Cargo.lock to $saved; nothing was changed" >&2
  exit 2
fi
# A second signal does not stop it half-way.
restore() { trap '' HUP INT TERM && cp "$saved" "$lock" && rm -f "$saved"; }
trap restore EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
# One target per locked entry: requirements that reach the same entry
# (two members, or a requirement spanning series) take their highest
# minimum.
declare -A target=() treq=() why=()
missing=""
while read -r name min req; do
  [[ -n "$name" ]] || continue
  from="$(locked "$name" "$min")"
  if [[ -z "$from" ]]; then
    missing+="min-versions: '$name' has no single version in Cargo.lock to lower to $min ('$req'); update the lockfile first"$'\n'
  elif [[ -z "${target["$from"]:-}" ||
    "$(printf '%s\n' "$(vkey "${target["$from"]}")" "$(vkey "$min")" | sort -V | tail -n1)" == "$(vkey "$min")" ]]; then
    target["$from"]="$min" treq["$from"]="$req"
  fi
done <<<"$lines"
if [[ -n "$missing" ]]; then
  printf '%s' "$missing" >&2
  exit 1
fi
pending=()
((${#target[@]} == 0)) || mapfile -t pending < <(printf '%s\n' "${!target[@]}" | sort)
progress=1
while ((${#pending[@]} && progress)); do
  progress=0 left=()
  for from in "${pending[@]}"; do
    # The entry as locked now: an earlier update may have moved it.
    name="${from##*#}" name="${name%@*}"
    spec="$(locked "$name" "${from##*@}")" out=""
    if [[ -n "$spec" ]] && out="$(cargo update --manifest-path "$root/Cargo.toml" -p "$spec" --precise "${target["$from"]}" 2>&1 8>&-)"; then
      progress=1
      continue
    fi
    why["$from"]="${out:-}"$'\n'"min-versions: '$name' cannot resolve to ${target["$from"]}, the minimum of '${treq["$from"]}' (that version does not exist, or another crate, or a dev-dependency, requires a higher one); raise the requirement to the lowest version that resolves"
    left+=("$from")
  done
  pending=("${left[@]}")
done
if ((${#pending[@]})); then
  for from in "${pending[@]}"; do printf '%s\n' "${why["$from"]}" >&2; done
  # The list again, below cargo's long error chains.
  echo "min-versions: not resolved at their minimum (raise these requirements):" >&2
  for from in "${pending[@]}"; do
    name="${from##*#}" name="${name%@*}"
    echo "  $name ${target["$from"]} ('${treq["$from"]}')" >&2
  done
  exit 1
fi
status=0
# cargo keeps a lowered entry only while it fits every requirement: a
# later update may have raised it again.
for from in "${!target[@]}"; do
  name="${from##*#}" name="${name%@*}"
  spec="$(locked "$name" "${target["$from"]}")"
  # Build metadata (`1.1.2+spec-1.1.0`) is no part of the version compared.
  ended="${spec##*@}" ended="${ended%%+*}"
  [[ "$ended" == "${target["$from"]}" ]] || {
    echo "min-versions: '$name' ended at ${spec##*@}, not its minimum ${target["$from"]} ('${treq["$from"]}'): lowering another crate raised it; raise its requirement to the lowest version that resolves with the others" >&2
    status=1
  }
done
((status == 0)) || exit 1
# A requirement spanning series (`>=0.22, <0.24`) whose lowest series
# another crate's requirement holds still resolves to a higher one.
resolved="$(cargo metadata --manifest-path "$root/Cargo.toml" --format-version 1 --all-features --locked 8>&-)" || {
  echo "min-versions: cargo metadata failed on the lowered Cargo.lock (above)" >&2
  exit 1
}
versions="$("$root/.moru/scripts/cargo-metadata.py" direct-versions <<<"$resolved")"
while IFS=$'\t' read -r name version; do
  [[ -n "$name" ]] || continue
  for from in "${!target[@]}"; do
    [[ "${from##*#}" == "$name@"* && "${target["$from"]}" == "${version%%+*}" ]] && continue 2
  done
  echo "min-versions: a workspace crate still builds '$name' $version, which is no requirement's minimum: one that spans series (such as '>=0.22, <0.24') is locked above its lowest; narrow it to one series, or make the crates' requirements of '$name' agree" >&2
  status=1
done <<<"$versions"
((status == 0)) || exit 1
echo "min-versions: at their minimum: $(for from in "${!target[@]}"; do
  name="${from##*#}"
  echo "${name%@*} ${target["$from"]}"
done | sort | paste -sd, - | sed 's/,/, /g')" >&2
# cargo refuses --lib without a library target, and --doc without one it
# doctests (has-lib.sh).
lib="$("$root/.moru/scripts/has-lib.sh" lib 8>&-)"
doc="$("$root/.moru/scripts/has-lib.sh" doc 8>&-)"
# shellcheck disable=SC2016 # expanded by the guarded shell
.moru/scripts/guard.sh bash -c 'set -e
  cargo test --workspace --all-features ${1:+"$1"} --bins --tests --examples
  [[ -z "$2" ]] || cargo test --workspace --all-features --doc
  cargo check --workspace --all-features --benches' min-versions "${lib:+--lib}" "$doc" 8>&-
