//! # moru-quant
//!
//! Rust library for quantitative finance: derivatives valuation, statistics for
//! backtest validation, performance and risk, and streaming indicators, with no
//! I/O.
//!
//! The module layout and the decisions behind it are described in
//! [`docs/design/architecture.md`](https://github.com/nanticj/moru-quant/blob/main/docs/design/architecture.md)
//! in the repository.
//!
//! ## API map
//!
//! | Module | Purpose | Start from |
//! |---|---|---|
//! | [`math`] | Special functions: exponential and logarithm with the same bits on every target; standard normal PDF, CDF, inverse CDF, with batch forms over slices; Philox4x32-10 random streams | [`math::elementary::exp`], [`math::normal::cdf`] or [`math::normal::cdf_batch`], [`math::random::Philox::new`] |
//! | [`estimate`] | Volatility estimators over price series: close-to-close; Parkinson, Garman–Klass, Rogers–Satchell and Yang–Zhang over open / high / low / close bars; annualization | [`estimate::close_to_close`] or a range-based estimator over [`estimate::Bar`]s, then [`estimate::annualize`] |
//! | [`stats`] | Statistics of return series: mean, standard deviation, skewness, excess kurtosis; Sharpe, probabilistic Sharpe, deflated Sharpe, Sortino and Calmar ratios; drawdown and its duration; hit rate; annualization; sample and exponentially weighted covariance and correlation matrices; Ledoit–Wolf shrinkage; historical and Cornish–Fisher value at risk and expected shortfall; inverse-volatility, equal-risk-contribution and hierarchical-risk-parity weights; volatility-targeting leverage | [`stats::Returns::new`], then [`stats::sharpe_ratio`] and the other statistics; [`stats::SharpeEstimate::of`] (or [`stats::SharpeEstimate::new`] from published figures) for [`stats::probabilistic_sharpe_ratio_of`], and with [`stats::Trials::new`] for [`stats::deflated_sharpe_ratio`]; [`stats::CovarianceMatrix::new`] for the weights |
//! | [`validate`] | Backtest validation: walk-forward and purged k-fold splits into training and test ranges; probability of backtest overfitting (CSCV); stationary and circular block bootstrap; White's Reality Check; the Benjamini–Hochberg correction; minimum backtest length | [`validate::walk_forward`], [`validate::purged_k_fold`], [`validate::probability_of_backtest_overfitting`], [`validate::bootstrap`], [`validate::reality_check`], [`validate::benjamini_hochberg`], [`validate::minimum_backtest_length`] |
//! | [`stream`] | Streaming indicators updated one observation at a time, with slice forms and state parts that restore exactly: EMA, EWMA volatility over irregular time steps, rolling sum, mean, standard deviation and z-score, sum and mean over a span of time | [`stream::Ema::new`], [`stream::EwmaVolatility::new`], [`stream::Rolling::new`], [`stream::TimeWindow::new`] |
//! | [`analytic`] | Closed-form prices, Greeks and implied volatility: generalized Black–Scholes–Merton, digitals included; forward prices and implied cost of carry; batch forms over slices of inputs of all but the digitals | [`analytic::bsm::Inputs::new`] from [`analytic::bsm::Parameters`], then [`analytic::bsm::price`] or [`analytic::bsm::greeks`]; [`analytic::bsm::implied_volatility`] from [`analytic::bsm::Quote`]; [`analytic::forward::price`] and [`analytic::forward::implied_cost_of_carry`]; in bulk, [`analytic::bsm::price_batch`] over a slice of [`analytic::bsm::Parameters`] and the other `*_batch` functions |
//! | `market` (feature `pricing`) | Discount curves (discount factors, zero rates and forward rates between node times) and the market snapshot of one underlying | `market::DiscountCurve::new`, `market::Snapshot::new` |
//! | `engine` (feature `pricing`) | Pricing engines over resolved products and a snapshot: the analytic adaptor onto `analytic::bsm`; finite differences for any product implementing the grid trait | `engine::analytic::price` and `engine::analytic::price_digital`, `engine::fdm::price` with `engine::GridProduct` |
//! | `model` (feature `pricing`) | Models of the underlying over a snapshot: geometric Brownian motion | `model::Gbm::new` |
//! | `product` (feature `pricing`) | Products in dates resolved against a snapshot and clocks into times and cash flows: European vanilla and digital | `product::EuropeanVanilla::resolve`, `product::EuropeanDigital::resolve` |
//! | `risk` (feature `pricing`) | Scenario repricing: generalized BSM prices and Greeks over a spot × volatility grid of shocks | `risk::scenario::bsm_prices` and `risk::scenario::bsm_greeks` with two `risk::scenario::Axis` |
//! | `time` (feature `pricing`) | Business-day calendars over caller-supplied holidays, day-count conventions and model clocks (discount and variance time), over `moru_types::time::Date` | `time::Calendar::new`, `time::DayCount::year_fraction`, `time::Clocks::times` |
//!
//! Every fallible function returns [`Error`], which names the rejected
//! input and its value, or the derived quantity that is not representable
//! or has lost precision, where there is one.
//!
//! ## Example
//!
//! ```
//! use moru_quant::analytic::bsm::{self, Inputs, Parameters};
//! use moru_quant::analytic::OptionType;
//!
//! // Futures option (Black 1976): cost of carry b = 0. Expected price from
//! // E. G. Haug, The Complete Guide to Option Pricing Formulas, 2nd ed.,
//! // §1.1.3 (Unverified: not rechecked against print, 2026-12-23).
//! let inputs = Inputs::new(Parameters {
//!     spot: 19.0,
//!     strike: 19.0,
//!     rate: 0.10,
//!     cost_of_carry: 0.0,
//!     volatility: 0.28,
//!     time: 0.75,
//! })?;
//! let call = bsm::price(OptionType::Call, &inputs);
//! assert!((call - 1.7011).abs() < 5e-5);
//! # Ok::<(), moru_quant::Error>(())
//! ```

pub mod analytic;
#[cfg(feature = "pricing")]
pub mod engine;
mod error;
pub mod estimate;
#[cfg(feature = "pricing")]
pub mod market;
pub mod math;
#[cfg(feature = "pricing")]
pub mod model;
#[cfg(feature = "pricing")]
pub mod product;
#[cfg(feature = "pricing")]
pub mod risk;
pub mod stats;
pub mod stream;
#[cfg(feature = "pricing")]
pub mod time;
pub mod validate;

pub use error::{Error, Input};
