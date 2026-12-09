//! Random timelines that may be open, and the check that an open timeline is
//! observed over its open span. Only the test files that draw open timelines
//! include this file, so nothing here sits unused.

use chronoloom::{TimeIntervalEvent, TimeIntervalSequence};

use super::common::{observation_time, spans, Random, DOMAIN_START};

/// A random timeline over a random observation time, open two times in three
/// at or after the end of its last span.
pub fn maybe_open_timeline(random: &mut Random, label: &str) -> TimeIntervalSequence {
    let observed = observation_time(random);
    let mut timeline = TimeIntervalSequence::from_spans(label, spans(random, 12));
    if let Some(observed) = observed {
        timeline = timeline.with_observation_time(observed);
    }
    if random.chance(2, 3) {
        let after = timeline.last().map_or(DOMAIN_START, TimeIntervalEvent::end);
        timeline
            .start_at(after + random.between(0, 8))
            .expect("a start after the last span is accepted");
    }
    timeline
}

/// Asserts that an open timeline is observed over its open span: the
/// observation time holds the start of the span holding the open instant,
/// and the span reaches the end of the observation time.
pub fn assert_open_span_observed(timeline: &TimeIntervalSequence, context: &str) {
    let Some(start) = timeline.open_start() else {
        return;
    };
    let observed = timeline
        .observation_time()
        .unwrap_or_else(|| panic!("{context}: open at {start}, observed over no instant"));
    assert!(
        observed.contains(start),
        "{context}: open at {start}, observed over {observed:?}"
    );
    assert_eq!(
        timeline.last().map(TimeIntervalEvent::end),
        Some(observed.end()),
        "{context}: the open span stops before the end of {observed:?}"
    );
}
