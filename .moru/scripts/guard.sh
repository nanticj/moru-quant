#!/usr/bin/env bash
# Run a heavy command (build, test, doc, mutation testing) within this
# machine's resources (.moru/rules/dependencies.md#machine-resources):
#
#   .moru/scripts/guard.sh <command> [args...]
#
# - Memory: every guarded run on the machine shares one cgroup slice
#   (`moru.slice`, through the systemd user manager) capped at
#   `memory_max`, so an out-of-memory kill ends the build, not the machine.
#   Without a systemd user manager with the memory controller the cap is
#   skipped, and said so. Tests of this script use their own slice
#   (`MORU_GUARD_SLICE`, a name without a dash: a dash nests the slice).
# - Parallelism: `CARGO_BUILD_JOBS` and the test-thread counts follow the
#   memory available at start (`memory_per_job` each, at most the CPUs
#   the process may use, whatever OMP_NUM_THREADS says); a value already
#   set in the environment is kept, but not `build.jobs` from
#   .cargo/config.toml, which the environment overrides.
#   A `test-threads` in the repository's .config/nextest.toml (in any
#   profile) is kept, and guard sets no nextest thread count.
# - Test processes: cargo runs every test, bench and doctest binary, and
#   the program of `cargo run`, through this script (`--test-runner`),
#   which limits that process's virtual memory to `test_memory_max`
#   (`ulimit -v`), so a runaway test (e.g. a mutant whose loop never
#   advances) fails its own allocation instead of exhausting the shared
#   cap; a command other than cargo gets no such limit of its own. The
#   merged doctests of edition 2024 still run one process each, under
#   that limit (RUSTDOC_DOCTEST_BIN_PATH). The limit is on address space,
#   not resident memory, so one above the shared cap still stops a runaway
#   allocation while the cap bounds what is resident. Not applied to
#   `cargo fuzz`: libFuzzer bounds memory itself (`-rss_limit_mb`), and a
#   sanitizer, when one is turned on by hand, reserves terabytes of
#   address space.
#   A runner already set in the environment is kept, and so is the
#   runner of a build for a target other than the host (`--target`,
#   `CARGO_BUILD_TARGET`; not `build.target` set in .cargo/config.toml or
#   by `--config`). A host runner set in .cargo/config.toml is replaced
#   (the environment ranks above it); set it in the environment instead.
# - Disk: refuses to start below `min_free_disk` free where the build
#   writes (`--target-dir`, else `CARGO_TARGET_DIR`, else
#   `CARGO_BUILD_TARGET_DIR`, else `target/`; not `build.target-dir` set in
#   .cargo/config.toml or by `--config`). While the command runs, guard
#   checks that disk every few seconds and stops the command (SIGTERM to
#   the whole scope, or without the memory cap to guard's child and every
#   process under it, then SIGKILL to what is left a few seconds later)
#   when free space falls below `min_free_disk_running`, so a build
#   cannot fill a disk the machine's other work needs; a build that
#   writes faster than one check interval can still pass the floor by
#   that much. A run started just above an equal running floor (e.g.
#   min_free_disk at or below 2G, or one guard_min_free_disk for both) can
#   write only the difference; set the running floor lower to leave room.
#   A guarded run inside another is watched by the outer one only when its
#   target directory is on the same file system as the outer run's
#   target directory; on another (or one the outer run does not name), its
#   disk is checked at its start only, against the outer run's start
#   floor, which the outer run passes on (the user's `min_free_disk` when
#   it passes none) whatever the running floor, 0 included, and a
#   repository minimum (`guard_min_free_disk`), which also refuses it, as
#   nothing holds it while the run goes on.
# - Temporary files: when TMPDIR is unset it becomes `tmp/` in that target
#   directory, so copies such as cargo-mutants' build trees stay off a
#   RAM-backed /tmp; deleting `target/` removes them. A TMPDIR the
#   caller sets is kept, and named in the summary: the disk floors hold it
#   only when it is on the target directory's file system. A target
#   directory guard creates gets cargo's CACHEDIR.TAG, as cargo would
#   write it, so backup tools skip it and `cargo clean` accepts it.
# - Priority: the command runs at niceness `nice` and with `oom_score_adj`,
#   so a build yields CPU to the machine's other work and is the first a
#   kernel out-of-memory kill picks (both may only be raised without
#   privilege).
# - Queue: the user's guarded runs take turns (`queue = yes`): guard holds
#   a lock (`flock`, in $XDG_CACHE_HOME/moru/, else ~/.cache/moru/) while its
#   command runs. A run that finds it held names the holder (its pid,
#   start, directory and command, written into the lock file), waits at
#   most `queue_wait` seconds and says how long it waited. Other runs see
#   that command line, as they would in /proc: a secret goes to a command
#   through the environment, never as an argument. The command
#   does not inherit the lock. A signal sent to guard's pid alone (not to
#   its process group, as Ctrl-C or `timeout` send it) ends guard and frees
#   the lock while the command runs on, no longer watched for disk.
# - Under the memory cap, whatever the command leaves running in its scope
#   (a test that outlived a timeout, a build server it started) is killed
#   when the command ends, and guard says so (without the cap there is no
#   scope, and nothing stops it); when guard itself is stopped
#   (Ctrl-C, `timeout`), the slice's cap still bounds what is left.
# - Without a memory cap the command still runs, and says so, unless
#   `require_memory_cap = yes`, which refuses it instead.
# - A repository sets minimums in its moru.conf (`guard_nice`,
#   `guard_oom_score_adj`, `guard_require_memory_cap = yes`,
#   `guard_min_free_disk`, which raises both disk floors:
#   .moru/scripts/moru_conf.py) for builds that share a machine with work
#   that must not be disturbed; the stricter of each and the user's value
#   applies, and a repository minimum that cannot be applied refuses the
#   run instead of warning.
# - A guarded command run inside another (`MORU_GUARDED` set) runs under
#   that run's limits, raised to the repository's minimums
#   (guard-nested.sh).
#
# Limits live in resources.conf in the moru config directory (moru-conf.sh,
# xdg_home), `key = value` per line, every key optional; read as
# moru.conf is (moru_conf.py), so the spaces are ASCII ones:
#
#   memory_max = 75%      # cap for all guarded runs together (% of RAM, or 10G)
#   swap_max = 0          # swap those runs may use (0, 512M, 2G)
#   memory_per_job = 2G   # RAM budget per rustc job or test thread
#   test_memory_max = 4G  # virtual memory per test or bench process
#   min_free_disk = 10G   # free space required to start
#   min_free_disk_running = 2G  # stop a run below this (0: off; at most min_free_disk)
#   nice = 10             # niceness of the command (0-19)
#   oom_score_adj = 500   # out-of-memory kill preference (0-1000)
#   require_memory_cap = no  # yes: refuse to run without the memory cap
#   queue = yes           # yes: this user's guarded runs take turns
#   queue_wait = 14400    # seconds a run waits for its turn before failing
#
# When the path of guard.sh contains whitespace, no test runner is set
# (cargo splits a runner from the environment on whitespace, with no
# quoting): test processes run under the shared cap only, and the run's
# summary says so; clone to a path without whitespace to keep the per-test
# limit. Run from outside the repository (e.g. with `--manifest-path` from
# $HOME), guard uses `$(pwd)/target` for its temporary files and disk
# checks: the recipes always run from the root.
# RUSTDOC_DOCTEST_BIN_PATH, exported to each test process, reaches what
# that process starts: a test that itself runs `cargo test --doc` with
# another runner set passes it on to that run's merged doctests, since
# rustdoc sets it only when no runner is set and leaves an inherited one
# (seen with rustdoc 1.100.1), and they fail; such a test unsets it.
# Setting it only for rustdoc's binaries would rest on their file name
# (`rust_out`), which rustdoc does not document.
set -uo pipefail
unset CDPATH

(($# > 0)) || {
  echo "guard: usage: .moru/scripts/guard.sh <command> [args...]" >&2
  exit 2
}
# Target-runner mode, set up below by the parent guard run.
if [[ "$1" == --test-runner ]]; then
  shift
  (($# > 0)) || {
    echo "guard: --test-runner needs the command to run" >&2
    exit 2
  }
  [[ "${MORU_TEST_MEMORY_KIB:-}" =~ ^[1-9][0-9]*$ ]] \
    || {
      echo "guard: --test-runner needs MORU_TEST_MEMORY_KIB (set by a guarded run)" >&2
      exit 2
    }
  limit="$((MORU_TEST_MEMORY_KIB / 1024))M"
  # Failing the test here would make cargo-mutants count every mutant as
  # caught; run it under the existing limit and say so instead.
  if ! ulimit -v "$MORU_TEST_MEMORY_KIB" 2>/dev/null; then
    hard="$(ulimit -H -v)"
    [[ "$hard" =~ ^[0-9]+$ ]] && hard="$((hard / 1024))M"
    echo "guard: cannot set test memory to $limit (hard limit $hard); running $1 under the existing limit" >&2
    limit=""
  fi
  # Not exec'd, so a test that dies under the limit (an allocation failure
  # aborts a Rust test) is told apart from a plain failure by a message.
  # In the foreground, so stdin stays the test's. A signal sent to this
  # script alone is not passed on: only the test runner that started it
  # could send one, and nextest's timeout stops the test's whole process
  # group (seen with cargo-nextest 0.9.138).
  # bash's own job notice ("Aborted") is silenced; the test's stderr is not.
  # A merged doctest binary (edition 2024) started by a runner runs every
  # doctest in its own process only when told its own path, which rustdoc
  # gives it only when no runner is set; without it, one doctest's
  # exit(0) would hide the failures after it (seen with rustdoc 1.100.1).
  # Its per-test processes inherit this limit. Other programs ignore it.
  export RUSTDOC_DOCTEST_BIN_PATH="$1"
  exec 3>&2
  {
    "$@" 2>&3 3>&-
    rc=$?
  } 2>/dev/null
  exec 3>&-
  if ((rc > 128)) && [[ -n "$limit" ]]; then
    sig="$(kill -l "$((rc - 128))" 2>/dev/null)" && sig=" (SIG$sig)"
    # shellcheck source=moru-conf.sh
    source "$(dirname "${BASH_SOURCE[0]}")/moru-conf.sh"
    echo "guard: ${1##*/} ended with status $rc$sig under the $limit virtual-memory limit per test process; if it ran out of memory (e.g. 'memory allocation of … bytes failed'), raise test_memory_max in $(xdg_home XDG_CONFIG_HOME .config)/moru/resources.conf" >&2
  fi
  exit "$rc"
fi
# <value> → MiB; accepts 0, <n>M or <n>G (validated before).
to_mib() {
  case "$1" in
    0) echo 0 ;;
    *M) echo "${1%M}" ;;
    *G) echo $((${1%G} * 1024)) ;;
  esac
}
# <MiB> → G when whole, else M: exact, so free size and floor compare as shown.
fmt_mib() { if (($1 >= 1024 && $1 % 1024 == 0)); then echo "$(($1 / 1024))G"; else echo "${1}M"; fi; }
# Sourced scripts, checked first; an error in one shows as bash reports it.
here="$(dirname "${BASH_SOURCE[0]}")"
helper_die() {
  echo "guard: $1; copy .moru/ again (just sync-moru); nothing was run" >&2
  exit 2
}
for helper in guard-disk.sh guard-nested.sh moru-conf.sh guard-queue.sh moru_resources.py; do
  [[ -r "$here/$helper" ]] || helper_die "cannot read $helper next to guard.sh"
done
# moru_conf, xdg_home.
# shellcheck source=moru-conf.sh
source "$here/moru-conf.sh" || helper_die "moru-conf.sh did not load"
cache_home="$(xdg_home XDG_CACHE_HOME .cache)" || exit 2
# free_mib_at, and the watcher of the running disk floor.
# shellcheck source=guard-disk.sh
source "$here/guard-disk.sh" || helper_die "guard-disk.sh did not load"
conf="$(xdg_home XDG_CONFIG_HOME .config)/moru/resources.conf" || exit 2
DEFAULT_MEMORY_MAX="75%"
DEFAULT_SWAP_MAX="0"
DEFAULT_MEMORY_PER_JOB="2G"
DEFAULT_MIN_FREE_DISK="10G"
# Lowered to min_free_disk when that is set below it.
DEFAULT_MIN_FREE_DISK_RUNNING="2G"
DEFAULT_TEST_MEMORY_MAX="4G"
DEFAULT_NICE=10
DEFAULT_OOM_SCORE_ADJ=500
DEFAULT_REQUIRE_MEMORY_CAP=no
DEFAULT_QUEUE=yes
DEFAULT_QUEUE_WAIT=14400
SLICE="${MORU_GUARD_SLICE:-moru.slice}"
MIB=1048576

die() {
  echo "guard: $1" >&2
  exit 2
}
# The hint of a refusal below a disk floor; the directory may be any
# build's (install-tools.sh --source builds outside a repository).
FREE_DISK_HINT="free space on that disk (a repository's target/ holds only build output: delete it), then retry"

# read_resources: the user's limits, from resources.conf over the defaults;
# start_from names where min_free_disk comes from.
read_resources() {
  memory_max="$DEFAULT_MEMORY_MAX" swap_max="$DEFAULT_SWAP_MAX"
  memory_per_job="$DEFAULT_MEMORY_PER_JOB" min_free_disk="$DEFAULT_MIN_FREE_DISK"
  min_free_disk_running="$DEFAULT_MIN_FREE_DISK_RUNNING"
  test_memory_max="$DEFAULT_TEST_MEMORY_MAX"
  nice="$DEFAULT_NICE" oom_score_adj="$DEFAULT_OOM_SCORE_ADJ"
  require_memory_cap="$DEFAULT_REQUIRE_MEMORY_CAP" queue="$DEFAULT_QUEUE"
  queue_wait="$DEFAULT_QUEUE_WAIT"
  if [[ -e "$conf" ]]; then
    [[ -f "$conf" && -r "$conf" ]] || die "$conf is not a readable file; fix it or remove it (the defaults then apply)"
    # Read by moru_conf.py's line reader (moru_resources.py), as moru.conf is.
    command -v uv >/dev/null || die "uv is needed to read $conf; install the machine prerequisites (.moru/rules/dependencies.md#development-tools)"
    settings="$("$here/moru_resources.py" "$conf")" || exit 2
    [[ "$settings" == *"seen="* ]] || die "moru_resources.py printed no settings; check that 'uv run' works"
    eval "$settings"
  fi
  start_from="the default; min_free_disk in $conf"
  [[ " ${seen:-} " == *" min_free_disk "* ]] && start_from="min_free_disk in $conf"
}

# Inside another guarded run: that run's limits, and this repository's
# minimums.
if [[ -n "${MORU_GUARDED:-}" ]]; then
  # shellcheck source=guard-nested.sh
  source "$here/guard-nested.sh" || helper_die "guard-nested.sh did not load"
  run_nested "$@"
fi
command -v -- "$1" >/dev/null || {
  echo "guard: command not found: $1" >&2
  exit 127
}
[[ "$SLICE" =~ ^[a-z][a-z0-9_]*\.slice$ ]] \
  || die "MORU_GUARD_SLICE must name a top-level slice without a dash, like 'guardtest.slice', got '$SLICE'"
read_resources

# The repository's minimums (moru.conf next to .moru/). An unset one
# leaves the user's value.
moru_conf "$(cd "$here/../.." && pwd)"
[[ -n "$conf_guard_nice" ]] && ((conf_guard_nice > nice)) && nice="$conf_guard_nice"
[[ -n "$conf_guard_oom_score_adj" ]] && ((conf_guard_oom_score_adj > oom_score_adj)) && oom_score_adj="$conf_guard_oom_score_adj"
[[ "$conf_guard_require_memory_cap" == yes ]] && require_memory_cap=yes
# Disk floors: the running one never above the start one; moru.conf raises both.
running_from="min_free_disk_running in $conf"
if [[ " ${seen:-} " != *" min_free_disk_running "* ]]; then
  running_from="the default; min_free_disk_running in $conf"
  (($(to_mib "$min_free_disk_running") <= $(to_mib "$min_free_disk"))) || min_free_disk_running="$min_free_disk"
elif (($(to_mib "$min_free_disk_running") > $(to_mib "$min_free_disk"))); then
  die "$conf: min_free_disk_running ($min_free_disk_running) is above min_free_disk ($min_free_disk), so a run would stop as soon as it started; lower it"
fi
if [[ -n "$conf_guard_min_free_disk" ]]; then
  repo_mib="$(to_mib "$conf_guard_min_free_disk")"
  ((repo_mib <= $(to_mib "$min_free_disk"))) || min_free_disk="$conf_guard_min_free_disk" start_from="guard_min_free_disk in moru.conf"
  ((repo_mib <= $(to_mib "$min_free_disk_running"))) || min_free_disk_running="$conf_guard_min_free_disk" running_from="guard_min_free_disk in moru.conf"
fi
running_mib="$(to_mib "$min_free_disk_running")"

# Queue (guard-queue.sh), before memory and disk are measured.
# shellcheck source=guard-queue.sh
source "$here/guard-queue.sh" || helper_die "guard-queue.sh did not load"
[[ "$queue" == yes ]] && take_queue "$@"

# Priority, inherited by the command and everything it starts. Raising
# both needs no privilege; a value below the current one is left as is.
# `renice <n>` without -n sets the value (with -n, POSIXLY_CORRECT makes it
# an increment).
current_nice="$(nice)"
nice_from="the default; nice in $conf"
[[ " ${seen:-} " == *" nice "* ]] && nice_from="nice in $conf"
[[ -n "$conf_guard_nice" ]] && ((conf_guard_nice == nice)) && nice_from="guard_nice in moru.conf"
((nice > current_nice)) && { renice "$nice" -p "$$" >/dev/null || die "cannot set niceness $nice ($nice_from; renice failed)"; }
current_adj="$(cat /proc/self/oom_score_adj 2>/dev/null)"
if [[ ! "$current_adj" =~ ^-?[0-9]+$ ]]; then
  [[ "${conf_guard_oom_score_adj:-0}" == 0 ]] \
    || die "cannot read /proc/self/oom_score_adj, and moru.conf requires guard_oom_score_adj = $conf_guard_oom_score_adj; nothing was run"
  echo "guard: cannot read /proc/self/oom_score_adj; the out-of-memory preference is left as is" >&2
elif ((oom_score_adj > current_adj)) && ! { echo "$oom_score_adj" >/proc/self/oom_score_adj; } 2>/dev/null; then
  [[ -z "$conf_guard_oom_score_adj" ]] || ((current_adj >= conf_guard_oom_score_adj)) \
    || die "cannot set oom_score_adj $oom_score_adj (left at $current_adj), and moru.conf requires guard_oom_score_adj = $conf_guard_oom_score_adj; nothing was run"
  # resources.conf takes 0-1000: below 0, no value there skips the write.
  if ((current_adj >= 0)); then
    echo "guard: cannot set oom_score_adj $oom_score_adj (left at $current_adj; set oom_score_adj = $current_adj in $conf to skip it)" >&2
  else
    echo "guard: cannot set oom_score_adj $oom_score_adj (left at $current_adj, below the 0 that oom_score_adj in $conf can be set to)" >&2
  fi
fi

root="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
target_dir="$(build_target_dir "$@")"
free_mib="$(free_mib_at "$target_dir")" || die "cannot read the free space on $target_dir (df)"
disk_note="stops below $min_free_disk_running"
((running_mib > 0)) || disk_note="not watched"
((free_mib >= $(to_mib "$min_free_disk"))) \
  || die "only $(fmt_mib "$free_mib") free on $target_dir; $min_free_disk required ($start_from) to start each guarded step of a recipe (a running one: $disk_note); $FREE_DISK_HINT"

# Memory cap: needs a systemd user manager that controls memory (cgroup v2
# with the memory controller available to it; it enables the controller
# for its units when a unit sets a memory limit).
total_mib=$(($(awk '/^MemTotal:/ { print $2 }' /proc/meminfo) / 1024))
avail_mib=$(($(awk '/^MemAvailable:/ { print $2 }' /proc/meminfo) / 1024))
if [[ "$memory_max" == *% ]]; then
  want_mib=$((total_mib * ${memory_max%\%} / 100))
else
  want_mib="$(to_mib "$memory_max")"
fi
cap_mib=0 no_cap=""
# systemctl options go before the verb: under POSIXLY_CORRECT it reads
# everything after the first operand as unit names.
manager="$(systemctl --user -p ControlGroup --value show 2>/dev/null)"
if ! command -v systemd-run >/dev/null || [[ -z "$manager" ]]; then
  no_cap="no systemd user manager"
elif ! grep -qw memory "/sys/fs/cgroup$manager/cgroup.controllers" 2>/dev/null; then
  no_cap="memory controller not available to the systemd user manager"
elif ! systemctl --user --runtime set-property "$SLICE" \
  "MemoryMax=$((want_mib * MIB))" "MemorySwapMax=$(($(to_mib "$swap_max") * MIB))"; then
  no_cap="systemctl set-property on $SLICE failed"
else
  cap_mib="$want_mib"
fi
# Refused before anything is created (the cap is set while the queue lock
# is held, so the wait comes first).
if ((cap_mib == 0)) && [[ "$require_memory_cap" == yes ]]; then
  if [[ "$conf_guard_require_memory_cap" == yes ]]; then
    die "memory cap unavailable ($no_cap), and moru.conf requires it (guard_require_memory_cap = yes); nothing was run"
  fi
  die "memory cap unavailable ($no_cap), and require_memory_cap = yes in $conf; nothing was run"
fi

# Jobs: memory available now, within the cap, at most one per CPU.
budget="$avail_mib"
((cap_mib > 0 && cap_mib < budget)) && budget="$cap_mib"
jobs=$((budget / $(to_mib "$memory_per_job")))
# The CPUs this process may use (affinity, cgroup), not an OpenMP setting:
# nproc honours OMP_NUM_THREADS and OMP_THREAD_LIMIT.
cpus="$(env -u OMP_NUM_THREADS -u OMP_THREAD_LIMIT nproc)"
((jobs > cpus)) && jobs="$cpus"
((jobs < 1)) && jobs=1
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$jobs}"
export RUST_TEST_THREADS="${RUST_TEST_THREADS:-$jobs}"
# The environment overrides nextest's config, so a repository's own
# `test-threads` (e.g. 1, for tests that share a resource) is left to it.
if [[ -n "${NEXTEST_TEST_THREADS:-}" ]] \
  || ! grep -qE '^[[:space:]]*test-threads[[:space:]]*=' "$root/.config/nextest.toml" 2>/dev/null; then
  export NEXTEST_TEST_THREADS="${NEXTEST_TEST_THREADS:-$jobs}"
fi
# `capped` tells a guarded run started inside this one that the memory
# cap holds there.
if ((cap_mib > 0)); then export MORU_GUARDED=capped; else export MORU_GUARDED=uncapped; fi
# The floor this run was held to at its start, the one it holds while it
# runs, and the directory it watches, for a guarded run inside it.
MORU_GUARD_DISK_START="$(to_mib "$min_free_disk")"
export MORU_GUARD_DISK_START MORU_GUARD_DISK_FLOOR="$running_mib"
MORU_GUARD_DISK_DIR="$(realpath -m -- "$target_dir")" || die "cannot resolve $target_dir"
export MORU_GUARD_DISK_DIR

summary="nice $(nice), oom_score_adj $(cat /proc/self/oom_score_adj 2>/dev/null || echo '?'), jobs $CARGO_BUILD_JOBS, disk $(fmt_mib "$free_mib") free ($disk_note), RAM $(fmt_mib "$total_mib") ($(fmt_mib "$avail_mib") available)"

# Test-process limit: cargo reads the runner from
# CARGO_TARGET_<HOST TRIPLE>_RUNNER, split on whitespace. A fuzz run is
# `cargo [+toolchain] fuzz` or a cargo-fuzz binary; a test filter `fuzz`
# (`just test fuzz`) and `cargo install cargo-fuzz` are not one. The limit
# is named for cargo's test processes only when the command is not cargo.
fuzz="" prev="" installing="" cargo=""
for a in "$@"; do
  [[ "${a##*/}" == cargo || "${a##*/}" == cargo-* ]] && cargo=1
  [[ "$a" == install && "${prev##*/}" == cargo ]] && installing=1
  [[ -z "$installing" && ("${a##*/}" == cargo-fuzz || ("$a" == fuzz && "${prev##*/}" == cargo)) ]] && fuzz=1
  [[ "$a" == +* ]] || prev="$a"
done
host="$(rustc -vV 2>/dev/null | sed -n 's/^host: //p')"
# A build for a target other than the host (`--target`, else
# CARGO_BUILD_TARGET) gets no runner from guard: its tests run under that
# target's runner (e.g. qemu from .cargo/config.toml), which a
# CARGO_TARGET_<that triple>_RUNNER set here would displace. Every argument
# counts, those after `--` too (cargo mutants passes them to cargo test).
# A `build.target` from .cargo/config.toml or `--config` is not read: such
# a build gets the host runner, which cargo does not use for it.
targets=()
prev=""
for a in "$@"; do
  [[ "$prev" == --target ]] && targets+=("$a")
  [[ "$a" == --target=* ]] && targets+=("${a#--target=}")
  prev="$a"
done
((${#targets[@]})) || [[ -z "${CARGO_BUILD_TARGET:-}" ]] || targets=("$CARGO_BUILD_TARGET")
cross=""
for t in "${targets[@]}"; do [[ "$t" == "$host" ]] || cross="$t"; done
self="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"
runner_var="CARGO_TARGET_$(tr 'a-z.-' 'A-Z__' <<<"$host")_RUNNER"
if [[ -n "$fuzz" ]]; then
  summary="$summary, test memory unlimited (cargo fuzz)"
elif [[ -z "$host" ]]; then
  summary="$summary, test memory unlimited (no rustc to name the host target)"
elif [[ -n "$cross" ]]; then
  summary="$summary, test memory unlimited (built for $cross, not the host; its own runner is kept)"
elif [[ -n "${!runner_var:-}" ]]; then
  summary="$summary, test memory unlimited ($runner_var already set)"
elif [[ "$self" == *[[:space:]]* ]]; then
  summary="$summary, test memory unlimited (path of guard.sh contains whitespace)"
else
  export MORU_TEST_MEMORY_KIB=$(($(to_mib "$test_memory_max") * 1024))
  export "$runner_var=$self --test-runner"
  summary="$summary, test memory $test_memory_max each"
  [[ -n "$cargo" ]] || summary="$summary for cargo's test processes, none for ${1##*/}"
fi
if [[ -z "${TMPDIR:-}" ]]; then
  # Cargo writes the tag only into a target directory it creates itself.
  new_target=""
  [[ -e "$target_dir" ]] || new_target=1
  mkdir -p "$target_dir/tmp" || die "cannot create $target_dir/tmp for temporary files"
  [[ -z "$new_target" ]] || printf '%s\n' 'Signature: 8a477f597d28d172789f06886806bc55' \
    '# This file is a cache directory tag created by cargo.' \
    '# For information about cache directory tags see https://bford.info/cachedir/' \
    >"$target_dir/CACHEDIR.TAG" || die "cannot write $target_dir/CACHEDIR.TAG"
  export TMPDIR
  TMPDIR="$(cd "$target_dir/tmp" && pwd)"
  summary="$summary, TMPDIR $TMPDIR"
else
  summary="$summary, TMPDIR $TMPDIR (the caller's; the disk floors hold it only on the file system of $target_dir)"
fi

# The random part avoids a failed scope left by an earlier run of this pid.
unit="moru-guard-$$-$RANDOM.scope"
watcher=""
((running_mib == 0)) || start_disk_watch
if ((cap_mib == 0)); then
  echo "guard: memory cap unavailable ($no_cap), $summary" >&2
  # Not exec'd: guard keeps the queue lock (fd 9), which the command does
  # not get. In the foreground, so a signal sent to the process group
  # (Ctrl-C, timeout, a hangup) reaches the command directly; one sent to
  # guard's pid alone ends guard and frees the lock, the command running on.
  "$@" 9>&-
  disk_result $?
  exit
fi
echo "guard: memory cap $(fmt_mib "$cap_mib") + swap $swap_max (shared), $summary" >&2
# In the foreground: Ctrl-C, a hangup or `timeout` signal the whole process
# group and reach the command directly.
systemd-run --user --scope --quiet "--unit=$unit" "--slice=$SLICE" -- "$@" 9>&-
rc=$?
# systemd stops the whole scope when any process in it is OOM-killed (137
# or 143); its Result says why.
result="$(systemctl --user -p Result --value show "$unit" 2>/dev/null)"
if [[ -n "$result" && "$result" != success ]]; then
  if [[ "$result" == oom-kill ]]; then
    echo "guard: stopped at the $(fmt_mib "$cap_mib") memory cap (out of memory); lower memory_per_job or raise memory_max in $conf" >&2
  else
    echo "guard: systemd reported Result=$result for the command (memory cap $(fmt_mib "$cap_mib"), limits in $conf)" >&2
  fi
  systemctl --user reset-failed "$unit" 2>/dev/null
fi
# A process the command left running (a test that outlived a timeout by
# catching SIGTERM) keeps the scope alive: it ends with the run, after the
# Result above, which this kill would otherwise set.
if scope_has_procs; then
  echo "guard: stopping processes the command left running in $unit" >&2
  # Options before the verb: under POSIXLY_CORRECT systemctl reads them
  # after it as unit names.
  systemctl --user --signal=SIGKILL kill "$unit" 2>/dev/null
  systemctl --user reset-failed "$unit" 2>/dev/null
fi
disk_result "$rc"
exit
