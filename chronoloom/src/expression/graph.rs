//! A graph: one or several expressions compiled for a layer, ready to be
//! evaluated.

use core::fmt::Write as _;
use std::collections::{HashMap, HashSet};

use super::errors::ShapeError;
use super::expression::Expression;
use super::layer::Layer;
use super::operator::Operator;
use super::shape::Shape;

/// One or several named [`Expression`]s compiled for a [`Layer`]: nodes in
/// topological order, each a leaf or an operator over earlier nodes, and the
/// named outputs.
///
/// An expression is always evaluated through a graph, whether it is one or
/// several. [`Graph::compile`] checks every tree against the layer (each
/// leaf's shape, each operator's signature, and that the layer implements it)
/// and lists every error, so nothing is evaluated from a tree that has one.
/// It expands derived operators ([`Operator::expand`]) on the way, so the
/// graph holds only operators a layer evaluates as they are. A leaf name is
/// one node, however many times and in however many expressions it appears,
/// so its data is read once.
///
/// [`Graph::evaluate`] then evaluates the graph at a layer: each node once, in
/// order, keeping each result by [`NodeId`] for the nodes that read it, and
/// returns the outputs by name. The engine is generic over the layer, so the
/// same graph code serves every layer.
///
/// ```
/// use chronoloom::expression::{EventBindings, Expression, Graph};
/// use chronoloom::primitives::TimeIntervalEvent;
///
/// let bindings = EventBindings::new()
///     .intervals("a", [TimeIntervalEvent::span(0, 10)?])
///     .intervals("b", [TimeIntervalEvent::span(4, 6)?]);
/// let a = Expression::leaf("a");
/// let b = Expression::leaf("b");
///
/// let graph = Graph::compile(
///     [
///         (String::from("inside"), a.clone().and(b.clone())),
///         (String::from("outside"), a.and(!b)),
///     ],
///     &bindings,
/// )
/// .expect("both expressions are intervals over intervals");
/// let outputs = graph.evaluate(&bindings).expect("every leaf is bound");
///
/// assert_eq!(outputs[0].0, "inside");
/// assert_eq!(outputs[1].1.as_intervals().map(<[_]>::len), Some(2));
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// # Debugging
///
/// [`Graph::to_dot`] writes the graph in the DOT text of Graphviz, to view
/// with any DOT viewer: a box per operator, an ellipse per leaf, each with
/// its shape, an arrow from each input, and each output marked by its name.
///
/// # Later, without changing the engines
///
/// Today, a subexpression written twice is two nodes. Compiling can look up
/// `(operator, inputs)` before adding a node (hash-consing), so a
/// subexpression shared by several expressions is one node, evaluated once;
/// the engine can then free a result after its last reader. Both change the
/// graph only, not the engines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graph {
    nodes: Vec<Node>,
    outputs: Vec<(String, NodeId)>,
}

/// The place of a node in its [`Graph`]: a node reads only nodes before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(usize);

impl NodeId {
    /// The index of the node in [`Graph::nodes`].
    #[must_use]
    pub const fn index(self) -> usize {
        self.0
    }
}

/// A node of a [`Graph`]: a leaf, read from the layer, or an operator over
/// earlier nodes.
///
/// More kinds may come, so a `match` on a `Node` outside the crate needs a
/// wildcard arm.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Node {
    /// The data bound to a name.
    Leaf {
        /// The name of the leaf.
        name: String,
        /// The shape it was compiled for.
        shape: Shape,
    },
    /// An operator applied to the results of earlier nodes.
    Apply {
        /// The operator.
        operator: Operator,
        /// The nodes it reads, in the order of its arguments.
        inputs: Vec<NodeId>,
        /// The shape of its result.
        shape: Shape,
    },
}

impl Node {
    /// The shape of the node's value.
    #[must_use]
    pub const fn shape(&self) -> Shape {
        match self {
            Self::Leaf { shape, .. } | Self::Apply { shape, .. } => *shape,
        }
    }
}

impl Graph {
    /// The graph of `outputs`, each an expression under its name, checked
    /// against `layer`.
    ///
    /// # Errors
    ///
    /// Every [`ShapeError`], output by output, each tree's errors as
    /// [`Expression::shape`] lists them, except that a stream `layer` does
    /// not know ([`ShapeError::UnknownStream`]) is listed once across all
    /// the outputs, where it is first read; then an operator given a
    /// number of arguments or shapes it does not take, an operator `layer`
    /// does not implement ([`ShapeError::NotImplemented`]), and an output
    /// name given more than once ([`ShapeError::DuplicateOutput`]).
    pub fn compile<L: Layer + ?Sized>(
        outputs: impl IntoIterator<Item = (String, Expression)>,
        layer: &L,
    ) -> Result<Self, Vec<ShapeError>> {
        let mut builder = Builder {
            layer,
            nodes: Vec::new(),
            leaves: HashMap::new(),
            unknown: HashSet::new(),
            errors: Vec::new(),
        };
        let mut names = HashSet::new();
        let mut compiled = Vec::new();
        for (name, expression) in outputs {
            if !names.insert(name.clone()) {
                builder
                    .errors
                    .push(ShapeError::DuplicateOutput { name: name.clone() });
            }
            if let Some(node) = builder.add(&expression) {
                compiled.push((name, node));
            }
        }
        if builder.errors.is_empty() {
            Ok(Self {
                nodes: builder.nodes,
                outputs: compiled,
            })
        } else {
            Err(builder.errors)
        }
    }

    /// The nodes, in topological order: each reads only nodes before it.
    #[must_use]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// The node at `id`.
    ///
    /// # Panics
    ///
    /// Panics when `id` is not a node of this graph.
    #[must_use]
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0]
    }

    /// The outputs, each a name and the node that gives it, in the order they
    /// were given.
    #[must_use]
    pub fn outputs(&self) -> &[(String, NodeId)] {
        &self.outputs
    }

    /// The graph in the DOT text of Graphviz, the same for the same graph.
    ///
    /// Node `n<i>` is the node at index `i`, labelled with its leaf name, or
    /// its operator and parameters, and its shape; an arrow goes from each
    /// input to the node reading it, and each output is a note `o<i>`
    /// holding its name, with an arrow from its node.
    #[must_use]
    pub fn to_dot(&self) -> String {
        let mut dot = String::from("digraph {\n");
        for (index, node) in self.nodes.iter().enumerate() {
            let (label, figure) = match node {
                Node::Leaf { name, .. } => (name.clone(), "ellipse"),
                Node::Apply { operator, .. } => (operator.label(), "box"),
            };
            // Writing to a `String` cannot fail.
            let _ = writeln!(
                dot,
                "    n{index} [shape={figure}, label=\"{}\\n{}\"];",
                escaped(&label),
                node.shape()
            );
            if let Node::Apply { inputs, .. } = node {
                for input in inputs {
                    let _ = writeln!(dot, "    n{} -> n{index};", input.0);
                }
            }
        }
        for (index, (name, node)) in self.outputs.iter().enumerate() {
            let _ = writeln!(
                dot,
                "    o{index} [shape=note, label=\"{}\"];",
                escaped(name)
            );
            let _ = writeln!(dot, "    n{} -> o{index};", node.0);
        }
        dot.push_str("}\n");
        dot
    }
}

/// What compiling holds as it adds nodes.
struct Builder<'l, L: ?Sized> {
    layer: &'l L,
    nodes: Vec<Node>,
    leaves: HashMap<String, NodeId>,
    /// The unknown leaf names already reported, each reported once.
    unknown: HashSet<String>,
    errors: Vec<ShapeError>,
}

impl<L: Layer + ?Sized> Builder<'_, L> {
    /// The node giving `expression`, added with the nodes it reads, or `None`
    /// after pushing its errors.
    fn add(&mut self, expression: &Expression) -> Option<NodeId> {
        match expression {
            Expression::Leaf(name) => self.add_leaf(name),
            Expression::Apply {
                operator,
                arguments,
            } => {
                if let Some(expanded) = operator.expand(arguments) {
                    return self.add(&expanded);
                }
                let inputs: Vec<Option<NodeId>> = arguments
                    .iter()
                    .map(|argument| self.add(argument))
                    .collect();
                let inputs: Vec<NodeId> = inputs.into_iter().collect::<Option<_>>()?;
                let shapes: Vec<Shape> = inputs
                    .iter()
                    .map(|input| self.nodes[input.0].shape())
                    .collect();
                let shape = match operator.signature(&shapes) {
                    Ok(shape) => shape,
                    Err(error) => {
                        self.errors.push(error.at(expression.to_string()));
                        return None;
                    }
                };
                if !self.layer.implements(operator, &shapes) {
                    self.errors.push(ShapeError::NotImplemented {
                        node: expression.to_string(),
                        operator: operator.clone(),
                        layer: self.layer.name().to_owned(),
                        found: shapes,
                    });
                    return None;
                }
                Some(self.push(Node::Apply {
                    operator: operator.clone(),
                    inputs,
                    shape,
                }))
            }
        }
    }

    /// The node of the leaf `name`, added the first time it is met; an
    /// unknown name is reported the first time only.
    fn add_leaf(&mut self, name: &str) -> Option<NodeId> {
        if let Some(node) = self.leaves.get(name) {
            return Some(*node);
        }
        let Some(shape) = self.layer.leaf_shape(name) else {
            if self.unknown.insert(name.to_owned()) {
                self.errors.push(ShapeError::UnknownStream {
                    name: name.to_owned(),
                });
            }
            return None;
        };
        let node = self.push(Node::Leaf {
            name: name.to_owned(),
            shape,
        });
        self.leaves.insert(name.to_owned(), node);
        Some(node)
    }

    fn push(&mut self, node: Node) -> NodeId {
        self.nodes.push(node);
        NodeId(self.nodes.len() - 1)
    }
}

/// `text` inside a quoted DOT string: `"` and `\` escaped.
fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}
