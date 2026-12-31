//! The main abstraction of the crate: a system of streams.

use std::collections::BTreeMap;
use std::ops::RangeBounds;

use crate::expression::{EvaluationError, Expression, Graph, SequenceBindings};
use crate::primitives::{Event, Timestamp};
use crate::sequences::{ObservationTime, TimeIntervalSequence, TimePointSequence};
use crate::sequences::{PointValue, Sequence};

use super::streams::{self, Streams};
use super::{DatasetMode, DeriveError, RecordError};

/// The streams of a subject, kept up to date as data arrives.
///
/// A stream system is three things: its [`DatasetMode`], its observation
/// time, and its streams, each a [`Sequence`] held under its
/// [`label`](Sequence::label), which is unique within the system. A stream is
/// the raw data: a point sequence of a basic value type (see
/// [`PointValue`](crate::PointValue)) or an interval sequence, with its observation
/// time.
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
/// # Observation time
///
/// The system's [`observation_time`](StreamSystem::observation_time) is when
/// it was recording, `None` for a new system. Every stream's observation time
/// lies inside the system's, and in this version equals it: a stream is
/// observed whenever the system is, whether or not it reported.
///
/// - Recording grows it to the hull of itself and of every stream's, as each
///   stream grows its own from its data, and every stream gets it, so an open
///   span in any stream is stored up to the shared end. A refused change
///   leaves it as it was.
/// - [`insert_stream`](StreamSystem::insert_stream) grows it to cover the
///   inserted stream's, and every stream, the new one included, gets it.
/// - [`set_observation_time`](StreamSystem::set_observation_time) widens it,
///   and refuses one that does not cover it
///   ([`RecordError::NotCovering`]).
/// - [`observe`](StreamSystem::observe) and [`slice`](StreamSystem::slice)
///   narrow it, cutting the data outside, to `None` when nothing is left.
///
/// Relabelling, removing a stream and switching the mode keep it.
///
/// ```
/// use std::collections::BTreeMap;
///
/// use chronoloom::primitives::Event;
/// use chronoloom::sequences::ObservationTime;
/// use chronoloom::stream_system::StreamSystem;
/// use chronoloom::TimeIntervalSequence;
///
/// let mut house = StreamSystem::batch();
/// house.insert_stream(TimeIntervalSequence::new("kitchen"))?;
/// house.insert_stream(TimeIntervalSequence::new("hall"))?;
/// assert_eq!(house.observation_time(), None);
///
/// house.record_batch(BTreeMap::from([
///     ("kitchen".to_owned(), vec![Event::Interval { start: 0, end: Some(10) }]),
///     ("hall".to_owned(), vec![Event::Interval { start: 20, end: Some(30) }]),
/// ]))?;
/// let recording = ObservationTime::new(0, 30)?;
/// assert_eq!(house.observation_time(), Some(recording));
///
/// // The kitchen is known inactive while the hall reported, and the reverse.
/// let kitchen = house.intervals("kitchen").unwrap();
/// assert_eq!(kitchen.observation_time(), Some(recording));
/// assert!(!kitchen.contains(25) && kitchen.is_observed(25));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// Recording names each stream by its label, and a batch that names a stream
/// the system does not hold changes nothing.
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
///
/// # Expressions
///
/// [`evaluate`](StreamSystem::evaluate) evaluates an [`Expression`] over the
/// streams, each leaf the label of a stream: it calls
/// [`Expression::evaluate`] with the system's streams and adds nothing, so
/// the result is the same as over the sequences on their own. The system is
/// not changed; the result, labelled with the expression written out, can be
/// inserted as a new stream.
///
/// [`derive`](StreamSystem::derive) evaluates several expressions at once,
/// each under an output name, and inserts every result as a stream under its
/// name, narrowed to the system's observation time, so the system keeps its
/// own: results are stored beside the data, read and saved as any stream.
/// It is all or nothing, and runs once: nothing is re-evaluated as data
/// arrives.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamSystem {
    /// How the system takes its data.
    mode: DatasetMode,
    /// When the system was recording: every stream's observation time equals
    /// it.
    observation_time: Option<ObservationTime>,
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
            observation_time: None,
            streams: BTreeMap::new(),
        }
    }

    /// When the system was recording, `None` while it has observed no
    /// instant. Every stream's observation time equals it.
    #[must_use]
    pub const fn observation_time(&self) -> Option<ObservationTime> {
        self.observation_time
    }

    /// Widen the observation time of the system, and of every stream, to
    /// `observation_time`, cutting nothing.
    ///
    /// # Errors
    ///
    /// [`RecordError::NotCovering`] if `observation_time` does not cover the
    /// system's; nothing changes then.
    pub fn set_observation_time(
        &mut self,
        observation_time: ObservationTime,
    ) -> Result<(), RecordError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => {
                if let Some(current) = self.observation_time {
                    if !observation_time.covers(current.start(), current.end()) {
                        return Err(RecordError::NotCovering {
                            current,
                            requested: observation_time,
                        });
                    }
                }
                self.observation_time = Some(observation_time);
                self.share_observation_time();
                Ok(())
            }
        }
    }

    /// Grow the system's observation time to the hull of itself and every
    /// stream's, then give it to every stream that does not hold it yet: a
    /// stream that already holds it is left untouched, so recording inside
    /// the observation time costs nothing in the other streams.
    fn share_observation_time(&mut self) {
        self.observation_time = self
            .streams
            .values()
            .fold(self.observation_time, |hull, stream| {
                ObservationTime::joined(hull, stream.observation_time())
            });
        if let Some(observation_time) = self.observation_time {
            for stream in self.streams.values_mut() {
                if stream.observation_time() != Some(observation_time) {
                    stream.widen_observation_time(observation_time);
                }
            }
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
    /// [`Sequence::record_event`] records it, then share the observation time
    /// it grew with every stream.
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
                    })?;
                self.share_observation_time();
                Ok(())
            }
        }
    }

    /// Record each list of `events` into the stream under its label, as
    /// [`Sequence::record_batch`] records it, all or nothing across streams,
    /// then share the observation time it grew with every stream.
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
                streams::record_batch(&mut self.streams, events)?;
                self.share_observation_time();
                Ok(())
            }
        }
    }

    /// Add `sequence` under its [`label`](Sequence::label), growing the
    /// system's observation time to cover the sequence's, and give it to
    /// every stream, the new one included.
    ///
    /// The result of an operator, from [`evaluate`](Self::evaluate) among
    /// others, is observed over [`ObservationTime::everything`]: inserted as
    /// it is, it widens every stream to the whole range, so instants nobody
    /// recorded read known inactive and an open span is stored up to the end
    /// of time. Narrow it to your own window first, with
    /// [`Sequence::with_observation_time`], or let
    /// [`derive`](Self::derive) evaluate and insert it narrowed to the
    /// system's observation time.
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
                self.share_observation_time();
                Ok(())
            }
        }
    }

    /// Take the stream labelled `label` out of the system, and return it:
    /// `None` if the system holds no stream labelled `label`. The system keeps
    /// its observation time.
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

    /// Narrow the system's observation time, and every stream's, to its
    /// overlap with `observation_time`, cutting the data outside it: `None`
    /// when they do not overlap.
    ///
    /// Narrowing the end forgets what comes after it: a later record grows
    /// the observation time back, and every stream reads known inactive over
    /// the regrown stretch, a span cut there included. A stream whose open
    /// span started at or after the new end is closed, so it reads known
    /// inactive until its end arrives, though ongoing. Narrowing the start is
    /// safe while nothing is recorded before the new start; a record there
    /// grows the observation time back the same way.
    ///
    /// # Errors
    ///
    /// None for now.
    pub fn observe(&mut self, observation_time: &ObservationTime) -> Result<(), RecordError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => {
                self.observation_time =
                    ObservationTime::shared(self.observation_time, Some(*observation_time));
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

    /// The interval sequence labelled `label`.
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

    /// The system cut to `range`: its observation time narrowed to the range,
    /// `None` when they do not overlap, every stream sliced, labels and mode
    /// kept.
    ///
    /// Cutting the end forgets as [`observe`](Self::observe) does: recording
    /// into the slice later reads every stream known inactive over what was
    /// cut, and a stream whose open span started at or after the cut is
    /// closed.
    #[must_use]
    pub fn slice(&self, range: impl RangeBounds<Timestamp>) -> Self {
        let bounds = (range.start_bound().cloned(), range.end_bound().cloned());
        Self {
            mode: self.mode,
            observation_time: ObservationTime::shared(
                self.observation_time,
                ObservationTime::of_range(&bounds),
            ),
            streams: streams::slice(&self.streams, bounds),
        }
    }

    /// The value of `expression` over the system's streams, each leaf the
    /// label of a stream, as [`Expression::evaluate`] gives it; the streams
    /// are only read.
    ///
    /// A result built by an operator is observed over
    /// [`ObservationTime::everything`], whatever the system's observation
    /// time: narrow it to your own window before giving it to
    /// [`insert_stream`](Self::insert_stream), which would otherwise widen
    /// every stream to the whole range.
    ///
    /// # Errors
    ///
    /// What [`Expression::evaluate`] reports, such as
    /// [`EvaluationError::Shape`] listing a
    /// [`ShapeError::UnknownStream`](crate::expression::ShapeError::UnknownStream)
    /// for each name no stream is labelled with, listed once.
    pub fn evaluate(&self, expression: &Expression) -> Result<Sequence, EvaluationError> {
        // The streams are keyed by their label, so no label is given twice.
        expression.evaluate(&SequenceBindings::new(self.streams.values())?)
    }

    /// Evaluate each of `outputs`, an expression under its name, over the
    /// system's streams, and insert every result as a stream labelled with
    /// its name, narrowed to the system's observation time.
    ///
    /// The outputs are compiled into one [`Graph`] over the streams, so a
    /// stream read by several outputs is read once. Each output reads the
    /// streams the system held before the call only: an output does not read
    /// another output's result, so a name an output gives is not a leaf of
    /// the others. Each result, observed over [`ObservationTime::everything`]
    /// as an operator gives it, is narrowed with
    /// [`Sequence::with_observation_time`] to the system's observation time,
    /// which is therefore unchanged. A system observed over no instant gives
    /// each result empty and observed over no instant, as its streams are:
    /// `with_observation_time` takes an observation time, so the result is
    /// [sliced](Sequence::slice) to an empty range instead.
    ///
    /// A derived stream is labelled observed over the system's observation
    /// time, even where its expression read instants outside it
    /// (`shift(X, -5)`, the sequence `transform`) or a
    /// `state_active_between` span is still open (the unclosed tail is
    /// dropped); there it reads as inactive, not unknown. The operators are
    /// two-valued: propagating what is unknown through them is not
    /// implemented.
    ///
    /// ```
    /// use std::collections::BTreeMap;
    ///
    /// use chronoloom::expression::Expression;
    /// use chronoloom::primitives::{Event, TimePointEvent, Value};
    /// use chronoloom::{ObservationTime, StreamSystem, TimePointSequence};
    ///
    /// let point = |timestamp, value: &str| Event::Point(TimePointEvent::new(timestamp, Value::from(value)));
    /// let mut room = StreamSystem::batch();
    /// room.insert_stream(TimePointSequence::<String>::new("motion"))?;
    /// room.record_batch(BTreeMap::from([(
    ///     "motion".to_owned(),
    ///     vec![point(10, "start"), point(25, "end"), point(40, "start"), point(50, "end")],
    /// )]))?;
    /// let window = ObservationTime::new(0, 100)?;
    /// room.set_observation_time(window)?;
    ///
    /// let motion = Expression::leaf("motion");
    /// let moving = Expression::state_active_between(motion.clone().equals("start"), motion.equals("end"));
    /// room.derive([("moving".to_owned(), moving.clone()), ("still".to_owned(), !moving)])?;
    ///
    /// let spans = |label| room.intervals(label).unwrap().iter().map(|span| span.bounds()).collect::<Vec<_>>();
    /// assert_eq!(spans("moving"), [(10, 25), (40, 50)]);
    /// // `¬` is cut to the system's observation time, which is unchanged.
    /// assert_eq!(spans("still"), [(0, 10), (25, 40), (50, 100)]);
    /// assert_eq!(room.observation_time(), Some(window));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Nothing changes when it returns one of these:
    ///
    /// - [`DeriveError::Duplicate`] for the first output, in the order given,
    ///   whose name a stream of the system already carries;
    /// - [`DeriveError::Evaluation`] with what compiling and evaluating the
    ///   outputs reports, as [`Expression::evaluate`] does: every error of
    ///   compiling as [`EvaluationError::Shape`], an output name given twice
    ///   ([`ShapeError::DuplicateOutput`](crate::expression::ShapeError::DuplicateOutput))
    ///   among them, then the first error of evaluating.
    pub fn derive(
        &mut self,
        outputs: impl IntoIterator<Item = (String, Expression)>,
    ) -> Result<(), DeriveError> {
        match self.mode {
            DatasetMode::Batch | DatasetMode::Live => {
                let outputs: Vec<(String, Expression)> = outputs.into_iter().collect();
                if let Some((label, _)) = outputs
                    .iter()
                    .find(|(label, _)| self.streams.contains_key(label))
                {
                    return Err(DeriveError::Duplicate {
                        label: label.clone(),
                    });
                }
                // The streams are keyed by their label, so no label is given
                // twice.
                let bindings = SequenceBindings::new(self.streams.values())
                    .map_err(DeriveError::Evaluation)?;
                let graph = Graph::compile(outputs, &bindings)
                    .map_err(|errors| DeriveError::Evaluation(EvaluationError::Shape(errors)))?;
                let results = graph.evaluate(&bindings).map_err(DeriveError::Evaluation)?;
                // Nothing can fail from here: no output name is a stream's
                // and compiling refused a name given twice, so each result
                // goes under a free label, which `SequenceBindings` gave it;
                // each is observed over the system's observation time, so no
                // stream needs widening.
                for (label, result) in results {
                    let narrowed = match self.observation_time {
                        Some(observation_time) => result.with_observation_time(observation_time),
                        None => result.slice(0..0),
                    };
                    self.streams.insert(label, narrowed);
                }
                Ok(())
            }
        }
    }
}
