//! What a layer gives the engine: the shapes of its leaves, the operators it
//! implements, and their values.

use std::borrow::Cow;

use super::errors::EvaluationError;
use super::operator::Operator;
use super::shape::Shape;

/// A layer an expression runs at: the data its leaves name, and the
/// implementation of each operator over that data.
///
/// An [`Expression`] is not tied to any data: its leaves are names. A layer
/// binds them, and says what an operator does to its values. The same
/// expression runs at the layer of events ([`EventBindings`], each name bound
/// to a list of events) and at the layer of sequences ([`SequenceBindings`],
/// each name the label of a sequence). One generic engine, [`Graph::evaluate`], solves a
/// [`Graph`] at any layer, so a layer only writes what differs:
///
/// - [`name`](Layer::name): what errors call the layer, such as `events`;
/// - [`leaf_shape`](Layer::leaf_shape): the shape of what a name is bound to,
///   `None` for a name it does not bind;
/// - [`implements`](Layer::implements): whether it has an implementation of
///   an operator over arguments of given shapes. [`Graph::compile`] asks it
///   for every node, after the operator's own
///   [signature](Operator::signature), so an operator the layer does not
///   implement is a [`ShapeError::NotImplemented`] before anything is
///   evaluated;
/// - [`read`](Layer::read): the value bound to a name, borrowed when the
///   layer holds it, so a leaf is never copied just to be read;
/// - [`apply`](Layer::apply): an operator applied to argument values;
/// - [`output`](Layer::output): the value of an output under its name, which
///   the sequences layer writes as the label of its sequence, and the events
///   layer leaves as it is.
///
/// [`Expression`]: super::Expression
/// [`EventBindings`]: super::EventBindings
/// [`SequenceBindings`]: super::SequenceBindings
/// [`Graph`]: super::Graph
/// [`Graph::compile`]: super::Graph::compile
/// [`Graph::evaluate`]: super::Graph::evaluate
/// [`ShapeError::NotImplemented`]: super::ShapeError::NotImplemented
pub trait Layer {
    /// The value of a node at this layer.
    type Value: Clone;

    /// The name of the layer, for errors.
    fn name(&self) -> &str;

    /// The shape of what `name` is bound to, `None` when nothing is.
    fn leaf_shape(&self, name: &str) -> Option<Shape>;

    /// Whether the layer implements `operator` over arguments of the shapes
    /// `arguments`, which the operator's signature takes.
    fn implements(&self, operator: &Operator, arguments: &[Shape]) -> bool;

    /// The value bound to `name`, borrowed where the layer holds it.
    ///
    /// # Errors
    ///
    /// [`EvaluationError::UnknownStream`] when nothing is bound to `name`, or
    /// what the layer reports.
    fn read(&self, name: &str) -> Result<Cow<'_, Self::Value>, EvaluationError>;

    /// `operator` applied to `arguments`, in order.
    ///
    /// # Errors
    ///
    /// [`EvaluationError::NotImplemented`] when the layer has no
    /// implementation for these values, or what the layer reports.
    fn apply(
        &self,
        operator: &Operator,
        arguments: &[&Self::Value],
    ) -> Result<Self::Value, EvaluationError>;

    /// `value`, the value of the output `name` of a graph, as the layer gives
    /// it: by default as it is.
    fn output(&self, value: Self::Value, name: &str) -> Self::Value {
        let _ = name;
        value
    }
}
