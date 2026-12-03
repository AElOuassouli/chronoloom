//! The type of a value, as data.

use core::fmt;

/// The type of a value, as data.
///
/// A `DType` stands for one of the basic value types a [`Value`] and a point
/// sequence of a stream system may carry: `Bool` for `bool`, `Integer` for
/// `i64`, `Float` for `f64` and `Text` for `String`. It is data so that a
/// value type can be compared, printed and stored without naming a type
/// parameter. Each [`PointValue`] type has its dtype as
/// [`PointValue::DTYPE`], [`Value::dtype`] reads the dtype of a value,
/// [`Sequence::dtype`] and [`AnyPointSequence::dtype`] that of a sequence,
/// [`Input::Points`] declares the dtype a processor expects, and
/// [`RecordError::ValueTypeMismatch`] names the dtype a stream holds and the
/// one it was brought.
///
/// Saved, a dtype is its variant name in snake case: `"bool"`, `"integer"`,
/// `"float"` or `"text"`, which is also how it prints. The same names tag the
/// point streams of a saved system and the patterns of a saved processor (see
/// the `serialisation` module, behind the `serde` feature).
///
/// ```
/// use chronoloom::primitives::{DType, PointValue, Value};
///
/// assert_eq!(<f64 as PointValue>::DTYPE, DType::Float);
/// assert_eq!(Value::from("boot").dtype(), DType::Text);
/// assert_eq!(DType::Integer.to_string(), "integer");
/// ```
///
/// This is the one `DType` type: `chronoloom::DType`,
/// `chronoloom::sequences::DType` and `chronoloom::processing::DType` name it
/// too.
///
/// More dtypes may be added in a later version, so a `match` on a `DType`
/// outside the crate needs a wildcard arm.
///
/// [`AnyPointSequence::dtype`]: crate::AnyPointSequence::dtype
/// [`Sequence::dtype`]: crate::Sequence::dtype
/// [`PointValue`]: crate::PointValue
/// [`PointValue::DTYPE`]: crate::PointValue::DTYPE
/// [`Value`]: crate::primitives::Value
/// [`Value::dtype`]: crate::primitives::Value::dtype
/// [`RecordError::ValueTypeMismatch`]: crate::RecordError::ValueTypeMismatch
/// [`Input::Points`]: crate::processing::Input::Points
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
// The tags of saved point streams and patterns are the variant names under
// this same rule (`serialisation`): change it there too, never on its own.
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum DType {
    /// `bool` values.
    Bool,
    /// `i64` values.
    Integer,
    /// `f64` values.
    Float,
    /// `String` values.
    Text,
}

impl fmt::Display for DType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Bool => "bool",
            Self::Integer => "integer",
            Self::Float => "float",
            Self::Text => "text",
        })
    }
}
