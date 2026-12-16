//! The failures recording events into a sequence, and applying an operator
//! to sequences, can return.

use core::fmt;

use crate::primitives::{DType, IntervalError};

/// Why events could not be recorded into a [`Sequence`].
///
/// Whatever the failure, nothing was recorded: [`Sequence::record_batch`]
/// checks the whole batch before it records any of it.
///
/// [`Sequence`]: crate::sequences::Sequence
/// [`Sequence::record_batch`]: crate::sequences::Sequence::record_batch
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SequenceError {
    /// A point was recorded into an interval sequence, or an interval into a point
    /// sequence.
    ShapeMismatch,

    /// A point was recorded into a point sequence whose events carry values
    /// of another dtype.
    DTypeMismatch {
        /// The dtype of the values the sequence holds.
        expected: DType,
        /// The dtype of the value the point carried.
        found: DType,
    },

    /// An interval sequence refused an interval, as
    /// [`TimeIntervalSequence::record_interval`] would, naming the instant.
    ///
    /// [`TimeIntervalSequence::record_interval`]: crate::sequences::TimeIntervalSequence::record_interval
    Interval(IntervalError),
}

impl fmt::Display for SequenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShapeMismatch => {
                write!(
                    f,
                    "the sequence holds the other shape of event from the one recorded"
                )
            }
            Self::DTypeMismatch { expected, found } => {
                write!(f, "the sequence holds {expected} values, not {found}")
            }
            Self::Interval(error) => write!(f, "the timeline refused: {error}"),
        }
    }
}

impl core::error::Error for SequenceError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Interval(error) => Some(error),
            _ => None,
        }
    }
}

impl From<IntervalError> for SequenceError {
    fn from(error: IntervalError) -> Self {
        Self::Interval(error)
    }
}

/// Why an operator of [`interval::operators`] could not be applied to its
/// sequences.
///
/// [`interval::operators`]: crate::sequences::interval::operators
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum OperatorError {
    /// An input interval sequence has an open last span, which the operators do not
    /// support yet.
    OpenInterval {
        /// The label of the open input.
        label: String,
    },
}

impl fmt::Display for OperatorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OpenInterval { label } => write!(
                f,
                "the timeline `{label}` has an open interval, which operators do not support yet"
            ),
        }
    }
}

impl core::error::Error for OperatorError {}
