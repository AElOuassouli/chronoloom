//! Formulas whose result is a point sequence.

use core::fmt;

use crate::store::Key;

use super::condition::Pattern;
use super::formula::Formula;

/// What a point output is: formulas whose result is a point sequence rather
/// than a timeline.
///
/// - `Edges(formula)` reads a state as events: a `TimePointSequence<Edge>`
///   with an [`Edge::Start`] at the first instant of each span and an
///   [`Edge::End`] at the first instant after it, in the extent of the
///   formula. The end of a span that reaches the end of its extent sits on that
///   exclusive end, outside the extent, and is kept: the edge is the boundary,
///   not an observation of the instant. Reading the result back with
///   `Between(Edge = Start, Edge = End)` rebuilds the state.
/// - `Matching(pattern)` is the points of the pattern's member whose value
///   matches, values kept and extent unchanged, so a filter over any value
///   type is available without a conversion.
/// - `Changes { key }` is the points of the member under `key` with the repeats
///   dropped: a point is kept when its value differs (by `PartialEq`) from the
///   sample before it, and the first sample of each run of the extent is kept,
///   since what came before a run is unknown. Where several points share an
///   instant the last recorded is the sample, as for [`Formula::While`], so the
///   result has at most one point per instant. It is the canonical form of a
///   step value, a point sequence of changes read with sample and hold:
///   applying it twice changes nothing, and a `While` over the changes means
///   what it means over the original. The member may hold any value type, and
///   the points and extent are the member's own.
///
/// The label of the sequence an `Events` evaluates to is the formula written
/// out: `edges(up)`, `matching(door = "open")`, `changes(count)`.
///
/// [`Edge::End`]: super::Edge::End
/// [`Edge::Start`]: super::Edge::Start
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Events {
    /// The starts and ends of the spans of a state.
    Edges(Formula),
    /// The points of a member whose value matches.
    Matching(Pattern),
    /// The points of a member, each kept only if its value differs from the
    /// sample before it.
    Changes {
        /// The member of points to read.
        key: Key,
    },
}

impl Events {
    /// The points of the member under `key` with the repeats dropped.
    #[must_use]
    pub fn changes(key: impl Into<Key>) -> Self {
        Self::Changes { key: key.into() }
    }

    /// Every key the events read, with repeats.
    pub(super) fn read_keys<'a>(&'a self, keys: &mut Vec<&'a Key>) {
        match self {
            Self::Edges(formula) => formula.read_keys(keys),
            Self::Matching(pattern) => keys.push(&pattern.key),
            Self::Changes { key } => keys.push(key),
        }
    }
}

impl fmt::Display for Events {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Edges(formula) => write!(f, "edges({formula})"),
            Self::Matching(pattern) => write!(f, "matching({pattern})"),
            Self::Changes { key } => write!(f, "changes({key})"),
        }
    }
}
