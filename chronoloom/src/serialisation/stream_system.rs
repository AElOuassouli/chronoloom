//! A [`StreamSystem`] as a document: its mode and its streams in id order.

use std::collections::BTreeSet;

use serde::{de, ser, Deserialize, Deserializer, Serialize, Serializer};

use crate::sequences::Sequence;
use crate::stream_system::StreamId;
use crate::stream_system::{DatasetMode, StreamSystem};

use super::sequences::{IntervalsBody, IntervalsBodyRef, PointsBody, PointsBodyRef};
use super::{stream_error, Document, Format};

pub(super) const SUPPORTED: &str = "f64, i64, bool and String";

/// A sequence tagged with its value type, or `intervals` for a timeline.
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case", rename = "Sequence")]
pub(super) enum SequenceRef<'a> {
    F64(PointsBodyRef<'a, f64>),
    I64(PointsBodyRef<'a, i64>),
    Bool(PointsBodyRef<'a, bool>),
    Text(PointsBodyRef<'a, String>),
    Intervals(IntervalsBodyRef<'a>),
}

impl<'a> SequenceRef<'a> {
    pub(super) fn of(id: &StreamId, sequence: &'a Sequence) -> Result<Self, String> {
        let Sequence::TimePoint(points) = sequence else {
            return sequence
                .as_time_interval()
                .map(|timeline| Self::Intervals(IntervalsBodyRef::new(timeline)))
                .ok_or_else(|| stream_error(id, "holds neither shape of sequence"));
        };

        sequence
            .as_time_point::<f64>()
            .map(|typed| Self::F64(PointsBodyRef::new(typed)))
            .or_else(|| {
                sequence
                    .as_time_point::<i64>()
                    .map(|typed| Self::I64(PointsBodyRef::new(typed)))
            })
            .or_else(|| {
                sequence
                    .as_time_point::<bool>()
                    .map(|typed| Self::Bool(PointsBodyRef::new(typed)))
            })
            .or_else(|| {
                sequence
                    .as_time_point::<String>()
                    .map(|typed| Self::Text(PointsBodyRef::new(typed)))
            })
            .ok_or_else(|| {
                stream_error(
                    id,
                    format_args!(
                        "holds `{}` values, which the format does not support: it supports \
                         {SUPPORTED}",
                        points.value_type_name()
                    ),
                )
            })
    }
}

#[derive(Serialize)]
#[serde(rename = "Stream")]
struct StreamRef<'a> {
    stream: &'a StreamId,
    sequence: SequenceRef<'a>,
}

#[derive(Serialize)]
struct SystemBodyRef<'a> {
    mode: DatasetMode,
    streams: Vec<StreamRef<'a>>,
}

impl Serialize for StreamSystem {
    /// Saves the mode and the streams.
    ///
    /// # Errors
    ///
    /// Refuses a point stream whose value type is outside the closed set, and
    /// names its id.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let streams = self
            .streams()
            .map(|id| {
                let recorded = self.get(id.as_str()).expect("every stream is held");
                Ok(StreamRef {
                    stream: id,
                    sequence: SequenceRef::of(id, recorded).map_err(ser::Error::custom)?,
                })
            })
            .collect::<Result<_, S::Error>>()?;

        Document {
            format: Format,
            body: SystemBodyRef {
                mode: self.mode(),
                streams,
            },
        }
        .serialize(serializer)
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum SequenceBody {
    F64(PointsBody<f64>),
    I64(PointsBody<i64>),
    Bool(PointsBody<bool>),
    Text(PointsBody<String>),
    Intervals(IntervalsBody),
    #[serde(other)]
    Unsupported,
}

impl SequenceBody {
    /// The sequence, or `None` for a value type the format does not know.
    pub(super) fn build(self) -> Result<Option<Sequence>, String> {
        Ok(Some(match self {
            Self::F64(body) => body.build()?.into(),
            Self::I64(body) => body.build()?.into(),
            Self::Bool(body) => body.build()?.into(),
            Self::Text(body) => body.build()?.into(),
            Self::Intervals(body) => body.build()?.into(),
            Self::Unsupported => return Ok(None),
        }))
    }
}

#[derive(Deserialize)]
struct StreamBody {
    stream: StreamId,
    sequence: SequenceBody,
}

#[derive(Deserialize)]
struct SystemBody {
    mode: DatasetMode,
    streams: Vec<StreamBody>,
}

/// A stream of a document, built.
struct Loaded {
    id: StreamId,
    sequence: Sequence,
}

/// Build every stream of a document through the checks of its own.
fn build_streams<E: de::Error>(streams: Vec<StreamBody>) -> Result<Vec<Loaded>, E> {
    let mut seen = BTreeSet::new();
    let mut loaded = Vec::new();
    for stream in streams {
        let StreamBody {
            stream: id,
            sequence,
        } = stream;
        if !seen.insert(id.clone()) {
            return Err(E::custom(format_args!(
                "the stream `{id}` appears twice in the system"
            )));
        }

        let sequence = sequence
            .build()
            .map_err(|problem| E::custom(stream_error(&id, problem)))?
            .ok_or_else(|| {
                E::custom(stream_error(
                    &id,
                    format_args!(
                        "holds values of a type the format does not support: it supports \
                         {SUPPORTED}"
                    ),
                ))
            })?;
        loaded.push(Loaded { id, sequence });
    }
    Ok(loaded)
}

impl<'de> Deserialize<'de> for StreamSystem {
    /// Builds every stream through the checks of its own and inserts it.
    ///
    /// # Errors
    ///
    /// Refuses a document of an unknown mode, a stream that breaks an invariant,
    /// naming its id, and a stream that appears twice.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Document {
            format: Format,
            body,
        } = Document::<SystemBody>::deserialize(deserializer)?;
        let mut system = Self::batch();

        for stream in build_streams(body.streams)? {
            let Loaded { id, sequence } = stream;
            system
                .insert_stream(id.clone(), sequence)
                .map_err(|error| de::Error::custom(stream_error(&id, error)))?;
        }

        system.set_mode(body.mode);
        Ok(system)
    }
}
