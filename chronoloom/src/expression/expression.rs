//! An expression: operators applied to named leaves.

use core::fmt;

use super::comparison::Constant;
use super::operator::Operator;
use super::properties::Causality;
use crate::primitives::{Timestamp, Value};

/// A tree of [`Operator`]s over named leaves: a pattern over time, evaluated
/// over any data that binds its names.
///
/// A leaf is a **name** ([`Expression::leaf`]); an inner node is an operator
/// applied to argument expressions. Everything is an operator: value (`=`,
/// `<`, `>`), set (`¬`, `∧`, `∨`), time (`shift`, `transform`) and shape
/// (`state_active_between`) today, more later, each with a signature, a
/// category and a causality (see [`Operator`]).
///
/// ```
/// use chronoloom::expression::{Causality, Expression, Shape};
///
/// let a = Expression::leaf("a");
/// let b = Expression::leaf("b");
/// let pattern = a.and(!b).transform(2, 5);
///
/// assert_eq!(pattern.to_string(), "transform(a ∧ ¬b, 2, 5)");
/// assert_eq!(pattern.leaves(), ["a", "b"]);
/// assert_eq!(pattern.causality(), Causality::PastOnly);
/// assert_eq!(pattern.shape(|_| Some(Shape::Intervals)), Ok(Shape::Intervals));
/// ```
///
/// # Patterns
///
/// Leaves are names, bound to data only when the expression is evaluated, so
/// an expression is a value of its own, independent of any data: a pattern
/// that can be kept, shown, compared and evaluated over any set of events or
/// sequences to see when it occurs. Asking and building are the same
/// expression evaluated the same way; they differ only in what is done with
/// the result, returned to read or kept under an output name. A yes or no
/// question is whether the result is empty.
///
/// # Evaluation
///
/// An expression runs at a [`Layer`](super::Layer), which binds its names,
/// by one of two engines, through one method, [`Expression::evaluate`],
/// given the bindings of either. The engine over events binds each name to
/// the events it stands for ([`EventBindings`](super::EventBindings)); the
/// engine over sequences reads each name as the label of a sequence
/// ([`SequenceBindings`](super::SequenceBindings), and
/// [`StreamSystem::evaluate`] over the streams of a system). Evaluating always
/// goes through a [`Graph`](super::Graph), which checks the tree against the
/// layer and lists every error first, every stream the layer does not know
/// included; both engines give the same intervals or points:
///
/// ```
/// use chronoloom::expression::{EventBindings, Expression, SequenceBindings};
/// use chronoloom::primitives::TimeIntervalEvent;
/// use chronoloom::sequences::TimeIntervalSequence;
/// use chronoloom::Sequence;
///
/// let pattern = Expression::leaf("a").and(!Expression::leaf("b")).shift(1);
/// let expected = [TimeIntervalEvent::span(1, 5)?, TimeIntervalEvent::span(7, 11)?];
///
/// // Over events: each name bound to a list of intervals.
/// let bindings = EventBindings::new()
///     .intervals("a", [TimeIntervalEvent::span(0, 10)?])
///     .intervals("b", [TimeIntervalEvent::span(4, 6)?]);
/// let events = pattern.evaluate(&bindings).expect("a and b are bound");
/// assert_eq!(events.as_intervals(), Some(&expected[..]));
///
/// // Over sequences: each name the label of a sequence.
/// let a = Sequence::from(TimeIntervalSequence::from_spans("a", vec![TimeIntervalEvent::span(0, 10)?]));
/// let b = Sequence::from(TimeIntervalSequence::from_spans("b", vec![TimeIntervalEvent::span(4, 6)?]));
/// let sequences = SequenceBindings::new([&a, &b]).expect("the labels differ");
/// let sequence = pattern.evaluate(&sequences).expect("a and b are sequences");
/// let intervals = sequence.as_time_interval().expect("the result is an interval sequence");
/// assert_eq!(intervals.as_slice(), expected);
/// assert_eq!(intervals.label(), "shift(a ∧ ¬b, 1)");
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// [`Expression::shape`] checks a tree against the [`Shape`](super::Shape)
/// of each leaf alone, with no layer, and lists every error.
///
/// # Notation
///
/// An expression prints in a written notation, stable, that a parser can
/// read back:
///
/// - `¬a`, `a ∧ b`, `a ∨ b`; `¬` binds tighter than `∧`, which binds tighter
///   than `∨`, and parentheses are written only where they are needed:
///   `(a ∨ b) ∧ c`, `¬(a ∧ b)`, `a ∨ b ∧ c`. An `∧` (or `∨`) of three or more
///   arguments is written `a ∧ b ∧ c`; an `∧` argument of an `∧` keeps its
///   parentheses, `(a ∧ b) ∧ c`, so the tree reads back as it was.
/// - `e = c`, `e < c`, `e > c`, the value operators: `X > 10.0`,
///   `motion = "start"`, `count < 3`, `flag = true`. They bind tighter than
///   `¬`, `∧` and `∨`, so `X > 5.0 ∧ X < 10.0` and `¬X > 5.0` (the complement
///   of `X > 5.0`); their argument is written without parentheses only when
///   it is a name or a call such as `shift(X, 2) > 1.0`, so `(a ∧ b) > 1.0`
///   and `(X > 1.0) > 2.0`. A float constant is always written as a float,
///   with a decimal point or an exponent (`10.0`, `-0.0`, `1e300`, `NaN`,
///   `inf`); a text constant is always in double quotes, escaped as a name is.
/// - `shift(e, alpha)` and `transform(e, alpha, beta)`, the offsets as
///   decimal integers: `shift(a ∨ b, -3)`.
/// - `state_active_between(start, end)`:
///   `state_active_between(motion = "start", motion = "end")`.
/// - A name that is a plain identifier (`[A-Za-z_][A-Za-z0-9_]*`) is written
///   as it is; any other name is written in double quotes, with `"` and `\`
///   escaped by a `\`: `"door open" ∧ "say \"hi\""`.
///
/// A node given a number of arguments its operator does not take (built with
/// [`Expression::apply`]) still prints, but does not read back.
///
/// # Building
///
/// [`Expression::and`] and [`Expression::or`] chained on an `∧` (or an `∨`)
/// add an argument to it, so `a.and(b).and(c)` is the one node `a ∧ b ∧ c`;
/// `!a` is the complement. [`Expression::apply`] builds any node as it is
/// given, checked only by [`Expression::shape`].
///
/// The comparisons beyond `=`, `<` and `>` are built from them and the set
/// operators, not operators of their own, so an expression shows what they
/// stand for: [`less_or_equal`](Expression::less_or_equal) (`X < c ∨ X = c`),
/// [`greater_or_equal`](Expression::greater_or_equal) (`X > c ∨ X = c`),
/// [`not_equals`](Expression::not_equals) (`X < c ∨ X > c`),
/// [`within`](Expression::within) (`(X > low ∨ X = low) ∧ X < high`) and
/// [`is_in`](Expression::is_in) (`X = a ∨ X = b ∨ …`).
///
/// # Saving
///
/// Behind the `serde` feature, an expression is saved as its tree, each leaf
/// `{"leaf": name}` and each node `{"apply": {"operator": .., "arguments":
/// [..]}}`, and reads back to the same tree, so it writes the same notation.
/// Behind the `json-schema` feature, `schemars` gives the JSON Schema of
/// that document, which another program can check a saved expression
/// against:
///
/// ```
/// # #[cfg(feature = "json-schema")]
/// # {
/// use chronoloom::expression::Expression;
///
/// let schema = serde_json::to_value(schemars::schema_for!(Expression)).unwrap();
/// assert_eq!(schema["title"], "Expression");
/// # }
/// ```
///
/// [`StreamSystem::evaluate`]: crate::StreamSystem::evaluate
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Expression {
    /// A name, bound to data when the expression is evaluated.
    Leaf(String),
    /// An operator applied to its arguments, in order.
    Apply {
        /// The operator of the node.
        operator: Operator,
        /// Its arguments, in order.
        arguments: Vec<Expression>,
    },
}

impl Expression {
    /// A leaf named `name`.
    pub fn leaf(name: impl Into<String>) -> Self {
        Self::Leaf(name.into())
    }

    /// `operator` applied to `arguments`, as they are given.
    pub fn apply(operator: Operator, arguments: Vec<Expression>) -> Self {
        Self::Apply {
            operator,
            arguments,
        }
    }

    /// The intersection of `self` and `other`, added to `self` when it is
    /// already an intersection.
    pub fn and(self, other: Expression) -> Self {
        self.chain(Operator::And, other)
    }

    /// The union of `self` and `other`, added to `self` when it is already a
    /// union.
    pub fn or(self, other: Expression) -> Self {
        self.chain(Operator::Or, other)
    }

    /// `self` moved by `alpha`.
    pub fn shift(self, alpha: Timestamp) -> Self {
        Self::apply(Operator::Shift { alpha }, vec![self])
    }

    /// `self`'s intervals, their starts moved by `alpha` and their ends by
    /// `beta`.
    pub fn transform(self, alpha: Timestamp, beta: Timestamp) -> Self {
        Self::apply(Operator::Transform { alpha, beta }, vec![self])
    }

    /// The state active from each point of `start` to the next point of
    /// `end`, as intervals: `state_active_between(start, end)` (see
    /// [`Operator`]).
    pub fn state_active_between(start: Expression, end: Expression) -> Self {
        Self::apply(Operator::StateActiveBetween, vec![start, end])
    }

    /// The points of `self` whose value equals `constant`.
    pub fn equals(self, constant: impl Into<Value>) -> Self {
        Self::apply(
            Operator::Equals {
                constant: constant.into(),
            },
            vec![self],
        )
    }

    /// The points of `self` whose value is below `constant`.
    pub fn less(self, constant: impl Into<Value>) -> Self {
        Self::apply(
            Operator::Less {
                constant: constant.into(),
            },
            vec![self],
        )
    }

    /// The points of `self` whose value is above `constant`.
    pub fn greater(self, constant: impl Into<Value>) -> Self {
        Self::apply(
            Operator::Greater {
                constant: constant.into(),
            },
            vec![self],
        )
    }

    /// The points of `self` whose value is below or equal to `constant`:
    /// `self < c ∨ self = c`, written `X < c ∨ X = c`.
    ///
    /// Built from the value operators and `∨`, with `self` written twice;
    /// a [`Graph`](super::Graph) reads a leaf once. A NaN point is kept by
    /// neither side.
    ///
    /// A point sequence holding two different values at one instant is
    /// refused ([`EvaluationError::SeveralValues`]), even when both values
    /// satisfy the comparison, because the builder expands to `∨` over the
    /// same leaf: `X` holding `6.0` and `8.0` at one instant gives
    /// `{6.0, 8.0}` there for `X.less_or_equal(8.0)`, where
    /// [`less`](Self::less) alone keeps both points. The same holds for
    /// [`greater_or_equal`](Self::greater_or_equal),
    /// [`not_equals`](Self::not_equals), [`within`](Self::within) (`∧` and
    /// `∨`) and [`is_in`](Self::is_in).
    ///
    /// [`EvaluationError::SeveralValues`]: super::EvaluationError::SeveralValues
    pub fn less_or_equal(self, constant: impl Into<Value>) -> Self {
        let constant = constant.into();
        self.clone()
            .less(constant.clone())
            .or(self.equals(constant))
    }

    /// The points of `self` whose value is above or equal to `constant`:
    /// `self > c ∨ self = c`, written `X > c ∨ X = c`.
    ///
    /// Built from the value operators and `∨`, with `self` written twice;
    /// a [`Graph`](super::Graph) reads a leaf once. A NaN point is kept by
    /// neither side.
    ///
    /// A point sequence holding two different values at one instant is
    /// refused, even when both values satisfy the comparison, because the
    /// builder expands to `∨` over the same leaf: see
    /// [`less_or_equal`](Self::less_or_equal).
    pub fn greater_or_equal(self, constant: impl Into<Value>) -> Self {
        let constant = constant.into();
        self.clone()
            .greater(constant.clone())
            .or(self.equals(constant))
    }

    /// The points of `self` whose value is not equal to `constant`:
    /// `self < c ∨ self > c`, written `X < c ∨ X > c`.
    ///
    /// Built from the value operators and `∨`, with `self` written twice;
    /// a [`Graph`](super::Graph) reads a leaf once. A NaN point is below and
    /// above nothing, so it is not kept: a NaN is not `≠` a constant either.
    ///
    /// A point sequence holding two different values at one instant is
    /// refused, even when both values satisfy the comparison, because the
    /// builder expands to `∨` over the same leaf: see
    /// [`less_or_equal`](Self::less_or_equal).
    pub fn not_equals(self, constant: impl Into<Value>) -> Self {
        let constant = constant.into();
        self.clone()
            .less(constant.clone())
            .or(self.greater(constant))
    }

    /// The points of `self` whose value is in `[low, high)`:
    /// `(self > low ∨ self = low) ∧ self < high`, written
    /// `(X > low ∨ X = low) ∧ X < high`.
    ///
    /// Built from the value operators, `∨` and `∧`, with `self` written three
    /// times; a [`Graph`](super::Graph) reads a leaf once. A NaN point is not
    /// kept, nor any point when `high ≤ low`.
    ///
    /// A point sequence holding two different values at one instant is
    /// refused, even when both values satisfy the comparison, because the
    /// builder expands to `∧` and `∨` over the same leaf: see
    /// [`less_or_equal`](Self::less_or_equal).
    pub fn within(self, low: impl Into<Value>, high: impl Into<Value>) -> Self {
        self.clone().greater_or_equal(low).and(self.less(high))
    }

    /// The points of `self` whose value equals one of `values`:
    /// `self = a ∨ self = b ∨ …`, written `X = a ∨ X = b ∨ …`; one value
    /// gives `X = a`. `None` when `values` is empty: a union of nothing is
    /// not an expression.
    ///
    /// Built from `=` and `∨`, with `self` written once per value; a
    /// [`Graph`](super::Graph) reads a leaf once. A NaN value keeps no point.
    ///
    /// A point sequence holding two different values at one instant is
    /// refused, even when both values satisfy the comparison, because the
    /// builder expands to `∨` over the same leaf (given two or more values):
    /// see [`less_or_equal`](Self::less_or_equal).
    pub fn is_in<V: Into<Value>>(self, values: impl IntoIterator<Item = V>) -> Option<Self> {
        let mut values = values.into_iter();
        let first = self.clone().equals(values.next()?);
        Some(values.fold(first, |union, value| union.or(self.clone().equals(value))))
    }

    /// The names the expression reads, in the order they first appear, each
    /// once.
    pub fn leaves(&self) -> Vec<&str> {
        let mut names = Vec::new();
        self.collect_leaves(&mut names);
        names
    }

    /// How far ahead of an instant the expression reads to decide it: the
    /// lookaheads add along each path from the root to a leaf, and the
    /// largest path wins. An upper bound: each operator counts a negative
    /// lookahead as zero (see [`Causality`]).
    pub fn causality(&self) -> Causality {
        match self {
            Self::Leaf(_) => Causality::PastOnly,
            Self::Apply {
                operator,
                arguments,
            } => {
                let below = arguments
                    .iter()
                    .map(Self::causality)
                    .fold(Causality::PastOnly, Causality::furthest);
                operator.causality().then(below)
            }
        }
    }

    fn chain(self, operator: Operator, other: Expression) -> Self {
        match self {
            Self::Apply {
                operator: existing,
                mut arguments,
            } if existing == operator => {
                arguments.push(other);
                Self::apply(existing, arguments)
            }
            first => Self::apply(operator, vec![first, other]),
        }
    }

    fn collect_leaves<'a>(&'a self, names: &mut Vec<&'a str>) {
        match self {
            Self::Leaf(name) => {
                if !names.contains(&name.as_str()) {
                    names.push(name);
                }
            }
            Self::Apply { arguments, .. } => {
                for argument in arguments {
                    argument.collect_leaves(names);
                }
            }
        }
    }

    /// How tightly the node binds in the notation: the higher, the tighter.
    fn precedence(&self) -> u8 {
        match self {
            Self::Leaf(_) => ATOM,
            Self::Apply { operator, .. } => match operator {
                Operator::Or => OR,
                Operator::And => AND,
                Operator::Not => NOT,
                Operator::Equals { .. } | Operator::Less { .. } | Operator::Greater { .. } => {
                    COMPARISON
                }
                Operator::Shift { .. }
                | Operator::Transform { .. }
                | Operator::StateActiveBetween => ATOM,
            },
        }
    }

    /// Writes `self` as an argument that needs more than `floor` to stand
    /// without parentheses.
    fn write_above(&self, f: &mut fmt::Formatter<'_>, floor: u8) -> fmt::Result {
        if self.precedence() > floor {
            write!(f, "{self}")
        } else {
            write!(f, "({self})")
        }
    }
}

const OR: u8 = 1;
const AND: u8 = 2;
const NOT: u8 = 3;
const COMPARISON: u8 = 4;
const ATOM: u8 = 5;

impl core::ops::Not for Expression {
    type Output = Expression;

    /// The complement of `self`.
    fn not(self) -> Expression {
        Expression::apply(Operator::Not, vec![self])
    }
}

impl fmt::Display for Expression {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Leaf(name) => write_name(f, name),
            Self::Apply {
                operator,
                arguments,
            } => match operator {
                Operator::Equals { .. } | Operator::Less { .. } | Operator::Greater { .. } => {
                    write_comparison(f, operator, arguments)
                }
                Operator::Not if arguments.len() == 1 => {
                    f.write_str("¬")?;
                    write_arguments(f, arguments, NOT - 1, "")
                }
                Operator::Not => {
                    f.write_str("¬(")?;
                    write_arguments(f, arguments, 0, ", ")?;
                    f.write_str(")")
                }
                Operator::And if arguments.len() > 1 => write_arguments(f, arguments, AND, " ∧ "),
                Operator::Or if arguments.len() > 1 => write_arguments(f, arguments, OR, " ∨ "),
                Operator::And | Operator::Or => {
                    f.write_str(if *operator == Operator::And {
                        "∧("
                    } else {
                        "∨("
                    })?;
                    write_arguments(f, arguments, 0, ", ")?;
                    f.write_str(")")
                }
                Operator::Shift { alpha } => {
                    f.write_str("shift(")?;
                    write_arguments(f, arguments, 0, ", ")?;
                    write!(f, ", {alpha})")
                }
                Operator::Transform { alpha, beta } => {
                    f.write_str("transform(")?;
                    write_arguments(f, arguments, 0, ", ")?;
                    write!(f, ", {alpha}, {beta})")
                }
                Operator::StateActiveBetween => {
                    f.write_str("state_active_between(")?;
                    write_arguments(f, arguments, 0, ", ")?;
                    f.write_str(")")
                }
            },
        }
    }
}

/// Writes a value operator over `arguments`: `X > 10.0`, or, given another
/// number of arguments than one, `>(a, b, 10.0)`.
fn write_comparison(
    f: &mut fmt::Formatter<'_>,
    operator: &Operator,
    arguments: &[Expression],
) -> fmt::Result {
    let Some((comparison, constant)) = operator.comparison() else {
        return Ok(());
    };
    if arguments.len() == 1 {
        write_arguments(f, arguments, COMPARISON, "")?;
        write!(f, " {} {}", comparison.symbol(), Constant(constant))
    } else {
        write!(f, "{}(", comparison.symbol())?;
        write_arguments(f, arguments, 0, ", ")?;
        if !arguments.is_empty() {
            f.write_str(", ")?;
        }
        write!(f, "{})", Constant(constant))
    }
}

fn write_arguments(
    f: &mut fmt::Formatter<'_>,
    arguments: &[Expression],
    floor: u8,
    separator: &str,
) -> fmt::Result {
    for (index, argument) in arguments.iter().enumerate() {
        if index > 0 {
            f.write_str(separator)?;
        }
        argument.write_above(f, floor)?;
    }
    Ok(())
}

fn write_name(f: &mut fmt::Formatter<'_>, name: &str) -> fmt::Result {
    let mut characters = name.chars();
    let plain = characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_');
    if plain {
        return f.write_str(name);
    }
    write_quoted(f, name)
}

/// Writes `text` in double quotes, `"` and `\` escaped by a `\`.
pub(crate) fn write_quoted(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    f.write_str("\"")?;
    for character in text.chars() {
        if character == '"' || character == '\\' {
            f.write_str("\\")?;
        }
        write!(f, "{character}")?;
    }
    f.write_str("\"")
}
