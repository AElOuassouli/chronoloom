//! The streams of a system, a map from label to sequence: recording a batch
//! into them across streams, relabelling one, and cutting all of them to an
//! observation time or a window of time.

use std::collections::BTreeMap;
use std::ops::Bound;

use crate::primitives::{Event, Timestamp};
use crate::sequences::{ObservationTime, Sequence};
use crate::stream_system::RecordError;

/// The streams of a system, by label: each key equals its sequence's
/// [`label`](Sequence::label).
pub(crate) type Streams = BTreeMap<String, Sequence>;

/// Record `events` into `streams`, each list into the stream under its label,
/// all or nothing across streams.
///
/// Every label is looked up first, then every list is checked against its
/// sequence (as [`Sequence::record_batch`] checks it), and only then is every
/// list recorded, so a batch that fails leaves the streams as they were.
///
/// # Errors
///
/// [`RecordError::Unknown`] for the first label, in label order, the system
/// holds no stream under, then [`RecordError::Refused`] for the first stream,
/// in label order, that refuses its events.
pub(crate) fn record_batch(
    streams: &mut Streams,
    events: BTreeMap<String, Vec<Event>>,
) -> Result<(), RecordError> {
    if let Some(label) = events.keys().find(|label| !streams.contains_key(*label)) {
        return Err(RecordError::Unknown {
            stream: label.clone(),
        });
    }

    let mut prepared = Vec::with_capacity(events.len());
    for (label, list) in events {
        let sequence = streams
            .get(&label)
            .expect("every label was looked up above");
        match sequence.check_batch(list) {
            Ok(ready) => prepared.push((label, ready)),
            Err(error) => {
                return Err(RecordError::Refused {
                    stream: label,
                    error,
                })
            }
        }
    }

    for (label, ready) in prepared {
        streams
            .get_mut(&label)
            .expect("every label was looked up above")
            .apply(ready);
    }
    Ok(())
}

/// Give the stream under `old` the label `new`, re-keying it.
///
/// # Errors
///
/// [`RecordError::Unknown`] if no stream is under `old`, then
/// [`RecordError::Duplicate`] if another stream is under `new`; nothing
/// changes then. Relabelling a stream to its own label changes nothing.
pub(crate) fn relabel(streams: &mut Streams, old: &str, new: String) -> Result<(), RecordError> {
    if !streams.contains_key(old) {
        return Err(RecordError::Unknown {
            stream: old.to_owned(),
        });
    }
    if old == new {
        return Ok(());
    }
    if streams.contains_key(&new) {
        return Err(RecordError::Duplicate { stream: new });
    }
    let mut sequence = streams.remove(old).expect("the stream was looked up above");
    sequence.set_label(new.clone());
    streams.insert(new, sequence);
    Ok(())
}

/// Narrow the observation time of every stream to its overlap with
/// `observation_time`, cutting the data outside it.
pub(super) fn observe(streams: &mut Streams, observation_time: &ObservationTime) {
    for stream in streams.values_mut() {
        stream.observe(observation_time);
    }
}

/// Every stream cut to `bounds`, each keeping its label.
pub(super) fn slice(streams: &Streams, bounds: (Bound<Timestamp>, Bound<Timestamp>)) -> Streams {
    streams
        .iter()
        .map(|(label, stream)| (label.clone(), stream.slice(bounds)))
        .collect()
}
