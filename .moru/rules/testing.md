# Testing

Rules for tests in any language; the language rules add the tools
(`rust.md#testing`, `python.md`).

- Library tests are **offline and deterministic** once the tools and
  caches `just setup` installs are in place: no network, no wall clock,
  no filesystem outside a test's own temp dir. A server the test itself
  starts on the loopback address is not the network. A timeout that bounds a
  test, so a hang fails it, is not a dependence on the wall clock.
- Correctness comes from independent references: published test vectors
  (RFC, NIST, papers, standards), closed forms, or agreement between two
  methods within a stated tolerance.
- **Every reference value cites its source** (document, section, table or
  URL) next to the value. A value produced by the implementation under test,
  or written from memory, is not a reference. Such a value may still pin
  determinism or guard a regression (the same bits on every run and
  target), labelled so next to it; it never checks correctness.
- A message example printed in a vendor's official API documentation is a
  reference, cited by URL, section and the date it was read (vendor
  documents change). An example that contradicts the specification text
  of the same documentation is not one: the conflict is recorded where
  the code handles it. Edge cases still use made-up values.
- A generated reference file is committed together with the script that
  produced it (`python.md#scripts`).
- Every Rust parser has fuzz targets (`rust.md#testing`).
- A test helper or fuzz harness that calls library code in a loop asserts
  progress on every iteration (e.g. input consumed > 0), so a bug or a
  mutant that stops progress fails the test instead of looping until it
  exhausts memory or time.
- No mocks of remote services and no recorded third-party payloads. Behaviour
  against real services is verified live, in the repository that talks to
  them (*Live checks*).
- **No trivial tests.** Every test must be able to fail for a plausible bug.
  Judge a test by what it catches, not by coverage. Not worth a test:
  getters / setters / constructors that only store values, derived trait
  impls (`Debug`, `Clone`, `PartialEq`), re-asserting a constant or the
  type system, and checking that code calls what it obviously calls.
- Worth a test: behaviour against a reference (vector, closed form, second
  method), boundaries and edge cases (zero, empty, maximum, overflow,
  rounding ties, malformed input), error paths callers rely on, invariants
  (round-trips, monotonicity, symmetry, put–call parity), and every fixed
  bug (a regression test that fails without the fix).
- Scripts and hooks are tested like library code (in moru: `tests/`, in
  the tiers of *Two tiers*).
- **A check is not weakened to get a pass.** When a change fails a check,
  the change is fixed. A contract, assertion, reference value, tolerance,
  performance budget or lint is loosened, or an exclusion added, only
  because the requirement changed, the check was wrong, or a rule allows
  that exception (a mutant excluded as `rust.md#testing` allows), with the
  reason beside it or in `docs/design/`. Where the maintainer decides
  (`README.md#maintainer-decisions`), a reason is not enough. A value that only
  pins the implementation's output is updated when the change means to alter
  that output. A check that cannot be met is reported as failing, with what
  fails and why, and the change is not merged.
- A test or fuzz target is removed only when what it checks is gone or it no
  longer protects anything; then it is deleted rather than kept for the
  count. The removal needs no note in the repository; review checks it.
- Names: a test function is `test_<unit>_<scenario>`; a case of a script
  test is named by a sentence saying what it shows.
- **Two tiers.** `just verify` is the gate for "done": every change
  passes it, in development and in review (a change to documents only: once,
  `versioning.md#review`), so it holds only checks fast
  and offline enough to run on every change. The others run before a
  release, in the release procedure's first step
  (`releasing.md#release-procedure`): in Rust the release gates
  (`just audit`, which needs the network, `just msrv`, `just min-versions`,
  in a public repository `just semver`, which asks crates.io and passes before
  the first publish, and `just mutants`), which `just verify-release` runs
  after `just verify`;
  in moru the tests of `tests/release/`, run the same way. A change to code that
  only a release-tier check covers is also checked by it before it merges,
  by its author and by its reviewer. A release runs each gate in full,
  whatever was run in review on part of the code. What no gate runs is run by
  the author when the change touches it, before it merges: `just live` for a
  change to a live check or to the code it alone covers, and the parser's fuzz
  targets for a bounded time for a change to a parser. A service that cannot
  be reached is reported, and does not block the change.

## What a pass shows

`just verify` passing means that its checks found nothing wrong in the cases
they try, on the machine it ran on. A review or report that cites a pass
claims no more than that from it.

- **Not shown**, and so looked at in review: that the contracts and
  reference values are the right ones, that the tests would catch a
  plausible bug, that documents and comments are true, and that the code is
  simple.
- **Checked before a release**: what the release tier covers (*Two tiers*).
- **Checked only when someone runs it**, by no gate: real services (*Live
  checks*), performance budgets (*Benchmarks*) and, in Rust, fuzzing
  (`just fuzz`) and the tests on the other Linux target
  (`just test-target`). In a repository without Rust, no shared recipe runs
  anything on the other target.
- **Trusted, not checked**: the compiler or interpreter, its standard
  library, the external tools the checks run, the external packages' own
  code, the operating system and the hardware.

## Live checks

A repository that talks to an outside service checks its code against the
real service with `just live`, which runs the repository's `live-local`
recipe, and fails in a repository without one.

- They are never run by `just verify` or a release gate (in Rust,
  `just lint` still checks their code), and may use the network, which no
  other test of the repository does. Each runs through
  `.moru/scripts/guard.sh` inside `live-local`, as the tests of
  `verify-local` do (`dependencies.md#machine-resources`).
- By default they call public, read-only endpoints. A check that needs
  credentials reads them from the environment of the recipe in its test
  binary, never in library code (`security.md`); without them it reports
  `skip` with the reason. A check that places an order or changes an
  account runs only when `docs/rules.md` names it and the account it uses.
- Each check prints one JSON object on a line: `check` (its name),
  `result` (`pass`, `fail` or `skip`), `expected`, `actual`; never a
  secret. `live-local` exits non-zero when any check fails, so `just live`
  fails too.
- What a live check sees is not committed as a test fixture (*No mocks
  of remote services and no recorded third-party payloads*).

## Benchmarks

A benchmark checks a performance budget (`principles.md`).

- The form of a benchmark is in the language rules (`rust.md#testing`).
- The budget per case, with its reason and the benchmark target that
  checks it, is a design decision: it lives in
  `docs/design/architecture.md` and is edited there when it changes.
- A change that adds or changes a benchmark records its measurement next
  to the budget in `architecture.md`, in place of the earlier one: what
  each case measures, and when another crate is compared, how that
  crate's work differs in scope and why it was chosen
  (`rust.md#dependencies`); the environment (CPU, OS, toolchain and
  profile, sample count and statistic, date); and a results table against
  the budget.
