//! Why an expression has no shape, or no value.

use core::fmt;

use super::operator::Operator;
use super::shape::Shape;
use crate::primitives::Timestamp;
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
    /// The layer binds nothing to the leaf `name`: no stream is known by
    /// that name (no sequence is labelled with it, no events are bound to it).
    /// Every unknown stream is listed once, in order of first appearance,
    /// however many leaves read it.
    UnknownStream {
        /// The name of the leaf, the label of the stream.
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
            other @ (Self::UnknownStream { .. } | Self::DuplicateOutput { .. }) => other,
        }
    }
}

impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownStream { name } => write!(f, "no stream is known as `{name}`"),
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
/// [`Expression::evaluate`], which compiles and evaluates at once, reports
/// the errors of compiling as `Shape`, so a stream it does not know is
/// [`ShapeError::UnknownStream`], every one of them listed once, at any
/// layer.
///
/// [`SequenceBindings::new`] reports a label given to two sequences.
///
/// More kinds may be added, so a `match` on an `EvaluationError` outside the
/// crate needs a wildcard arm.
///
/// [`Graph`]: super::Graph
/// [`Graph::evaluate`]: super::Graph::evaluate
/// [`Expression::evaluate`]: super::Expression::evaluate
/// [`SequenceBindings::new`]: super::SequenceBindings::new
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EvaluationError {
    /// The layer binds nothing to the leaf `name`, read by a graph compiled
    /// at another layer that did: no stream is known by that name. Compiling
    /// at the layer reports it as [`ShapeError::UnknownStream`] instead.
    UnknownStream {
        /// The name of the leaf, the label of the stream.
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

    /// `operator`, `∧` or `∨` over points, found two or more different values
    /// at `timestamp`, the first such instant in time of its result. A result
    /// point carries one value: points holding a set of values are not
    /// implemented yet, and such a result is refused rather than one of its
    /// values dropped.
    SeveralValues {
        /// The operator, `∧` or `∨`.
        operator: Operator,
        /// The first instant, in time order, with two or more values.
        timestamp: Timestamp,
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

    /// An operator on sequences refused its input: an [`OperatorError`],
    /// such as [`OperatorError::OpenInterval`] for an interval sequence with an open
    /// interval, which operators do not support yet.
    Operator(OperatorError),
}

impl fmt::Display for EvaluationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownStream { name } => write!(f, "no stream is known as `{name}`"),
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
            Self::SeveralValues {
                operator,
                timestamp,
            } => write!(
                f,
                "`{}` found two or more values at {timestamp}: points holding a set of values are not implemented yet",
                operator.label()
            ),
            Self::Shape(errors) => {
                let errors: Vec<String> = errors.iter().map(ToString::to_string).collect();
                write!(f, "the expressions do not compile: {}", errors.join("; "))
            }
            Self::DuplicateLabel { label } => {
                write!(f, "two sequences are labelled `{label}`")
            }
            Self::Operator(error) => write!(f, "{error}"),
        }
    }
}

impl core::error::Error for EvaluationError {}
