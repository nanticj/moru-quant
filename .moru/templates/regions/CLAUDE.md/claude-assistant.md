<!-- >>> moru:claude-assistant — generated from the moru repository; do not edit here. -->
## Claude Code

The imported files and `.moru/rules/releasing.md` are the source of every rule.

- Work that needs no approval (`.moru/rules/README.md#maintainer-decisions`),
  such as squash-merging a reviewed feature branch into `develop` and
  deleting it, goes ahead without asking, unless the repository's own
  rules make it a maintainer decision.
- Commit messages carry no session links (`check-private.sh` rejects
  them); a `Co-Authored-By: … <noreply@anthropic.com>` trailer is allowed.
<!-- <<< moru:claude-assistant -->
