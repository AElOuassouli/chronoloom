//! Expressions: operators over named leaves, patterns over time that are
//! values of their own, and the engines that evaluate them.
//!
//! [`Expression`] is the tree, [`Operator`] what its nodes do, [`Shape`] what
//! a node gives, [`Category`] and [`Causality`] what an operator declares
//! besides its signature, and [`ShapeError`] why a tree has no shape.
//! [`Graph`] is one or several expressions compiled for a [`Layer`], and
//! evaluated there; [`EventBindings`] is the layer over events,
//! [`SequenceBindings`] the layer over sequences, and
//! [`EvaluationError`] why a graph has no value, such as an
//! [`OperatorError`] of an operator on sequences.

mod comparison;
mod engine;
mod errors;
#[allow(
    clippy::module_inception,
    reason = "the module is named after its main type, in a file of its own"
)]
mod expression;
mod graph;
mod layer;
mod operator;
mod properties;
mod shape;
mod typing;

pub use crate::sequences::OperatorError;
pub use engine::{EventBindings, EventList, SequenceBindings};
pub use errors::{EvaluationError, ShapeError};
pub use expression::Expression;
pub use graph::{Graph, Node, NodeId};
pub use layer::Layer;
pub use operator::Operator;
pub use properties::{Category, Causality};
pub use shape::Shape;
