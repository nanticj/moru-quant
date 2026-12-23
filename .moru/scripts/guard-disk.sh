# shellcheck shell=bash disable=SC2154  # the variables are set by guard.sh, which sources this file
# The free disk of a guarded run, sourced by guard.sh
# (.moru/scripts/guard.sh, header: Disk). Uses guard's variables:
# target_dir, running_mib, min_free_disk_running, running_from, cap_mib,
# unit, watcher, conf, conf_guard_min_free_disk, FREE_DISK_HINT, and its
# die and fmt_mib.
#
# Without the memory cap's scope (none, or systemctl refused), the SIGKILL
# after the grace goes to the pids SIGTERM reached; one reused by an
# unrelated process within the grace would be killed, which takes the pid
# counter wrapping within DISK_KILL_GRACE seconds: accepted.

DISK_WATCH_SECONDS=5
# Seconds the command's processes get to end after SIGTERM before SIGKILL.
DISK_KILL_GRACE=5
DISK_STOPPED=3

# build_target_dir <command> [args...]: the directory the build writes
# to. Cargo takes it from these in this order (`--target-dir`, then
# CARGO_TARGET_DIR, then CARGO_BUILD_TARGET_DIR, then target/ at the
# repository root; not `build.target-dir` from .cargo/config.toml or
# `--config`); an empty `--target-dir=` is the current directory.
build_target_dir() {
  local dir prev="" a
  dir="${CARGO_TARGET_DIR:-${CARGO_BUILD_TARGET_DIR:-$(git rev-parse --show-toplevel 2>/dev/null || pwd)/target}}"
  for a in "$@"; do
    [[ "$prev" == --target-dir ]] && dir="$a"
    [[ "$a" == --target-dir=* ]] && dir="${a#--target-dir=}"
    prev="$a"
  done
  echo "${dir:-.}"
}

# nearest_dir <path>: <path>, or its nearest existing parent directory
# (the target directory may not exist yet, or be removed during the run).
nearest_dir() {
  local dir="$1"
  while [[ ! -d "$dir" ]]; do dir="$(dirname "$dir")"; done
  echo "$dir"
}

# free_mib_at <path>: MiB free on the nearest existing directory of <path>.
free_mib_at() {
  local dir kib
  dir="$(nearest_dir "$1")"
  kib="$(df -k --output=avail "$dir" | awk 'NR == 2 { print $1 }')"
  [[ "$kib" =~ ^[0-9]+$ ]] || return 1
  echo $((kib / 1024))
}

# descendants <pid> <skip>: every process under <pid>, but not <skip> and
# what runs under it.
descendants() {
  local child
  for child in $(pgrep -P "$1"); do
    [[ "$child" == "$2" ]] && continue
    echo "$child"
    descendants "$child" "$2"
  done
}

# signal_run <signal>: sends <signal> to the command's processes: the whole
# scope, or without it (or if systemd refuses) guard's descendants and the
# processes signalled before, which leave guard's tree when their parent
# ends. Uses the watcher's `me`, `pids` and `scope`.
signal_run() {
  local pid
  scope=""
  if ((cap_mib > 0)) && systemctl --user "--signal=$1" kill "$unit" 2>/dev/null; then
    scope=1
    return
  fi
  # Read here: inside $(…) BASHPID is that subshell's pid.
  pids="$(descendants "$$" "$me") $pids"
  for pid in $pids; do kill "-$1" "$pid" 2>/dev/null; done
}

# scope_has_procs: whether guard's scope still holds a process. The scope
# stays active a moment after its last process ends, so its cgroup's own
# process list decides (cgroup files report a size of 0: read it).
scope_has_procs() {
  local cgroup
  cgroup="$(systemctl --user -p ControlGroup --value show "$unit" 2>/dev/null)"
  [[ -n "$cgroup" && -n "$(cat "/sys/fs/cgroup$cgroup/cgroup.procs" 2>/dev/null)" ]]
}

# run_left: whether a process signal_run signalled may still be running.
run_left() {
  local pid
  if [[ -n "$scope" ]]; then
    scope_has_procs
    return
  fi
  [[ -z "$(descendants "$$" "$me")" ]] || return 0
  for pid in $pids; do kill -0 "$pid" 2>/dev/null && return 0; done
  return 1
}

# Runs beside the command until guard ends (an async subshell ignores
# Ctrl-C, so it checks that guard is still there), and exits DISK_STOPPED
# once it has stopped the command: SIGTERM, then after DISK_KILL_GRACE
# seconds SIGKILL to what is left, so a command that ignores SIGTERM does
# not write on. It waits with the `read` builtin on a pipe it holds both
# ends of (nothing arrives; the timeout ends each wait), not with `sleep`:
# a sleep child would outlive the watcher when guard kills it, holding
# guard's open files.
watch_disk() {
  local free me="$BASHPID" pids="" scope="" tick unread="" i
  exec {tick}<> <(:)
  while ! read -r -t "$DISK_WATCH_SECONDS" -u "$tick" && kill -0 "$$" 2>/dev/null; do
    if ! free="$(free_mib_at "$target_dir")"; then
      [[ -n "$unread" ]] || echo "guard: cannot read the free space on $target_dir (df); the running disk floor is not checked until it can be" >&2
      unread=1
      continue
    fi
    unread=""
    ((free < running_mib)) || continue
    # The command can end as soon as it is signalled, and guard then stops
    # this watcher: ignoring that keeps the DISK_STOPPED status for guard,
    # and lets the watcher finish the grace below while guard waits for it.
    trap '' TERM
    echo "guard: only $(fmt_mib "$free") free on $target_dir, below $min_free_disk_running ($running_from); stopping the run; $FREE_DISK_HINT" >&2
    signal_run TERM
    for ((i = 0; i < DISK_KILL_GRACE; i++)); do
      read -r -t 1 -u "$tick"
      run_left || exit "$DISK_STOPPED"
    done
    echo "guard: processes of the run outlived SIGTERM by ${DISK_KILL_GRACE}s; killing them (SIGKILL)" >&2
    signal_run KILL
    exit "$DISK_STOPPED"
  done
}

# start_disk_watch: after checking what it needs, the watcher in the
# background, without the queue lock (fd 9); its pid in `watcher`.
start_disk_watch() {
  local off=", or set min_free_disk_running = 0 in $conf"
  # The repository's minimum keeps the floor on, whatever the user sets.
  [[ -z "$conf_guard_min_free_disk" ]] || off=" (guard_min_free_disk in moru.conf keeps the floor on)"
  # pgrep finds the command's processes; the wait between checks is on a
  # process substitution, which needs /dev/fd.
  command -v pgrep >/dev/null \
    || die "pgrep (procps) is needed to stop a run below the running disk floor ($min_free_disk_running, $running_from); install it$off"
  [[ -d /dev/fd ]] \
    || die "no /dev/fd, which the watcher of the running disk floor ($min_free_disk_running, $running_from) needs$off"
  watch_disk 9>&- &
  watcher=$!
}

# disk_result <rc>: the command's status, or a failure when the watcher
# stopped it (a command may exit 0 on SIGTERM).
disk_result() {
  [[ -n "$watcher" ]] || return "$1"
  kill "$watcher" 2>/dev/null
  wait "$watcher"
  if (($? == DISK_STOPPED)); then
    echo "guard: the run was stopped below the running disk floor ($min_free_disk_running, $running_from)" >&2
    (($1 != 0)) || return 1
  fi
  return "$1"
}
