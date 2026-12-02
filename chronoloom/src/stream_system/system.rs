//! The main abstraction of the crate: a system of streams.

use std::collections::BTreeMap;
use std::ops::RangeBounds;

use crate::primitives::Timestamp;
use crate::sequences::{Extent, TimeIntervalSequence, TimePointSequence};
use crate::sequences::{PointValue, Sequence};
use crate::stream_system::StreamId;

use super::streams::{self, Streams};
use super::{DatasetMode, Update, UpdateError};

/// The streams of a subject, kept up to date as data arrives.
///
/// A stream system is two things: its [`DatasetMode`] and its streams in a
/// map under their [`StreamId`]s. A stream is the raw data: a point sequence
/// of a basic value type (see [`PointValue`](crate::PointValue)) or a
/// timeline, with its extent.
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
/// [`insert_stream`](StreamSystem::insert_stream) adds or replaces a stream,
/// and an [`update`](StreamSystem::update) records points, spans, starts and
/// ends into the streams it names. Every change is all or nothing: if
/// recording into any stream fails, the system is left as it was.
///
/// A processor reads a system without changing it: its result can be
/// inserted as a new stream.
///
/// ```
/// use chronoloom::stream_system::{StreamSystem, Update};
/// use chronoloom::{TimeIntervalEvent, TimeIntervalSequence, TimePointEvent, TimePointSequence};
///
/// let mut room = StreamSystem::batch();
/// room.insert_stream("motion", TimePointSequence::<String>::new("motion"))?;
/// room.insert_stream("door", TimeIntervalSequence::new("door"))?;
///
/// let mut update = Update::new();
/// update.points("motion", [
///     TimePointEvent::new(10, "start".to_owned()),
///     TimePointEvent::new(25, "end".to_owned()),
/// ]);
/// update.spans("door", [TimeIntervalEvent::span(40, 50)?]);
/// room.update(update)?;
/// assert_eq!(room.points::<String>("motion").unwrap().len(), 2);
/// assert_eq!(room.intervals("door").unwrap()[0].bounds(), (40, 50));
///
/// // Recording into a stream the system does not hold changes nothing.
/// let mut unknown = Update::new();
/// unknown.points("motion", [TimePointEvent::new(30, "start".to_owned())]);
/// unknown.spans("window", [TimeIntervalEvent::span(0, 5)?]);
/// assert!(room.update(unknown).is_err());
/// assert_eq!(room.points::<String>("motion").unwrap().len(), 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct StreamSystem {
    /// How the system takes its data.
    mode: DatasetMode,
    /// The streams, by id.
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

    /// Record `update` into the streams.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Record`] if recording fails (an unknown id, another
    /// shape or value type, a timeline that refuses its spans). Nothing
    /// changes then.
    pub fn update(&mut self, update: Update) -> Result<(), UpdateError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => self.update_batch(update),
        }
    }

    /// Add or replace the stream under `id`.
    ///
    /// # Errors
    ///
    /// None for now: every stream is accepted.
    pub fn insert_stream(
        &mut self,
        id: impl Into<StreamId>,
        sequence: impl Into<Sequence>,
    ) -> Result<(), UpdateError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => {
                self.streams.insert(id.into(), sequence.into());
                Ok(())
            }
        }
    }

    /// Take the stream under `id` out of the system.
    ///
    /// # Errors
    ///
    /// None for now: removing a stream the system does not hold gives
    /// `Ok(None)`.
    pub fn remove_stream(&mut self, id: &str) -> Result<Option<Sequence>, UpdateError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => Ok(self.streams.remove(id)),
        }
    }

    /// Replace the attribute of the stream under `id`, keeping its data.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Record`] for an unknown id.
    pub fn relabel(&mut self, id: &str, attribute: impl Into<String>) -> Result<(), UpdateError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => {
                Ok(streams::relabel(&mut self.streams, id, attribute.into())?)
            }
        }
    }

    /// Narrow every stream to `extent`, cutting the data outside it.
    ///
    /// # Errors
    ///
    /// None for now.
    pub fn observe(&mut self, extent: &Extent) -> Result<(), UpdateError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => {
                streams::observe(&mut self.streams, extent);
                Ok(())
            }
        }
    }

    /// The stream under `id`.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Sequence> {
        self.streams.get(id)
    }

    /// The point sequence under `id`, if it holds `T` values.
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
    pub fn points<T: PointValue>(&self, id: &str) -> Option<&TimePointSequence<T>> {
        self.get(id)?.as_time_point()
    }

    /// The timeline under `id`.
    #[must_use]
    pub fn intervals(&self, id: &str) -> Option<&TimeIntervalSequence> {
        self.get(id)?.as_time_interval()
    }

    /// Whether the system holds a stream under `id`.
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.streams.contains_key(id)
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

    /// The ids of the streams, in id order.
    pub fn stream_ids(&self) -> impl Iterator<Item = &StreamId> {
        self.streams.keys()
    }

    /// The ids of the streams, in id order, as [`stream_ids`](Self::stream_ids)
    /// gives them.
    pub fn streams(&self) -> impl Iterator<Item = &StreamId> {
        self.streams.keys()
    }

    /// The system cut to `range`: every stream sliced, ids, labels and mode
    /// kept.
    #[must_use]
    pub fn slice(&self, range: impl RangeBounds<Timestamp>) -> Self {
        let bounds = (range.start_bound().cloned(), range.end_bound().cloned());
        Self {
            mode: self.mode,
            streams: streams::slice(&self.streams, bounds),
        }
    }

    /// The streams, as the map processors read.
    pub(crate) const fn stream_map(&self) -> &BTreeMap<StreamId, Sequence> {
        &self.streams
    }
}

/// The batch bodies of the functions that change the system, which live mode
/// shares for now.
impl StreamSystem {
    fn update_batch(&mut self, update: Update) -> Result<(), UpdateError> {
        // Recording checks every push before it records anything, so a failed
        // update leaves the streams as they were.
        Ok(streams::record_update(&mut self.streams, update)?)
    }
}
