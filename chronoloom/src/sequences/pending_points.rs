//! Point events of any kind, waiting to be recorded into a point sequence.

use crate::primitives::TimePointEvent;

use super::any_point_sequence::AnyPointSequence;
use super::point_kinds::{kinded_enum, match_points};
use super::point_value::PointValue;

/// The events of one kind, in push order.
type Events<T> = Vec<TimePointEvent<T>>;

kinded_enum!(
    /// Point events of any kind, waiting to be recorded into a point sequence
    /// of their kind.
    #[derive(Debug)]
    PendingPoints,
    Events
);

impl PendingPoints {
    pub(crate) fn len(&self) -> usize {
        match_points!(PendingPoints, self, events => events.len())
    }

    /// Whether `target` is a point sequence these events can be recorded into.
    pub(crate) fn fits(&self, target: &AnyPointSequence) -> bool {
        self.kind() == target.kind()
    }

    /// Move the events into `target`.
    ///
    /// # Panics
    ///
    /// If `target` does not [fit](PendingPoints::fits). Callers check first.
    pub(crate) fn record_into(self, target: &mut AnyPointSequence) {
        match_points!(PendingPoints, self, events => record(events, target));
    }
}

fn record<T: PointValue>(events: Vec<TimePointEvent<T>>, target: &mut AnyPointSequence) {
    target
        .downcast_mut::<T>()
        .expect("the value type is checked before anything is recorded")
        .extend(events);
}
