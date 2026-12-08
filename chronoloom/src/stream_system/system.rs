//! The main abstraction of the crate: a system of streams.

use std::collections::BTreeMap;
use std::ops::RangeBounds;

use crate::primitives::{Event, Timestamp};
use crate::sequences::{ObservationTime, TimeIntervalSequence, TimePointSequence};
use crate::sequences::{PointValue, Sequence};

use super::streams::{self, Streams};
use super::{DatasetMode, RecordError};

/// The streams of a subject, kept up to date as data arrives.
///
/// A stream system is two things: its [`DatasetMode`] and its streams, each a
/// [`Sequence`] held under its [`label`](Sequence::label), which is unique
/// within the system. A stream is the raw data: a point sequence of a basic
/// value type (see [`PointValue`](crate::PointValue)) or a timeline, with its
/// observation time.
///
/// # Modes
///
/// A system is in [`DatasetMode::Batch`], a dataset held whole, or in
/// [`DatasetMode::Live`], data still arriving. [`batch`](StreamSystem::batch)
/// and [`live`](StreamSystem::live) make an empty system in either mode
/// ([`new`](StreamSystem::new) is `batch`), and
/// [`set_mode`](StreamSystem::set_mode) switches it, changing nothing else.
/// Live mode is a placeholder for now: every function behaves exactly as in
/// batch mode, so a live system answers every change as a batch system does.
///
/// # Changes
///
/// [`insert_stream`](StreamSystem::insert_stream) adds a stream under its
/// label, [`relabel`](StreamSystem::relabel) moves it to another, and
/// [`record_stream_event`](StreamSystem::record_stream_event) and
/// [`record_batch`](StreamSystem::record_batch) record events into the
/// streams they name, as [`Sequence::record_batch`] records them. Every
/// change is all or nothing: if recording into any stream fails, the system
/// is left as it was.
///
/// A processor reads a system without changing it: its result can be
/// inserted as a new stream.
///
/// ```
/// use std::collections::BTreeMap;
///
/// use chronoloom::primitives::{Event, TimePointEvent, Value};
/// use chronoloom::stream_system::{RecordError, StreamSystem};
/// use chronoloom::{TimeIntervalSequence, TimePointSequence};
///
/// let mut room = StreamSystem::batch();
/// room.insert_stream(TimePointSequence::<String>::new("motion"))?;
/// room.insert_stream(TimeIntervalSequence::new("door"))?;
///
/// room.record_batch(BTreeMap::from([
///     ("motion".to_owned(), vec![
///         Event::Point(TimePointEvent::new(10, Value::from("start"))),
///         Event::Point(TimePointEvent::new(25, Value::from("end"))),
///     ]),
///     ("door".to_owned(), vec![Event::Interval { start: 40, end: Some(50) }]),
/// ]))?;
/// room.record_stream_event("door", Event::Interval { start: 60, end: None })?;
/// assert_eq!(room.points::<String>("motion").unwrap().len(), 2);
/// assert_eq!(room.intervals("door").unwrap()[0].bounds(), (40, 50));
///
/// // Recording into a stream the system does not hold changes nothing.
/// let unknown = room.record_batch(BTreeMap::from([
///     ("motion".to_owned(), vec![Event::Point(TimePointEvent::new(30, Value::from("start")))]),
///     ("window".to_owned(), vec![Event::Interval { start: 0, end: Some(5) }]),
/// ]));
/// assert_eq!(unknown, Err(RecordError::Unknown { stream: "window".to_owned() }));
/// assert_eq!(room.points::<String>("motion").unwrap().len(), 2);
/// # Ok::<(), RecordError>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct StreamSystem {
    /// How the system takes its data.
    mode: DatasetMode,
    /// The streams, by label: each key equals its sequence's
    /// [`label`](Sequence::label), kept so by giving out only `&Sequence`.
    streams: Streams,
}

impl Default for StreamSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamSystem {
    /// An empty system in batch mode, as [`batch`](Self::batch) makes.
    #[must_use]
    pub const fn new() -> Self {
        Self::batch()
    }

    /// An empty system in batch mode.
    #[must_use]
    pub const fn batch() -> Self {
        Self::empty(DatasetMode::Batch)
    }

    /// An empty system in live mode, which behaves as batch mode for now.
    #[must_use]
    pub const fn live() -> Self {
        Self::empty(DatasetMode::Live)
    }

    const fn empty(mode: DatasetMode) -> Self {
        Self {
            mode,
            streams: BTreeMap::new(),
        }
    }

    /// The mode of the system.
    #[must_use]
    pub const fn mode(&self) -> DatasetMode {
        self.mode
    }

    /// Switch the system to `mode`, keeping its streams as they are.
    pub fn set_mode(&mut self, mode: DatasetMode) {
        self.mode = mode;
    }

    /// Record `event` into the stream labelled `label`, as
    /// [`Sequence::record_event`] records it.
    ///
    /// # Errors
    ///
    /// [`RecordError::Unknown`] if no stream is labelled `label`, and
    /// [`RecordError::Refused`] if the stream refuses the event. Nothing
    /// changes then.
    pub fn record_stream_event(&mut self, label: &str, event: Event) -> Result<(), RecordError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => {
                let sequence = self
                    .streams
                    .get_mut(label)
                    .ok_or_else(|| RecordError::Unknown {
                        stream: label.to_owned(),
                    })?;
                sequence
                    .record_event(event)
                    .map_err(|error| RecordError::Refused {
                        stream: label.to_owned(),
                        error,
                    })
            }
        }
    }

    /// Record each list of `events` into the stream under its label, as
    /// [`Sequence::record_batch`] records it, all or nothing across streams.
    ///
    /// # Errors
    ///
    /// Nothing changes when it returns one of these:
    ///
    /// - [`RecordError::Unknown`] for the first label, in label order, that no
    ///   stream carries;
    /// - [`RecordError::Refused`] for the first stream, in label order, that
    ///   refuses its events.
    pub fn record_batch(
        &mut self,
        events: BTreeMap<String, Vec<Event>>,
    ) -> Result<(), RecordError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => {
                streams::record_batch(&mut self.streams, events)
            }
        }
    }

    /// Add `sequence` under its [`label`](Sequence::label).
    ///
    /// # Errors
    ///
    /// [`RecordError::Duplicate`] if the system already holds a stream with
    /// that label; nothing changes then.
    pub fn insert_stream(&mut self, sequence: impl Into<Sequence>) -> Result<(), RecordError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => {
                let sequence = sequence.into();
                if self.streams.contains_key(sequence.label()) {
                    return Err(RecordError::Duplicate {
                        stream: sequence.label().to_owned(),
                    });
                }
                self.streams.insert(sequence.label().to_owned(), sequence);
                Ok(())
            }
        }
    }

    /// Take the stream labelled `label` out of the system, and return it:
    /// `None` if the system holds no stream labelled `label`.
    pub fn remove_stream(&mut self, label: &str) -> Option<Sequence> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => self.streams.remove(label),
        }
    }

    /// Give the stream labelled `old` the label `new`, keeping its data.
    /// Relabelling a stream to its own label changes nothing.
    ///
    /// # Errors
    ///
    /// [`RecordError::Unknown`] if no stream is labelled `old`, and
    /// [`RecordError::Duplicate`] if another stream is labelled `new`.
    /// Nothing changes then.
    pub fn relabel(&mut self, old: &str, new: impl Into<String>) -> Result<(), RecordError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => {
                streams::relabel(&mut self.streams, old, new.into())
            }
        }
    }

    /// Narrow every stream to `observation_time`, cutting the data outside it.
    ///
    /// # Errors
    ///
    /// None for now.
    pub fn observe(&mut self, observation_time: &ObservationTime) -> Result<(), RecordError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => {
                streams::observe(&mut self.streams, observation_time);
                Ok(())
            }
        }
    }

    /// The stream labelled `label`.
    #[must_use]
    pub fn get(&self, label: &str) -> Option<&Sequence> {
        self.streams.get(label)
    }

    /// The point sequence labelled `label`, if it holds `T` values.
    ///
    /// `T` is a [`PointValue`] type, so asking for a type no stream can hold
    /// does not compile, rather than returning `None`:
    ///
    /// ```compile_fail
    /// use chronoloom::StreamSystem;
    ///
    /// let system = StreamSystem::new();
    /// let _ = system.points::<u8>("count");
    /// ```
    #[must_use]
    pub fn points<T: PointValue>(&self, label: &str) -> Option<&TimePointSequence<T>> {
        self.get(label)?.as_time_point()
    }

    /// The timeline labelled `label`.
    #[must_use]
    pub fn intervals(&self, label: &str) -> Option<&TimeIntervalSequence> {
        self.get(label)?.as_time_interval()
    }

    /// Whether the system holds a stream labelled `label`.
    #[must_use]
    pub fn contains(&self, label: &str) -> bool {
        self.streams.contains_key(label)
    }

    /// The number of streams.
    #[must_use]
    pub fn len(&self) -> usize {
        self.streams.len()
    }

    /// Whether the system holds no stream.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.streams.is_empty()
    }

    /// The labels of the streams, in label order.
    pub fn labels(&self) -> impl Iterator<Item = &str> {
        self.streams.keys().map(String::as_str)
    }

    /// The system cut to `range`: every stream sliced, labels and mode kept.
    #[must_use]
    pub fn slice(&self, range: impl RangeBounds<Timestamp>) -> Self {
        let bounds = (range.start_bound().cloned(), range.end_bound().cloned());
        Self {
            mode: self.mode,
            streams: streams::slice(&self.streams, bounds),
        }
    }

    /// The streams, as the map processors read.
    pub(crate) const fn stream_map(&self) -> &BTreeMap<String, Sequence> {
        &self.streams
    }
}
