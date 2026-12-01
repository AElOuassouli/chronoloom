//! The failure recording into a stream system can return.

use core::fmt;

use crate::primitives::IntervalError;

/// Why events could not be recorded into a [`StreamSystem`].
///
/// Recording never creates a sequence: a sensor is declared with [`insert_stream`]
/// before it reports, so a misspelt key is an error rather than a new,
/// silently separate sequence. Whatever the failure, nothing was recorded.
///
/// [`insert_stream`]: crate::StreamSystem::insert_stream
/// [`StreamSystem`]: crate::StreamSystem
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RecordError {
    /// The system records no sequence for `key`.
    Unknown {
        /// The key nothing is recorded for.
        key: String,
    },

    /// Points were recorded into a timeline, or spans, starts or ends into a
    /// point sequence.
    ShapeMismatch {
        /// The sequence that holds the other shape.
        key: String,
    },

    /// Points were recorded into a point sequence whose events carry another
    /// value type.
    ValueTypeMismatch {
        /// The sequence the points were meant for.
        key: String,
        /// The value type the sequence holds.
        expected: &'static str,
        /// The value type the recorded points carried.
        found: &'static str,
    },

    /// A timeline refused the spans, starts or ends recorded into it, as
    /// [`TimeIntervalSequence::insert`], [`start_at`] or [`end_at`] would.
    ///
    /// [`end_at`]: crate::sequences::TimeIntervalSequence::end_at
    /// [`start_at`]: crate::sequences::TimeIntervalSequence::start_at
    /// [`TimeIntervalSequence::insert`]: crate::sequences::TimeIntervalSequence::insert
    Timeline {
        /// The timeline the spans, starts or ends were meant for.
        key: String,
        /// Why the timeline refused them, naming the instant.
        error: IntervalError,
    },
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown { key } => write!(f, "no sequence for `{key}` in the system"),
            Self::ShapeMismatch { key } => write!(
                f,
                "the sequence for `{key}` holds the other shape of event from the one recorded"
            ),
            Self::ValueTypeMismatch {
                key,
                expected,
                found,
            } => write!(
                f,
                "the sequence for `{key}` holds `{expected}` values, not `{found}`"
            ),
            Self::Timeline { key, error } => write!(f, "the timeline for `{key}` refused: {error}"),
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
