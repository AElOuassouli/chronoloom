//! The sequences engine: the layer over a collection of sequences, each leaf
//! the label of one.

use std::borrow::Cow;
use std::collections::BTreeMap;

use super::super::comparison::{self, Comparison};
use super::super::errors::EvaluationError;
use super::super::layer::Layer;
use super::super::operator::Operator;
use super::super::shape::Shape;
use crate::primitives::time_point::operators::{SameValue, SeveralValuesError};
use crate::primitives::{PointValue, Value};
use crate::sequences::interval::operators as interval;
use crate::sequences::time_point::operators as time_point;
use crate::sequences::{
    match_sequence, ObservationTime, OperatorError, Sequence, TimeIntervalSequence,
    TimePointSequence,
};

/// The layer of sequences: a collection of [`Sequence`]s, each leaf of an
/// [`Expression`] the label of one, evaluated by the operators on sequences
/// of [`sequences::interval::operators`] and
/// [`sequences::time_point::operators`].
///
/// The sequences are borrowed, never changed or copied to be read. A leaf's
/// shape is [`Shape::Intervals`] for an interval sequence and [`Shape::Points`] of its
/// dtype for a point sequence. Each value is a [`Sequence`]: the operators are
/// two-valued and ignore the observation time, and their result is a new
/// sequence observed over [`ObservationTime::everything`], nothing in it
/// unknown, with no unit, as the `operators` modules say.
///
/// Every operator is implemented: `=`, `<` and `>` over point sequences of
/// the dtype of their constant, `¬` and `transform` over interval sequences,
/// `∧` and `∨` over interval sequences and over point sequences of one dtype,
/// `shift` over interval sequences and point sequences, `state_active_between`
/// over point sequences of any two dtypes, giving a closed interval sequence.
/// `∧` or `∨` over point
/// sequences that finds two or more values at an instant of its result is
/// [`EvaluationError::SeveralValues`] at the first such instant, as
/// [`Operator`] says.
/// An interval sequence with an open interval is not supported by the operators yet: an operator given
/// one gives [`EvaluationError::Operator`] holding
/// [`OperatorError::OpenInterval`] with its label. A leaf only read is
/// returned as it is, open or not.
///
/// # Labels
///
/// Labels are unique in the collection ([`EvaluationError::DuplicateLabel`]
/// otherwise). [`Expression::evaluate`] labels its result with the expression
/// written out; [`Graph::evaluate`] labels each output with its output name, a
/// leaf given as an output included. The sequences inside a graph are labelled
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
/// .expect("a and b are interval sequences");
/// let outputs = graph.evaluate(&bindings).expect("a and b are closed");
/// let outside = outputs[0].1.as_time_interval().expect("the result is an interval sequence");
/// assert_eq!(outside.label(), "outside");
/// assert_eq!(outside.len(), 2);
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// [`Expression`]: crate::expression::Expression
/// [`ObservationTime::everything`]: crate::sequences::ObservationTime::everything
/// [`Expression::evaluate`]: crate::expression::Expression::evaluate
/// [`Graph::evaluate`]: crate::expression::Graph::evaluate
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

/// The shape of `sequence`: intervals for an interval sequence, points of its dtype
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
        match operator {
            Operator::Equals { constant }
            | Operator::Less { constant }
            | Operator::Greater { constant } => arguments == [Shape::Points(constant.dtype())],
            Operator::Not
            | Operator::And
            | Operator::Or
            | Operator::Shift { .. }
            | Operator::Transform { .. }
            | Operator::StateActiveBetween => true,
        }
    }

    fn read(&self, name: &str) -> Result<Cow<'_, Sequence>, EvaluationError> {
        self.bound
            .get(name)
            .map(|sequence| Cow::Borrowed(*sequence))
            .ok_or_else(|| EvaluationError::UnknownStream {
                name: name.to_owned(),
            })
    }

    fn apply(
        &self,
        operator: &Operator,
        arguments: &[&Sequence],
    ) -> Result<Sequence, EvaluationError> {
        let label = operator.label();
        let not_implemented = || EvaluationError::NotImplemented {
            operator: operator.clone(),
            layer: self.name().to_owned(),
            found: arguments
                .iter()
                .map(|argument| shape_of(argument))
                .collect(),
        };
        if let (Some((comparison, constant)), [only]) = (operator.comparison(), arguments) {
            return match_sequence!(
                *only,
                points => filtered(points, comparison, constant, label).ok_or_else(not_implemented),
                _interval_sequence => Err(not_implemented())
            );
        }
        let interval_sequences: Option<Vec<&TimeIntervalSequence>> = arguments
            .iter()
            .map(|argument| argument.as_time_interval())
            .collect();
        let interval_sequence: Result<TimeIntervalSequence, OperatorError> = match (
            operator,
            arguments,
            interval_sequences.as_deref(),
        ) {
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
                    interval_sequence => interval::shift(interval_sequence, *alpha, label)
                        .map(Sequence::from)
                        .map_err(EvaluationError::Operator)
                );
            }
            (Operator::Transform { alpha, beta }, _, Some([only])) => {
                interval::transform(only, *alpha, *beta, label)
            }
            (Operator::StateActiveBetween, [start, end], _) => {
                return match_sequence!(
                    *start,
                    start => match_sequence!(
                        *end,
                        end => Ok(Sequence::from(time_point::state_active_between(start, end, label))),
                        _interval_sequence => Err(not_implemented())
                    ),
                    _interval_sequence => Err(not_implemented())
                );
            }
            (Operator::And | Operator::Or, [first, rest @ ..], None) => {
                return match_sequence!(
                    *first,
                    points => combined(operator, points, rest, label)
                        .ok_or_else(not_implemented)?
                        .map_err(|error| EvaluationError::SeveralValues {
                            operator: operator.clone(),
                            timestamp: error.timestamp,
                        }),
                    _interval_sequence => Err(not_implemented())
                );
            }
            _ => return Err(not_implemented()),
        };
        interval_sequence
            .map(Sequence::from)
            .map_err(EvaluationError::Operator)
    }

    fn output(&self, mut value: Sequence, name: &str) -> Sequence {
        value.set_label(name);
        value
    }
}

/// `operator`, `∧` or `∨`, over `first` and `rest`, as a sequence of
/// `label`, or the [`SeveralValuesError`] at the first instant of the result
/// where two or more values are present; `None` when an argument of `rest` is
/// not a point sequence of the dtype of `first`, or for another operator.
fn combined<T: PointValue + SameValue>(
    operator: &Operator,
    first: &TimePointSequence<T>,
    rest: &[&Sequence],
    label: String,
) -> Option<Result<Sequence, SeveralValuesError>> {
    let rest: Option<Vec<&TimePointSequence<T>>> = rest
        .iter()
        .map(|argument| argument.as_time_point::<T>())
        .collect();
    let mut sequences = vec![first];
    sequences.extend(rest?);
    let result = match operator {
        Operator::And => time_point::and(&sequences, label),
        Operator::Or => time_point::or(&sequences, label),
        _ => return None,
    };
    Some(result.map(Sequence::from))
}

/// The points of `sequence` whose value satisfies `comparison` with
/// `constant`, values and order kept, as a sequence of `label` observed over
/// [`ObservationTime::everything`] with no unit; `None` when `constant` is of
/// another dtype than the points.
fn filtered<T>(
    sequence: &TimePointSequence<T>,
    comparison: Comparison,
    constant: &Value,
    label: String,
) -> Option<Sequence>
where
    T: PointValue + PartialOrd + TryFrom<Value>,
{
    let constant = T::try_from(constant.clone()).ok()?;
    let points = comparison::filter(sequence.as_slice(), |value| {
        comparison.holds(value, &constant)
    });
    let mut result = TimePointSequence::from_events(label, points);
    // Widened, not set: a point at `i64::MAX` is kept.
    result.widen_observation_time(ObservationTime::everything());
    Some(Sequence::from(result))
}
