//! A stream system without its data: its mode, its observation time and the
//! descriptions of its streams.

use crate::sequences::{ObservationTime, Sequence, SequenceDescription};

use super::{DatasetMode, RecordError, StreamSystem};

/// A stream system without its data: its [`DatasetMode`], its observation
/// time and the [`SequenceDescription`] of each of its streams.
///
/// It is the configuration of a system, kept apart from the events and spans
/// its streams hold: [`StreamSystem::description`] reads it off a system,
/// its streams in label order, and [`StreamSystem::from_description`] builds
/// the system it describes, every stream declared and empty, ready to record
/// into. Every stream of a system is observed over the system's observation
/// time, so a description in which a stream is observed otherwise describes
/// no system. Behind the `serde` feature it is saved and loaded as the
/// `configuration` module describes, each stream written without its
/// observation time; the data does not go with it.
///
/// ```
/// use chronoloom::primitives::{TimeIntervalEvent, TimePointEvent};
/// use chronoloom::{StreamSystem, TimeIntervalSequence, TimePointSequence};
///
/// let mut room = StreamSystem::batch();
/// room.insert_stream(TimePointSequence::from_events("count", vec![TimePointEvent::new(3, 4_i64)]))?;
/// room.insert_stream(TimeIntervalSequence::from_spans("door", vec![TimeIntervalEvent::span(0, 10)?]))?;
///
/// let description = room.description();
/// let labels: Vec<&str> = description.streams().iter().map(|stream| stream.label()).collect();
/// assert_eq!(labels, ["count", "door"]);
///
/// let empty = StreamSystem::from_description(&description)?;
/// assert!(empty.get("count").is_some_and(|stream| stream.is_empty()));
/// assert_eq!(empty.observation_time(), room.observation_time());
/// assert_eq!(empty.description(), description);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemDescription {
    mode: DatasetMode,
    observation_time: Option<ObservationTime>,
    streams: Vec<SequenceDescription>,
}

impl SystemDescription {
    /// The description of a system in `mode`, observed over
    /// `observation_time` (`None`: over no instant), holding `streams`.
    ///
    /// Nothing is checked here: [`StreamSystem::from_description`] refuses a
    /// label given twice and a stream observed otherwise than the system.
    #[must_use]
    pub const fn new(
        mode: DatasetMode,
        observation_time: Option<ObservationTime>,
        streams: Vec<SequenceDescription>,
    ) -> Self {
        Self {
            mode,
            observation_time,
            streams,
        }
    }

    /// The mode of the system.
    #[must_use]
    pub const fn mode(&self) -> DatasetMode {
        self.mode
    }

    /// The instants the system is observed over, `None` for no instant.
    #[must_use]
    pub const fn observation_time(&self) -> Option<ObservationTime> {
        self.observation_time
    }

    /// The descriptions of the streams, in the order they were given.
    #[must_use]
    pub fn streams(&self) -> &[SequenceDescription] {
        &self.streams
    }
}

impl StreamSystem {
    /// This system without its data: its mode, its observation time and its
    /// streams' descriptions in label order, each observed over the system's
    /// observation time.
    #[must_use]
    pub fn description(&self) -> SystemDescription {
        SystemDescription::new(
            self.mode(),
            self.observation_time(),
            self.labels()
                .filter_map(|label| self.get(label))
                .map(Sequence::description)
                .collect(),
        )
    }

    /// The system `description` describes: in its mode, observed over its
    /// observation time, every stream declared and empty.
    ///
    /// # Errors
    ///
    /// - [`RecordError::ObservationTimeDiffers`] for the first stream, in the
    ///   order given, observed otherwise than the system;
    /// - [`RecordError::Duplicate`] for the first label given twice.
    pub fn from_description(description: &SystemDescription) -> Result<Self, RecordError> {
        let mut system = Self::from_description_unobserved(description)?;
        if let Some(observation_time) = description.observation_time() {
            system.set_observation_time(observation_time)?;
        }
        Ok(system)
    }

    /// The system `description` describes, refused as
    /// [`from_description`](Self::from_description) refuses it, but observed
    /// over no instant: every stream declared, empty and unobserved, so that
    /// data can be recorded before the system is widened to the description's
    /// observation time.
    ///
    /// # Errors
    ///
    /// As [`from_description`](Self::from_description).
    pub(crate) fn from_description_unobserved(
        description: &SystemDescription,
    ) -> Result<Self, RecordError> {
        let mut system = Self::batch();
        for stream in description.streams() {
            if stream.observation_time() != description.observation_time() {
                return Err(RecordError::ObservationTimeDiffers {
                    stream: stream.label().to_owned(),
                    stream_observation_time: stream.observation_time(),
                    system_observation_time: description.observation_time(),
                });
            }
            system.insert_stream(Sequence::from_description(&SequenceDescription::new(
                stream.label(),
                stream.dtype(),
                stream.unit(),
                None,
            )))?;
        }
        system.set_mode(description.mode());
        Ok(system)
    }
}
