//! The operations a stream system needs from a point sequence without
//! knowing its value type.

use core::any::{self, Any};
use core::fmt;
use core::ops::Bound;

use crate::primitives::Timestamp;
use crate::sequences::attribute::Attribute;
use crate::sequences::extent::Extent;
use crate::sequences::TimePointSequence;

use super::point_value::PointValue;

/// The operations a system needs from a point sequence without knowing its
/// value type. Private: [`AnyPointSequence`] is the public face.
pub(crate) trait ErasedPoints: fmt::Debug + Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn into_any(self: Box<Self>) -> Box<dyn Any>;
    fn clone_box(&self) -> Box<dyn ErasedPoints>;
    /// Equal when `other` holds the same value type and an equal sequence.
    fn equals(&self, other: &dyn ErasedPoints) -> bool;
    fn attribute(&self) -> &Attribute;
    fn set_attribute(&mut self, attribute: String);
    fn observed(&self) -> &Extent;
    fn observe(&mut self, extent: &Extent);
    fn slice_bounds(&self, range: (Bound<Timestamp>, Bound<Timestamp>)) -> Box<dyn ErasedPoints>;
    fn len(&self) -> usize;
    fn value_type_name(&self) -> &'static str;
    /// The sequence without the points equal to the sample before them.
    fn changes(&self) -> Box<dyn ErasedPoints>;
}

impl<T: PointValue> ErasedPoints for TimePointSequence<T> {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }

    fn clone_box(&self) -> Box<dyn ErasedPoints> {
        Box::new(self.clone())
    }

    fn equals(&self, other: &dyn ErasedPoints) -> bool {
        other
            .as_any()
            .downcast_ref::<Self>()
            .is_some_and(|other| self == other)
    }

    fn attribute(&self) -> &Attribute {
        Self::attribute(self)
    }

    fn set_attribute(&mut self, attribute: String) {
        Self::set_attribute(self, attribute);
    }

    fn observed(&self) -> &Extent {
        Self::observed(self)
    }

    fn observe(&mut self, extent: &Extent) {
        Self::observe(self, extent);
    }

    fn slice_bounds(&self, range: (Bound<Timestamp>, Bound<Timestamp>)) -> Box<dyn ErasedPoints> {
        Box::new(self.slice(range))
    }

    fn len(&self) -> usize {
        Self::len(self)
    }

    fn value_type_name(&self) -> &'static str {
        any::type_name::<T>()
    }

    fn changes(&self) -> Box<dyn ErasedPoints> {
        Box::new(Self::changes(self))
    }
}
