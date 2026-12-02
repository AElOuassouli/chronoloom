//! Point sequences with their value type erased, so sequences of different
//! types can sit side by side in one system.

use core::fmt;

use crate::sequences::attribute::Attribute;
use crate::sequences::extent::Extent;
use crate::sequences::TimePointSequence;

use super::erased_points::ErasedPoints;
use super::point_value::PointValue;

/// A [`TimePointSequence`] whose value type is known only at run time.
///
/// This is how a [`StreamSystem`] holds `f64` readings beside `String` log
/// lines: each sequence keeps its own value type, and the type is checked when
/// the sequence is read back with [`downcast_ref`] or [`downcast`]. Anything
/// that does not depend on the value type — the attribute, the number of events —
/// can be read without knowing it.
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
/// assert!(erased.downcast_ref::<String>().is_none());
/// assert_eq!(erased.downcast_ref::<f64>().map(|s| s.len()), Some(1));
/// ```
///
/// There is deliberately no mutable downcast. Events reach a sequence inside a
/// stream system through an [`Update`] instead, and its attribute
/// changes through [`StreamSystem::relabel`].
///
/// [`downcast`]: AnyPointSequence::downcast
/// [`downcast_ref`]: AnyPointSequence::downcast_ref
/// [`StreamSystem`]: crate::StreamSystem
/// [`StreamSystem::relabel`]: crate::StreamSystem::relabel
/// [`Update`]: crate::Update
pub struct AnyPointSequence(pub(crate) Box<dyn ErasedPoints>);

impl AnyPointSequence {
    /// What the sequence is a record of.
    #[must_use]
    pub fn attribute(&self) -> &Attribute {
        self.0.attribute()
    }

    /// The sequence's attribute written out.
    #[must_use]
    pub fn label(&self) -> String {
        self.attribute().to_string()
    }

    /// The instants the sequence was observed over.
    #[must_use]
    pub fn observed(&self) -> &Extent {
        self.0.observed()
    }

    /// How many events the sequence holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether the sequence holds no events at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The name of the value type the events carry, as
    /// [`core::any::type_name`] spells it.
    ///
    /// Meant for messages and debugging: the exact text is not guaranteed
    /// stable across compiler versions, so compare types with
    /// [`downcast_ref`] rather than with this.
    ///
    /// [`downcast_ref`]: AnyPointSequence::downcast_ref
    #[must_use]
    pub fn value_type_name(&self) -> &'static str {
        self.0.value_type_name()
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
        self.0.as_any().downcast_ref()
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
        if self.0.as_any().is::<TimePointSequence<T>>() {
            let typed = self
                .0
                .into_any()
                .downcast()
                .expect("the value type was checked just above");

            Ok(*typed)
        } else {
            Err(self)
        }
    }

    /// The sequence without the points equal to the sample before them, the
    /// first sample of each run of the extent kept.
    pub(crate) fn changes(&self) -> Self {
        Self(self.0.changes())
    }

    /// Replace the attribute, for the system's own relabelling.
    pub(crate) fn set_attribute(&mut self, attribute: String) {
        self.0.set_attribute(attribute);
    }

    /// The type-erased sequence, for the system's own in-place recording.
    pub(crate) fn as_erased_mut(&mut self) -> &mut dyn ErasedPoints {
        &mut *self.0
    }
}

impl<T: PointValue> From<TimePointSequence<T>> for AnyPointSequence {
    fn from(sequence: TimePointSequence<T>) -> Self {
        Self(Box::new(sequence))
    }
}

impl Clone for AnyPointSequence {
    fn clone(&self) -> Self {
        Self(self.0.clone_box())
    }
}

impl fmt::Debug for AnyPointSequence {
    /// The typed sequence's own `Debug`, as though it had never been erased.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.0, f)
    }
}

impl PartialEq for AnyPointSequence {
    /// Equal when both carry the same value type and the typed sequences are
    /// equal. Sequences of different value types are never equal, even when
    /// both are empty.
    ///
    /// Only `PartialEq`: the values need only be `PartialEq` themselves, and an
    /// `f64` reading of `NaN` is not equal even to itself.
    fn eq(&self, other: &Self) -> bool {
        self.0.equals(&*other.0)
    }
}
