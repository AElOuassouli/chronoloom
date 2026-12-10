//! A [`Sequence`] as the [`Event`]s that rebuild it.

use crate::primitives::{Event, TimePointEvent, Value};
use crate::sequences::TimePointSequence;
use crate::sequences::{match_sequence, PointValue, Sequence, TimeIntervalSequence};

impl Sequence {
    /// The events that record this sequence again.
    ///
    /// A point sequence gives an [`Event::Point`] per event, its value as a
    /// [`Value`], in timestamp order, events at one instant in their stored
    /// order. A timeline gives an [`Event::Interval`] per span, the closed
    /// ones with their ends and the open span with the end `None`, cut at
    /// the instant it was (re-)opened as [`timeline_events`] describes.
    ///
    /// Recording them with [`record_batch`] into an empty sequence of the same
    /// shape, dtype, label and unit, then widening its observation time to
    /// this sequence's, gives a sequence equal to this one, and the events of
    /// that sequence equal these. The widening goes through a
    /// [`StreamSystem`] (as [`io::import_sequence`] does), since a standalone
    /// [`with_observation_time`] drops the points stamped [`Timestamp::MAX`].
    /// A float NaN is rebuilt bit for bit, but is equal to nothing, so a
    /// sequence holding one is not equal even to itself.
    ///
    /// [`record_batch`]: Sequence::record_batch
    /// [`StreamSystem`]: crate::stream_system::StreamSystem
    /// [`io::import_sequence`]: crate::io::import_sequence
    /// [`with_observation_time`]: Sequence::with_observation_time
    /// [`Timestamp::MAX`]: crate::Timestamp
    #[must_use]
    pub fn events(&self) -> Vec<Event> {
        match_sequence!(
            self,
            points => point_events(points),
            timeline => timeline_events(timeline)
        )
    }
}

/// The points of `points` as events, in their stored order.
fn point_events<T: PointValue>(points: &TimePointSequence<T>) -> Vec<Event>
where
    Value: From<T>,
{
    points
        .iter()
        .map(|event| {
            Event::Point(TimePointEvent::new(
                event.timestamp(),
                Value::from(event.value().clone()),
            ))
        })
        .collect()
}

/// The spans of `timeline` as the intervals that rebuild it: the closed ones
/// with their ends, then the open span, if any, from the instant it was
/// (re-)opened with the end `None` in place of its stored parts, which the
/// observation time rebuilds.
///
/// The closed spans are cut at that instant, and what was recorded across it
/// is a closed interval starting there, which [`Sequence::record_batch`] reads
/// back as recorded, in one batch with the open one.
fn timeline_events(timeline: &TimeIntervalSequence) -> Vec<Event> {
    let open = timeline.open_since();
    let mut events: Vec<Event> = timeline
        .iter()
        .take_while(|span| open.is_none_or(|(since, _)| span.start() < since))
        .map(|span| Event::Interval {
            start: span.start(),
            end: Some(open.map_or(span.end(), |(since, _)| span.end().min(since))),
        })
        .collect();
    if let Some((since, recorded_until)) = open {
        if recorded_until > since {
            events.push(Event::Interval {
                start: since,
                end: Some(recorded_until),
            });
        }
        events.push(Event::Interval {
            start: since,
            end: None,
        });
    }
    events
}
