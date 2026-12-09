//! A [`StreamSystem`] as a document: its mode, its observation time and its
//! streams in label order, each a sequence document whose `label` is its key
//! in the system and whose observation time is the system's, left out of the
//! stream when saved.

use core::fmt;
use std::collections::BTreeSet;

use serde::de::{self, value, DeserializeSeed, IntoDeserializer, MapAccess};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::sequences::{ObservationTime, Sequence};
use crate::stream_system::{DatasetMode, StreamSystem};

use super::point_values::DocumentValue;
use super::sequences::{
    DocumentEvents, IntervalsBody, IntervalsBodyRef, PointsBody, PointsBodyRef,
};
use super::type_tag::Key;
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
            /// The sequence as a stream of a system, tagged with the dtype of
            /// its points or as a timeline, its observation time left out.
            pub(super) fn of(sequence: &'a Sequence) -> Self {
                match sequence {
                    $(Sequence::$variant(points) => {
                        Self::$variant(PointsBodyRef::in_system(points))
                    })*
                    Sequence::Interval(timeline) => {
                        Self::Intervals(IntervalsBodyRef::in_system(timeline))
                    }
                }
            }
        }
    };
}

crate::sequences::dtypes!(sequence_ref_with,);

#[derive(Serialize)]
struct SystemBodyRef<'a> {
    mode: DatasetMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    observation_time: Option<ObservationTime>,
    streams: Vec<SequenceRef<'a>>,
}

impl Serialize for StreamSystem {
    /// Saves the mode, the observation time when there is one, and the
    /// streams in label order, without their observation time (the
    /// system's), each point stream
    /// tagged with its [`DType`](crate::primitives::DType) (`bool`, `integer`, `float` or `text`).
    ///
    /// # Errors
    ///
    /// Only the errors of the serializer: every stream a system holds can be
    /// saved.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let streams = self
            .labels()
            .map(|label| SequenceRef::of(self.get(label).expect("every label is held")))
            .collect();

        Document {
            format: Format,
            body: SystemBodyRef {
                mode: self.mode(),
                observation_time: self.observation_time(),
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
            /// The sequence, through the checks of its shape, observed over
            /// `observation_time` when it left its own out.
            pub(super) fn build(
                self,
                observation_time: Option<ObservationTime>,
            ) -> Result<Sequence, String> {
                Ok(match self {
                    $(Self::$variant(body) => body
                        .into_values()
                        .observed_by_default(observation_time)
                        .build()?
                        .into(),)*
                    Self::Intervals(body) => body
                        .observed_by_default(observation_time)
                        .build()?
                        .into(),
                })
            }
        }
    };
}

crate::sequences::dtypes!(sequence_body_with,);

/// A stream of a system document: its tagged sequence, and its label as
/// read, to name the stream in an error.
struct StreamBody {
    label: String,
    sequence: SequenceBody,
}

impl<'de> Deserialize<'de> for StreamBody {
    /// Reads the tagged sequence; a sequence that is refused is refused naming
    /// its label, wherever the label comes in the map.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(StreamVisitor)
    }
}

struct StreamVisitor;

impl<'de> de::Visitor<'de> for StreamVisitor {
    type Value = StreamBody;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a stream: a sequence tagged by its `type`, with its `label`")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<StreamBody, A::Error> {
        let mut labelled = LabelledMap {
            map,
            label: None,
            label_next: false,
        };
        let read = TextTagged::<SequenceBody>::deserialize(value::MapAccessDeserializer::new(
            &mut labelled,
        ));
        if read.is_err() {
            labelled.find_label();
        }
        match (read, labelled.label) {
            (Ok(TextTagged(sequence)), Some(label)) => Ok(StreamBody { label, sequence }),
            (Ok(_), None) => Err(de::Error::missing_field("label")),
            (Err(error), Some(label)) => Err(de::Error::custom(stream_error(label, error))),
            (Err(error), None) => Err(error),
        }
    }
}

/// The entries of a stream's map, passed on as they are, the value of its
/// `label` field kept as it goes by. When reading the map fails before the
/// label went by, the rest of it is read for the label, so that the error can
/// name the stream wherever its label comes.
struct LabelledMap<A> {
    map: A,
    label: Option<String>,
    /// Whether the key just read is `label`.
    label_next: bool,
}

impl<'de, A: MapAccess<'de>> MapAccess<'de> for LabelledMap<A> {
    type Error = A::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, A::Error> {
        let Some(key) = self.map.next_key::<Key>()? else {
            return Ok(None);
        };
        match key {
            Key::Text(key) => {
                self.label_next = key == "label";
                seed.deserialize(IntoDeserializer::<A::Error>::into_deserializer(key))
            }
            Key::Bytes(key) => {
                self.label_next = false;
                seed.deserialize(value::BytesDeserializer::<A::Error>::new(&key))
            }
        }
        .map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, A::Error> {
        if !core::mem::take(&mut self.label_next) {
            return self.map.next_value_seed(seed);
        }
        let label: String = self.map.next_value()?;
        self.label = Some(label.clone());
        seed.deserialize(IntoDeserializer::<A::Error>::into_deserializer(label))
    }

    fn size_hint(&self) -> Option<usize> {
        self.map.size_hint()
    }
}

impl<'de, A: MapAccess<'de>> LabelledMap<A> {
    /// Read the rest of the map for the label, if it has not gone by yet,
    /// stopping at anything that cannot be read.
    fn find_label(&mut self) {
        while self.label.is_none() {
            match self.map.next_key::<Key>() {
                Ok(Some(Key::Text(key))) if key == "label" => {
                    self.label = self.map.next_value().ok();
                    return;
                }
                Ok(Some(_)) => {
                    if self.map.next_value::<de::IgnoredAny>().is_err() {
                        return;
                    }
                }
                Ok(None) | Err(_) => return,
            }
        }
    }
}

#[derive(Deserialize)]
struct SystemBody {
    mode: DatasetMode,
    #[serde(default)]
    observation_time: Option<ObservationTime>,
    streams: Vec<StreamBody>,
}

/// Build every stream of a document through the checks of its own, a stream
/// that leaves its observation time out taking the system's, refusing a label
/// that appears twice and a stream whose observation time is not the
/// system's.
fn build_streams<E: de::Error>(
    streams: Vec<StreamBody>,
    observation_time: Option<ObservationTime>,
) -> Result<Vec<Sequence>, E> {
    let mut seen = BTreeSet::new();
    let mut loaded = Vec::new();
    for StreamBody { label, sequence } in streams {
        if !seen.insert(label.clone()) {
            return Err(E::custom(format_args!(
                "the label `{label}` appears twice in the system"
            )));
        }

        let sequence = sequence
            .build(observation_time)
            .map_err(|problem| E::custom(stream_error(&label, problem)))?;
        if sequence.observation_time() != observation_time {
            return Err(E::custom(stream_error(
                &label,
                format_args!(
                    "observed over {}, not over the system's observation time {}",
                    ObservationTime::describe(sequence.observation_time()),
                    ObservationTime::describe(observation_time),
                ),
            )));
        }
        loaded.push(sequence);
    }
    Ok(loaded)
}

impl<'de> Deserialize<'de> for StreamSystem {
    /// Builds every stream through the checks of its own and inserts it; a
    /// stream that leaves its `observation_time` out takes the system's.
    ///
    /// # Errors
    ///
    /// Refuses a document of an unknown mode, a stream that breaks an invariant
    /// or whose observation time differs from the system's, naming its label,
    /// and a label that appears twice.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Document {
            format: Format,
            body,
        } = Document::<SystemBody>::deserialize(deserializer)?;
        let mut system = Self::batch();

        for sequence in build_streams(body.streams, body.observation_time)? {
            let label = sequence.label().to_owned();
            system
                .insert_stream(sequence)
                .map_err(|error| de::Error::custom(stream_error(&label, error)))?;
        }

        if let Some(observation_time) = body.observation_time {
            system
                .set_observation_time(observation_time)
                .map_err(de::Error::custom)?;
        }
        system.set_mode(body.mode);
        Ok(system)
    }
}
