//! Pricing engines (feature `pricing`): numerical methods over resolved
//! products and a market snapshot.
//!
//! [`analytic`] prices through the closed forms of [`crate::analytic`];
//! [`fdm`] by finite differences on a grid, for any product that
//! implements [`GridProduct`].

pub mod analytic;
pub mod fdm;
mod grid_product;

pub use grid_product::GridProduct;
