//! A [`SystemDescription`] as a document: its mode, its observation time and
//! its streams, each a sequence description written without its observation
//! time (the system's).

use core::fmt;
use std::collections::BTreeSet;

use serde::de::{self, value, DeserializeSeed, IntoDeserializer, MapAccess};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::sequences::ObservationTime;
use crate::stream_system::{DatasetMode, SystemDescription};

use super::sequence_description::{Tagged, TaggedRef};
use super::type_tag::{Key, TextTagged};

/// A message for an error that names a stream of a system.
fn stream_error(label: impl fmt::Display, problem: impl fmt::Display) -> String {
    format!("stream `{label}`: {problem}")
}

#[derive(Serialize)]
struct SystemRef<'a> {
    mode: DatasetMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    observation_time: Option<ObservationTime>,
    streams: Vec<TaggedRef<'a>>,
}

impl Serialize for SystemDescription {
    /// Writes the mode, the observation time when there is one, and the
    /// streams in their order, each without its observation time.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SystemRef {
            mode: self.mode(),
            observation_time: self.observation_time(),
            streams: self
                .streams()
                .iter()
                .map(|stream| TaggedRef::new(stream, None))
                .collect(),
        }
        .serialize(serializer)
    }
}

/// A stream of a system document: its tagged description, and its label as
/// read, to name the stream in an error.
struct StreamBody {
    label: String,
    description: Tagged,
}

impl<'de> Deserialize<'de> for StreamBody {
    /// Reads the tagged description; a description that is refused is
    /// refused naming its label, wherever the label comes in the map.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(StreamVisitor)
    }
}

struct StreamVisitor;

impl<'de> de::Visitor<'de> for StreamVisitor {
    type Value = StreamBody;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a stream: a sequence description tagged by its `type`")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<StreamBody, A::Error> {
        let mut labelled = LabelledMap {
            map,
            label: None,
            label_next: false,
        };
        let read =
            TextTagged::<Tagged>::deserialize(value::MapAccessDeserializer::new(&mut labelled));
        if read.is_err() {
            labelled.find_label();
        }
        match (read, labelled.label) {
            (Ok(TextTagged(description)), Some(label)) => Ok(StreamBody { label, description }),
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

impl<'de> Deserialize<'de> for SystemDescription {
    /// Reads every stream with the system's observation time when it leaves
    /// its own out.
    ///
    /// # Errors
    ///
    /// Refuses an unknown mode, a label that appears twice, and a stream that
    /// is refused or observed otherwise than the system, naming its label.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let body = SystemBody::deserialize(deserializer)?;
        let mut seen = BTreeSet::new();
        let mut streams = Vec::with_capacity(body.streams.len());
        for StreamBody { label, description } in body.streams {
            if !seen.insert(label.clone()) {
                return Err(de::Error::custom(format_args!(
                    "the label `{label}` appears twice in the system"
                )));
            }
            let description = description.into_description(body.observation_time);
            if description.observation_time() != body.observation_time {
                return Err(de::Error::custom(stream_error(
                    &label,
                    format_args!(
                        "observed over {}, not over the system's observation time {}",
                        ObservationTime::describe(description.observation_time()),
                        ObservationTime::describe(body.observation_time),
                    ),
                )));
            }
            streams.push(description);
        }
        Ok(Self::new(body.mode, body.observation_time, streams))
    }
}
