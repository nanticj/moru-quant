# Repository rules

Rules specific to `moru-quant`. They tighten or extend the moru common rules
(`.moru/rules/`), which apply in full.

- **No crates outside the moru family, permanently, under every feature
  set.** The one crate from outside this workspace is moru-types, a moru
  member, behind the `pricing` feature (`scripts/allowed-deps.txt` lists
  only `moru-types  default`; `docs/design/architecture.md#dependency-policy`).
- Validate inputs once at the API boundary (finite values, vol and time zero or
  positive as each function documents, ordered grids); numerical kernels trust
  their inputs.
- `f64` throughout; no exact float comparison (lint-enforced) — compare to a
  named tolerance.
- Every numerical method documents its accuracy (error bound or convergence
  order) and the tolerance its tests use.
- Results are deterministic as requirement R7 states: the same inputs give
  the same bits on every run, build, thread count and supported target
  (`docs/design/architecture.md#determinism`).
- Model constants, tolerances and grid defaults are named `const`s, citing
  their source (paper, standard) where they come from one.
- Each pricer is tested against at least one independent reference (closed
  form, published value, or a second method) within a stated tolerance;
  vectors live under `crates/moru-quant/tests/`
  (`docs/design/architecture.md#verification`).
- Committed test vectors use generic, made-up market data and product
  parameters.
