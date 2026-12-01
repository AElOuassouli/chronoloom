//! The validation failure an interval constructor can return.

use core::fmt;

use crate::primitives::Timestamp;

/// Why a [`TimeIntervalEvent`] could not be built, a bound could not be
/// moved, or a span could not be inserted into a timeline.
///
/// [`TimeIntervalEvent`]: super::TimeIntervalEvent
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum IntervalError {
    /// `end` was not strictly after `start`, so the span would be empty or
    /// inverted.
    EndNotAfterStart {
        /// The rejected start bound.
        start: Timestamp,
        /// The rejected end bound.
        end: Timestamp,
    },

    /// Moving `bound` by `shift` landed outside the range a [`Timestamp`] can
    /// hold.
    ///
    /// Raised by [`TimeIntervalSequence::transform`], the one operation whose
    /// arithmetic is driven by caller-supplied numbers rather than by bounds
    /// that already exist.
    ///
    /// [`TimeIntervalSequence::transform`]: crate::sequences::TimeIntervalSequence::transform
    BoundOverflow {
        /// The bound that could not be moved.
        bound: Timestamp,
        /// How far it was asked to move.
        shift: Timestamp,
    },

    /// A span was inserted into a timeline that ends with an open span, and
    /// the new span is open too or starts at or after the open span's start.
    ///
    /// Only the last span of a timeline may be open, so nothing can follow it.
    /// Raised by [`TimeIntervalSequence::insert`].
    ///
    /// [`TimeIntervalSequence::insert`]: crate::sequences::TimeIntervalSequence::insert
    AfterOpenSpan {
        /// The start of the timeline's open span.
        open: Timestamp,
        /// The start of the refused span.
        start: Timestamp,
    },
}

impl fmt::Display for IntervalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EndNotAfterStart { start, end } => write!(
                f,
                "interval end ({end}) must be strictly after its start ({start})"
            ),
            Self::BoundOverflow { bound, shift } => write!(
                f,
                "shifting bound ({bound}) by ({shift}) leaves the timestamp range"
            ),
            Self::AfterOpenSpan { open, start } => write!(
                f,
                "the span starting at ({start}) cannot follow the open span starting at ({open})"
            ),
        }
    }
}

impl std::error::Error for IntervalError {}
