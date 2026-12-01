//! `Between`: a state machine over the points of both patterns, run by run.

use std::collections::BTreeMap;

use crate::primitives::{TimeIntervalEvent, Timestamp};
use crate::processing::{Pattern, ProcessError};
use crate::sequences::attribute::Attribute;
use crate::sequences::interval::normalization::normalize;
use crate::sequences::{Extent, TimeIntervalSequence};
use crate::store::{Sequence, StreamId};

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
        inputs: &BTreeMap<StreamId, Sequence>,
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
                let observed =
                    Extent::from_normalized(opening.observed.intersection_spans(closing.observed));

                (steps, observed)
            };

        let runs = observed.as_slice();
        let mut spans = Vec::new();
        let mut run = 0;
        let mut opened: Option<Timestamp> = None;
        // A span still open at the end of the last run is ongoing; one open at
        // the end of an earlier run stops there, since the next starts inactive.
        let mut ongoing = None;

        for (timestamp, opens, closes) in steps {
            // Leaving a run abandons its state, closing a span left open.
            while run < runs.len() && runs[run].end() <= timestamp {
                if let Some(from) = opened.take() {
                    spans.push(TimeIntervalEvent::raw(from, runs[run].end()));
                    if run + 1 == runs.len() {
                        ongoing = Some(from);
                    }
                }
                run += 1;
            }
            let Some(current) = runs.get(run) else { break };
            if timestamp < current.start() {
                continue;
            }

            match opened {
                // `timestamp` is inside the run, so below `i64::MAX`.
                None if opens => opened = Some(timestamp),
                Some(from) if closes => {
                    spans.push(TimeIntervalEvent::raw(from, timestamp.max(from + 1)));
                    opened = None;
                }
                _ => {}
            }
        }
        if let (Some(from), Some(current)) = (opened, runs.get(run)) {
            spans.push(TimeIntervalEvent::raw(from, current.end()));
            if run + 1 == runs.len() {
                ongoing = Some(from);
            }
        }

        let timeline = TimeIntervalSequence::from_parts(
            Attribute::name(format!("between({start}, {end})")),
            (0, 0),
            normalize(spans),
            observed,
        );
        Ok(match ongoing {
            Some(from) => timeline.opened_at(from),
            None => timeline,
        })
    }
}
