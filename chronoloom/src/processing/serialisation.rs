//! A [`Pattern`] as data: its stream, the [`Kind`] of the values it reads, and
//! its condition. The kinds are the closed set of the
//! [`serialisation`](crate::serialisation) module.
//!
//! [`Kind`]: crate::Kind

use core::any::Any;

use serde::{de, ser, Deserialize, Deserializer, Serialize, Serializer};

use crate::serialisation::{
    supported_value_types, DocumentValue, DocumentValueRef, TextTagged, TypeTag,
};
use crate::stream_system::StreamId;

use super::condition::{Condition, Pattern};

/// Declare `ConditionRef` and `ConditionBody`, a condition tagged with the kind
/// of the values it reads, one variant per listed kind, named as the
/// [`Kind`](crate::Kind) variants and renamed as `Kind` is.
macro_rules! tagged_condition_with {
    ([] $($variant:ident($type:ty),)*) => {
        /// The condition of a pattern, tagged with the kind of the values it
        /// reads, its constants written as the values of points are.
        #[derive(Serialize)]
        #[serde(tag = "type", rename_all = "snake_case", rename = "Condition")]
        enum ConditionRef<'a> {
            $($variant { condition: Condition<DocumentValueRef<'a, $type>> },)*
        }

        impl<'a> ConditionRef<'a> {
            /// The condition, or `None` when it reads values of no kind.
            fn of(any: &'a dyn Any) -> Option<Self> {
                $(
                    if let Some(condition) = any.downcast_ref::<Condition<$type>>() {
                        let condition = condition.map_value_refs(&DocumentValueRef);
                        return Some(Self::$variant { condition });
                    }
                )*
                None
            }
        }

        /// The condition of a pattern read by its tag, or `Unsupported` for a
        /// tag that names no kind.
        #[derive(Deserialize)]
        #[serde(tag = "type", rename_all = "snake_case")]
        enum ConditionBody {
            $($variant { condition: Condition<DocumentValue<$type>> },)*
            #[serde(other)]
            Unsupported,
        }

        impl ConditionBody {
            /// The pattern on `stream`, or `stream` back for a tag that names
            /// no kind.
            fn into_pattern(self, stream: StreamId) -> Result<Pattern, StreamId> {
                match self {
                    $(Self::$variant { condition } => Ok(Pattern::new(
                        stream,
                        condition.map_values(&|DocumentValue(value)| value),
                    )),)*
                    Self::Unsupported => Err(stream),
                }
            }
        }
    };
}

crate::sequences::point_kinds!(tagged_condition_with,);

#[derive(Serialize)]
#[serde(rename = "Pattern")]
struct PatternRef<'a> {
    stream: &'a StreamId,
    #[serde(flatten)]
    condition: ConditionRef<'a>,
}

impl Serialize for Pattern {
    /// # Errors
    ///
    /// Refuses a pattern on a value type outside the closed set.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let condition = ConditionRef::of(self.condition.as_any()).ok_or_else(|| {
            ser::Error::custom(format_args!(
                "the pattern on `{}` reads `{}` values, which the format does not support: it \
                 supports {}",
                self.stream,
                self.condition.value_type_name(),
                supported_value_types()
            ))
        })?;

        PatternRef {
            stream: &self.stream,
            condition,
        }
        .serialize(serializer)
    }
}

#[derive(Deserialize)]
struct PatternBody {
    stream: StreamId,
    // The condition reads the tag without taking it, so it comes first; it
    // refuses a tag that is not text, naming the field.
    #[serde(flatten)]
    condition: TextTagged<ConditionBody>,
    #[serde(flatten)]
    tag: TypeTag,
}

impl<'de> Deserialize<'de> for Pattern {
    /// # Errors
    ///
    /// Refuses a value type outside the closed set, naming its tag.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let PatternBody {
            stream,
            condition: TextTagged(condition),
            tag,
        } = PatternBody::deserialize(deserializer)?;

        condition.into_pattern(stream).map_err(|stream| {
            de::Error::custom(format_args!(
                "the pattern on `{stream}` reads an unsupported value type: {}",
                tag.unknown_kind()
            ))
        })
    }
}
