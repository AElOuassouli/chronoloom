//! The value type of a point sequence, as data.

use core::fmt;

/// The value type of a point sequence, as data.
///
/// A `Kind` stands for one of the basic value types a point sequence of a
/// stream system may carry: `Bool` for `bool`, `Integer` for `i64`, `Float`
/// for `f64` and `Text` for `String`. It is data so that a value type can be
/// compared, printed and stored without naming a type parameter. Each
/// [`PointValue`] type has its kind as [`PointValue::KIND`],
/// [`AnyPointSequence::kind`] reads the kind of a sequence,
/// [`Input::Points`] declares the kind a processor expects, and
/// [`RecordError::ValueTypeMismatch`] names the kind a stream holds and the
/// one it was brought.
///
/// This is the one `Kind` type: `chronoloom::Kind` and
/// `chronoloom::processing::Kind` name it too.
///
/// More kinds may be added in a later version, so a `match` on a `Kind`
/// outside the crate needs a wildcard arm.
///
/// [`AnyPointSequence::kind`]: crate::AnyPointSequence::kind
/// [`PointValue`]: crate::PointValue
/// [`PointValue::KIND`]: crate::PointValue::KIND
/// [`RecordError::ValueTypeMismatch`]: crate::RecordError::ValueTypeMismatch
/// [`Input::Points`]: crate::processing::Input::Points
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Kind {
    /// `bool` points.
    Bool,
    /// `i64` points.
    Integer,
    /// `f64` points.
    Float,
    /// `String` points.
    Text,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Bool => "bool",
            Self::Integer => "integer",
            Self::Float => "float",
            Self::Text => "text",
        })
    }
}
