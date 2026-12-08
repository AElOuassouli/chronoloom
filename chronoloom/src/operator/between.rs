//! `Between`: a state machine over the observed points of both patterns.

use std::collections::BTreeMap;

use crate::primitives::{TimeIntervalEvent, Timestamp};
use crate::processing::{Pattern, ProcessError};
use crate::sequences::interval::normalization::normalize;
use crate::sequences::interval::operations::intersection_spans;
use crate::sequences::Sequence;
use crate::sequences::{Extent, TimeIntervalSequence};

use super::reading::read;

#[derive(Debug, Clone)]
pub(super) struct Between {
    start: Pattern,
    end: Pattern,
}

impl Between {
    pub(super) const fn new(start: Pattern, end: Pattern) -> Self {
        Self { start, end }
    }

    pub(super) fn batch(
        &self,
        inputs: &BTreeMap<String, Sequence>,
    ) -> Result<TimeIntervalSequence, ProcessError> {
        let (start, end) = (&self.start, &self.end);
        let opening = read(start, inputs)?;
        let closing = read(end, inputs)?;

        // Each relevant point with whether it can open a span and whether it can
        // close one, in the order the state machine reads them.
        let (steps, observed): (Vec<(Timestamp, bool, bool)>, Extent) =
            if start.stream == end.stream {
                let steps = opening
                    .points
                    .iter()
                    .zip(&closing.points)
                    .filter(|(opens, closes)| opens.1 || closes.1)
                    .map(|(opens, closes)| (opens.0, opens.1, closes.1))
                    .collect();

                (steps, opening.observed.clone())
            } else {
                // Stable, so at one instant the points of `start` come first.
                let mut steps: Vec<(Timestamp, bool, bool)> = opening
                    .points
                    .iter()
                    .filter(|point| point.1)
                    .map(|point| (point.0, true, false))
                    .chain(
                        closing
                            .points
                            .iter()
                            .filter(|point| point.1)
                            .map(|point| (point.0, false, true)),
                    )
                    .collect();
                steps.sort_by_key(|step| step.0);
                let observed = opening.observed.intersection(closing.observed);

                (steps, observed)
            };

        // A span runs from a start to the next end, both observed.
        let mut spans = Vec::new();
        let mut opened: Option<Timestamp> = None;
        for (timestamp, opens, closes) in steps {
            if !observed.contains(timestamp) {
                continue;
            }
            match opened {
                // `timestamp` is observed, so below `i64::MAX`.
                None if opens => opened = Some(timestamp),
                Some(from) if closes => {
                    spans.push(TimeIntervalEvent::raw(from, timestamp.max(from + 1)));
                    opened = None;
                }
                _ => {}
            }
        }

        // A span left open is known up to the extent's end, which holds its
        // start. Over the extent of everything, the default, the instants
        // after the start are unknown, as after `start_at`.
        let mut observed = observed;
        if let Some(from) = opened {
            if observed == Extent::everything() {
                observed = Extent::between(Timestamp::MIN, from + 1);
            }
            let end = observed.span().map_or(from + 1, |span| span.end());
            spans.push(TimeIntervalEvent::raw(from, end));
        }
        let spans = intersection_spans(&normalize(spans), observed.as_slice());

        let timeline =
            TimeIntervalSequence::from_parts(format!("between({start}, {end})"), spans, observed);
        Ok(match opened {
            Some(from) => timeline.opened_at(from),
            None => timeline,
        })
    }
}
