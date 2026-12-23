# Code

Rules for code in any language. The language rules add to them: `rust.md`
(Rust) and `python.md` (Python).

- **Linux only** (x86_64, aarch64); supporting another platform is a
  maintainer decision (`README.md#maintainer-decisions`).
- **Integers never fail silently.** Arithmetic on values that come from
  external input is checked and returns an error, or saturates or wraps
  where that is the specified behaviour, cited in a comment; an index or
  range that comes from external input is checked before it is used.
- **Concurrency.** No lock is held across an `await` or a call into
  caller-supplied code; nested locks are always taken in one order, written
  next to the locks. A public async function states whether it is
  cancel-safe: whether cancelling it before completion loses data or leaves
  the value unusable (`documentation.md#api-documentation`).
- No magic numbers or strings: wire values, thresholds and defaults are
  named constants or enums; one literal in one place.
- Configurable knobs are passed directly as values, with a named constant
  (`DEFAULT_*`) for the library default; no "use the default" sentinels,
  no builder just to set defaults. Prefer a small enum over a boolean for
  two-way choices.
- **Library purity:** no reading `$HOME`, environment variables or global
  config; no writing outside paths the caller supplies; no printing.
- Every public item is documented (`documentation.md#api-documentation`;
  exceptions: *Applications* below and, in Rust, `rust.md#code`).
- **Applications.** A private repository whose code nothing outside it uses (a
  service, a tool), and which says so in its `docs/rules.md`, is no library.
  There a public item is documented where its contract is not plain from its
  name and types; an async function states its cancel safety where cancelling it
  loses data or leaves an outcome unknown; and the program may print, write its
  own files and read its settings and credentials from the environment or files,
  once, at startup, at the edge (`principles.md`). In Rust the print lints stay
  on: a program's output code carries the `#[expect]` (`rust.md#code`).
  Credentials stay redacted and are never logged (`security.md`).
- Inline comments explain **why**, never **what**: a decision or
  constraint the code cannot show (a rejected alternative, a spec or vendor
  quirk, a performance trade-off, a non-obvious invariant, a deliberate
  deviation from a rule). Code that needs a "what" comment is renamed or
  restructured instead. A comment that relies on an external fact cites it
  (`// RFC 6455 §5.5.1`) or links the design decision
  (`// docs/design/architecture.md#tls-requirements`). Comments change with
  the code (`documentation.md#principles`).
- **Predictable structure.** One concept per file; consistent naming; one
  way to do a thing. A source file stays within **500 lines** so it can be
  read and changed as a whole (`just verify` checks the `.rs`, `.py` and
  `.sh` files, unless `skip = size`; a script without such an extension, in
  review). `scripts/size-exceptions.txt` lists the files
  that may be longer, each with a `# reason`: generated data, and a Python or
  shell file that splitting would make harder to follow or that is still to be
  split (then the backlog has the item).
- **Explicit over clever.** No generated APIs, implicit conversions or
  tricks a reader must decode; public signatures spell out their types.
- **No copy and paste.** Logic needed in more than one place lives in one
  function, module or shared script, and each place calls it, so a fix
  lands once. Copies stay apart only when they encode different facts that
  will change independently (e.g. two unrelated wire formats that happen to
  match today); a comment at each copy says why. A shared abstraction takes
  no flags or modes whose only purpose is to tell its callers apart; when
  callers need that, the copies are kept apart instead.
- **Actionable errors.** An error and its message say what failed, the
  expected and actual values where known, and what the caller can do.
- **Every file is formatted and linted by a tool**, checked by `just verify`
  and applied by `just fmt`: each language with the tools its rules name,
  shell scripts with `shfmt` and `shellcheck`, the whitespace of every text
  file, and the line width of Markdown and `llms.txt` with `rumdl`, all but
  Rust's lints in `.moru/scripts/formats.sh` (the files each tool gets, its
  version and flags: the script). A file whose bytes must stay
  exact is marked `-text` in a `.gitattributes` and is skipped (a Rust
  module also needs `#[rustfmt::skip]` on its `mod` item, which rustfmt
  otherwise follows: the script's header); a tool's own exclude setting
  exempts no file.
- **Recipes stay short.** No tool formats or lints the body of a `just`
  recipe, so a body longer than a few lines lives in a script (moru's
  shared recipes: under `.moru/scripts/`), which `formats.sh` formats and
  lints, and the recipe calls it. Every repository's `just verify` checks
  the shebang and `[script]` recipes of its justfile, with the files it
  imports and its modules (`.moru/scripts/moru_recipes.py`, which holds
  the limit); a recipe of plain command lines is checked in review.
