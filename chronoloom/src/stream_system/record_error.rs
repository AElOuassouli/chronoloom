//! The failure recording into a stream system can return.

use core::fmt;

use crate::primitives::DType;
use crate::primitives::IntervalError;

/// Why events could not be recorded into a [`StreamSystem`].
///
/// Recording never creates a sequence: a sensor is declared with [`insert_stream`]
/// before it reports, so a misspelt id is an error rather than a new,
/// silently separate sequence. Whatever the failure, nothing was recorded.
///
/// [`insert_stream`]: crate::StreamSystem::insert_stream
/// [`StreamSystem`]: crate::StreamSystem
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RecordError {
    /// The system records no sequence for `stream`.
    Unknown {
        /// The stream nothing is recorded for.
        stream: String,
    },

    /// Points were recorded into a timeline, or spans, starts or ends into a
    /// point sequence.
    ShapeMismatch {
        /// The sequence that holds the other shape.
        stream: String,
    },

    /// Points were recorded into a point sequence whose events carry another
    /// value type.
    ValueTypeMismatch {
        /// The sequence the points were meant for.
        stream: String,
        /// The dtype of the values the sequence holds.
        expected: DType,
        /// The dtype of the values the recorded points carried.
        found: DType,
    },

    /// A timeline refused the spans, starts or ends recorded into it, as
    /// [`TimeIntervalSequence::insert`], [`start_at`] or [`end_at`] would.
    ///
    /// [`end_at`]: crate::sequences::TimeIntervalSequence::end_at
    /// [`start_at`]: crate::sequences::TimeIntervalSequence::start_at
    /// [`TimeIntervalSequence::insert`]: crate::sequences::TimeIntervalSequence::insert
    Timeline {
        /// The timeline the spans, starts or ends were meant for.
        stream: String,
        /// Why the timeline refused them, naming the instant.
        error: IntervalError,
    },
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown { stream } => write!(f, "no sequence for `{stream}` in the system"),
            Self::ShapeMismatch { stream } => write!(
                f,
                "the sequence for `{stream}` holds the other shape of event from the one recorded"
            ),
            Self::ValueTypeMismatch {
                stream,
                expected,
                found,
            } => write!(
                f,
                "the sequence for `{stream}` holds {expected} values, not {found}"
            ),
            Self::Timeline { stream, error } => {
                write!(f, "the timeline for `{stream}` refused: {error}")
            }
        }
    }
}

impl std::error::Error for RecordError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Timeline { error, .. } => Some(error),
            _ => None,
        }
    }
}
