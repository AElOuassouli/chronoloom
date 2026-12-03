//! Point events of any dtype, waiting to be recorded into a point sequence.

use crate::primitives::TimePointEvent;

use super::dtypes::{dtyped_enum, match_dtype};
use super::sequence::Sequence;
use crate::primitives::PointValue;

/// The events of one dtype, in push order.
type Events<T> = Vec<TimePointEvent<T>>;

dtyped_enum!(
    /// Point events of any dtype, waiting to be recorded into a point sequence
    /// of their dtype.
    #[derive(Debug)]
    PendingPoints,
    Events
);

impl PendingPoints {
    pub(crate) fn len(&self) -> usize {
        match_dtype!(PendingPoints, self, events => events.len())
    }

    /// Whether `target` is a point sequence these events can be recorded into.
    pub(crate) fn fits(&self, target: &Sequence) -> bool {
        target.dtype() == Some(self.dtype())
    }

    /// Move the events into `target`.
    ///
    /// # Panics
    ///
    /// If `target` does not [fit](PendingPoints::fits). Callers check first.
    pub(crate) fn record_into(self, target: &mut Sequence) {
        match_dtype!(PendingPoints, self, events => record(events, target));
    }
}

fn record<T: PointValue>(events: Vec<TimePointEvent<T>>, target: &mut Sequence) {
    target
        .as_time_point_mut::<T>()
        .expect("the value type is checked before anything is recorded")
        .extend(events);
}
