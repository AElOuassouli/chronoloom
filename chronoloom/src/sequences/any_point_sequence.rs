//! Point sequences with their value type erased, so sequences of different
//! types can sit side by side in one system.

use core::fmt;
use core::ops::Bound;

use crate::primitives::Timestamp;
use crate::sequences::attribute::Attribute;
use crate::sequences::extent::Extent;
use crate::sequences::{dtyped_enum, match_dtype, DType, TimePointSequence};

use crate::primitives::PointValue;
use crate::sequences::Holds;

/// A [`TimePointSequence`] whose value type is known only at run time.
///
/// This is how a [`StreamSystem`] holds `f64` readings beside `String` log
/// lines: each sequence keeps its own value type, and the type is checked when
/// the sequence is read back with [`downcast_ref`] or [`downcast`]. Anything
/// that does not depend on the value type — the attribute, the number of events —
/// can be read without knowing it, and [`dtype`] names the value type as data.
///
/// ```
/// use chronoloom::primitives::TimePointEvent;
/// use chronoloom::sequences::TimePointSequence;
/// use chronoloom::AnyPointSequence;
///
/// let temperature = TimePointSequence::from_events("temperature", vec![
///     TimePointEvent::new(10, 21.5_f64),
/// ]);
/// let erased = AnyPointSequence::from(temperature);
///
/// assert_eq!(erased.label(), "temperature");
/// assert_eq!(erased.dtype(), chronoloom::sequences::DType::Float);
/// assert!(erased.downcast_ref::<String>().is_none());
/// assert_eq!(erased.downcast_ref::<f64>().map(|s| s.len()), Some(1));
/// ```
///
/// There is deliberately no mutable downcast. Events reach a sequence inside a
/// stream system through an [`Update`] instead, and its attribute
/// changes through [`StreamSystem::relabel`].
///
/// Two sequences are equal when both carry the same value type and the typed
/// sequences are equal: sequences of different value types are never equal,
/// even when both are empty. Only `PartialEq`: an `f64` reading of `NaN` is
/// not equal even to itself. `Debug` prints the typed sequence, as though it
/// had never been erased.
///
/// [`downcast`]: AnyPointSequence::downcast
/// [`downcast_ref`]: AnyPointSequence::downcast_ref
/// [`dtype`]: AnyPointSequence::dtype
/// [`StreamSystem`]: crate::StreamSystem
/// [`StreamSystem::relabel`]: crate::StreamSystem::relabel
/// [`Update`]: crate::Update
#[derive(Clone, PartialEq)]
pub struct AnyPointSequence(Points);

dtyped_enum!(
    /// A point sequence of any dtype.
    #[derive(Clone, PartialEq)]
    Points,
    TimePointSequence
);

impl AnyPointSequence {
    /// What the sequence is a record of.
    #[must_use]
    pub fn attribute(&self) -> &Attribute {
        match_dtype!(Points, &self.0, typed => typed.attribute())
    }

    /// The sequence's attribute written out.
    #[must_use]
    pub fn label(&self) -> String {
        self.attribute().to_string()
    }

    /// The instants the sequence was observed over.
    #[must_use]
    pub fn observed(&self) -> &Extent {
        match_dtype!(Points, &self.0, typed => typed.observed())
    }

    /// How many events the sequence holds.
    #[must_use]
    pub fn len(&self) -> usize {
        match_dtype!(Points, &self.0, typed => typed.len())
    }

    /// Whether the sequence holds no events at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The dtype of the values the events carry.
    #[must_use]
    pub const fn dtype(&self) -> DType {
        self.0.dtype()
    }

    /// The sequence, if its events carry values of type `T`.
    ///
    /// `T` is a [`PointValue`] type, so asking for a type no sequence of a
    /// system can carry does not compile, rather than returning `None`:
    ///
    /// ```compile_fail
    /// use chronoloom::{AnyPointSequence, TimePointSequence};
    ///
    /// let sequence = AnyPointSequence::from(TimePointSequence::<i64>::new("count"));
    /// let _ = sequence.downcast_ref::<u8>();
    /// ```
    #[must_use]
    pub fn downcast_ref<T: PointValue>(&self) -> Option<&TimePointSequence<T>> {
        T::points_ref(&self.0)
    }

    /// Recover the typed sequence, or get `self` back unchanged when its events
    /// do not carry values of type `T`.
    ///
    /// # Errors
    ///
    /// Returns `self` when `T` is not the sequence's value type. `T` is a
    /// [`PointValue`] type, as for
    /// [`downcast_ref`](AnyPointSequence::downcast_ref):
    ///
    /// ```compile_fail
    /// use chronoloom::{AnyPointSequence, TimePointSequence};
    ///
    /// let sequence = AnyPointSequence::from(TimePointSequence::<i64>::new("count"));
    /// let _ = sequence.downcast::<u8>();
    /// ```
    pub fn downcast<T: PointValue>(self) -> Result<TimePointSequence<T>, Self> {
        T::from_points(self.0).map_err(Self)
    }

    /// The typed sequence to record into, if its events carry values of type
    /// `T`.
    pub(crate) fn downcast_mut<T: PointValue>(&mut self) -> Option<&mut TimePointSequence<T>> {
        T::points_mut(&mut self.0)
    }

    /// The sequence without the points equal to the sample before them, the
    /// first sample of each run of the extent kept.
    pub(crate) fn changes(&self) -> Self {
        match_dtype!(Points, &self.0, typed => Self::from(typed.changes()))
    }

    /// The part of the sequence inside `range`.
    pub(crate) fn slice(&self, range: (Bound<Timestamp>, Bound<Timestamp>)) -> Self {
        match_dtype!(Points, &self.0, typed => Self::from(typed.slice(range)))
    }

    /// Narrow the extent to its overlap with `extent`, cutting the data
    /// outside it.
    pub(crate) fn observe(&mut self, extent: &Extent) {
        match_dtype!(Points, &mut self.0, typed => typed.observe(extent));
    }

    /// Replace the attribute, for the system's own relabelling.
    pub(crate) fn set_attribute(&mut self, attribute: String) {
        match_dtype!(Points, &mut self.0, typed => typed.set_attribute(attribute));
    }
}

impl<T: PointValue> From<TimePointSequence<T>> for AnyPointSequence {
    fn from(sequence: TimePointSequence<T>) -> Self {
        Self(T::into_points(sequence))
    }
}

impl fmt::Debug for AnyPointSequence {
    /// The typed sequence's own `Debug`, as though it had never been erased.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match_dtype!(Points, &self.0, typed => fmt::Debug::fmt(typed, f))
    }
}
