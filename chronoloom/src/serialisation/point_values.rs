//! The values of the points and patterns of a document, written as `serde`
//! writes them but for the floats that are not finite.

use core::any::Any;
use core::fmt;

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};

/// The text a float that is not finite is written as, NaN first.
const NOT_FINITE: [&str; 3] = ["NaN", "Infinity", "-Infinity"];

/// How a value of a [`DType`](crate::DType) is written in a document.
///
/// Every value is written as `serde` writes it, but for an `f64` that is not
/// finite: JSON has no number for it (RFC 8259, section 6), and `serde_json`
/// would write `null`, which reads back as no float. Such a float is written as
/// the text `"NaN"`, `"Infinity"` or `"-Infinity"`, as OPC UA writes it in
/// JSON. A NaN loads as [`f64::NAN`], whatever its sign and payload.
pub(crate) trait DocumentForm: Sized {
    /// Write the value.
    fn write<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error>;

    /// Read a value written by [`write`](DocumentForm::write).
    fn read<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error>;

    /// The schema of what [`write`](DocumentForm::write) writes.
    #[cfg(feature = "json-schema")]
    fn schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema;
}

/// Implement [`DocumentForm`] as `serde` writes and reads the listed types.
macro_rules! written_as_serde_writes {
    ($($type:ty),*) => {$(
        impl DocumentForm for $type {
            fn write<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                self.serialize(serializer)
            }

            fn read<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                Self::deserialize(deserializer)
            }

            #[cfg(feature = "json-schema")]
            fn schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
                generator.subschema_for::<Self>()
            }
        }
    )*};
}

written_as_serde_writes!(bool, i64, String);

impl DocumentForm for f64 {
    fn write<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.is_finite() {
            serializer.serialize_f64(*self)
        } else if self.is_nan() {
            serializer.serialize_str(NOT_FINITE[0])
        } else if self.is_sign_positive() {
            serializer.serialize_str(NOT_FINITE[1])
        } else {
            serializer.serialize_str(NOT_FINITE[2])
        }
    }

    fn read<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(FloatVisitor)
    }

    #[cfg(feature = "json-schema")]
    fn schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let number = generator.subschema_for::<Self>();
        schemars::json_schema!({
            "description": "A number, or a float that is not finite: \"NaN\", \"Infinity\" or \
                            \"-Infinity\"",
            "oneOf": [number, {"enum": NOT_FINITE}]
        })
    }
}

/// Reads a float as a number or as the text of one that is not finite.
struct FloatVisitor;

impl de::Visitor<'_> for FloatVisitor {
    type Value = f64;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a number, or \"NaN\", \"Infinity\" or \"-Infinity\"")
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<f64, E> {
        Ok(value)
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<f64, E> {
        Ok(value as f64)
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<f64, E> {
        Ok(value as f64)
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<f64, E> {
        match value {
            "NaN" => Ok(f64::NAN),
            "Infinity" => Ok(f64::INFINITY),
            "-Infinity" => Ok(f64::NEG_INFINITY),
            _ => Err(E::custom(format_args!(
                "unknown float `{value}`: a float is a number, or \"NaN\", \"Infinity\" or \
                 \"-Infinity\""
            ))),
        }
    }
}

/// A value of a document, written and read in its [`DocumentForm`].
#[derive(Debug, Clone, PartialEq)]
#[repr(transparent)]
pub(crate) struct DocumentValue<T>(pub(crate) T);

impl<T: DocumentForm> Serialize for DocumentValue<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.write(serializer)
    }
}

/// A value of a document borrowed for writing in its [`DocumentForm`].
pub(crate) struct DocumentValueRef<'a, T>(pub(crate) &'a T);

impl<T: DocumentForm> Serialize for DocumentValueRef<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.write(serializer)
    }
}

impl<'de, T: DocumentForm> Deserialize<'de> for DocumentValue<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::read(deserializer).map(Self)
    }
}

#[cfg(feature = "json-schema")]
impl<T: DocumentForm + schemars::JsonSchema> schemars::JsonSchema for DocumentValue<T> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        T::schema_name()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        T::schema(generator)
    }
}

/// A value of a point sequence that is a document of its own, of any type:
/// an `f64` is written and read in its [`DocumentForm`], as in a system, and
/// any other type as `serde` writes it.
pub(crate) struct StandaloneValue<T>(pub(crate) T);

/// A value of a point sequence that is a document of its own, borrowed for
/// writing as [`StandaloneValue`] writes it.
pub(crate) struct StandaloneValueRef<'a, T>(pub(crate) &'a T);

impl<T: Serialize + 'static> Serialize for StandaloneValueRef<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match (self.0 as &dyn Any).downcast_ref::<f64>() {
            Some(float) => float.write(serializer),
            None => self.0.serialize(serializer),
        }
    }
}

impl<'de, T: Deserialize<'de> + 'static> Deserialize<'de> for StandaloneValue<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut value: Option<T> = None;
        match (&mut value as &mut dyn Any).downcast_mut::<Option<f64>>() {
            Some(float) => *float = Some(f64::read(deserializer)?),
            None => return T::deserialize(deserializer).map(Self),
        }
        value
            .map(Self)
            .ok_or_else(|| de::Error::custom("a float was read and not kept"))
    }
}
