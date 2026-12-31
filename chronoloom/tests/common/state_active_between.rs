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
/// At each instant, while no span is open, a start there opens one and an end
/// there then closes it, covering that one instant. While a span is open, an
/// end there closes it, covering every instant from its start to before the
/// end, and a start there then reopens one. A span still open after `range`
/// covers nothing.
pub fn active_instants<S, E>(
    start: &[TimePointEvent<S>],
    end: &[TimePointEvent<E>],
    range: Range<i64>,
) -> BTreeSet<i64> {
    // Several starts, or several ends, at one instant count as one.
    let starts_at = |instant: i64| start.iter().any(|point| point.timestamp() == instant);
    let ends_at = |instant: i64| end.iter().any(|point| point.timestamp() == instant);

    let mut active = BTreeSet::new();
    let mut open: Option<i64> = None;
    for instant in range {
        match open {
            // Open from `from`: an end there closes first, then a start
            // reopens, so back-to-back episodes cover every instant between.
            Some(from) => {
                if ends_at(instant) {
                    active.extend(from..instant);
                    open = starts_at(instant).then_some(instant);
                }
            }
            // Closed: a start there opens first, then an end closes the one
            // instant of both.
            None => {
                if starts_at(instant) {
                    if ends_at(instant) {
                        active.insert(instant);
                    } else {
                        open = Some(instant);
                    }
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
