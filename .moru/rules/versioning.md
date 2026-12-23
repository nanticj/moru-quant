# Versioning, branches and releases

## Terms

Said of a repository that follows moru, these words have one meaning each
in every moru document (a tool's release, such as the latest stable
release of a language, and cargo's release profile keep their own):

- **Release** — `main` fast-forwarded to `develop` (or to a hotfix) and
  tagged `v<x.y.z>` (annotated), locally. Releasing sends nothing off the
  machine; a release can be abandoned until it is pushed or deployed
  (`releasing.md#distribution`).
- **Push** — sending refs to the GitHub remote; pushed content is treated
  as exposed, in a private repository too (`security.md`).
- **Distribution** — making a release available outside git:
  **publishing** a crate of a pushed release to crates.io
  (`just publish`) or **deploying** private code, from a release pushed
  or still local.

Each starts only from the maintainer's own request
(`README.md#maintainer-decisions`).

## Version numbers

Cargo-flavoured SemVer (see the Cargo book, *SemVer Compatibility*). Before
1.0 the leftmost non-zero component is the breaking one:

| Change | Before 1.0 (`0.MINOR.PATCH`) | From 1.0 |
|---|---|---|
| Breaking | MINOR (0.1 → 0.2) | MAJOR |
| Compatible addition | PATCH | MINOR |
| Bug or security fix | PATCH | PATCH |

Commit types: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `chore`;
`!` after the type (`feat!`) or a `BREAKING CHANGE:` footer marks a breaking
change. Before 1.0, a breaking change bumps MINOR and every other change
PATCH.

Breaking includes: removing or changing any public item, removing a feature,
raising the MSRV, and changing behaviour callers rely on (rounding, error
variants returned, wire output). Additions stay non-breaking through
`#[non_exhaustive]` (`rust.md#code`) and wrapped external types
(`dependencies.md`). A public item of a published version that is
replaced is first marked `#[deprecated(since = "<x.y.z>", note = "<what to
use instead>")]` in a release, and removed only in a later breaking one.
Before a public item is removed or changed so that callers break, the author
asks the repositories known to use it, also before the first release.
Before a repository's first release nothing is breaking, and no commit is
marked so: nobody has a version to break. Its changelog section describes
that first version as a whole, with no entry for a change made within it.
In moru, which has no API, a change is breaking when it makes a member's
`just verify` fail until the member changes its own files. A repository
that has no API and that nothing else depends on (a store of files) has no
breaking change: before 1.0, a release raises only PATCH.

This repository's version is the newest `CHANGELOG.md` section, and in Rust
also `[workspace.package] version` in the root `Cargo.toml`, in Python
`[project] version` in `pyproject.toml`, which must equal it. Sibling
*moru* repositories version independently.

## MSRV

`rust-version` in the root `Cargo.toml`, as `<major>.<minor>`: the newest
stable Rust (`rust.md#toolchain`) when it was last set, checked by
`just msrv` before a release. It is raised to the newest stable only in a
MINOR (pre-1.0) release, recorded in `CHANGELOG.md`, and never lowered. A
published crate takes it (`rust-version.workspace = true`).

## Review

Every change is reviewed before it merges into `develop` by a reviewer who
did not write it: a separate Claude Code session given the diff and the
rules, not the author's reasoning — a fresh subagent counts, and a fork
of the author's session, which carries its reasoning, does not; a
reviewer's instructions may name what to check, such as wording to
search for, but not why the change is right. The reviewer:

- runs `just verify` in a fresh scratch copy on disk (`mktemp -d -p <dir>` with
  a directory on disk outside the repository: builds keep off a RAM-backed
  `/tmp`, and cargo and clippy read `.cargo/config.toml` and `clippy.toml` from
  every directory above the copy; in moru also in copies of the members, each
  with `moru = v<version on develop>` in its `moru.conf`, synced with
  `scripts/sync.py <member>...` from a moru copy where the reviewer has made an
  annotated tag of that version; when `develop` depends on another member's
  local checkout by path, that checkout cloned beside the copy at its
  `develop`), never in the tree under review, and checks that each fix's
  regression test fails without the fix and passes with it (`testing.md`); there
  the warning that the hooks are not enabled is expected, since a clone does not
  carry them, and the checks of the unpushed commits find no commits to check,
  since the clone's remote-tracking branches hold all of them: those run in the
  author's own `just verify` and on push. For a change to documents only
  (Markdown and `llms.txt`; in moru, not `.moru/`, whose files every member
  carries), the author's `just verify` on the reviewed commit, its last lines
  given to the reviewer, stands in for this run; the rest of the review is the
  same;
- runs there too the release-tier checks that cover the changed code
  (`testing.md`: in Rust the release gates, such as `just mutants` for
  changed library code, `just mutants --file <path>` for each changed file
  being enough; in moru, `just verify-release` when
  `tests/release/` covers the changed scripts);
- reads what the change promises and how it is checked (contracts, tests,
  reference values, tolerances, budgets, exclusions, lint settings) before
  the code that meets it, and treats as a bug a check weakened without a
  reason that holds, or a test or fuzz target removed while it still
  protects something (`testing.md`, *A check is not weakened to get a pass*
  and the item after it);
- reads each changed file whole, with its callers, as new code, looking
  for ways to break it, and searches the repository for the same bug
  elsewhere, which is fixed wherever it occurs; in a change that syncs
  moru, the copies are checked by a sync from the pinned release that
  writes nothing (`scripts/sync.py --check <member>` from a moru checkout
  at that release, or `just sync-moru` in the scratch copy, which must write
  0 files), and only the repository's own files are read;
- for a public item removed or changed in a way that breaks callers, checks
  that the author asked the repositories known to use it before the merge, an
  unpublished one included, and reports which were asked and which could not
  be (in the report only: a private repository is not named in anything
  committed);
- checks the judgment rules (comments, test value, simplicity,
  documentation, commit message) and the acceptance criteria;
- searches the whole repository (documents, plans, comments, error
  messages, test names, the changelog) for each name, value, bound or
  behaviour the change alters or removes, to find any statement it
  leaves wrong (`documentation.md#principles`, *Changes update every
  statement*);
- searches for logic the change duplicates, in the change and in the code
  it touches, and asks for it to be shared (`code.md`);
- reproduces each finding or reports it as a suspicion; a deliberate way
  around a check is not a defect of the check
  (`README.md#how-these-rules-are-written`), but a change that uses one
  is;
- passes a change only on positive evidence (a test, a reproduction,
  `file:line`), reports what it could not settle, and labels its claims
  (`documentation.md#evidence`);
- blocks a change only for a bug or other correctness or security defect
  (`principles.md`).

In a repository that holds secrets on purpose (`skip = private`,
`security.md`), every scratch copy or clone — for a review or a release —
is made under its own `.local/` (gitignored), with mode `700`
(`mktemp -d -p .local` sets it) and with `umask 077`
(`(umask 077; git clone …)`), and deleted when done, so the secrets are
not copied to a shared temporary directory. Such a copy is inside the
repository, so the main tree's `.cargo/config.toml` and `clippy.toml`
apply to it as well: while it is checked, the main tree has no dev-link
and is on `develop` or the branch under review.

A finding is a **bug** when an input in the supported setup
(`README.md#supported-setup`) gives a wrong result: a check that passes when it
should fail, correct work refused with no obvious workaround, data lost, or a
security defect; so is a statement the change makes or leaves wrong that a
session following it would act on wrongly, and, in any setup, moru's code
printing or sending a secret, or a hook running code of another directory
(`security.md`); a check that misses something only outside the supported
setup is not that. Anything else is a **nit**: wording, a statement left wrong
that misleads no one into a wrong action, a message that is unclear but not
wrong, a setup outside the supported one, or correct work refused with an
obvious workaround.

A fix that makes a check stricter inside another tool's run (a lint level
that cargo-mutants or `cargo publish` also obeys, a setting a gate's tool
reads) shows, with a defect planted for the purpose, that the gate still
fails on what it caught before: a stricter build can turn a gate's failure
into a skip.

Fixes are reviewed again the same way, over the whole change against
`develop`, not only the fix; the author reproduces a finding before acting
on it. Review ends with the first round that finds no bug. A nit is fixed
in the change when the fix is small and safe, with a regression test when
it changes code; otherwise it is left, with its reason where the next
session reads it (a comment beside the code, or the rule), and is not
raised again while that reason holds. Nits fixed after that last round need
no further one: the author runs `just verify` again, and a reviewer reads
the fixes when they change code, only those. When three review rounds have
each found that a fix did not hold (the same bug remains) or that it
brought a new bug, the work stops and goes to the maintainer with the
findings and a recommendation; a round whose bugs are all in code the
earlier fixes did not touch, while every fix holds, does not count. For
example: round 1 finds bug A; round 2 finds A fixed and a new bug B in
another file (does not count); round 3 finds that the fix for B broke C
(counts, as would A still open).

An **audit** — a bug hunt over the whole repository, not a change — is made at
the maintainer's request: one pass, with the code split into areas (in moru
sync, hooks, guard and so on; elsewhere crates or modules) and two reviewers
each, working apart: one tries the area's inputs and setups, the other reads the
rules the area enforces against its code. Each is given the repository's
catalogue of setups and bug classes, when it keeps one (in moru,
`tests/scenarios.md`), tries every item that applies to the area within the
supported setup, and reports which it tried and which it could not. A bug of a
class the catalogue does not list adds that class to it, and every bug's class
is searched for in all of the repository's code, not only in the area it was
found in. The findings become one change, reviewed as *Review* describes; code
the audit covered is not audited again until the maintainer asks for the next
audit.

## Branches

| Branch | Role | Rules |
|---|---|---|
| `main` | Released state only | Points only at a tagged release, or, before the first, at the initial commit GitHub made with the repository, or is absent locally (`just release` creates it; abandoning the first release deletes it). Never committed to directly. Default branch on GitHub |
| `develop` | Integration | Always passes `just verify`. One squash commit per task, merged only after an independent review; a hotfix arrives as a merge of `main` instead (`releasing.md#release-procedure`). The unpushed commits may be squashed into one, on top of what is pushed (or of the newest release still local, or of the newest merge of `main`) and without touching it, while no release tags them (development: `README.md#maintainer-decisions`), typed by the largest bump among them |
| `feature/<slug>` | One task | From `develop`, squash-merged back into `develop`, then deleted. Local only |
| `hotfix/<slug>` | Urgent fix to a release | From `main`; released, then merged into `develop` as `releasing.md#release-procedure` describes; `develop` keeps its version when it is above the hotfix's, and otherwise moves on to the PATCH after it. Local only |

One session works on a branch at a time. Sessions that work at the same
time use separate worktrees (`git worktree add`; Claude Code puts its own
in `.claude/worktrees/`, which moru's `.gitignore` region ignores),
outside the working tree or in a directory git ignores, so no session's
files show as another's changes. A worktree inside the working tree reads
the main tree's `.cargo/config.toml` and `clippy.toml` (cargo and clippy
look in every directory above), so while it is used the main tree has no
dev-link.

`develop` carries the latest released version until the first task after a
release raises the version (*Version numbers*) and opens its `## [<x.y.z>]`
section in `CHANGELOG.md`, which may stay empty until a task adds an entry; the
tag, not the changelog, records a release. Each later task adds its entry, if it
has one to record, and raises the version, heading included, if it needs a
larger bump. `.moru/scripts/check-version.py` (in `just verify` and on the
`develop` pushed, unless `skip = version`) fails if the newest changelog section
differs from the version, or if a commit that is not a release does not carry a
version above the highest release tag.

## Commit messages

- Subject: `<type>: <summary>` or `<type>!: <summary>` (types in *Version
  numbers*), imperative, at most 72 characters. The `commit-msg` hook
  checks it, and `pre-push` checks the recorded subject of every commit
  pushed, as `just verify` does for the local commits of HEAD, `main` and
  `develop` no remote holds (`.moru/scripts/check-commit-msg.sh`, which
  lists the subjects git writes itself, such as a merge's, that are
  exempt, and exempts the initial commit GitHub made with the repository).
- No body: only these trailers may follow the subject, in any case:
  `Co-Authored-By:`, `Signed-off-by:`, `BREAKING CHANGE:` (or
  `BREAKING-CHANGE:`), a long one continued on indented lines. The reason
  for a change goes where a reader of the code finds it — a comment,
  `docs/design/` or `CHANGELOG.md`; a breaking change is marked as
  *Version numbers* says. `pre-push` checks the recorded message of every
  commit pushed, except under an exempt subject.

## What goes to the remote

Only `main`, `develop` and release tags `v<x.y.z>`. Feature and hotfix
branches stay local.

- Push only finished work: a change that spans several commits or
  repositories is completed locally and pushed once; a moru release
  first, then the members that pin it, since `just sync-moru` fetches the
  pinned release from GitHub.
- `pre-push` refuses `main` at a commit no release tag points at (one in the
  same push or already on the remote), a release tag that names another
  version than its commit's `CHANGELOG.md`, and `develop` at a commit
  `check-version.py` refuses (*Branches*); none with `skip = version`.
- Push explicit refs: `git push origin develop`; a release as in
  `releasing.md#release-procedure`.
- Never `git push --all` or `git push --tags`.
- Pushed work is undone with `git revert`, fixing forward; never by
  rewriting what was pushed, except as the next bullet allows.
- A force push (`--force-with-lease`, on the named ref) is made only at the
  maintainer's own request for that push (it rewrites pushed history), and
  a remote branch or tag is deleted only by the maintainer, never by a
  session (both: `README.md#maintainer-decisions`). `pre-push` refuses a
  rewrite unless `MORU_PUSH_FORCE`, and a deletion unless
  `MORU_PUSH_DELETE`, set on that push command, names that ref in full
  (`refs/heads/<branch>` or `refs/tags/<tag>`).
- GitHub rulesets, set by the maintainer, back this up: only `main`,
  `develop` and `v*` may be created.
- A remote repository the maintainer deletes leaves its remote-tracking refs
  behind, and so does a branch deleted there until `git fetch --prune`; the
  checks of unpushed commits skip every commit they hold (`security.md`). After
  a remote is deleted, each `refs/remotes/origin/*` is removed (`git update-ref
  --no-deref -d`, so `origin/HEAD` goes and not what it names), and the remote's
  URL is kept.
- A remote made again for a history that exists is created empty (no README,
  license or `.gitignore`), so the local history is pushed as it is: a commit
  GitHub makes there is not in it. The push is a release's
  (`releasing.md#release-procedure`): `develop`, `main` with its release tag,
  and each earlier release tag except those built against local checkouts by
  path; before the first release, `develop` alone. The maintainer sets its
  rulesets and default branch again.

## Releasing

How a release, a push, a distribution and what follows are done is in
`releasing.md`, which `CLAUDE.md` does not import: it is read whole before
any of them is begun.

## 1.0

When the public API has stayed unchanged across several releases of real
use. Until then, 0.x is free to improve.
