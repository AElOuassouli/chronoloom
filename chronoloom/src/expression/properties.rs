//! What an operator declares besides its signature: its category and its
//! causality.

use crate::primitives::Timestamp;

/// The family an [`Operator`] belongs to.
///
/// - `Logic`: `Not`, `And`, `Or`, intervals to intervals, instant by instant.
/// - `Time`: `Shift`, `Transform`, which move or deform what they read in time.
///
/// More categories are planned, each with the operators that will fill it:
/// constructors (points to intervals, such as between one kind of point and
/// the next), boundaries (intervals to points, such as where intervals start),
/// selections (the points or intervals that meet a condition) and relations
/// (between two arguments, such as the Allen relations). They have no variant
/// until an operator needs them, so `Category` is `#[non_exhaustive]` and a
/// `match` on it outside the crate needs a wildcard arm.
///
/// [`Operator`]: super::Operator
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Category {
    /// Logic over intervals: `Not`, `And`, `Or`.
    Logic,
    /// Moving in time: `Shift`, `Transform`.
    Time,
}

/// How far into the future an operator, or an expression, reads to decide
/// its result at an instant.
///
/// - `PastOnly`: the result at `t` depends on nothing after `t`.
/// - `BoundedFuture(lookahead)`: the result at `t` depends on nothing after
///   `t + lookahead`.
/// - `UnboundedFuture`: the result at `t` may depend on anything after it.
///
/// The logic operators are past only. `Shift { alpha }` looks `-alpha` ahead
/// when `alpha` is negative, since the result at `t` is the argument at
/// `t - alpha`; `Transform { alpha, beta }` looks `-min(alpha, beta)` ahead
/// when that is positive. Over an [`Expression`], lookaheads add along each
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
