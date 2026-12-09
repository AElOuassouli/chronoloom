//! `shift`: every point moved by the same offset.

use crate::primitives::{TimePointEvent, Timestamp};

/// Every event of `points` moved by `alpha`, sorted by time, ties kept in
/// their input order.
#[must_use]
pub fn shift<T: Clone>(points: &[TimePointEvent<T>], alpha: Timestamp) -> Vec<TimePointEvent<T>> {
    let mut shifted: Vec<TimePointEvent<T>> = points
        .iter()
        .cloned()
        .map(|point| point.shifted(alpha))
        .collect();
    // A stable sort, which is what keeps ties in their input order.
    shifted.sort_by_key(TimePointEvent::timestamp);
    shifted
}
