//! The definition of `state_active_between`, one instant at a time: the
//! oracle the tests of `state_active_between` share.
//!
//! Self-contained, so that a test file can include it alone by path.

#![allow(dead_code, reason = "each test file uses some of these")]

use std::collections::BTreeSet;
use std::ops::Range;

use chronoloom::TimePointEvent;

/// The instants of `range` active in `state_active_between(start, end)`,
/// walking `range` one instant at a time; `range` holds every point of both
/// lists, in any order, and their values are not read.
///
/// At each instant, every start there is read, then every end there. A start
/// opens a span when none is open; an end closes the open one, which then
/// covers every instant from its start to before the end, or the one instant
/// of both when they are the same. A span still open after `range` covers
/// nothing.
pub fn active_instants<S, E>(
    start: &[TimePointEvent<S>],
    end: &[TimePointEvent<E>],
    range: Range<i64>,
) -> BTreeSet<i64> {
    // Of several points at one instant, the first may open or close; the
    // others are ignored, a span being open or closed by then.
    let starts_at = |instant: i64| start.iter().any(|point| point.timestamp() == instant);
    let ends_at = |instant: i64| end.iter().any(|point| point.timestamp() == instant);

    let mut active = BTreeSet::new();
    let mut open: Option<i64> = None;
    for instant in range {
        if starts_at(instant) && open.is_none() {
            open = Some(instant);
        }
        if ends_at(instant) {
            if let Some(from) = open.take() {
                if from == instant {
                    active.insert(instant);
                } else {
                    active.extend(from..instant);
                }
            }
        }
    }
    active
}

/// The instants `spans` cover, each given as `(start, end)` bounds.
pub fn covered(spans: impl IntoIterator<Item = (i64, i64)>) -> BTreeSet<i64> {
    spans
        .into_iter()
        .flat_map(|(start, end)| start..end)
        .collect()
}
