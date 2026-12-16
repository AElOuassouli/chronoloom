//! The generic engine: a graph, or one expression, evaluated at any layer.

use std::borrow::Cow;

use super::super::errors::EvaluationError;
use super::super::expression::Expression;
use super::super::graph::{Graph, Node};
use super::super::layer::Layer;

impl Graph {
    /// The value of each output at `layer`, by name, in the order of
    /// [`Graph::outputs`], each as [`Layer::output`] gives it under its name.
    ///
    /// Each node is evaluated once, in order, its result kept for the nodes
    /// that read it; a leaf is read borrowed from the layer. A value is
    /// copied only when an output is a leaf itself, or when two outputs give
    /// the same node.
    ///
    /// # Errors
    ///
    /// The first error met: [`EvaluationError::UnknownStream`] when `layer`
    /// binds nothing to a leaf, [`EvaluationError::LeafShape`] when it binds a
    /// leaf to another shape than the graph was compiled for, and what the
    /// layer reports.
    pub fn evaluate<L: Layer + ?Sized>(
        &self,
        layer: &L,
    ) -> Result<Vec<(String, L::Value)>, EvaluationError> {
        let mut results: Vec<Option<Cow<'_, L::Value>>> = Vec::with_capacity(self.nodes().len());
        for node in self.nodes() {
            let value = match node {
                Node::Leaf { name, shape } => match layer.leaf_shape(name) {
                    None => return Err(EvaluationError::UnknownStream { name: name.clone() }),
                    Some(found) if found != *shape => {
                        return Err(EvaluationError::LeafShape {
                            name: name.clone(),
                            expected: *shape,
                            found,
                        })
                    }
                    Some(_) => layer.read(name)?,
                },
                Node::Apply {
                    operator, inputs, ..
                } => {
                    let arguments: Vec<&L::Value> = inputs
                        .iter()
                        .map(|input| {
                            results[input.index()]
                                .as_deref()
                                .expect("a node reads only earlier nodes, whose results are kept")
                        })
                        .collect();
                    Cow::Owned(layer.apply(operator, &arguments)?)
                }
            };
            results.push(Some(value));
        }
        let outputs = self.outputs();
        Ok(outputs
            .iter()
            .enumerate()
            .map(|(position, (name, node))| {
                let read_again = outputs[position + 1..]
                    .iter()
                    .any(|(_, other)| other == node);
                let kept = &mut results[node.index()];
                let value = if read_again {
                    kept.clone()
                } else {
                    kept.take()
                }
                .expect("an output's result is taken only by its last output");
                (name.clone(), layer.output(value.into_owned(), name))
            })
            .collect())
    }
}

impl Expression {
    /// The value of the expression at `layer`: compiled to a [`Graph`] of one
    /// output named after the expression written out, then evaluated, so a
    /// sequence it gives is labelled with the expression.
    ///
    /// `layer` is [`EventBindings`] for the engine over events, giving an
    /// [`EventList`], or [`SequenceBindings`] for the engine over sequences,
    /// giving a [`Sequence`]; it is only read. [`StreamSystem::evaluate`]
    /// evaluates over the streams of a system.
    ///
    /// ```
    /// use chronoloom::expression::{Expression, SequenceBindings};
    /// use chronoloom::primitives::TimePointEvent;
    /// use chronoloom::sequences::TimePointSequence;
    /// use chronoloom::Sequence;
    ///
    /// let p = Sequence::from(TimePointSequence::from_events("p", vec![TimePointEvent::new(5, 1.5)]));
    /// let sequences = SequenceBindings::new([&p]).expect("one sequence");
    /// let earlier = Expression::leaf("p").shift(-3).evaluate(&sequences).expect("p is a sequence");
    ///
    /// assert_eq!(earlier.label(), "shift(p, -3)");
    /// assert_eq!(earlier.as_time_point::<f64>().map(|points| points[0].timestamp()), Some(2));
    /// ```
    ///
    /// # Errors
    ///
    /// [`EvaluationError::Shape`] with every error of compiling, such as a
    /// [`ShapeError::UnknownStream`] for each name `layer` does not bind,
    /// listed once, in order of first appearance, then the first error of
    /// evaluating, such as [`EvaluationError::Operator`] when an operator on
    /// sequences refuses its input (an interval sequence with an open interval).
    ///
    /// [`EventBindings`]: super::EventBindings
    /// [`EventList`]: super::EventList
    /// [`SequenceBindings`]: super::SequenceBindings
    /// [`Sequence`]: crate::Sequence
    /// [`ShapeError::UnknownStream`]: crate::expression::ShapeError::UnknownStream
    /// [`StreamSystem::evaluate`]: crate::StreamSystem::evaluate
    pub fn evaluate<L: Layer + ?Sized>(&self, layer: &L) -> Result<L::Value, EvaluationError> {
        let graph = Graph::compile([(self.to_string(), self.clone())], layer)
            .map_err(EvaluationError::Shape)?;
        let (_, value) = graph
            .evaluate(layer)?
            .pop()
            .expect("a graph of one output gives one value");
        Ok(value)
    }
}
