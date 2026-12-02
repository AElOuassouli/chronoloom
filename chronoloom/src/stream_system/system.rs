//! The main abstraction of the crate: a system of streams and the processors
//! that derive new streams from them.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeBounds;

use crate::primitives::Timestamp;
use crate::processing::ProcessError;
use crate::processor::{Processor, ProcessorId};
use crate::sequences::{Extent, TimeIntervalSequence, TimePointSequence};
use crate::store::{PointValue, RecordError, Sequence, StreamId};

use super::order::{affected, evaluate, evaluation_order, producer, readers, Processors};
use super::streams::{self, Streams};
use super::{DatasetMode, Report, Update, UpdateError};

/// The streams of a subject and the processors that derive new streams from
/// them, kept up to date as data arrives.
///
/// A stream system is three things: its [`DatasetMode`], its streams in a map
/// under their [`StreamId`]s, and its processors in a map under their
/// [`ProcessorId`]s.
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
/// # Streams and derived streams
///
/// A stream system holds two kinds of stream, each under its own [`StreamId`]:
///
/// - **Streams**, the raw data: point sequences of a basic value type (see
///   [`PointValue`](crate::PointValue)) and timelines, with their extent. They are what is
///   recorded into.
/// - **Derived streams**, each the output of one [`Processor`]. They are
///   read-only and always current: whenever a stream a processor reads
///   changes, the system evaluates that processor again, and then every
///   processor that reads its output, if that output changed, so a derived stream never goes stale.
///   Recording into one is [`UpdateError::Derived`].
///
/// A recorded stream always stays as it was recorded: no processor rewrites
/// it. Cleaning a stream is a processor writing a new derived stream, such as
/// `motion.clean`, which then follows every change to `motion`; a processor
/// reading its own output is a cycle ([`ProcessError::Cycle`]).
///
/// Reading is the same for all: [`get`](StreamSystem::get),
/// [`points`](StreamSystem::points) and [`intervals`](StreamSystem::intervals)
/// look an id up wherever it is, and [`is_derived`](StreamSystem::is_derived)
/// and [`producer`](StreamSystem::producer) tell them apart.
///
/// # Processors
///
/// A [`Processor`] is one recipe: its id, the inputs it reads, a formula over
/// them, and the id of the one output stream it produces. The system holds
/// them in a map under their [`ProcessorId`]s:
/// [`processor`](StreamSystem::processor) finds one by id and
/// [`remove_processor`](StreamSystem::remove_processor) takes one out by id.
/// Adding a processor whose id the system already holds is refused.
///
/// A processor may read streams and the outputs of other processors; reading
/// a stream the system does not hold is refused when it is added, and a stream or
/// a processor another processor reads cannot be removed. The system evaluates
/// its processors in one order, computed from what they read: every processor
/// after the processors whose outputs it reads, and otherwise by id, whatever
/// the order they were added in. [`processors`](StreamSystem::processors)
/// lists them in that order.
///
/// # Labels
///
/// The label of a derived stream (its attribute) is its processor's formula
/// written out, such as `presence ∨ door`, set every time the processor is
/// evaluated: a derived stream cannot be relabelled. Labels are unique among
/// derived streams, so adding a processor whose formula another processor
/// already has, under another output, is refused
/// ([`UpdateError::LabelTaken`]). The labels of recorded streams are the
/// caller's, and are not checked.
///
/// # Changes
///
/// An [`update`](StreamSystem::update) records its points and evaluates again
/// the processors that read what changed, directly or through the output of a
/// processor that changed, and no others. The [`Report`] it returns names the
/// derived streams whose content changed.
///
/// Every change is all or nothing: if recording, or evaluating any processor
/// it affects, fails, the system is left as it was.
///
/// ```
/// use chronoloom::processor::Processor;
/// use chronoloom::stream_system::{StreamSystem, Update};
/// use chronoloom::{Condition, Formula, Pattern, TimeIntervalEvent, TimeIntervalSequence};
/// use chronoloom::{TimePointEvent, TimePointSequence};
///
/// let mut room = StreamSystem::batch();
/// room.insert_stream("motion", TimePointSequence::<String>::new("motion"))?;
/// room.insert_stream("door", TimeIntervalSequence::from_spans("door", vec![
///     TimeIntervalEvent::span(40, 50)?,
/// ]))?;
///
/// // Present between a start of motion and the next end.
/// room.add_processor(Processor::new("presence", "presence", Formula::between(
///     Pattern::new("motion", Condition::Equals("start".to_owned())),
///     Pattern::new("motion", Condition::Equals("end".to_owned())),
/// )))?;
/// // Occupied while present or while the door is open: reads an output.
/// room.add_processor(Processor::new(
///     "occupied",
///     "occupied",
///     Formula::state("presence").or(Formula::state("door")),
/// ))?;
///
/// // New motion: both derived streams follow.
/// let mut update = Update::new();
/// update.points("motion", [
///     TimePointEvent::new(10, "start".to_owned()),
///     TimePointEvent::new(25, "end".to_owned()),
/// ]);
/// let report = room.update(update)?;
/// assert!(report.changed().contains("presence") && report.changed().contains("occupied"));
/// assert_eq!(room.intervals("presence").unwrap()[0].bounds(), (10, 25));
/// assert_eq!(room.intervals("occupied").unwrap().len(), 2);
/// assert_eq!(room.get("occupied").unwrap().label(), "presence ∨ door");
///
/// // Derived streams are read-only.
/// let mut into_derived = Update::new();
/// into_derived.spans("presence", [TimeIntervalEvent::span(0, 5)?]);
/// assert!(room.update(into_derived).is_err());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// [`UpdateError::Derived`]: super::UpdateError::Derived
/// [`UpdateError::LabelTaken`]: super::UpdateError::LabelTaken
/// [`ProcessError::Cycle`]: crate::processing::ProcessError::Cycle
#[derive(Debug, Clone, PartialEq)]
pub struct StreamSystem {
    /// How the system takes its data.
    mode: DatasetMode,
    /// Streams and derived streams together, so that a processor reads both
    /// the same way.
    streams: Streams,
    /// The processors, by id.
    processors: Processors,
    /// The ids of the processors in evaluation order, each after the producers
    /// of what it reads, ties by id: computed from `processors` whenever it
    /// changes.
    order: Vec<ProcessorId>,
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
            processors: BTreeMap::new(),
            order: Vec::new(),
        }
    }

    /// The mode of the system.
    #[must_use]
    pub const fn mode(&self) -> DatasetMode {
        self.mode
    }

    /// Switch the system to `mode`, keeping its streams and processors as
    /// they are.
    pub fn set_mode(&mut self, mode: DatasetMode) {
        self.mode = mode;
    }

    /// Record `update` into the streams, then evaluate again the processors
    /// that read what it changed, directly or through the output of a
    /// processor that changed.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Derived`] if it records into
    /// a derived stream, [`UpdateError::Record`] if recording fails (an
    /// unknown id, another shape or value type), and [`UpdateError::Process`]
    /// if a processor it affects fails. Nothing changes in any case.
    pub fn update(&mut self, update: Update) -> Result<Report, UpdateError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => self.update_batch(update),
        }
    }

    /// Add or replace the stream under `id`, then evaluate again the
    /// processors that read it.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Derived`] if `id` is a derived stream or the output of a
    /// processor, and [`UpdateError::Process`] if a processor that reads it
    /// fails over the new stream (another shape or value type, say). Nothing
    /// changes in any case.
    pub fn insert_stream(
        &mut self,
        id: impl Into<StreamId>,
        sequence: impl Into<Sequence>,
    ) -> Result<Report, UpdateError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => {
                self.insert_stream_batch(id.into(), sequence.into())
            }
        }
    }

    /// Take the stream under `id` out of the system.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Derived`] if `id` is a derived stream, and
    /// [`UpdateError::Read`] if a processor reads it. Nothing changes in either case.
    pub fn remove_stream(&mut self, id: &str) -> Result<Option<Sequence>, UpdateError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => self.remove_stream_batch(id),
        }
    }

    /// Add a processor under its id and evaluate its output.
    ///
    /// It takes its place in the evaluation order from what it reads, not
    /// from when it was added: after the processors whose outputs it reads,
    /// and otherwise by id.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Process`] with [`ProcessError::Cycle`] if it reads its
    /// own output: a stream is never rewritten in place, so cleaning one is a
    /// processor writing a new derived stream. [`UpdateError::ProcessorTaken`]
    /// if the system holds a processor with its id, [`UpdateError::Taken`] if
    /// its output id is already a stream, a derived stream or another
    /// processor's output, [`UpdateError::LabelTaken`] if another processor has
    /// the same formula, so its label is taken, and [`UpdateError::Process`] if
    /// it fails: it reads a stream the system does not hold, or a stream of
    /// another shape or value type than its formula or its declarations say.
    /// Nothing changes in any case.
    pub fn add_processor(&mut self, processor: Processor) -> Result<Report, UpdateError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => self.add_processor_batch(processor),
        }
    }

    /// Take the processor `id` out of the system, and its derived stream with
    /// it.
    ///
    /// # Errors
    ///
    /// [`UpdateError::UnknownProcessor`] if the system holds no processor
    /// `id`, and [`UpdateError::Read`] if another processor reads its output.
    /// Nothing changes in either case.
    pub fn remove_processor(&mut self, id: &str) -> Result<Processor, UpdateError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => self.remove_processor_batch(id),
        }
    }

    /// Replace the attribute of the stream under `id`, keeping its data.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Derived`] for a derived stream, whose label is its
    /// formula, and [`UpdateError::Record`] for an unknown id.
    pub fn relabel(&mut self, id: &str, attribute: impl Into<String>) -> Result<(), UpdateError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => self.relabel_batch(id, attribute.into()),
        }
    }

    /// Narrow every stream to `extent`, then evaluate every processor again.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Process`] if a processor fails. Nothing changes then.
    pub fn observe(&mut self, extent: &Extent) -> Result<Report, UpdateError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => self.observe_batch(extent),
        }
    }

    /// The stream or derived stream under `id`.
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

    /// Whether the system holds a stream or a derived stream under `id`.
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.streams.contains_key(id)
    }

    /// The number of streams and derived streams.
    #[must_use]
    pub fn len(&self) -> usize {
        self.streams.len()
    }

    /// Whether the system holds no stream and no derived stream.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.streams.is_empty()
    }

    /// Every id, streams and derived streams, in id order.
    pub fn stream_ids(&self) -> impl Iterator<Item = &StreamId> {
        self.streams.keys()
    }

    /// The ids of the streams, in id order.
    pub fn streams(&self) -> impl Iterator<Item = &StreamId> {
        self.streams
            .keys()
            .filter(|id| !self.is_derived(id.as_str()))
    }

    /// The ids of the derived streams, in id order.
    pub fn derived(&self) -> impl Iterator<Item = &StreamId> {
        self.streams
            .keys()
            .filter(|id| self.is_derived(id.as_str()))
    }

    /// Whether `id` is a derived stream: the output of a processor.
    #[must_use]
    pub fn is_derived(&self, id: &str) -> bool {
        self.producer(id).is_some()
    }

    /// The processor that produces the derived stream under `id`.
    #[must_use]
    pub fn producer(&self, id: &str) -> Option<&Processor> {
        producer(&self.processors, id)
    }

    /// The processor `id`.
    #[must_use]
    pub fn processor(&self, id: &str) -> Option<&Processor> {
        self.processors.get(id)
    }

    /// The processors, in the order they are evaluated in: each after the
    /// processors whose outputs it reads, and otherwise by id.
    pub fn processors(&self) -> impl ExactSizeIterator<Item = &Processor> {
        self.order.iter().map(|id| &self.processors[id])
    }

    /// The system cut to `range`: every stream and every derived stream
    /// sliced, ids, labels, processors and mode kept.
    ///
    /// A derived stream is the whole system's, cut: what the full data says
    /// inside the window, such as a presence that began before it. That can
    /// differ from evaluating the processors over the cut streams alone, and
    /// a later change to the slice evaluates them over its own streams.
    #[must_use]
    pub fn slice(&self, range: impl RangeBounds<Timestamp>) -> Self {
        let bounds = (range.start_bound().cloned(), range.end_bound().cloned());
        Self {
            mode: self.mode,
            streams: streams::slice(&self.streams, bounds),
            processors: self.processors.clone(),
            order: self.order.clone(),
        }
    }

    /// The streams and derived streams together, as the map processors read.
    pub(crate) const fn stream_map(&self) -> &BTreeMap<StreamId, Sequence> {
        &self.streams
    }
}

/// The batch bodies of the functions that change the system, which live mode
/// shares for now.
impl StreamSystem {
    fn update_batch(&mut self, update: Update) -> Result<Report, UpdateError> {
        let ids: BTreeSet<StreamId> = update.chunks.iter().map(|(id, _)| id.clone()).collect();
        if let Some(id) = ids.iter().find(|id| self.is_derived(id.as_str())) {
            return Err(UpdateError::Derived { stream: id.clone() });
        }

        self.change(Some(ids), |streams| streams::record_update(streams, update))
    }

    fn insert_stream_batch(
        &mut self,
        id: StreamId,
        sequence: Sequence,
    ) -> Result<Report, UpdateError> {
        self.writable(&id)?;
        self.change(Some(BTreeSet::from([id.clone()])), |streams| {
            streams.insert(id, sequence);
            Ok(())
        })
    }

    fn remove_stream_batch(&mut self, id: &str) -> Result<Option<Sequence>, UpdateError> {
        let id = StreamId::from(id);
        self.writable(&id)?;
        if let Some(by) = self.reader_of(id.as_str()) {
            let by = by.id().clone();
            return Err(UpdateError::Read { stream: id, by });
        }

        Ok(self.streams.remove(id.as_str()))
    }

    fn add_processor_batch(&mut self, processor: Processor) -> Result<Report, UpdateError> {
        let id = processor.id().clone();
        let output = processor.output().clone();
        let cycle = |streams| UpdateError::Process {
            processor: id.clone(),
            error: ProcessError::Cycle { streams },
        };
        if processor.inputs().contains(&output) {
            return Err(cycle(vec![output]));
        }
        if self.processors.contains_key(&id) {
            return Err(UpdateError::ProcessorTaken { id });
        }
        if self.streams.contains_key(output.as_str()) || self.producer(output.as_str()).is_some() {
            return Err(UpdateError::Taken { stream: output });
        }
        let label = processor.recipe().to_string();
        if let Some(other) = self
            .processors
            .values()
            .find(|other| other.recipe().to_string() == label)
        {
            return Err(UpdateError::LabelTaken {
                label,
                by: other.id().clone(),
            });
        }

        let mut processors = self.processors.clone();
        processors.insert(id.clone(), processor);
        let order = evaluation_order(&processors).map_err(cycle)?;

        // Nothing reads the new output yet, so it is the only one to evaluate.
        let mut streams = self.streams.clone();
        let report = evaluate(&processors, &[id], &mut streams, None)?;

        self.streams = streams;
        self.processors = processors;
        self.order = order;
        Ok(report)
    }

    fn remove_processor_batch(&mut self, id: &str) -> Result<Processor, UpdateError> {
        let processor = self
            .processors
            .get(id)
            .ok_or_else(|| UpdateError::UnknownProcessor { id: id.into() })?;
        let output = processor.output();
        if let Some(reader) = self.reader_of(output.as_str()) {
            return Err(UpdateError::Read {
                stream: output.clone(),
                by: reader.id().clone(),
            });
        }

        let processor = self
            .processors
            .remove(id)
            .expect("the processor was just found");
        self.order = evaluation_order(&self.processors)
            .expect("taking a processor out of an order without cycles leaves none");
        self.streams.remove(processor.output().as_str());
        Ok(processor)
    }

    fn relabel_batch(&mut self, id: &str, attribute: String) -> Result<(), UpdateError> {
        let id = StreamId::from(id);
        self.writable(&id)?;
        Ok(streams::relabel(&mut self.streams, id.as_str(), attribute)?)
    }

    fn observe_batch(&mut self, extent: &Extent) -> Result<Report, UpdateError> {
        let derived: BTreeSet<StreamId> = self.derived().cloned().collect();
        self.change(None, |streams| {
            streams::observe(streams, extent, &derived);
            Ok(())
        })
    }

    /// Apply `edit` to a copy of the streams, evaluate the processors it
    /// affects (`None`: all of them), and keep the result only if both succeed.
    fn change(
        &mut self,
        changed: Option<BTreeSet<StreamId>>,
        edit: impl FnOnce(&mut Streams) -> Result<(), RecordError>,
    ) -> Result<Report, UpdateError> {
        let mut streams = self.streams.clone();
        edit(&mut streams)?;
        let ids = changed.as_ref().map_or_else(
            || self.order.clone(),
            |changed| affected(&self.processors, &self.order, changed),
        );
        let report = evaluate(&self.processors, &ids, &mut streams, changed.as_ref())?;

        self.streams = streams;
        Ok(report)
    }

    /// Refuse to write into `id` if it is derived or a processor's output.
    fn writable(&self, id: &StreamId) -> Result<(), UpdateError> {
        if self.is_derived(id.as_str()) {
            return Err(UpdateError::Derived { stream: id.clone() });
        }
        Ok(())
    }

    /// A processor that reads `id`, the first by id, if any does.
    fn reader_of<'a>(&'a self, id: &'a str) -> Option<&'a Processor> {
        readers(&self.processors, id).next()
    }
}
