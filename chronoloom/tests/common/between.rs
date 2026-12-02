//! The definition of `Between`, one instant at a time: the oracle the tests of
//! `Between` share.
//!
//! Self-contained, so that a test file can include it alone by path.

#![allow(dead_code, reason = "each test file uses some of these")]

use std::collections::BTreeMap;
use std::ops::Range;

use chronoloom::{Extent, TimePointSequence};

/// What `Between` knows of each instant of a range: `None` when unknown.
pub struct BetweenStates {
    states: BTreeMap<i64, Option<bool>>,
    /// The instant the span left open after every point was opened, if one is.
    pub ongoing: Option<i64>,
}

impl BetweenStates {
    /// What is known of `instant`, which lies in the range: `None` when
    /// unknown.
    pub fn state(&self, instant: i64) -> Option<bool> {
        self.states.get(&instant).copied().flatten()
    }
}

/// The state machine of `Between` run over every observed point of `opening`
/// and `closing` in `range`, which holds them all, across the gaps of the
/// extent: a start opens a span when none is open, and an end closes the open
/// one, the points of `opening` first at one instant. A span opened and closed
/// at one instant covers it. The span left open after the last point is known
/// over the run of the extent holding its start only, and over the default
/// extent at that instant only.
pub fn between_states(
    opening: &TimePointSequence<i64>,
    closing: &TimePointSequence<i64>,
    same_member: bool,
    starts: &dyn Fn(i64) -> bool,
    ends: &dyn Fn(i64) -> bool,
    range: Range<i64>,
) -> BetweenStates {
    let observed = |instant: i64| opening.is_observed(instant) && closing.is_observed(instant);
    let everything =
        opening.observed() == &Extent::everything() && closing.observed() == &Extent::everything();

    // Each observed point at `at`, as whether it opens and whether it closes;
    // one member's points keep their order, read once each.
    let reads = |at: i64| -> Vec<(bool, bool)> {
        if !observed(at) {
            Vec::new()
        } else if same_member {
            opening
                .get(at)
                .iter()
                .map(|event| (starts(*event.value()), ends(*event.value())))
                .collect()
        } else {
            opening
                .get(at)
                .iter()
                .map(|event| (starts(*event.value()), false))
                .chain(
                    closing
                        .get(at)
                        .iter()
                        .map(|event| (false, ends(*event.value()))),
                )
                .collect()
        }
    };

    let mut open = None;
    let mut active = BTreeMap::new();
    for at in range.clone() {
        let mut opened_now = false;
        for (opens, closes) in reads(at) {
            match open {
                None if opens => {
                    open = Some(at);
                    opened_now = true;
                }
                Some(_) if closes => open = None,
                _ => {}
            }
        }
        active.insert(at, open.is_some() || opened_now);
    }

    let ongoing = open;
    let known = |instant: i64| {
        observed(instant)
            && ongoing.is_none_or(|from| {
                instant < from
                    || if everything {
                        instant == from
                    } else {
                        (from..=instant).all(observed)
                    }
            })
    };
    let states = range
        .map(|instant| (instant, known(instant).then(|| active[&instant])))
        .collect();

    BetweenStates { states, ongoing }
}
