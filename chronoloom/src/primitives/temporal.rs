//! What every event shares: where it starts and where it ends.

use super::event::Event;
use super::interval::TimeIntervalEvent;
use super::time_point::TimePointEvent;
use super::Timestamp;

/// The times of an event of any shape: where it starts and where it ends.
///
/// Generic code reads the times of any event through it. A point starts and
/// ends at its instant; an interval ends at its end, excluded, and an
/// [`Event::Interval`] not closed yet has no end.
///
/// ```
/// use chronoloom::primitives::{Event, Temporal, TimeIntervalEvent, TimePointEvent};
///
/// fn bounds(event: &impl Temporal) -> (i64, Option<i64>) {
///     (event.start(), event.end())
/// }
///
/// assert_eq!(bounds(&TimePointEvent::new(4, ())), (4, Some(4)));
/// assert_eq!(bounds(&TimeIntervalEvent::span(0, 5)?), (0, Some(5)));
/// assert_eq!(bounds(&Event::Interval { start: 3, end: None }), (3, None));
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// [`TimeIntervalEvent`] has inherent `start()` and `end()` too, which a call
/// on the event itself picks: its `end()` returns the end without `Some`.
pub trait Temporal {
    /// The first instant of the event.
    fn start(&self) -> Timestamp;
    /// Where the event ends: its instant for a point, its end, excluded, for an
    /// interval, and `None` for an interval not closed yet.
    fn end(&self) -> Option<Timestamp>;
}

impl<T> Temporal for TimePointEvent<T> {
    fn start(&self) -> Timestamp {
        self.timestamp()
    }

    fn end(&self) -> Option<Timestamp> {
        Some(self.timestamp())
    }
}

impl<T> Temporal for TimeIntervalEvent<T> {
    fn start(&self) -> Timestamp {
        Self::start(self)
    }

    fn end(&self) -> Option<Timestamp> {
        Some(Self::end(self))
    }
}

impl Temporal for Event {
    fn start(&self) -> Timestamp {
        match self {
            Self::Point(point) => point.timestamp(),
            Self::Interval { start, .. } => *start,
        }
    }

    fn end(&self) -> Option<Timestamp> {
        match self {
            Self::Point(point) => Some(point.timestamp()),
            Self::Interval { end, .. } => *end,
        }
    }
}
