//! The dtypes a point may carry, listed once, and the moves of typed points
//! in and out of the enums that hold points of any dtype.
//!
//! Every type that holds points of any dtype (a point sequence of a system,
//! the points an update waits to record) is an enum with one variant per
//! dtype, named after its [`DType`](super::DType) variant. The enums, their
//! `dtype`, [`Holds`] and every match over a dtype are written from the list
//! in [`dtypes`], so a new dtype is a `DType` variant, a
//! [`PointValue`](super::PointValue) impl and one line there, and every
//! exhaustive match follows.

use core::any::Any;

use crate::primitives::{PointValue, TimePointEvent};
use crate::sequences::any_point_sequence::Points;
use crate::sequences::{PendingPoints, TimePointSequence};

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

/// Declare an enum with one variant per dtype, each holding `$holder<type>`,
/// with a `dtype()` naming the variant's [`DType`](super::DType).
macro_rules! dtyped_enum_with {
    (
        [$(#[$meta:meta])* $name:ident, $holder:ident]
        $($variant:ident($value:ty),)*
    ) => {
        $(#[$meta])*
        pub enum $name {
            $(
                #[doc = concat!("`", stringify!($value), "` points.")]
                $variant($holder<$value>),
            )*
        }

        impl $name {
            /// The dtype of the points held.
            pub(crate) const fn dtype(&self) -> $crate::primitives::DType {
                match self {
                    $(Self::$variant(_) => $crate::primitives::DType::$variant,)*
                }
            }
        }
    };
}

/// Declare an enum with one variant per dtype, each holding `$holder<type>`:
/// `dtyped_enum!(#[derive(Clone)] Points, TimePointSequence)`.
macro_rules! dtyped_enum {
    ($(#[$meta:meta])* $name:ident, $holder:ident) => {
        $crate::sequences::dtypes!(
            crate::sequences::dtyped_enum_with,
            $(#[$meta])* $name, $holder
        );
    };
}

/// The `match` of [`match_dtype`] over the listed dtypes.
macro_rules! match_dtype_with {
    ([$enum:ident, $value:expr, $typed:pat => $body:expr] $($variant:ident($type:ty),)*) => {
        match $value {
            $($enum::$variant($typed) => $body,)*
        }
    };
}

/// Run `$body` on the typed content of `$value`, an enum declared with
/// [`dtyped_enum`], whatever its dtype:
/// `match_dtype!(Points, &self.0, typed => typed.len())`. `$body` is
/// compiled once per dtype, so it may call generic code over
/// [`PointValue`](super::PointValue).
macro_rules! match_dtype {
    ($enum:ident, $value:expr, $typed:pat => $body:expr) => {
        $crate::sequences::dtypes!(
            crate::sequences::match_dtype_with,
            $enum, $value, $typed => $body
        )
    };
}

pub(crate) use {dtyped_enum, dtyped_enum_with, dtypes, match_dtype, match_dtype_with};

/// Moves typed points in and out of the enums that hold points of any dtype.
///
/// Implemented for every [`PointValue`], so generic code over `PointValue`
/// calls it without naming it in a bound. `PointValue` is sealed to the
/// listed dtypes, so a value type always finds its variant: the variant is
/// recognised by its type, through [`Any`].
pub(crate) trait Holds: PointValue {
    /// The sequence, as points of its dtype.
    fn into_points(sequence: TimePointSequence<Self>) -> Points;
    /// The sequence, if `points` are of this dtype.
    fn points_ref(points: &Points) -> Option<&TimePointSequence<Self>>;
    /// The sequence to record into, if `points` are of this dtype.
    fn points_mut(points: &mut Points) -> Option<&mut TimePointSequence<Self>>;
    /// The sequence, or `points` back when they are of another dtype.
    fn from_points(points: Points) -> Result<TimePointSequence<Self>, Points>;
    /// The events, as pending points of their dtype.
    fn into_pending(events: Vec<TimePointEvent<Self>>) -> PendingPoints;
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

/// `value` as a `&mut B`, if it is one.
fn cast_mut<A: 'static, B: 'static>(value: &mut A) -> Option<&mut B> {
    (value as &mut dyn Any).downcast_mut()
}

/// Implement [`Holds`] for every [`PointValue`] over the listed dtypes.
macro_rules! holds_with {
    ([] $($variant:ident($value:ty),)*) => {
        impl<T: PointValue> Holds for T {
            fn into_points(sequence: TimePointSequence<T>) -> Points {
                $(
                    let sequence = match cast::<_, TimePointSequence<$value>>(sequence) {
                        Ok(typed) => return Points::$variant(typed),
                        Err(other) => other,
                    };
                )*
                drop(sequence);
                unreachable!("every `PointValue` is a listed dtype")
            }

            fn points_ref(points: &Points) -> Option<&TimePointSequence<T>> {
                match points {
                    $(Points::$variant(typed) => cast_ref(typed),)*
                }
            }

            fn points_mut(points: &mut Points) -> Option<&mut TimePointSequence<T>> {
                match points {
                    $(Points::$variant(typed) => cast_mut(typed),)*
                }
            }

            fn from_points(points: Points) -> Result<TimePointSequence<T>, Points> {
                match points {
                    $(Points::$variant(typed) => cast(typed).map_err(Points::$variant),)*
                }
            }

            fn into_pending(events: Vec<TimePointEvent<T>>) -> PendingPoints {
                $(
                    let events = match cast::<_, Vec<TimePointEvent<$value>>>(events) {
                        Ok(typed) => return PendingPoints::$variant(typed),
                        Err(other) => other,
                    };
                )*
                drop(events);
                unreachable!("every `PointValue` is a listed dtype")
            }
        }
    };
}

dtypes!(holds_with,);
