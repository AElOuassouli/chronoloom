//! Why a change to a stream system was refused.

use core::fmt;

use crate::stream_system::{RecordError, StreamId};

/// Why a change to a [`StreamSystem`] was refused. Nothing changed in any
/// case.
///
/// [`StreamSystem`]: super::StreamSystem
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum UpdateError {
    /// Recording into, inserting or relabelling a stream failed.
    Record(RecordError),
    /// The id is already in use in the system. No method returns it for now:
    /// [`insert_stream`](super::StreamSystem::insert_stream) replaces the
    /// stream under an id it already holds.
    Taken {
        /// The id in use.
        stream: StreamId,
    },
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Record(error) => write!(f, "{error}"),
            Self::Taken { stream } => write!(f, "`{stream}` is already in use in the system"),
        }
    }
}

impl std::error::Error for UpdateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Record(error) => Some(error),
            _ => None,
        }
    }
}

impl From<RecordError> for UpdateError {
    fn from(error: RecordError) -> Self {
        Self::Record(error)
    }
}
