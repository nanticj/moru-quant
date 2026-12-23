//! Call or put.

/// Right conveyed by an option: to buy (call) or to sell (put) the
/// underlying at the strike.
///
/// Exhaustive by design: every vanilla payoff is one of the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OptionType {
    /// Right to buy; payoff `max(S − K, 0)`.
    Call,
    /// Right to sell; payoff `max(K − S, 0)`.
    Put,
}
