//! Spans given in time order, as starts and ends arrive, some touching the
//! span before. Apart from the rest of the generators, so the test files that
//! include those alone do not hold it unused.

use crate::common::{bounds, spans, Random};

use chronoloom::TimeIntervalSequence;

/// The bounds of up to `count` random spans in time order, apart and one time
/// in three touching the span before: it then starts where that one ends, as a
/// start re-opening it would.
pub fn spans_in_time_order(random: &mut Random, count: u64) -> Vec<(i64, i64)> {
    let mut pieces = bounds(&TimeIntervalSequence::from_spans(
        "spans",
        spans(random, count),
    ));
    for index in 1..pieces.len() {
        if random.chance(1, 3) {
            pieces[index].0 = pieces[index - 1].1;
        }
    }
    pieces
}
