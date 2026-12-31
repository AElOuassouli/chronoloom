//! How the value of a point compares with the constant of a value operator,
//! and the filter that keeps the points that satisfy it.

use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};

use super::expression::write_quoted;
use crate::primitives::{TimePointEvent, Value};

/// The comparison a value operator makes between a value and its constant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Comparison {
    /// The value equals the constant.
    Equals,
    /// The value is below the constant.
    Less,
    /// The value is above the constant.
    Greater,
}

impl Comparison {
    /// The symbol of the comparison in the notation: `=`, `<` or `>`.
    pub(crate) const fn symbol(self) -> &'static str {
        match self {
            Self::Equals => "=",
            Self::Less => "<",
            Self::Greater => ">",
        }
    }

    /// Whether `value` compares with `constant` as the comparison says, by
    /// the natural ordering of `T`: two values that do not compare, such as a
    /// NaN and anything, satisfy no comparison.
    pub(crate) fn holds<T: PartialOrd>(self, value: &T, constant: &T) -> bool {
        matches!(
            (self, value.partial_cmp(constant)),
            (Self::Equals, Some(Ordering::Equal))
                | (Self::Less, Some(Ordering::Less))
                | (Self::Greater, Some(Ordering::Greater))
        )
    }

    /// Whether `value` compares with `constant` as the comparison says, both
    /// of one dtype: `false < true`, integers and floats by their numeric
    /// order, text by Unicode code point. Values of two dtypes satisfy no
    /// comparison.
    pub(crate) fn holds_for_values(self, value: &Value, constant: &Value) -> bool {
        match (value, constant) {
            (Value::Bool(value), Value::Bool(constant)) => self.holds(value, constant),
            (Value::Integer(value), Value::Integer(constant)) => self.holds(value, constant),
            (Value::Float(value), Value::Float(constant)) => self.holds(value, constant),
            (Value::Text(value), Value::Text(constant)) => self.holds(value, constant),
            _ => false,
        }
    }
}

/// The points of `points` whose value `keeps`, values and order kept.
pub(crate) fn filter<T: Clone>(
    points: &[TimePointEvent<T>],
    keeps: impl Fn(&T) -> bool,
) -> Vec<TimePointEvent<T>> {
    points
        .iter()
        .filter(|point| keeps(point.value()))
        .cloned()
        .collect()
}

/// Whether two constants are the same, a float compared by its bits: a NaN is
/// the same as a NaN of the same bits, and `0.0` is not the same as `-0.0`.
pub(crate) fn same_constant(first: &Value, second: &Value) -> bool {
    match (first, second) {
        (Value::Float(first), Value::Float(second)) => first.to_bits() == second.to_bits(),
        _ => first == second,
    }
}

/// Feeds `constant` to `state`, consistently with [`same_constant`]: a float
/// by its bits.
pub(crate) fn hash_constant<H: Hasher>(constant: &Value, state: &mut H) {
    constant.dtype().hash(state);
    match constant {
        Value::Bool(value) => value.hash(state),
        Value::Integer(value) => value.hash(state),
        Value::Float(value) => value.to_bits().hash(state),
        Value::Text(value) => value.hash(state),
    }
}

/// A constant written in the notation of an expression: `true`, `3`, a float
/// always with a decimal point or an exponent (`10.0`, `1e300`, `NaN`,
/// `inf`), a text in double quotes with `"` and `\` escaped by a `\`.
pub(crate) struct Constant<'a>(pub(crate) &'a Value);

impl fmt::Display for Constant<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Value::Bool(value) => write!(f, "{value}"),
            Value::Integer(value) => write!(f, "{value}"),
            // `Debug` keeps the decimal point (`10.0`), where `Display` writes `10`.
            Value::Float(value) => write!(f, "{value:?}"),
            Value::Text(value) => write_quoted(f, value),
        }
    }
}
