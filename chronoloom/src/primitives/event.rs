//! An event of either shape, its value of any dtype.

use super::time_point::TimePointEvent;
use super::value::Value;
use super::Timestamp;

/// An event of either shape: a point carrying a [`Value`] of any dtype, or the
/// bounds of an interval.
///
/// It is the one kind of input a sequence of either shape can take, so events
/// for many streams can travel together. It is plain data: no constructors,
/// and no validation, so an `Interval` may hold an `end` at or before its
/// `start` (the sequence that records it refuses one).
///
/// An `Interval` with `end: None` is an interval not closed yet; an
/// `Interval` with the same `start` and an `end`, recorded in a later batch,
/// closes it. In the same batch, the two are a span open since `start` with
/// what the closed one spans recorded across it (see
/// [`Sequence::record_batch`]). The rules of spans, open and closed, are
/// those of [`TimeIntervalSequence`].
///
/// ```
/// use chronoloom::primitives::{Event, Temporal, TimePointEvent, Value};
///
/// let reading = Event::Point(TimePointEvent::new(10, Value::from(21.5)));
/// let open = Event::Interval { start: 3, end: None };
///
/// assert_eq!((reading.start(), reading.end()), (10, Some(10)));
/// assert_eq!((open.start(), open.end()), (3, None));
/// ```
///
/// With the `serde` feature, an event is saved as its variant in snake case,
/// holding the point or the bounds: `{"interval": {"start": 3, "end": null}}`.
/// A point's value is saved as a [`Value`] is, so with `serde_json` a point
/// holding a float that is not finite is written with `null`, which does not
/// load back.
///
/// [`Sequence::record_batch`]: crate::sequences::Sequence::record_batch
/// [`TimeIntervalSequence`]: crate::sequences::TimeIntervalSequence
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Event {
    /// A value observed at an instant.
    Point(TimePointEvent<Value>),
    /// The bounds of an interval, its `end` `None` while it is not closed.
    Interval {
        /// The first instant of the interval.
        start: Timestamp,
        /// The first instant after the interval, `None` while it is not closed.
        end: Option<Timestamp>,
    },
}
