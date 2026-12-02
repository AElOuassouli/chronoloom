//! The value types a point sequence of a stream system may carry.

use core::fmt;

use super::kind::Kind;

/// The value types a point sequence of a [`StreamSystem`] may carry: the
/// basic types `bool`, `i64`, `f64` and `String`.
///
/// Every point the system holds, records or derives has one of these types,
/// so a processor, a saved document and a binding always know what they read.
/// The trait is sealed: it is implemented for those types only, and cannot be
/// implemented outside the crate. A [`TimePointSequence`] on its own may carry
/// any value type; joining a system asks for a `PointValue`, and so does
/// reading one back from a system, so a wrong type is a compile error rather
/// than a `None`.
///
/// Each type stands for one [`Kind`], its [`KIND`](PointValue::KIND): the
/// data form of the type, to compare, print and store without a type
/// parameter.
///
/// ```
/// use chronoloom::{StreamSystem, TimePointEvent, TimePointSequence};
///
/// let mut system = StreamSystem::batch();
/// system.insert_stream("log", TimePointSequence::from_events("log", vec![
///     TimePointEvent::new(10, String::from("boot")),
/// ]))?;
/// # Ok::<(), chronoloom::UpdateError>(())
/// ```
///
/// A value type of one's own, or even a `&str`, is refused:
///
/// ```compile_fail
/// use chronoloom::{StreamSystem, TimePointEvent, TimePointSequence};
///
/// #[derive(Clone, Debug, PartialEq)]
/// struct Reading(f64);
///
/// let mut system = StreamSystem::batch();
/// system.insert_stream("sensor", TimePointSequence::from_events("sensor", vec![
///     TimePointEvent::new(10, Reading(21.5)),
/// ]));
/// ```
///
/// ```compile_fail
/// use chronoloom::{StreamSystem, TimePointEvent, TimePointSequence};
///
/// let mut system = StreamSystem::batch();
/// system.insert_stream("log", TimePointSequence::from_events("log", vec![
///     TimePointEvent::new(10, "boot"),
/// ]));
/// ```
///
/// [`StreamSystem`]: crate::StreamSystem
/// [`TimePointSequence`]: crate::sequences::TimePointSequence
pub trait PointValue:
    sealed::Sealed + Clone + fmt::Debug + PartialEq + Send + Sync + 'static
{
    /// The kind of value this type is.
    const KIND: Kind;
}

/// The seal of [`PointValue`]: a public trait in a private module, so no type
/// outside the crate can implement it. It also moves typed points in and out
/// of the enums that hold points of any kind.
mod sealed {
    use crate::primitives::TimePointEvent;
    use crate::sequences::any_point_sequence::Points;
    use crate::sequences::TimePointSequence;
    use crate::stream_system::update::PendingPoints;

    pub trait Sealed: Sized {
        /// The sequence, as points of its kind.
        fn into_points(sequence: TimePointSequence<Self>) -> Points;
        /// The sequence, if `points` are of this kind.
        fn points_ref(points: &Points) -> Option<&TimePointSequence<Self>>;
        /// The sequence to record into, if `points` are of this kind.
        fn points_mut(points: &mut Points) -> Option<&mut TimePointSequence<Self>>;
        /// The sequence, or `points` back when they are of another kind.
        fn from_points(points: Points) -> Result<TimePointSequence<Self>, Points>;
        /// The events, as pending points of their kind.
        fn into_pending(events: Vec<TimePointEvent<Self>>) -> PendingPoints;
    }

    macro_rules! seal_with {
        ([] $($variant:ident($value:ty),)*) => {
            $(
                impl Sealed for $value {
                    fn into_points(sequence: TimePointSequence<Self>) -> Points {
                        Points::$variant(sequence)
                    }

                    fn points_ref(points: &Points) -> Option<&TimePointSequence<Self>> {
                        match points {
                            Points::$variant(typed) => Some(typed),
                            _ => None,
                        }
                    }

                    fn points_mut(points: &mut Points) -> Option<&mut TimePointSequence<Self>> {
                        match points {
                            Points::$variant(typed) => Some(typed),
                            _ => None,
                        }
                    }

                    fn from_points(points: Points) -> Result<TimePointSequence<Self>, Points> {
                        match points {
                            Points::$variant(typed) => Ok(typed),
                            other => Err(other),
                        }
                    }

                    fn into_pending(events: Vec<TimePointEvent<Self>>) -> PendingPoints {
                        PendingPoints::$variant(events)
                    }
                }
            )*
        };
    }

    crate::sequences::point_kinds!(seal_with,);
}

impl PointValue for bool {
    const KIND: Kind = Kind::Bool;
}

impl PointValue for i64 {
    const KIND: Kind = Kind::Integer;
}

impl PointValue for f64 {
    const KIND: Kind = Kind::Float;
}

impl PointValue for String {
    const KIND: Kind = Kind::Text;
}
