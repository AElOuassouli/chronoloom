//! The operators an expression is built from, and what each declares.

use core::hash::{Hash, Hasher};

use super::comparison::{hash_constant, same_constant, Comparison, Constant};
use super::errors::ShapeError;
use super::expression::Expression;
use super::properties::{Category, Causality};
use super::shape::Shape;
use crate::primitives::{Timestamp, Value};

/// An operator of an [`Expression`]: what one of its inner nodes does to its
/// arguments.
///
/// Every operator declares its [signature](Operator::signature) (the shapes
/// of its arguments to the shape of its result), its [`Category`] and its
/// [`Causality`]:
///
/// | Operator | Arguments | Signature | Category | Causality |
/// |---|---|---|---|---|
/// | `Equals { constant }` | one | points of the dtype of `constant` → the same | value | past only |
/// | `Less { constant }` | one | points of the dtype of `constant` → the same | value | past only |
/// | `Greater { constant }` | one | points of the dtype of `constant` → the same | value | past only |
/// | `Not` | one | intervals → intervals | set | past only |
/// | `And` | two or more | intervals, … → intervals; points of a dtype, … → the same | set | past only |
/// | `Or` | two or more | intervals, … → intervals; points of a dtype, … → the same | set | past only |
/// | `Shift { alpha }` | one | points of a dtype → the same, intervals → intervals | time | `-alpha` ahead when `alpha < 0` |
/// | `Transform { alpha, beta }` | one | intervals → intervals | time | `-min(alpha, beta)` ahead when positive |
/// | `StateActiveBetween` | two | points of a dtype, points of a dtype → intervals | shape | unbounded future |
///
/// `Equals`, `Less` and `Greater` are the **value operators**: each keeps the
/// points whose value is equal to, below or above its constant, values and
/// order kept, so `X > 10.0` gives the points of `X` above 10. Values compare
/// by the natural ordering of their dtype: `false < true`, integers and floats
/// by their numeric order, text by Unicode code point (not a collation, so
/// `"Z" < "a"`); a NaN is never `=`, `<` or `>` anything, so a NaN point
/// passes none of them, and a NaN constant keeps no point. Every sample is
/// kept, equal duplicates at one instant included. The signature takes points of any dtype, but a layer implements a
/// value operator only over points of the dtype of its constant: `X > 30` over
/// points of floats is [`ShapeError::NotImplemented`] when a
/// [`Graph`](super::Graph) is compiled (comparing an integer with a float is
/// not implemented).
///
/// Operators compare and hash as data: a float constant by its bits, so two
/// operators with a NaN constant of the same bits are equal, and `0.0` and
/// `-0.0` are two constants. Behind the `serde` feature, a constant is saved
/// as a [`Value`] is, `{"greater": {"constant": {"float": 30.0}}}`; a float
/// constant that is not finite writes as `null` and does not load back.
///
/// `Not`, `And` and `Or` are the **set operators**. They read a sequence as
/// an attribute present or absent at each instant: `A ∧ B` is present where
/// both are, `A ∨ B` where either is, `¬A` where `A` is not, and the value
/// there is the set of the values present. Over intervals that set is always
/// `{true}`: `Not` is the complement, `And` the intersection and `Or` the
/// union of their arguments, and the intervals of a result are coalesced, in
/// the temporal-database sense (Böhlen, Snodgrass and Soo, 1996): overlapping
/// and touching intervals merge into maximal ones.
///
/// Over points, all of one dtype (points of two dtypes, or points beside
/// intervals, are [`ShapeError::WrongShape`]), `And` gives a point at each
/// instant where every argument has at least one, `Or` where any argument
/// has one, sorted by time. Two values are the same when equal, a float
/// compared by its bits, so a NaN sample is the same as itself. A result
/// point carries one value, so the set of values at an instant must be a
/// single value: where it holds two or more (two sequences differing at a
/// shared instant, `shift(X, 1) ∧ X`, a sequence holding `3` and `7` at one
/// instant), evaluation fails with
/// [`EvaluationError::SeveralValues`](super::EvaluationError::SeveralValues)
/// for the operator at the first such instant, rather than drop a value;
/// points holding a set of values are not implemented. `Not` takes intervals
/// only: the instants where a point sequence is absent are not a point
/// sequence. `Shift { alpha }` moves
/// everything by `alpha`: a point at `t` to `t + alpha`, an interval `[s, e)`
/// to `[s + alpha, e + alpha)`. `Transform { alpha, beta }` moves the two ends
/// of each maximal interval by different offsets, `[s, e)` to
/// `[s + alpha, e + beta)`, and drops an interval whose bounds cross; a point
/// has one instant, so it takes intervals only.
///
/// Instant by instant, over integer ticks: for `alpha ≤ beta`, `transform(p,
/// alpha, beta)` holds at `t` when some instant of `[t − beta, t − alpha]`
/// holds in `p` (a dilation); for `alpha > beta`, when every instant of
/// `[t − alpha, t − beta]` does (an erosion). It is the bounded temporal
/// operator of signal temporal logic (Maler and Ničković, FORMATS 2004): with
/// `0 ≤ a ≤ b`, `transform(p, −b, −a)` is "eventually within `[a, b]`" and
/// `transform(p, a, b)` "once within `[a, b]`"; with `a < b`,
/// `transform(p, −a, −b)` is "always within `[a, b]`" and `transform(p, b, a)`
/// "historically within `[a, b]`".
///
/// `StateActiveBetween` is the first **shape operator**: it turns two point
/// sequences, `start` and `end`, of any dtypes, possibly different, into the
/// interval sequence active from a start to the next end, written
/// `state_active_between(start, end)`. Reading one sequence twice is the
/// typical use: `state_active_between(motion = "start", motion = "end")`.
/// The two point lists are walked one instant at a time. A start opens a span
/// when none is open; an end closes the open one, giving `[from, t)`, or
/// `[t, t + 1)` when it closes at the instant the span opened. Starts while a
/// span is open and ends while none is are ignored, and values are never read.
/// At an instant holding both, the start is read first when no span is open,
/// giving `[t, t + 1)`, and the end first when one is: `[from, t)` closes and
/// a span reopens at `t`, so starts `{1, 4}` and ends `{4, 8}` give `[1, 8)`.
/// The result is a set of instants, so episode boundaries are not kept:
/// `[4, 5)` and `[5, 7)` merge into `[4, 7)`. A span still open after the
/// last point is dropped (open intervals are not produced), and a start at
/// `i64::MAX` covers no instant, so it opens nothing. So
/// `state_active_between(X, X)` is `[t, t + 1)` at each instant of `X`.
/// Whether an instant is in the result depends on an end arbitrarily later,
/// hence an unbounded future.
///
/// The ends of the range are the exception to these moves. An interval bound
/// at `i64::MIN` or `i64::MAX` means "without end" and stays where it is;
/// any other bound saturates, so a finite bound moved past an end becomes
/// "without end". A point at an end moves like any other, with a saturating
/// add.
///
/// The set is closed: an operator is data, compared and saved like any value,
/// and users do not add their own. More operators will come, so a `match` on
/// one outside the crate needs a wildcard arm. Some will be **derived**
/// operators (the Allen relations, holding for a minimum duration…): they keep
/// their name in an expression, so it shows what was written, and
/// [expand](Operator::expand) into other operators before evaluation. None
/// exists yet.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Operator {
    /// The points of one argument whose value equals `constant`.
    Equals {
        /// The value a point must equal; a float compares by its bits in
        /// `==` between operators.
        constant: Value,
    },
    /// The points of one argument whose value is below `constant`.
    Less {
        /// The value a point must be below.
        constant: Value,
    },
    /// The points of one argument whose value is above `constant`.
    Greater {
        /// The value a point must be above.
        constant: Value,
    },
    /// The complement of one argument, of intervals only.
    Not,
    /// The intersection of two or more arguments, all intervals or all
    /// points of one dtype: present where every argument is.
    And,
    /// The union of two or more arguments, all intervals or all points of
    /// one dtype: present where any argument is.
    Or,
    /// One argument moved by `alpha`.
    Shift {
        /// How far everything moves.
        alpha: Timestamp,
    },
    /// One argument's intervals, their starts moved by `alpha` and their ends
    /// by `beta`.
    Transform {
        /// How far each start moves.
        alpha: Timestamp,
        /// How far each end moves.
        beta: Timestamp,
    },
    /// The spans from each point of a first argument to the next point of a
    /// second, both points, of any dtypes: points to intervals.
    StateActiveBetween,
}

impl Operator {
    /// The shape of this operator's result over arguments of `arguments`
    /// shapes.
    ///
    /// # Errors
    ///
    /// [`ShapeError::Arity`] when the operator does not take that many
    /// arguments, and [`ShapeError::WrongShape`] when it does not take those
    /// shapes. Their `node` is the operator written over placeholder
    /// arguments `_` (such as `_ ∧ _`), since it is given no expression;
    /// [`Expression::shape`] names the real node.
    pub fn signature(&self, arguments: &[Shape]) -> Result<Shape, ShapeError> {
        let (minimum, maximum) = self.arity();
        let count = arguments.len();
        if count < minimum || maximum.is_some_and(|maximum| count > maximum) {
            return Err(ShapeError::Arity {
                node: self.placeholder_node(count),
                operator: self.clone(),
                minimum,
                maximum,
                found: count,
            });
        }
        let wrong_shape = || ShapeError::WrongShape {
            node: self.placeholder_node(count),
            operator: self.clone(),
            found: arguments.to_vec(),
        };
        match self {
            Self::Shift { .. } => Ok(arguments[0]),
            Self::Equals { .. } | Self::Less { .. } | Self::Greater { .. } => match arguments[0] {
                Shape::Points(dtype) => Ok(Shape::Points(dtype)),
                Shape::Intervals => Err(wrong_shape()),
            },
            Self::And | Self::Or => {
                let first = arguments[0];
                if arguments.iter().all(|shape| *shape == first) {
                    Ok(first)
                } else {
                    Err(wrong_shape())
                }
            }
            Self::Not | Self::Transform { .. } => {
                if arguments.iter().all(|shape| *shape == Shape::Intervals) {
                    Ok(Shape::Intervals)
                } else {
                    Err(wrong_shape())
                }
            }
            Self::StateActiveBetween => {
                if arguments
                    .iter()
                    .all(|shape| matches!(shape, Shape::Points(_)))
                {
                    Ok(Shape::Intervals)
                } else {
                    Err(wrong_shape())
                }
            }
        }
    }

    /// The family this operator belongs to.
    pub fn category(&self) -> Category {
        match self {
            Self::Equals { .. } | Self::Less { .. } | Self::Greater { .. } => Category::Value,
            Self::Not | Self::And | Self::Or => Category::Set,
            Self::Shift { .. } | Self::Transform { .. } => Category::Time,
            Self::StateActiveBetween => Category::Shape,
        }
    }

    /// How far ahead of an instant this operator reads to decide it.
    pub fn causality(&self) -> Causality {
        match self {
            Self::Equals { .. }
            | Self::Less { .. }
            | Self::Greater { .. }
            | Self::Not
            | Self::And
            | Self::Or => Causality::PastOnly,
            Self::Shift { alpha } => Causality::lookahead(alpha.saturating_neg()),
            Self::Transform { alpha, beta } => {
                Causality::lookahead((*alpha).min(*beta).saturating_neg())
            }
            Self::StateActiveBetween => Causality::UnboundedFuture,
        }
    }

    /// What this operator applied to `arguments` stands for, when it is a
    /// derived operator; `None` for an operator evaluated as it is.
    ///
    /// A derived operator keeps its name in the expression, and is replaced by
    /// its expansion before evaluation. Every operator today is evaluated as
    /// it is, so this is `None` for all of them.
    pub fn expand(&self, arguments: &[Expression]) -> Option<Expression> {
        let _ = arguments;
        match self {
            Self::Equals { .. }
            | Self::Less { .. }
            | Self::Greater { .. }
            | Self::Not
            | Self::And
            | Self::Or
            | Self::Shift { .. }
            | Self::Transform { .. }
            | Self::StateActiveBetween => None,
        }
    }

    /// The operator and its parameters in the notation of [`Expression`],
    /// without its arguments: `= c`, `< c`, `> c`, `¬`, `∧`, `∨`,
    /// `shift(alpha)`, `transform(alpha, beta)`, `state_active_between`.
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Equals { constant } => format!("= {}", Constant(constant)),
            Self::Less { constant } => format!("< {}", Constant(constant)),
            Self::Greater { constant } => format!("> {}", Constant(constant)),
            Self::Not => String::from("¬"),
            Self::And => String::from("∧"),
            Self::Or => String::from("∨"),
            Self::Shift { alpha } => format!("shift({alpha})"),
            Self::Transform { alpha, beta } => format!("transform({alpha}, {beta})"),
            Self::StateActiveBetween => String::from("state_active_between"),
        }
    }

    /// The fewest and the most arguments this operator takes (`None`: no
    /// most).
    fn arity(&self) -> (usize, Option<usize>) {
        match self {
            Self::Equals { .. }
            | Self::Less { .. }
            | Self::Greater { .. }
            | Self::Not
            | Self::Shift { .. }
            | Self::Transform { .. } => (1, Some(1)),
            Self::And | Self::Or => (2, None),
            Self::StateActiveBetween => (2, Some(2)),
        }
    }

    /// The comparison and the constant of a value operator, `None` for any
    /// other operator.
    pub(crate) fn comparison(&self) -> Option<(Comparison, &Value)> {
        match self {
            Self::Equals { constant } => Some((Comparison::Equals, constant)),
            Self::Less { constant } => Some((Comparison::Less, constant)),
            Self::Greater { constant } => Some((Comparison::Greater, constant)),
            Self::Not
            | Self::And
            | Self::Or
            | Self::Shift { .. }
            | Self::Transform { .. }
            | Self::StateActiveBetween => None,
        }
    }

    /// The operator applied to `count` placeholder arguments `_`, written out.
    fn placeholder_node(&self, count: usize) -> String {
        let arguments = (0..count).map(|_| Expression::leaf("_")).collect();
        Expression::apply(self.clone(), arguments).to_string()
    }
}

/// Operators are equal when they are the same operator with the same
/// parameters, a float constant compared by its bits.
impl PartialEq for Operator {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Equals { constant: first }, Self::Equals { constant: second })
            | (Self::Less { constant: first }, Self::Less { constant: second })
            | (Self::Greater { constant: first }, Self::Greater { constant: second }) => {
                same_constant(first, second)
            }
            (Self::Not, Self::Not)
            | (Self::And, Self::And)
            | (Self::Or, Self::Or)
            | (Self::StateActiveBetween, Self::StateActiveBetween) => true,
            (Self::Shift { alpha: first }, Self::Shift { alpha: second }) => first == second,
            (
                Self::Transform {
                    alpha: first_alpha,
                    beta: first_beta,
                },
                Self::Transform {
                    alpha: second_alpha,
                    beta: second_beta,
                },
            ) => first_alpha == second_alpha && first_beta == second_beta,
            _ => false,
        }
    }
}

impl Eq for Operator {}

/// Hashed consistently with `==`: a float constant by its bits.
impl Hash for Operator {
    fn hash<H: Hasher>(&self, state: &mut H) {
        core::mem::discriminant(self).hash(state);
        match self {
            Self::Equals { constant } | Self::Less { constant } | Self::Greater { constant } => {
                hash_constant(constant, state);
            }
            Self::Not | Self::And | Self::Or | Self::StateActiveBetween => {}
            Self::Shift { alpha } => alpha.hash(state),
            Self::Transform { alpha, beta } => {
                alpha.hash(state);
                beta.hash(state);
            }
        }
    }
}
