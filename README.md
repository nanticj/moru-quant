# moru-quant

Rust library for quantitative finance: derivatives valuation, statistics for
backtest validation, performance and risk, and streaming indicators, with no
I/O.

> **Status: pre-alpha.** *Scope* lists what `develop` implements; the API
> may change in any release.

<!-- >>> moru:about — generated from the moru repository; do not edit here. -->
*moru* is a family of libraries. The name is Korean for *anvil*: the
block that other tools are forged on. Every moru library follows the same
priorities, in order: correctness and security, performance, minimal
external dependencies.
Family home: [nanticj/moru](https://github.com/nanticj/moru).
<!-- <<< moru:about -->

## Principles

1. **Correctness and security.** Every pricer is checked against
   independent reference values with a documented tolerance; numerical
   methods state their accuracy and convergence order; no `unsafe` code.
2. **Performance.** Cache-friendly grids, no allocation in inner loops,
   parallel work whose results do not depend on the thread count.
3. **Minimal external dependencies.** None outside the moru family,
   permanently (moru-types, under the `pricing` feature): everything else
   the crate needs — special functions, linear algebra, random number
   generation — is implemented in it.

## Scope

- Black–Scholes–Merton, Black-76, generalized BSM; Greeks; implied
  volatility; cash- and asset-or-nothing digitals
- Forward prices under a cost of carry, and the cost of carry a forward
  price implies
- Batch forms of the vanilla option, forward and standard normal kernels
  over slices of inputs, one result per element
- Volatility estimation: close-to-close; Parkinson, Garman–Klass,
  Rogers–Satchell and Yang–Zhang over open / high / low / close bars
- Pseudo-random numbers: Philox4x32-10 streams keyed by a seed and a
  stream id, the same on every thread and target
- Return statistics: mean, standard deviation, skewness, excess kurtosis;
  Sharpe, probabilistic Sharpe, deflated Sharpe, Sortino and Calmar
  ratios; maximum drawdown and its duration; hit rate; annualization;
  sample and exponentially weighted (RiskMetrics) covariance and
  correlation matrices; Ledoit–Wolf shrinkage toward a scaled identity;
  historical and Cornish–Fisher value at risk and expected shortfall;
  inverse-volatility, equal-risk-contribution and hierarchical-risk-parity
  weights; volatility-targeting leverage
- Backtest validation: walk-forward and purged k-fold splits with an
  embargo; probability of backtest overfitting by CSCV; stationary and
  circular block bootstrap; White's Reality Check; the Benjamini–Hochberg
  correction; minimum backtest length
- Streaming indicators: EMA, EWMA volatility over irregular time steps,
  rolling sum, mean, standard deviation and z-score over the last `n`
  observations, and sum and mean over a span of time, with slice forms
  and state parts that restore exactly
- Business-day calendars and day-count conventions over the civil dates of
  moru-types: business-day arithmetic over caller-supplied holidays,
  Actual/365 (Fixed) and Business/252
- Model clocks: discount time and variance time of a date, a trading-day
  variance clock over the caller's calendar
- Discount curves: discount factors, zero rates and forward rates,
  interpolated linearly in the zero rate or in the log discount factor
- Market snapshot of one underlying: spot, flat volatility, discount and
  dividend curves at a valuation date
- European vanilla and digital (cash- or asset-or-nothing) options
  resolved against a snapshot into times on both clocks, for engines that
  do no date arithmetic, and priced by generalized BSM with the
  volatility mapped across the two clocks
- Finite-difference pricing of one underlying under GBM (Crank–Nicolson
  in the log spot over its forward, Rannacher steps, a digital's jump
  averaged over its node's cell), for any product that implements the public
  grid trait, European vanillas and digitals included
- Scenario repricing: generalized BSM prices and Greeks over a grid of
  relative or absolute spot and volatility shocks, each cell as the
  scalar functions price it

<!-- >>> moru:development — generated from the moru repository; do not edit here. -->
## Development

Developed by Claude Code sessions under the
[moru common rules](https://github.com/nanticj/moru/blob/main/.moru/rules/README.md).
Every change passes the same mechanical gates (`just verify`) and an
independent review before it merges. Releases, pushes, distributions,
abandoning a release and rewriting pushed history each start only at
the maintainer's request.
<!-- <<< moru:development -->

<!-- >>> moru:license — generated from the moru repository; do not edit here. -->
## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
<!-- <<< moru:license -->
