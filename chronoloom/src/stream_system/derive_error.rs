//! The failure deriving streams in a stream system can return.

use core::fmt;

use crate::expression::EvaluationError;

/// Why [`StreamSystem::derive`] inserted nothing. Whatever the failure, the
/// system is left exactly as it was.
///
/// More kinds may be added, so a `match` on a `DeriveError` outside the crate
/// needs a wildcard arm.
///
/// [`StreamSystem::derive`]: crate::StreamSystem::derive
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DeriveError {
    /// The outputs did not compile or evaluate over the system's streams: a
    /// compile error, an output name given twice
    /// ([`ShapeError::DuplicateOutput`]) among them, arrives as
    /// [`EvaluationError::Shape`], as [`Expression::evaluate`] gives it.
    ///
    /// [`Expression::evaluate`]: crate::expression::Expression::evaluate
    /// [`ShapeError::DuplicateOutput`]: crate::expression::ShapeError::DuplicateOutput
    Evaluation(EvaluationError),

    /// The system already holds a stream labelled `label`, the name of an
    /// output, and labels are unique within a system.
    Duplicate {
        /// The output name another stream already carries.
        label: String,
    },
}

impl fmt::Display for DeriveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Evaluation(error) => write!(f, "the outputs do not evaluate: {error}"),
            Self::Duplicate { label } => write!(
                f,
                "the system already holds a stream labelled `{label}`, the name of an output"
            ),
        }
    }
}

impl std::error::Error for DeriveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Evaluation(error) => Some(error),
            Self::Duplicate { .. } => None,
        }
    }
}
