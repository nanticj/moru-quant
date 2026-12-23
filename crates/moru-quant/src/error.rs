//! The crate's error type, returned when an input fails validation at the
//! API boundary or a result cannot be computed from valid inputs.

mod check;
mod display;
mod input;

pub(crate) use check::{
    at_least, at_most, elements_within, finite, non_negative, positive, same_length, scaled, within,
};
// Only `market` and `engine` check one element at a time.
#[cfg(feature = "pricing")]
pub(crate) use check::element_within;
pub use input::Input;

/// An input rejected at the API boundary, or a result that valid inputs
/// do not define or `f64` cannot represent.
///
/// Every variant names the offending input and its value, or the derived
/// quantity that is not representable or has lost precision, where there
/// is one, so the caller can report it.
///
/// Each variant with named fields is `#[non_exhaustive]`, so a later field
/// is not a breaking change: match it with `..`. Only the crate constructs
/// such a variant. `Error::Date` (feature `pricing`) wraps
/// `moru_types::time::DateError` and comes from it by `From`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// The input is `NaN` or infinite.
    #[non_exhaustive]
    NotFinite {
        /// Which input.
        input: Input,
        /// The value passed.
        value: f64,
    },
    /// The input must be greater than zero.
    #[non_exhaustive]
    NotPositive {
        /// Which input.
        input: Input,
        /// The value passed.
        value: f64,
    },
    /// The input must be zero or greater.
    #[non_exhaustive]
    Negative {
        /// Which input.
        input: Input,
        /// The value passed.
        value: f64,
    },
    /// The input is outside the range the function supports.
    #[non_exhaustive]
    OutOfRange {
        /// Which input.
        input: Input,
        /// The value passed.
        value: f64,
        /// The smallest value accepted.
        min: f64,
        /// The largest value accepted.
        max: f64,
    },
    /// Volatility and time are positive, but the total standard deviation
    /// `σ·√T` is below the smallest the function supports.
    #[non_exhaustive]
    StdDevTooSmall {
        /// `σ·√T` from the inputs passed.
        value: f64,
        /// The smallest positive `σ·√T` accepted.
        min: f64,
    },
    /// A probability is not strictly between `0` and `1`.
    #[non_exhaustive]
    ProbabilityOutOfRange {
        /// The value passed.
        value: f64,
    },
    /// The inputs are individually valid but a quantity derived from them
    /// is not a finite `f64` (for example `volatility·√periods_per_year` in
    /// [`crate::estimate::annualize`] beyond `f64::MAX`), or an integer
    /// derived from them does not fit its type (for example
    /// `train + label_horizon + test` in [`crate::validate::walk_forward`]
    /// beyond `usize::MAX`).
    #[non_exhaustive]
    Overflow {
        /// The derived quantity, by name or as a formula.
        quantity: &'static str,
    },
    /// The inputs are individually valid but a non-zero quantity derived
    /// from them is below the normal `f64` range, where it has lost
    /// precision (for example `volatility·√periods_per_year` in
    /// [`crate::estimate::annualize`] below `f64::MIN_POSITIVE`).
    #[non_exhaustive]
    Underflow {
        /// The derived quantity, by name or as a formula.
        quantity: &'static str,
    },
    /// The option has no time value: its total standard deviation `σ·√T`
    /// is zero (zero volatility or zero time), so its sensitivities to
    /// spot, volatility and time are not defined; or its price is its
    /// discounted intrinsic value, or its time too short for any volatility
    /// in the domain, so no volatility is implied.
    NoTimeValue,
    /// An option price is outside the no-arbitrage range: below the
    /// discounted intrinsic value, or at or above the discounted spot (call)
    /// or strike (put), which no finite volatility reaches.
    #[non_exhaustive]
    PriceOutsideBounds {
        /// The price passed.
        value: f64,
        /// The discounted intrinsic value, the smallest price accepted.
        min: f64,
        /// The bound the price must stay below.
        max: f64,
    },
    /// An iterative search stopped at its iteration bound without meeting
    /// its tolerance.
    #[non_exhaustive]
    NotConverged {
        /// The number of iterations taken.
        iterations: u32,
    },
    /// A price in a series is not a finite number greater than zero, so the
    /// log return through it is not defined.
    #[non_exhaustive]
    InvalidPrice {
        /// Position of the price in the slice passed.
        index: usize,
        /// The value at that position.
        value: f64,
    },
    /// A price bar's prices are each valid, but its low is above its open
    /// or close, or its high below one of them.
    #[non_exhaustive]
    InconsistentBar {
        /// Position of the bar in the slice passed.
        index: usize,
        /// The bar's open.
        open: f64,
        /// The bar's high.
        high: f64,
        /// The bar's low.
        low: f64,
        /// The bar's close.
        close: f64,
    },
    /// A return in a series is not finite, is larger in magnitude than
    /// [`crate::stats::MAX_RETURN`], or is a simple return below `−1`, a
    /// loss of more than everything invested.
    #[non_exhaustive]
    InvalidReturn {
        /// Position of the return in the slice passed.
        index: usize,
        /// The value at that position.
        value: f64,
    },
    /// An element of a slice input is not a finite number in its stated
    /// range.
    #[non_exhaustive]
    InvalidElement {
        /// The input the slice holds.
        input: Input,
        /// Position of the element in the slice passed.
        index: usize,
        /// The value at that position.
        value: f64,
        /// The smallest value accepted.
        min: f64,
        /// The largest value accepted.
        max: f64,
    },
    /// A statistic divides by a quantity of its inputs that is zero, so it
    /// is not defined for them (a Sharpe ratio of a constant series, or a
    /// probabilistic Sharpe ratio of stated figures whose standard error is
    /// zero).
    #[non_exhaustive]
    ZeroDenominator {
        /// The statistic asked for.
        statistic: &'static str,
        /// The quantity that is zero.
        denominator: &'static str,
    },
    /// A count is below the smallest the function accepts.
    #[non_exhaustive]
    CountTooSmall {
        /// Which input.
        input: Input,
        /// The value passed.
        value: usize,
        /// The smallest value accepted, or the one the function's *Errors*
        /// section describes where that depends on the other inputs.
        min: usize,
    },
    /// A count is above the largest the function accepts, which bounds its
    /// work.
    #[non_exhaustive]
    CountTooLarge {
        /// Which input.
        input: Input,
        /// The value passed.
        value: usize,
        /// The largest value accepted.
        max: usize,
    },
    /// A count must be even and is odd.
    #[non_exhaustive]
    NotEven {
        /// Which input.
        input: Input,
        /// The value passed.
        value: usize,
    },
    /// A trial's returns are all equal over the periods a statistic is
    /// computed on, so its Sharpe ratio there is not defined.
    #[non_exhaustive]
    ConstantTrial {
        /// Position of the trial, from `0`.
        trial: usize,
    },
    /// A split has no training observations left once the observations
    /// near its test range are purged and embargoed.
    #[non_exhaustive]
    EmptyTrainingSet {
        /// Position of the split, from `0`, in the order they are produced.
        split: usize,
    },
    /// An observation in a slice is `NaN`, infinite, or outside the range
    /// the indicator documents.
    #[non_exhaustive]
    InvalidObservation {
        /// Position of the observation in the slice passed.
        index: usize,
        /// The value at that position.
        value: f64,
    },
    /// A timestamp is not later than the one before it.
    #[non_exhaustive]
    TimeNotIncreasing {
        /// The timestamp before it.
        previous: i64,
        /// The timestamp passed.
        time: i64,
    },
    /// A slice does not have the length the function needs: that of the
    /// input it pairs up with, or a size computed from the inputs (such as
    /// `k²` for a `k × k` matrix).
    #[non_exhaustive]
    LengthMismatch {
        /// The length needed.
        expected: usize,
        /// The length passed.
        actual: usize,
    },
    /// A time window's buffer is full: an observation would make it hold
    /// more observations than its capacity.
    #[non_exhaustive]
    WindowFull {
        /// The buffer's capacity.
        capacity: usize,
        /// The timestamp of the observation that did not fit.
        time: i64,
    },
    /// The parts of a streaming indicator's state do not describe a state
    /// it can hold with the buffer passed.
    #[non_exhaustive]
    InvalidParts {
        /// What is wrong, naming the field.
        reason: &'static str,
    },
    /// A matrix that must be symmetric is not: entry `(row, column)`
    /// differs from entry `(column, row)`.
    #[non_exhaustive]
    NotSymmetric {
        /// Row of the first entry that differs from its mirror, in
        /// row-major order of the upper triangle.
        row: usize,
        /// Its column.
        column: usize,
    },
    /// A covariance matrix is not positive semi-definite within its
    /// tolerance, or gave a portfolio a variance that is zero, negative or
    /// not a number: the matrix is singular, or too close to it for the
    /// weights asked for.
    NotPositiveSemidefinite,
    /// An iteration stopped at its limit of sweeps, or on a value that is
    /// not a number, before its result was within the tolerance; the last
    /// iterate is not returned.
    #[non_exhaustive]
    ToleranceNotReached {
        /// Sweeps taken.
        sweeps: u32,
        /// The error measure reached, which may be `NaN`.
        residual: f64,
        /// The tolerance it had to reach.
        tolerance: f64,
    },
    /// A series is shorter than the computation needs.
    #[non_exhaustive]
    TooFewObservations {
        /// The fewest observations accepted.
        required: usize,
        /// The number passed.
        actual: usize,
    },
    /// A date could not be made (feature `pricing`): converted by `?` from
    /// the error of a `moru_types::time::Date` constructor, so date and
    /// calendar code can share one error type. It displays the date error's
    /// message, and has no source.
    #[cfg(feature = "pricing")]
    Date(moru_types::time::DateError),
    /// A discount clock differs from the one the market snapshot's curves
    /// use (feature `pricing`): that of the clocks a product is resolved
    /// with, or of the snapshot a resolved product is priced on. The curves
    /// would be read at times of another convention.
    #[cfg(feature = "pricing")]
    #[non_exhaustive]
    ClockMismatch {
        /// The discount clock of the snapshot's curves.
        snapshot: crate::time::DiscountClock,
        /// The discount clock of the clocks passed, or the one the product
        /// was resolved with.
        clocks: crate::time::DiscountClock,
    },
    /// A resolved product is priced against a market snapshot of another
    /// valuation date than the one it was resolved against (feature
    /// `pricing`): its times would be measured from the wrong date.
    #[cfg(feature = "pricing")]
    #[non_exhaustive]
    ValuationDateMismatch {
        /// The valuation date the product was resolved against.
        resolved: moru_types::time::Date,
        /// The valuation date of the snapshot passed.
        snapshot: moru_types::time::Date,
    },
    /// A date computed from valid inputs falls outside 0001-01-01 to
    /// 9999-12-31 (returned only with feature `pricing`).
    #[non_exhaustive]
    DateOutOfRange {
        /// The function that computed it.
        operation: &'static str,
    },
}

// No variant names a source: `Date` displays the date error's own message,
// so naming that error as its source would print the message twice.
impl std::error::Error for Error {}

#[cfg(feature = "pricing")]
impl From<moru_types::time::DateError> for Error {
    fn from(error: moru_types::time::DateError) -> Self {
        Self::Date(error)
    }
}
