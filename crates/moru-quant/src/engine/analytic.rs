//! The analytic adaptor: a resolved product and a market snapshot mapped
//! onto the Tier K closed forms
//! (`docs/design/architecture.md#products-are-resolved-before-pricing`).

use crate::analytic::bsm;
use crate::error::Error;
use crate::market::Snapshot;
use crate::product::{DigitalPayout, ResolvedDigital, ResolvedEuropean};
use crate::time::{DiscountTime, VarianceTime};

/// The price of a European vanilla on `market`, by generalized BSM.
///
/// With `T_d` the expiry's discount time and `T_v` its variance time, it
/// is [`bsm::price`] at time `T_d`, risk-free rate `r` and dividend yield
/// `q` the zero rates of the discount and dividend curves at `T_d`, cost
/// of carry `b = r − q`, and volatility `σ·√(T_v / T_d)`: the same total
/// variance `σ²·T_v`, accrued on the variance clock. A variance time of
/// zero, such as a weekend under a trading-day clock, gives volatility 0,
/// so the price is the discounted intrinsic value on the forward; an
/// expiry on the valuation date (`T_d = 0`, so `T_v = 0`) gives the
/// intrinsic value.
///
/// # Errors
///
/// - [`Error::ValuationDateMismatch`] or [`Error::ClockMismatch`] if
///   `market` has another valuation date or discount clock than the
///   snapshot `option` was resolved against;
/// - [`Error::OutOfRange`] for [`crate::Input::DiscountTime`] if the
///   expiry is past the last node of either curve;
/// - the errors of [`bsm::Inputs::new`] if `r`, `b` or the volatility
///   leave the `bsm` domain (an interpolated rate past
///   [`bsm::MAX_RATE`] by rounding, `|r − q| > MAX_RATE`, a ratio
///   `T_v/T_d` that lifts the volatility past [`bsm::MAX_VOLATILITY`]), or
///   if `σ·√T_v` is positive but below [`bsm::MIN_STD_DEV`].
///
/// # Accuracy
///
/// Exactly [`bsm::price`] on those parameters; the zero rates carry the
/// curves' documented error (`docs/design/architecture.md#discount-curves`).
///
/// # Examples
///
/// ```
/// use moru_quant::analytic::OptionType;
/// use moru_quant::engine::analytic;
/// use moru_quant::market::{CurveInterpolation, DiscountCurve, Snapshot, SnapshotParameters};
/// use moru_quant::product::EuropeanVanilla;
/// use moru_quant::time::{Clocks, DiscountClock};
/// use moru_types::time::Date;
///
/// let market = Snapshot::new(SnapshotParameters {
///     valuation_date: Date::new(2024, 1, 2)?,
///     clock: DiscountClock::Actual365Fixed,
///     spot: 100.0,
///     volatility: 0.2,
///     discount: DiscountCurve::new(&[1.0], &[0.96], CurveInterpolation::LogLinearDiscount)?,
///     dividend: DiscountCurve::new(&[1.0], &[0.99], CurveInterpolation::LogLinearDiscount)?,
/// })?;
/// let option = EuropeanVanilla::new(OptionType::Call, 100.0, Date::new(2024, 7, 1)?)?
///     .resolve(&market, &Clocks::single(DiscountClock::Actual365Fixed))?;
/// let price = analytic::price(&option, &market)?;
/// assert!(price > 0.0 && price < 100.0);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn price(option: &ResolvedEuropean, market: &Snapshot) -> Result<f64, Error> {
    option.check_snapshot(market)?;
    let inputs = inputs(
        market,
        option.expiry(),
        option.variance_time(),
        option.strike(),
    )?;
    Ok(bsm::price(option.option_type(), &inputs))
}

/// The price of a European digital on `market`, by generalized BSM:
/// [`bsm::cash_or_nothing`] or [`bsm::asset_or_nothing`] on the
/// parameters [`price`] maps a vanilla to. With no variance left (a digital
/// expiring on the valuation date, for one) and the forward at the strike
/// it is their limit, half the payout, where
/// [`ResolvedDigital::payoff`] pays nothing.
///
/// # Errors
///
/// As [`price`].
///
/// # Accuracy
///
/// As [`price`].
///
/// # Examples
///
/// ```
/// use moru_quant::analytic::OptionType;
/// use moru_quant::engine::analytic;
/// use moru_quant::market::{CurveInterpolation, DiscountCurve, Snapshot, SnapshotParameters};
/// use moru_quant::product::{DigitalPayout, EuropeanDigital};
/// use moru_quant::time::{Clocks, DiscountClock};
/// use moru_types::time::Date;
///
/// let market = Snapshot::new(SnapshotParameters {
///     valuation_date: Date::new(2024, 1, 2)?,
///     clock: DiscountClock::Actual365Fixed,
///     spot: 100.0,
///     volatility: 0.2,
///     discount: DiscountCurve::new(&[1.0], &[0.96], CurveInterpolation::LogLinearDiscount)?,
///     dividend: DiscountCurve::new(&[1.0], &[0.99], CurveInterpolation::LogLinearDiscount)?,
/// })?;
/// let option = EuropeanDigital::new(OptionType::Call, DigitalPayout::Cash, 100.0, Date::new(2024, 7, 1)?)?
///     .resolve(&market, &Clocks::single(DiscountClock::Actual365Fixed))?;
/// let price = analytic::price_digital(&option, &market)?;
/// assert!(price > 0.0 && price < 1.0);
/// # Ok::<(), moru_quant::Error>(())
/// ```
pub fn price_digital(option: &ResolvedDigital, market: &Snapshot) -> Result<f64, Error> {
    option.check_snapshot(market)?;
    let inputs = inputs(
        market,
        option.expiry(),
        option.variance_time(),
        option.strike(),
    )?;
    Ok(match option.payout() {
        DigitalPayout::Cash => bsm::cash_or_nothing(option.option_type(), &inputs),
        DigitalPayout::Asset => bsm::asset_or_nothing(option.option_type(), &inputs),
    })
}

/// The `bsm` inputs of an option at `strike` expiring at `expiry`, with
/// `variance_time` to expiry, on `market` (see [`price`]).
fn inputs(
    market: &Snapshot,
    expiry: DiscountTime,
    variance_time: VarianceTime,
    strike: f64,
) -> Result<bsm::Inputs, Error> {
    let rate = market.discount().zero_rate(expiry)?;
    let dividend_yield = market.dividend().zero_rate(expiry)?;
    let (discount_time, variance_time) = (expiry.years(), variance_time.years());
    // T_d = 0 only on the valuation date, where T_v = 0 too; any volatility
    // then gives the intrinsic value, and the ratio would be 0/0.
    let volatility = if discount_time > 0.0 {
        market.volatility() * (variance_time / discount_time).sqrt()
    } else {
        0.0
    };
    bsm::Inputs::new(bsm::Parameters {
        spot: market.spot(),
        strike,
        rate,
        cost_of_carry: rate - dividend_yield,
        volatility,
        time: discount_time,
    })
}
