# shellcheck shell=bash disable=SC2154  # the variables are set by guard.sh, which sources this file
# The queue of a guarded run, sourced by guard.sh (.moru/scripts/guard.sh,
# header: Queue). Uses guard's variables: queue_wait, conf, cache_home,
# and its die.

# Queue: wait for this user's other guarded runs before measuring memory
# and disk, so the run is sized to what they leave. guard itself holds the
# lock on fd 9 until the command ends; the command does not inherit it, so
# a process it leaves behind (a build server, a leaked test child) does not
# block later runs. The wait is bounded by queue_wait.
# take_queue <command> [args...]: take the lock, waiting for its holder.
take_queue() {
  command -v flock >/dev/null || die "flock (util-linux) is needed for queue = yes; install it or set queue = no in $conf"
  lock_dir="$cache_home/moru"
  mkdir -p "$lock_dir" || die "cannot create $lock_dir for the queue lock"
  # Private to the user: it names the holder's directory and command.
  (umask 077 && : >>"$lock_dir/guard.lock" && chmod go= "$lock_dir/guard.lock") 2>/dev/null
  exec 9>>"$lock_dir/guard.lock" || die "cannot open $lock_dir/guard.lock"
  flock -n 9
  rc=$?
  ((rc == 0 || rc == 1)) || die "cannot lock $lock_dir/guard.lock (flock exit $rc; a file system without locks?); set queue = no in $conf"
  if ((rc == 1)); then
    holder="$(head -c 300 "$lock_dir/guard.lock" 2>/dev/null | head -n1)"
    unknown="holder unknown: one that has only just started"
    # A line left by an earlier holder names a pid that has ended.
    [[ "$holder" =~ ^pid\ ([0-9]+)\  ]] && kill -0 "${BASH_REMATCH[1]}" 2>/dev/null || holder=""
    echo "guard: another guarded run of this user holds $lock_dir/guard.lock (${holder:-$unknown}); waiting for it to end (at most ${queue_wait}s)" >&2
    # Microseconds (EPOCHREALTIME, bash 5; its separator follows the locale).
    waited="${EPOCHREALTIME/[.,]/}"
    flock -w "$queue_wait" 9 \
      || die "another guarded run still holds $lock_dir/guard.lock after ${queue_wait}s (${holder:-$unknown}); wait for it to end (or stop it), then retry, or raise queue_wait in $conf"
    # Wall-clock time, which can step back while it waits.
    waited=$((${EPOCHREALTIME/[.,]/} - waited)) && ((waited > 0)) || waited=0
    printf 'guard: waited %d.%ds for the queue\n' $((waited / 1000000)) $((waited / 100000 % 10)) >&2
  fi
  # The holder, for a run that has to wait: the file is the lock's, and
  # truncating it leaves the lock in place.
  printf 'pid %s since %s in %s: %s\n' "$$" "$(date +%FT%T)" "$PWD" "$*" >"$lock_dir/guard.lock" 2>/dev/null || true
}
