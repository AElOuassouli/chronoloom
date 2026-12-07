//! The `"type"` tag of a stream or a pattern, the name of a [`DType`]: read as
//! text only (UTF-8 bytes included), and read for the error that names it.

use core::fmt;
use core::marker::PhantomData;

use serde::de::{self, value, DeserializeSeed, IntoDeserializer, MapAccess};
use serde::{Deserialize, Deserializer};

use crate::primitives::DType;

/// The name of the field that tags a stream's sequence or a pattern.
const TAG: &str = "type";

/// A body tagged by its `"type"` field, read by `T`'s own tagged reading,
/// with the tag accepted as text only.
///
/// Text includes bytes that are valid UTF-8, as `serde`'s derived reading
/// accepts them, for formats that write strings as bytes: a key or a tag given
/// so reads as the same text.
///
/// `serde`'s derived reading of a tag also accepts the index of a variant, so
/// a `"type"` of `0` would read as the first dtype. Here each entry goes to `T`
/// as `T` reads it, with the value of the `type` field checked to be text,
/// refused naming the field otherwise, and passed on as text: the names `T`
/// reads stay the only names, and an unknown name keeps `T`'s error, which
/// names it. Nothing is read ahead or buffered beyond what `T` buffers.
pub(crate) struct TextTagged<T>(pub(crate) T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for TextTagged<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(TextTaggedVisitor(PhantomData))
    }
}

struct TextTaggedVisitor<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> de::Visitor<'de> for TextTaggedVisitor<T> {
    type Value = TextTagged<T>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a map tagged by its `type` field")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        T::deserialize(de::value::MapAccessDeserializer::new(TextTagMap {
            map,
            tag_next: false,
        }))
        .map(TextTagged)
    }
}

/// The entries of a map, its `"type"` value checked to be text.
struct TextTagMap<A> {
    map: A,
    /// Whether the key just read is the tag.
    tag_next: bool,
}

impl<'de, A: MapAccess<'de>> MapAccess<'de> for TextTagMap<A> {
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
                self.tag_next = key == TAG;
                seed.deserialize(IntoDeserializer::<A::Error>::into_deserializer(key))
            }
            // Bytes that are not UTF-8 are not the tag: `T` reads them as it
            // would.
            Key::Bytes(key) => {
                self.tag_next = false;
                seed.deserialize(value::BytesDeserializer::<A::Error>::new(&key))
            }
        }
        .map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, A::Error> {
        if !core::mem::take(&mut self.tag_next) {
            return self.map.next_value_seed(seed);
        }
        let TextTag(name) = self.map.next_value()?;
        seed.deserialize(IntoDeserializer::<A::Error>::into_deserializer(name))
    }

    fn size_hint(&self) -> Option<usize> {
        self.map.size_hint()
    }
}

/// A key of a tagged body: text, or bytes that are not UTF-8.
pub(super) enum Key {
    Text(String),
    Bytes(Vec<u8>),
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_identifier(KeyVisitor)
    }
}

struct KeyVisitor;

impl de::Visitor<'_> for KeyVisitor {
    type Value = Key;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a field name")
    }

    fn visit_str<E: de::Error>(self, key: &str) -> Result<Key, E> {
        Ok(Key::Text(key.to_owned()))
    }

    fn visit_string<E: de::Error>(self, key: String) -> Result<Key, E> {
        Ok(Key::Text(key))
    }

    fn visit_bytes<E: de::Error>(self, key: &[u8]) -> Result<Key, E> {
        self.visit_byte_buf(key.to_owned())
    }

    fn visit_byte_buf<E: de::Error>(self, key: Vec<u8>) -> Result<Key, E> {
        Ok(match String::from_utf8(key) {
            Ok(key) => Key::Text(key),
            Err(error) => Key::Bytes(error.into_bytes()),
        })
    }
}

/// The value of a `"type"` field, refused unless it is text: a string, or
/// bytes that are valid UTF-8.
struct TextTag(String);

impl<'de> Deserialize<'de> for TextTag {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(TextTagVisitor)
    }
}

struct TextTagVisitor;

impl de::Visitor<'_> for TextTagVisitor {
    type Value = TextTag;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "the field `{TAG}` to be text")
    }

    fn visit_str<E: de::Error>(self, name: &str) -> Result<TextTag, E> {
        Ok(TextTag(name.to_owned()))
    }

    fn visit_string<E: de::Error>(self, name: String) -> Result<TextTag, E> {
        Ok(TextTag(name))
    }

    fn visit_bytes<E: de::Error>(self, name: &[u8]) -> Result<TextTag, E> {
        match core::str::from_utf8(name) {
            Ok(name) => self.visit_str(name),
            Err(_) => Err(de::Error::invalid_type(de::Unexpected::Bytes(name), &self)),
        }
    }

    fn visit_byte_buf<E: de::Error>(self, name: Vec<u8>) -> Result<TextTag, E> {
        match String::from_utf8(name) {
            Ok(name) => self.visit_string(name),
            Err(error) => self.visit_bytes(error.as_bytes()),
        }
    }
}

/// The `"type"` field of a body, read as text next to the tagged body it also
/// selects, so a body whose tag names no reader is refused naming the tag.
///
/// It is read with `#[serde(flatten)]` after the tagged body: the body reads
/// the field without taking it, and this takes it. A pattern is small, so
/// reading it twice costs little; a point stream is not read this way.
#[derive(Deserialize)]
pub(crate) struct TypeTag {
    #[serde(rename = "type")]
    name: String,
}

impl TypeTag {
    /// Why the tag names no dtype: the error of the deserialisation of [`DType`],
    /// which names the tag and the dtypes it expects.
    pub(crate) fn unknown_dtype(&self) -> String {
        let read: Result<DType, value::Error> =
            DType::deserialize(self.name.as_str().into_deserializer());
        match read {
            Err(error) => error.to_string(),
            Ok(dtype) => format!("the dtype `{dtype}` has no reader"),
        }
    }
}

/// The value types of the listed dtypes, by their Rust names.
macro_rules! value_types_with {
    ([] $($variant:ident($type:ty),)*) => {
        &[$(stringify!($type),)*]
    };
}

/// The value types of the dtypes, `bool, i64, f64 and String`, for a message.
pub(crate) fn supported_value_types() -> String {
    let types: &[&str] = crate::sequences::dtypes!(value_types_with,);
    match types.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}
