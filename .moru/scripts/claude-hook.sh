#!/bin/sh
# The command of every Claude Code hook moru adds (moru_settings.COMMAND):
#
#   "${CLAUDE_PROJECT_DIR}"/.moru/scripts/claude-hook.sh <event>
#
# It changes to the checkout CLAUDE_PROJECT_DIR names and runs claude-hook.py
# there with only the variables below, so nothing else the session exports
# reaches uv, which would otherwise run the interpreter of an environment
# elsewhere: VIRTUAL_ENV, CONDA_PREFIX, UV_WORKING_DIRECTORY,
# UV_INTERNAL__PARENT_INTERPRETER and any variable a later uv reads (why:
# claude-hook.py's docstring, *Trust*). Kept: what the supported setup
# names (.moru/rules/README.md#supported-setup): the login profile's
# HOME, PATH, USER, LOGNAME, SHELL and locale; the XDG base directories;
# TMPDIR; the tools' location variables; and CLAUDE_PROJECT_DIR. PATH may
# hold an activated venv's bin/ of another directory: the script's first line
# takes only a Python uv installed (--managed-python). /bin/sh,
# not bash, which would first run the file an exported BASH_ENV names.
set -eu
cd -- "${CLAUDE_PROJECT_DIR:?Claude Code sets CLAUDE_PROJECT_DIR for a hook}"
# A relative command, so env never reads a checkout path holding `=` as an
# assignment.
set -- ./.moru/scripts/claude-hook.py "$@"
for name in CLAUDE_PROJECT_DIR HOME PATH USER LOGNAME SHELL TMPDIR \
  LANG LANGUAGE LC_ALL LC_ADDRESS LC_COLLATE LC_CTYPE LC_IDENTIFICATION \
  LC_MEASUREMENT LC_MESSAGES LC_MONETARY LC_NAME LC_NUMERIC LC_PAPER \
  LC_TELEPHONE LC_TIME \
  XDG_CONFIG_HOME XDG_CACHE_HOME XDG_DATA_HOME XDG_STATE_HOME \
  XDG_RUNTIME_DIR XDG_CONFIG_DIRS XDG_DATA_DIRS \
  CARGO_HOME RUSTUP_HOME CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR \
  UV_CACHE_DIR UV_PYTHON_INSTALL_DIR UV_PYTHON_BIN_DIR UV_TOOL_DIR \
  UV_TOOL_BIN_DIR; do
  # The names are this list's own, so eval reads only them.
  eval "has=\${$name+x} value=\${$name-}"
  # shellcheck disable=SC2154 # set by the eval above
  [ -z "$has" ] || set -- "$name=$value" "$@"
done
exec env -i "$@"
