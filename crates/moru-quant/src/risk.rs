//! Risk (feature `pricing`): scenario repricing.
//!
//! [`scenario`] reprices a European option under the generalized
//! Black–Scholes–Merton formula ([`crate::analytic::bsm`]) over a grid of
//! spot and volatility shocks, each cell exactly as the scalar functions
//! price its shocked inputs.

pub mod scenario;
