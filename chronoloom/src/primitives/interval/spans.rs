//! The span arithmetic the operators and the sequences share: putting spans
//! into canonical form, combining two canonical lists in one pass, and moving
//! a bound. The invariant every interval sequence relies on starts here.

use crate::primitives::Timestamp;

use super::TimeIntervalEvent;

/// Put spans into canonical form: sorted by start, with everything that
/// combines combined.
///
/// The spans may arrive in any order and may overlap freely. Sorting first
/// guarantees that every span able to merge with the one still open comes
/// immediately next, so one fold through [`absorb`] finishes the job.
pub(crate) fn normalize(mut spans: Vec<TimeIntervalEvent<()>>) -> Vec<TimeIntervalEvent<()>> {
    spans.sort_by_key(TimeIntervalEvent::start);

    let mut normalized: Vec<TimeIntervalEvent<()>> = Vec::with_capacity(spans.len());
    for span in spans {
        absorb(&mut normalized, span);
    }

    normalized
}

/// Fold `span` into an already-normalized `normalized`, merging when the two
/// combine.
///
/// `span` must start at or after the last span in `normalized`, which every
/// caller guarantees by walking its input in order. Whether two spans combine,
/// and into what, is [`TimeIntervalEvent::merged`]'s decision — this exists so
/// no caller restates that rule.
pub(crate) fn absorb(normalized: &mut Vec<TimeIntervalEvent<()>>, span: TimeIntervalEvent<()>) {
    match normalized.pop() {
        Some(open) => match open.merged(&span) {
            Some(merged) => normalized.push(merged),
            None => {
                normalized.push(open);
                normalized.push(span);
            }
        },
        None => normalized.push(span),
    }
}

/// The union of two normalized span lists, normalized, in one pass.
pub(crate) fn union_spans(
    first: &[TimeIntervalEvent<()>],
    second: &[TimeIntervalEvent<()>],
) -> Vec<TimeIntervalEvent<()>> {
    // At most every span from both sides survives, so this capacity is an
    // exact upper bound.
    let mut spans = Vec::with_capacity(first.len() + second.len());
    let (mut i, mut j) = (0, 0);

    loop {
        // Take whichever side starts earlier. A tie can go either way,
        // since the two will merge regardless.
        let next = match (first.get(i), second.get(j)) {
            (Some(mine), Some(theirs)) => {
                if mine.start() <= theirs.start() {
                    i += 1;
                    *mine
                } else {
                    j += 1;
                    *theirs
                }
            }
            (Some(mine), None) => {
                i += 1;
                *mine
            }
            (None, Some(theirs)) => {
                j += 1;
                *theirs
            }
            (None, None) => break,
        };

        absorb(&mut spans, next);
    }

    spans
}

/// The intersection of two normalized span lists, normalized, in one pass.
pub(crate) fn intersection_spans(
    first: &[TimeIntervalEvent<()>],
    second: &[TimeIntervalEvent<()>],
) -> Vec<TimeIntervalEvent<()>> {
    let mut spans = Vec::new();
    let (mut i, mut j) = (0, 0);

    while let (Some(mine), Some(theirs)) = (first.get(i), second.get(j)) {
        // What the pair shares is the primitive's business, not this loop's.
        if let Some(overlap) = mine.intersection(theirs) {
            spans.push(overlap);
        }

        // Whichever ends first cannot reach anything still to come, so it is
        // safe to drop. That is the entire trick.
        if mine.end() < theirs.end() {
            i += 1;
        } else {
            j += 1;
        }
    }

    spans
}

/// The part of `first` not covered by `second`, normalized, in one pass.
pub(crate) fn difference_spans(
    first: &[TimeIntervalEvent<()>],
    second: &[TimeIntervalEvent<()>],
) -> Vec<TimeIntervalEvent<()>> {
    // `cursor` is the first instant of the current span not yet accounted
    // for. Starting it needs a first span, so an empty timeline is done
    // before the loop begins.
    let Some(head) = first.first() else {
        return Vec::new();
    };

    let mut spans = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut cursor = head.start();

    while let Some(mine) = first.get(i) {
        match second.get(j) {
            // Nothing of `second` reaches into what is left of this span.
            Some(theirs) if theirs.start() < mine.end() => {
                if theirs.end() <= cursor {
                    // Already behind the cursor, so it covers nothing new.
                    j += 1;
                    continue;
                }

                if cursor < theirs.start() {
                    spans.push(TimeIntervalEvent::raw(cursor, theirs.start()));
                }
                // The guard above established `theirs.end() > cursor`, so
                // this only ever moves the cursor forward.
                cursor = theirs.end();

                if cursor >= mine.end() {
                    // This span is fully accounted for, but `theirs` may
                    // still reach into the next one.
                    i += 1;
                } else {
                    j += 1;
                }
            }
            _ => {
                if cursor < mine.end() {
                    spans.push(TimeIntervalEvent::raw(cursor, mine.end()));
                }
                i += 1;
            }
        }

        // Every new span starts uncovered.
        if let Some(next) = first.get(i) {
            cursor = cursor.max(next.start());
        }
    }

    spans
}

/// Move `bound` by `shift`, clamped to the timestamp range, except that the
/// limits of the range stay where they are.
pub(crate) fn shift_bound(bound: Timestamp, shift: Timestamp) -> Timestamp {
    if bound == Timestamp::MIN || bound == Timestamp::MAX {
        bound
    } else {
        bound.saturating_add(shift)
    }
}

/// The spans of `intervals` without their values, normalized.
pub(crate) fn normalized_spans<T>(
    intervals: &[TimeIntervalEvent<T>],
) -> Vec<TimeIntervalEvent<()>> {
    normalize(
        intervals
            .iter()
            .map(|interval| TimeIntervalEvent::raw(interval.start(), interval.end()))
            .collect(),
    )
}
