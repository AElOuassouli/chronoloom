//! A [`StreamSystem`] as a document: its mode and its streams in id order.

use core::fmt;
use std::collections::BTreeSet;

use serde::{de, ser, Deserialize, Deserializer, Serialize, Serializer};

use crate::sequences::{AnyPointSequence, DType, PointValue, Sequence};
use crate::stream_system::StreamId;
use crate::stream_system::{DatasetMode, StreamSystem};

use super::point_values::DocumentValue;
use super::sequences::{
    DocumentEvents, IntervalsBody, IntervalsBodyRef, PointsBody, PointsBodyRef,
};
use super::{stream_error, Document, Format, TextTagged};

/// Declare `SequenceRef`, a sequence tagged with the dtype of its points, one
/// variant per listed dtype, or `intervals` for a timeline.
macro_rules! sequence_ref_with {
    ([] $($variant:ident($type:ty),)*) => {
        /// A sequence tagged with the dtype of its points, its variants named
        /// as the [`DType`] variants and renamed as `DType` is, or `intervals`
        /// for a timeline.
        #[derive(Serialize)]
        #[serde(tag = "type", rename_all = "snake_case", rename = "Sequence")]
        pub(super) enum SequenceRef<'a> {
            $($variant(PointsBodyRef<'a, DocumentEvents<'a, $type>>),)*
            Intervals(IntervalsBodyRef<'a>),
        }

        impl<'a> SequenceRef<'a> {
            /// The points, tagged with their dtype.
            fn points(points: &'a AnyPointSequence) -> Self {
                match points.dtype() {
                    $(DType::$variant => Self::$variant(typed_body(points)),)*
                }
            }
        }
    };
}

crate::sequences::dtypes!(sequence_ref_with,);

impl<'a> SequenceRef<'a> {
    pub(super) fn of(id: &StreamId, sequence: &'a Sequence) -> Result<Self, String> {
        let Sequence::TimePoint(points) = sequence else {
            return sequence
                .as_time_interval()
                .map(|timeline| Self::Intervals(IntervalsBodyRef::new(timeline)))
                .ok_or_else(|| stream_error(id, "holds neither shape of sequence"));
        };

        Ok(Self::points(points))
    }
}

/// The body of `points`, whose dtype is the dtype of `T`.
fn typed_body<T: PointValue>(
    points: &AnyPointSequence,
) -> PointsBodyRef<'_, DocumentEvents<'_, T>> {
    PointsBodyRef::in_document_form(
        points
            .downcast_ref()
            .expect("the dtype of the points names their value type"),
    )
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
    /// Saves the mode and the streams, each point stream tagged with its
    /// [`DType`] (`bool`, `integer`, `float` or `text`).
    ///
    /// # Errors
    ///
    /// Only the errors of the serializer: every stream a system holds can be
    /// saved.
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

/// Declare `SequenceBody`, a sequence read by its tag, one variant per listed
/// dtype and `intervals` for a timeline.
macro_rules! sequence_body_with {
    ([] $($variant:ident($type:ty),)*) => {
        /// A sequence read by its tag, its variants named as the [`DType`]
        /// variants and renamed as `DType` is, so the tags read are the tags
        /// [`SequenceRef`] writes. It is read through [`TextTagged`], so a tag
        /// that is not text is refused naming the field; any other text is
        /// refused by `serde`, naming the tag and the tags it reads.
        #[derive(Deserialize)]
        #[serde(tag = "type", rename_all = "snake_case")]
        pub(super) enum SequenceBody {
            $($variant(PointsBody<DocumentValue<$type>>),)*
            Intervals(IntervalsBody),
        }

        impl SequenceBody {
            /// The sequence, through the checks of its shape.
            pub(super) fn build(self) -> Result<Sequence, String> {
                Ok(match self {
                    $(Self::$variant(body) => body.into_values().build()?.into(),)*
                    Self::Intervals(body) => body.build()?.into(),
                })
            }
        }
    };
}

crate::sequences::dtypes!(sequence_body_with,);

/// A stream of a system document: its id and its sequence.
struct StreamBody {
    stream: StreamId,
    sequence: SequenceBody,
}

/// The fields of a [`StreamBody`]; any other field is ignored.
#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "snake_case")]
enum StreamField {
    Stream,
    Sequence,
    #[serde(other)]
    Other,
}

impl<'de> Deserialize<'de> for StreamBody {
    /// Reads the id and the sequence, a sequence that is refused naming the
    /// id wherever the id comes in the map.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_struct("Stream", &["stream", "sequence"], StreamVisitor)
    }
}

struct StreamVisitor;

impl<'de> de::Visitor<'de> for StreamVisitor {
    type Value = StreamBody;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a stream: its id, `stream`, and its `sequence`")
    }

    fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<StreamBody, A::Error> {
        let mut stream: Option<StreamId> = None;
        let mut sequence: Option<Result<SequenceBody, A::Error>> = None;
        // A sequence that is refused is reported once the id is read, wherever
        // it comes in the map; an error after it reports the sequence's.
        let read = (|| {
            while let Some(field) = map.next_key()? {
                match field {
                    StreamField::Stream if stream.is_some() => {
                        return Err(de::Error::duplicate_field("stream"));
                    }
                    StreamField::Stream => stream = Some(map.next_value()?),
                    StreamField::Sequence if sequence.is_some() => {
                        return Err(de::Error::duplicate_field("sequence"));
                    }
                    StreamField::Sequence => {
                        let read = map.next_value::<TextTagged<SequenceBody>>();
                        sequence = Some(read.map(|TextTagged(body)| body));
                    }
                    StreamField::Other => {
                        map.next_value::<de::IgnoredAny>()?;
                    }
                }
            }
            Ok(())
        })();

        let named = |error: A::Error| match &stream {
            Some(id) => de::Error::custom(stream_error(id, error)),
            None => error,
        };
        match (read, sequence) {
            (_, Some(Err(error))) => Err(named(error)),
            (Err(error), _) => Err(error),
            (Ok(()), None) => Err(match &stream {
                Some(id) => de::Error::custom(stream_error(id, "missing field `sequence`")),
                None => de::Error::missing_field("stream"),
            }),
            (Ok(()), Some(Ok(sequence))) => Ok(StreamBody {
                stream: stream.ok_or_else(|| de::Error::missing_field("stream"))?,
                sequence,
            }),
        }
    }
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
            .map_err(|problem| E::custom(stream_error(&id, problem)))?;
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
