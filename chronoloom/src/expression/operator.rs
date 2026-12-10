//! The operators an expression is built from, and what each declares.

use super::errors::ShapeError;
use super::expression::Expression;
use super::properties::{Category, Causality};
use super::shape::Shape;
use crate::primitives::Timestamp;

/// An operator of an [`Expression`]: what one of its inner nodes does to its
/// arguments.
///
/// Every operator declares its [signature](Operator::signature) (the shapes
/// of its arguments to the shape of its result), its [`Category`] and its
/// [`Causality`]:
///
/// | Operator | Arguments | Signature | Category | Causality |
/// |---|---|---|---|---|
/// | `Not` | one | intervals → intervals | logic | past only |
/// | `And` | two or more | intervals, … → intervals | logic | past only |
/// | `Or` | two or more | intervals, … → intervals | logic | past only |
/// | `Shift { alpha }` | one | points of a dtype → the same, intervals → intervals | time | `-alpha` ahead when `alpha < 0` |
/// | `Transform { alpha, beta }` | one | intervals → intervals | time | `-min(alpha, beta)` ahead when positive |
///
/// `Not` is the complement, `And` the intersection and `Or` the union of
/// their arguments; the intervals of a result are coalesced, in the
/// temporal-database sense (Böhlen, Snodgrass and Soo, 1996): overlapping and
/// touching intervals merge into maximal ones. `Shift { alpha }` moves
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
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Operator {
    /// The complement of one argument.
    Not,
    /// The intersection of two or more arguments.
    And,
    /// The union of two or more arguments.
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
            Self::Not | Self::And | Self::Or | Self::Transform { .. } => {
                if arguments.iter().all(|shape| *shape == Shape::Intervals) {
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
            Self::Not | Self::And | Self::Or => Category::Logic,
            Self::Shift { .. } | Self::Transform { .. } => Category::Time,
        }
    }

    /// How far ahead of an instant this operator reads to decide it.
    pub fn causality(&self) -> Causality {
        match self {
            Self::Not | Self::And | Self::Or => Causality::PastOnly,
            Self::Shift { alpha } => Causality::lookahead(alpha.saturating_neg()),
            Self::Transform { alpha, beta } => {
                Causality::lookahead((*alpha).min(*beta).saturating_neg())
            }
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
            Self::Not | Self::And | Self::Or | Self::Shift { .. } | Self::Transform { .. } => None,
        }
    }

    /// The operator and its parameters in the notation of [`Expression`],
    /// without its arguments: `¬`, `∧`, `∨`, `shift(alpha)`,
    /// `transform(alpha, beta)`.
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Not => String::from("¬"),
            Self::And => String::from("∧"),
            Self::Or => String::from("∨"),
            Self::Shift { alpha } => format!("shift({alpha})"),
            Self::Transform { alpha, beta } => format!("transform({alpha}, {beta})"),
        }
    }

    /// The fewest and the most arguments this operator takes (`None`: no
    /// most).
    fn arity(&self) -> (usize, Option<usize>) {
        match self {
            Self::Not | Self::Shift { .. } | Self::Transform { .. } => (1, Some(1)),
            Self::And | Self::Or => (2, None),
        }
    }

    /// The operator applied to `count` placeholder arguments `_`, written out.
    fn placeholder_node(&self, count: usize) -> String {
        let arguments = (0..count).map(|_| Expression::leaf("_")).collect();
        Expression::apply(self.clone(), arguments).to_string()
    }
}
