//! `SameValue`: when two values at one instant are one value.

use crate::primitives::Value;

/// Whether two values are the same value, as the set operators on points
/// ([`and`](super::and), [`or`](super::or)) compare the values present at one
/// instant: equal, a float compared by its bits.
///
/// Comparing by bits makes a NaN the same as a NaN of the same bits, so a NaN
/// sample is the same as itself, and makes `0.0` and `-0.0` two values.
/// Implemented for the [`PointValue`](crate::primitives::PointValue) types
/// and for [`Value`], whose values of two dtypes are never the same; the
/// trait is sealed, so no type outside the crate implements it.
///
/// ```
/// use chronoloom::primitives::time_point::operators::SameValue;
///
/// assert!(f64::NAN.same_value(&f64::NAN));
/// assert!(!0.0_f64.same_value(&-0.0));
/// assert!(3_i64.same_value(&3));
/// ```
pub trait SameValue: sealed::Sealed {
    /// Whether `self` and `other` are the same value.
    fn same_value(&self, other: &Self) -> bool;
}

mod sealed {
    pub trait Sealed {}

    impl Sealed for bool {}
    impl Sealed for i64 {}
    impl Sealed for f64 {}
    impl Sealed for String {}
    impl Sealed for super::Value {}
}

impl SameValue for bool {
    fn same_value(&self, other: &Self) -> bool {
        self == other
    }
}

impl SameValue for i64 {
    fn same_value(&self, other: &Self) -> bool {
        self == other
    }
}

impl SameValue for f64 {
    fn same_value(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl SameValue for String {
    fn same_value(&self, other: &Self) -> bool {
        self == other
    }
}

impl SameValue for Value {
    fn same_value(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Bool(first), Self::Bool(second)) => first.same_value(second),
            (Self::Integer(first), Self::Integer(second)) => first.same_value(second),
            (Self::Float(first), Self::Float(second)) => first.same_value(second),
            (Self::Text(first), Self::Text(second)) => first.same_value(second),
            _ => false,
        }
    }
}
