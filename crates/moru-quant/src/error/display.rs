//! The messages of [`Error`]: what failed, the values, and what the
//! caller can do (`.moru/rules/code.md`).

use std::fmt;

use super::Error;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFinite { input, value } => {
                write!(
                    f,
                    "{input} must be a finite number, got {value:?}; pass a finite value"
                )
            }
            Self::NotPositive { input, value } => {
                write!(
                    f,
                    "{input} must be greater than zero, got {value:?}; pass a positive value"
                )
            }
            Self::Negative { input, value } => {
                write!(
                    f,
                    "{input} must be zero or greater, got {value:?}; pass zero or a positive value"
                )
            }
            Self::OutOfRange {
                input,
                value,
                min,
                max,
            } => write!(
                f,
                "{input} must be between {min:?} and {max:?}, got {value:?}; \
                 values outside this range are not supported"
            ),
            Self::StdDevTooSmall { value, min } => write!(
                f,
                "volatility·√T is {value:e}, below the smallest supported {min:e}; \
                 pass zero volatility or time for the intrinsic value, or a larger \
                 volatility or time"
            ),
            Self::ProbabilityOutOfRange { value } => {
                write!(
                    f,
                    "probability must be strictly between 0 and 1, got {value:?}"
                )
            }
            Self::Overflow { quantity } => write!(
                f,
                "{quantity} overflows: it is not a finite f64, or does not fit its \
                 integer type; check the input magnitudes and the units the function \
                 documents"
            ),
            Self::Underflow { quantity } => write!(
                f,
                "{quantity} is below the normal f64 range and has lost precision; \
                 check the input magnitudes and the units the function documents"
            ),
            Self::NoTimeValue => f.write_str(
                "the option has no time value (volatility·√T is zero, the time is too short \
                 for any volatility in the domain, or the price is the intrinsic value), so \
                 its Greeks and implied volatility are not defined; pass a positive \
                 volatility and time, or a price above the intrinsic value",
            ),
            Self::PriceOutsideBounds { value, min, max } => write!(
                f,
                "option price must be at least the discounted intrinsic value {min:?} and \
                 below {max:?}, got {value:?}; check the price and the option type"
            ),
            Self::NotConverged { iterations } => write!(
                f,
                "the search did not converge within {iterations} iterations; report the \
                 inputs, since the bound is not expected to be reached"
            ),
            Self::InvalidPrice { index, value } => write!(
                f,
                "price at index {index} must be a finite number greater than zero, \
                 got {value:?}; repair or remove that observation"
            ),
            Self::InconsistentBar {
                index,
                open,
                high,
                low,
                close,
            } => write!(
                f,
                "bar at index {index} must have low <= open, close <= high, got open {open:?}, \
                 high {high:?}, low {low:?}, close {close:?}; repair or remove that bar"
            ),
            Self::InvalidElement {
                input,
                index,
                value,
                min,
                max,
            } => write!(
                f,
                "{input} at index {index} must be a finite number from {min:?} to {max:?}, \
                 got {value:?}; repair or remove that element"
            ),
            Self::InvalidReturn { index, value } => write!(
                f,
                "return at index {index} must be a finite number of magnitude at most \
                 {max:e}, and a simple return must be -1 or greater, got {value:?}; repair \
                 or remove that observation",
                max = crate::stats::MAX_RETURN
            ),
            Self::ZeroDenominator {
                statistic,
                denominator,
            } => write!(
                f,
                "{statistic} is not defined for these inputs: their {denominator} is zero; \
                 pass inputs whose {denominator} is not zero"
            ),
            Self::CountTooSmall { input, value, min } => write!(
                f,
                "{input} must be at least {min}, got {value}; pass a larger count"
            ),
            Self::CountTooLarge { input, value, max } => write!(
                f,
                "{input} must be at most {max}, got {value}; pass a smaller count"
            ),
            Self::NotEven { input, value } => {
                write!(f, "{input} must be even, got {value}; pass an even count")
            }
            Self::ConstantTrial { trial } => write!(
                f,
                "trial {trial} has the same return in every period of one half of the \
                 periods, so its Sharpe ratio there is not defined; remove that trial \
                 (a trial that never trades), or pass more periods"
            ),
            Self::EmptyTrainingSet { split } => write!(
                f,
                "split {split} has no training observations after purging and the embargo; \
                 pass more observations, or fewer folds, a shorter label horizon or a \
                 shorter embargo"
            ),
            Self::InvalidObservation { index, value } => write!(
                f,
                "observation at index {index} must be a finite number within the range \
                 the indicator documents, got {value:?}; repair or remove that observation"
            ),
            Self::TimeNotIncreasing { previous, time } => write!(
                f,
                "timestamp {time} is not later than the previous {previous}; pass \
                 observations in increasing time order, one per timestamp"
            ),
            Self::LengthMismatch { expected, actual } => write!(
                f,
                "a slice has the wrong length: expected {expected}, got {actual}; pass \
                 slices of the lengths the function documents"
            ),
            Self::WindowFull { capacity, time } => write!(
                f,
                "observation at time {time} does not fit: the window would hold more than \
                 the buffer's capacity of {capacity}; pass a larger buffer, a shorter \
                 span, or fewer observations per span"
            ),
            Self::InvalidParts { reason } => write!(
                f,
                "state parts are not valid: {reason}; pass parts read out by `parts()`, \
                 with the buffer the state used"
            ),
            Self::NotSymmetric { row, column } => write!(
                f,
                "matrix entry ({row}, {column}) differs from entry ({column}, {row}); pass an \
                 exactly symmetric matrix, such as one from stats::covariance"
            ),
            Self::NotPositiveSemidefinite => f.write_str(
                "the covariance matrix is not positive semi-definite, or gives a portfolio \
                 a variance that is not positive (singular, or too close to it); pass a \
                 positive-definite matrix, such as stats::ledoit_wolf's",
            ),
            Self::ToleranceNotReached {
                sweeps,
                residual,
                tolerance,
            } => write!(
                f,
                "stopped after {sweeps} sweeps with a residual of {residual:e}, not within \
                 {tolerance:e}; raise the sweep limit, or pass a better-conditioned matrix"
            ),
            Self::TooFewObservations { required, actual } => write!(
                f,
                "need at least {required} observations, got {actual}; pass a longer series \
                 (the function's documentation says what it counts)"
            ),
            #[cfg(feature = "pricing")]
            Self::Date(error) => fmt::Display::fmt(error, f),
            #[cfg(feature = "pricing")]
            Self::ClockMismatch { snapshot, clocks } => write!(
                f,
                "the discount clock {clocks:?} of the clocks or the resolved product differs \
                 from the market snapshot's {snapshot:?}, which its curves' node times use; \
                 resolve and price on the snapshot's discount clock"
            ),
            #[cfg(feature = "pricing")]
            Self::ValuationDateMismatch { resolved, snapshot } => write!(
                f,
                "the product was resolved against valuation date {resolved}, but the market \
                 snapshot's is {snapshot}; resolve it against a snapshot of the date it is \
                 priced at"
            ),
            Self::DateOutOfRange { operation } => write!(
                f,
                "{operation} gives a date outside 0001-01-01 to 9999-12-31; pass a nearer \
                 date or a smaller count"
            ),
        }
    }
}
