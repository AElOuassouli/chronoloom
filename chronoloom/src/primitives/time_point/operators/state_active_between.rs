//! `state_active_between`: the state active from a start point to the next
//! end point.

use crate::primitives::interval::spans::absorb;
use crate::primitives::{TimeIntervalEvent, TimePointEvent, Timestamp};

/// The spans from each point of `start` to the next point of `end`,
/// normalized; the values of both lists are not read.
///
/// The two lists are merged by time, the points of `start` before those of
/// `end` at a shared instant. A start opens a span when none is open; an end
/// closes the open one, giving `[from, t)`, or `[t, t + 1)` when it closes at
/// the instant the span opened. Starts while a span is open and ends while
/// none is are ignored. A span still open after the last point is dropped,
/// and a start at `i64::MAX` covers no instant, so it opens nothing. Hence
/// `state_active_between(x, x)` is `[t, t + 1)` at each instant of `x`.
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
        // A start at the instant of an end is read first.
        let start_first = match (starts.get(next_start), ends.get(next_end)) {
            (Some(start), Some(end)) => start <= end,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => break,
        };
        if start_first {
            let at = starts[next_start];
            next_start += 1;
            if open.is_none() && at < Timestamp::MAX {
                open = Some(at);
            }
        } else {
            let at = ends[next_end];
            next_end += 1;
            if let Some(from) = open.take() {
                // `from <= at`, and `from < i64::MAX` since a start there
                // opens nothing, so both spans are non-empty.
                let span = if from < at {
                    TimeIntervalEvent::raw(from, at)
                } else {
                    TimeIntervalEvent::raw(at, at + 1)
                };
                absorb(&mut spans, span);
            }
        }
    }
    spans
}
