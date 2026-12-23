//! Helpers shared by the integration tests: deterministic random draws
//! (`rng`), `analytic::bsm` inputs and checks (`bsm`), finite-difference
//! snapshots, grids and products (`fdm`), the golden bit
//! vectors (`golden`), and reference-vector files (`vectors`).

#![allow(dead_code, reason = "each test target uses only some of these helpers")]

pub(crate) mod bsm;
#[cfg(feature = "pricing")]
pub(crate) mod fdm;
pub(crate) mod golden;
pub(crate) mod rng;
pub(crate) mod vectors;
