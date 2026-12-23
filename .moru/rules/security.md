# Security and public-repository hygiene

- Libraries never read credentials from env or files; callers pass them in
  (what an application may do: `code.md`, *Applications*).
  Secrets are redacted in `Debug` / `Display` and never logged.
- Commit only what belongs to the public scope of the repository: no
  personal data, credentials, account identifiers, local paths, or details
  of unrelated projects or organisations. Machine-local notes live only in
  `.local/`.
- Test data and examples use generic, made-up values.
- Hooks a tool runs by itself (Claude Code's project hooks) run only the code of
  the checkout `CLAUDE_PROJECT_DIR` names, which Claude Code has trusted, and
  what its own tools find in the directories above it as any command run there
  would, and run it only in that checkout. They run no code of any other
  directory (another checkout or worktree, the session's current directory when
  it is elsewhere, a directory beside an edited file); there they only read,
  except that rustfmt also rewrites the out-of-line modules a `#[path]` names
  (`.moru/scripts/claude-hook.py`).
- TLS certificate verification is never turned off, in tests and examples
  included; a test that needs TLS uses a test certificate authority.
  Scripts download over HTTPS only, with TLS 1.2 or later
  (`curl --proto '=https' --tlsv1.2`).
- Vulnerabilities are reported privately (GitHub private vulnerability
  reporting); see `SECURITY.md`.
- `.local/` and `.env*` (except `.env.example`) are gitignored before
  anything is written there.
- **Pushed content cannot be fully withdrawn**: data that reached the remote is
  treated as exposed, and a leaked secret is rotated.
  `.moru/scripts/check-private.sh` rejects secrets, absolute home paths, session
  links, Korean resident and alien registration numbers and e-mail addresses
  outside the allow-list, in file paths and text:
  - in `just verify`: tracked files, and the local commits of HEAD, `main`
    and `develop` no remote holds (as on push; other local branches are
    never pushed), so commits made before the hooks were enabled fail the
    gate;
  - on commit (`pre-commit`, `pre-merge-commit`, `commit-msg`): staged
    paths and added lines, the message, and the author and committer
    identities, so most findings are fixed before they enter history;
  - on push (`pre-push`): every commit and annotated tag being pushed,
    whole — the guarantee for the remote; refs allowed there:
    `versioning.md#what-goes-to-the-remote`.

  A finding names where it is and which pattern matched, never the text it
  matched. `just setup` enables the hooks (`just hooks` only them, e.g. after a
  fresh clone; `just verify` warns while they are off). Names inside binary
  files, such as image or PDF metadata, are checked in review; how binary files,
  encodings and findings are handled is in the script's header.
- Machine-local terms that must never appear (names, addresses and
  identifiers that stay off the public record) go in `private-terms.txt` in
  the moru config directory (`dependencies.md#machine-resources`), one
  extended regex per line (format, and what a missing, empty or unreadable
  file does: `.moru/scripts/check-private.sh`). That file is never
  committed; keep it current on every machine that commits. The hooks
  fail when it is missing.
  A private repository (`README.md#using-moru-elsewhere`) is not checked
  for these terms. One that holds secrets on purpose (a store of
  credentials) turns the scan of file paths and contents off with
  `skip = private` in its `moru.conf`; commit and tag messages and
  identities are still checked, and so are the push rules. Nothing scans
  its files, so, unless `MORU_PUSH_SECRETS=yes` is set on that push command,
  only for a push the maintainer requested, `pre-push` refuses a push whose ref
  points at a commit with that `moru.conf`, or that would send one, one a later
  commit no longer carries included, or one whose `moru.conf` cannot be read;
  it scans the others as any commit. It also marks
  the files that hold secrets `-text` in a `.gitattributes`, so the
  formatters and linters of `just verify`, which print what they find,
  never print them (`code.md`), and `.moru/scripts/secret-modes.sh`, run by
  `just verify` and by the hooks, closes them to the group and others.
- Commit identity uses the GitHub `noreply` address, never a personal one.
