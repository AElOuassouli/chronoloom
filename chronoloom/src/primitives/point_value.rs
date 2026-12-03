//! The value types a point sequence of a stream system may carry.

use core::fmt;

use super::dtype::DType;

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
/// Each type stands for one [`DType`], its [`DTYPE`](PointValue::DTYPE): the
/// data form of the type, to compare, print and store without a type
/// parameter, and is one variant of [`Value`].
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
/// [`Value`]: crate::primitives::Value
/// [`TimePointSequence`]: crate::sequences::TimePointSequence
pub trait PointValue:
    sealed::Sealed + Clone + fmt::Debug + PartialEq + Send + Sync + 'static
{
    /// The dtype of this value type.
    const DTYPE: DType;
}

/// The seal of [`PointValue`]: a public trait in a private module, so no type
/// outside the crate can implement it. Moving typed points in and out of the
/// enums that hold points of any dtype is a sequences concern, in
/// `sequences::dtypes`.
mod sealed {
    pub trait Sealed {}

    impl Sealed for bool {}
    impl Sealed for i64 {}
    impl Sealed for f64 {}
    impl Sealed for String {}
}

impl PointValue for bool {
    const DTYPE: DType = DType::Bool;
}

impl PointValue for i64 {
    const DTYPE: DType = DType::Integer;
}

impl PointValue for f64 {
    const DTYPE: DType = DType::Float;
}

impl PointValue for String {
    const DTYPE: DType = DType::Text;
}
