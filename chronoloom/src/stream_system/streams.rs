//! The streams of a system, a map from stream id to sequence: recording an
//! update into them, relabelling one, and cutting all of them to an extent or
//! a window of time.

use std::collections::BTreeMap;
use std::ops::Bound;

use crate::primitives::{Event, Timestamp};
use crate::sequences::{Extent, Prepared, Sequence, SequenceError};
use crate::stream_system::{RecordError, StreamId};

use super::update::{timeline_intervals, Pending};
use super::Update;

/// The streams of a system, by id.
pub(crate) type Streams = BTreeMap<StreamId, Sequence>;

/// Record every event in `update` into `streams`, all or nothing.
///
/// Every push in the update is checked against its sequence before anything
/// is recorded, so an update that fails leaves the streams exactly as they
/// were. The events for one stream, from every push to its id, are then
/// checked and recorded together through [`Sequence::check_batch`] and
/// [`Sequence::apply`]: points go in through their sequence's `Extend`, which
/// reorders only when the arrivals broke the time order, and the spans,
/// starts and ends for one timeline in time order (see [`Update`]).
///
/// # Errors
///
/// The first push, in push order, whose id is unknown or holds the other
/// shape or value type, then the first timeline, in the order of its first
/// push, that refuses its spans, starts or ends ([`RecordError::Timeline`]).
pub(crate) fn record_update(streams: &mut Streams, update: Update) -> Result<(), RecordError> {
    for (id, pending) in &update.chunks {
        check(streams, id.as_str(), pending)?;
    }

    let mut gathered: Vec<(StreamId, Vec<Event>, Vec<Timestamp>)> = Vec::new();
    for (id, pending) in update.chunks {
        let index = match gathered.iter().position(|(known, _, _)| *known == id) {
            Some(index) => index,
            None => {
                gathered.push((id, Vec::new(), Vec::new()));
                gathered.len() - 1
            }
        };
        let (_, events, ends) = &mut gathered[index];
        match pending {
            Pending::Events(more) => events.extend(more),
            Pending::Ends(more) => ends.extend(more),
        }
    }

    let mut prepared = Vec::with_capacity(gathered.len());
    for (id, events, ends) in gathered {
        let sequence = streams
            .get(id.as_str())
            .expect("every push was checked against its sequence above");
        let ready = match sequence {
            Sequence::Interval(timeline) => {
                let intervals = events
                    .into_iter()
                    .filter_map(|event| match event {
                        Event::Interval { start, end } => Some((start, end)),
                        Event::Point(_) => None,
                    })
                    .collect();
                timeline_intervals(timeline, intervals, ends)
                    .map(Prepared::Intervals)
                    .map_err(SequenceError::Interval)
            }
            points => points.check_batch(events),
        }
        .map_err(|error| record_error(id.as_str(), error))?;
        prepared.push((id, ready));
    }

    for (id, ready) in prepared {
        streams
            .get_mut(id.as_str())
            .expect("every push was checked against its sequence above")
            .apply(ready);
    }

    Ok(())
}

/// Replace the label of the stream `id`, keeping its id and its data.
///
/// # Errors
///
/// [`RecordError::Unknown`] if no stream is under `id`; nothing changes.
pub(crate) fn relabel(
    streams: &mut Streams,
    id: &str,
    label: impl Into<String>,
) -> Result<(), RecordError> {
    streams
        .get_mut(id)
        .ok_or_else(|| unknown(id))?
        .set_label(label);
    Ok(())
}

/// Narrow the extent of every stream to its overlap with `extent`, cutting
/// the data outside it.
pub(super) fn observe(streams: &mut Streams, extent: &Extent) {
    for stream in streams.values_mut() {
        stream.observe(extent);
    }
}

/// Every stream cut to `bounds`, each keeping its id and label.
pub(super) fn slice(streams: &Streams, bounds: (Bound<Timestamp>, Bound<Timestamp>)) -> Streams {
    streams
        .iter()
        .map(|(id, stream)| (id.clone(), stream.slice(bounds)))
        .collect()
}

/// Whether `pending` could be recorded into the stream `id`.
fn check(streams: &Streams, id: &str, pending: &Pending) -> Result<(), RecordError> {
    let stream = streams.get(id).ok_or_else(|| unknown(id))?;

    let fits = |event: &Event| match (stream.dtype(), event) {
        (Some(expected), Event::Point(point)) if point.value().dtype() != expected => {
            Err(SequenceError::DTypeMismatch {
                expected,
                found: point.value().dtype(),
            })
        }
        (Some(_), Event::Point(_)) | (None, Event::Interval { .. }) => Ok(()),
        _ => Err(SequenceError::ShapeMismatch),
    };
    match pending {
        Pending::Events(events) => events.iter().try_for_each(fits),
        Pending::Ends(_) if stream.dtype().is_none() => Ok(()),
        Pending::Ends(_) => Err(SequenceError::ShapeMismatch),
    }
    .map_err(|error| record_error(id, error))
}

/// `error`, met recording into the stream `id`, as a [`RecordError`].
fn record_error(id: &str, error: SequenceError) -> RecordError {
    let stream = id.to_owned();
    match error {
        SequenceError::ShapeMismatch => RecordError::ShapeMismatch { stream },
        SequenceError::DTypeMismatch { expected, found } => RecordError::ValueTypeMismatch {
            stream,
            expected,
            found,
        },
        SequenceError::Interval(error) => RecordError::Timeline { stream, error },
    }
}

fn unknown(id: &str) -> RecordError {
    RecordError::Unknown {
        stream: id.to_owned(),
    }
}
