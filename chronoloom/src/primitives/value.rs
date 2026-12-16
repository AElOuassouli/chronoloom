//! A value of any dtype, and the error of reading it as another.

use core::fmt;

use super::dtype::DType;

/// A value of any [`DType`], its type known only at run time.
///
/// One variant per dtype: `Bool` holds a `bool`, `Integer` an `i64`, `Float`
/// an `f64` and `Text` a `String`. It is how a value travels where its type is
/// not a type parameter, such as in an [`Event`], and [`dtype`] names its
/// type as data.
///
/// The conversions are the standard traits: `From` turns a `bool`, `i64`,
/// `f64`, `String` or `&str` into a `Value`, and `TryFrom` reads a `Value` back
/// as a `bool`, `i64`, `f64` or `String`, failing with a [`ValueTypeError`]
/// naming both dtypes when the value is of another one.
///
/// ```
/// use chronoloom::primitives::{DType, Value, ValueTypeError};
///
/// let reading = Value::from(21.5);
/// assert_eq!(reading.dtype(), DType::Float);
/// assert_eq!(f64::try_from(reading.clone()), Ok(21.5));
/// assert_eq!(
///     i64::try_from(reading),
///     Err(ValueTypeError { expected: DType::Integer, found: DType::Float }),
/// );
/// ```
///
/// Only `PartialEq`: a `Float` of `NaN` is not equal even to itself. With the
/// `serde` feature, a value is saved as its variant named as its dtype is
/// saved, holding the value: `{"float": 21.5}`. The float is written as `serde`
/// writes an `f64`, so `serde_json` writes one that is not finite as `null`,
/// which does not load back.
///
/// [`Event`]: crate::primitives::Event
/// [`dtype`]: Value::dtype
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Value {
    /// A `bool`.
    Bool(bool),
    /// An `i64`.
    Integer(i64),
    /// An `f64`.
    Float(f64),
    /// A `String`.
    Text(String),
}

impl Value {
    /// The dtype of the value.
    #[must_use]
    pub const fn dtype(&self) -> DType {
        match self {
            Self::Bool(_) => DType::Bool,
            Self::Integer(_) => DType::Integer,
            Self::Float(_) => DType::Float,
            Self::Text(_) => DType::Text,
        }
    }
}

/// A [`Value`] read as a type of another [`DType`].
///
/// ```
/// use chronoloom::primitives::{DType, Value, ValueTypeError};
///
/// let error = bool::try_from(Value::from("on")).unwrap_err();
/// assert_eq!(error, ValueTypeError { expected: DType::Bool, found: DType::Text });
/// assert_eq!(error.to_string(), "a text value read as bool");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ValueTypeError {
    /// The dtype of the type the value was read as.
    pub expected: DType,
    /// The dtype of the value.
    pub found: DType,
}

impl fmt::Display for ValueTypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a {} value read as {}", self.found, self.expected)
    }
}

impl core::error::Error for ValueTypeError {}

/// `From<$type> for Value` and `TryFrom<Value> for $type`, for each dtype.
macro_rules! conversions {
    ($($variant:ident($type:ty),)*) => {
        $(
            impl From<$type> for Value {
                fn from(value: $type) -> Self {
                    Self::$variant(value)
                }
            }

            impl TryFrom<Value> for $type {
                type Error = ValueTypeError;

                fn try_from(value: Value) -> Result<Self, Self::Error> {
                    match value {
                        Value::$variant(typed) => Ok(typed),
                        other => Err(ValueTypeError {
                            expected: DType::$variant,
                            found: other.dtype(),
                        }),
                    }
                }
            }
        )*
    };
}

conversions! {
    Bool(bool),
    Integer(i64),
    Float(f64),
    Text(String),
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}
