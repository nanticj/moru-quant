# Architecture

Decisions and their reasons. Change a decision by editing it here in the same
change that implements it.

## Priorities

Correctness and security, performance, minimal external dependencies, in
that order (`.moru/rules/principles.md`). Here, correctness means results are
checked against independent references (see *Verification*).

## Dependency policy

**No crates outside the moru family, permanently, under every feature
set.** The one crate from outside this workspace is **moru-types**, a moru
member named here as `.moru/rules/principles.md` (*Independent members*)
requires: the civil date (`moru_types::time::Date`, its decisions in
`moru-types:docs/design/architecture.md`) is a value the moru libraries
share, so one type crosses between them instead of a copy in each. It
comes only with the `pricing` feature, which holds the Tier V modules that
use it; the default build has no crate from outside this workspace.
moru-types itself depends on no crate (Verified: its `Cargo.lock` entry
lists no dependencies, moru-types 0.1.0, 2026-12-24).

`scripts/allowed-deps.txt` lists only `moru-types  default`. `just deps`
rejects any external crate in the default build but moru-types and any
crate not on that list; the repository's `verify-local` recipe (in
`just verify`) rejects any other line in the list and any crate from
outside the workspace but moru-types, dev-dependencies included.

Pricing code has no security boundary and no I/O, so nothing here is safer
outsourced: special functions, linear algebra, RNG and differentiation are
well specified and verifiable against published values. Owning them also
gives full control over accuracy, determinism and performance.

Interop (`serde` for product / market definitions) and bindings to other
languages are outside this repository's scope, so the dependency rule
holds for everything in this workspace.

## Requirements

The layout serves these requirements; decisions cite them by number where
one applies.

| # | Requirement |
|---|---|
| R1 | Low-latency scalar kernels: no dates, no allocation, `f64` in and out (streaming implied volatility, hedge deltas) |
| R2 | First- and second-order Greeks with one documented unit convention |
| R3 | Forward prices, implied cost of carry, implied volatility to near machine precision |
| R4 | Calendars, business-day and day-count conventions, and separate clocks for discounting and for variance (trading-day variance time) |
| R5 | Curves, multi-curve discounting and projection, rate products as compositions of legs |
| R6 | One product definition priced by every applicable method (analytic, FDM, Monte Carlo), so methods cross-check each other |
| R7 | Determinism: the same inputs (a seed included) give bit-identical results on every run, build, thread count and supported target |
| R8 | Products and models outside this crate plug into its engines without changing it |
| R9 | Batch forms over slices for callers that evaluate a kernel in bulk, without per-element overhead |
| R10 | A streaming indicator gives the same bits as its slice form over the same observations, and its state can be read out and rebuilt exactly |

## Related work

The layout borrows from published libraries and texts, and avoids patterns
that conflict with the rules here. Each row summarizes its source
(Unverified: from the source's public documentation and text, read
2026-11-30; not rechecked).

| Source | Adopted | Not adopted |
|---|---|---|
| QuantLib | Separation of instrument and pricing method; term-structure concepts; the catalogue of calendar, business-day and day-count conventions | Observer / handle graph of mutable objects; global evaluation date (`Settings`); deep inheritance |
| OpenGamma Strata | Immutable values; a product *resolved* against reference data before pricing; stateless pricers `f(resolved product, market)`; point sensitivities mapped to curve-parameter sensitivities | Large builder and meta-bean framework |
| A. Savine, *Modern Computational Finance* (Wiley, 2018) | Product supplies a timeline and payoff, model generates scenarios on it, one generic simulation engine; deterministic parallel simulation | Scripting language for products (a second language to verify) |
| Open Source Risk Engine | Configuration of product, model and method kept apart | XML configuration and scripted trades (a downstream concern) |
| TensorFlow Quant Finance, JAX-based libraries | APIs shaped for a batch dimension | Framework tensor types in signatures |
| P. Jäckel, *Let's Be Rational* (Wilmott, 2015) | Implied volatility to machine precision; explicit no-arbitrage domain | — |

## Crate layout

One published crate, `moru-quant`, in two tiers gated by features; Tier K
and, of Tier V, `time`, `market`, `product`, `engine`, `model` and `risk`
exist (what each holds is in the crate's API map). A part moves into its
own crate only when it needs an independent version or compile time
measurably hurts users. Neither holds, so the crate stays one. Splitting
later is backward compatible (`pub use` re-exports); merging is not.

| Feature | Enables |
|---|---|
| *(default)* | Tier K: `math`, `analytic`, `estimate`, `stats`, `validate`, `stream` |
| `pricing` | Tier V: `time`, `market`, `product`, `model`, `engine`, `risk` |

The planned `rates` feature (short-rate models and LMM, implying `pricing`)
and the planned `calibrate` module (under `pricing`) do not exist yet.

### Tier K — kernels

Closed-form and estimation functions in model units: time in years, rates
and volatilities as annual decimals (an estimate from per-period prices is
per period until annualized), amounts in one unnamed currency; `stats`
works per sampling period and `stream` in the caller's time unit
(*Statistics*, *Streaming indicators*). No
dates, no allocation on the pricing path, inputs validated once in a
constructor (R1). Tier K is the first part of the API to stabilize. The
table lists the planned contents; what exists is in the crate's API map
(`crates/moru-quant/src/lib.rs`).

| Module | Contents |
|---|---|
| `math` | Deterministic `exp`, `ln`, `ln_1p`, `exp_m1` (*Determinism*), normal PDF / CDF / inverse, interpolation, tridiagonal and banded solvers, optimization (Levenberg–Marquardt), Philox PRNG and normal sampling, Sobol sequences |
| `analytic` | Generalized BSM with cost of carry `b`: price, Greeks, implied volatility and cash-or-nothing and asset-or-nothing digitals (`bsm`); forward price and implied carry (`forward`); closed forms for barrier and Asian options, each a module with the same shape as `bsm` |
| `estimate` | Volatility estimators over price series: close-to-close, range-based (Parkinson, Garman–Klass, Rogers–Satchell, Yang–Zhang); per-period results, annualized by an explicit basis |
| `stats` | Statistics of return series: moments, Sharpe, probabilistic and deflated Sharpe ratios, drawdown, Sortino, Calmar, hit rate; sample and EWMA covariance and correlation, Ledoit–Wolf shrinkage, historical and Cornish–Fisher value at risk and expected shortfall, inverse-volatility, equal-risk-contribution and hierarchical-risk-parity weights, volatility-targeting leverage |
| `validate` | Backtest validation: walk-forward and purged k-fold splits, probability of backtest overfitting (CSCV), block bootstrap, Reality Check and Hansen's SPA test, multiple-testing corrections (Benjamini–Hochberg, Holm), minimum backtest length (*Statistics*) |
| `stream` | Streaming indicators updated one observation at a time, each with a slice form (*Streaming indicators*) |

### Tier V — valuation

The table lists the planned contents; what exists is in the crate's API map
(`crates/moru-quant/src/lib.rs`).

| Module | Contents |
|---|---|
| `time` | Calendars (caller-supplied holidays, built-in weekend rules), business-day and day-count conventions, periods, schedules, model clocks, over the civil dates of moru-types (*Dependency policy*) |
| `market` | Immutable market snapshot: valuation date, spots, discount and projection curves with bootstrapping, volatility surfaces (flat, term, strike × time, local volatility), dividends, fixings |
| `product` | Product terms (dates, conventions, payoff parameters) and their resolution into `Resolved` products: vanilla, forward, digital, barrier, Asian, step-down autocallable, cliquet, American, convertible; rate legs and their compositions (bond, FRN, swaps, FX forwards) |
| `model` | Dynamics and parameters: GBM (1–3 assets); `rates`: Hull–White 1F, G2++, CIR, JCIR, LMM |
| `engine` | Numerical methods: analytic adaptor over Tier K, FDM (Crank–Nicolson, ADI), Monte Carlo (pseudo-random and Sobol) |
| `risk` | Greek requests and results, bump sizes, unit conventions, curve-parameter sensitivities, spot × volatility scenarios |
| `calibrate` | Model parameters fitted to market instruments |

### Dates and business days

Dates are `moru_types::time::Date` (*Dependency policy*): a day number counted
from 1970-01-01 in years 1–9999 of the proleptic Gregorian calendar, whose
decisions are in `moru-types:docs/design/architecture.md`. This repository
keeps what is about business days. A `time::Calendar` holds only a weekend rule
and the caller's holidays: exchange calendars are data that changes by
announcement and belongs to the caller. Its operations never walk day by day.
They take the difference of a prefix count (weekdays by a closed form, holidays
by binary search), and a step of `n` business days is a binary search over that
count, so a long closed run or a large `n` costs `O(log(days) · log h)` and a
result past 9999-12-31 is an error, not a long loop.

The day counts are Actual/365 (Fixed) and Business/252, and no business-day
convention (following, modified following and the like) is implemented. Those
conventions and the other day counts are defined by the ISDA 2006 Definitions
(§4.12, §4.16) and wait for a primary source to test them against: none has
been read (Verified: isda.org refused the 1998 Actual/Actual memo and the 2008
30/360 note with HTTP 403, 2026-12-14; the 2006 Definitions are not public).

Dependency direction: `math` ← `analytic` / `estimate` / `stats` / `stream`
← `validate`; `analytic` / `estimate` ← `time` ← `market`
← `product` ← `model` ← `engine` ← `risk` ← `calibrate`. Lower modules never
import higher ones, except that `product` implements the engine traits
(`engine::GridProduct`); Tier K never imports Tier V.

## Valuation design

### Immutable values, explicit valuation date

Every value is validated when constructed and never mutated. The valuation
date is a field of the market snapshot, passed explicitly; there is no
global evaluation date and no observer graph. Pricing is a pure function of
its arguments, which makes it testable and safe to run in parallel.

### Products are resolved before pricing

A `Product` carries contract terms in dates and conventions. Resolving it
against calendars and the valuation date gives a `Resolved` product: event
times, fixed cash flows and observation schedules (Strata's *resolved trade*;
Unverified: *Related work*). Engines see only resolved products and never handle
dates, so date logic and numerical logic are tested separately.

Resolution produces two clocks (R4): **discount time**, the year fraction of
the snapshot's discount clock, and **variance time**, the time over which
volatility accrues (calendar time with `Clocks::single`, or Business/252
over a caller-supplied calendar). Engines take both, so a trading-day
variance clock needs no engine change.

Tier K kernels take a single time. The analytic adaptor maps the two clocks
onto it without changing the kernel: it passes the discount time `T_d` and
the effective volatility `σ·√(T_v / T_d)`, which gives the same total
variance `σ²·T_v` (`engine::analytic::price`). It prices only: Greeks
through it, vega and theta converted back to the caller's volatility and
clocks by the chain rule, belong in `risk` with the quoting conventions
(*Greeks*), and `risk` offers neither. A variance time of zero with a
positive discount time (a weekend under a trading-day clock) gives
volatility zero, the discounted intrinsic value on the forward, which
`bsm` accepts.

### Market and model are separate

The market snapshot holds observables. A model holds dynamics and
parameters and is built from the market (`Gbm` borrows the snapshot's
spot, curves and flat volatility rather than copying them).
Calibration is a function from market and instruments to model parameters.
Swapping a model never changes the market representation.

### Engines price products through small traits

A resolved product exposes its event times, the rule applied at each event
(observation, barrier, early redemption, coupon, exercise) and its terminal
payoff, through public traits: one for backward induction on a grid
(FDM), and, planned with the Monte Carlo engine, one for forward
evaluation on a path. Each product implements the traits for the engines
that apply to it (R6).

The traits are public and small, so a product defined in another crate
prices on these engines without changes here (R8). A model from another
crate does not: `engine::fdm::price` takes its one model, `model::Gbm`, by
type (*Open questions*). Products are
concrete types, not a scripting language: each is read and verified as
ordinary code.

The grid trait is `engine::GridProduct` (*Finite differences*): its
events as (discount, variance) time pairs, the terminal payoff, and the
rule at each earlier event, by default none.

Each (product, engine) pair is a typed function. A single convenience entry
point over an enum of products may follow once several pairs exist; it adds
no capability.

### Greeks

Greeks are returned as plain derivatives in model units: `∂V/∂S`, `∂V/∂σ` per
unit volatility, theta as `−∂V/∂T` per year of elapsed time, rho per unit rate
with the cost of carry held fixed (and a separate carry rho). Market quoting
conventions (per 1 %, per day, per basis point) belong to explicit
conversions in `risk`, the single place to define them (R2); it has none,
so every Greek is in model units.

Method by availability: closed form where one exists, the only one
implemented; planned, FDM delta, gamma and theta read off the grid, Monte
Carlo pathwise or likelihood-ratio estimators, and bump-and-reprice
otherwise, with named bump sizes and common
random numbers. Curve risk is computed per curve point and mapped to
curve-parameter sensitivities (Strata's point and parameter sensitivities;
Unverified: *Related work*).

Kernels use `f64`, not a generic number type, so automatic differentiation
is not available through them. Forward-mode AD may be added locally to the
Monte Carlo engine and calibration (see *Open questions*).

### Errors

One crate-wide `Error` enum (`#[non_exhaustive]`). Inputs are validated in
constructors (`Inputs::new`, curve constructors, product resolution);
engines then return only what those cannot settle alone: a snapshot other
than the one a product was resolved against, a time past a curve's last
node, curve rates outside the `bsm` domain, and numerical failures (no
convergence, a grid too coarse). Implied volatility distinguishes a price
outside the
no-arbitrage range, an option without time value and non-convergence.

## Language design

The design uses what Rust checks at compile time, so whole classes of
pricing bugs cannot be written, and what it makes free at run time, so the
safe form is also the fast one.

- **Validated types at the boundary.** A constructor that checks inputs
  returns a type whose fields are private (`bsm::Inputs`, curves, resolved
  products); holding the value is proof that it is valid, so kernels skip
  re-checks without trusting the caller.
- **Distinct types for quantities that must not mix.** Tier V uses newtypes
  where a mix-up compiles silently with `f64`: `Date` vs. year fraction,
  discount time vs. variance time. The discount and dividend curves share a
  type and are told apart by the field names of `SnapshotParameters`.
  Tier K keeps plain `f64` model units behind validated input structs, so
  latency-sensitive callers pay no conversion.
- **Exhaustive matching.** Option types and conventions, and any later barrier
  direction or exercise style, are enums; adding a variant inside the crate
  makes every unhandled `match` a compile error. Public enums are
  `#[non_exhaustive]` for compatibility unless exhaustiveness is the point
  (`analytic::OptionType`: an option is a call or a put); matches inside the
  crate stay exhaustive.
- **Static dispatch on the hot path.** Engines are generic over the product
  trait (`fn price<P: GridProduct>`), monomorphized per product,
  so the event rules inline into the grid or path loop. Trait objects
  appear only at a convenience entry point, never inside a loop.
- **Dimension in the type.** Planned: multi-asset models and grids carry the
  asset count as a const generic (arrays `[f64; N]`), so 1–3 asset engines
  share one implementation, keep state on the stack and reject a dimension
  mismatch at compile time. The one model, `model::Gbm`, has a single
  asset and no such parameter.
- **Caller-owned workspaces.** FDM grids (and, when they exist, Monte Carlo path
  buffers) live in a workspace value the caller creates once and reuses;
  repeated pricing allocates nothing, and the borrow checker rules out a buffer
  shared between two concurrent prices.
- **Data-race freedom.** Market snapshots, models and resolved products are
  immutable and `Send + Sync`; a parallel engine can borrow them from
  `std::thread::scope` without locks or reference counting, and the
  compiler rejects shared mutable state.
- **Typed failure.** Every fallible function returns `Result<_, Error>`;
  `#[must_use]` on results and prices keeps a computed value from being
  dropped unnoticed. No `NaN` is returned as a failure signal.

## Numerical conventions

- `f64` everywhere, including historical volatility; no decimal type. A
  caller that holds amounts as decimals converts them to `f64` at its own
  boundary. No fast-math; no exact float comparison.
- Root finders stop on a tolerance in the **solved parameter** (volatility,
  rate), not in the price residual: where the price is insensitive to the
  parameter, a residual test accepts a wrong root.
- Monte Carlo: counter-based Philox streams (Salmon et al., *Parallel random
  numbers: as easy as 1, 2, 3*, SC 2011), whose output depends only on a key
  and a counter (Verified: `math::random` matches the known answers of the
  reference implementation, Random123, `tests/random.rs`, 2026-12-13), so
  path `i` draws from a stream determined by `(seed, i)`. A stream puts its
  id in the high half of the counter and the block number in the low
  half, keyed by the seed, so streams of one seed never share a block and
  a bootstrap replication or a path takes its own stream with no
  coordination; the id names the work, not the thread. `Philox::below`
  rejects words below `2⁶⁴ mod bound`, so no bound has a modulo bias, and
  `uniform` takes the top 53 bits of a 64-bit word, so every double it
  returns is equally likely. Planned for the path engine: Sobol sequences
  with Joe–Kuo (2008) direction numbers and a Brownian bridge, and paths in
  fixed-size blocks under `std::thread::scope`, whose results are combined
  in block order, so results are bit-identical for any thread count (R7).
- Bit-identical results across runs, builds and targets (R7): *Determinism*.
- FDM: grid construction, boundary conditions and time stepping are explicit
  inputs with named defaults; convergence order is documented and tested.

## Performance

- Tier K functions of `math`, `analytic`, `estimate` and `stream` that take
  one input or one observation allocate nothing and are small enough to
  inline. `stats` and `validate` work on whole series and matrices; those
  that allocate say how much in their *Complexity* section.
- Each kernel that callers evaluate in bulk has a batch form over slices
  (R9): a slice of the scalar function's input struct (`&[Parameters]`,
  `&[Quote]`; a `&[f64]` for a function of one `f64`), so no two inputs
  can be swapped by position, and an output slice the caller supplies, of
  `Result` per element where the kernel can fail (`&mut [f64]` where it
  cannot), so each invalid row reports its own error and no `NaN` stands
  for one. Element `i` is the same `Ok` or `Err`, bit for bit, as the
  scalar call on row `i` (`tests/batch.rs`). The output is checked for
  length first; a mismatch is the batch's only error, and nothing is
  written then. The option type is one argument per call, as in the
  scalar functions, so a caller with calls and puts makes two calls.
- Rows, not columns of `&[f64]`: reading six separate columns cost 23–32 %
  per element for `price` and `greeks` and 2–7 % for the others, whether
  the batch function or a plain loop read them (*Budgets*); the kernels
  are branchy and call a scalar `exp` / `ln`, so columns gain no
  vectorization to offset it (Inferred: from the measurements; the
  generated code was not read). A caller holding columns (Arrow or numpy
  data) builds the rows by index, which costs about what reading the
  columns did, so that caller loses nothing.
- Budgets (time per price, per implied volatility, per FDM step) are
  recorded by a std-only `[[bench]]` target (`.moru/rules/rust.md#testing`)
  before an optimization is accepted.

### Budgets

`just bench` runs the targets `analytic`, `normal` and, with
`--all-features`, `fdm` (`crates/moru-quant/benches/`), which exit
non-zero when a budget is missed. `fdm` times one price per call, in 31
samples of at least 2 ms, median nanoseconds per call; its budget is a
regression guard of about 1.5 times the recorded medians (*Measurements*
below). In the others, each case times the batch
form against the loop of scalar calls it replaces, writing 4096 elements
per call into the same kind of output, in 31 interleaved samples of at
least 2 ms; the statistic is the median nanoseconds per element, which
one descheduled sample cannot move. Two budgets apply to each case:

- **No overhead per element (R9):** the batch's median is at most 1.05
  times the scalar loop's over the same rows. The tolerance is above the
  run-to-run spread of the ratio on one machine (0.95–1.01 over three
  runs, *Measurements* below; a reviewer's run on the same machine, with
  other builds running beside it, saw up to 1.028, Unverified, 2026-12-23),
  so a miss is a real overhead, not noise.
- **Absolute time per element:** a regression guard set from a recorded
  measurement (1.5 times the largest batch median of three runs, rounded
  up to two significant figures; the runs of 2026-12-14, before the
  table-driven `math::elementary`, whose own runs below stay within it),
  not a requirement. It is raised only with a recorded new measurement.

| Case | Target | Budget (ns per element) |
|---|---|---|
| `bsm::price_batch` | `analytic` | 72 |
| `bsm::greeks_batch` | `analytic` | 94 |
| `bsm::implied_volatility_batch` | `analytic` | 690 |
| `forward::price_batch` | `analytic` | 5.1 |
| `forward::implied_cost_of_carry_batch` | `analytic` | 27 |
| `normal::pdf_batch` | `normal` | 16 |
| `normal::cdf_batch` | `normal` | 24 |
| `normal::inverse_cdf_batch` | `normal` | 9.7 |
| `fdm::price` at `DEFAULT_GRID` | `fdm` | 920 000 per call |

#### Measurements

Each case of `benches/analytic.rs` and `benches/normal.rs` times a batch
form and the loop of scalar calls it replaces over the same 4096 rows
(typical listed options: strikes within 30 % of spot, rates and carries of
a few percent, volatilities 5–80 %, one week to five years; normal
arguments in `[−8, 8]`, probabilities in `[1e-6, 1 − 1e-6]`), each writing
the same kind of output. `benches/fdm.rs` times one `fdm::price` of a
one-year European put at `DEFAULT_GRID` (401 nodes, 200 steps, two
Rannacher steps) per call, on the grid in forward coordinates. No other
crate is compared.

Environment: Intel Core i5-14500 (20 logical CPUs), Linux 6.6 under WSL 2,
rustc 1.100.1, `bench` profile (release: LTO, one codegen unit, overflow
checks on), through `.moru/scripts/guard.sh`; 31 samples of at least 2 ms
each (interleaved for the batch cases), median; three runs, 2026-12-23,
with the table-driven `math::elementary` (Verified: `just bench`, and
`just bench --bench fdm --all-features`). Against the earlier `exp` and
`ln`, run once on the same machine the same day, `forward::price` (one
`exp` per element) took 4.4 ns for 3.2, the `bsm` cases 6–9 % longer, and
`forward::implied_cost_of_carry` (one `ln`) 13.9 ns for 17.8.

| Case | Scalar loop (ns) | Batch (ns) | Batch ÷ scalar | Budget (ns) |
|---|---|---|---|---|
| `bsm::price` | 45.90–49.38 | 46.18–49.19 | 0.996–1.006 | 72 |
| `bsm::greeks` | 61.14–63.59 | 61.15–63.37 | 0.996–1.000 | 94 |
| `bsm::implied_volatility` | 448.84–461.84 | 446.67–463.49 | 0.995–1.004 | 690 |
| `forward::price` | 4.47–4.66 | 4.25–4.44 | 0.949–0.954 | 5.1 |
| `forward::implied_cost_of_carry` | 14.05–14.49 | 14.11–14.50 | 0.997–1.004 | 27 |
| `normal::pdf` | 10.00–10.41 | 9.96–10.37 | 0.996–0.997 | 16 |
| `normal::cdf` | 13.77–15.33 | 13.37–15.38 | 0.971–1.003 | 24 |
| `normal::inverse_cdf` | 5.93–6.16 | 5.94–6.16 | 1.000–1.004 | 9.7 |

| Case | Median per call (ns) | Budget (ns) |
|---|---|---|
| `fdm::price` at `DEFAULT_GRID` | 587 638–628 436 | 920 000 |

Rows against columns (*Performance*), same environment, three runs
before the table-driven `math::elementary` (2026-12-14): the
scalar loop over a `&[Parameters]` (or `&[Quote]`) against batch forms
that read a struct of six named `&[f64]` columns.

| Case | Scalar over rows (ns) | Batch over columns (ns) | Columns ÷ rows |
|---|---|---|---|
| `bsm::price` | 43.7–45.5 | 57.6–59.6 | 1.312–1.320 |
| `bsm::greeks` | 56.3–57.2 | 69.7–70.3 | 1.229–1.243 |
| `bsm::implied_volatility` | 417.2–423.3 | 424.6–437.9 | 1.016–1.034 |
| `forward::price` | 3.15–3.26 | 3.35–3.41 | 1.047–1.063 |
| `forward::implied_cost_of_carry` | 16.97–17.24 | 17.88–18.29 | 1.052–1.067 |

The same six-column loop written in the bench crate as the scalar case ran
as slowly as the batch (`bsm::price`: 61.3 ns against 60.9 ns, one run), so
the cost is the layout, not the batch function. Building each row by index
instead of zipping the columns, and an opaque option type in the scalar
loop, changed neither result (one run each).

## API stability

The public API grows by addition, so a caller's code written against an
earlier `0.x` release keeps compiling. Breaking changes follow
`.moru/rules/versioning.md#version-numbers`.

- A new Greek is a new field of a `#[non_exhaustive]` result struct; a new
  failure is a new variant of the `#[non_exhaustive]` `Error`, and more detail
  about a failure is a new field of its variant, each variant with named fields
  being `#[non_exhaustive]` too (a unit variant such as `NoTimeValue`, and
  `Date`, which wraps moru-types' `DateError`, stay matchable in full, so their
  detail would come as a new variant). `Error` stays `Copy`: its fields are
  plain values (numbers, `Input`, `&'static str`, and under `pricing` `Date`,
  `DateError` and `DiscountClock`), so callers can keep errors freely and
  compare them with `==`, except that an error carrying a NaN, as
  `NotFinite` can, is not equal to itself (`f64` equality).
- Validated input types keep their fields private, so their stored
  representation can grow without a change to callers.
- A kernel with several inputs of the same type takes them as one struct with
  named public fields (`bsm::Parameters`, `stats::VolatilityTarget`), never as
  positional `f64`s, so two inputs cannot be swapped by position. Such a
  struct is built with a literal and so is deliberately not
  `#[non_exhaustive]`; a new model input is a new type or constructor, not a
  new field. The exception is a conversion of one value by its basis
  (`stats::annualize_mean(mean, periods_per_year)`): the value first, the
  basis second.
- A new way to build a validated input is a new constructor; an existing
  signature is never changed in place.
- Each closed-form model is a module with the same shape: `Inputs::new`,
  `price`, `greeks`, then `implied_volatility` where it applies. Batch forms
  are new functions beside the scalar ones.
- Tier V reaches Tier K through its public API and the crate-private
  checks and helpers beside it (`bsm::price_within`,
  `forward::forward_bounds`, `math::tridiagonal`; see *Products are
  resolved before pricing* for the clock mapping), so a value Tier V
  accepts is one the kernels accept.
- An item that moves keeps its old path through a `pub use`.

## Verification

Every pricer must agree with an independent reference within a stated
tolerance:

1. **Closed forms and published values** (textbook examples, papers,
   standards) — committed as test vectors.
2. **Cross-method agreement** — FDM vs. Monte Carlo vs. analytic on the
   same resolved product where more than one applies.
3. **Independent implementations** — values from an independent
   implementation of the same model (a published library or paper code),
   using generic made-up market data and product parameters, stored as
   plain-text vectors under `crates/moru-quant/tests/`.
4. **Arbitrary-precision references** for special functions — computed by a
   script committed next to the vectors, using only the Python standard library
   (`decimal`) and run with `uv run` (`just vectors`; Verified: `justfile`,
   2026-12-02) so anyone can rerun it; tests read only the committed output.
   Results are checked by a second method wherever one applies (e.g.
   `tests/vectors/normal.py`: Taylor series vs. continued fraction for
   `|x| ≥ 3`; closed-form values such as the PDF need none).
5. **Randomized invariants** — a deterministic generator in the test tree
   (xorshift64*, fixed seed, std only:
   `crates/moru-quant/tests/common/rng.rs`) draws many inputs across each
   kernel's accepted domain (for `bsm`: `analytic::bsm`, *Domain*), checks
   that inputs outside it are rejected, and checks relations that must hold
   for every input: put–call parity, price bounds and non-negativity,
   monotonicity in spot and volatility, convexity in strike,
   implied-volatility round trips.
   A failure prints the input; each input that exposed a bug becomes a
   fixed regression test.

Every pricer value vector uses one plain-text format, generated by a
committed script beside it (e.g. `tests/vectors/implied_volatility.py`):

- `#` header lines: what the file holds and the script that generated it,
  the source of the reference values, then `# tolerance: <absolute |
  relative> <value> on <output>`, which the tests read, and
  `# columns: <inputs> | <outputs>`;
- one case per line, fields separated by one space: inputs as exact
  binary64 values in their shortest round-trip form, so the test passes
  exactly the input the reference was computed for, then the expected
  outputs to 25 significant digits.

## Generalized BSM

`analytic::bsm` takes the cost of carry `b` (Haug, *The Complete Guide to
Option Pricing Formulas*, 2nd ed., §1.1.6; Unverified: the book was not
rechecked, 2026-12-02) instead of a dividend yield, so
one formula covers Black–Scholes (`b = r`), Merton (`b = r − q`), Black-76
(`b = 0`) and Garman–Kohlhagen (`b = r − r_f`) without a separate function
per underlying. `bsm::Inputs::new` validates a `bsm::Parameters` value once
and stores the derived quantities, so pricing and Greeks share one checked
set of inputs. The digitals (`cash_or_nothing`, `asset_or_nothing`) take
the same `Inputs` and pay one unit of cash or of the underlying, so an
amount scales the price and needs no validation of its own.

`bsm::Inputs::new` accepts a bounded domain (the bounds are in the module
docs of `analytic::bsm`, *Domain*). Within it no intermediate of the closed
forms underflows to zero in a divisor or overflows, so the kernels evaluate
the textbook formulas directly with no range checks or logarithmic fallbacks
(Inferred: bounds of each intermediate derived from the limits, checked by
`tests/bsm_domain.rs` at every corner of the domain and by
`tests/bsm_invariants.rs` over random inputs across it). The rejected
alternative evaluated every term through logarithms when a factor left the
normal `f64` range; it needed a log-CDF and still lost precision where
`σ·√T` itself is subnormal, for inputs no market produces.

## Implied volatility

`bsm::implied_volatility` inverts `bsm::price` for `σ`. Its contract is
the API, not its algorithm: the accuracy, the domain and the error
variants are documented and tested, and the algorithm may change in any
release without changing the signature or the contract.

- The algorithm is a safeguarded Newton iteration on the price as a
  function of the total standard deviation `s = σ·√T`, inside the bracket
  of the domain's own bounds on `s` pulled in by 4–4.5 ε, so that every
  result is inside the domain after rounding with no fix-up after the
  search; geometric bisection keeps the bracket valid
  whenever a Newton step would leave it or fails to halve the step before,
  so it always converges or reports why not. Newton's method is invariant
  to scaling the price, so no normalization is needed; the bracket keeps
  the wings safe, where the price is nearly flat in `s`. P.
  Jäckel's *Let's Be Rational* (2015), which reaches machine precision in
  two iterations (Unverified: the paper's abstract, not rechecked,
  2026-11-30),
  replaces it if a recorded budget or the wings demand it. The search is
  internal to `implied_volatility` rather than a public root finder in
  `math`: it needs only a bracket kept valid, and it has one caller.
- Stopping is on the volatility, not on the price residual (*Numerical
  conventions*), except at a price hit exactly, which is returned as is:
  where the price is flat (a subnormal price far out of the money), every
  `s` in the flat stretch is a root.
- Distinct errors: a price outside the no-arbitrage range
  `[max(F − K, 0)·e^(−rT), F·e^(−rT))` for a call with forward
  `F = S·e^(bT)` (and the put analogue `[max(K − F, 0)·e^(−rT), K·e^(−rT))`),
  an option without time value (no time, a time too short for any
  volatility in the domain, or a price at the intrinsic value), a
  volatility outside the `bsm` domain, and no convergence within the
  iteration bound.
- Accuracy follows the conditioning: a price error `δ` moves the result by
  `δ/vega`, and the price's own error grows with `|r·T|` and `|(b − r)·T|`, so
  the contract holds the result to `2e-11` absolute where vega is at least
  `1e-3` of the larger of the discounted spot and strike and both products are
  at most 10, and holds the price residual everywhere (`analytic::bsm`,
  `implied_volatility`). At that edge the error reached `1.77e-12` against
  exact prices and stayed below `3ε·(1 + |r·T| + |(b − r)·T|)·M/vega` (`M` the
  larger discounted price), about `1.4e-11` there (Unverified: an audit's
  sample of 118 000 quotes against 300-bit prices, 2026-12-23; the edge quotes
  are in `tests/vectors/implied_volatility_edge.txt`).
- No printed example checks it. The example of Hull's call at 1.875 is
  relayed by two secondary pages whose chapter and page citations
  disagree (Unverified: the two pages, read 2026-12-14; the book was not
  read), so the tests keep it only as a regression pin; correctness rests
  on the decimal reference script (`tests/vectors/implied_volatility.py`)
  and the round trips until a printed example is read
  (`docs/plans/backlog.md`).

## Forward price

`analytic::forward` gives `F = S·e^(bT)` and the carry `b = ln(F/S)/T` a
forward implies (R3).

- **The `bsm` domain.** Spot, carry and time take the bounds of
  `analytic::bsm`, so a forward and an implied carry can be passed on to
  it; there every forward is a finite, normal `f64`.
- **Accuracy follows the conditioning.** `e^x` has relative condition
  `|x|`, so the forward's relative error grows with `|b·T|` (up to `102 ε`
  in the domain), and a forward rounded to `f64` fixes the carry only to
  about `ε/T`; the documented bounds state both (the carry within
  `(6 + 2|b·T|)·ε/T`), and the round trip forward → carry → forward
  holds `(4 + 2|b·T|)·ε`. That is within 1e-14 up to `|b·T| ≈ 20`; no
  fixed 1e-14 holds over the domain, where `|b·T|` reaches 100.
- **The edges are accepted.** The forwards at `b = ±MAX_RATE`, computed
  in `f64`, are themselves off by up to the forward's error bound there,
  `(2 + MAX_RATE·T)·ε`, so the implied carry widens them by that much and
  returns a forward between an edge and its widened bound as the edge; a
  correctly rounded forward at exactly the edge is never refused, and the
  edge returned is within the carry bound of the forward's true carry.
- **No carry at `T = 0`.** Every carry gives `F = S` there, so the
  implied carry needs `T > 0`; the forward price accepts `T = 0`.

## Model clocks

`time::Clocks` gives a date its two model times from the valuation date
(R4; *Products are resolved before pricing*).

- **Two types.** `DiscountTime` and `VarianceTime` are distinct newtypes
  over years (*Language design*), each validated once to `[0, MAX_TIME]`,
  the time domain of `bsm`; a date before the valuation date is a
  negative time and so an error.
- **The discount clock names no calendar.** It is a `DiscountClock`
  (one variant: Actual/365 (Fixed)), a convention without a borrowed
  calendar, so a market snapshot can record the clock its curves' node
  times use and resolution can refuse clocks that differ, without a
  lifetime. A
  curve on another discount clock would otherwise give a wrong price
  silently. Business/252 as a discount clock waits for a caller: recording
  it would need its calendar's identity.
- **The variance clock is any day count.** A trading-day clock is
  Business/252 over the caller's calendar; calendar time is the discount
  clock's own day count (`Clocks::single`). Variance time can be zero
  while discount time is not (a weekend under a trading-day clock).

## Market snapshot

`market::Snapshot` holds what one underlying is priced from at one
valuation date (*Market and model are separate*): spot, a flat
volatility per year of variance time, a discount curve (`r(t)`) and a
dividend curve (`e^(−q(t)·t)`, so the cost of carry is `r − q`), with the
`DiscountClock` both curves' node times use.

- **One underlying, one currency.** Surfaces, discrete dividends, fixings
  and several curves by name wait for a product that needs them; until
  then a snapshot names nothing, and a product reads its one curve of
  each kind.
- **Validated against `bsm`.** Spot and volatility are checked with the
  same functions as `bsm::Inputs::new`, so whatever a snapshot holds is
  in the kernel's domain; the curves were validated when built.
- **No lifetime.** It owns its curves and borrows no calendar, so it is
  `Send + Sync` and can be shared by parallel engines.
- **Clocks are checked, not stored.** A product is resolved with
  `Clocks` passed beside the snapshot (*Model clocks*); resolution
  refuses clocks whose discount clock is not the snapshot's
  (`Error::ClockMismatch`). While `DiscountClock` has one variant the two
  always agree, and the check guards the next.
- **Products resolve by inherent methods.** `EuropeanVanilla::resolve`
  gives a `ResolvedEuropean`: the expiry on both clocks and the payoff,
  with no date. Resolution is each product's own logic, so it needs no
  trait; the engine traits (R8) describe the resolved product.
- **A resolved product knows its snapshot's date.** It records,
  privately, the valuation date and discount clock it was resolved
  against, and the engines refuse a snapshot that differs
  (`Error::ValuationDateMismatch`, `Error::ClockMismatch`): its times
  would be measured from another date. A snapshot of the same date and
  clock with other spot, volatility or curves is a scenario and prices.

## Finite differences

`engine::fdm::price` values a `GridProduct` under `model::Gbm` (the
snapshot's spot, flat volatility and two curves) by backward induction.

- **Forward coordinates.** The grid is uniform in `y = ln S − ln(F(t)/S(0))`,
  the log spot over its forward, so the nodes move with the forward and
  the equation is `V_t + ½σ²·V_yy − ½σ²·V_y − r·V = 0`: the carry
  `r − q` is in the coordinate, not the equation. A step with no variance
  (zero volatility, a weekend under a trading-day clock) then only
  discounts, so its price is exact up to discounting, and the drift
  `−½σ²` never outweighs the diffusion on a step `h ≤ 2`, so central
  differences stay monotone. The forward comes from the two curves'
  discount factors, `ln(D_q(t)/D_r(t))`, at each event, not from a
  numerical integral of `r − q`. A payoff or event rule sees each node's
  spot at that time, `S·e^((j − m)·h)·F(t)/S(0)`. In `ln S`, the carry as a
  drift under central differences oscillates at the strike where the
  variance is small (Verified: 36 % off for an at-the-money call from
  Saturday to Monday on a trading-day clock, 2026-12-14). Upwind or
  exponentially fitted differences would add numerical diffusion of
  about `|r − q|·h·T`, the size of that price; refusing intervals with no
  variance would refuse the weekend.
- **Grid.** `2m + 1` nodes, the spot the middle one at time 0, so the price is
  read at a node without interpolation; at expiry the middle node is the
  forward. The half-width is `width` standard deviations of the log spot at
  expiry (`σ·√T_v`, floored at `MIN_GRID_STD_DEV` = 1e-4 so a product with no
  variance left still has a grid; a floor of 0.01 would leave a one-day option
  at 1 % volatility, spread 5e-4, 7.8e-3 off at the money). A grid whose step
  `h` exceeds `MAX_LOG_STEP` (1, neighbouring spots `e` apart) is refused with
  the fewest space steps that would do, and so is one whose outer spots leave
  the normal `f64` range at any event: there the result would be meaningless,
  not merely inaccurate (a call worth 81.9 would price at −8.8e8 at volatility
  10 over 10 years on 59 space and 200 time steps, `h` = 3.2; Verified: with
  the refusal lifted, 2026-12-19), and so is a result that is not finite. A
  time step whose discounting `|r|·Δt` exceeds `MAX_RATE_STEP` (0.5) is
  refused too, with the fewest time steps that cut that interval finely enough
  for that step's rate (another interval can need more): beyond it a strongly
  negative rate turns Crank–Nicolson's discount factor wild (4576 for a put
  worth 1912, `r` = −0.3 over 10 years on 3 steps). The check and the count it
  names share a margin of 1e-9 of the limit, so a step that reaches it exactly
  is not refused for its rounding.
- **Barriers.** A barrier fixed in `S` moves across this grid when
  `r ≠ q`, so it is not a fixed grid boundary; how barrier products are
  priced on it is decided with them, among a boundary moved each step, a
  `ln S` grid for barrier products only, and a knock-out applied at every
  step with a continuity correction.
- **Time.** Crank–Nicolson in discount time, back from expiry, with the
  `time_steps` shared between event intervals by length (at least one each), the
  step times measured from each interval's start so the first is exact. The
  first `rannacher_steps` back from expiry and from each earlier event (at most
  the steps of that interval) are each two fully implicit half steps, which damp
  the oscillation Crank–Nicolson leaves from a kink or jump in the payoff or the
  event rule (Rannacher time stepping). Without them after an event, a one-year
  call knocked out at its spot of 100 after 0.02 years is 10 % off on 200 time
  steps against 4,000 on the same nodes (`tests/engine_fdm_events.rs`); with
  them a product whose event rule leaves the values smooth carries their
  discounting error for nothing. On each step `r` is the discount curve's
  forward rate over the whole step, its Rannacher halves included, so a coupon
  or a zero payoff discounts with the curve.
- **Payoffs with a jump.** The values at expiry are each node's payoff
  averaged over its cell, uniformly in `ln S` within half a step either side
  (`GridProduct::terminal_over_cell`); a digital averages exactly over the
  cell that holds its strike and keeps the payoff at every other node. A jump
  sampled at a node alone leaves a first-order error that depends on where the
  strike falls between nodes (5.7e-3 for a one-year cash-or-nothing call struck
  at 100 at `DEFAULT_GRID`, against 7.5e-6 averaged); averaged, with the
  Rannacher steps, the order is second (D. M. Pooley, K. R. Vetzal and P. A.
  Forsyth, Convergence remedies for non-smooth payoffs in option pricing, J.
  Computational Finance 6(4), 2003; Unverified: from memory, not rechecked;
  Verified: the measured order below). A continuous payoff keeps the default,
  its payoff at the node. Placing the strike midway between nodes instead was
  rejected: the grid, centred on the spot in forward coordinates, cannot do
  so for every strike.
- **Event rules with a jump.** `GridProduct::at_event` is applied at the
  nodes, so a rule that jumps between them (a knock-out) leaves a
  first-order error in the space step: the knock-out above is off by 8 % at
  `DEFAULT_GRID` and 0.9 % on 800 steps of each, one at 120 after half a
  year by 0.7 % and 0.2 % (Verified: `tests/engine_fdm_events.rs` against a
  quadrature of the closed form, 2026-12-19). Averaging the rule over each
  cell, as at expiry, is left to the change that adds barrier products.
- **Two clocks.** Between two events the variance rate is
  `σ²·ΔT_v/ΔT_d`, constant over the interval, so the total variance at
  every event is exact and a trading-day clock is averaged between
  events: the variance accrues evenly in discount time between events,
  not by trading day. An exact clock would need a variance time per step,
  which needs a date per step. A barrier monitored continuously under a
  trading-day clock would carry the same approximation in its closed form,
  so its references are to be tested with `T_v = T_d`.
- **Boundaries.** At the two outer nodes the value is linear in the spot
  (zero gamma), through the two interior neighbours: exact for a payoff
  linear far from the spot, and a first-order condition otherwise, far
  enough out not to move the price at the default width.
- **Validated at the boundary.** The grid's counts and width are checked
  when built (`FdmGrid::new`); the product's events, and every value it
  returns, when priced. An event at discount time zero must have no
  variance: no interval could carry it.
- **No allocation.** A `Workspace` made once for a grid holds every
  buffer; a price allocates nothing.

Accuracy, against the closed form through the analytic adaptor (Verified:
`tests/engine_fdm.rs`, release build, 2026-12-14): a one-year European (spot
100, volatility 25 %, flat `r` 5 %, `q` 2 %) at `DEFAULT_GRID` (`m` = 200, 200
steps, half-width 6, 2 Rannacher steps) has a relative error of 1.2e-4 (call and
put) struck at the forward, on a node, and of 1.0e-4 (call) and 1.4e-4 (put)
struck at 100, 2.3e-5 (call at 87.3) and 1.8e-6 (put at 113.1), between nodes.
With the strike on a node, doubling both counts divides the error by 4.00,
second order; with the strike between nodes the error is not monotone in the
step, so the order is measured on a node. The tests use 2e-4 relative. With no
variance the price is the discounted intrinsic value on the forward up to the
time steps' discounting: a Rannacher half step discounts by `1/(1 + r·Δt/2)`,
off `e^(−r·Δt/2)` by `(r·Δt)²/8`, which leaves `rannacher_steps·(r·Δt)²/4` of
the value, 3e-8 over a year at `DEFAULT_GRID` and 3e-6 over ten (Inferred:
Taylor expansion; Verified: `tests/engine_fdm.rs` holds a one-year call struck
at 50 within 1.5 times it). The Rannacher steps matter when time steps are long
against the payoff's kink: a one-month call struck at the forward on 400 space
steps and 10 time steps is off by 2.4e-2 relative without them and 9.9e-4 with
two.

The error grows with the total variance for a payoff that grows like the spot.
Central differences take `½σ²·(∂_yy − ∂_y)` of `e^y`, which is zero, as
`−σ²·h²/24·e^y`, so over the option's life a call's relative error approaches
`σ²·T_v·h²/24` once the total variance `σ²·T_v` is large (Inferred: Taylor
expansion). It holds while its value is well below 1; past that
the call loses its value on the grid, about `1 − e^(−x)` of it for a value `x`
(Verified: 26 % off at `x` = 0.30, 91 % at 2.3 and all of it at 37, for a
10-year call at volatilities 3, 5 and 10, 2026-12-19), and no error is
reported. The formula gives 0.91 times the measured error at `σ²·T_v` = 10
(the test's case) and 1.15 times at 90; at ordinary variance other terms of the
same order dominate and it understates the error (1.5e-7 against 1.0e-4 for the
one-year call above). At `DEFAULT_GRID` over 10 years the call is off by 4.1e-3
at volatility 1 (`h` = 0.095) and 2.6e-1 at volatility 3 (`h` = 0.29), where the
put, bounded by the strike, is off by 2.1e-5 and 3.0e-6. The error stays second
order, so a long or very volatile call needs more space steps, and time steps
with them: `h²` falls fourfold for each doubling (Verified: 7.4e-5 at volatility
3 over 10 years with 12 800 of each, 2026-12-14). A wider grid does not help:
widening it by `½σ²·T_v`, to cover the share measure, made the error larger on
every grid tried, and both widths converge at second order (Verified: four
grids, 2026-12-14). Two more domains have larger
errors at `DEFAULT_GRID` (Verified: release build, 2026-12-14): an option far
out of the money, where the price is small, is off by 2.7e-3 relative (call
struck at 200, one year, absolute 1.1e-4) and 3.7e-3 (put struck at 50, absolute
3.5e-5); a short option at low volatility is accurate at the money (2.7e-5 for
one day at 1 %) but off by 2.6e-3 2.7 standard deviations out (one day at 7 %,
struck at 101). Long time steps add the discounting error of each step: about
`n·(|r|·Δt)³/12` relative over `n` Crank–Nicolson steps and
`rannacher_steps·(r·Δt)²/4` over the Rannacher ones of each interval
(Inferred: Taylor expansion; Verified: 15 % at the refusal's edge, 7 steps of
`|r|·Δt` = 0.43, and 0.02 % on 200 steps).

Digitals, one year as above (Verified: `tests/engine_fdm_digital.rs`, release
build, 2026-12-14): at `DEFAULT_GRID` the error per unit paid (1 for cash, the
forward for the asset) is at most 3.2e-5 for strikes from 60 to 150 in steps of
0.1 (3.16e-5 for an asset call struck at 125.7), and the tests use 4e-5 over
strikes 0.7 apart. Struck at the forward, on a node, doubling both counts
divides the error by 3.98 to 4.03; over forty strikes from 80 to 120 between
nodes the largest error falls by 3.6 to 4.0 per doubling. With no variance a
digital struck more than half a grid step off the forward (1.5e-6 in `ln S` at
`DEFAULT_GRID`) is its payout discounted, or nothing; nearer, its jump is
averaged over the cell, and struck at the forward it is half, as the closed
form's limit, and the asset's average over the strike's cell adds `h/4` of the
value (7.5e-7 at the floor on the deviation).

Its time budget is in *Budgets*.

## Discount curves

`market::DiscountCurve` holds discount factors at node times and answers
for any time up to its last node (R5); a market snapshot holds two of them
(*Market snapshot*).

- **Nodes in the `bsm` domain.** Node times are strictly increasing in
  `[MIN_NODE_TIME, MAX_TIME]`, and each node's zero rate is within `±MAX_RATE`,
  widened at the edges by the rounding of `e^(∓MAX_RATE·t)` as the implied carry
  of `analytic::forward` is (a discount factor is the forward of a unit spot at
  carry `−r`, and the two share that check), so a node's rate can be passed to
  `bsm`; between nodes at that edge, an interpolated rate can exceed it by its
  rounding error. The clamp applies only to the rate a node query returns: the
  interpolation uses each node's exact `−ln P_i/t_i`, since the clamp moves a
  short node's rate by up to `4ε/t_i`, which a long next interval would multiply
  by its length. That widening lets a node's exact rate pass `MAX_RATE` by
  `O(ε/t_i)`, and below 1e-13 years a curve returned 0 or ∞ between nodes with
  no error (Unverified: audit probe, 2026-12-23): `MIN_NODE_TIME` keeps the node
  times above that. One node is a curve: flat up to it.
- **Two interpolations, both closed form.** `LinearZeroRate`: the zero
  rate is linear in time between nodes. `LogLinearDiscount`: `ln P` is
  linear in time between nodes, so the instantaneous forward is constant
  there. Before the first node both hold the first node's zero rate, so
  `P(0) = 1`, and `r(0)` is defined as that rate, the limit of
  `−ln P(t)/t`; `zero_rate` there returns the node's rate as a node
  query does, clamped to `±MAX_RATE`, which differs from the exact rate
  the discount factor uses by `O(ε/t₁)`. Monotone or smooth
  interpolations (cubic splines, monotone convex) wait for a caller that
  needs them.
- **Exact at nodes.** A query at a node returns the node's own discount
  factor and zero rate, so the intervals on either side agree bit for
  bit there; a binary search finds the interval, `O(log n)`.
- **No extrapolation.** A time past the last node is an error: a value
  there would be a modelling choice the caller has not made. A forward
  rate needs `start < end`; an instantaneous forward is not returned.
- **Discount time.** Queries take a `time::DiscountTime`, so a variance
  time cannot reach a curve; node times are passed as `f64` year
  fractions on the same discount clock (*Model clocks*).
- **Accuracy.** The error of `ln P(t)` scales with `M`, the largest
  `|r_i·t|` and `|ln P_i|` of the nodes bracketing `t`, not with
  `|r(t)·t|`: where node rates differ in sign the interpolation cancels
  large terms. Discount factors are within `(4 + 4M)·ε` relative, zero
  rates within that over `t` absolute, forward rates within twice it (the
  larger `M` of the two ends) over `end − start` absolute. Each reference
  case of `tests/vectors/discount_curve.txt` and `forward_rate.txt`,
  decimal closed forms on the binary64 nodes, seeded random curves with
  rates up to `±0.99` of both signs and a short node at the widened rate
  edge among them, is checked against its own bound (Verified:
  `tests/market.rs`; a run over 500 such curves, 17 094 cases, also
  passed, 2026-12-14).

## Scenario repricing

`risk::scenario` prices generalized BSM prices and Greeks over a grid of
spot and volatility shocks. It is behind `pricing`, where the module table
places `risk`, and takes `bsm::Parameters`: each cell goes through
`Inputs::new` and the scalar function, so the grid equals pricing each
scenario on its own by construction, and a shock that moves an input out
of the domain is reported in its cell.

## Volatility estimation

`estimate` turns a price series into a per-period volatility. It is Tier K:
it allocates nothing, takes slices and returns `f64`.

- **Per-period result, explicit annualization.** Estimators return the
  volatility per sampling period. `annualize(sigma, periods_per_year)`
  scales it by `√periods_per_year`; the basis (252 trading days, 365
  calendar days, or any other) is the caller's choice, never a constant
  in the estimator.
- **Choices are enums and inputs are named.** The mean is
  `Mean::Sample` (sample mean, Bessel-corrected `n − 1`) or `Mean::Zero`
  (zero drift, `n`); range-based estimators take open / high / low / close
  as one struct per bar, so no two series are swapped by position.
- **Estimators.** Each row's source is Unverified (not rechecked against the
  publications, 2026-12-02) unless it says otherwise; each estimator's tests
  cite the source they check against. The range-based formulas are taken from
  P. J. Kempthorne, *Case Study: Estimating Historical Volatility of the S&P
  500*, MIT OpenCourseWare 18.642, Fall 2024, §§1.2–1.6 (Unverified: a
  secondary source, read 2026-12-14; the original papers were not read), which
  presents them through R's TTR `volatility()` (Unverified: the notes' text;
  TTR itself not read); bars simulated from a geometric Brownian motion with a
  known volatility check them independently (`tests/estimate_range.rs`).
- **Garman–Klass is the practical form**, `½·ln²(H/L) − (2·ln 2 − 1)·
  ln²(C/O)` per bar, the one practitioners compute and unbiased without
  drift. The paper's minimum-variance quadratic, `0.511(h − l)² −
  0.019[c(h + l) − 2hl] − 0.383c²` with `h`, `l`, `c` the logs of high,
  low and close over the open (I. Meilijson, *REVSTAT* 9(3), 2011, eq.
  (1.4), read 2026-12-14), is not offered: callers compare against the
  practical form other tools compute, and a second form would be a
  second estimator under one name.
- **Yang–Zhang takes its previous close from the series.** The first bar
  supplies only its close, so `n + 1` bars give `n` periods; three bars
  are the fewest, for the sample variances' `n − 1`.

  | Estimator | Input | Source |
  |---|---|---|
  | Close-to-close | Closes | J. C. Hull, *Options, Futures, and Other Derivatives*, 8th ed., 2012, §14.4, "Estimating volatility from historical data" |
  | EWMA: `stream::EwmaVolatility` by a half-life over timestamps; `stats::ewma_covariance` and `stats::volatility_target_leverage` by a decay `λ` per period, with no default (the half-life of `λ`: `stream::EwmaVolatility`) | Closes (`stream`); returns (`stats`) | J.P. Morgan / Reuters, *RiskMetrics — Technical Document*, 4th ed., 1996, §5.2.1 (Verified: read 2026-12-14) |
  | Parkinson | High, low | M. Parkinson, *J. of Business* 53(1), 1980 |
  | Garman–Klass | Open, high, low, close | M. B. Garman, M. J. Klass, *J. of Business* 53(1), 1980 |
  | Rogers–Satchell | Open, high, low, close | L. C. G. Rogers, S. E. Satchell, *Annals of Applied Probability* 1(4), 1991 |
  | Yang–Zhang | Open, high, low, close | D. Yang, Q. Zhang, *J. of Business* 73(3), 2000 |

- **Validation.** A non-positive or non-finite price is an error naming its
  index in the caller's slice, and so is a bar whose low or high does not
  bound its open and close (`InconsistentBar`); a window shorter than the
  estimator needs is an error naming the required and actual lengths. A
  constant series gives zero, which is a valid estimate, not an error.
- **Numerics.** Variance accumulates by Welford's method, so a long series of
  nearly equal returns loses no precision to cancellation.
- **Streaming.** EWMA volatility, and the rolling standard deviation of
  returns a caller feeds a rolling window, have streaming forms in `stream`
  (*Streaming indicators*).

## Determinism

Callers replay results: a backtest rerun on another machine, or a
research result checked on the production machine, must give the same
bits (R7). The promise covers every public function, on every run, build
and thread count, on the supported targets (Linux on x86_64 and aarch64,
`.moru/rules/code.md`), in the default floating-point environment: round
to nearest, ties to even, with sub-normal numbers kept (no flush-to-zero
or denormals-are-zero mode). Rust code does not change that environment;
a caller whose other code does (some C math or audio libraries set
flush-to-zero) loses the promise.

- IEEE 754 requires `+`, `−`, `×`, `÷` and `sqrt` to be correctly rounded
  (Unverified: IEEE 754-2019 §5.4.1 and §5.1, from memory of the standard, not
  reread), so they give the same bits on every conforming target for every
  result that is not a NaN (NaN payloads are left open: `math::elementary`
  returns a NaN input as given and `f64::NAN` outside its domain,
  `math::normal::pdf` and `cdf` return a NaN for a NaN, and every other function
  validates its inputs as finite), and Rust neither fuses `a × b + c` into one
  operation nor reorders float arithmetic (Unverified: the Rust Reference on
  floating-point semantics, not rechecked, 2026-12-13). `std`'s `exp`, `ln`,
  `powf` and their relatives make no such promise: they "vary by platform, Rust
  version, and can even differ within the same execution" (Verified: `std`
  documentation of `f64::exp`, rustc 1.100.1, 2026-12-02).
- So the crate computes `exp`, `ln`, `ln_1p` and `exp_m1` itself
  (`math::elementary`): table-driven reductions after Tang's published
  methods, with truncated Taylor series, evaluated with those operations in
  a fixed order, error below 1 ulp, checked against correctly rounded
  references (`tests/vectors/elementary.py`). Library code calls no other
  transcendental function, `powi`, `powf` and `mul_add` included; clippy's
  `disallowed-methods` in `clippy.toml` rejects them, and a test that uses
  `std` as an independent check says so with an `expect`. The tables and
  coefficients are computed in this repository from their definitions
  (`scripts/elementary-tables.py`, `just tables`), not taken from a
  library such as fdlibm, so no third-party code or notice enters the
  crate and its licence stays `MIT OR Apache-2.0` alone. Their error
  budgets (in `exp.rs` and `ln.rs`) keep every result below 0.95 ulp
  (Inferred: the budgets); the largest error over 1 658 000 inputs, random
  across the domains and dense around each branch edge, was 0.75 ulp for
  `exp` at a subnormal result, which takes a second rounding, 0.63 for
  `exp_m1`, 0.61 for `ln` and 0.58 for `ln_1p` (Verified: a probe computing
  each error exactly against `mpmath` at 400 bits, release build,
  2026-12-23), and an independent probe of about 14 million inputs found
  0.76, 0.67, 0.62 and 0.62 (Unverified: a reviewer's report, 2026-12-23).
- Every sum and every combination of parallel parts runs in an order fixed
  by the inputs, never by the thread schedule. A range whose thread the
  system cannot start runs on the calling thread (`std`'s
  `Scope::spawn` would panic; Verified: its std documentation, "Panics if
  the OS fails to create a thread", Rust 1.100.1, 2026-12-24), which
  changes no result.
- Golden bit vectors — inputs and the expected `to_bits()` of each output,
  committed under `crates/moru-quant/tests/` with the program that writes
  them — are compared exactly on each target. They pin determinism, not
  correctness: accuracy is tested against independent references as
  everywhere else, and `.moru/rules/testing.md` allows such pinned outputs
  when they are labelled so. The inputs and the code that writes the lines
  are `tests/common/golden.rs`; `tests/golden_bits.rs` compares them with
  `tests/vectors/golden_bits.txt`, and `just golden` rewrites that file
  (`examples/golden_bits.rs`), only in a change meant to alter the bits of
  a result.

The golden bit vectors pass on both targets:

- x86_64: the golden bit vectors and the accuracy tests pass in the debug
  profile (Verified: `just verify`, Linux x86_64, rustc 1.100.1,
  2026-12-23) and in the release profile (Verified: `.moru/scripts/guard.sh
  cargo test --locked --all-features --release --test golden_bits --test
  elementary`, same machine and date).
- aarch64 under user-mode emulation: the whole suite, golden bit vectors
  included, passes in the debug and the release profile (Verified:
  `just test-target aarch64`, rustc 1.100.1, `qemu-aarch64` 10.0.13 on
  Linux x86_64, linker `aarch64-linux-gnu-gcc`, 2026-12-23). The emulator
  runs the aarch64 code the compiler produced, so a difference between
  the compilers of the two targets is covered; that hardware gives the
  same bits rests on IEEE 754 rounding the basic operations correctly
  (Inferred: the operations listed above; that qemu implements them
  faithfully is not checked). No run on native aarch64 hardware has been
  made.

## Statistics

`stats` and `validate` compute statistics of return series for research
that tests many strategies, where the main risk is overfitting. They are
Tier K: default features, `f64`, no dates. The research policy (thresholds,
holdout rules, what passes) belongs to the caller.

- **Per period, explicit annualization.** Every statistic is per sampling
  period, as the caller's series is. Annualization is a separate call that
  takes the number of periods per year with no default, since the basis
  depends on the market. The one exception is the Calmar ratio, defined on
  compound annual growth: it takes the number of periods per year as a
  required argument.
- **Validated series.** A return series is validated once into a type
  (finite values of a stated largest magnitude, a stated minimum length);
  a statistic undefined for a
  series (zero variance for a Sharpe ratio) is an error that names the
  reason, not a `NaN` or an infinity.
- **Equity from returns.** Drawdown and the ratios built on it take the
  kind of return as an enum: simple returns compound
  (`∏(1 + rᵢ)`), log returns add (`∑ rᵢ`); the crate never guesses.
- **Named moments.** Kurtosis is always excess kurtosis (normal = 0) and
  named so (`excess_kurtosis`); a formula from a paper written with raw
  kurtosis is converted inside the crate and documented at the function.
  Skewness and excess kurtosis are the moment estimators `g₁` and `g₂`,
  not the bias-adjusted ones: the probabilistic Sharpe ratio is stated
  with them, and with them `g₂ + 2 ≥ g₁²` holds for every series, so its
  standard error is never imaginary.
- **Named inputs.** Inputs of one type that a caller could swap are fields
  of a struct: the deflated Sharpe ratio takes the number of trials and
  the variance of the trials' Sharpe ratios by name (`Trials`), and a
  `SharpeEstimate` made from a series (`SharpeEstimate::of`, the same bits
  as the separate statistics) or from stated figures
  (`SharpeEstimate::new`), since the source's worked example, and some
  callers, hold figures only. Stated figures are checked to be finite but
  not to belong together (`g₂ + 2 ≥ g₁²`): rounding takes the figures of
  two-valued series below that bound by an amount that grows with the
  length, so no fixed margin holds; figures that leave no standard error
  are reported where they are used.
- **Bounded work.** Work and memory grow with stated input sizes, and each
  size with a combinatorial cost (CSCV partitions, bootstrap replications)
  has a named maximum and an error above it. Outputs of unbounded size
  go into buffers the caller supplies (bootstrap indices) or come out of
  an iterator that allocates nothing (split ranges). CSCV's cap,
  `MAX_BLOCKS` = 20 (`C(20, 10)` = 184,756 combinations), leaves room
  above the source's `S = 16` while bounding the work.
- **Splits.** Each split has training ranges before and after its test
  range, so walk-forward and purged k-fold share one type,
  `validate::Split`.
- **CSCV.** The trials' returns are trial-major, with named `trials`, `periods`
  and `blocks`. When `S` does not divide `T`, the periods are cut at `s·T/S`
  rounded down, where the source requires blocks of equal size: a caller's
  history rarely has a length divisible by `S`, and dropping periods would be a
  silent choice for it; blocks then differ by at most one period. The source
  states no tie rule: the lowest index is selected among equal in-sample
  metrics, equal out-of-sample metrics do not count below the selected trial,
  and the overfit test `λ ≤ 0` is decided as `2·rank ≤ N + 1` in integers, so
  ties count toward overfitting and the result is the same for any thread count.
  Metrics tie within `validate::TIE_TOLERANCE`, not only bit for bit: a strategy
  tried at two leverages has one Sharpe ratio, and rounding would otherwise rank
  its copies at random and understate the PBO (0.59 on average instead of 1 for
  two copies at leverages 1 and 3; Verified: 20 made-up series, 2026-12-19).
- **Reality Check and multiple testing.** The Reality Check compares `V*`
  with `V` unscaled by White's `√n`, a common factor that orders them the
  same way and would only add rounding. `V* = V` is common for values on a
  grid of ticks, and White's `M` counts it as `V* ≤ V`, so the two tie
  within `validate::TIE_TOLERANCE` of the values' magnitude; compared bit
  for bit, rounding put many ties above `V` and raised the p-value (0.16
  for 0.045 in one case of 10 periods). Replication `i` takes random
  stream `i` of the seed, so any replication is reproducible alone with
  `validate::bootstrap` and the count is the same for any thread count.
  Benjamini–Hochberg writes a rejection mask in the input order and
  returns the number rejected, not adjusted p-values: the source defines
  the procedure by its rejections, and the caller keeps its hypotheses in
  its own order. The minimum backtest length reuses
  `stats::expected_maximum_sharpe` with a unit variance, since the
  source's eq. (3.2) is that expected maximum over the target, squared.
- **Choices are enums.** The CSCV performance metric is a
  `#[non_exhaustive]` enum, with one variant, the Sharpe ratio, rather
  than a caller-supplied closure, so every metric stays tested in the
  crate and a new one is an addition; the bootstrap scheme is an enum
  (stationary, circular block).
- **Matrices of panels.** A covariance or correlation matrix takes a
  panel, a slice of validated series of one length (one per asset), and
  writes `k × k` values, row-major and exactly symmetric, into a buffer
  the caller supplies, so its size is the caller's. The exponentially
  weighted matrix follows RiskMetrics: the mean taken as zero and the
  recursion seeded with the first products, as the source's Table 5.3
  seeds it with the first squared return, so its result depends on no
  value before the panel. Ledoit–Wolf shrinkage takes the scaled identity
  as its target (the source's estimator, with demeaned returns and divisor
  `n`) and returns its intensity with the matrix, so a caller can see how
  far it moved from the sample.
- **Weights from a validated matrix.** Allocation weights take a
  `CovarianceMatrix`, checked once (square, finite, exactly symmetric,
  positive variances, positive semi-definite within a tolerance on the
  correlation scale, so every asset counts alike whatever its variance)
  and borrowed, so a caller passes the matrix of any estimator (with the
  limits `CovarianceMatrix` states) and every weight function relies on one
  check. The sample covariance, shrunk or not, sums with compensation: a
  plain sum over 200,000 returns of one magnitude takes the correlation of
  two proportional series past that tolerance. The
  semi-definiteness check is a Cholesky factorization with complete
  pivoting (Higham 2002, §10.3), `O(k³)` once at the boundary; a singular
  matrix passes, and a function that needs more reports where a
  portfolio's variance is not positive.
  Equal risk contribution runs the source's cyclical coordinate descent
  on the matrix scaled exactly by a power of two (the weights do not
  depend on the scale), refusing a variance that leaves the normal range
  when scaled, with a stated
  tolerance and a sweep limit the caller passes
  (`DEFAULT_ERC_MAX_SWEEPS`); beyond the limit, or on a value that is not
  a number, it reports `ToleranceNotReached` with the residual reached and
  never returns the last iterate. Hierarchical risk parity clusters with
  its own single linkage, ties broken by the smallest cluster ids, and is
  tested against the source's reference code run with scipy in a
  committed generator (`tests/vectors/hrp.py`), on matrices whose
  distances have no near-ties.
- **Volatility targeting by its plain definition.** The leverage after
  each return is the target volatility over the RiskMetrics EWMA
  volatility of the returns so far, capped; it uses no later return, so a
  backtest applies `out[t]` to return `t + 1`. The variance-scaled form of
  volatility-managed portfolios (leverage proportional to `1/σ̂²`) is not
  offered: its source was not available to read.
- **Tail risk as a positive loss.** Value at risk and expected shortfall
  take the tail probability `α` (`0.05`), not the confidence level, and
  return losses as positive numbers in the returns' units. The historical
  estimates are those of the empirical distribution (Acerbi–Tasche's
  definitions applied to it), with `n·α` rounded to an `f64` and taken
  as the nearest integer when within four epsilons of it (relatively)
  before its floor, so a decimal `α = k/n` counts `k` returns even where
  the rounded product falls just below `k` (`0.29·100`). The
  Cornish–Fisher estimates are Boudt, Peterson and Croux's modified value
  at risk and operational modified expected shortfall (the minimum of
  their eq. 19, which keeps it at least the value at risk), from the
  moment estimators of the series (divisor `n`, as `stats::skewness`); the
  expansion is evaluated whatever the moments, its reliability for large
  skewness or kurtosis stated, not checked.
- **Resampling returns indices.** The bootstrap writes index sequences
  into the caller's series, driven by a caller-supplied seed and stream id
  through Philox (*Numerical conventions*), so the caller resamples
  whatever it tests.

Sources: each is Unverified (from memory of the publication, not
rechecked, 2026-12-13) unless its row says when it was read; each
function's tests cite the source they check against. A worked example a
row names is matched to its printed precision by the tests. The
probabilistic Sharpe ratio is checked against an independent script of
the paper's equation (`tests/vectors/stats.py`), not against the paper's
worked example: a secondary page quotes one with SR 0.458, skewness −2.448
and kurtosis 10.164 (Unverified: QuantConnect research page, not the
paper; its `n` is not stated there), and the paper waits for a readable
copy (`docs/plans/backlog.md`).

| Statistic | Source |
|---|---|
| Probabilistic Sharpe ratio | D. H. Bailey, M. López de Prado, "The Sharpe ratio efficient frontier", *J. of Risk* 15(2), 2012 (Verified: the open-access PDFs found yielded no text, 2026-12-13; the paper was not read) |
| Deflated Sharpe ratio | D. H. Bailey, M. López de Prado, "The deflated Sharpe ratio", *J. of Portfolio Management* 40(5), 2014; worked example `N = 100`, annualized `V = ½`, `T = 1250`, skewness −3, kurtosis 10 (p. 9), printed `SR₀ ≈ 0.1132`, DSR 0.9004, 0.9505 at `N = 46` and 0.9505 with normal returns at `N = 88` (p. 10) (Verified: pages of the version of 2014-07-31 at davidhbailey.com rendered and read, 2026-12-13; `tests/deflated_sharpe.rs`) |
| Probability of backtest overfitting (CSCV) | D. H. Bailey, J. M. Borwein, M. López de Prado, Q. J. Zhu, "The probability of backtest overfitting", *J. of Computational Finance* 20(4), 2017; algorithm 2.3 (pp. 11–12), `φ = ∫_{−∞}^0 f(λ) dλ` (§3.1, p. 13), combinations in the lexicographic order of figure 1; the source prints 12,780 combinations for `S = 16`, where `C(16, 8)` is 12,870 (Verified: pages of the copy at davidhbailey.com rendered and read, 2026-12-13) |
| Minimum backtest length | D. H. Bailey, J. M. Borwein, M. López de Prado, Q. J. Zhu, "Pseudo-mathematics and financial charlatanism", *Notices of the AMS* 61(5), 2014, Theorem 3.1, eq. (3.2), examples of pp. 9, 11 and 12 (Verified: the authors' copy of 2014-04-01 at carmamaths.org read in a text extraction, 2026-12-13; the AMS copy returned 403) |
| Purged k-fold with embargo | M. López de Prado, *Advances in Financial Machine Learning*, Wiley, 2018, ch. 7 |
| Stationary bootstrap | D. N. Politis, J. P. Romano, *J. of the American Statistical Association* 89(428), 1994, pp. 1303–1313; restated in D. N. Politis, H. White, *Econometric Reviews* 23(1), 2004, §3.1, p. 55 (Verified: §3.1 read in a text extraction, 2026-12-13; the 1994 original was not read) |
| Circular block bootstrap | D. N. Politis, J. P. Romano, in R. LePage, L. Billard (eds.), *Exploring the Limits of Bootstrap*, Wiley, 1992, pp. 263–270; restated in Politis, White 2004, §3.1 (Verified: §3.1 read, 2026-12-13; the 1992 original was not read) |
| Reality Check | H. White, "A reality check for data snooping", *Econometrica* 68(5), 2000, pp. 1097–1126: `V`, p. 1102; `V*`, p. 1104; the p-value `1 − M/N`, p. 1110 (Verified: the copy at users.ssc.wisc.edu read in a text extraction, 2026-12-13) |
| Superior predictive ability (SPA), not implemented (`docs/plans/backlog.md`) | P. R. Hansen, "A test for superior predictive ability", *J. of Business & Economic Statistics* 23(4), 2005 (Verified: no readable copy found, UNC's repository timed out, 2026-12-13) |
| Holm correction, not implemented (`docs/plans/backlog.md`) | S. Holm, *Scandinavian J. of Statistics* 6(2), 1979 (Verified: no readable copy found, a university copy returned 403 and JSTOR a bot challenge, 2026-12-13) |
| Benjamini–Hochberg | Y. Benjamini, Y. Hochberg, *J. of the Royal Statistical Society B* 57(1), 1995, pp. 289–300: procedure (1), p. 293, and the example of §3.2, p. 295, 15 p-values of which four are rejected at `q* = 0.05` (Verified: the copy at dcscience.net read in a text extraction and p. 293 rendered and read, 2026-12-13) |
| Exponentially weighted covariance and correlation | J.P. Morgan/Reuters, *RiskMetrics — Technical Document*, 4th ed., 1996, §5.2.1 (Verified: read 2026-12-14) |
| Ledoit–Wolf shrinkage toward a scaled identity | O. Ledoit, M. Wolf, "A well-conditioned estimator for large-dimensional covariance matrices", *J. of Multivariate Analysis* 88(2), 2004, pp. 365–411, §3.2 (Verified: read 2026-12-14) |
| Cornish–Fisher value at risk and expected shortfall | K. Boudt, B. Peterson, C. Croux, "Estimation and decomposition of downside risk for portfolios with non-normal returns", *J. of Risk* 11(2), 2008/09, pp. 79–103, eq. 12–13, 18–19, Appendix A, Table 1 (Verified: read the published article, 2026-12-15); the value at risk after Zangari (1996), *RiskMetrics Monitor* (Unverified: as Boudt, Peterson and Croux state it; not read) |
| Historical value at risk and expected shortfall | C. Acerbi, D. Tasche, "On the coherence of expected shortfall", *J. of Banking & Finance* 26(7), 2002, Definitions 2.2 and 2.6 (Verified: read arXiv:cond-mat/0104295v5, 2026-12-14) |
| Equal-risk-contribution weights | T. Griveau-Billion, J.-C. Richard, T. Roncalli, "A fast algorithm for computing high-dimensional risk parity portfolios", arXiv:1311.4057v1, 2013, eq. (4) (Verified: read 2026-12-14) |
| Hierarchical-risk-parity weights | M. López de Prado, "Building diversified portfolios that outperform out-of-sample", *J. of Portfolio Management* 42(4), 2016, SSRN 2708678 (version of 2016-05-23), §§2–4 and Appendix A.3 (Verified: read 2026-12-14) |
| Semi-definiteness check of a covariance matrix | N. J. Higham, *Accuracy and Stability of Numerical Algorithms*, 2nd ed., SIAM, 2002, §10.3 (Cholesky factorization of a positive semi-definite matrix with complete pivoting) (Unverified: from memory, not read here; the check's acceptance and refusal are tested directly in `tests/stats_weights.rs`) |

## Streaming indicators

`stream` holds indicators that a caller updates one observation at a time,
such as a trading process fed by market data.

- **One state type per indicator, with a slice form.** `update` takes one
  observation and returns the value: `Rolling` and `EwmaVolatility` return
  `None` until they have enough observations, `Ema` is seeded by its
  first, and `TimeWindow` covers the observations so far, less than its
  span early on; the slice form, `update_all`, runs the same update over a
  series into a slice the caller supplies, after checking every input, so
  an error leaves the state unchanged; a test asserts the two agree bit
  for bit (R10).
- **State parts.** The state reads out as a value with public fields
  (`parts()`), every compensation term included, and is rebuilt from it by
  a constructor that validates it (`from_parts`); the round trip is exact,
  so a caller can persist the state and resume. The parts are `None`
  before the first observation; once there is one, EWMA volatility's
  variance is `None` until the second price gives the first return, so no
  parts pair a variance with no previous price. `from_parts` checks
  values, not history, so it accepts any finite variance that is not
  negative, and a caller can install a prior in place of the first return's
  seed. A window's observations
  stay in the caller's buffer, which the caller persists with the parts.
- **Bounded memory.** A window over the last `n` observations, or over a
  span of time, keeps its observations in a buffer of fixed capacity that
  the caller supplies, and allocates nothing. A count window's buffer
  holds exactly `n` observations, so each one after the `n`-th replaces
  the oldest: that is the window, not an eviction. A time window can hold
  any number of observations in its span, so one that would exceed the
  capacity is an error, never a silent eviction or reallocation.
- **Time.** Time-based indicators take timestamps as integers in a unit
  the caller chooses, with spans and half-lives in the same unit, so time
  arithmetic is exact; a timestamp not later than the previous one is an
  error (two observations at one time have no step between them). Decay
  over an irregular step `Δt` uses the crate's `exp` (*Determinism*).
- **EWMA volatility** takes prices, not returns, so the step of each return
  is known: it averages the variance rate `r² / Δt` with weights that halve
  every half-life of time, so it reduces to the evenly spaced EWMA for
  equal steps and a return over a longer step counts for its length.
- **Numerics.** Running sums use compensated (Neumaier) summation, so adding and
  removing observations over a long stream does not drift. A rolling window
  keeps the sum of its observations, for the sum and mean, and the sums of their
  deviations from a shift and of the squared deviations, for the variance and
  the z-score; each time the buffer wraps the shift becomes the newest
  observation and all three are recomputed from the buffer, and so they are when
  removals cancel the sum of squares to below what Neumaier's `f64::EPSILON²`
  error term allows (outliers leaving the window), so the shift is always in the
  window: the variance `(Σd² − (Σd)²/n) / (n − 1)` keeps its precision for a
  series far from zero with a small spread (a price level), after outliers, and
  over a long drift, and errors do not build up. A fixed shift (the first
  observation) was rejected: an outlier or a stream that moves away from its
  start loses the variance for ever, silently. The sum is not rebuilt from the
  deviations (`Σd + n·K`): with an outlier as the shift, that loses
  `n·|K|·f64::EPSILON`. A time window keeps the sum of its observations and the
  sum of their magnitudes, recomputed when its ring buffer wraps and when
  removals cancel the magnitudes below what Neumaier's error term allows; the
  cancellation is judged against `Σ|xᵢ|`, not `|Σxᵢ|`, so a window that sums to
  about zero does not recompute on every update. Observations are bounded
  (`stream::MAX_OBSERVATION`) so the sums of squares stay finite.

## Platform and toolchain

The moru common rules apply unchanged: supported platforms in
`.moru/rules/code.md`, edition, toolchain and `unsafe` in
`.moru/rules/rust.md`, MSRV in `.moru/rules/versioning.md#msrv`.

## Open questions

- Forward-mode AD (dual numbers) in the Monte Carlo engine and calibration:
  decide when the first engine needs Greeks that bumping serves poorly.
- A model trait, so a model defined outside the crate prices on its
  engines (R8): `engine::fdm::price` takes `model::Gbm` by type; decide
  when a second model exists.
