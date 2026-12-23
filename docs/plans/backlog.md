# Backlog

Open work only, in priority order; the change that finishes an item removes
it, and finished work is recorded in the code, `CHANGELOG.md` and
`docs/design/`. Small items inline; large items get a one-line entry linking
to a plan in `active/`. Items that need the maintainer start with
**Maintainer:**.

## 1 — Now

Nothing at present.

## 2 — Next

- **Maintainer:** published worked examples, each waiting for its source,
  which the maintainer supplies: the probabilistic Sharpe ratio (Bailey
  and López de Prado, 2012) and a printed implied volatility
  (`docs/design/architecture.md#statistics`, sources;
  `docs/design/architecture.md#implied-volatility`).
  *Done when:* each matches its source's printed example to the printed
  precision, cited next to the value.
- **Maintainer:** `validate`: Hansen's SPA test; Holm correction. Each
  waits for its source, which the maintainer supplies
  (`docs/design/architecture.md#statistics`, sources).
  *Done when:* SPA p-values match an independent committed script with the
  same resampled indices; the Holm correction matches a worked example from
  its source.

## 3 — Later

- `market`: strike × time volatility surface for European options.
  *Done when:* flat, term and strike × time surfaces return their node values
  exactly and match the closed-form definition of their interpolation
  between nodes.
- **Maintainer:** `time`: business-day conventions, and the day counts
  beyond Actual/365 (Fixed) and Business/252. Waits for a primary source,
  which the maintainer supplies
  (`docs/design/architecture.md#dates-and-business-days`).
  *Done when:* each further day-count and business-day convention matches
  its definition in the ISDA 2006 Definitions on cited examples.
- `validate`: a caller-chosen policy for a CSCV trial whose returns are
  constant over a half (one that never traded there): refuse it with
  `Error::ConstantTrial`, the default and the behaviour without the policy,
  or give it a Sharpe ratio of `0` and rank it by that value, ties resolved
  by a stated rule, in sample and out of sample. Leaving such trials out or
  adding noise to them would change the PBO (`Cscv::trials`).
  *Done when:* the policy is a documented input with the refusal as
  default; tests check the PBO of a small matrix with a constant trial
  against a hand-computed value under each policy, ties included.

## 4 — Icebox

Frozen by the maintainer (2026-12-13; the barrier and Monte Carlo items
2026-12-14): no work until the maintainer moves an item back; each keeps
its criteria.

- `engine` + `analytic`: barrier options: the Reiner–Rubinstein closed
  form, the analytic adaptor, and the FDM engine with a barrier that moves
  across the nodes (`docs/design/architecture.md#finite-differences`,
  *Barriers*).
  *Done when:* barrier prices match the published values of Haug (2nd
  ed.) within a stated tolerance; the FDM agrees with the closed form at
  the measured order stated in its docs and is continuous in the barrier's
  level.
- `engine`: the path engine trait (forward evaluation on a path:
  *Engines price products through small traits* in
  `docs/design/architecture.md`); GBM Monte Carlo with reproducible
  parallel streams; Sobol QMC
  *Done when:* a product defined in an integration test implements the
  path trait and prices on the Monte Carlo engine; a seed gives
  bit-identical results for 1, 2 and 8 threads (R7 in
  `docs/design/architecture.md`); Sobol outputs match the published test
  values of their source; a European vanilla agrees with `bsm::price`
  within three standard errors.
- Curve bootstrapping
  *Done when:* a bootstrapped curve reprices every input instrument within
  1e-12 relative; discount factors bootstrapped from a cited published
  example match it to its printed precision.
- `time`: schedules
  *Done when:* schedules match cited examples, including stub periods and
  end-of-month rolls.
- `engine`: step-down autocallable on the 1-asset FDM
  *Done when:* it agrees with the Monte Carlo engine within its statistical
  tolerance.
- `engine`: 2–3 asset ADI FDM
  *Done when:* a two-asset exchange option matches Margrabe's closed form
  (1978) within a stated tolerance; 2- and 3-asset prices agree with the
  Monte Carlo engine within its statistical tolerance; the measured
  convergence order is documented.
- `product` + `engine`: forward, Asian, cliquet, American and convertible
  products, priced by the FDM and Monte Carlo engines
  *Done when:* the analytic adaptor prices a forward equal to its closed form
  within 1e-14 relative, and the FDM and Monte Carlo engines agree with it
  within their stated tolerances; a geometric-average Asian matches its
  closed form (Kemna and Vorst, 1990) within the engine's stated tolerance;
  an American put matches cited published values to their printed precision;
  cliquet and convertible prices agree between the FDM and Monte Carlo
  engines within the Monte Carlo statistical tolerance.
- `rates`: Hull–White 1F, G2++, CIR, JCIR; LMM; `calibrate`
  *Done when:* zero-coupon bond prices match each model's closed form within
  1e-12 relative; cap and swaption prices match cited published values to
  their printed precision; calibration recovers the parameters of prices the
  model generated within a stated tolerance.
- Forward-mode AD in the Monte Carlo engine and calibration
  *Done when:* a dual-number type gives Monte Carlo and calibration
  sensitivities that agree with bump-and-reprice within a stated tolerance,
  and the kernels' `f64` signatures are unchanged.
