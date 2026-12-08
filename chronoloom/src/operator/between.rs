//! `Between`: a state machine over the observed points of both patterns.

use std::collections::BTreeMap;

use crate::primitives::{TimeIntervalEvent, Timestamp};
use crate::processing::{Pattern, ProcessError};
use crate::sequences::interval::normalization::normalize;
use crate::sequences::interval::operations::intersection_spans;
use crate::sequences::Sequence;
use crate::sequences::{ObservationTime, TimeIntervalSequence};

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
        let (steps, observation_time): (Vec<(Timestamp, bool, bool)>, Option<ObservationTime>) =
            if start.stream == end.stream {
                let steps = opening
                    .points
                    .iter()
                    .zip(&closing.points)
                    .filter(|(opens, closes)| opens.1 || closes.1)
                    .map(|(opens, closes)| (opens.0, opens.1, closes.1))
                    .collect();

                (steps, opening.observation_time)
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
                let observation_time =
                    ObservationTime::shared(opening.observation_time, closing.observation_time);

                (steps, observation_time)
            };

        // A span runs from a start to the next end, both observed.
        let mut spans = Vec::new();
        let mut opened: Option<Timestamp> = None;
        for (timestamp, opens, closes) in steps {
            if !observation_time.is_some_and(|observed| observed.contains(timestamp)) {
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

        // A span left open is known up to the end of the observation time,
        // which holds its
        // start, as after `start_at`.
        if let Some(from) = opened {
            let end = observation_time.map_or(from + 1, |observed| observed.end());
            spans.push(TimeIntervalEvent::raw(from, end));
        }
        let spans = intersection_spans(
            &normalize(spans),
            observation_time.map(ObservationTime::span).as_slice(),
        );

        let timeline = TimeIntervalSequence::from_parts(
            format!("between({start}, {end})"),
            spans,
            observation_time,
        );
        Ok(match opened {
            Some(from) => timeline.opened_at(from),
            None => timeline,
        })
    }
}
