//! A discount curve: discount factors at node times, interpolated between
//! them (`docs/design/architecture.md#discount-curves`).

use crate::analytic::bsm::MAX_TIME;
use crate::analytic::forward;
use crate::error::{self, Error, Input};
use crate::math::elementary;
use crate::time::DiscountTime;

/// Fewest nodes a curve accepts: one node defines a flat curve up to it.
const MIN_NODES: usize = 1;

/// Earliest node time a curve accepts, in years: about 32 milliseconds.
/// A discount factor is accepted within its rounding, `O(ε)`, so a node's
/// exact zero rate `−ln(P_i)/t_i` can pass
/// [`MAX_RATE`](crate::analytic::bsm::MAX_RATE) by `O(ε/t_i)`; at this
/// time that is below `1e-6`, while near the smallest `f64` it would be
/// unbounded and the curve would return `0` or `∞` between nodes.
pub const MIN_NODE_TIME: f64 = 1e-9;

/// How a [`DiscountCurve`] interpolates between its nodes.
///
/// Both keep the zero rate flat from time `0` to the first node, so the
/// discount factor at time `0` is `1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CurveInterpolation {
    /// The zero rate is linear in time between nodes:
    /// `r(t) = r_i + (t − t_i)/(t_{i+1} − t_i)·(r_{i+1} − r_i)`, and
    /// `P(t) = e^(−r(t)·t)`.
    LinearZeroRate,
    /// The logarithm of the discount factor is linear in time between
    /// nodes: `ln P(t) = ln P_i + (t − t_i)/(t_{i+1} − t_i)·(ln P_{i+1} −
    /// ln P_i)`, so the instantaneous forward rate is constant between
    /// nodes.
    LogLinearDiscount,
}

/// Discount factors at node times, interpolated between them, validated
/// once at construction.
///
/// # Invariants
///
/// At least one node; node times are strictly increasing, in
/// `[`[`MIN_NODE_TIME`]`, `[`MAX_TIME`]`]`; each node's zero rate
/// `−ln(P_i)/t_i` is within
/// `±`[`MAX_RATE`](crate::analytic::bsm::MAX_RATE), the `bsm` domain, so a node's rate can be passed
/// to [`crate::analytic::bsm`]. That rate is clamped from the exact
/// `−ln(P_i)/t_i`, which the interpolation uses and which can exceed the
/// bound by `O(ε/t_i)`, below `1e-6` (see [`MIN_NODE_TIME`]). Before the first node,
/// [`DiscountCurve::zero_rate`] returns the clamped rate and
/// [`DiscountCurve::discount_factor`] uses the exact one.
///
/// # Units
///
/// Times in years from the valuation date (discount time); rates
/// continuously compounded, per year, as decimals.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscountCurve {
    times: Vec<f64>,
    discount_factors: Vec<f64>,
    /// Each node's zero rate clamped to `±MAX_RATE`, which node queries
    /// return, and unclamped, which the interpolation uses: the clamp
    /// moves a short node's rate by up to `4ε/t_i`, an error a long next
    /// interval would multiply by its length.
    zero_rates: Vec<f64>,
    exact_rates: Vec<f64>,
    log_discounts: Vec<f64>,
    interpolation: CurveInterpolation,
}

/// Where a query time falls on the curve.
#[derive(Debug, Clone, Copy)]
enum Point {
    /// Exactly at node `i`.
    Node(usize),
    /// Before the first node, where the zero rate is flat.
    BeforeFirst,
    /// Strictly between node `i` and node `i + 1`, at weight `w` of the
    /// way from the first to the second.
    Between(usize, f64),
}

impl DiscountCurve {
    /// A curve through the nodes `(times[i], discount_factors[i])`.
    ///
    /// # Errors
    ///
    /// - [`Error::LengthMismatch`] if the slices differ in length;
    /// - [`Error::CountTooSmall`] if they are empty;
    /// - [`Error::InvalidElement`] for [`Input::NodeTime`] at the first
    ///   time that is not finite, below [`MIN_NODE_TIME`], not above the
    ///   previous one, or above [`MAX_TIME`];
    /// - [`Error::InvalidElement`] for [`Input::DiscountFactor`] at the
    ///   first discount factor that is not finite or outside the factors
    ///   of zero rates `±`[`MAX_RATE`](crate::analytic::bsm::MAX_RATE) at its time, each widened by the
    ///   rounding of `e^(∓MAX_RATE·t)` (as
    ///   [`crate::analytic::forward::implied_cost_of_carry`] widens its
    ///   forwards), so that a factor computed at exactly a bound is
    ///   accepted.
    ///
    /// Lengths are checked first, then every time, then every discount
    /// factor.
    ///
    /// # Complexity
    ///
    /// One pass; allocates five vectors of the curve's length.
    ///
    /// # Examples
    ///
    /// ```
    /// use moru_quant::market::{CurveInterpolation, DiscountCurve};
    /// use moru_quant::time::DiscountTime;
    ///
    /// let curve = DiscountCurve::new(
    ///     &[0.5, 1.0, 2.0],
    ///     &[0.985, 0.968, 0.935],
    ///     CurveInterpolation::LogLinearDiscount,
    /// )?;
    /// // Node values are returned exactly.
    /// assert!((curve.discount_factor(DiscountTime::new(1.0)?)? - 0.968).abs() < 1e-16);
    /// assert!((curve.discount_factor(DiscountTime::new(0.0)?)? - 1.0).abs() < 1e-16);
    /// # Ok::<(), moru_quant::Error>(())
    /// ```
    pub fn new(
        times: &[f64],
        discount_factors: &[f64],
        interpolation: CurveInterpolation,
    ) -> Result<Self, Error> {
        error::same_length(&[times.len(), discount_factors.len()])?;
        if times.len() < MIN_NODES {
            return Err(Error::CountTooSmall {
                input: Input::CurveNodes,
                value: times.len(),
                min: MIN_NODES,
            });
        }
        let mut earliest = MIN_NODE_TIME;
        for (index, &time) in times.iter().enumerate() {
            earliest =
                error::element_within(Input::NodeTime, index, time, earliest, MAX_TIME)?.next_up();
        }
        let mut zero_rates = Vec::with_capacity(times.len());
        let mut exact_rates = Vec::with_capacity(times.len());
        let mut log_discounts = Vec::with_capacity(times.len());
        for (index, (&time, &factor)) in times.iter().zip(discount_factors).enumerate() {
            // A discount factor is the forward of a unit spot at carry `−r`.
            let (min, max) = forward::forward_bounds(1.0, time);
            let factor = error::element_within(Input::DiscountFactor, index, factor, min, max)?;
            zero_rates.push(-forward::carry_within(1.0, factor, time));
            let log_discount = elementary::ln(factor);
            exact_rates.push(-log_discount / time);
            log_discounts.push(log_discount);
        }
        Ok(Self {
            times: times.to_vec(),
            discount_factors: discount_factors.to_vec(),
            zero_rates,
            exact_rates,
            log_discounts,
            interpolation,
        })
    }

    /// The discount factor `P(t)` at time `t`: the node's own factor at a
    /// node, `1` at `t = 0`, and the curve's [`CurveInterpolation`]
    /// elsewhere.
    ///
    /// The relative error is below `(4 + 4M)·ε` off the nodes, where `M`
    /// is the largest `|r_i·t|` and `|ln P_i|` of the nodes bracketing `t`
    /// (the first node alone before it): the interpolation gives `ln P(t)`
    /// to a few ulps of `M`, which can be far larger than `|r(t)·t|` when
    /// the node rates differ in sign, and `e^x` turns that absolute error
    /// into a relative one.
    ///
    /// # Errors
    ///
    /// [`Error::OutOfRange`] for [`Input::DiscountTime`] if `t` is after
    /// [`DiscountCurve::last_time`]: the curve does not extrapolate past
    /// its last node.
    ///
    /// # Complexity
    ///
    /// `O(log n)` for `n` nodes, no allocation.
    pub fn discount_factor(&self, t: DiscountTime) -> Result<f64, Error> {
        let t = t.years();
        Ok(match self.point(t)? {
            Point::Node(i) => self.node(&self.discount_factors, i),
            _ => elementary::exp(self.log_discount_at(t)?),
        })
    }

    /// The continuously compounded zero rate `r(t) = −ln P(t)/t` at time
    /// `t`: the node's own rate at a node, and at `t = 0` the limit, the
    /// first node's rate, which is the flat rate up to it.
    ///
    /// The absolute error is below `(4 + 4M)·ε/t` off the nodes and off
    /// `t = 0`, with `M` as in [`DiscountCurve::discount_factor`]: the
    /// error of `ln P(t)` divided by `t`.
    ///
    /// # Errors
    ///
    /// As [`DiscountCurve::discount_factor`].
    ///
    /// # Complexity
    ///
    /// `O(log n)` for `n` nodes, no allocation.
    pub fn zero_rate(&self, t: DiscountTime) -> Result<f64, Error> {
        let t = t.years();
        let (i, w) = match self.point(t)? {
            Point::Node(i) => return Ok(self.node(&self.zero_rates, i)),
            Point::BeforeFirst => return Ok(self.node(&self.zero_rates, 0)),
            Point::Between(i, w) => (i, w),
        };
        Ok(match self.interpolation {
            CurveInterpolation::LinearZeroRate => self.linear(&self.exact_rates, i, w),
            CurveInterpolation::LogLinearDiscount => -self.linear(&self.log_discounts, i, w) / t,
        })
    }

    /// The continuously compounded forward rate from `start` to `end`,
    /// `(ln P(start) − ln P(end)) / (end − start)`.
    ///
    /// The absolute error is below `2(4 + 4M)·ε/(end − start)`, with `M`
    /// the larger of its values at `start` and `end` (as in
    /// [`DiscountCurve::discount_factor`]): the error of the two
    /// logarithms divided by the period, so a short period loses accuracy
    /// in proportion.
    ///
    /// Not bounded by [`MAX_RATE`](crate::analytic::bsm::MAX_RATE): between
    /// close nodes whose zero rates differ, the forward rate can be far
    /// from either.
    ///
    /// # Errors
    ///
    /// [`Error::OutOfRange`] for [`Input::DiscountTime`] if `start` is not
    /// before [`DiscountCurve::last_time`], or `end` is not above `start`
    /// and at most [`DiscountCurve::last_time`]: a forward rate needs a
    /// period, and an instantaneous forward is not returned.
    ///
    /// `start` is checked first.
    ///
    /// # Complexity
    ///
    /// `O(log n)` for `n` nodes, no allocation.
    pub fn forward_rate(&self, start: DiscountTime, end: DiscountTime) -> Result<f64, Error> {
        // Below the last node, so the range named for `end` is not empty.
        let start = error::within(
            Input::DiscountTime,
            start.years(),
            0.0,
            self.last().next_down(),
        )?;
        let at_start = self.log_discount_at(start)?;
        let end = error::within(
            Input::DiscountTime,
            end.years(),
            start.next_up(),
            self.last(),
        )?;
        Ok((at_start - self.log_discount_at(end)?) / (end - start))
    }

    /// The time of the last node: the latest time the curve answers for.
    #[must_use]
    pub fn last_time(&self) -> DiscountTime {
        DiscountTime::trusted(self.last())
    }

    fn last(&self) -> f64 {
        self.times.last().copied().unwrap_or(0.0)
    }

    /// `ln P(t)`, from the nodes' own logarithms at a node.
    fn log_discount_at(&self, t: f64) -> Result<f64, Error> {
        Ok(match self.point(t)? {
            Point::Node(i) => self.node(&self.log_discounts, i),
            Point::BeforeFirst => -self.node(&self.exact_rates, 0) * t,
            Point::Between(i, w) => match self.interpolation {
                CurveInterpolation::LinearZeroRate => -self.linear(&self.exact_rates, i, w) * t,
                CurveInterpolation::LogLinearDiscount => self.linear(&self.log_discounts, i, w),
            },
        })
    }

    /// Where `t` falls, after checking it is in `0..=last_time`.
    fn point(&self, t: f64) -> Result<Point, Error> {
        let t = error::within(Input::DiscountTime, t, 0.0, self.last())?;
        // The first node at or after `t`; `t ≤ last_time` puts it in range.
        let next = self.times.partition_point(|&node| node < t);
        let at_next = self.node(&self.times, next);
        if at_next <= t {
            return Ok(Point::Node(next));
        }
        if next == 0 {
            return Ok(Point::BeforeFirst);
        }
        let i = next - 1;
        let at_i = self.node(&self.times, i);
        Ok(Point::Between(i, (t - at_i) / (at_next - at_i)))
    }

    /// `values[i]` for a node index the curve's invariants keep in range.
    fn node(&self, values: &[f64], i: usize) -> f64 {
        values.get(i).copied().unwrap_or(f64::NAN)
    }

    /// `values` interpolated linearly at weight `w` between nodes `i` and
    /// `i + 1`.
    fn linear(&self, values: &[f64], i: usize, w: f64) -> f64 {
        let low = self.node(values, i);
        low + w * (self.node(values, i + 1) - low)
    }
}
