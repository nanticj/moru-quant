# Rust

Rules for Rust code: every repository whose `kind` lists `rust`
(`moru.conf`). They add to the rules for any language (`code.md`,
`dependencies.md`, `testing.md`).

## Toolchain

- Edition 2024. The newest stable toolchain is the default
  (`rustup default stable`, kept current with `rustup update stable`), and
  nothing needs nightly: `rustfmt.toml` sets only stable options, and
  fuzzing runs on stable (*Testing*).
- The MSRV (`versioning.md#msrv`) is the newest stable when it was last
  set, checked by `just msrv`.
- **Toolchain components**, not pinned: `clippy`, `rustfmt` and
  `llvm-tools-preview` on the active toolchain (`just setup`); the MSRV
  toolchain (`just msrv`).
- **Gate tools**, pinned in `.moru/scripts/tools.txt` because their version
  decides a gate: `cargo-deny` and `cargo-semver-checks` as hash-checked
  binaries (`just setup`); `cargo-mutants` and `cargo-fuzz` built from
  crates.io with `--locked` (`just setup-source`). A gate recipe refuses
  its tool at a version other than the pin (`.moru/scripts/gate-tool.sh`).
- **Optional tools**, not installed by moru: `cargo-nextest` (`just test`
  falls back to `cargo test`), `cargo-llvm-cov` (`just coverage`),
  `cargo-machete` (`just deadcode`), and the other Linux target's Rust
  target, cross `gcc` and `qemu-user` (`just test-target <aarch64|x86_64>`:
  the tests on the named target, natively on that machine and under
  emulation on the other, for a crate that promises the same results on
  both during development; not a gate, its run recorded as evidence, a
  native one being the stronger).

## Code

- `just verify` builds and tests for the machine it runs on, and checks
  dependencies for both Linux targets (`code.md`), gnu and musl. It also tests
  each crate with its default features and, in a workspace of several crates,
  lints each alone, with default and with all features: a workspace build merges
  the features its crates ask for of a dependency, so a crate that uses one it
  does not ask for builds there and fails alone, as its users build it. Each
  such run builds its own set of features, so `target/` holds several builds of
  the same dependencies; a repository short of disk sets `incremental = false`
  and `debug = "line-tables-only"` under `[profile.dev]` in its root
  `Cargo.toml` (a one-time `just verify` gains nothing from the incremental
  cache).
- `unsafe` is forbidden workspace-wide (`unsafe_code = "forbid"`). Lifting
  it for one site is a maintainer decision
  (`README.md#maintainer-decisions`) and requires a design-doc entry, a
  `// SAFETY:` comment and a test. `forbid` cannot be lifted inside a
  repository, so the exception starts in moru: the shared level becomes
  `deny`, and the site carries `#[expect(unsafe_code, reason = "…")]`.
- No `unwrap` / `expect` / `panic!` / `todo!` in library code; failures are
  typed errors. Where the code around it makes failure impossible (a
  constant that always parses), an `expect` or `unreachable!` may stand
  under `#[expect(clippy::<lint>, reason = "…")]`, the reason saying what
  rules the failure out; a value from outside never does. Errors are
  hand-written enums implementing `std::error::Error` (no error-derive crates),
  and their `Display` is the message `code.md` asks for.
- **Integers** (`code.md`): arithmetic on external input uses `checked_*`
  and returns an error, or `saturating_*` / `wrapping_*`; an index or
  range from external input is read with `get`. The repository's own
  builds with the release profile (binaries, benchmarks) keep
  `overflow-checks = true` (`just verify`), so a missed overflow stops the
  program instead of wrapping; a library's callers build with their own
  profile, so for them the `checked_*` rule is what holds.
- **Clock arithmetic** is arithmetic too: `Instant` or `SystemTime` plus
  or minus a caller's `Duration` uses `checked_add` / `checked_sub`, and
  returns an error or saturates to a stated far deadline (`+` panics on
  overflow, e.g. with `Duration::MAX`).
- **Lossy casts are denied** by the shared lints: an `as` cast that can
  truncate, change sign, or lose precision. Between integers, use
  `try_from` and return the error. Into a float, use `from` where it is
  exact (`f64::from` takes up to 32-bit integers); otherwise, and from a
  float into an integer after checking the range, the site carries
  `#[expect(clippy::<lint>, reason = "…")]` saying why the result is
  correct.
- Configurable knobs (`code.md`): a `pub const DEFAULT_*` for the library
  default; no `Option` "use the default" sentinels.
- Public enums and structs with public fields are `#[non_exhaustive]` unless
  exhaustiveness is the point.
- No macro-generated APIs (`code.md`, *Explicit over clever*).
- Public items are documented through the `missing_docs` lint, and
  rustdoc's warnings (a broken intra-doc link among them) fail `just doc`,
  part of `just verify`. A private
  repository whose crates have no API outside it
  (`code.md`, *Applications*) may turn the lint off with `skip = docs`
  (`.moru/scripts/moru_conf.py`).
- Formatting and lints: `rustfmt` with the shared `rustfmt.toml` (stable
  options only) on every Rust file (`.moru/scripts/formats.sh`, `code.md`),
  and clippy with the shared `[workspace.lints]` block, inherited by every
  crate and never lowered (not in a crate, not through `rustflags`, not in a
  `clippy.toml`); warnings are errors, and so is a dependency no code uses
  (cargo's own lint; one kept for a feature of it or for some builds only is
  named in the code, `use <crate> as _;`). A repository
  may tighten them: more lints, at `deny` or `forbid`, outside the region,
  and a root `clippy.toml` with settings such as `disallowed-methods`
  (`check-moru.py` refuses an `allow-… = true` key, and a `.clippy.toml` or
  a `clippy.toml` elsewhere, which clippy would read in its place); clippy also
  reads it for the fuzz targets in `fuzz/`, which a `fuzz/clippy.toml` of their
  own replaces when they cannot meet it (`libfuzzer-sys` uses `std::fs`). The
  lints apply to every target, tests and benchmarks included, also a `[[test]]`
  that `just test` leaves out (`test = false`, such as live checks:
  `testing.md#live-checks`): a test returns `Result` or asserts, a benchmark
  that prints its results says so with
  `#![expect(clippy::print_stdout, reason = "…")]`, and each file under `tests/`
  and `benches/` starts with a `//!` doc (`missing_docs`). The fuzz targets in
  `fuzz/` are cargo-fuzz's own workspace, which the shared block does not reach:
  `just fmt` formats them and `just lint` checks them with clippy's own lints,
  warnings as errors (they assert and unwrap by design). Its `Cargo.lock` is
  committed and kept current: nothing else builds it, so a version raise leaves
  it behind until `just lint` says so.
- A lint is silenced with `#[expect(<lint>, reason = "…")]`, which fails
  once the lint no longer fires; `#[allow(<lint>, reason = "…")]` only
  where it fires in some builds and not others (a test helper module
  shared by several test targets, `cfg`-dependent code).

## Dependencies

- **Default features: zero external crates** (one exception below). Every
  external crate that can reach a shipped build (normal and build dependencies,
  any features, on Linux) is listed in `scripts/allowed-deps.txt`, with its
  reason in the repository's `docs/design/architecture.md`; adding one is a
  maintainer decision (`README.md#maintainer-decisions`). A crate that comes in
  only through an approved one needs no reason of its own: its line in
  `allowed-deps.txt`, added like any other, names that parent. `just deps`
  enforces the zero default and the list, and refuses a line whose crate no
  longer reaches a shipped build. A repository may turn the zero default off
  with `skip = deps-default` in its `moru.conf`, a maintainer decision
  (`README.md#maintainer-decisions`); the list still holds. In a public
  repository a test helper, and its own dependencies, are not shipped until a
  shipped crate of the workspace reaches it through normal or build
  dependencies (what counts as one: `check-deps.py`); a private repository has
  none, since every crate there is `publish = false`, so the dependencies of
  every crate are checked. `just deps` sees what the targets' default cfg
  values turn on, not a dependency under any other cfg (`check-deps.py`).
- External crates (`dependencies.md`) come only behind non-default
  features. The one exception is a crate of another moru member that the
  design doc names (`principles.md`, *Independent members*) and whose own
  default build pulls no external crate but such moru crates: its line
  says `default`
  (`moru-net  default`), and `just deps` fails if anything else external
  comes with it into the default build.
- A requirement states the lowest version the code works with, since a
  user's lockfile can resolve to it: `just min-versions` (a release gate)
  tests the workspace with each direct dependency at that version. A
  private repository whose crates have no users outside it turns the gate
  off with `skip = min-versions` (`.moru/scripts/moru_conf.py`).
- A change that spans this repository and another member's crates it
  uses is built against that member's working tree with
  `just dev-link <path>` (a cargo patch of its crates from crates.io or a
  git tag, in the ignored `.cargo/config.toml`) and `just dev-unlink`
  after. While a link is active, `just verify` and the `pre-push` hook
  fail, so nothing merges into `develop` against a link.
- While the moru libraries are developed together, before they are
  published, `develop` may depend on another member's local checkout by
  path, with the version it will use
  (`moru-net = { path = "../moru-net/crates/moru-net", version = "0.1.1" }`):
  `just verify` accepts a path into a repository that follows moru, with a
  warning, and refuses any other path and any git source on the machine
  (`file://`). It is never pushed or published: the dependent switches to
  the released version before `develop` is pushed, and the `pre-push`
  hook, `just publish-dry` and `just publish` refuse it (`check-paths.py`,
  `check-lock.py --push`).
  The checkout depended on stays on a clean `develop` in its main tree
  (or, for a release or deploy, at its tag, as below), since the dependent
  builds whatever is there; its feature branches are
  worked on in worktrees (`versioning.md#branches`).
  A public repository's release needs that version on crates.io, and
  `just audit` refuses the path (`check-lock.py --release`). A private
  repository may release and deploy with it when the checkout is clean
  and exactly at its annotated release tag `v<version>`, the version
  `Cargo.lock` names, which `just audit` checks; that release of the other
  repository then counts as deployed with it
  (`releasing.md#distribution`). When the other member raises its version
  for a breaking change, the dependent's builds fail until it raises the
  `version` it asks for, together with the code that follows the change. While
  both are before 1.0, `develop` may also depend on the other member's
  pushed release tag
  (`git = "https://github.com/<owner>/moru-<area>"`, `tag = "v<x.y.z>"`);
  a release still needs that version on crates.io, since `just audit`
  refuses git sources.
- A repository that commits
  its own root `.cargo/config.toml` (git ignores it: `git add -f`) cannot
  use `just dev-link`.
- A crate a benchmark compares against is a dev-dependency pinned
  `=x.y.z`, so recorded results stay comparable.
- `cargo deny` (`just audit`, before a release) checks licenses,
  advisories, duplicate versions and sources against the shared
  `moru:deny` region of `deny.toml`. Outside the region a repository adds
  only the duplicate-version skips its own dependencies need and advisory
  ignores (forms in the region's header); an advisory ignore is a
  maintainer decision (`README.md#maintainer-decisions`), and so is any
  other exception, which is made in moru. A private repository may also
  allow a license the region does not, for one crate at a time
  (`[[licenses.exceptions]]`: `crate` and `allow`, its reason on a comment
  line right above, since cargo-deny takes no `reason` key there); each
  exception is a maintainer decision of its own, whatever brings the
  crate (a test-only dependency included, since cargo-deny reads
  dev-dependencies too). The shared allow-list stays as it is, for every
  repository.

## Testing

- Every parser has fuzz targets (`just fuzz <target>`, or every one with
  `just fuzz-all`; a crash found is re-run with
  `just fuzz-repro <target> <artifact>`). They run on stable
  without a sanitizer (`cargo fuzz run --sanitizer none`): with `unsafe`
  forbidden, a sanitizer would look only at dependencies and `std`;
  panics, overflows and hangs are still found.
- Mutation testing (`just mutants`) is a release gate: no surviving mutants,
  except those excluded in `.cargo/mutants.toml` with a comment giving the
  reason — for an equivalent mutant (one no input can tell apart, e.g. `|` → `^`
  on operands that share no set bit), why it is equivalent, rather than a
  contrived test; or, as a maintainer decision
  (`README.md#maintainer-decisions`), for one in code that only talks to a real
  service, the live check that covers it (`testing.md#live-checks`). A pattern
  for a mutant whose name ends in its function ends with `$` (`in ln$`, or it
  matches `ln_1p` too), and a pattern leaves the line and column open
  (`\d+:\d+`) where every mutant it then matches is excluded for the same
  reason; otherwise it gives them, and is checked again (`cargo mutants --list`)
  whenever the file changes, since an edit can move another mutant to that
  place. A mutant that differs only exactly at a rounding tolerance (`>` → `>=`
  on a float margin) is not excluded: the comparison is rewritten so that no
  such mutant is left. A mutant that makes a test hang until cargo-mutants stops
  it (a timeout) is caught: the tests did not pass, so a timeout alone does not
  fail `just mutants`. A private repository whose machine cannot take the
  gate's many builds (one shared with a service it must not disturb) turns it
  off with `skip = mutants` (`.moru/scripts/moru_conf.py`): `just
  verify-release` leaves it out, and `just mutants` still runs where asked: a
  review's run (`versioning.md#review`) is made on a machine that can take it.
- In code `just mutants` mutates (libraries and binaries, not tests or
  benchmarks), a constant is written as one literal with its meaning in a
  comment (`946_080_000 // 30 years in seconds`), not as a product such as
  `86_400 * 365 * 30`: each operator in it leaves a mutant no test can
  catch. A value derived from named constants
  (`MAX_PAYLOAD - HEADER_LEN`) states a relation and stays as written. In
  tests and benchmarks a product may stay.
- Each benchmark (`testing.md#benchmarks`) is a `[[bench]]` target in
  `crates/<crate>/benches/` with `harness = false`: a `main` that times the
  cases with `std` only (`std::time::Instant`, `std::hint::black_box`), so
  a benchmark adds no framework dependency tree. It runs with `just bench`
  (one target: `just bench --bench <name>`).
