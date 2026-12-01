//! The streams of a system, a map from stream id to sequence: recording an
//! update into them, relabelling one, and cutting all of them to an extent or
//! a window of time.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;

use crate::primitives::Timestamp;
use crate::sequences::interval::{sort_inputs, TimelineInput};
use crate::sequences::Extent;
use crate::store::{RecordError, Sequence, StreamId};

use super::update::Pending;
use super::Update;

/// The streams and derived streams of a system, by id.
pub(super) type Streams = BTreeMap<StreamId, Sequence>;

/// Record every event in `update` into `streams`, all or nothing.
///
/// Every push in the update is checked against its sequence before anything
/// is recorded, so an update that fails leaves the streams exactly as they
/// were. Each push of points then goes in through its sequence's `Extend`,
/// which reorders only when the arrivals broke the time order, so an update of
/// in-order events costs no sorting, and is cheaper than recording them one
/// by one. The spans, starts and ends for one timeline, from every push to its
/// id, are added together in time order (see [`Update`]).
///
/// # Errors
///
/// The first push, in push order, whose id is unknown or holds the other
/// shape or value type, then the first timeline, in the order of its first
/// push, that refuses its spans, starts or ends ([`RecordError::Timeline`]).
pub(super) fn record_update(streams: &mut Streams, update: Update) -> Result<(), RecordError> {
    for (key, pending) in &update.chunks {
        check(streams, key.as_str(), pending)?;
    }

    let mut points = Vec::new();
    let mut timelines: Vec<(StreamId, Vec<TimelineInput>)> = Vec::new();
    for (key, pending) in update.chunks {
        match pending {
            Pending::Points(events) => points.push((key, events)),
            Pending::Timeline(inputs) => {
                match timelines.iter_mut().find(|(known, _)| *known == key) {
                    Some((_, gathered)) => gathered.extend(inputs),
                    None => timelines.push((key, inputs)),
                }
            }
        }
    }

    for (key, inputs) in &mut timelines {
        sort_inputs(inputs);
        streams
            .get(key.as_str())
            .and_then(Sequence::as_time_interval)
            .expect("every push was checked against its sequence above")
            .check_inputs(inputs)
            .map_err(|error| RecordError::Timeline {
                key: key.as_str().to_owned(),
                error,
            })?;
    }

    for (key, events) in points {
        let Some(Sequence::TimePoint(sequence)) = streams.get_mut(key.as_str()) else {
            unreachable!("every push was checked against its sequence above");
        };
        events.record_into(sequence.as_erased_mut());
    }
    for (key, inputs) in timelines {
        let Some(Sequence::TimeInterval(timeline)) = streams.get_mut(key.as_str()) else {
            unreachable!("every push was checked against its sequence above");
        };
        timeline.add_inputs(inputs);
    }

    Ok(())
}

/// Replace the attribute of the stream `key`, keeping its id and its data.
///
/// # Errors
///
/// [`RecordError::Unknown`] if no stream is under `key`; nothing changes.
pub(super) fn relabel(
    streams: &mut Streams,
    key: &str,
    attribute: impl Into<String>,
) -> Result<(), RecordError> {
    streams
        .get_mut(key)
        .ok_or_else(|| unknown(key))?
        .set_label(attribute.into());
    Ok(())
}

/// Narrow the extent of every stream but the `derived` ones to its overlap
/// with `extent`, cutting the data outside it.
///
/// Derived streams are left as they were, so that evaluating their processors
/// again compares the new outputs with the old ones.
pub(super) fn observe(streams: &mut Streams, extent: &Extent, derived: &BTreeSet<StreamId>) {
    for (key, stream) in streams.iter_mut() {
        if derived.contains(key) {
            continue;
        }
        match stream {
            Sequence::TimePoint(points) => points.as_erased_mut().observe(extent),
            Sequence::TimeInterval(timeline) => timeline.observe(extent),
        }
    }
}

/// Every stream cut to `bounds`, each keeping its id and label.
pub(super) fn slice(streams: &Streams, bounds: (Bound<Timestamp>, Bound<Timestamp>)) -> Streams {
    streams
        .iter()
        .map(|(key, stream)| (key.clone(), stream.slice(bounds)))
        .collect()
}

/// Whether `pending` could be recorded into the stream `key`.
fn check(streams: &Streams, key: &str, pending: &Pending) -> Result<(), RecordError> {
    let stream = streams.get(key).ok_or_else(|| unknown(key))?;

    match (stream, pending) {
        (Sequence::TimePoint(points), Pending::Points(events)) => {
            if events.fits(&*points.0) {
                Ok(())
            } else {
                Err(RecordError::ValueTypeMismatch {
                    key: key.to_owned(),
                    expected: points.value_type_name(),
                    found: events.value_type_name(),
                })
            }
        }
        (Sequence::TimeInterval(_), Pending::Timeline(_)) => Ok(()),
        _ => Err(RecordError::ShapeMismatch {
            key: key.to_owned(),
        }),
    }
}

fn unknown(key: &str) -> RecordError {
    RecordError::Unknown {
        key: key.to_owned(),
    }
}
