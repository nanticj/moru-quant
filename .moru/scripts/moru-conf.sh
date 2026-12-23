# shellcheck shell=bash disable=SC2034  # the variables are read by the scripts that source this file
# The bash side of moru.conf: sourced by the moru scripts written in bash.
# moru_conf.py, next to this file, is the one parser; its header documents
# the settings and their format.
#   moru_conf <repository-root> [file]   sets conf_visibility, conf_kind,
#       conf_pin, conf_crates, conf_rust (yes when kind lists rust, else
#       empty), conf_python (the main Python project's
#       directory: `.` with kind = python, its `python = <dir>` with
#       kind = rust,python, empty without one), conf_skip
#       (associative array: check ->
#       reason), conf_guard_nice, conf_guard_oom_score_adj,
#       conf_guard_require_memory_cap, conf_guard_min_free_disk (empty: not
#       set), MORU_URL and MORU_CONF_SKIPPABLE; a malformed file stops the
#       caller with exit 2
#   repo_name <root>                     the repository's name
#   skipped <check> <script-name>        prints the skip notice and returns
#       0 if moru.conf turns the check off
#   xdg_home <variable> <default>        the directory an XDG Base Directory
#       variable names (XDG_CONFIG_HOME), else $HOME/<default> (.config); a
#       relative value is invalid and ignored, as the specification says.
#       Without either (HOME unset, empty or relative) it says so and fails,
#       for the caller to stop: the directory would be read as `/<default>`.
#       The moru config directory, of resources.conf and private-terms.txt,
#       is `moru/` in `xdg_home XDG_CONFIG_HOME .config`
#   python_missing                       the Python moru's scripts require
#       (their requires-python, one uv installed), as uv finds it here: offline, in the
#       caller's environment (a UV_PYTHON_INSTALL_DIR set there included,
#       which the hint then names, since a plain install from another shell
#       goes elsewhere); prints what to install, and fails when uv finds it
#       or uv is missing (a prerequisite the caller reports)
moru_conf_py="$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/moru_conf.py"

moru_conf() {
  local out
  command -v uv >/dev/null || {
    echo "moru.conf: uv is needed to read it; install the machine prerequisites (.moru/rules/dependencies.md#development-tools)" >&2
    exit 2
  }
  out="$("$moru_conf_py" shell "$1" ${2:+"$2"})" || exit 2
  # Declared here as well, so shellcheck sees them assigned.
  MORU_URL="" MORU_CONF_SKIPPABLE="" conf_visibility="" conf_kind="" conf_pin="" conf_crates="" conf_rust="" conf_python=""
  conf_guard_nice="" conf_guard_oom_score_adj="" conf_guard_require_memory_cap="" conf_guard_min_free_disk=""
  declare -gA conf_skip=()
  eval "$out"
  # A uv that runs nothing (a stub) prints nothing.
  [[ -n "$conf_kind" ]] || {
    echo "moru.conf: moru_conf.py printed no settings; check that 'uv run' works" >&2
    exit 2
  }
}

repo_name() { "$moru_conf_py" name "$1"; }

xdg_home() {
  local value="${!1:-}" home="unset"
  if [[ "$value" == /* ]]; then
    echo "$value"
  elif [[ "${HOME:-}" == /* ]]; then
    echo "$HOME/$2"
  else
    [[ ! -v HOME ]] || home="not an absolute path ('$HOME')"
    echo "moru: HOME is $home and $1 names no absolute directory, so the moru directory under $2 cannot be found; set HOME" >&2
    return 1
  fi
}

python_missing() {
  local required install
  required="$(sed -nE 's/^# requires-python = "(.*)"$/\1/p' "$moru_conf_py")"
  command -v uv >/dev/null || return 1
  uv python find --offline --no-python-downloads --no-config --managed-python "$required" >/dev/null 2>&1 && return 1
  # moru_conf.py writes requires-python as `>=<x.y>`, so only `>=` is dropped.
  install="uv python install ${required#>=}"
  [[ -z "${UV_PYTHON_INSTALL_DIR:-}" ]] \
    || install="UV_PYTHON_INSTALL_DIR=$(printf %q "$(realpath -m -- "$UV_PYTHON_INSTALL_DIR")") $install"
  echo "Python $required ($install)"
}

skipped() {
  [[ -n "${conf_skip[$1]:-}" ]] || return 1
  echo "$2: $1 skipped (moru.conf: ${conf_skip[$1]})"
}
