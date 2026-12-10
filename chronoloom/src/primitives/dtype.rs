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
/// [`Sequence::dtype`] that of a sequence, each point variant of
/// [`Sequence`] is named after one, and
/// [`SequenceError::DTypeMismatch`] names the dtype a sequence holds and the
/// one it was brought.
///
/// Saved, a dtype is its variant name in snake case: `"bool"`, `"integer"`,
/// `"float"` or `"text"`, which is also how it prints. The same names are the
/// `type` tag of a sequence description of points (see the `configuration`
/// module, behind the `serde` feature).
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
/// [`Sequence`]: crate::Sequence
/// [`Sequence::dtype`]: crate::Sequence::dtype
/// [`PointValue`]: crate::PointValue
/// [`PointValue::DTYPE`]: crate::PointValue::DTYPE
/// [`Value`]: crate::primitives::Value
/// [`Value::dtype`]: crate::primitives::Value::dtype
/// [`SequenceError::DTypeMismatch`]: crate::SequenceError::DTypeMismatch
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
// The `type` tags of sequence descriptions of points are the variant names
// under this same rule (`configuration`): change it there too, never on its own.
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
