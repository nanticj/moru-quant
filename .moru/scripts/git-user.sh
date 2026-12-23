# shellcheck shell=bash
# The user's git configuration in moru's hooks and recipes (sourced, not run).
#   git_shield        from here on, git reads only the user-level settings of
#       the supported setup (git-shield.sh) and no system configuration; the
#       user's own GIT_CONFIG_GLOBAL and GIT_CONFIG_NOSYSTEM are kept in
#       MORU_USER_GIT_CONFIG_GLOBAL and MORU_USER_GIT_CONFIG_NOSYSTEM by the
#       outermost run (moru-common.just sets them for the recipes), and the
#       configuration git gave the hook in MORU_COMMIT_GIT_CONFIG_GLOBAL and
#       MORU_COMMIT_GIT_CONFIG_NOSYSTEM
#   git_user <command...>   runs the command with the user's own
#       configuration: a fetch or a listing of a remote must reach what
#       `git push` reaches (credentials, url.<base>.insteadOf, core.sshCommand)
#   git_committing <command...>   runs the command with the configuration of
#       the git that runs the hook: what a commit records (its encoding, its
#       identities) is read as that git reads it, whatever level sets it
git_shield() {
  local file
  [[ -v MORU_USER_GIT_CONFIG_GLOBAL ]] || export MORU_USER_GIT_CONFIG_GLOBAL="${GIT_CONFIG_GLOBAL-}"
  [[ -v MORU_USER_GIT_CONFIG_NOSYSTEM ]] || export MORU_USER_GIT_CONFIG_NOSYSTEM="${GIT_CONFIG_NOSYSTEM-}"
  export MORU_COMMIT_GIT_CONFIG_GLOBAL="${GIT_CONFIG_GLOBAL-}" MORU_COMMIT_GIT_CONFIG_NOSYSTEM="${GIT_CONFIG_NOSYSTEM-}"
  file="$("$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/git-shield.sh")" || exit 2
  export GIT_CONFIG_GLOBAL="$file" GIT_CONFIG_NOSYSTEM=1
}
# git_config_from <prefix> <command...>: the command with the GIT_CONFIG_GLOBAL
# and GIT_CONFIG_NOSYSTEM that <prefix>_GIT_CONFIG_* hold (empty: unset), when
# they are set.
git_config_from() {
  local global="$1_GIT_CONFIG_GLOBAL" nosystem="$1_GIT_CONFIG_NOSYSTEM"
  shift
  (
    if [[ -v "$global" ]]; then
      if [[ -n "${!global}" ]]; then export GIT_CONFIG_GLOBAL="${!global}"; else unset GIT_CONFIG_GLOBAL; fi
      if [[ -n "${!nosystem-}" ]]; then export GIT_CONFIG_NOSYSTEM="${!nosystem}"; else unset GIT_CONFIG_NOSYSTEM; fi
    fi
    "$@"
  )
}
git_user() { git_config_from MORU_USER "$@"; }
git_committing() { git_config_from MORU_COMMIT "$@"; }
