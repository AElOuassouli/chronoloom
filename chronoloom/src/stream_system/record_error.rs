//! The failure changing a stream system can return.

use core::fmt;

use crate::sequences::{ObservationTime, SequenceError};

/// Why a change to a [`StreamSystem`] was refused. Whatever the failure,
/// nothing changed.
///
/// Recording never creates a sequence: a sensor is declared with
/// [`insert_stream`] before it reports, so a misspelt label is an error rather
/// than a new, silently separate sequence.
///
/// [`insert_stream`]: crate::StreamSystem::insert_stream
/// [`StreamSystem`]: crate::StreamSystem
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RecordError {
    /// The system holds no stream labelled `stream`.
    Unknown {
        /// The label no stream carries.
        stream: String,
    },

    /// The system already holds a stream labelled `stream`, and labels are
    /// unique within a system.
    Duplicate {
        /// The label another stream already carries.
        stream: String,
    },

    /// The stream labelled `stream` refused the events recorded into it.
    Refused {
        /// The label of the stream that refused.
        stream: String,
        /// Why the sequence refused them.
        error: SequenceError,
    },

    /// [`set_observation_time`] was given an observation time that does not
    /// cover the system's: it only widens, and narrowing is [`observe`] or
    /// [`slice`], which cut the data.
    ///
    /// [`observe`]: crate::StreamSystem::observe
    /// [`set_observation_time`]: crate::StreamSystem::set_observation_time
    /// [`slice`]: crate::StreamSystem::slice
    NotCovering {
        /// The system's observation time, left as it was.
        current: ObservationTime,
        /// The observation time that was refused.
        requested: ObservationTime,
    },

    /// A [`SystemDescription`] describes the stream labelled `stream`
    /// observed otherwise than the system, whose streams are all observed
    /// over the system's observation time.
    ///
    /// [`SystemDescription`]: crate::stream_system::SystemDescription
    ObservationTimeDiffers {
        /// The label of the stream.
        stream: String,
        /// The observation time the stream is described with.
        stream_observation_time: Option<ObservationTime>,
        /// The system's observation time.
        system_observation_time: Option<ObservationTime>,
    },
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown { stream } => write!(f, "no stream labelled `{stream}` in the system"),
            Self::Duplicate { stream } => {
                write!(f, "the system already holds a stream labelled `{stream}`")
            }
            Self::Refused { stream, error } => {
                write!(f, "the stream `{stream}` refused the events: {error}")
            }
            Self::NotCovering { current, requested } => write!(
                f,
                "the observation time {} does not cover the system's {}: narrow it with `observe` \
                 or `slice`",
                ObservationTime::describe(Some(*requested)),
                ObservationTime::describe(Some(*current)),
            ),
            Self::ObservationTimeDiffers {
                stream,
                stream_observation_time,
                system_observation_time,
            } => write!(
                f,
                "the stream `{stream}` is observed over {}, not over the system's observation \
                 time {}",
                ObservationTime::describe(*stream_observation_time),
                ObservationTime::describe(*system_observation_time),
            ),
        }
    }
}

impl std::error::Error for RecordError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Refused { error, .. } => Some(error),
            _ => None,
        }
    }
}
