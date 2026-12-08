//! The two shapes of sequence, as a document of their own and as the body of a
//! stream of a system.

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};

use crate::primitives::{TimeIntervalEvent, TimePointEvent, Timestamp};
use crate::sequences::interval::normalization::normalize;
use crate::sequences::{ObservationTime, TimeIntervalSequence, TimePointSequence, Unit};

use super::point_values::{
    DocumentForm, DocumentValue, DocumentValueRef, StandaloneValue, StandaloneValueRef,
};
use super::{Document, Format};

/// The body of a point sequence, with the document's own fields.
#[derive(Deserialize)]
pub(super) struct PointsBody<T> {
    label: String,
    /// Missing when the sequence has no unit.
    #[serde(default)]
    unit: Option<Unit>,
    /// Missing when the observation time grows from the data, as in code.
    #[serde(default)]
    observation_time: Option<ObservationTime>,
    events: Vec<TimePointEvent<T>>,
}

/// A point sequence borrowed for writing, its events written as `E` is.
#[derive(Serialize)]
pub(super) struct PointsBodyRef<'a, E> {
    label: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit: Option<Unit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    observation_time: Option<ObservationTime>,
    events: E,
}

impl<'a, T> PointsBodyRef<'a, StandaloneEvents<'a, T>> {
    /// The sequence as a document of its own, its values written as
    /// [`StandaloneValue`] writes them.
    pub(super) fn standalone(sequence: &'a TimePointSequence<T>) -> Self {
        Self {
            label: sequence.label(),
            unit: sequence.unit(),
            observation_time: sequence.observation_time(),
            events: StandaloneEvents(sequence.as_slice()),
        }
    }
}

impl<'a, T> PointsBodyRef<'a, DocumentEvents<'a, T>> {
    /// The sequence, its values written in their [`DocumentForm`].
    pub(super) fn in_document_form(sequence: &'a TimePointSequence<T>) -> Self {
        Self {
            label: sequence.label(),
            unit: sequence.unit(),
            observation_time: sequence.observation_time(),
            events: DocumentEvents(sequence.as_slice()),
        }
    }
}

/// Events borrowed for writing, their values in their [`DocumentForm`].
pub(super) struct DocumentEvents<'a, T>(&'a [TimePointEvent<T>]);

impl<T: DocumentForm> Serialize for DocumentEvents<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(
            self.0.iter().map(|event| {
                TimePointEvent::new(event.timestamp(), DocumentValueRef(event.value()))
            }),
        )
    }
}

/// Events of a sequence that is a document of its own, borrowed for writing,
/// their values as [`StandaloneValue`] writes them.
pub(super) struct StandaloneEvents<'a, T>(&'a [TimePointEvent<T>]);

impl<T: Serialize + 'static> Serialize for StandaloneEvents<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(
            self.0.iter().map(|event| {
                TimePointEvent::new(event.timestamp(), StandaloneValueRef(event.value()))
            }),
        )
    }
}

impl<T> PointsBody<StandaloneValue<T>> {
    /// The body with the values read as [`StandaloneValue`] unwrapped.
    fn into_standalone_values(self) -> PointsBody<T> {
        PointsBody {
            label: self.label,
            unit: self.unit,
            observation_time: self.observation_time,
            events: self
                .events
                .into_iter()
                .map(|event| event.map(|StandaloneValue(value)| value))
                .collect(),
        }
    }
}

impl<T> PointsBody<DocumentValue<T>> {
    /// The body with the values read in their [`DocumentForm`] unwrapped.
    pub(super) fn into_values(self) -> PointsBody<T> {
        PointsBody {
            label: self.label,
            unit: self.unit,
            observation_time: self.observation_time,
            events: self
                .events
                .into_iter()
                .map(|event| event.map(|DocumentValue(value)| value))
                .collect(),
        }
    }
}

impl<T> PointsBody<T> {
    /// The sequence, with its events sorted and checked against the
    /// observation time.
    pub(super) fn build(self) -> Result<TimePointSequence<T>, String> {
        let mut events = self.events;
        events.sort_by_key(TimePointEvent::timestamp);
        let observation_time = self.observation_time.or_else(|| {
            let instants: Vec<TimeIntervalEvent<()>> = events
                .iter()
                .map(TimePointEvent::timestamp)
                .filter(|&at| at != Timestamp::MAX)
                .map(|at| TimeIntervalEvent::raw(at, at + 1))
                .collect();
            ObservationTime::hull(None, &instants)
        });
        if let Some(event) = events.iter().find(|event| {
            let at = event.timestamp();
            at != Timestamp::MAX && !observation_time.is_some_and(|observed| observed.contains(at))
        }) {
            return Err(format!(
                "the event at {} lies outside the observation time of the sequence",
                event.timestamp()
            ));
        }

        let mut sequence = TimePointSequence::from_parts(self.label, events, observation_time);
        sequence.set_unit(self.unit);
        Ok(sequence)
    }
}

/// The body of a timeline, with the document's own fields.
#[derive(Deserialize)]
pub(super) struct IntervalsBody {
    label: String,
    /// Missing when the sequence has no unit.
    #[serde(default)]
    unit: Option<Unit>,
    /// Missing when the observation time grows from the data, as in code;
    /// `null` when the timeline was observed over no instant although it
    /// holds an open span.
    #[serde(default, deserialize_with = "present")]
    observation_time: Option<Option<ObservationTime>>,
    /// `[start, end]` pairs, the end `null` for the open span.
    spans: Vec<(Timestamp, Option<Timestamp>)>,
}

/// A timeline borrowed for writing.
#[derive(Serialize)]
pub(super) struct IntervalsBodyRef<'a> {
    label: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit: Option<Unit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    observation_time: Option<Option<ObservationTime>>,
    spans: Vec<(Timestamp, Option<Timestamp>)>,
}

impl<'a> IntervalsBodyRef<'a> {
    pub(super) fn new(timeline: &'a TimeIntervalSequence) -> Self {
        Self {
            label: timeline.label(),
            unit: timeline.unit(),
            observation_time: written_observation_time(timeline),
            spans: written_spans(timeline),
        }
    }
}

/// The observation time of `timeline` as it is written: left out when it
/// is `None` and the data grows none, and `null` when it is `None` and the
/// open span would grow one on loading.
fn written_observation_time(timeline: &TimeIntervalSequence) -> Option<Option<ObservationTime>> {
    match timeline.observation_time() {
        Some(observation_time) => Some(Some(observation_time)),
        None if timeline.is_open() => Some(None),
        None => None,
    }
}

/// A key that is present, `null` included, as `Some`, for
/// `#[serde(default, deserialize_with = ..)]`, which leaves a missing one
/// `None`.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

/// The spans of `timeline` as they are written: the closed ones with their
/// ends, then the open span, if any, from the instant it was (re-)opened with
/// the end `null` in place of its stored parts, which loading rebuilds from the
/// observation time.
///
/// The closed spans are cut at that instant, and what was recorded across it
/// is written as a closed span starting there, which loading reads back as
/// recorded.
fn written_spans(timeline: &TimeIntervalSequence) -> Vec<(Timestamp, Option<Timestamp>)> {
    let open = timeline.open_since();
    let mut spans: Vec<(Timestamp, Option<Timestamp>)> = timeline
        .iter()
        .take_while(|span| open.is_none_or(|(since, _)| span.start() < since))
        .map(|span| {
            let end = open.map_or(span.end(), |(since, _)| span.end().min(since));
            (span.start(), Some(end))
        })
        .collect();
    if let Some((since, recorded_until)) = open {
        if recorded_until > since {
            spans.push((since, Some(recorded_until)));
        }
        spans.push((since, None));
    }
    spans
}

impl IntervalsBody {
    /// The timeline, with its spans normalized and checked against the
    /// observation time.
    ///
    /// A span with the end `null` is the open span, opened at its start; with
    /// several, the earliest is. A closed span holding that start is recorded
    /// across it; the other spans after it are absorbed into the open span.
    pub(super) fn build(self) -> Result<TimeIntervalSequence, String> {
        let mut open_start: Option<Timestamp> = None;
        let mut closed = Vec::with_capacity(self.spans.len());
        for (start, end) in self.spans {
            match end {
                Some(end) => closed
                    .push(TimeIntervalEvent::span(start, end).map_err(|error| error.to_string())?),
                None if start == Timestamp::MAX => {
                    return Err(format!(
                        "the open span cannot start at ({start}), the end of time"
                    ));
                }
                None => open_start = Some(open_start.map_or(start, |open| open.min(start))),
            }
        }

        let spans = normalize(closed);
        let observation_time = self.observation_time.unwrap_or_else(|| {
            let grown = ObservationTime::hull(None, &spans);
            match open_start {
                Some(start) => {
                    ObservationTime::hull(grown, &[TimeIntervalEvent::raw(start, start + 1)])
                }
                None => grown,
            }
        });
        if let Some(span) = spans.iter().find(|span| {
            !observation_time.is_some_and(|observed| observed.covers(span.start(), span.end()))
        }) {
            return Err(format!(
                "the span [{}, {}) lies outside the observation time of the sequence",
                span.start(),
                span.end()
            ));
        }

        let mut timeline = TimeIntervalSequence::from_parts(self.label, spans, observation_time);
        timeline.set_unit(self.unit);
        if let Some(start) = open_start {
            timeline.reopen(start);
        }
        Ok(timeline)
    }
}

impl<T: Serialize + 'static> Serialize for TimePointSequence<T> {
    /// Writes an `f64` value as a system writes one: a NaN or an infinity as
    /// the text `"NaN"`, `"Infinity"` or `"-Infinity"`.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Document {
            format: Format,
            body: PointsBodyRef::standalone(self),
        }
        .serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de> + 'static> Deserialize<'de> for TimePointSequence<T> {
    /// Sorts the events, keeping the order of those at one instant, and refuses
    /// one outside the observation time. An `f64` value is read as a system reads one.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Document {
            format: Format,
            body,
        } = Document::<PointsBody<StandaloneValue<T>>>::deserialize(deserializer)?;

        body.into_standalone_values()
            .build()
            .map_err(de::Error::custom)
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
    /// Normalizes the spans, and refuses one outside the observation time.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Document {
            format: Format,
            body,
        } = Document::<IntervalsBody>::deserialize(deserializer)?;

        body.build().map_err(de::Error::custom)
    }
}
