//! The sequences engine: the layer over a collection of sequences, each leaf
//! the label of one.

use std::borrow::Cow;
use std::collections::BTreeMap;

use super::super::errors::EvaluationError;
use super::super::expression::Expression;
use super::super::graph::Graph;
use super::super::layer::Layer;
use super::super::operator::Operator;
use super::super::shape::Shape;
use crate::sequences::interval::operators as interval;
use crate::sequences::time_point::operators as time_point;
use crate::sequences::{match_sequence, OperatorError, Sequence, TimeIntervalSequence};

/// The layer of sequences: a collection of [`Sequence`]s, each leaf of an
/// [`Expression`] the label of one, evaluated by the operators on sequences
/// of [`sequences::interval::operators`] and
/// [`sequences::time_point::operators`].
///
/// The sequences are borrowed, never changed or copied to be read. A leaf's
/// shape is [`Shape::Intervals`] for a timeline and [`Shape::Points`] of its
/// dtype for a point sequence. Each value is a [`Sequence`]: the operators are
/// two-valued and ignore the observation time, and their result is a new
/// sequence observed over the hull of its data, with no unit, as the
/// `operators` modules say.
///
/// Every operator is implemented: `¬`, `∧`, `∨` and `transform` over
/// timelines, `shift` over timelines and point sequences. A timeline with an
/// open interval is not supported by the operators yet: an operator given
/// one gives [`EvaluationError::Operator`] holding
/// [`OperatorError::OpenInterval`] with its label. A leaf only read is
/// returned as it is, open or not.
///
/// # Labels
///
/// Labels are unique in the collection
/// ([`EvaluationError::DuplicateLabel`] otherwise).
/// [`Expression::evaluate`] labels its result with the expression written
/// out; [`Graph::evaluate`] labels each output with its output name, a leaf
/// given as an output included. The sequences inside a graph are labelled
/// with their operator, such as `∧`.
///
/// ```
/// use chronoloom::expression::{Expression, Graph, SequenceBindings};
/// use chronoloom::primitives::TimeIntervalEvent;
/// use chronoloom::sequences::TimeIntervalSequence;
/// use chronoloom::Sequence;
///
/// let a = Sequence::from(TimeIntervalSequence::from_spans("a", vec![TimeIntervalEvent::span(0, 10)?]));
/// let b = Sequence::from(TimeIntervalSequence::from_spans("b", vec![TimeIntervalEvent::span(4, 6)?]));
/// let bindings = SequenceBindings::new([&a, &b]).expect("the labels differ");
///
/// let graph = Graph::compile(
///     [(String::from("outside"), Expression::leaf("a").and(!Expression::leaf("b")))],
///     &bindings,
/// )
/// .expect("a and b are timelines");
/// let outputs = graph.evaluate(&bindings).expect("a and b are closed");
/// let outside = outputs[0].1.as_time_interval().expect("the result is a timeline");
/// assert_eq!(outside.label(), "outside");
/// assert_eq!(outside.len(), 2);
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// [`sequences::interval::operators`]: crate::sequences::interval::operators
/// [`sequences::time_point::operators`]: crate::sequences::time_point::operators
#[derive(Debug, Clone, PartialEq)]
pub struct SequenceBindings<'a> {
    bound: BTreeMap<&'a str, &'a Sequence>,
}

impl<'a> SequenceBindings<'a> {
    /// The layer over `sequences`, each bound to its label.
    ///
    /// # Errors
    ///
    /// [`EvaluationError::DuplicateLabel`] for the first label two sequences
    /// share.
    pub fn new(sequences: impl IntoIterator<Item = &'a Sequence>) -> Result<Self, EvaluationError> {
        let mut bound = BTreeMap::new();
        for sequence in sequences {
            if bound.insert(sequence.label(), sequence).is_some() {
                return Err(EvaluationError::DuplicateLabel {
                    label: sequence.label().to_owned(),
                });
            }
        }
        Ok(Self { bound })
    }

    /// The sequence labelled `label`, `None` when there is none.
    #[must_use]
    pub fn get(&self, label: &str) -> Option<&'a Sequence> {
        self.bound.get(label).copied()
    }
}

/// The shape of `sequence`: intervals for a timeline, points of its dtype
/// otherwise.
fn shape_of(sequence: &Sequence) -> Shape {
    sequence.dtype().map_or(Shape::Intervals, Shape::Points)
}

impl Layer for SequenceBindings<'_> {
    type Value = Sequence;

    fn name(&self) -> &str {
        "sequences"
    }

    fn leaf_shape(&self, name: &str) -> Option<Shape> {
        self.bound.get(name).map(|sequence| shape_of(sequence))
    }

    fn implements(&self, operator: &Operator, arguments: &[Shape]) -> bool {
        let _ = arguments;
        match operator {
            Operator::Not
            | Operator::And
            | Operator::Or
            | Operator::Shift { .. }
            | Operator::Transform { .. } => true,
        }
    }

    fn read(&self, name: &str) -> Result<Cow<'_, Sequence>, EvaluationError> {
        self.bound
            .get(name)
            .map(|sequence| Cow::Borrowed(*sequence))
            .ok_or_else(|| EvaluationError::UnboundLeaf {
                name: name.to_owned(),
            })
    }

    fn apply(
        &self,
        operator: &Operator,
        arguments: &[&Sequence],
    ) -> Result<Sequence, EvaluationError> {
        let label = operator.label();
        let timelines: Option<Vec<&TimeIntervalSequence>> = arguments
            .iter()
            .map(|argument| argument.as_time_interval())
            .collect();
        let timeline: Result<TimeIntervalSequence, OperatorError> =
            match (operator, arguments, timelines.as_deref()) {
                (Operator::Not, _, Some([only])) => interval::not(only, label),
                (Operator::And, _, Some([first, second, rest @ ..])) => {
                    interval::and(first, second, label.clone()).and_then(|start| {
                        rest.iter().try_fold(start, |result, next| {
                            interval::and(&result, next, label.clone())
                        })
                    })
                }
                (Operator::Or, _, Some([first, second, rest @ ..])) => {
                    interval::or(first, second, label.clone()).and_then(|start| {
                        rest.iter().try_fold(start, |result, next| {
                            interval::or(&result, next, label.clone())
                        })
                    })
                }
                (Operator::Shift { alpha }, [only], _) => {
                    return match_sequence!(
                        *only,
                        points => Ok(Sequence::from(time_point::shift(points, *alpha, label))),
                        timeline => interval::shift(timeline, *alpha, label)
                            .map(Sequence::from)
                            .map_err(EvaluationError::Operator)
                    );
                }
                (Operator::Transform { alpha, beta }, _, Some([only])) => {
                    interval::transform(only, *alpha, *beta, label)
                }
                _ => {
                    return Err(EvaluationError::NotImplemented {
                        operator: operator.clone(),
                        layer: self.name().to_owned(),
                        found: arguments
                            .iter()
                            .map(|argument| shape_of(argument))
                            .collect(),
                    })
                }
            };
        timeline
            .map(Sequence::from)
            .map_err(EvaluationError::Operator)
    }

    fn output(&self, mut value: Sequence, name: &str) -> Sequence {
        value.set_label(name);
        value
    }
}

impl Expression {
    /// The value of the expression over `sequences`, each leaf the label of
    /// one: compiled to a [`Graph`] of one output, evaluated, and labelled
    /// with the expression written out.
    ///
    /// The sequences are only read. [`SequenceBindings`] says what each
    /// operator does; [`StreamSystem::evaluate`] evaluates over the streams
    /// of a system.
    ///
    /// ```
    /// use chronoloom::expression::Expression;
    /// use chronoloom::primitives::TimePointEvent;
    /// use chronoloom::sequences::TimePointSequence;
    /// use chronoloom::Sequence;
    ///
    /// let p = Sequence::from(TimePointSequence::from_events("p", vec![TimePointEvent::new(5, 1.5)]));
    /// let earlier = Expression::leaf("p").shift(-3).evaluate([&p]).expect("p is a sequence");
    ///
    /// assert_eq!(earlier.label(), "shift(p, -3)");
    /// assert_eq!(earlier.as_time_point::<f64>().map(|points| points[0].timestamp()), Some(2));
    /// ```
    ///
    /// # Errors
    ///
    /// In this order: [`EvaluationError::DuplicateLabel`] when two sequences
    /// share a label, [`EvaluationError::UnknownLabel`] for the first leaf no
    /// sequence is labelled with, [`EvaluationError::Shape`] with every error
    /// of compiling, and [`EvaluationError::Operator`] when an operator
    /// refuses its input, such as a timeline with an open interval.
    ///
    /// [`StreamSystem::evaluate`]: crate::StreamSystem::evaluate
    pub fn evaluate<'a>(
        &self,
        sequences: impl IntoIterator<Item = &'a Sequence>,
    ) -> Result<Sequence, EvaluationError> {
        let bindings = SequenceBindings::new(sequences)?;
        if let Some(label) = self
            .leaves()
            .into_iter()
            .find(|label| bindings.get(label).is_none())
        {
            return Err(EvaluationError::UnknownLabel {
                label: label.to_owned(),
            });
        }
        let graph = Graph::compile([(self.to_string(), self.clone())], &bindings)
            .map_err(EvaluationError::Shape)?;
        let (_, value) = graph
            .evaluate(&bindings)?
            .pop()
            .expect("a graph of one output gives one value");
        Ok(value)
    }
}
