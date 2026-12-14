//! Bounded nonlinear least squares and small nonnegative linear projections.
mod bounded;
mod linear;
pub use bounded::{SolverOptions, SolverResult, StopReason, minimize};
pub use linear::{LinearSolution, nonnegative};
