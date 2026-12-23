# moru common rules

Rules every *moru* repository follows. The canonical copy lives in the `moru`
repository; each member repository carries a generated copy under
`.moru/rules/` and adds only its own rules in `docs/rules.md`. Any other
private repository can follow them the same way (*Using moru elsewhere*).

| Path | Purpose |
|---|---|
| `principles.md` | Priority order and the boundary / error-reporting rules |
| `style.md` | Names, document set, document shapes and formats shared by every repository |
| `language.md` | English-only, Korean ↔ English external terms, names in external APIs' messages |
| `code.md` | Code rules for any language; formatting and linting of every file |
| `dependencies.md` | External-dependency policy; development tools; machine resources |
| `testing.md` | Test doctrine; what a pass of `just verify` shows; live checks; benchmarks |
| `rust.md` | Rust: toolchain, code, crates, fuzzing, mutation testing, benchmarks |
| `python.md` | Python: toolchain, uv projects, Python in a Rust repository, dependencies, scripts |
| `documentation.md` | The reader (a Claude Code session with no prior context); evidence labels; API docs, `llms.txt`, plans |
| `security.md` | Secrets, public-repository hygiene |
| `versioning.md` | Terms (release, push, distribution), version numbers, MSRV, review, branches, commit messages, remote |
| `releasing.md` | Release, push, abandon and distribution procedures; after publishing. Not imported: read before any of them |

## How these rules are written

- **Who works.** All work in moru and its members is done by Claude Code
  sessions: a **session** is one Claude Code run with its own context, and
  a fresh subagent it starts is a session of its own (an independent reviewer:
  `versioning.md#review`). The maintainer is the one person: the
  maintainer makes the decisions of *Maintainer decisions*.
- **Code and process.** Rules state what the code and the process must be
  ("public items are documented"); they name a Claude Code feature where
  that makes a rule concrete (subagents, worktrees, `@` imports).
- **Mechanical first.** A rule that can be checked is enforced by the
  compiler, a lint or a script (`just verify`), or by a release or publish
  gate (`testing.md`, *Two tiers*; `releasing.md#distribution`), so it
  holds whichever session writes the code. Checks
  catch honest mistakes in the *Supported setup*; deliberate circumvention is
  caught in review, not by more checking code.
  Judgment rules (comment content, test value, simplicity) are checked in
  review.
- **`CLAUDE.md` is the entry point.** Claude Code reads each repository's
  `CLAUDE.md` first: its description (optional in a private repository) and map,
  then the generated regions that import these rules and the repository's
  `docs/rules.md` (`@` imports) and give the instructions that concern Claude
  Code itself (shape: `style.md#document-set`). A rule lives in
  `.moru/rules/` or `docs/rules.md`, never only in `CLAUDE.md`.
- A repository may add rules and tighten them (e.g. "zero dependencies,
  permanently"). It may turn off only the checks its `moru.conf` can name
  with `skip` (the names `.moru/scripts/moru_conf.py` lists), each a
  maintainer decision (*Maintainer decisions*) with its reason on the line;
  any other exception is proposed in moru.

## Supported setup

The machines moru's checks and recipes are built for; changing this list is a
maintainer decision (*Maintainer decisions*). What is not listed is outside it.
Outside it a check may fail, ideally with a clear error, and a finding there is
a nit, unless moru's code prints or sends a secret there or a hook runs code of
another directory (how findings are judged: `versioning.md#review`). moru's
recipes and git hooks give git only the user-level settings this list names, and
no system ones (`.moru/scripts/git-shield.sh`), so another setting changes
nothing they check. Two kinds of git call read more
(`.moru/scripts/git-user.sh`): a fetch and the push hook's listing of the remote
read the user's own settings, and the commit-msg checks read what the commit
records (its encoding and identities) and the comment lines it drops as the
committing git does. A repository's own recipe that fetches or pushes runs git
through `git_user`.

- Debian 13 or newer on x86_64 or aarch64, natively or under WSL2, with the
  machine prerequisites (`dependencies.md#development-tools`) as `just machine`
  installs them, git 2.47 or newer, and the gate tools at their pins
  (`rust.md#toolchain`).
- A UTF-8 locale, of any language.
- Repositories with SHA-1 object IDs on a local Linux file system (not a Windows
  drive under `/mnt/` or a network file system), which may have git hooks,
  worktrees, full clones and a GitHub remote, which may be deleted and made
  again (`versioning.md#what-goes-to-the-remote`).
- These git settings, at user or repository level: `user.*`, `commit.gpgSign`,
  `tag.gpgSign`, `gpg.*`, `credential.*`, `pull.rebase`, `safe.directory`,
  `init.defaultBranch`, and the `core.hooksPath` moru's recipes write; other git
  settings a user sets, at any level, and the tools' user-level settings are
  outside it, and so are submodules, sparse checkouts and replace refs.
- The environment Debian's default login profile sets, with `HOME` an absolute
  path; what git's hooks, Claude Code, moru's recipes and the repository's own
  files set (`dependencies.md#development-tools`, *Standard locations*); the XDG
  base directories and the tools' own location variables (`CARGO_HOME`,
  `RUSTUP_HOME`, `CARGO_TARGET_DIR`, `CARGO_BUILD_TARGET_DIR`, uv's), as
  absolute paths; and a `TMPDIR` on a local file system. Other exported
  variables are outside it.
- Any user name, Korean included, and paths with spaces or letters of any
  language.
- File contents, names and commit messages in any language: what the checks
  look for in them (private data, references) is found whatever the script,
  within the limits their headers state.

## Maintainer decisions

These are never made by a session on its own; they need the
maintainer's explicit approval:

- a release, a push and a distribution (terms: `versioning.md#terms`),
  abandoning a release, and anything that rewrites pushed history;
- loosening a common rule, or a repository diverging from one (including a
  `skip` in its `moru.conf`);
- adding a crate to a repository's `scripts/allowed-deps.txt`, a direct
  dependency to a Python project (`python.md#dependencies`), an
  advisory ignore to its `deny.toml`, or a license exception to a private
  repository's (`rust.md#dependencies`);
- an `unsafe` exception;
- excluding from mutation testing a mutant only a live check can catch
  (`rust.md#testing`);
- committing third-party data to a public repository
  (`dependencies.md#third-party-data`);
- supporting a platform other than Linux (`code.md`), or changing the
  *Supported setup*;
- changing what a repository publicly covers (its description and its
  README's *Scope*); keeping its documents current within that scope
  (`documentation.md#repository-documents`), such as listing in *Scope*
  what is implemented, needs no approval.

Deletions on an outside service are the maintainer's own action, done by
hand: a crate on crates.io; on GitHub a repository, a GitHub release, a
branch or a tag. A session never makes one, not even with approval; it
reports what needs deleting and why. Such a deletion cannot be relied on
to be undone, and is rare enough to cost the maintainer little.

Approval is given for one action, when it is taken, by the maintainer to
whoever takes it: a decision passed on by another session
is not approval until the maintainer confirms it there, and of two
decisions the newer one holds. Approving a plan,
schedule or task list that contains the action, or an instruction to
continue, is not approval of it. The actions of the first item start only
from the maintainer's own request, which is that approval: a session
never asks for one or proposes one, and reports what is
ready instead: "develop passes the release gates and is ready to release"
is a report; "shall I release?" is a proposal. Development — feature
branches, reviewed merges into `develop`, squashing into one the unpushed
`develop` commits that no release tags (squashing a tagged one would
abandon the release; `versioning.md#branches` gives the limits) — needs
none of these approvals.

## Source of truth

The `moru` repository is the only source of `.moru/`: the rules
(`.moru/rules/`), the shared scripts, hooks and recipes (`.moru/scripts/`), and
the templates of what a sync writes outside `.moru/` (`.moru/templates/`): the
`moru:*` regions of `Cargo.toml`, `deny.toml`, `.gitignore`, `.gitattributes`,
`README.md`, `CLAUDE.md` and `llms.txt`, moru's hooks in
`.claude/settings.json`, and the root files `rustfmt.toml` (Rust) and, when
public, `LICENSE-*` and `SECURITY.md`. In moru `.moru/` is edited directly.
Every other repository that follows moru carries a copy of `.moru/` from the
moru release its `moru.conf` pins (`moru = v<x.y.z>`), byte for byte the same
(the scripts its kind needs), with a `.moru/MANIFEST` naming the release; there
`.moru/` holds nothing else and is never edited, and `just verify` fails if a
copy or a generated region or root file was edited, if `.moru/` holds a file of
its own, if its `.moru/MANIFEST` names another release, or if no release is
pinned. `CLAUDE.md` imports the rule files that apply to the repository's kind
(`rust.md` only where `kind` lists rust); moru, their source, imports those of
every kind. `releasing.md` is imported nowhere: `CLAUDE.md` names it, to be read
before a release.
The Claude Code hooks refuse an edit under a copy of `.moru/`, format each
edited file of the checkout `CLAUDE_PROJECT_DIR` names that git does not ignore,
and say at the start of a session which release the repository follows and
whether the git hooks are enabled
(`.moru/scripts/claude-hook.py`); the repository's own settings in
`.claude/settings.json` keep their content (a sync may lay the file out
again).

## Changing a rule

1. In the moru repository, edit `.moru/` (never a member's copy), run
   `just sync-moru` for what it generates there, and merge the change
   into its `develop`.
2. Release moru and push the release (`releasing.md#release-procedure`),
   at the maintainer's own request (*Maintainer decisions*).
3. Once the release is pushed, moru's session tells the members' sessions, at
   the maintainer's request; a member needs no sync before it is told or the
   maintainer asks for one. Each member reads moru's `CHANGELOG.md` sections
   after its pin, raises `moru = v<x.y.z>` in its `moru.conf`, runs `just
   sync-moru`, and commits the result after `just verify`.
4. What a member finds wrong or missing in moru goes to moru's session as a
   message (file and line, how to reproduce it, whether it was verified),
   never as an edit of its copy; the answer comes the same way.
5. A new member: in moru, `just new-member moru-<area> "<one-sentence
   description>"` creates it from `skeleton/` of the newest
   moru release and pins that release.

## Using moru elsewhere

Any other private repository can follow these rules the way a member does,
pinning a moru release in its `moru.conf`. It pulls moru itself; moru never
names it. A public repository that follows moru is a member: named
`moru-<area>` (`style.md#names`) and listed in moru's README and
`llms.txt`.

- `scripts/new-member.sh --private <path> "<description>"` creates a
  private one from the skeleton, pinned like a new member; its
  `moru.conf` also says `visibility = private`.
- `just sync-moru` there fetches the pinned release from GitHub and copies
  it in. A release not pushed yet is copied in from a local moru checkout
  at that release: `<moru checkout>/scripts/sync.py .` there, which
  refuses a checkout at another release. A sync refuses uncommitted
  changes to files it does not write.
- A repository without Rust, a member included, says `kind = python` in
  its `moru.conf` when it is a Python project, a uv project at the root
  (`python.md#projects`), and `kind = plain` otherwise, and imports
  `.moru/scripts/moru-plain.just` in its `justfile`. It needs no
  `Cargo.toml`, and it gets the rules, the hooks, the regions of its
  documents and every check that is not about Rust (the `verify` recipe of
  `.moru/scripts/moru-plain.just` lists them); `rust.md` does not apply to
  it. `new-member.sh` creates a Rust repository; the steps that
  turn a new one into one without Rust are in its header.
- To adopt moru in an existing repository, remove its own copies of files
  moru generates, add the `moru:*` region markers its files need (copied
  from `skeleton/`) and the files it lacks: `moru.conf` (the pin,
  `visibility`, `kind`), a `justfile` that imports moru's, `CLAUDE.md`,
  `CHANGELOG.md` and `docs/rules.md`; commit, then sync with
  `<moru checkout>/scripts/sync.py .` there (no recipe runs before the
  first sync brings the files the `justfile` imports), and run `just hooks`
  before the next commit (a sync does not enable them; `just verify`
  checks the commits made without them). Local commits no remote holds are
  checked too, older ones included, so in a repository without a remote
  those that break `versioning.md#commit-messages` or `security.md` (an
  identity that is not a `noreply` address among it) are rewritten first.
- A private repository has no public documents or license, publishes no
  crate, and is not checked for the private terms (`security.md`); the
  public-only parts of `style.md` are named there, and every other rule
  applies.
- Where a rule puts something in `docs/design/architecture.md` (the reason
  for a dependency, a performance budget), a private repository may use any
  of its design documents, and for a crate the comment on its line in
  `scripts/allowed-deps.txt`.
- A repository's own checks of what is being committed go in a
  `pre-commit-local` recipe, which the `pre-commit` and `pre-merge-commit`
  hooks run last, such as one that looks for the repository's own secret
  values in the staged lines; it prints where, never the value.
- A repository's own checks go in a `verify-local` recipe in its
  `justfile`; `just verify` runs it last. Checks to run before every push
  go in a `pre-push-local` recipe, which the `pre-push` hook runs last, on
  the working tree; checks against real services, in a `live-local`
  recipe, which `just live` runs (`testing.md#live-checks`).
