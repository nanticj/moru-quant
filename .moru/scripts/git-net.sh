# shellcheck shell=bash
# Git over the network for the moru scripts and hooks, and in the
# repository each call names (sourced, not run).
#   git_net <git arguments...>   git with every network wait bounded and
#       a secure transport only, with the user's own configuration
#       (git-user.sh)
#   git_net_bounds               the options of git_net that bound the wait
#       and set TLS, without the refusals (the pre-push hook's listing, which
#       must reach whatever the push reaches)
#   git_drop_location            unsets git's location variables (GIT_DIR,
#       as inside a git hook), so each git call reads the repository it
#       names; its configuration ones (`git -c`) are kept, for a fetch
# A stalled transfer fails after 60 s under 1000 bytes/s
# (.moru/rules/principles.md: every network wait is bounded); TLS is 1.2 or
# later, and plain http, ftp and the unencrypted git:// protocol are refused
# (.moru/rules/security.md).
# Git has no connect timeout of its own: the connection and handshake are
# bounded by libcurl's default, and an ssh remote by ssh's own settings.
git_net_bounds=(-c http.sslVersion=tlsv1.2 -c http.lowSpeedLimit=1000 -c http.lowSpeedTime=60)
# shellcheck source=git-user.sh
source "$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/git-user.sh"
git_net() {
  git_user git -c protocol.http.allow=never -c protocol.ftp.allow=never -c protocol.git.allow=never "${git_net_bounds[@]}" "$@"
}
git_drop_location() {
  local var
  for var in $(git rev-parse --local-env-vars); do
    [[ "$var" == GIT_CONFIG* ]] || unset "$var"
  done
}
