# Releasing

How a release is cut, pushed, abandoned and distributed, read before doing
any of it. What the words mean: `versioning.md#terms`; who starts each:
`README.md#maintainer-decisions`.

## Release procedure

Each procedure is a recipe that checks its own preconditions and pushes nothing
(`.moru/scripts/release.sh`, whose header says what each does and refuses). The
version and its changelog section are already on `develop` (raised by the first
change after the previous release), so a release adds no commit.

1. In a fresh clone of `develop`, so that only committed files count, `just
   verify-release` passes (`just verify`, and what `testing.md`, *Two tiers*,
   adds to it for the repository) and records the commit (a repository's own
   `verify-release` recipe ends with `.moru/scripts/release.sh checked`). A
   private repository that depends on local moru checkouts by path
   (`rust.md#dependencies`) clones them beside it, at their release tags.
2. In the repository, on `develop`: `just release`, which fast-forwards `main`
   (creating it in a repository without one) and tags the release.

A hotfix squashes `hotfix/<slug>` (from `main`) into one commit, reviewed as
every change is (`versioning.md#review`), which passes step 1 in a fresh clone
of that branch; `just hotfix`, on it, releases it and leaves `develop` merging
`main` (a merge, not a squash, so `develop` holds the released commit and the
next release still fast-forwards `main`). Before `git commit`, `develop` keeps
its own version when it is above the hotfix's; otherwise (still at the release
before, or carrying the hotfix's version) it takes the PATCH after the hotfix's,
which the recipe names (`versioning.md#branches`). It keeps the hotfix's
changelog section below its own.

The release is pushed or abandoned at once, each only at the maintainer's own
request; a release of private code may instead stay local once it is deployed
(*Distribution*). A session reports a release left local; one neither pushed nor
deployed goes stale once `develop` moves on.

- **Push:** the command the recipe printed, `git push --atomic origin develop
  main v<x.y.z>` — all three or none — after the maintainer has seen the tag and
  the changelog section; the tags of earlier releases still local (deployed) go
  in the same push, except those built against local checkouts by path, which no
  remote takes (*Distribution*).
- **Abandon:** `just abandon <x.y.z>`, from `develop`, for the newest release:
  its tag deleted and `main` back to the newest release tag left (deleted with
  none), a hotfix's merge into `develop` undone. It refuses a release the remote
  holds; a deployed release, which no check can see, is never abandoned either.
  An abandoned release may be cut again at the same version from `develop` as it
  then is; whoever took the abandoned one takes the new one: every member that
  synced an abandoned moru release syncs the new one, which `scripts/sync.py
  --check` in moru shows (its `MANIFEST` names the commit it was synced from).

## Distribution

Always from a release tag on `main`. Not every release is distributed.

- **Publish** a public crate to crates.io (a public Python repository publishes
  nothing yet: `python.md#projects`) from a release already pushed, so the
  published code matches a tag anyone can check: check out `v<x.y.z>`, run `just
  semver` (`cargo semver-checks`: the version bump matches the changes since the
  last published version; a crate not on crates.io yet, at its first publish,
  has none, and is named and left out), which the release already passed as a
  gate (`testing.md`, *Two tiers*) and which runs again against what crates.io
  holds now, `just publish-dry <crate>`, then `just publish <crate>`. A
  repository with several crates (`style.md#names`) publishes all of them at
  the release's version, each after the crates it depends on, so a dry run
  finds its dependencies published.
- **Deploy** private code internally: installed and run from a release
  tag, never from `develop` or an untagged commit, after its tests pass
  in a checkout of that tag on the machine it runs on (`just test` in
  Rust, and the tests in `verify-local`): built for that machine
  only, and tested on its own hardware. The release need not be pushed:
  the remote adds only a backup and exposure (`security.md`). A release
  not pushed reaches another machine without the remote (an ssh remote of
  the repository, `git bundle`). Once deployed, the release is
  never abandoned and its tag never moves, so what runs stays traceable
  to it; until it is pushed, it exists only on the disks that hold it.
  It may build against local moru checkouts by path, each at its release
  tag (`rust.md#dependencies`): those releases count as deployed with it,
  and the checkout on the machine it runs on has them beside it, at the
  same relative paths and tags, which `.moru/scripts/check-lock.py
  --release` checks there before the tests. The `pre-push` hook refuses
  such a release on any remote, also when it is pushed later with a newer
  one (`.moru/scripts/check-paths.py`), so that machine fetches it or
  takes a `git bundle`.

## After publishing

- A mistake in a published version is fixed forward with a new version: a
  single version cannot be deleted, only yanked (Verified:
  <https://doc.rust-lang.org/cargo/reference/publishing.html>, 2026-12-19).
  crates.io lets an owner delete a whole crate, with all its versions, under
  conditions (Verified: <https://crates.io/policies>, 2026-12-19); only the
  maintainer does that, never a session (`README.md#maintainer-decisions`).
- `cargo yank` only for a security issue or a build that cannot work; the
  advisory names the fixed version.
- Which versions receive security fixes: `SECURITY.md`.
