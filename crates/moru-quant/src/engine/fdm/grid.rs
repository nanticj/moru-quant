//! The grid of the finite-difference engine and the workspace it prices
//! in.

use crate::error::{self, Error, Input};

/// Fewest space steps on each side of the spot: the boundary rows need
/// two interior neighbours.
pub const MIN_SPACE_STEPS: usize = 2;
/// Fewest time steps.
const MIN_TIME_STEPS: usize = 1;
/// Most space steps on each side of the spot, which bounds a workspace to
/// seven vectors of `2·MAX_SPACE_STEPS + 1` values (about 11 MB).
pub const MAX_SPACE_STEPS: usize = 100_000;
/// Most time steps; a product's events add at most one step each
/// (`price`'s *Complexity*).
pub const MAX_TIME_STEPS: usize = 1_000_000;
/// Narrowest half-width of the grid, in standard deviations of the log spot
/// at expiry: with at most `MAX_SPACE_STEPS` steps and the floor
/// `MIN_GRID_STD_DEV` on the standard deviation, one step is at least
/// `1e-9` in `ln S`, so neighbouring spots always differ (a narrower grid
/// would be of no use).
pub const MIN_GRID_WIDTH: f64 = 1.0;
/// Widest half-width of the grid, in standard deviations of the log spot
/// at expiry.
pub const MAX_GRID_WIDTH: f64 = 20.0;

/// The library's default grid: 401 spot nodes, six standard deviations of
/// the log spot at expiry to each side, 200 time steps, the first two back
/// from expiry and from each earlier event each taken as two implicit half
/// steps (`docs/design/architecture.md#finite-differences` gives the
/// accuracy it reaches).
pub const DEFAULT_GRID: GridParameters = GridParameters {
    space_steps: 200,
    time_steps: 200,
    width: 6.0,
    rannacher_steps: 2,
};

/// The parts of an [`FdmGrid`], named so that the counts cannot be swapped
/// by position. Built with a literal, so deliberately not
/// `#[non_exhaustive]` (`docs/design/architecture.md#api-stability`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridParameters {
    /// Steps of the log-spot grid on each side of the spot: the grid has
    /// `2·space_steps + 1` nodes, the spot the middle one.
    pub space_steps: usize,
    /// Time steps from expiry back to the valuation date, shared between
    /// the intervals of the product's events in proportion to their
    /// length (at least one each).
    pub time_steps: usize,
    /// Half-width of the grid in standard deviations of the log spot at
    /// expiry, about its forward.
    pub width: f64,
    /// The first time steps back from expiry and from each earlier event,
    /// each taken as two fully implicit half steps, which damp the
    /// oscillations Crank–Nicolson gives on a payoff or an event rule with
    /// a kink or a jump (Rannacher time stepping); at most the steps of the
    /// interval. They are first order in time, so a product with many
    /// events needs `time_steps` several times the number of events times
    /// this count for its second order to show.
    pub rannacher_steps: usize,
}

/// A validated finite-difference grid.
///
/// # Invariants
///
/// `space_steps` in `[MIN_SPACE_STEPS, MAX_SPACE_STEPS]`, `time_steps` in
/// `[1, MAX_TIME_STEPS]`, `rannacher_steps ≤ time_steps`, `width` in
/// `[MIN_GRID_WIDTH, MAX_GRID_WIDTH]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FdmGrid {
    parameters: GridParameters,
}

impl FdmGrid {
    /// A grid of `parameters`, validated.
    ///
    /// # Errors
    ///
    /// - [`Error::CountTooSmall`] or [`Error::CountTooLarge`] for
    ///   [`Input::SpaceSteps`], [`Input::TimeSteps`] or
    ///   [`Input::RannacherSteps`] outside their bounds;
    /// - [`Error::NotFinite`] or [`Error::OutOfRange`] for
    ///   [`Input::GridWidth`].
    ///
    /// Checked in field order.
    pub fn new(parameters: GridParameters) -> Result<Self, Error> {
        let space = error::at_least(Input::SpaceSteps, parameters.space_steps, MIN_SPACE_STEPS)?;
        error::at_most(Input::SpaceSteps, space, MAX_SPACE_STEPS)?;
        let time = error::at_least(Input::TimeSteps, parameters.time_steps, MIN_TIME_STEPS)?;
        error::at_most(Input::TimeSteps, time, MAX_TIME_STEPS)?;
        error::within(
            Input::GridWidth,
            parameters.width,
            MIN_GRID_WIDTH,
            MAX_GRID_WIDTH,
        )?;
        error::at_most(Input::RannacherSteps, parameters.rannacher_steps, time)?;
        Ok(Self { parameters })
    }

    /// The parameters.
    #[must_use]
    pub fn parameters(&self) -> GridParameters {
        self.parameters
    }

    /// Nodes of the grid: `2·space_steps + 1`.
    pub(crate) fn nodes(&self) -> usize {
        2 * self.parameters.space_steps + 1
    }
}

/// The buffers one finite-difference price works in, made once for a grid
/// and reused, so pricing allocates nothing
/// (`docs/design/architecture.md#language-design`).
#[derive(Debug, Clone)]
pub struct Workspace {
    pub(super) spots: Vec<f64>,
    pub(super) values: Vec<f64>,
    pub(super) rhs: Vec<f64>,
    pub(super) lower: Vec<f64>,
    pub(super) diagonal: Vec<f64>,
    pub(super) upper: Vec<f64>,
    pub(super) scratch: Vec<f64>,
}

impl Workspace {
    /// A workspace for `grid`.
    ///
    /// # Complexity
    ///
    /// Allocates seven vectors of about `grid`'s node count.
    #[must_use]
    pub fn new(grid: &FdmGrid) -> Self {
        let nodes = grid.nodes();
        let interior = nodes - 2;
        Self {
            spots: vec![0.0; nodes],
            values: vec![0.0; nodes],
            rhs: vec![0.0; interior],
            lower: vec![0.0; interior - 1],
            diagonal: vec![0.0; interior],
            upper: vec![0.0; interior - 1],
            scratch: vec![0.0; interior],
        }
    }

    /// Whether this workspace was made for `grid`.
    ///
    /// # Errors
    ///
    /// [`Error::LengthMismatch`] if it holds another node count.
    pub(super) fn check(&self, grid: &FdmGrid) -> Result<(), Error> {
        error::same_length(&[grid.nodes(), self.values.len()]).map(|_| ())
    }
}
