//! The two shapes of sequence, as a document of their own and as the body of a
//! stream of a system.

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};

use crate::primitives::{TimeIntervalEvent, TimePointEvent, Timestamp};
use crate::sequences::attribute::Attribute;
use crate::sequences::interval::normalization::normalize;
use crate::sequences::{Extent, TimeIntervalSequence, TimePointSequence};

use super::{timeline_spans, Document, Format};

/// The body of a point sequence, with the document's own fields.
#[derive(Deserialize)]
pub(super) struct PointsBody<T> {
    attribute: Attribute,
    #[serde(default)]
    observed: Extent,
    events: Vec<TimePointEvent<T>>,
}

/// A point sequence borrowed for writing.
#[derive(Serialize)]
pub(super) struct PointsBodyRef<'a, T> {
    attribute: &'a Attribute,
    observed: &'a Extent,
    events: &'a [TimePointEvent<T>],
}

impl<'a, T> PointsBodyRef<'a, T> {
    pub(super) fn new(sequence: &'a TimePointSequence<T>) -> Self {
        Self {
            attribute: sequence.attribute(),
            observed: sequence.observed(),
            events: sequence.as_slice(),
        }
    }
}

impl<T> PointsBody<T> {
    /// The sequence, with its events sorted and checked against the extent.
    pub(super) fn build(self) -> Result<TimePointSequence<T>, String> {
        let mut events = self.events;
        events.sort_by_key(TimePointEvent::timestamp);
        if let Some(event) = events.iter().find(|event| {
            let at = event.timestamp();
            at != Timestamp::MAX && !self.observed.contains(at)
        }) {
            return Err(format!(
                "the event at {} lies outside the extent the sequence was observed over",
                event.timestamp()
            ));
        }

        Ok(TimePointSequence::from_parts(
            self.attribute,
            events,
            self.observed,
        ))
    }
}

/// The body of a timeline, with the document's own fields.
#[derive(Deserialize)]
pub(super) struct IntervalsBody {
    attribute: Attribute,
    #[serde(default)]
    transformation: (Timestamp, Timestamp),
    #[serde(default)]
    observed: Extent,
    #[serde(with = "timeline_spans")]
    spans: Vec<TimeIntervalEvent<()>>,
}

/// A timeline borrowed for writing.
#[derive(Serialize)]
pub(super) struct IntervalsBodyRef<'a> {
    attribute: &'a Attribute,
    transformation: (Timestamp, Timestamp),
    observed: &'a Extent,
    #[serde(with = "timeline_spans")]
    spans: &'a [TimeIntervalEvent<()>],
}

impl<'a> IntervalsBodyRef<'a> {
    pub(super) fn new(timeline: &'a TimeIntervalSequence) -> Self {
        Self {
            attribute: timeline.attribute(),
            transformation: timeline.transformation(),
            observed: timeline.observed(),
            spans: timeline.as_slice(),
        }
    }
}

impl IntervalsBody {
    /// The timeline, with its spans normalized and checked against the extent.
    pub(super) fn build(self) -> Result<TimeIntervalSequence, String> {
        let spans = normalize(self.spans);
        if let Some(span) = spans
            .iter()
            .find(|span| !self.observed.covers(span.start(), span.end_or_max()))
        {
            return Err(format!(
                "the span [{}, {}) lies outside the extent the sequence was observed over",
                span.start(),
                span.end_or_max()
            ));
        }

        Ok(TimeIntervalSequence::from_parts(
            self.attribute,
            self.transformation,
            spans,
            self.observed,
        ))
    }
}

impl<T: Serialize> Serialize for TimePointSequence<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Document {
            format: Format,
            body: PointsBodyRef::new(self),
        }
        .serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for TimePointSequence<T> {
    /// Sorts the events, keeping the order of those at one instant, and refuses
    /// one outside the extent.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Document {
            format: Format,
            body,
        } = Document::<PointsBody<T>>::deserialize(deserializer)?;

        body.build().map_err(de::Error::custom)
    }
}

impl Serialize for TimeIntervalSequence {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Document {
            format: Format,
            body: IntervalsBodyRef::new(self),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for TimeIntervalSequence {
    /// Normalizes the spans, and refuses one outside the extent.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Document {
            format: Format,
            body,
        } = Document::<IntervalsBody>::deserialize(deserializer)?;

        body.build().map_err(de::Error::custom)
    }
}
