//! What an expression's node gives: points of a dtype, or intervals.

use core::fmt;

use crate::primitives::DType;

/// The shape of what an expression or one of its nodes gives.
///
/// - `Points(dtype)`: instants, each with a value of `dtype`.
/// - `Intervals`: spans over which an attribute is true. Overlapping and
///   touching intervals merge, so the individuals are the maximal intervals;
///   there is no shape for individual overlapping intervals.
///
/// Intervals carry no value today; an optional value on them may come, and so
/// may a signal shape (a value that holds between samples). `Shape` is
/// `#[non_exhaustive]` for both, so a `match` on it outside the crate needs a
/// wildcard arm.
///
/// A shape prints as `points of <dtype>` or `intervals`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Shape {
    /// Instants, each carrying a value of this dtype.
    Points(DType),
    /// Maximal intervals over which an attribute is true.
    Intervals,
}

impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Points(dtype) => write!(f, "points of {dtype}"),
            Self::Intervals => f.write_str("intervals"),
        }
    }
}
