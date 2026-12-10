//! The `"type"` tag of a stream, the name of a [`DType`](crate::DType): read
//! as text only (UTF-8 bytes included).

use core::fmt;
use core::marker::PhantomData;

use serde::de::{self, value, DeserializeSeed, IntoDeserializer, MapAccess};
use serde::{Deserialize, Deserializer};

/// The name of the field that tags a stream's sequence.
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
    /// Asks for any value, not text, so that a list or a map given as the tag
    /// is read to its end before it is refused (see [`TextTagVisitor`]).
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(TextTagVisitor)
    }
}

struct TextTagVisitor;

impl<'de> de::Visitor<'de> for TextTagVisitor {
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

    /// Reads the list to its end before refusing it, so that a document read
    /// as it goes can still be read past it, for the label of the stream.
    fn visit_seq<A: de::SeqAccess<'de>>(self, mut items: A) -> Result<TextTag, A::Error> {
        while items.next_element::<de::IgnoredAny>()?.is_some() {}
        Err(de::Error::invalid_type(de::Unexpected::Seq, &self))
    }

    /// Reads the map to its end before refusing it, as a list.
    fn visit_map<A: de::MapAccess<'de>>(self, mut entries: A) -> Result<TextTag, A::Error> {
        while entries
            .next_entry::<de::IgnoredAny, de::IgnoredAny>()?
            .is_some()
        {}
        Err(de::Error::invalid_type(de::Unexpected::Map, &self))
    }
}
