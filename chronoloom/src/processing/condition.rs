//! What a single point must satisfy, and the pattern that says which points.

use core::any::{self, Any};
use core::fmt;

use crate::primitives::Timestamp;
use crate::sequences::TimePointSequence;
use crate::sequences::{PointValue, Sequence};
use crate::stream_system::StreamId;

/// What a point's value must satisfy, as data over the value type `T`.
///
/// A condition is a tree: the leaves compare the value with constants, and
/// `And`, `Or` and `Not` combine conditions. It is plain data, so it can be
/// compared, cloned, printed and, later, stored, and [`matches`] is the one
/// place that gives it meaning.
///
/// `Within { low, high }` is half-open, `low <= value < high`, like a span.
/// The ordering conditions (`Less`, `LessOrEqual`, `Greater`, `GreaterOrEqual`
/// and `Within`) need `T: PartialOrd`, and a value that does not compare with
/// the constant, such as a NaN, matches none of them. `Equals`, `NotEquals`
/// and `In` use `==` and `!=`, so for a NaN `Equals` and `In` do not match and
/// `NotEquals` does. An empty `And` matches every value and an empty `Or`
/// matches none.
///
/// [`Display`] writes the condition in the notation the documentation uses,
/// about a subject called `value`: `value > 5`, `5 <= value < 10`,
/// `value = "start"`. A [`Pattern`] writes the same about the stream it reads.
///
/// ```
/// use chronoloom::Condition;
///
/// let moderate = Condition::And(vec![Condition::GreaterOrEqual(5), Condition::Less(10)]);
/// assert!(moderate.matches(&5) && !moderate.matches(&10));
/// assert_eq!(moderate.to_string(), "value >= 5 ∧ value < 10");
///
/// let range = Condition::Within { low: 5, high: 10 };
/// assert!(range.matches(&9) && !range.matches(&10));
/// assert_eq!(range.to_string(), "5 <= value < 10");
/// ```
///
/// [`Display`]: core::fmt::Display
/// [`matches`]: Condition::matches
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Condition<T> {
    /// Every value.
    Any,
    /// A value equal to the constant.
    Equals(T),
    /// A value not equal to the constant.
    NotEquals(T),
    /// A value below the constant.
    Less(T),
    /// A value at or below the constant.
    LessOrEqual(T),
    /// A value above the constant.
    Greater(T),
    /// A value at or above the constant.
    GreaterOrEqual(T),
    /// A value from `low` up to, and excluding, `high`.
    Within {
        /// The lowest value that matches.
        low: T,
        /// The first value above the range, which does not match.
        high: T,
    },
    /// A value equal to one of the constants.
    In(Vec<T>),
    /// A value that satisfies every condition.
    And(Vec<Condition<T>>),
    /// A value that satisfies at least one condition.
    Or(Vec<Condition<T>>),
    /// A value that does not satisfy the condition.
    Not(Box<Condition<T>>),
}

#[cfg(feature = "serde")]
impl<T> Condition<T> {
    /// The same condition, each constant passed through `f`.
    pub(crate) fn map_values<U>(self, f: &impl Fn(T) -> U) -> Condition<U> {
        let map_all = |conditions: Vec<Self>| {
            conditions
                .into_iter()
                .map(|condition| condition.map_values(f))
                .collect()
        };
        match self {
            Self::Any => Condition::Any,
            Self::Equals(constant) => Condition::Equals(f(constant)),
            Self::NotEquals(constant) => Condition::NotEquals(f(constant)),
            Self::Less(constant) => Condition::Less(f(constant)),
            Self::LessOrEqual(constant) => Condition::LessOrEqual(f(constant)),
            Self::Greater(constant) => Condition::Greater(f(constant)),
            Self::GreaterOrEqual(constant) => Condition::GreaterOrEqual(f(constant)),
            Self::Within { low, high } => Condition::Within {
                low: f(low),
                high: f(high),
            },
            Self::In(constants) => Condition::In(constants.into_iter().map(f).collect()),
            Self::And(conditions) => Condition::And(map_all(conditions)),
            Self::Or(conditions) => Condition::Or(map_all(conditions)),
            Self::Not(condition) => Condition::Not(Box::new(condition.map_values(f))),
        }
    }

    /// The same condition over borrowed constants, each passed through `f`.
    pub(crate) fn map_value_refs<'a, U>(&'a self, f: &impl Fn(&'a T) -> U) -> Condition<U> {
        let map_all = |conditions: &'a [Self]| {
            conditions
                .iter()
                .map(|condition| condition.map_value_refs(f))
                .collect()
        };
        match self {
            Self::Any => Condition::Any,
            Self::Equals(constant) => Condition::Equals(f(constant)),
            Self::NotEquals(constant) => Condition::NotEquals(f(constant)),
            Self::Less(constant) => Condition::Less(f(constant)),
            Self::LessOrEqual(constant) => Condition::LessOrEqual(f(constant)),
            Self::Greater(constant) => Condition::Greater(f(constant)),
            Self::GreaterOrEqual(constant) => Condition::GreaterOrEqual(f(constant)),
            Self::Within { low, high } => Condition::Within {
                low: f(low),
                high: f(high),
            },
            Self::In(constants) => Condition::In(constants.iter().map(f).collect()),
            Self::And(conditions) => Condition::And(map_all(conditions)),
            Self::Or(conditions) => Condition::Or(map_all(conditions)),
            Self::Not(condition) => Condition::Not(Box::new(condition.map_value_refs(f))),
        }
    }
}

impl<T: PartialOrd> Condition<T> {
    /// Whether `value` satisfies the condition.
    #[must_use]
    pub fn matches(&self, value: &T) -> bool {
        match self {
            Self::Any => true,
            Self::Equals(constant) => value == constant,
            Self::NotEquals(constant) => value != constant,
            Self::Less(constant) => value < constant,
            Self::LessOrEqual(constant) => value <= constant,
            Self::Greater(constant) => value > constant,
            Self::GreaterOrEqual(constant) => value >= constant,
            Self::Within { low, high } => value >= low && value < high,
            Self::In(constants) => constants.contains(value),
            Self::And(conditions) => conditions.iter().all(|condition| condition.matches(value)),
            Self::Or(conditions) => conditions.iter().any(|condition| condition.matches(value)),
            Self::Not(condition) => !condition.matches(value),
        }
    }
}

impl<T: fmt::Debug> Condition<T> {
    /// Write the condition about `subject`.
    fn write(&self, subject: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Any => write!(f, "any {subject}"),
            Self::Equals(constant) => write!(f, "{subject} = {constant:?}"),
            Self::NotEquals(constant) => write!(f, "{subject} != {constant:?}"),
            Self::Less(constant) => write!(f, "{subject} < {constant:?}"),
            Self::LessOrEqual(constant) => write!(f, "{subject} <= {constant:?}"),
            Self::Greater(constant) => write!(f, "{subject} > {constant:?}"),
            Self::GreaterOrEqual(constant) => write!(f, "{subject} >= {constant:?}"),
            Self::Within { low, high } => write!(f, "{low:?} <= {subject} < {high:?}"),
            Self::In(constants) => {
                write!(f, "{subject} in {{")?;
                for (index, constant) in constants.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{constant:?}")?;
                }
                f.write_str("}")
            }
            Self::And(conditions) => Self::write_all(conditions, "∧", "⊤", subject, f),
            Self::Or(conditions) => Self::write_all(conditions, "∨", "⊥", subject, f),
            Self::Not(condition) => {
                f.write_str("¬(")?;
                condition.write(subject, f)?;
                f.write_str(")")
            }
        }
    }

    /// Write `conditions` joined by `symbol`, grouping the nested ones.
    fn write_all(
        conditions: &[Self],
        symbol: &str,
        empty: &str,
        subject: &str,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        if conditions.is_empty() {
            return f.write_str(empty);
        }

        for (index, condition) in conditions.iter().enumerate() {
            if index > 0 {
                write!(f, " {symbol} ")?;
            }
            if matches!(condition, Self::And(_) | Self::Or(_)) {
                f.write_str("(")?;
                condition.write(subject, f)?;
                f.write_str(")")?;
            } else {
                condition.write(subject, f)?;
            }
        }

        Ok(())
    }
}

impl<T: fmt::Debug> fmt::Display for Condition<T> {
    /// The condition about a subject called `value`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write("value", f)
    }
}

/// A condition with its value type erased, so patterns over different value
/// types can sit in one formula. Private: [`Pattern`] is the public face.
pub(crate) trait ErasedCondition: fmt::Debug + Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn clone_box(&self) -> Box<dyn ErasedCondition>;
    /// Equal when `other` is over the same value type and an equal condition.
    fn equals(&self, other: &dyn ErasedCondition) -> bool;
    fn write(&self, subject: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result;
    fn value_type_name(&self) -> &'static str;
    /// The timestamp of each point of `points` in order, with whether its value
    /// matches; `None` when `points` is a timeline or its points carry another
    /// value type.
    fn marks(&self, points: &Sequence) -> Option<Vec<(Timestamp, bool)>>;
    /// The matching points of `points`, values kept; `None` when the points
    /// carry another value type.
    fn matching(&self, points: &Sequence) -> Option<Sequence>;
}

impl<T: PointValue + PartialOrd> ErasedCondition for Condition<T> {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn clone_box(&self) -> Box<dyn ErasedCondition> {
        Box::new(self.clone())
    }

    fn equals(&self, other: &dyn ErasedCondition) -> bool {
        other
            .as_any()
            .downcast_ref::<Self>()
            .is_some_and(|other| self == other)
    }

    fn write(&self, subject: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Self::write(self, subject, f)
    }

    fn value_type_name(&self) -> &'static str {
        any::type_name::<T>()
    }

    fn marks(&self, points: &Sequence) -> Option<Vec<(Timestamp, bool)>> {
        marks_with(points, |value| self.matches(value))
    }

    fn matching(&self, points: &Sequence) -> Option<Sequence> {
        matching_with(points, |value| self.matches(value))
    }
}

/// The timestamp of each point of `points`, with whether `accepts` holds for
/// its value; `None` when the points carry another value type than `T`.
fn marks_with<T: PointValue>(
    points: &Sequence,
    accepts: impl Fn(&T) -> bool,
) -> Option<Vec<(Timestamp, bool)>> {
    let typed = points.as_time_point::<T>()?;

    Some(
        typed
            .iter()
            .map(|event| (event.timestamp(), accepts(event.value())))
            .collect(),
    )
}

/// The points of `points` whose value `accepts`, values, extent and unit kept;
/// `None` when the points carry another value type than `T`.
fn matching_with<T: PointValue>(
    points: &Sequence,
    accepts: impl Fn(&T) -> bool,
) -> Option<Sequence> {
    let typed = points.as_time_point::<T>()?;
    let events = typed
        .iter()
        .filter(|event| accepts(event.value()))
        .cloned()
        .collect();

    let mut matching =
        TimePointSequence::from_parts(typed.label().to_owned(), events, typed.observed().clone());
    matching.set_unit(typed.unit());
    Some(matching.into())
}

/// Which points a formula reads: those of `stream` whose value
/// satisfies a [`Condition`].
///
/// The condition is over the value type of the stream it reads, and each
/// pattern is typed by its own stream: a formula may read `f64` samples
/// through one pattern and `String` events through another. The value type is
/// erased inside the pattern, as the dtype of a [`Sequence`] is known only
/// at run time, and checked against the stream when the formula is evaluated,
/// where a mismatch is [`ProcessError::ValueTypeMismatch`], never a silent
/// "no match". A pattern keeps `Debug`, `Clone` and `PartialEq` (patterns over
/// different value types are never equal), and [`Display`] writes the
/// condition about the stream: `motion = "start"`, `5 <= count < 10`.
///
/// ```
/// use chronoloom::{Condition, Pattern};
///
/// let busy = Pattern::new("count", Condition::<i64>::Greater(5));
/// assert_eq!(busy.to_string(), "count > 5");
/// assert_eq!(busy, Pattern::new("count", Condition::Greater(5_i64)));
/// assert_ne!(busy, Pattern::new("count", Condition::Greater(5.0_f64)));
/// ```
///
/// [`Display`]: core::fmt::Display
/// [`ProcessError::ValueTypeMismatch`]: super::ProcessError::ValueTypeMismatch
pub struct Pattern {
    pub(crate) stream: StreamId,
    pub(crate) condition: Box<dyn ErasedCondition>,
}

impl Pattern {
    /// The points of `stream` whose value satisfies `condition`.
    #[must_use]
    pub fn new<T: PointValue + PartialOrd>(
        stream: impl Into<StreamId>,
        condition: Condition<T>,
    ) -> Self {
        Self {
            stream: stream.into(),
            condition: Box::new(condition),
        }
    }

    /// The id of the stream the pattern reads.
    #[must_use]
    pub const fn stream(&self) -> &StreamId {
        &self.stream
    }

    /// The name of the value type the condition is over, as
    /// [`core::any::type_name`] spells it; meant for messages.
    #[must_use]
    pub fn value_type_name(&self) -> &'static str {
        self.condition.value_type_name()
    }
}

impl Clone for Pattern {
    fn clone(&self) -> Self {
        Self {
            stream: self.stream.clone(),
            condition: self.condition.clone_box(),
        }
    }
}

impl fmt::Debug for Pattern {
    /// The typed condition's own `Debug`, as though it had never been erased.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pattern")
            .field("stream", &self.stream)
            .field("condition", &self.condition)
            .finish()
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        self.stream == other.stream && self.condition.equals(&*other.condition)
    }
}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.condition.write(self.stream.as_str(), f)
    }
}
