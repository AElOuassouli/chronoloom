//! What a processor expects of one of its inputs, as data.

use core::any::type_name;
use core::fmt;

use crate::sequences::Sequence;
use crate::stream_system::StreamId;

use super::errors::ProcessError;
use crate::primitives::DType;

/// What a [`Processor`] expects of a stream it reads: a
/// timeline, or points of one value type.
///
/// The value types are those of [`DType`]: `bool`, `i64`, `f64` and `String`.
/// An `Input` is declared with [`Processor::with_input`]; the narrative of what a
/// declaration changes is on [`Processor`].
///
/// - `Timeline` is a timeline.
/// - `Points(dtype)` is points of the type `dtype` stands for, with no
///   requirement on their values.
///
/// [`Processor`]: crate::processor::Processor
/// [`Processor::with_input`]: crate::processor::Processor::with_input
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum Input {
    /// A timeline.
    Timeline,
    /// Points of one value type.
    Points(DType),
}

impl Input {
    /// The name of the value type of the points, as [`core::any::type_name`]
    /// spells it, or `None` for a timeline.
    pub(crate) fn value_type_name(&self) -> Option<&'static str> {
        match self {
            Self::Timeline => None,
            Self::Points(dtype) => Some(value_type_name(*dtype)),
        }
    }

    /// Whether `sequence`, the stream `stream`, is what the input
    /// declares.
    pub(crate) fn check(&self, stream: &StreamId, sequence: &Sequence) -> Result<(), ProcessError> {
        let Self::Points(dtype) = self else {
            return match sequence {
                Sequence::TimeInterval(_) => Ok(()),
                Sequence::TimePoint(_) => Err(ProcessError::NotATimeline {
                    stream: stream.clone(),
                }),
            };
        };
        let Sequence::TimePoint(points) = sequence else {
            return Err(ProcessError::NotPoints {
                stream: stream.clone(),
            });
        };
        if points.dtype() != *dtype {
            return Err(ProcessError::ValueTypeMismatch {
                stream: stream.clone(),
                expected: value_type_name(points.dtype()),
                found: value_type_name(*dtype),
            });
        }

        Ok(())
    }
}

/// The name of the value type `dtype` stands for, as [`core::any::type_name`]
/// spells it: what [`ProcessError::ValueTypeMismatch`] carries.
pub(crate) fn value_type_name(dtype: DType) -> &'static str {
    match dtype {
        DType::Bool => type_name::<bool>(),
        DType::Integer => type_name::<i64>(),
        DType::Float => type_name::<f64>(),
        DType::Text => type_name::<String>(),
    }
}

impl fmt::Display for Input {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeline => f.write_str("a timeline"),
            Self::Points(dtype) => write!(f, "{dtype} points"),
        }
    }
}
