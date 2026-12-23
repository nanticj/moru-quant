//! Closed-form option prices and Greeks, and forward prices.

pub mod bsm;
pub mod forward;
mod option_type;

pub use option_type::OptionType;
