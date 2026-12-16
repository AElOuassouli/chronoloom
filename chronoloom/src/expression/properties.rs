//! What an operator declares besides its signature: its category and its
//! causality.

use crate::primitives::Timestamp;

/// The family an [`Operator`] belongs to, named after what its operators read.
///
/// | Family | Operators | Reads | Shapes |
/// |---|---|---|---|
/// | `Value` | `Equals`, `Less`, `Greater` | the values of points, never their time | points of a dtype → points of the same dtype |
/// | `Time` | `Shift`, `Transform` | time, never values | points → points, intervals → intervals |
/// | `Set` | `Not`, `And`, `Or` | a sequence as an attribute present or absent at each instant: the instants an interval sequence covers, the instants of points and the set of values there | intervals → intervals; `And`, `Or`: points of a dtype → points of the same dtype |
/// | `Shape` | `StateActiveBetween` | the time of points, never their values | points → intervals |
///
/// `Shape` holds the operators that turn one shape into another:
/// `StateActiveBetween`, the state active from a start point to the next end
/// point, today; more will come (where intervals start…). More families may
/// come, so `Category` is `#[non_exhaustive]` and a `match` on it outside the
/// crate needs a wildcard arm.
///
/// [`Operator`]: super::Operator
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Category {
    /// Reading values, never time: `Equals`, `Less`, `Greater`.
    Value,
    /// Moving in time, never reading values: `Shift`, `Transform`.
    Time,
    /// Sets of what a sequence holds: `Not`, `And`, `Or`.
    Set,
    /// Changing the shape, such as points to intervals: `StateActiveBetween`.
    Shape,
}

/// How far into the future an operator, or an expression, reads to decide
/// its result at an instant.
///
/// - `PastOnly`: the result at `t` depends on nothing after `t`.
/// - `BoundedFuture(lookahead)`: the result at `t` depends on nothing after
///   `t + lookahead`.
/// - `UnboundedFuture`: the result at `t` may depend on anything after it.
///
/// The value and set operators are past only; `StateActiveBetween` reads an
/// unbounded future, since a span holds at `t` only when an end comes after.
/// `Shift { alpha }` looks `-alpha` ahead when `alpha` is negative, since the
/// result at `t` is the argument at `t - alpha`; `Transform { alpha, beta }`
/// looks `-min(alpha, beta)` ahead when that is positive. Over an [`Expression`], lookaheads add along each
/// path from the root to a leaf, and the largest path wins. Each operator
/// counts a negative lookahead as zero, so an expression's causality is an
/// upper bound: `shift(shift(a, -3), 5)` reads only the past, and reports
/// `BoundedFuture(3)`.
///
/// Nothing reads it yet: a live mode, deciding results as data arrives, will
/// need it, so it is declared now. More kinds may come, so `Causality` is
/// `#[non_exhaustive]`.
///
/// [`Expression`]: super::Expression
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Causality {
    /// The result at an instant depends on nothing after it.
    PastOnly,
    /// The result at an instant depends on nothing after it by more than this
    /// many ticks.
    BoundedFuture(Timestamp),
    /// The result at an instant may depend on anything after it.
    UnboundedFuture,
}

impl Causality {
    /// A lookahead of `ticks`: past only when it is not positive.
    pub(crate) fn lookahead(ticks: Timestamp) -> Self {
        if ticks > 0 {
            Self::BoundedFuture(ticks)
        } else {
            Self::PastOnly
        }
    }

    /// Reading through `self` then `other`: the lookaheads add.
    pub(crate) fn then(self, other: Self) -> Self {
        match (self, other) {
            (Self::UnboundedFuture, _) | (_, Self::UnboundedFuture) => Self::UnboundedFuture,
            (Self::PastOnly, other) | (other, Self::PastOnly) => other,
            (Self::BoundedFuture(first), Self::BoundedFuture(second)) => {
                Self::BoundedFuture(first.saturating_add(second))
            }
        }
    }

    /// The further looking ahead of `self` and `other`.
    pub(crate) fn furthest(self, other: Self) -> Self {
        match (self, other) {
            (Self::UnboundedFuture, _) | (_, Self::UnboundedFuture) => Self::UnboundedFuture,
            (Self::PastOnly, other) | (other, Self::PastOnly) => other,
            (Self::BoundedFuture(first), Self::BoundedFuture(second)) => {
                Self::BoundedFuture(first.max(second))
            }
        }
    }
}
