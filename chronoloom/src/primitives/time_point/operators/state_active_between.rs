//! `state_active_between`: the state active from a start point to the next
//! end point.

use crate::primitives::interval::spans::absorb;
use crate::primitives::{TimeIntervalEvent, TimePointEvent, Timestamp};

/// The spans from each point of `start` to the next point of `end`,
/// normalized; the values of both lists are not read.
///
/// The two lists are walked one instant at a time. A start opens a span when
/// none is open; an end closes the open one, giving `[from, t)`, or
/// `[t, t + 1)` when it closes at the instant the span opened. Starts while a
/// span is open and ends while none is are ignored. At an instant holding
/// both, the start is read first when no span is open, giving `[t, t + 1)`,
/// and the end first when one is: `[from, t)` closes and a span reopens at
/// `t`, so back-to-back episodes merge. A span still open after the last
/// point is dropped, and a start at `i64::MAX` covers no instant, so it opens
/// nothing. Hence `state_active_between(x, x)` is `[t, t + 1)` at each
/// instant of `x`.
#[must_use]
pub fn state_active_between<S, E>(
    start: &[TimePointEvent<S>],
    end: &[TimePointEvent<E>],
) -> Vec<TimeIntervalEvent<()>> {
    let mut starts: Vec<Timestamp> = start.iter().map(TimePointEvent::timestamp).collect();
    let mut ends: Vec<Timestamp> = end.iter().map(TimePointEvent::timestamp).collect();
    starts.sort_unstable();
    ends.sort_unstable();

    let mut spans: Vec<TimeIntervalEvent<()>> = Vec::new();
    let mut open: Option<Timestamp> = None;
    let (mut next_start, mut next_end) = (0, 0);
    loop {
        // One instant at a time: the earliest point left, and whether a start
        // and an end are there; the repeated points of an instant are skipped.
        let at = match (starts.get(next_start), ends.get(next_end)) {
            (Some(&start), Some(&end)) => start.min(end),
            (Some(&start), None) => start,
            (None, Some(&end)) => end,
            (None, None) => break,
        };
        let starts_here = skip_instant(&starts, &mut next_start, at);
        let ends_here = skip_instant(&ends, &mut next_end, at);
        let open_at = |open: &mut Option<Timestamp>| {
            if starts_here && open.is_none() && at < Timestamp::MAX {
                *open = Some(at);
            }
        };
        let close_at = |open: &mut Option<Timestamp>, spans: &mut Vec<TimeIntervalEvent<()>>| {
            if !ends_here {
                return;
            }
            if let Some(from) = open.take() {
                // `from <= at`, and `from < i64::MAX` since a start there
                // opens nothing, so both spans are non-empty.
                let span = if from < at {
                    TimeIntervalEvent::raw(from, at)
                } else {
                    TimeIntervalEvent::raw(at, at + 1)
                };
                absorb(spans, span);
            }
        };
        if open.is_some() {
            // Open: the end closes `[from, at)` and the start reopens at
            // `at`, so back-to-back episodes merge.
            close_at(&mut open, &mut spans);
            open_at(&mut open);
        } else {
            // Closed: the start opens and the end closes, giving
            // `[at, at + 1)`.
            open_at(&mut open);
            close_at(&mut open, &mut spans);
        }
    }
    spans
}

/// Whether `sorted[*next]` is at `at`, moving `next` past every point there.
fn skip_instant(sorted: &[Timestamp], next: &mut usize, at: Timestamp) -> bool {
    let first = *next;
    while sorted.get(*next) == Some(&at) {
        *next += 1;
    }
    *next > first
}
