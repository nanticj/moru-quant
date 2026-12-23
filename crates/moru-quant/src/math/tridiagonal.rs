//! Tridiagonal linear systems, solved by the Thomas algorithm.

/// Solves `A·x = rhs` for the tridiagonal `A` with sub-diagonal `lower`
/// (row `i` has `lower[i − 1]`), `diagonal` and super-diagonal `upper`
/// (row `i` has `upper[i]`), writing `x` over `rhs`; `scratch` holds the
/// eliminated super-diagonal.
///
/// The caller passes `diagonal.len() = rhs.len() = scratch.len() = n` and
/// `lower.len() = upper.len() = n − 1`. Elimination without pivoting is
/// stable for a diagonally dominant matrix. In a time step of
/// `engine::fdm` the interior rows are while `1 + θ·Δt·r > 0` (on a step
/// `h ≤ 2` their off-diagonals share one sign); the two zero-gamma rows
/// need not be, and `engine::fdm` refuses a result that is not finite.
///
/// # Complexity
///
/// `O(n)`, no allocation.
pub(crate) fn solve(
    lower: &[f64],
    diagonal: &[f64],
    upper: &[f64],
    rhs: &mut [f64],
    scratch: &mut [f64],
) {
    // Row i's sub-diagonal entry is lower[i − 1], and its super-diagonal
    // entry upper[i]; the first and last rows have none.
    let lowers = std::iter::once(&0.0).chain(lower);
    let uppers = upper.iter().chain(std::iter::once(&0.0));
    let (mut previous_upper, mut previous_rhs) = (0.0, 0.0);
    for ((((value, eliminated), &diagonal), &below), &above) in rhs
        .iter_mut()
        .zip(scratch.iter_mut())
        .zip(diagonal)
        .zip(lowers)
        .zip(uppers)
    {
        let pivot = diagonal - below * previous_upper;
        *eliminated = above / pivot;
        *value = (*value - below * previous_rhs) / pivot;
        (previous_upper, previous_rhs) = (*eliminated, *value);
    }
    let mut next = 0.0;
    for (value, &eliminated) in rhs.iter_mut().zip(scratch.iter()).rev() {
        *value -= eliminated * next;
        next = *value;
    }
}
