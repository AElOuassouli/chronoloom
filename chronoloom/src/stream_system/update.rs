//! The data an update brings to a stream system.

use crate::primitives::{Event, IntervalError, TimeIntervalEvent, TimePointEvent, Timestamp};
use crate::sequences::interval::Bounds;
use crate::sequences::{Holds, PointValue, TimeIntervalSequence};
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
        let events = events
            .into_iter()
            .map(|event| Event::Point(event.map(T::into_value)))
            .collect();
        self.chunks.push((stream.into(), Pending::Events(events)));

        self
    }

    /// Add spans for the timeline for `stream`.
    pub fn spans(
        &mut self,
        stream: impl Into<StreamId>,
        spans: impl IntoIterator<Item = TimeIntervalEvent<()>>,
    ) -> &mut Self {
        let events = spans.into_iter().map(|span| Event::Interval {
            start: span.start(),
            end: Some(span.end()),
        });
        self.chunks
            .push((stream.into(), Pending::Events(events.collect())));

        self
    }

    /// Add starts for the timeline for `stream`: each opens a span at its
    /// instant.
    pub fn starts(
        &mut self,
        stream: impl Into<StreamId>,
        instants: impl IntoIterator<Item = Timestamp>,
    ) -> &mut Self {
        let events = instants
            .into_iter()
            .map(|start| Event::Interval { start, end: None });
        self.chunks
            .push((stream.into(), Pending::Events(events.collect())));

        self
    }

    /// Add ends for the timeline for `stream`: each closes the open span at its
    /// instant.
    pub fn ends(
        &mut self,
        stream: impl Into<StreamId>,
        instants: impl IntoIterator<Item = Timestamp>,
    ) -> &mut Self {
        self.chunks
            .push((stream.into(), Pending::Ends(instants.into_iter().collect())));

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
///
/// An end needs the instant the span it closes was opened at, which only the
/// timeline it is recorded into knows, so ends wait apart until then (see
/// [`timeline_intervals`]).
#[derive(Debug)]
pub(crate) enum Pending {
    Events(Vec<Event>),
    Ends(Vec<Timestamp>),
}

impl Pending {
    fn len(&self) -> usize {
        match self {
            Self::Events(events) => events.len(),
            Self::Ends(instants) => instants.len(),
        }
    }
}

/// The spans, starts and ends an update brings to `timeline`, as the
/// intervals that record them in the order they are recorded in, or the first
/// refusal in that order, without changing the timeline.
///
/// The order is the update's (see [`Update`]): by instant, a span by its start
/// and an end by its own instant, and at one instant an end, then a span, then
/// a start. An end becomes the interval from the instant the span it closes
/// was (re-)opened, read from a copy of the [spans it can reach] as the
/// intervals before it leave it.
///
/// # Errors
///
/// The refusal of [`TimeIntervalSequence::insert`], [`start_at`] or
/// [`end_at`] the first interval in that order meets.
///
/// [spans it can reach]: TimeIntervalSequence::reachable_tail
/// [`end_at`]: TimeIntervalSequence::end_at
/// [`start_at`]: TimeIntervalSequence::start_at
pub(crate) fn timeline_intervals(
    timeline: &TimeIntervalSequence,
    intervals: Vec<Bounds>,
    ends: Vec<Timestamp>,
) -> Result<Vec<Bounds>, IntervalError> {
    /// One piece of the update, with its place in time order.
    enum Edge {
        End(Timestamp),
        Span(Timestamp, Timestamp),
        Start(Timestamp),
    }
    let order = |edge: &Edge| match *edge {
        Edge::End(at) => (at, 0),
        Edge::Span(start, _) => (start, 1),
        Edge::Start(at) => (at, 2),
    };

    let mut edges: Vec<Edge> = ends.into_iter().map(Edge::End).collect();
    edges.extend(intervals.into_iter().map(|(start, end)| match end {
        Some(end) => Edge::Span(start, end),
        None => Edge::Start(start),
    }));
    edges.sort_by_key(order);
    let Some(from) = edges.first().map(|edge| order(edge).0) else {
        return Ok(Vec::new());
    };

    let mut tail = timeline.reachable_tail(from);
    edges
        .into_iter()
        .map(|edge| match edge {
            Edge::Span(start, end) => {
                tail.insert(TimeIntervalEvent::span(start, end)?)?;
                Ok((start, Some(end)))
            }
            Edge::Start(at) => {
                tail.start_at(at)?;
                Ok((at, None))
            }
            Edge::End(at) => {
                let since = tail.open_since().map(|(since, _)| since);
                tail.end_at(at)?;
                let since = since.expect("`end_at` accepts an end only while a span is open");
                Ok((since, Some(at)))
            }
        })
        .collect()
}
