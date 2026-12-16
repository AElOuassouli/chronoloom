//! The validation failure an interval constructor can return.

use core::fmt;

use crate::primitives::Timestamp;

/// Why a [`TimeIntervalEvent`] could not be built, a bound could not be
/// moved, or a span, a start or an end could not be added to an interval sequence.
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

    /// A span was inserted into an interval sequence that ends with an open span, and
    /// the new span starts after the instant the open span was (re-)opened.
    ///
    /// Only the last span of an interval sequence may be open, so nothing can follow it.
    /// Raised by [`TimeIntervalSequence::insert`], and by
    /// [`TimeIntervalSequence::start_at`] whatever the start, since a span is
    /// already open.
    ///
    /// [`TimeIntervalSequence::insert`]: crate::sequences::TimeIntervalSequence::insert
    /// [`TimeIntervalSequence::start_at`]: crate::sequences::TimeIntervalSequence::start_at
    AfterOpenSpan {
        /// The instant the interval sequence's open span was (re-)opened.
        open: Timestamp,
        /// The start of the refused span.
        start: Timestamp,
    },

    /// A start came before the end of the interval sequence's last span: starts arrive
    /// in time order. Raised by [`TimeIntervalSequence::start_at`], and by
    /// [`TimeIntervalSequence::insert`] for a span starting at or before the
    /// instant the open span was (re-)opened and ending after it: in time
    /// order that span comes first, and the start is then before its end.
    ///
    /// [`TimeIntervalSequence::insert`]: crate::sequences::TimeIntervalSequence::insert
    /// [`TimeIntervalSequence::start_at`]: crate::sequences::TimeIntervalSequence::start_at
    StartBeforeLastEnd {
        /// The end of the interval sequence's last span, or of the refused span.
        end: Timestamp,
        /// The refused start, or the instant the open span was (re-)opened.
        start: Timestamp,
    },

    /// An end came while no span of the interval sequence was open: none is, or the
    /// end is not after the instant the open span was (re-)opened. Raised by
    /// [`TimeIntervalSequence::end_at`].
    ///
    /// [`TimeIntervalSequence::end_at`]: crate::sequences::TimeIntervalSequence::end_at
    NoOpenSpan {
        /// The refused end.
        end: Timestamp,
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
                "the span starting at ({start}) cannot follow the open span opened at ({open})"
            ),
            Self::StartBeforeLastEnd { end, start } => write!(
                f,
                "the start ({start}) comes before the end ({end}) of the last span"
            ),
            Self::NoOpenSpan { end } => write!(f, "no span is open to end at ({end})"),
        }
    }
}

impl std::error::Error for IntervalError {}
