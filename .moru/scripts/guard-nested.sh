# shellcheck shell=bash disable=SC2154  # the variables are set by guard.sh, which sources this file
# A guarded run inside another, sourced by guard.sh (.moru/scripts/guard.sh,
# header: the run inside another). Uses guard's here, to_mib, fmt_mib,
# read_resources and FREE_DISK_HINT, moru-conf.sh's moru_conf (guard.sh
# sources it first), and guard-disk.sh's build_target_dir, nearest_dir and
# free_mib_at.

# run_nested <command> [args...]: runs the command (exec) inside the
# enclosing guarded run (MORU_GUARDED set). It keeps that run's limits, and
# still meets this repository's minimums (moru.conf): its own priority is
# raised to them, a required memory cap must hold in the enclosing run
# (MORU_GUARDED=capped), and a required free disk is checked at its start
# and must be held while it runs by the enclosing run's floor
# (MORU_GUARD_DISK_FLOOR, MiB) on the file system it writes to: the
# enclosing run watches only its own target directory
# (MORU_GUARD_DISK_DIR). On a file system the enclosing run does not watch
# (or when it names none), the start floor of the enclosing run
# (MORU_GUARD_DISK_START, MiB) is checked at the start as well, whether or
# not that run watches a disk (min_free_disk_running = 0); when it passes
# none guard can read, the user's (min_free_disk in resources.conf), as an
# outer run checks it. Anything else refuses, as the outer checks do.
# File systems are told apart by device number, as df does: two btrfs
# subvolumes of one file system count as two, so with guard_min_free_disk
# set such a nested run is refused, naming both directories.
nested_die() {
  echo "guard: inside another guarded run, $1; nothing was run" >&2
  exit 2
}

run_nested() {
  local adj dir free floor start held watched dev watched_dev same_fs need from
  moru_conf "$(cd "$here/../.." && pwd)"
  [[ "$conf_guard_require_memory_cap" != yes || "$MORU_GUARDED" == capped ]] \
    || nested_die "moru.conf requires the memory cap (guard_require_memory_cap = yes), and the enclosing run has none (MORU_GUARDED=$MORU_GUARDED; unset it if no guarded run encloses this one)"
  if [[ -n "$conf_guard_nice" ]] && ((conf_guard_nice > $(nice))); then
    renice "$conf_guard_nice" -p "$$" >/dev/null \
      || nested_die "cannot set niceness $conf_guard_nice (guard_nice in moru.conf; renice failed)"
  fi
  if [[ -n "$conf_guard_oom_score_adj" ]]; then
    adj="$(cat /proc/self/oom_score_adj 2>/dev/null)"
    [[ "$adj" =~ ^-?[0-9]+$ || "$conf_guard_oom_score_adj" == 0 ]] \
      || nested_die "cannot read /proc/self/oom_score_adj, and moru.conf requires guard_oom_score_adj = $conf_guard_oom_score_adj"
    if [[ "$adj" =~ ^-?[0-9]+$ ]] && ((conf_guard_oom_score_adj > adj)) && ! { echo "$conf_guard_oom_score_adj" >/proc/self/oom_score_adj; } 2>/dev/null; then
      nested_die "cannot set oom_score_adj $conf_guard_oom_score_adj (left at $adj), and moru.conf requires it (guard_oom_score_adj)"
    fi
  fi
  dir="$(build_target_dir "$@")"
  # Device numbers, as df tells file systems apart; one stat cannot read
  # would compare as an empty string.
  watched="${MORU_GUARD_DISK_DIR:-}" same_fs=""
  if [[ "$watched" == /* ]]; then
    dev="$(stat -c %d -- "$(nearest_dir "$dir")")" \
      || nested_die "cannot read the file system of $dir (stat failed)"
    watched_dev="$(stat -c %d -- "$(nearest_dir "$watched")")" \
      || nested_die "cannot read the file system of $watched, the directory the enclosing run watches (MORU_GUARD_DISK_DIR; stat failed)"
    [[ "$dev" != "$watched_dev" ]] || same_fs=1
  fi
  # Validated: guard writes plain decimal MiB, at most 10 digits (999999G
  # is 1023998976M); anything else is unknown.
  floor="${MORU_GUARD_DISK_FLOOR:-}" start="${MORU_GUARD_DISK_START:-}"
  [[ "$floor" =~ ^(0|[1-9][0-9]{0,9})$ ]] || floor=""
  [[ "$start" =~ ^(0|[1-9][0-9]{0,9})$ ]] || start=""
  # What the start needs: where the enclosing run does not watch, its own
  # start floor, or the user's when it passes none; and the repository's
  # minimum, the stricter of the two.
  need="" from=""
  if [[ -z "$same_fs" && -n "$start" ]]; then
    need="$start" from="the enclosing run's start floor, MORU_GUARD_DISK_START: min_free_disk in its resources.conf or its default, or guard_min_free_disk in its moru.conf"
  elif [[ -z "$same_fs" ]]; then
    read_resources
    need="$(to_mib "$min_free_disk")" from="$start_from"
  fi
  if [[ -n "$conf_guard_min_free_disk" ]] && { [[ -z "$need" ]] || (($(to_mib "$conf_guard_min_free_disk") > need)); }; then
    need="$(to_mib "$conf_guard_min_free_disk")" from="guard_min_free_disk in moru.conf"
  fi
  if [[ -n "$need" ]]; then
    free="$(free_mib_at "$dir")" || nested_die "cannot read the free space on $dir (df)"
    ((free >= need)) \
      || nested_die "only $(fmt_mib "$free") free on $dir; $(fmt_mib "$need") required ($from); $FREE_DISK_HINT"
  fi
  if [[ -n "$conf_guard_min_free_disk" ]]; then
    if [[ -z "$floor" ]] || ((floor < $(to_mib "$conf_guard_min_free_disk"))); then
      held="stops only below $(fmt_mib "${floor:-0}")"
      [[ -n "$floor" ]] || held="has no floor guard can read"
      [[ "$floor" != 0 ]] || held="does not watch the disk"
      nested_die "moru.conf requires $conf_guard_min_free_disk free while the run goes on (guard_min_free_disk), and the enclosing run $held (MORU_GUARD_DISK_FLOOR=${MORU_GUARD_DISK_FLOOR-unset}); run it outside that run, or raise min_free_disk_running there (and min_free_disk, which it may not exceed)"
    fi
    if [[ -z "$same_fs" ]]; then
      nested_die "moru.conf requires $conf_guard_min_free_disk free while the run goes on (guard_min_free_disk), and the enclosing run watches the disk of ${watched:-a directory guard cannot read (MORU_GUARD_DISK_DIR unset)}, not that of $dir; run it outside that run, or with its target directory on the disk the enclosing run watches"
    fi
  fi
  exec "$@"
}
