//! The generic engine: a graph evaluated at any layer.

use std::borrow::Cow;

use super::super::errors::EvaluationError;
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
    /// The first error met: [`EvaluationError::UnboundLeaf`] when `layer`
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
                    None => return Err(EvaluationError::UnboundLeaf { name: name.clone() }),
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
