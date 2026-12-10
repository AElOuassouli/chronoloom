//! Random timelines that may be open, and the check that an open timeline is
//! observed over its open span. Only the test files that draw open timelines
//! include this file, so nothing here sits unused.

use chronoloom::{TimeIntervalEvent, TimeIntervalSequence};

use super::common::{observation_time, span, spans, Random, DOMAIN_START};

/// A random timeline over a random observation time, open two times in three
/// at or after the end of its last span. Half the open ones are the union with
/// a closed timeline over the same observation time whose span crosses the
/// open instant, so something is recorded across that instant when the span
/// reaches past it inside the observation time.
pub fn maybe_open_timeline(random: &mut Random, label: &str) -> TimeIntervalSequence {
    let observed = observation_time(random);
    let mut timeline = TimeIntervalSequence::from_spans(label, spans(random, 12));
    if let Some(observed) = observed {
        timeline = timeline.with_observation_time(observed);
    }
    if random.chance(2, 3) {
        let after = timeline.last().map_or(DOMAIN_START, TimeIntervalEvent::end);
        let since = after + random.between(0, 8);
        timeline
            .start_at(since)
            .expect("a start after the last span is accepted");
        if random.chance(1, 2) {
            let crossing = span(since - random.between(0, 4), since + random.between(1, 8));
            let observed = timeline
                .observation_time()
                .expect("a start grows the observation time to hold it");
            let other = TimeIntervalSequence::from_spans(label, vec![crossing])
                .with_observation_time(observed);
            timeline = timeline.union(&other);
            timeline.set_label(label);
        }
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
