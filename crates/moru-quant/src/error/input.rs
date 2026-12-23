//! The named scalar inputs an [`super::Error`] can name.

use std::fmt;

/// A named scalar input of a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Input {
    /// Price of the underlying.
    Spot,
    /// Strike price.
    Strike,
    /// Continuously compounded risk-free rate.
    Rate,
    /// Continuously compounded cost of carry.
    CostOfCarry,
    /// Volatility of the underlying.
    Volatility,
    /// Time to expiry.
    Time,
    /// Sampling periods per year, the annualization basis of a volatility
    /// or a return statistic.
    PeriodsPerYear,
    /// A per-period mean return.
    MeanReturn,
    /// A per-period ratio of a mean return to a dispersion (Sharpe, Sortino).
    Ratio,
    /// The Sharpe ratio a probabilistic Sharpe ratio tests against.
    BenchmarkSharpe,
    /// Number of folds of a cross-validation.
    Folds,
    /// Number of observations in a training range.
    TrainLength,
    /// Number of observations in a test range.
    TestLength,
    /// An observation fed to a streaming indicator.
    Observation,
    /// A price fed to a streaming indicator.
    Price,
    /// The weight `α` of the newest observation in an exponential moving
    /// average.
    SmoothingFactor,
    /// A stored variance of a streaming indicator's state.
    Variance,
    /// Number of observations in a rolling window.
    WindowLength,
    /// Number of observations a time window's buffer holds.
    WindowCapacity,
    /// The stored average of an exponential moving average's state.
    Average,
    /// The shift a rolling window's deviations are taken from, in its
    /// state.
    Shift,
    /// A stored sum, or its compensation term, of a streaming indicator's
    /// state.
    Sum,
    /// A Sharpe ratio estimate, per sampling period.
    SharpeRatio,
    /// Number of returns a statistic was estimated from.
    ReturnCount,
    /// Sample skewness of returns.
    Skewness,
    /// Sample excess kurtosis of returns.
    ExcessKurtosis,
    /// Number of trials a strategy was selected from.
    Trials,
    /// Variance of the Sharpe ratios of the trials.
    SharpeVariance,
    /// Number of blocks the periods are cut into.
    Blocks,
    /// Number of periods each trial has a return for.
    Periods,
    /// Length of every block of a circular block bootstrap.
    BlockLength,
    /// Mean block length of a stationary bootstrap.
    MeanBlockLength,
    /// Performance of a model relative to the benchmark, in one period.
    RelativePerformance,
    /// Number of models compared with the benchmark.
    Models,
    /// Number of bootstrap replications.
    Replications,
    /// A p-value of one hypothesis in a family tested together.
    PValue,
    /// Level the false discovery rate is controlled at.
    FalseDiscoveryRate,
    /// Annualized Sharpe ratio a minimum backtest length is computed for.
    TargetSharpe,
    /// Price of an option whose implied volatility is sought.
    OptionPrice,
    /// Forward price for delivery at a given time.
    ForwardPrice,
    /// Nodes of a curve: their number.
    CurveNodes,
    /// Time of a curve node, in years from the valuation date.
    NodeTime,
    /// Discount factor of a curve node.
    DiscountFactor,
    /// Time in years on the discount clock, the clock of discounting and
    /// of curve node times.
    DiscountTime,
    /// Time in years on the variance clock, over which volatility accrues.
    VarianceTime,
    /// Number of events of a product priced on a grid.
    Events,
    /// The discount time of a product's event.
    EventTime,
    /// A value a product returns for a grid point: its payoff, or its
    /// value after an event.
    Payoff,
    /// Number of grid steps on each side of the spot.
    SpaceSteps,
    /// Number of time steps of a grid.
    TimeSteps,
    /// Half-width of a grid, in standard deviations of the log spot.
    GridWidth,
    /// Number of first time steps taken as implicit half steps.
    RannacherSteps,
    /// Number of assets: of a panel of return series, or of a covariance
    /// matrix.
    Assets,
    /// The decay factor `λ` of an exponentially weighted estimator: the
    /// weight kept by the previous value.
    DecayFactor,
    /// An entry of a covariance matrix.
    Covariance,
    /// The volatility a strategy targets, per period of its returns.
    TargetVolatility,
    /// The largest leverage a strategy may take.
    MaxLeverage,
}

impl fmt::Display for Input {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Spot => "spot",
            Self::Strike => "strike",
            Self::Rate => "rate",
            Self::CostOfCarry => "cost of carry",
            Self::Volatility => "volatility",
            Self::Time => "time",
            Self::PeriodsPerYear => "periods per year",
            Self::MeanReturn => "mean return",
            Self::Ratio => "ratio",
            Self::BenchmarkSharpe => "benchmark Sharpe ratio",
            Self::Folds => "folds",
            Self::TrainLength => "training length",
            Self::TestLength => "test length",
            Self::Observation => "observation",
            Self::Price => "price",
            Self::SmoothingFactor => "smoothing factor",
            Self::Variance => "variance",
            Self::WindowLength => "window length",
            Self::WindowCapacity => "time window capacity",
            Self::Average => "stored average",
            Self::Shift => "shift",
            Self::Sum => "sum",
            Self::SharpeRatio => "Sharpe ratio",
            Self::ReturnCount => "number of returns",
            Self::Skewness => "skewness",
            Self::ExcessKurtosis => "excess kurtosis",
            Self::Trials => "number of trials",
            Self::SharpeVariance => "variance of the trials' Sharpe ratios",
            Self::Blocks => "number of blocks",
            Self::Periods => "number of periods",
            Self::BlockLength => "block length",
            Self::MeanBlockLength => "mean block length",
            Self::RelativePerformance => "relative performance",
            Self::Models => "number of models",
            Self::Replications => "number of bootstrap replications",
            Self::PValue => "p-value",
            Self::FalseDiscoveryRate => "false discovery rate level",
            Self::TargetSharpe => "target Sharpe ratio",
            Self::OptionPrice => "option price",
            Self::ForwardPrice => "forward price",
            Self::CurveNodes => "number of curve nodes",
            Self::NodeTime => "curve node time",
            Self::DiscountFactor => "discount factor",
            Self::DiscountTime => "discount time",
            Self::VarianceTime => "variance time",
            Self::Events => "number of events",
            Self::EventTime => "event time",
            Self::Payoff => "payoff",
            Self::SpaceSteps => "space steps on each side of the spot",
            Self::TimeSteps => "number of time steps",
            Self::GridWidth => "grid width in standard deviations",
            Self::RannacherSteps => "number of Rannacher steps",
            Self::Assets => "number of assets",
            Self::DecayFactor => "decay factor",
            Self::Covariance => "covariance",
            Self::TargetVolatility => "target volatility",
            Self::MaxLeverage => "maximum leverage",
        })
    }
}
