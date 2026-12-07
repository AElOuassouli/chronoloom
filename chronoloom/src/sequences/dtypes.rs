//! The dtypes a point may carry, listed once, and the moves of typed points
//! and values in and out of the enums that hold them in any dtype.
//!
//! Every type that holds points of any dtype (a sequence of a system, the
//! points a batch is prepared into) is an enum with one variant per dtype,
//! named after its [`DType`](super::DType) variant. The enums, their
//! `dtype`, [`Holds`] and every match over a dtype are written from the list
//! in [`dtypes`], so a new dtype is a `DType` variant, a
//! [`PointValue`](super::PointValue) impl and one line there, and every
//! exhaustive match follows.

use core::any::Any;

use crate::primitives::{PointValue, Value};
use crate::sequences::{Sequence, TimePointSequence};

/// Call `$callback! { [arguments] Variant(type), … }` with every dtype:
/// its [`DType`](super::DType) variant and its value type. The one list of dtypes.
macro_rules! dtypes {
    ($($callback:ident)::+, $($arguments:tt)*) => {
        $($callback)::+! {
            [$($arguments)*]
            Bool(bool),
            Integer(i64),
            Float(f64),
            Text(String),
        }
    };
}

pub(crate) use dtypes;

/// Moves typed points in and out of [`Sequence`].
///
/// Implemented for every [`PointValue`], so generic code over `PointValue`
/// calls it without naming it in a bound. `PointValue` is sealed to the
/// listed dtypes, so a value type always finds its variant: the variant is
/// recognised by its type, through [`Any`].
pub(crate) trait Holds: PointValue {
    /// The point sequence, as the variant of its dtype.
    fn into_sequence(sequence: TimePointSequence<Self>) -> Sequence;
    /// The point sequence, if `sequence` holds points of this dtype.
    fn sequence_ref(sequence: &Sequence) -> Option<&TimePointSequence<Self>>;
    /// The point sequence, or `sequence` back when it holds no points of this
    /// dtype.
    fn from_sequence(sequence: Sequence) -> Result<TimePointSequence<Self>, Sequence>;
    /// The value, as a [`Value`] of its dtype.
    fn into_value(self) -> Value;
}

/// `value` as a `B`, or `value` back when it is not one.
fn cast<A: 'static, B: 'static>(value: A) -> Result<B, A> {
    let mut slot = Some(value);
    let typed = (&mut slot as &mut dyn Any)
        .downcast_mut::<Option<B>>()
        .and_then(Option::take);
    typed.ok_or_else(|| {
        slot.take()
            .expect("the value is taken only once it is a `B`")
    })
}

/// `value` as a `&B`, if it is one.
fn cast_ref<A: 'static, B: 'static>(value: &A) -> Option<&B> {
    (value as &dyn Any).downcast_ref()
}

/// Implement [`Holds`] for every [`PointValue`] over the listed dtypes.
macro_rules! holds_with {
    ([] $($variant:ident($value:ty),)*) => {
        impl<T: PointValue> Holds for T {
            fn into_sequence(sequence: TimePointSequence<T>) -> Sequence {
                $(
                    let sequence = match cast::<_, TimePointSequence<$value>>(sequence) {
                        Ok(typed) => return Sequence::$variant(typed),
                        Err(other) => other,
                    };
                )*
                drop(sequence);
                unreachable!("every `PointValue` is a listed dtype")
            }

            fn sequence_ref(sequence: &Sequence) -> Option<&TimePointSequence<T>> {
                match sequence {
                    $(Sequence::$variant(typed) => cast_ref(typed),)*
                    Sequence::Interval(_) => None,
                }
            }

            fn from_sequence(sequence: Sequence) -> Result<TimePointSequence<T>, Sequence> {
                match sequence {
                    $(Sequence::$variant(typed) => cast(typed).map_err(Sequence::$variant),)*
                    Sequence::Interval(timeline) => Err(Sequence::Interval(timeline)),
                }
            }

            fn into_value(self) -> Value {
                let value = self;
                $(
                    let value = match cast::<_, $value>(value) {
                        Ok(typed) => return Value::$variant(typed),
                        Err(other) => other,
                    };
                )*
                drop(value);
                unreachable!("every `PointValue` is a listed dtype")
            }
        }
    };
}

dtypes!(holds_with,);
