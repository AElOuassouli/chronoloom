//! Formulas whose result is a point sequence.

use core::fmt;

use crate::store::StreamId;

use super::condition::Pattern;

/// What a point output is: formulas whose result is a point sequence rather
/// than a timeline.
///
/// - `Matching(pattern)` is the points of the pattern's stream whose value
///   matches, values kept and extent unchanged, so a filter over any value
///   type is available without a conversion.
/// - `Changes { key }` is the points of the stream under `key` with the repeats
///   dropped: a point is kept when its value differs (by `PartialEq`) from the
///   sample before it, and the first sample of each run of the extent is kept,
///   since what came before a run is unknown. Where several points share an
///   instant the last recorded is the sample, as for [`Formula::While`], so the
///   result has at most one point per instant. It is the canonical form of a
///   step value, a point sequence of changes read with sample and hold:
///   applying it twice changes nothing, and a `While` over the changes means
///   what it means over the original. The stream may hold any value type, and
///   the points and extent are the stream's own.
///
/// The label of the sequence an `Events` evaluates to is the formula written
/// out: `matching(door = "open")`, `changes(count)`.
///
/// [`Formula::While`]: super::Formula::While
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Events {
    /// The points of a stream whose value matches.
    Matching(Pattern),
    /// The points of a stream, each kept only if its value differs from the
    /// sample before it.
    Changes {
        /// The stream of points to read.
        key: StreamId,
    },
}

impl Events {
    /// The points of the stream under `key` with the repeats dropped.
    #[must_use]
    pub fn changes(key: impl Into<StreamId>) -> Self {
        Self::Changes { key: key.into() }
    }

    /// Every key the events read, with repeats.
    pub(super) fn read_keys<'a>(&'a self, keys: &mut Vec<&'a StreamId>) {
        match self {
            Self::Matching(pattern) => keys.push(&pattern.key),
            Self::Changes { key } => keys.push(key),
        }
    }
}

impl fmt::Display for Events {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Matching(pattern) => write!(f, "matching({pattern})"),
            Self::Changes { key } => write!(f, "changes({key})"),
        }
    }
}
