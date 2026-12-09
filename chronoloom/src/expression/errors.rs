//! Why an expression has no shape, or no value.

use core::fmt;

use super::operator::Operator;
use super::shape::Shape;
use crate::sequences::OperatorError;

/// Why an expression, or one of its nodes, has no shape, or why expressions
/// do not compile into a [`Graph`].
///
/// Each error names the node it was found at, written in the notation of
/// [`Expression`]. [`Expression::shape`] and [`Graph::compile`] list every
/// error of a tree, and an argument with an error does not make its parent an
/// error too.
///
/// More kinds may be added, so a `match` on a `ShapeError` outside the crate
/// needs a wildcard arm.
///
/// [`Expression`]: super::Expression
/// [`Expression::shape`]: super::Expression::shape
/// [`Graph`]: super::Graph
/// [`Graph::compile`]: super::Graph::compile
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

    /// The layer `layer` has no implementation of `operator` over arguments
    /// of the shapes `found`, though the operator takes them.
    NotImplemented {
        /// The node, written out.
        node: String,
        /// The operator of the node.
        operator: Operator,
        /// The name of the layer, such as `events`.
        layer: String,
        /// The shapes of its arguments, in order.
        found: Vec<Shape>,
    },

    /// Two outputs of a graph have the same name.
    DuplicateOutput {
        /// The name given twice.
        name: String,
    },
}

impl ShapeError {
    /// The same error at `node`, for an error found without the expression.
    pub(crate) fn at(self, node: String) -> Self {
        match self {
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
            Self::NotImplemented {
                operator,
                layer,
                found,
                ..
            } => Self::NotImplemented {
                node,
                operator,
                layer,
                found,
            },
            other @ (Self::UnknownLeaf { .. } | Self::DuplicateOutput { .. }) => other,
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
            Self::NotImplemented {
                node, layer, found, ..
            } => {
                let shapes: Vec<String> = found.iter().map(ToString::to_string).collect();
                write!(
                    f,
                    "`{node}`: the {layer} layer does not implement the operator over {}",
                    shapes.join(", ")
                )
            }
            Self::DuplicateOutput { name } => {
                write!(f, "the output name `{name}` is given more than once")
            }
        }
    }
}

impl core::error::Error for ShapeError {}

/// Why a compiled [`Graph`] has no value at a layer.
///
/// [`Graph::evaluate`] stops at the first error. A graph compiled at one
/// layer may be evaluated at another (the same events engine over other
/// bindings), so a leaf may be missing, or of another shape, only then;
/// [`Expression::evaluate_events`], which compiles and evaluates at once,
/// reports the errors of compiling as `Shape`.
///
/// [`Expression::evaluate`], over sequences, also reports a label given to
/// two sequences and a leaf no sequence is labelled with, before compiling.
///
/// More kinds may be added, so a `match` on an `EvaluationError` outside the
/// crate needs a wildcard arm.
///
/// [`Graph`]: super::Graph
/// [`Graph::evaluate`]: super::Graph::evaluate
/// [`Expression::evaluate`]: super::Expression::evaluate
/// [`Expression::evaluate_events`]: super::Expression::evaluate_events
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EvaluationError {
    /// The layer binds nothing to the leaf `name`.
    UnboundLeaf {
        /// The name of the leaf.
        name: String,
    },

    /// The leaf `name` is bound to a value of the shape `found`, and the graph
    /// was compiled for `expected`.
    LeafShape {
        /// The name of the leaf.
        name: String,
        /// The shape the graph was compiled for.
        expected: Shape,
        /// The shape of the value bound to it.
        found: Shape,
    },

    /// The layer `layer` has no implementation of `operator` over argument
    /// values of the shapes `found`.
    NotImplemented {
        /// The operator.
        operator: Operator,
        /// The name of the layer, such as `events`.
        layer: String,
        /// The shapes of the argument values, in order.
        found: Vec<Shape>,
    },

    /// The expressions do not compile: every error, as [`Graph::compile`]
    /// lists them.
    ///
    /// [`Graph::compile`]: super::Graph::compile
    Shape(Vec<ShapeError>),

    /// Two sequences of the collection are labelled `label`: a leaf would not
    /// name one sequence.
    DuplicateLabel {
        /// The label given twice.
        label: String,
    },

    /// No sequence of the collection is labelled `label`, which the
    /// expression reads. Only [`Expression::evaluate`] reports it: a graph
    /// compiled for [`SequenceBindings`] reports an unknown label as
    /// [`ShapeError::UnknownLeaf`], as it does for any layer.
    ///
    /// [`SequenceBindings`]: super::SequenceBindings
    UnknownLabel {
        /// The label of the leaf.
        label: String,
    },

    /// An operator on sequences refused its input, such as
    /// [`OperatorError::OpenInterval`] for a timeline with an open interval,
    /// which operators do not support yet.
    Operator(OperatorError),
}

impl fmt::Display for EvaluationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnboundLeaf { name } => write!(f, "nothing is bound to the leaf `{name}`"),
            Self::LeafShape {
                name,
                expected,
                found,
            } => write!(
                f,
                "the leaf `{name}` is bound to {found}, and the graph was compiled for {expected}"
            ),
            Self::NotImplemented {
                operator,
                layer,
                found,
            } => {
                let shapes: Vec<String> = found.iter().map(ToString::to_string).collect();
                write!(
                    f,
                    "the {layer} layer does not implement `{}` over {}",
                    operator.label(),
                    shapes.join(", ")
                )
            }
            Self::Shape(errors) => {
                let errors: Vec<String> = errors.iter().map(ToString::to_string).collect();
                write!(f, "the expressions do not compile: {}", errors.join("; "))
            }
            Self::DuplicateLabel { label } => {
                write!(f, "two sequences are labelled `{label}`")
            }
            Self::UnknownLabel { label } => write!(f, "no sequence is labelled `{label}`"),
            Self::Operator(error) => write!(f, "{error}"),
        }
    }
}

impl core::error::Error for EvaluationError {}
