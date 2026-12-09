//! Why an expression has no shape.

use core::fmt;

use super::operator::Operator;
use super::shape::Shape;

/// Why an expression, or one of its nodes, has no shape.
///
/// Each error names the node it was found at, written in the notation of
/// [`Expression`]. [`Expression::shape`] lists every error of a tree, and an
/// argument with an error does not make its parent an error too.
///
/// More kinds may be added, so a `match` on a `ShapeError` outside the crate
/// needs a wildcard arm.
///
/// [`Expression`]: super::Expression
/// [`Expression::shape`]: super::Expression::shape
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ShapeError {
    /// No shape is known for the leaf `name`.
    UnknownLeaf {
        /// The name of the leaf.
        name: String,
    },

    /// `operator` was given `found` arguments, outside what it takes.
    Arity {
        /// The node, written out.
        node: String,
        /// The operator of the node.
        operator: Operator,
        /// The fewest arguments the operator takes.
        minimum: usize,
        /// The most arguments the operator takes, `None` when there is no
        /// most.
        maximum: Option<usize>,
        /// How many arguments it was given.
        found: usize,
    },

    /// `operator` does not take arguments of the shapes `found`.
    WrongShape {
        /// The node, written out.
        node: String,
        /// The operator of the node.
        operator: Operator,
        /// The shapes of its arguments, in order.
        found: Vec<Shape>,
    },
}

impl ShapeError {
    /// The same error at `node`, for an error found without the expression.
    pub(crate) fn at(self, node: String) -> Self {
        match self {
            Self::UnknownLeaf { name } => Self::UnknownLeaf { name },
            Self::Arity {
                operator,
                minimum,
                maximum,
                found,
                ..
            } => Self::Arity {
                node,
                operator,
                minimum,
                maximum,
                found,
            },
            Self::WrongShape {
                operator, found, ..
            } => Self::WrongShape {
                node,
                operator,
                found,
            },
        }
    }
}

impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownLeaf { name } => write!(f, "no shape is known for the leaf `{name}`"),
            Self::Arity {
                node,
                minimum,
                maximum,
                found,
                ..
            } => {
                let expected = match maximum {
                    Some(maximum) if maximum == minimum => format!("{minimum}"),
                    Some(maximum) => format!("{minimum} to {maximum}"),
                    None => format!("{minimum} or more"),
                };
                let noun = if expected == "1" {
                    "argument"
                } else {
                    "arguments"
                };
                write!(
                    f,
                    "`{node}`: the operator takes {expected} {noun}, not {found}"
                )
            }
            Self::WrongShape { node, found, .. } => {
                let shapes: Vec<String> = found.iter().map(ToString::to_string).collect();
                write!(
                    f,
                    "`{node}`: the operator does not take {}",
                    shapes.join(", ")
                )
            }
        }
    }
}

impl core::error::Error for ShapeError {}
