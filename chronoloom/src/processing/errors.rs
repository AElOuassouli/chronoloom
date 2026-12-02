//! The failure evaluating a formula or running a processor can return.

use core::fmt;

use crate::stream_system::StreamId;

/// Why a formula, an output or a processor could not be evaluated.
///
/// Evaluation reads a system and never changes it, and a processor applied to
/// a system either inserts every output or none, so whatever the failure,
/// nothing was changed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ProcessError {
    /// The system records no sequence for `stream`.
    UnknownStream {
        /// The stream nothing is recorded for.
        stream: StreamId,
    },

    /// A state formula read `stream`, which is a point sequence, not a timeline.
    NotATimeline {
        /// The point sequence that was read as a timeline.
        stream: StreamId,
    },

    /// A pattern read `stream`, which is a timeline, not a point sequence.
    NotPoints {
        /// The timeline that was read as points.
        stream: StreamId,
    },

    /// A pattern's condition is over another value type than the points of
    /// the stream it reads.
    ValueTypeMismatch {
        /// The point sequence the pattern reads.
        stream: StreamId,
        /// The value type the stream's points carry.
        expected: &'static str,
        /// The value type the pattern's condition is over.
        found: &'static str,
    },

    /// The outputs of a processor read each other in a circle.
    Cycle {
        /// The outputs on the cycle, in id order. A cycle of one
        /// is an output that reads itself.
        streams: Vec<StreamId>,
    },

    /// `stream` is declared as an input and is also an output of the processor,
    /// so every read of it reads the output and the declaration is dead.
    InputIsOutput {
        /// The stream that is both.
        stream: StreamId,
    },

    /// `error` was found in the output filed under `output`; what
    /// [`Processor::validate`] returns, so that every error names its output.
    ///
    /// [`Processor::validate`]: crate::processor::Processor::validate
    InOutput {
        /// The id of the output.
        output: StreamId,
        /// What is wrong with it.
        error: Box<ProcessError>,
    },
}

impl fmt::Display for ProcessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownStream { stream } => write!(f, "no sequence for `{stream}` in the system"),
            Self::NotATimeline { stream } => {
                write!(
                    f,
                    "the sequence for `{stream}` holds points, not a timeline"
                )
            }
            Self::NotPoints { stream } => {
                write!(f, "the sequence for `{stream}` is a timeline, not points")
            }
            Self::ValueTypeMismatch {
                stream,
                expected,
                found,
            } => write!(
                f,
                "the sequence for `{stream}` holds `{expected}` values, \
                 but the condition is over `{found}`"
            ),
            Self::Cycle { streams } => {
                let streams: Vec<&str> = streams.iter().map(StreamId::as_str).collect();
                write!(
                    f,
                    "the outputs {} read each other in a circle",
                    streams.join(", ")
                )
            }
            Self::InputIsOutput { stream } => {
                write!(
                    f,
                    "`{stream}` is declared as an input and is also an output"
                )
            }
            Self::InOutput { output, error } => write!(f, "in the output `{output}`: {error}"),
        }
    }
}

impl std::error::Error for ProcessError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InOutput { error, .. } => Some(error.as_ref()),
            _ => None,
        }
    }
}
