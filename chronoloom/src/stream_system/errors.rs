//! Why a change to a stream system was refused.

use core::fmt;

use crate::stream_system::RecordError;

/// Why a change to a [`StreamSystem`] was refused. Nothing changed in any
/// case.
///
/// [`StreamSystem`]: super::StreamSystem
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum UpdateError {
    /// Recording into, inserting or relabelling a stream failed.
    Record(RecordError),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Record(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for UpdateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Record(error) => Some(error),
        }
    }
}

impl From<RecordError> for UpdateError {
    fn from(error: RecordError) -> Self {
        Self::Record(error)
    }
}
