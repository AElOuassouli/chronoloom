//! The primitives engine: the layer over events, each name bound to a list of
//! intervals or of points.

use std::borrow::Cow;
use std::collections::BTreeMap;

use super::super::comparison;
use super::super::errors::EvaluationError;
use super::super::layer::Layer;
use super::super::operator::Operator;
use super::super::shape::Shape;
use crate::primitives::interval::operators as interval;
use crate::primitives::interval::spans::normalized_spans;
use crate::primitives::time_point::operators as time_point;
use crate::primitives::{
    DType, PointValue, TimeIntervalEvent, TimePointEvent, Value, ValueTypeError,
};

/// The value of a node over events: a normalized list of intervals, or of
/// points of one dtype.
///
/// - `Intervals`: sorted, disjoint, no two touching, without values; the
///   maximal intervals over which the node holds.
/// - `Points`: sorted by time, points at the same instant in the order they
///   were given, each value of `dtype`.
///
/// More shapes may come, so a `match` on an `EventList` outside the crate
/// needs a wildcard arm.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum EventList {
    /// Maximal intervals, normalized.
    Intervals(Vec<TimeIntervalEvent<()>>),
    /// Points sorted by time, each value of `dtype`.
    Points {
        /// The dtype of every value, known even when there is no point.
        dtype: DType,
        /// The points.
        points: Vec<TimePointEvent<Value>>,
    },
}

impl EventList {
    /// The shape of the list.
    #[must_use]
    pub const fn shape(&self) -> Shape {
        match self {
            Self::Intervals(_) => Shape::Intervals,
            Self::Points { dtype, .. } => Shape::Points(*dtype),
        }
    }

    /// The intervals, `None` for points.
    #[must_use]
    pub fn as_intervals(&self) -> Option<&[TimeIntervalEvent<()>]> {
        match self {
            Self::Intervals(intervals) => Some(intervals),
            Self::Points { .. } => None,
        }
    }

    /// The points, `None` for intervals.
    #[must_use]
    pub fn as_points(&self) -> Option<&[TimePointEvent<Value>]> {
        match self {
            Self::Points { points, .. } => Some(points),
            Self::Intervals(_) => None,
        }
    }
}

/// The layer of events: each name bound to a list of intervals or of points,
/// on which an [`Expression`] is evaluated by the operators on events of
/// [`primitives::interval::operators`] and
/// [`primitives::time_point::operators`].
///
/// A name is bound to intervals ([`intervals`](EventBindings::intervals): in
/// any order, overlapping or touching, their values dropped; they are kept
/// normalized) or to points of one dtype ([`points`](EventBindings::points),
/// typed, or [`point_values`](EventBindings::point_values), of a dtype that
/// every value is checked against), kept sorted by time. Binding a name
/// again replaces what it was bound to.
///
/// Every operator is implemented: `=`, `<` and `>` over points of the dtype
/// of their constant, `¬` and `transform` over intervals, `∧` and `∨` over
/// intervals and over points of one dtype, `shift` over intervals and points,
/// `state_active_between` over points of any two dtypes. Each value is an [`EventList`], normalized; operators are two-valued (an
/// instant is in the result or it is not), and `¬` complements over the
/// whole range, `[i64::MIN, i64::MAX)`. `∧` or `∨` over points that finds two
/// or more values at an instant of its result is
/// [`EvaluationError::SeveralValues`] at the first such instant, as
/// [`Operator`] says.
///
/// [`Expression::evaluate`] evaluates one expression; [`Graph`]
/// evaluates several at once, reading each leaf once.
///
/// ```
/// use chronoloom::expression::{EventBindings, Expression};
/// use chronoloom::primitives::{TimeIntervalEvent, TimePointEvent};
///
/// let bindings = EventBindings::new()
///     .intervals("door open", [TimeIntervalEvent::span(0, 10)?])
///     .points("temperature", [TimePointEvent::new(4, 21.5)]);
///
/// let later = Expression::leaf("temperature").shift(3).evaluate(&bindings);
/// let points = later.expect("the leaf is bound to points");
/// assert_eq!(points.as_points().map(|points| points[0].timestamp()), Some(7));
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// [`Expression`]: crate::expression::Expression
/// [`Expression::evaluate`]: crate::expression::Expression::evaluate
/// [`Graph`]: crate::expression::Graph
/// [`primitives::interval::operators`]: crate::primitives::interval::operators
/// [`primitives::time_point::operators`]: crate::primitives::time_point::operators
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EventBindings {
    bound: BTreeMap<String, EventList>,
}

impl EventBindings {
    /// Bindings of no name.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `name` bound to `intervals`, normalized, their values dropped.
    #[must_use]
    pub fn intervals<T>(
        mut self,
        name: impl Into<String>,
        intervals: impl IntoIterator<Item = TimeIntervalEvent<T>>,
    ) -> Self {
        let intervals: Vec<TimeIntervalEvent<T>> = intervals.into_iter().collect();
        self.bound.insert(
            name.into(),
            EventList::Intervals(normalized_spans(&intervals)),
        );
        self
    }

    /// `name` bound to `points`, of the dtype of `T`, sorted by time.
    #[must_use]
    pub fn points<T: PointValue + Into<Value>>(
        mut self,
        name: impl Into<String>,
        points: impl IntoIterator<Item = TimePointEvent<T>>,
    ) -> Self {
        let points = points
            .into_iter()
            .map(|point| point.map(Into::into))
            .collect();
        self.bound
            .insert(name.into(), sorted_points(T::DTYPE, points));
        self
    }

    /// `name` bound to `points`, every value of `dtype`, sorted by time.
    ///
    /// # Errors
    ///
    /// [`ValueTypeError`] for the first value of another dtype: a list mixing
    /// dtypes is refused.
    pub fn point_values(
        mut self,
        name: impl Into<String>,
        dtype: DType,
        points: impl IntoIterator<Item = TimePointEvent<Value>>,
    ) -> Result<Self, ValueTypeError> {
        let points: Vec<TimePointEvent<Value>> = points.into_iter().collect();
        if let Some(point) = points.iter().find(|point| point.value().dtype() != dtype) {
            return Err(ValueTypeError {
                expected: dtype,
                found: point.value().dtype(),
            });
        }
        self.bound.insert(name.into(), sorted_points(dtype, points));
        Ok(self)
    }

    /// What `name` is bound to, `None` when nothing is.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&EventList> {
        self.bound.get(name)
    }
}

/// `points` sorted by time, ties kept in their order, as a list of `dtype`.
fn sorted_points(dtype: DType, mut points: Vec<TimePointEvent<Value>>) -> EventList {
    // A stable sort, which is what keeps ties in their order.
    points.sort_by_key(TimePointEvent::timestamp);
    EventList::Points { dtype, points }
}

impl Layer for EventBindings {
    type Value = EventList;

    fn name(&self) -> &str {
        "events"
    }

    fn leaf_shape(&self, name: &str) -> Option<Shape> {
        self.bound.get(name).map(EventList::shape)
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

    fn read(&self, name: &str) -> Result<Cow<'_, EventList>, EvaluationError> {
        self.bound
            .get(name)
            .map(Cow::Borrowed)
            .ok_or_else(|| EvaluationError::UnknownStream {
                name: name.to_owned(),
            })
    }

    fn apply(
        &self,
        operator: &Operator,
        arguments: &[&EventList],
    ) -> Result<EventList, EvaluationError> {
        let not_implemented = || EvaluationError::NotImplemented {
            operator: operator.clone(),
            layer: self.name().to_owned(),
            found: arguments.iter().map(|argument| argument.shape()).collect(),
        };
        let intervals: Option<Vec<&[TimeIntervalEvent<()>]>> = arguments
            .iter()
            .map(|argument| argument.as_intervals())
            .collect();
        if let (Some((comparison, constant)), [EventList::Points { dtype, points }]) =
            (operator.comparison(), arguments)
        {
            if *dtype != constant.dtype() {
                return Err(not_implemented());
            }
            return Ok(EventList::Points {
                dtype: *dtype,
                points: comparison::filter(points, |value| {
                    comparison.holds_for_values(value, constant)
                }),
            });
        }
        match (operator, arguments, intervals.as_deref()) {
            (Operator::Not, _, Some([only])) => Ok(EventList::Intervals(interval::not(only))),
            (Operator::And, _, Some([first, second, rest @ ..])) => Ok(EventList::Intervals(
                rest.iter()
                    .fold(interval::and(first, second), |result, next| {
                        interval::and(&result, next)
                    }),
            )),
            (Operator::Or, _, Some([first, second, rest @ ..])) => Ok(EventList::Intervals(
                rest.iter()
                    .fold(interval::or(first, second), |result, next| {
                        interval::or(&result, next)
                    }),
            )),
            (Operator::Shift { alpha }, _, Some([only])) => {
                Ok(EventList::Intervals(interval::shift(only, *alpha)))
            }
            (Operator::Shift { alpha }, [EventList::Points { dtype, points }], _) => {
                Ok(EventList::Points {
                    dtype: *dtype,
                    points: time_point::shift(points, *alpha),
                })
            }
            (Operator::Transform { alpha, beta }, _, Some([only])) => Ok(EventList::Intervals(
                interval::transform(only, *alpha, *beta),
            )),
            (
                Operator::StateActiveBetween,
                [EventList::Points { points: start, .. }, EventList::Points { points: end, .. }],
                _,
            ) => Ok(EventList::Intervals(time_point::state_active_between(
                start, end,
            ))),
            (Operator::And | Operator::Or, [EventList::Points { dtype, .. }, ..], None) => {
                let points: Option<Vec<&[TimePointEvent<Value>]>> = arguments
                    .iter()
                    .map(|argument| match argument {
                        EventList::Points {
                            dtype: other,
                            points,
                        } if other == dtype => Some(points.as_slice()),
                        _ => None,
                    })
                    .collect();
                let points = points.ok_or_else(not_implemented)?;
                let combined = if *operator == Operator::And {
                    time_point::and(&points)
                } else {
                    time_point::or(&points)
                };
                Ok(EventList::Points {
                    dtype: *dtype,
                    points: combined.map_err(|error| EvaluationError::SeveralValues {
                        operator: operator.clone(),
                        timestamp: error.timestamp,
                    })?,
                })
            }
            _ => Err(not_implemented()),
        }
    }
}
