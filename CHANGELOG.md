# Changelog

All notable changes to this project are documented here. The format is based
on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
follows the versioning rules in `.moru/rules/versioning.md`.

## [0.1.0]

### Added

- Generalized Black–Scholes–Merton prices, Greeks and implied volatility,
  digitals, and forward prices
- Standard normal functions and elementary functions that give the same
  bits on every supported target; Philox4x32-10 random streams
- Batch forms of the vanilla option, forward and standard normal functions over
  slices of inputs
- Volatility estimators over close prices and open / high / low / close
  bars
- Return statistics, covariance and its shrinkage, tail risk and
  portfolio weights (`stats`)
- Backtest validation: cross-validation splits, probability of backtest
  overfitting, block bootstrap, White's Reality Check, multiple-testing
  correction and minimum backtest length (`validate`)
- Streaming indicators with slice forms and state parts that restore exactly
  (`stream`)
- Feature `pricing`: business-day calendars, day counts and model clocks
  over moru-types' dates, discount curves, market snapshots, European
  vanilla and digital products, analytic and finite-difference engines,
  and scenario repricing
- Typed errors (`Error`, `Input`)
