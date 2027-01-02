//! The failure an import can return.

use core::fmt;

use crate::stream_system::RecordError;

/// Why an import failed: the [`Source`](crate::io::Source) could not give a
/// chunk, its error `E`, or the data was refused, as a [`RecordError`].
///
/// Nothing is returned when an import fails, so nothing was imported.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ImportError<E> {
    /// The source failed to give its next chunk or, when loading from files,
    /// to open.
    Source(E),

    /// The description or the data was refused: a description that describes
    /// no system ([`RecordError::Duplicate`],
    /// [`RecordError::ObservationTimeDiffers`]), a chunk naming a label the
    /// description does not declare ([`RecordError::Unknown`]), events a
    /// stream refuses ([`RecordError::Refused`]), or data outside the
    /// description's observation time ([`RecordError::NotCovering`]).
    Record(RecordError),
}

impl<E> From<RecordError> for ImportError<E> {
    fn from(error: RecordError) -> Self {
        Self::Record(error)
    }
}

impl<E: fmt::Display> fmt::Display for ImportError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source(error) => write!(f, "the source failed: {error}"),
            Self::Record(error) => write!(f, "the data was refused: {error}"),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for ImportError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Source(error) => Some(error),
            Self::Record(error) => Some(error),
        }
    }
}
