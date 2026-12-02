//! The data an update brings to a stream system.

use core::any;
use core::fmt;

use crate::primitives::{TimeIntervalEvent, TimePointEvent, Timestamp};
use crate::sequences::interval::TimelineInput;
use crate::sequences::TimePointSequence;

use crate::sequences::{ErasedPoints, PointValue};
use crate::stream_system::StreamId;

/// Points, and spans, starts and ends of spans, to record into the streams of a
/// [`StreamSystem`], by stream, all or nothing.
///
/// An update maps stream ids to the events that arrived for them, such as one tick
/// of a sensor system. Each push names its stream and carries events of one value
/// type, so `f64` readings and `String` log lines can travel in the same
/// update.
///
/// A timeline takes whole spans, or the starts and ends of its spans as they
/// happen: a start opens a span, which stays open until an end closes it. The
/// spans, starts and ends of one update for one timeline are recorded in time
/// order, whatever the order they were pushed in: by instant (a span by its
/// start), and at one instant an end first, then a span, then a start, so
/// `end 10, start 10` re-opens the span. After putting them in time order, they
/// are refused, and the whole update with them, as
/// [`TimeIntervalSequence::insert`], [`start_at`] and [`end_at`] would refuse
/// them, so the refusal names the first instant in time order that fails,
/// which may not be the first one pushed. A span that falls between a start and
/// the end that closes it is refused, since it would follow an open span: with
/// `starts [0], ends [20], spans [(5, 8)]` the span at 5 comes while the span
/// from 0 is open.
///
/// A start and the end that closes it give the spans the whole span gives. A
/// start with no end yet leaves the span open: known active over the run of
/// the timeline's extent holding the start, from it on, and unknown after it,
/// the later runs included; the start grows the extent only by its own
/// instant, and over the default extent of everything it is known at that
/// instant only (see [open spans][open]).
///
/// ```
/// use chronoloom::{TimeIntervalEvent, TimePointEvent};
/// use chronoloom::stream_system::Update;
///
/// let mut update = Update::new();
/// update
///     .points("temperature", [TimePointEvent::new(10, 21.5_f64), TimePointEvent::new(11, 21.7)])
///     .points("log", [TimePointEvent::new(10, String::from("boot"))])
///     .spans("up", [TimeIntervalEvent::span(0, 10)?])
///     .starts("door", [20])
///     .ends("door", [25]);
///
/// assert_eq!(update.len(), 6);
/// # Ok::<(), chronoloom::IntervalError>(())
/// ```
///
/// Pushing is never checked against a system, because an update does not know
/// which system it is for. Every check happens when it is recorded, and the
/// update is recorded whole or not at all. Pushing to one stream twice is fine:
/// both sets of events are recorded.
///
/// [`StreamSystem`]: super::StreamSystem
/// [`end_at`]: crate::sequences::TimeIntervalSequence::end_at
/// [`start_at`]: crate::sequences::TimeIntervalSequence::start_at
/// [`TimeIntervalSequence::insert`]: crate::sequences::TimeIntervalSequence::insert
/// [open]: crate::sequences::TimeIntervalSequence#an-open-last-span
#[derive(Debug, Default)]
pub struct Update {
    /// In push order. Kept as pushed rather than grouped by stream, so a second
    /// push to one stream never has to reconcile its value type with the first —
    /// the system checks each against the sequence it is for.
    pub(crate) chunks: Vec<(StreamId, Pending)>,
}

impl Update {
    /// Create an empty update.
    #[must_use]
    pub const fn new() -> Self {
        Self { chunks: Vec::new() }
    }

    /// Add point events for the sequence for `stream`.
    ///
    /// The events may be in any order; recording puts them in time order.
    pub fn points<T: PointValue>(
        &mut self,
        stream: impl Into<StreamId>,
        events: impl IntoIterator<Item = TimePointEvent<T>>,
    ) -> &mut Self {
        let events: Vec<TimePointEvent<T>> = events.into_iter().collect();
        self.chunks
            .push((stream.into(), Pending::Points(Box::new(events))));

        self
    }

    /// Add spans for the timeline for `stream`.
    pub fn spans(
        &mut self,
        stream: impl Into<StreamId>,
        spans: impl IntoIterator<Item = TimeIntervalEvent<()>>,
    ) -> &mut Self {
        self.timeline(stream, spans.into_iter().map(TimelineInput::Span))
    }

    /// Add starts for the timeline for `stream`: each opens a span at its
    /// instant.
    pub fn starts(
        &mut self,
        stream: impl Into<StreamId>,
        instants: impl IntoIterator<Item = Timestamp>,
    ) -> &mut Self {
        self.timeline(stream, instants.into_iter().map(TimelineInput::Start))
    }

    /// Add ends for the timeline for `stream`: each closes the open span at its
    /// instant.
    pub fn ends(
        &mut self,
        stream: impl Into<StreamId>,
        instants: impl IntoIterator<Item = Timestamp>,
    ) -> &mut Self {
        self.timeline(stream, instants.into_iter().map(TimelineInput::End))
    }

    fn timeline(
        &mut self,
        stream: impl Into<StreamId>,
        inputs: impl Iterator<Item = TimelineInput>,
    ) -> &mut Self {
        self.chunks
            .push((stream.into(), Pending::Timeline(inputs.collect())));

        self
    }

    /// How many events, spans, starts and ends the update carries, across every
    /// stream.
    #[must_use]
    pub fn len(&self) -> usize {
        self.chunks.iter().map(|(_, pending)| pending.len()).sum()
    }

    /// Whether the update carries nothing at all: no events, spans, starts or
    /// ends.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The events one push carried, waiting to be recorded.
#[derive(Debug)]
pub(crate) enum Pending {
    Points(Box<dyn ErasedEvents>),
    Timeline(Vec<TimelineInput>),
}

impl Pending {
    fn len(&self) -> usize {
        match self {
            Self::Points(events) => events.len(),
            Self::Timeline(inputs) => inputs.len(),
        }
    }
}

/// A `Vec` of point events whose value type is known only at run time, and
/// can be checked against a sequence before it is moved into one.
pub(crate) trait ErasedEvents: fmt::Debug + Send + Sync {
    fn len(&self) -> usize;
    fn value_type_name(&self) -> &'static str;
    /// Whether `target` is a point sequence these events can be recorded into.
    fn fits(&self, target: &dyn ErasedPoints) -> bool;
    /// Move the events into `target`.
    ///
    /// # Panics
    ///
    /// If `target` does not [fit](ErasedEvents::fits). Callers check first.
    fn record_into(self: Box<Self>, target: &mut dyn ErasedPoints);
}

impl<T: PointValue> ErasedEvents for Vec<TimePointEvent<T>> {
    fn len(&self) -> usize {
        Vec::len(self)
    }

    fn value_type_name(&self) -> &'static str {
        any::type_name::<T>()
    }

    fn fits(&self, target: &dyn ErasedPoints) -> bool {
        target.as_any().is::<TimePointSequence<T>>()
    }

    fn record_into(self: Box<Self>, target: &mut dyn ErasedPoints) {
        target
            .as_any_mut()
            .downcast_mut::<TimePointSequence<T>>()
            .expect("the value type is checked before anything is recorded")
            .extend(*self);
    }
}
