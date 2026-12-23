# Documentation

The reader of every document and comment is a Claude Code session
(`README.md#how-these-rules-are-written`) working in the repository with
**no prior context**. Each states only what
the code, tests and checks cannot: requirements, reasons and rejected
alternatives, constraints from outside (specifications, vendor quirks,
budgets), maintainer decisions, and where things are. A public
repository's `README.md` and its API documentation also serve the
library's users: they keep what a user needs to decide to use it and to
call it correctly.

## Principles

- **Self-contained.** A document makes sense on its own. No "as discussed",
  "see above" or references to conversations; link to the exact file and
  section instead (`docs/design/architecture.md#tls-requirements`).
- **One fact, one place.** Each fact has a single canonical location; other
  places link to it. Duplicated text drifts, and a reader cannot tell which
  copy is right.
- **What, why and where; not how.** A document states what is required,
  why, and where it is done. How a script or function does it (flags,
  limits, exceptions, messages) is the code's, written once beside it
  (its header or comments), and documents point there.
- **Changes update every statement.** A change that alters behaviour updates, in
  the same change, every place that states it — documents, comments, error
  messages, the changelog; the author searches the repository for the old
  statement. A changelog entry says what changed and does not repeat values or
  bounds documented elsewhere; a change to the description or *Scope* has one
  too, except before the first release (`versioning.md#version-numbers`). A
  path or a `<file>.md#<anchor>` that a document or a script's comment names
  exists, unless it is another project's (*Evidence*), or, outside a
  link, a path the repository's own `.gitignore` files ignore, judged by
  them alone (a machine-local one, such as `.local/`: `security.md`),
  or it is named in the backlog or a plan (*Repository documents*), which
  name the files their work will create (an anchor on a file that exists
  is still checked), or in a page not written for the repository
  (`-moru-width`: `style.md#formats`): `just verify`
  fails on one that does not (`.moru/scripts/check-refs.py`, which says what
  it reads; what a repository names but does not hold on purpose is listed in
  `scripts/ref-exceptions.txt`, each with its reason).
- **One term, one meaning.** Use the same word for the same concept
  everywhere; domain terms follow `docs/design/terminology.md`.
- **Dense.** Information only: no preamble, filler, marketing, narrative
  or slogans, and no explanation or example that restates the code (the
  doctests of *API documentation* are code). State what is, not how it
  came to be.

## Evidence

A claim that a decision rests on — a finding, a cause, that something
works, is done or is safe, how a tool or outside system behaves — says how
it is known, in parentheses after it:

- **(Verified: …)** observed directly: the command and its result,
  `file:line` or the test; the tool version and date where behaviour can
  change.
- **(Inferred: …)** concluded, not checked; names the evidence.
- **(Unverified: …)** from documentation, memory, an earlier record or
  another's report without rechecking; names the source.

A file of another project is cited as `<project>:<path>`, with the
project's crate or repository name (`rustls:src/lib.rs:12`); such a
reference is not checked.

An observation and the conclusion drawn from it are separate claims. A
summary never upgrades a label; what is built on an unchecked claim
carries its label until it is checked; a wrong claim is corrected where it
was made. Labels are required in review reports (`versioning.md#review`)
and in records that outlive the change: claims in `docs/design/` and plans
about tools, versions and outside systems, with the date (an older record
when next edited). A recommendation or an intended step is not a claim.

## API documentation

- Every public item (`///`, `//!` comments) states its contract
  (an application: `code.md`, *Applications*). Use these
  headed sections when they apply, in this order: a one-line summary, then
  `# Errors`, `# Invariants`, `# Units`, `# Complexity`,
  `# Cancel safety`, `# Examples`. A reader should find a fact by where it
  must be.
- Examples are doctests: they compile and run, so documentation cannot drift
  from the code.
- The crate root (`lib.rs`) carries an **API map**: a table of modules with
  one line each and the entry point to start from.

## Repository documents

- `README.md`: the shape is defined in `style.md`. No roadmap: plans live
  in `docs/plans/backlog.md`. A change that implements or removes what
  the repository offers updates the list of *Scope* in the same
  change; work outside the repository's description or in what *Scope*
  puts out of scope, and removing what an item of *Scope* offers or adding
  to what is out of scope, change the public scope
  (`README.md#maintainer-decisions`).
- `llms.txt` at the root of a public repository: a compact map for
  automated readers (format: <https://llmstxt.org>; shape in `style.md`),
  updated whenever the public API or the document layout changes.
- `docs/design/`: decisions with their reasons; a changed decision is edited
  in place in the same change that implements it.
- `docs/plans/backlog.md`: every item states its **acceptance criteria** —
  the observable result that makes it done (tests, vectors, a version
  ready to release); an item that needs the maintainer starts with
  **Maintainer:**. The backlog lists open work only: the change that
  finishes an item removes it. Larger items, and work a later session
  resumes, get a plan in `docs/plans/active/<slug>.md` on its feature
  branch: goal, acceptance criteria, decisions, next step. A plan ends at
  work merged into `develop`, and the change that finishes it deletes it:
  its decisions are in `docs/design/` and its changes in `CHANGELOG.md` by
  then. Neither the backlog nor a plan lists a release, push or
  distribution: each starts only from the maintainer's own request
  (`README.md#maintainer-decisions`).
- **Work a later session resumes** is recorded in its plan, not in a
  session's own memory, which is lost with the session, nor in `.local/`,
  which no other worktree or clone has.
- **A session resuming work** reads the plan, runs `just verify` on the
  branch, and continues from the plan's next step; it checks another
  session's report against the repository before relying on it.
