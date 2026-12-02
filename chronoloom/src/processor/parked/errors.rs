//! Why a change to a stream system with processors was refused.

use core::fmt;

use crate::processing::ProcessError;
use crate::processor::ProcessorId;
use crate::stream_system::{RecordError, StreamId};

/// Why a change to a stream system with processors was refused: the
/// variants of the public `UpdateError` and the processor ones. Nothing
/// changed in any case.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum UpdateError {
    /// Recording into, inserting or relabelling a stream failed.
    Record(RecordError),
    /// Evaluating a processor failed.
    Process {
        /// The id of the processor.
        processor: ProcessorId,
        /// What went wrong.
        error: ProcessError,
    },
    /// The stream is a derived stream, which is read-only.
    Derived {
        /// The id of the derived stream.
        stream: StreamId,
    },
    /// The id is already a stream, a derived stream or a processor's output.
    Taken {
        /// The id in use.
        stream: StreamId,
    },
    /// The system already holds a processor with the id.
    ProcessorTaken {
        /// The id in use.
        id: ProcessorId,
    },
    /// Another processor has the same formula, so its derived stream already
    /// has the label: labels of derived streams are unique. Two formulas that
    /// read the same when written out are the same label, such as `occurs` of
    /// one pattern over `i64` and over `f64` values.
    LabelTaken {
        /// The label, the formula written out.
        label: String,
        /// The id of the processor whose derived stream has it.
        by: ProcessorId,
    },
    /// The stream is read by a processor, so it cannot be removed.
    Read {
        /// The stream that is read.
        stream: StreamId,
        /// The id of a processor that reads it.
        by: ProcessorId,
    },
    /// The system holds no processor with the id.
    UnknownProcessor {
        /// The id asked for.
        id: ProcessorId,
    },
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Record(error) => write!(f, "{error}"),
            Self::Process { processor, error } => {
                write!(f, "the processor `{processor}` failed: {error}")
            }
            Self::Derived { stream } => {
                write!(f, "`{stream}` is a derived stream, which is read-only")
            }
            Self::Taken { stream } => write!(f, "`{stream}` is already in use in the system"),
            Self::ProcessorTaken { id } => {
                write!(f, "the system already holds a processor `{id}`")
            }
            Self::LabelTaken { label, by } => write!(
                f,
                "the derived stream of the processor `{by}` already has the label `{label}`"
            ),
            Self::Read { stream, by } => write!(f, "`{stream}` is read by the processor `{by}`"),
            Self::UnknownProcessor { id } => write!(f, "the system holds no processor `{id}`"),
        }
    }
}

impl std::error::Error for UpdateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Record(error) => Some(error),
            Self::Process { error, .. } => Some(error),
            _ => None,
        }
    }
}

impl From<RecordError> for UpdateError {
    fn from(error: RecordError) -> Self {
        Self::Record(error)
    }
}
